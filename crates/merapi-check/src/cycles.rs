use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Model};
use merapi_span::{Span, Symbol};
use merapi_syntax::ast::{self, AstNode};

use crate::enter::{NestKind, Sources, decl_keyword_pos, decl_name, node_span, token_span};
use crate::messages;

#[derive(Default)]
pub struct Cycles {
    pub qualifier_order: rustc_hash::FxHashMap<usize, (usize, usize)>,
    pub inherited_interfaces: rustc_hash::FxHashMap<(usize, merapi_span::TextSize), ClassId>,
    pub cyclic: Vec<bool>,
    pub bad_supertype: Vec<bool>,
    pub erroneous: Vec<bool>,
    pub errors: Vec<(usize, Diagnostic)>,
    pub ecj_cycle_refs: rustc_hash::FxHashSet<(usize, merapi_span::TextSize)>,
    pub javac_erroneous_refs: rustc_hash::FxHashSet<(usize, merapi_span::TextSize)>,
}

struct Frame {
    class: usize,
    attrib_done: usize,
}

#[derive(Clone)]
struct RecordedEdge {
    target: Res,
    is_super: bool,
    appended: bool,
}

#[derive(Clone)]
enum Res {
    Class(usize),
    Binary(ClassId),
    Package(String),
    Other,
}

struct Import {
    on_demand: bool,
    is_static: bool,
    texts: Vec<String>,
}

struct Checker<'a> {
    imports: std::cell::RefCell<rustc_hash::FxHashMap<usize, std::rc::Rc<[Import]>>>,
    sources: &'a Sources,
    model: &'a Model,
    acyclic: Vec<bool>,
    erroneous: Vec<bool>,
    state: Vec<u8>,
    file_state: Vec<u8>,
    frames: Vec<Frame>,
    appended: Vec<Vec<RecordedEdge>>,
    seen: Vec<usize>,
    binaries: Vec<ClassId>,
    acyclic_binaries: rustc_hash::FxHashSet<ClassId>,
    erroneous_binaries: rustc_hash::FxHashSet<ClassId>,
    error_found: bool,
    partial: bool,
    ecj_state: Vec<u8>,
    ecj_tag: Vec<bool>,
    ecj_tag_binaries: rustc_hash::FxHashSet<ClassId>,
    ecj_parents_resolved: rustc_hash::FxHashSet<(ClassId, Option<usize>)>,
    ecj_unit: usize,
    ecj_local: Option<merapi_span::TextSize>,
    out: Cycles,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EcjWalk {
    Clean,
    Tagged,
    Cycle,
    Partial,
}

pub(crate) fn supertype_nodes(sources: &Sources, index: usize) -> Vec<ast::Type> {
    let Some(decl) = sources.decl(index) else {
        return Vec::new();
    };
    let (extends, implements) = match &decl {
        ast::TypeDecl::ClassDecl(d) => (d.extends_clause(), d.implements_clause()),
        ast::TypeDecl::InterfaceDecl(d) => (d.extends_clause(), None),
        ast::TypeDecl::EnumDecl(d) => (None, d.implements_clause()),
        ast::TypeDecl::RecordDecl(d) => (None, d.implements_clause()),
        _ => (None, None),
    };
    let mut out: Vec<ast::Type> = extends.iter().flat_map(|e| e.types()).collect();
    out.extend(implements.iter().flat_map(|i| i.types()));
    out
}

pub(crate) fn class_type_name(ct: &ast::ClassType) -> Option<String> {
    ct.name()
        .or_else(|| {
            ct.syntax()
                .children()
                .find_map(ast::NameExpr::cast)
                .and_then(|n| n.name())
        })
        .map(|t| ast::token_name(&t).to_string())
}

fn edge_pos(ct: &ast::ClassType) -> merapi_span::TextSize {
    let dot = ct
        .qualifier()
        .and_then(|_| crate::enter::first_token(ct.syntax(), merapi_syntax::SyntaxKind::DOT));
    match (dot, ct.name()) {
        (Some(d), _) => d.text_range().start(),
        (None, Some(t)) => t.text_range().start(),
        (None, None) => ct.syntax().text_range().start(),
    }
}

pub(crate) fn class_type(ty: &ast::Type) -> Option<ast::ClassType> {
    match ty {
        ast::Type::ClassType(ct) => Some(ct.clone()),
        ast::Type::ArrayType(a) => a.element().as_ref().and_then(class_type),
        _ => None,
    }
}

impl Checker<'_> {
    fn imports(&self, file_index: usize) -> std::rc::Rc<[Import]> {
        if let Some(found) = self.imports.borrow().get(&file_index) {
            return found.clone();
        }
        let parsed: std::rc::Rc<[Import]> = self
            .sources
            .root(file_index)
            .imports()
            .filter(|import| !import.is_module())
            .filter_map(|import| {
                let n = import.name()?;
                Some(Import {
                    on_demand: import.is_on_demand(),
                    is_static: import.is_static(),
                    texts: n
                        .segments()
                        .map(|t| ast::token_name(&t).to_string())
                        .collect(),
                })
            })
            .collect();
        self.imports.borrow_mut().insert(file_index, parsed.clone());
        parsed
    }

    fn display(&self, index: usize) -> String {
        if self.sources.syms.raw {
            return self.sources.source_class_name(index);
        }
        let classes = self.sources.classes();
        let mut current = &classes[index];
        let mut name = current.simple_name.to_string();
        while current.kind == NestKind::Member
            && current.has_outer_this
            && let Some(o) = current.outer
        {
            current = &classes[o];
            name = format!("{}.{name}", current.simple_name);
        }
        name
    }

    fn of(&self, id: Option<ClassId>) -> Res {
        match id {
            Some(c) => match self.sources.class_index(c) {
                Some(i) => Res::Class(i),
                None => Res::Binary(c),
            },
            None => Res::Other,
        }
    }

    fn global(&self, ctx: usize, name: &str, stack: &mut Vec<Res>) -> Res {
        let file_index = self.sources.classes()[ctx].file;
        let file = &self.sources.files[file_index];
        let package = file.package.as_str();
        let imports = self.imports(file_index);
        let options = &self.sources.options;
        let skips_unresolved =
            |import: &Import| import.is_static || !options.ecj.active && options.javac < 27;
        for import in imports.iter().filter(|i| !i.on_demand) {
            let texts = &import.texts;
            if texts.last().map(String::as_str) != Some(name) {
                continue;
            }
            for k in (1..=texts.len()).rev() {
                if let Some(c) = self
                    .sources
                    .find(self.model, file_index, &texts[..k].join("/"))
                {
                    let mut res = self.of(Some(c));
                    for seg in &texts[k..] {
                        res = self.member(&res, seg, ctx, stack);
                    }
                    if skips_unresolved(import) && !matches!(res, Res::Class(_) | Res::Binary(_))
                        || import.is_static && !self.static_importable(&res, file_index)
                    {
                        break;
                    }
                    return res;
                }
            }
        }
        let internal = if package.is_empty() {
            name.to_string()
        } else {
            format!("{package}/{name}")
        };
        if let Some(c) = self.sources.find(self.model, file_index, &internal) {
            return self.of(Some(c));
        }
        for import in imports.iter().filter(|i| i.on_demand) {
            if import.is_static {
                let owner = self.import_owner(ctx, file_index, &import.texts, stack);
                if matches!(owner, Res::Class(_) | Res::Binary(_))
                    && let found @ (Res::Class(_) | Res::Binary(_)) =
                        self.member(&owner, name, ctx, stack)
                    && self.static_importable(&found, file_index)
                {
                    return found;
                }
                continue;
            }
            let internal = format!("{}/{name}", import.texts.join("/"));
            if let Some(c) = self.sources.find(self.model, file_index, &internal) {
                return self.of(Some(c));
            }
        }
        for import in imports.iter().filter(|i| i.on_demand && !i.is_static) {
            let owner = self.import_owner(ctx, file_index, &import.texts, stack);
            if !matches!(owner, Res::Class(_) | Res::Binary(_)) {
                continue;
            }
            let found = self.member(&owner, name, ctx, stack);
            let class = match found {
                Res::Class(i) => self.sources.classes()[i].id,
                Res::Binary(c) => c,
                _ => continue,
            };
            if self
                .sources
                .import_access(self.model, class, file.package, file.module)
                != Some(false)
            {
                return found;
            }
        }
        if let Some(c) = self
            .sources
            .find(self.model, file_index, &format!("java/lang/{name}"))
        {
            return self.of(Some(c));
        }
        Res::Package(name.to_string())
    }

    fn static_importable(&self, found: &Res, file_index: usize) -> bool {
        let class = match found {
            Res::Class(i) => self.sources.classes()[*i].id,
            Res::Binary(c) => *c,
            _ => return false,
        };
        let file = &self.sources.files[file_index];
        self.sources.static_member_type(self.model, class)
            && self
                .sources
                .import_accessible(self.model, class, file.package, file.module)
    }

    fn import_owner(
        &self,
        ctx: usize,
        file_index: usize,
        texts: &[String],
        stack: &mut Vec<Res>,
    ) -> Res {
        for k in (1..=texts.len()).rev() {
            if let Some(c) = self
                .sources
                .find(self.model, file_index, &texts[..k].join("/"))
            {
                let mut res = self.of(Some(c));
                for seg in &texts[k..] {
                    res = self.member(&res, seg, ctx, stack);
                }
                return res;
            }
        }
        Res::Other
    }

    fn simple(&self, ctx: usize, name: &str, stack: &mut Vec<Res>) -> Res {
        let classes = self.sources.classes();
        let sym = Symbol::intern(name);
        if self.sources.class_vars(ctx).iter().any(|(n, _)| *n == sym) {
            return Res::Other;
        }
        let file_index = classes[ctx].file;
        if let Some(node) = self.sources.class_node(ctx) {
            for anc in node.ancestors().skip(1) {
                if matches!(
                    anc.kind(),
                    merapi_syntax::SyntaxKind::BLOCK
                        | merapi_syntax::SyntaxKind::SWITCH_GROUP
                        | merapi_syntax::SyntaxKind::SWITCH_RULE
                ) {
                    for stmt in anc.children() {
                        if stmt.text_range().start() > node.text_range().start() {
                            break;
                        }
                        if let Some(i) = self.sources.class_at(file_index, &stmt)
                            && classes[i].simple_name == sym
                        {
                            return Res::Class(i);
                        }
                    }
                }
            }
        }
        let mut current = classes[ctx].outer;
        while let Some(o) = current {
            if let Some(found) = self.inherited(&Res::Class(o), name, stack) {
                return found;
            }
            if classes[o].simple_name == sym {
                return Res::Class(o);
            }
            if self.sources.class_vars(o).iter().any(|(n, _)| *n == sym) {
                return Res::Other;
            }
            current = classes[o].outer;
        }
        self.global(ctx, name, stack)
    }

    fn resolve(&self, ct: &ast::ClassType, ctx: usize, visited: &mut Vec<Res>) -> Res {
        let Some(name) = class_type_name(ct) else {
            return Res::Other;
        };
        match ct.qualifier() {
            Some(q) => {
                let owner = self.resolve(&q, ctx, visited);
                self.member(&owner, &name, ctx, visited)
            }
            None => self.simple(ctx, &name, visited),
        }
    }

    fn supertypes(&self, owner: &Res, visited: &mut Vec<Res>) -> Vec<Res> {
        match owner {
            Res::Class(i) => supertype_nodes(self.sources, *i)
                .iter()
                .filter_map(class_type)
                .map(|ct| self.resolve(&ct, *i, visited))
                .collect(),
            Res::Binary(c) => match self.model.complete(*c) {
                Ok(info) => info
                    .superclass_id()
                    .into_iter()
                    .chain(
                        info.interfaces
                            .iter()
                            .filter_map(merapi_model::Type::class_id),
                    )
                    .map(|c| self.of(Some(c)))
                    .collect(),
                Err(_) => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn inherited(&self, owner: &Res, name: &str, stack: &mut Vec<Res>) -> Option<Res> {
        let mut seen = Vec::new();
        self.inherited_in(owner, name, stack, &mut seen)
    }

    fn inherited_in(
        &self,
        owner: &Res,
        name: &str,
        stack: &mut Vec<Res>,
        seen: &mut Vec<Res>,
    ) -> Option<Res> {
        if !matches!(owner, Res::Class(_) | Res::Binary(_)) {
            return None;
        }
        let same = |v: &Res| match (v, owner) {
            (Res::Class(a), Res::Class(b)) => a == b,
            (Res::Binary(a), Res::Binary(b)) => a == b,
            _ => false,
        };
        if seen.iter().any(same) {
            return None;
        }
        seen.push(owner.clone());
        let declared = match owner {
            Res::Class(i) => self
                .sources
                .member_classes_named(*i, Symbol::intern(name))
                .map(|c| self.of(Some(c))),
            Res::Binary(c) => {
                let internal = format!("{}${name}", self.model.class_name(*c));
                self.model
                    .find_class(self.model.class_module(*c), &internal)
                    .map(|c| self.of(Some(c)))
            }
            _ => None,
        };
        if declared.is_some() {
            return declared;
        }
        if stack.len() > 256 || stack.iter().any(same) {
            return None;
        }
        stack.push(owner.clone());
        let mut found = None;
        for sup in self.supertypes(owner, stack) {
            if let Some(f) = self.inherited_in(&sup, name, stack, seen) {
                found = Some(f);
                break;
            }
        }
        stack.pop();
        found
    }

    fn member(&self, owner: &Res, name: &str, ctx: usize, visited: &mut Vec<Res>) -> Res {
        match owner {
            Res::Class(_) | Res::Binary(_) => {
                self.inherited(owner, name, visited).unwrap_or(Res::Other)
            }
            Res::Package(p) => {
                let file_index = self.sources.classes()[ctx].file;
                let internal = format!("{}/{name}", p.replace('.', "/"));
                match self.sources.find(self.model, file_index, &internal) {
                    Some(c) => self.of(Some(c)),
                    None => Res::Package(format!("{p}.{name}")),
                }
            }
            Res::Other => Res::Other,
        }
    }

    fn attrib_edges(&self, c: usize) -> Vec<(ast::Type, bool, bool)> {
        let Some(decl) = self.sources.decl(c) else {
            return Vec::new();
        };
        match &decl {
            ast::TypeDecl::ClassDecl(d) => {
                let mut out: Vec<(ast::Type, bool, bool)> = d
                    .extends_clause()
                    .iter()
                    .flat_map(|e| e.types())
                    .map(|t| (t, false, true))
                    .collect();
                out.extend(
                    d.implements_clause()
                        .iter()
                        .flat_map(|i| i.types())
                        .map(|t| (t, true, false)),
                );
                out
            }
            ast::TypeDecl::InterfaceDecl(d) => d
                .extends_clause()
                .iter()
                .flat_map(|e| e.types())
                .map(|t| (t, true, false))
                .collect(),
            ast::TypeDecl::EnumDecl(d) => d
                .implements_clause()
                .iter()
                .flat_map(|i| i.types())
                .map(|t| (t, true, false))
                .collect(),
            ast::TypeDecl::RecordDecl(d) => d
                .implements_clause()
                .iter()
                .flat_map(|i| i.types())
                .map(|t| (t, true, false))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn scan_edges(&self, c: usize) -> Vec<(usize, ast::Type)> {
        let Some(decl) = self.sources.decl(c) else {
            return Vec::new();
        };
        let (extends, implements, is_interface) = match &decl {
            ast::TypeDecl::ClassDecl(d) => (d.extends_clause(), d.implements_clause(), false),
            ast::TypeDecl::InterfaceDecl(d) => (d.extends_clause(), None, true),
            ast::TypeDecl::EnumDecl(d) => (None, d.implements_clause(), false),
            ast::TypeDecl::RecordDecl(d) => (None, d.implements_clause(), false),
            _ => (None, None, false),
        };
        let ext: Vec<ast::Type> = extends.iter().flat_map(|e| e.types()).collect();
        let imp: Vec<ast::Type> = implements.iter().flat_map(|i| i.types()).collect();
        if is_interface {
            ext.into_iter().enumerate().rev().collect()
        } else {
            let base = ext.len();
            imp.into_iter()
                .enumerate()
                .rev()
                .map(|(index, ty)| (base + index, ty))
                .chain(ext.into_iter().enumerate())
                .collect()
        }
    }

    fn poison_targets(&self, c: usize) -> Vec<usize> {
        let mut out = Vec::new();
        if self.state[c] == 2 {
            for e in &self.appended[c] {
                if e.appended
                    && let Res::Class(y) = e.target
                {
                    out.push(y);
                }
            }
        } else if self.state[c] == 1 {
            let done = self
                .frames
                .iter()
                .rev()
                .find(|frame| frame.class == c)
                .map_or(0, |frame| frame.attrib_done);
            if done >= 1 {
                for e in &self.appended[c] {
                    if e.is_super
                        && e.appended
                        && let Res::Class(y) = e.target
                    {
                        out.push(y);
                    }
                }
            }
        }
        out
    }

    fn note_cyclic_at(&mut self, c: usize, at: Span) {
        let targets = self.poison_targets(c);
        self.error_found = true;
        self.out.cyclic[c] = true;
        self.erroneous[c] = true;
        self.out.erroneous[c] = true;
        self.acyclic[c] = true;
        if !self.sources.options.ecj.active {
            let (shown, at) = self
                .object_cycle(c)
                .unwrap_or_else(|| (self.display(c), at));
            let d = Diagnostic::error(messages::CYCLIC_INHERITANCE)
                .arg(shown)
                .at(at);
            self.out.errors.push((c, d));
        }
        for y in targets {
            if !self.sources.options.ecj.active && self.sources.classes()[y].is_interface {
                continue;
            }
            self.erroneous[y] = true;
            self.out.erroneous[y] = true;
        }
    }

    fn object_cycle(&self, c: usize) -> Option<(String, Span)> {
        let class = &self.sources.classes()[c];
        if class.id != self.model.object_class() {
            return None;
        }
        let (ty, _, _) = self.attrib_edges(c).into_iter().next()?;
        let ct = class_type(&ty)?;
        let name = match self.resolve(&ct, c, &mut Vec::new()) {
            Res::Binary(id) => self.sources.canonical_name(self.model, id),
            Res::Class(i) => self.display(i),
            _ => return None,
        };
        let pos = crate::enter::javac_type_pos(ty.syntax());
        Some((
            name,
            node_span(self.sources.files[class.file].file, pos, ty.syntax()),
        ))
    }

    fn qualified_cycle(&mut self, c: usize) {
        let Some(start) = self.seen.iter().position(|&i| i == c) else {
            return;
        };
        let chain = &self.seen[start..];
        if chain.len() < 2
            || !chain.iter().enumerate().all(|(i, &class)| {
                self.qualifier_classes(class)
                    .contains(&chain[(i + 1) % chain.len()])
            })
        {
            return;
        }
        let mut completed = rustc_hash::FxHashMap::<usize, Vec<Res>>::default();
        for (rank, &class) in chain.iter().rev().enumerate() {
            self.out.qualifier_order.insert(class, (c, rank));
            let mut interfaces = Vec::new();
            for (ty, interface, _) in self.attrib_edges(class) {
                if !interface {
                    continue;
                }
                let Some(ct) = class_type(&ty) else { continue };
                let Some(q) = ct.qualifier() else { continue };
                let Res::Class(owner) = self.resolve(&q, class, &mut Vec::new()) else {
                    continue;
                };
                if !chain.contains(&owner) {
                    continue;
                }
                let Some(name) = class_type_name(&ct) else {
                    continue;
                };
                let mut bases = Vec::new();
                if self.sources.options.javac < 28 || completed.contains_key(&owner) {
                    bases.extend(
                        self.appended[owner]
                            .iter()
                            .filter(|e| e.is_super && e.appended)
                            .map(|e| &e.target),
                    );
                }
                bases.extend(completed.get(&owner).into_iter().flatten());
                let found = self
                    .sources
                    .member_classes_named(owner, Symbol::intern(&name))
                    .map(|id| self.of(Some(id)))
                    .or_else(|| {
                        bases
                            .into_iter()
                            .find_map(|base| self.inherited(base, &name, &mut Vec::new()))
                    });
                if let Some(target) = found {
                    if let Res::Class(i) = target
                        && self.sources.classes()[i].is_interface
                    {
                        self.out.inherited_interfaces.insert(
                            (class, ty.syntax().text_range().start()),
                            self.sources.classes()[i].id,
                        );
                    }
                    interfaces.push(target);
                }
            }
            completed.insert(class, interfaces);
        }
    }

    fn note_cyclic(&mut self, c: usize) {
        if !self.sources.options.ecj.active {
            self.qualified_cycle(c);
        }
        let class = &self.sources.classes()[c];
        if let Some(decl) = self.sources.decl(c) {
            let file = self.sources.files[class.file].file;
            let at = node_span(file, decl_keyword_pos(&decl), decl.syntax());
            self.note_cyclic_at(c, at);
        } else {
            self.error_found = true;
            self.out.cyclic[c] = true;
            self.erroneous[c] = true;
            self.out.erroneous[c] = true;
            self.acyclic[c] = true;
        }
    }

    fn scan_resolved(&mut self, res: &Res) {
        match res {
            Res::Class(i) => {
                let i = *i;
                if self.erroneous[i] || self.state[i] == 0 {
                    self.partial = true;
                } else {
                    self.scan_class(i);
                }
            }
            Res::Binary(c) => {
                let c = *c;
                self.scan_binary(c);
            }
            _ => {}
        }
    }

    fn scan_edge(&mut self, ct: &ast::ClassType, ctx: usize) {
        let Some(name) = class_type_name(ct) else {
            return;
        };
        match ct.qualifier() {
            Some(q) => {
                self.scan_edge(&q, ctx);
                let owner = self.resolve(&q, ctx, &mut Vec::new());
                let target = self.member(&owner, &name, ctx, &mut Vec::new());
                self.scan_resolved(&target);
            }
            None => {
                let target = self.simple(ctx, &name, &mut Vec::new());
                self.scan_resolved(&target);
            }
        }
    }

    fn scan_binary(&mut self, c: ClassId) {
        if self.acyclic_binaries.contains(&c) {
            return;
        }
        if let Some(start) = self.binaries.iter().position(|b| *b == c) {
            for b in &self.binaries[start..] {
                self.erroneous_binaries.insert(*b);
            }
            self.partial = true;
            return;
        }
        if self.binaries.len() > 256 {
            self.partial = true;
            return;
        }
        let supers = self.supertypes(&Res::Binary(c), &mut Vec::new());
        let partial_before = self.partial;
        let error_before = self.error_found;
        self.partial = false;
        self.error_found = false;
        self.binaries.push(c);
        for sup in &supers {
            self.scan_resolved(sup);
        }
        self.binaries.pop();
        let local_partial = self.partial;
        let local_error = self.error_found;
        self.partial = partial_before || local_partial;
        self.error_found = error_before || local_error;
        if !local_partial && !local_error {
            self.acyclic_binaries.insert(c);
        }
    }

    fn filled_targets(&self, z: usize) -> Vec<Res> {
        let mut out = Vec::new();
        let mut super_target = None;
        if self.state[z] == 2 {
            for e in &self.appended[z] {
                if !e.appended {
                    continue;
                }
                if e.is_super {
                    super_target = Some(e.target.clone());
                } else {
                    out.push(e.target.clone());
                }
            }
        } else if self.state[z] == 1 {
            let done = self
                .frames
                .iter()
                .rev()
                .find(|frame| frame.class == z)
                .map_or(0, |frame| frame.attrib_done);
            if done >= 1 {
                for e in &self.appended[z] {
                    if e.is_super && e.appended {
                        super_target = Some(e.target.clone());
                    }
                }
            }
        }
        if let Some(t) = super_target {
            out.push(t);
        }
        let class = &self.sources.classes()[z];
        if class.kind == NestKind::Member
            && let Some(o) = class.outer
        {
            out.push(Res::Class(o));
        }
        out
    }

    fn internal_visit(&mut self, res: &Res, locked: &mut Vec<usize>, at: &Span) {
        let Res::Class(z) = res else {
            return;
        };
        let z = *z;
        if self.acyclic[z] {
            return;
        }
        if locked.contains(&z) {
            self.note_cyclic_at(z, *at);
            return;
        }
        if self.erroneous[z] {
            return;
        }
        locked.push(z);
        for t in self.filled_targets(z) {
            self.internal_visit(&t, locked, at);
        }
        locked.pop();
    }

    fn internal_check(&mut self, res: &Res, at: &Span) {
        let mut locked = Vec::new();
        self.internal_visit(res, &mut locked, at);
    }

    fn scan_class(&mut self, c: usize) {
        if self.acyclic[c] {
            return;
        }
        if self.seen.contains(&c) {
            self.note_cyclic(c);
            return;
        }
        if self.erroneous[c] {
            return;
        }
        if self.state[c] == 0 {
            self.partial = true;
            return;
        }
        self.seen.push(c);
        let in_progress = self.state[c] == 1;
        let done = if in_progress {
            self.frames
                .iter()
                .rev()
                .find(|frame| frame.class == c)
                .map_or(0, |frame| frame.attrib_done)
        } else {
            usize::MAX
        };
        let mut excluded = false;
        for (index, ty) in self.scan_edges(c) {
            if in_progress && index >= done {
                excluded = true;
                if index == done
                    && let Some(ct) = class_type(&ty)
                    && let Some(q) = ct.qualifier()
                {
                    self.scan_edge(&q, c);
                }
                continue;
            }
            if let Some(ct) = class_type(&ty) {
                self.scan_edge(&ct, c);
            }
        }
        if in_progress && excluded {
            self.partial = true;
        }
        let owner = {
            let class = &self.sources.classes()[c];
            if class.kind == NestKind::Member {
                class.outer
            } else {
                None
            }
        };
        if let Some(o) = owner {
            let res = Res::Class(o);
            self.scan_resolved(&res);
        }
        self.seen.pop();
    }

    fn fresh_check(&mut self, root: usize) {
        self.seen.clear();
        self.binaries.clear();
        self.error_found = false;
        self.partial = false;
        self.scan_class(root);
        if !self.error_found && !self.partial {
            self.acyclic[root] = true;
        }
    }

    fn owner_location(&self, owner: usize) -> String {
        let class = &self.sources.classes()[owner];
        let kind = if class.node.kind == merapi_syntax::SyntaxKind::ANNOTATION_TYPE_DECL {
            "@interface"
        } else if class.is_interface {
            "interface"
        } else {
            "class"
        };
        format!("{kind} {}", self.display(owner))
    }

    fn member_edge_location(&self, c: usize, ct: &ast::ClassType, target: usize) -> Option<String> {
        if let Some(q) = ct.qualifier() {
            match self.resolve(&q, c, &mut Vec::new()) {
                Res::Class(owner) => return Some(self.owner_location(owner)),
                Res::Binary(owner) => return Some(self.sources.location(self.model, owner)),
                _ => {}
            }
        } else {
            let name = class_type_name(ct)?;
            let mut current = self.sources.classes()[c].outer;
            let mut via_owner = None;
            while let Some(o) = current {
                if matches!(
                    self.inherited(&Res::Class(o), &name, &mut Vec::new()),
                    Some(Res::Class(found)) if found == target
                ) {
                    via_owner = Some(o);
                    break;
                }
                current = self.sources.classes()[o].outer;
            }
            return via_owner.map(|o| self.owner_location(o));
        }
        let class = &self.sources.classes()[target];
        if class.kind == NestKind::Member
            && let Some(owner) = class.outer
        {
            Some(self.owner_location(owner))
        } else {
            None
        }
    }

    fn direct_supertype_noted(&self, target: usize) -> bool {
        for ty in supertype_nodes(self.sources, target) {
            if let Some(ct) = class_type(&ty)
                && let Res::Class(found) = self.resolve(&ct, target, &mut Vec::new())
                && self.out.cyclic[found]
            {
                return true;
            }
        }
        false
    }

    fn complete_binary(&mut self, c: ClassId) {
        let _ = self.model.complete(c);
    }

    fn qualifier_classes(&self, c: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for t in supertype_nodes(self.sources, c) {
            let Some(ct) = class_type(&t) else {
                continue;
            };
            let mut q = ct.qualifier();
            let mut first = None;
            while let Some(inner) = q {
                q = inner.qualifier();
                first = Some(inner);
            }
            if let Some(f) = first
                && let Some(name) = class_type_name(&f)
                && let Res::Class(i) = self.simple(c, &name, &mut Vec::new())
            {
                out.push(i);
            }
        }
        out
    }

    fn ensure_static_import_owners(&mut self, file_index: usize) {
        if self.file_state[file_index] != 0 {
            return;
        }
        self.file_state[file_index] = 1;
        let classes = self.sources.classes();
        let ctx = classes.iter().position(|class| class.file == file_index);
        if let Some(ctx) = ctx {
            let imports = self.imports(file_index);
            for import in imports.iter().filter(|i| i.is_static) {
                let texts = if import.on_demand {
                    &import.texts[..]
                } else {
                    &import.texts[..import.texts.len().saturating_sub(1)]
                };
                if let Res::Class(owner) =
                    self.import_owner(ctx, file_index, texts, &mut Vec::new())
                {
                    let owner_file = classes[owner].file;
                    if owner_file != file_index && self.file_state[owner_file] == 0 {
                        for (c, class) in classes.iter().enumerate() {
                            if class.file == owner_file && class.kind != NestKind::Anonymous {
                                self.complete_hierarchy(c);
                            }
                        }
                    }
                }
            }
        }
        self.file_state[file_index] = 2;
    }

    fn complete_hierarchy(&mut self, c: usize) {
        if self.state[c] != 0 {
            return;
        }
        self.state[c] = 1;
        self.frames.push(Frame {
            class: c,
            attrib_done: 0,
        });
        self.ensure_static_import_owners(self.sources.classes()[c].file);
        let owner = {
            let class = &self.sources.classes()[c];
            if class.kind == NestKind::Member {
                class.outer
            } else {
                None
            }
        };
        if let Some(o) = owner {
            self.complete_hierarchy(o);
            if !self.sources.options.ecj.active && self.erroneous[o] {
                self.erroneous[c] = true;
                self.out.erroneous[c] = true;
            }
        }
        for q in self.qualifier_classes(c) {
            self.complete_hierarchy(q);
        }
        for (ty, expected_interface, is_super) in self.attrib_edges(c) {
            if let Some(ct) = class_type(&ty) {
                let res = self.resolve(&ct, c, &mut Vec::new());
                let mut target_before = false;
                match &res {
                    Res::Class(target) => {
                        let target = *target;
                        target_before = self.state[target] == 2;
                        self.complete_hierarchy(target);
                    }
                    Res::Binary(binary) => {
                        let binary = *binary;
                        self.complete_binary(binary);
                    }
                    _ => {}
                }
                if !self.sources.options.ecj.active
                    && (match &res {
                        Res::Class(t) => self.erroneous[*t],
                        Res::Binary(b) => self.erroneous_binaries.contains(b),
                        _ => false,
                    })
                {
                    self.out
                        .javac_erroneous_refs
                        .insert((c, ct.syntax().text_range().start()));
                }
                let class_returned = match &res {
                    Res::Class(t) => {
                        !self.erroneous[*t]
                            && self.sources.classes()[*t].is_interface == expected_interface
                    }
                    Res::Binary(b) => self
                        .model
                        .complete(*b)
                        .map(|i| i.is_interface() == expected_interface)
                        .unwrap_or(true),
                    _ => false,
                };
                self.appended[c].push(RecordedEdge {
                    target: res.clone(),
                    is_super,
                    appended: class_returned,
                });
                if class_returned {
                    let class = &self.sources.classes()[c];
                    let file = self.sources.files[class.file].file;
                    let pos = edge_pos(&ct);
                    let at = node_span(file, pos, ct.syntax());
                    self.internal_check(&res, &at);
                }
                if let Res::Class(target) = res
                    && (self.out.cyclic[target]
                        || target_before && self.direct_supertype_noted(target))
                    && let Some(location) = self.member_edge_location(c, &ct, target)
                {
                    let class = &self.sources.classes()[c];
                    let file = self.sources.files[class.file].file;
                    let simple = class_type_name(&ct)
                        .unwrap_or_else(|| self.sources.classes()[target].simple_name.to_string());
                    let pos = edge_pos(&ct);
                    let at = node_span(file, pos, ct.syntax());
                    if !self.sources.options.ecj.active {
                        let d = Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                            .arg(simple)
                            .arg(location)
                            .at(at);
                        self.out.errors.push((c, d));
                    }
                    self.out.bad_supertype[c] = true;
                }
            }
            if let Some(frame) = self.frames.iter_mut().rev().find(|frame| frame.class == c) {
                frame.attrib_done += 1;
            }
        }
        self.state[c] = 2;
        self.frames.pop();
        self.fresh_check(c);
    }

    fn ecj_readable(&self, index: usize) -> String {
        let classes = self.sources.classes();
        let mut parts = Vec::new();
        let mut current = Some(index);
        while let Some(i) = current {
            let name = classes[i].simple_name.to_string();
            if !name.is_empty() {
                parts.push(name);
            }
            current = classes[i].outer;
        }
        parts.reverse();
        if let Some(last) = parts.last_mut() {
            let params: Vec<String> = self
                .sources
                .decl_type_params(index)
                .map(|tps| {
                    tps.params()
                        .filter_map(|p| p.name())
                        .map(|tok| ast::token_name(&tok).to_string())
                        .collect()
                })
                .unwrap_or_default();
            if !params.is_empty() {
                last.push('<');
                last.push_str(&params.join(","));
                last.push('>');
            }
        }
        parts.join(".")
    }

    fn ecj_ref_span(&self, c: usize, ct: &ast::ClassType) -> merapi_span::Span {
        let class = &self.sources.classes()[c];
        let file = self.sources.files[class.file].file;
        crate::sealed::type_ref_span(file, &ast::Type::ClassType(ct.clone()))
    }

    fn ecj_active_enclosing(&self, t: usize) -> Option<usize> {
        let classes = self.sources.classes();
        if classes[t].kind != NestKind::Member {
            return None;
        }
        let mut current = classes[t].outer;
        while let Some(o) = current {
            if self.ecj_state[o] == 1 {
                return Some(o);
            }
            current = classes[o].outer;
        }
        None
    }

    fn ecj_visit_enclosing(&mut self, t: usize) {
        let classes = self.sources.classes();
        if classes[t].kind != NestKind::Member {
            return;
        }
        let mut chain = Vec::new();
        let mut current = classes[t].outer;
        while let Some(o) = current {
            chain.push(o);
            current = classes[o].outer;
        }
        chain.reverse();
        for o in chain {
            self.ecj_visit(o);
        }
    }

    fn ecj_binary_readable(&self, id: ClassId) -> String {
        let internal = self.model.class_name(id).to_string();
        let simple = internal.rsplit('/').next().unwrap_or(&internal);
        simple.replace('$', ".")
    }

    fn ecj_is_source(&self, res: &Res, s: usize) -> bool {
        match res {
            Res::Class(i) => *i == s,
            Res::Binary(id) => match self.sources.class_index(*id) {
                Some(i) => i == s,
                None => {
                    self.model.class_name(*id)
                        == self.model.class_name(self.sources.classes()[s].id)
                }
            },
            _ => false,
        }
    }

    fn ecj_chain_active(&self, p: usize) -> bool {
        let mut binaries = rustc_hash::FxHashSet::default();
        let mut pending: Vec<Res> = Vec::new();
        for ty in supertype_nodes(self.sources, p) {
            let Some(ct) = class_type(&ty) else {
                continue;
            };
            pending.push(self.resolve(&ct, p, &mut Vec::new()));
        }
        while let Some(res) = pending.pop() {
            match res {
                Res::Class(q) => {
                    let mut current = Some(q);
                    while let Some(o) = current {
                        if self.ecj_state[o] == 1 {
                            return true;
                        }
                        current = self.sources.classes()[o].outer;
                    }
                }
                Res::Binary(bid) if binaries.insert(bid) => {
                    pending.extend(self.supertypes(&Res::Binary(bid), &mut Vec::new()));
                }
                _ => {}
            }
        }
        false
    }

    fn ecj_detect_binary(
        &mut self,
        s: usize,
        cur: Res,
        at: merapi_span::Span,
        stack: &mut rustc_hash::FxHashSet<ClassId>,
        memo: &mut rustc_hash::FxHashMap<ClassId, EcjWalk>,
    ) -> EcjWalk {
        struct Frame {
            bid: ClassId,
            parents: Vec<Res>,
            index: usize,
            acc: EcjWalk,
        }
        let mut frames: Vec<Frame> = Vec::new();
        let mut call = Some(cur);
        let mut ret: Option<EcjWalk> = None;
        loop {
            if let Some(out) = ret.take() {
                let Some(frame) = frames.last_mut() else {
                    return out;
                };
                match out {
                    EcjWalk::Cycle => {
                        self.ecj_tag_binaries.insert(frame.bid);
                        frame.acc = EcjWalk::Cycle;
                    }
                    EcjWalk::Tagged => {
                        self.ecj_tag_binaries.insert(frame.bid);
                        if matches!(frame.acc, EcjWalk::Clean) {
                            frame.acc = EcjWalk::Tagged;
                        }
                    }
                    EcjWalk::Partial => {
                        if matches!(frame.acc, EcjWalk::Clean) {
                            frame.acc = EcjWalk::Partial;
                        }
                    }
                    EcjWalk::Clean => {}
                }
            }
            if let Some(next) = call.take() {
                match next {
                    Res::Binary(bid) => {
                        if self.ecj_tag_binaries.contains(&bid) {
                            ret = Some(EcjWalk::Tagged);
                        } else if stack.contains(&bid) {
                            self.ecj_tag_binaries.insert(bid);
                            ret = Some(EcjWalk::Tagged);
                        } else if let Some(out) = memo.get(&bid) {
                            ret = Some(*out);
                        } else {
                            stack.insert(bid);
                            let parents = self.supertypes(&Res::Binary(bid), &mut Vec::new());
                            frames.push(Frame {
                                bid,
                                parents,
                                index: 0,
                                acc: EcjWalk::Clean,
                            });
                        }
                    }
                    Res::Class(p) => {
                        if p == s {
                            ret = Some(EcjWalk::Clean);
                        } else if self.ecj_state[p] == 1 && self.ecj_chain_active(p) {
                            self.ecj_tag[s] = true;
                            self.ecj_tag[p] = true;
                            let first = self.ecj_readable(s);
                            let second = self.ecj_readable(p);
                            let d = Diagnostic::error(messages::HIERARCHY_CIRCULARITY)
                                .arg(first)
                                .arg(second)
                                .at(at);
                            self.out.errors.push((s, d));
                            ret = Some(EcjWalk::Cycle);
                        } else {
                            if self.ecj_state[p] == 0 {
                                self.ecj_visit(p);
                            }
                            ret = Some(if self.ecj_tag[p] {
                                EcjWalk::Tagged
                            } else {
                                EcjWalk::Clean
                            });
                        }
                    }
                    _ => {
                        ret = Some(EcjWalk::Clean);
                    }
                }
                continue;
            }
            let Some(frame) = frames.last_mut() else {
                return EcjWalk::Clean;
            };
            if frame.index >= frame.parents.len() {
                let bid = frame.bid;
                let acc = frame.acc;
                frames.pop();
                stack.remove(&bid);
                if acc != EcjWalk::Partial {
                    memo.insert(bid, acc);
                }
                ret = Some(acc);
                continue;
            }
            let bid = frame.bid;
            let parent = frame.parents[frame.index].clone();
            frame.index += 1;
            if let Res::Binary(p) = parent
                && crate::enter::is_unresolved_class(self.model, p)
            {
                self.ecj_tag_binaries.insert(bid);
                if matches!(frame.acc, EcjWalk::Clean) {
                    frame.acc = EcjWalk::Tagged;
                }
                continue;
            }
            if self.ecj_is_source(&parent, s) {
                self.ecj_tag[s] = true;
                self.ecj_tag_binaries.insert(bid);
                let first = self.ecj_readable(s);
                let second = self.ecj_binary_readable(bid);
                let d = Diagnostic::error(messages::HIERARCHY_CIRCULARITY)
                    .arg(first)
                    .arg(second)
                    .at(at);
                self.out.errors.push((s, d));
                frames.pop();
                stack.remove(&bid);
                memo.insert(bid, EcjWalk::Cycle);
                ret = Some(EcjWalk::Cycle);
                continue;
            }
            call = Some(parent);
        }
    }

    fn ecj_resolve_parents(&mut self, class: ClassId, tolerate: bool) {
        let unit = self.ecj_local.map(|_| self.ecj_unit);
        if !self.ecj_parents_resolved.insert((class, unit)) {
            return;
        }
        let Ok(info) = self.model.complete(class) else {
            return;
        };
        let parents: Vec<merapi_model::Type> = info
            .superclass
            .iter()
            .chain(info.interfaces.iter().rev())
            .cloned()
            .collect();
        for parent in parents {
            let mut missing = Vec::new();
            crate::enter::collect_unresolved_classes(self.model, &parent, &mut missing);
            for m in missing {
                if let Some(pos) = self.ecj_local {
                    let types = crate::types::Types::new(self.model, &self.sources.syms);
                    let mut d = Diagnostic::error(messages::INDIRECTLY_REFERENCED_MISSING_TYPE)
                        .arg(types.raw_class_name(m))
                        .arg(types.raw_class_name(class));
                    if !tolerate && !crate::find::active() {
                        let file = self.sources.files[self.ecj_unit].file;
                        d = d.at(merapi_span::Span::new(
                            file,
                            merapi_span::TextRange::new(
                                merapi_span::TextSize::from(0),
                                merapi_span::TextSize::from(0),
                            ),
                        ));
                    }
                    let order = (
                        (1u64 << 60) | ((self.ecj_unit as u64) << 32),
                        crate::enter::ECJ_INDIRECT_RESOLUTION,
                        merapi_span::TextSize::from(0),
                        0,
                        String::new(),
                        pos,
                    );
                    self.sources.ecj_indirect_first(m, order, d);
                } else if tolerate || crate::find::active() {
                    self.sources.ecj_indirect_silence(m);
                } else {
                    let types = crate::types::Types::new(self.model, &self.sources.syms);
                    let file = self.sources.files[self.ecj_unit].file;
                    let d = Diagnostic::error(messages::INDIRECTLY_REFERENCED_MISSING_TYPE)
                        .arg(types.raw_class_name(m))
                        .arg(types.raw_class_name(class))
                        .at(merapi_span::Span::new(
                            file,
                            merapi_span::TextRange::new(
                                merapi_span::TextSize::from(0),
                                merapi_span::TextSize::from(0),
                            ),
                        ));
                    self.sources.ecj_indirect_report_once(m, d);
                }
            }
            if let Some(p) = parent.class_id()
                && crate::enter::is_binary_class(self.model, p)
            {
                self.ecj_resolve_parents(p, true);
            }
        }
    }

    fn ecj_visit(&mut self, c: usize) {
        if self.ecj_state[c] != 0 {
            return;
        }
        let saved = (self.ecj_unit, self.ecj_local);
        let classes = self.sources.classes();
        let mut local = None;
        let mut at = Some(c);
        while let Some(i) = at {
            if matches!(classes[i].kind, NestKind::Local | NestKind::Anonymous) {
                local = Some(classes[i].node.range.start());
                break;
            }
            at = classes[i].outer;
        }
        if local.is_some() || self.ecj_local.is_some() {
            self.ecj_unit = classes[c].file;
            self.ecj_local = local;
        }
        self.ecj_visit_class(c);
        (self.ecj_unit, self.ecj_local) = saved;
    }

    fn ecj_visit_class(&mut self, c: usize) {
        self.ecj_state[c] = 1;
        let mut no_problems = true;
        let nodes = supertype_nodes(self.sources, c);
        let (is_class_decl, extends_len) = match self.sources.decl(c) {
            Some(ast::TypeDecl::ClassDecl(d)) => (
                true,
                d.extends_clause().map(|e| e.types().count()).unwrap_or(0),
            ),
            _ => (false, 0),
        };
        for (index, ty) in nodes.into_iter().enumerate() {
            let Some(ct) = class_type(&ty) else {
                continue;
            };
            let want_interface = !is_class_decl || index >= extends_len;
            let res = self.resolve(&ct, c, &mut Vec::new());
            let mut qualifier = ct.qualifier();
            while let Some(q) = qualifier {
                match self.resolve(&q, c, &mut Vec::new()) {
                    Res::Class(owner) => {
                        if self.ecj_state[owner] == 0 {
                            self.ecj_visit_enclosing(owner);
                            self.ecj_visit(owner);
                        }
                        if self.ecj_tag[owner] {
                            self.ecj_tag[c] = true;
                        }
                    }
                    Res::Binary(bid) => {
                        self.ecj_resolve_parents(bid, false);
                        if self.ecj_tag_binaries.contains(&bid) {
                            self.ecj_tag[c] = true;
                        } else {
                            let at = self.ecj_ref_span(c, &ct);
                            let mut stack = rustc_hash::FxHashSet::default();
                            let mut memo = rustc_hash::FxHashMap::default();
                            match self.ecj_detect_binary(
                                c,
                                Res::Binary(bid),
                                at,
                                &mut stack,
                                &mut memo,
                            ) {
                                EcjWalk::Cycle => {
                                    no_problems = false;
                                }
                                EcjWalk::Tagged => {
                                    self.ecj_tag[c] = true;
                                }
                                EcjWalk::Clean | EcjWalk::Partial => {}
                            }
                        }
                    }
                    _ => {}
                }
                qualifier = q.qualifier();
            }
            match res {
                Res::Class(t) => {
                    if want_interface != self.sources.classes()[t].is_interface {
                        no_problems = false;
                    }
                    if !want_interface
                        && self
                            .sources
                            .source_flags(self.model, self.sources.classes()[t].id)
                            .1
                    {
                        no_problems = false;
                        self.ecj_tag[c] = true;
                    }
                    if t == c {
                        self.ecj_tag[c] = true;
                        no_problems = false;
                        let at = self.ecj_ref_span(c, &ct);
                        let arg = self.ecj_readable(c);
                        let d = Diagnostic::error(messages::HIERARCHY_CIRCULARITY_SELF_REFERENCE)
                            .arg(arg)
                            .at(at);
                        self.out.errors.push((c, d));
                    } else if let Some(enc) = self.ecj_active_enclosing(t) {
                        self.ecj_tag[c] = true;
                        self.ecj_tag[enc] = true;
                        no_problems = false;
                        let at = self.ecj_ref_span(c, &ct);
                        let d = if enc == c {
                            let arg = self.ecj_readable(c);
                            Diagnostic::error(messages::HIERARCHY_CIRCULARITY_SELF_REFERENCE)
                                .arg(arg)
                                .at(at)
                        } else {
                            let first = self.ecj_readable(c);
                            let second = self.ecj_readable(enc);
                            Diagnostic::error(messages::HIERARCHY_CIRCULARITY)
                                .arg(first)
                                .arg(second)
                                .at(at)
                        };
                        self.out.errors.push((c, d));
                    } else if self.ecj_state[t] == 1 {
                        self.ecj_tag[c] = true;
                        self.ecj_tag[t] = true;
                        no_problems = false;
                        let at = self.ecj_ref_span(c, &ct);
                        let first = self.ecj_readable(c);
                        let second = self.ecj_readable(t);
                        let d = Diagnostic::error(messages::HIERARCHY_CIRCULARITY)
                            .arg(first)
                            .arg(second)
                            .at(at);
                        self.out.errors.push((c, d));
                    } else {
                        self.ecj_visit_enclosing(t);
                        self.ecj_visit(t);
                        if self.ecj_tag[t] {
                            self.ecj_tag[c] = true;
                        }
                    }
                }
                Res::Binary(b) => {
                    self.ecj_resolve_parents(b, false);
                    if let Ok(info) = self.model.complete(b)
                        && want_interface != info.is_interface()
                    {
                        no_problems = false;
                    }
                    if !want_interface && self.sources.source_flags(self.model, b).1 {
                        no_problems = false;
                        self.ecj_tag[c] = true;
                    }
                    let at = self.ecj_ref_span(c, &ct);
                    let mut stack = rustc_hash::FxHashSet::default();
                    let mut memo = rustc_hash::FxHashMap::default();
                    match self.ecj_detect_binary(c, Res::Binary(b), at, &mut stack, &mut memo) {
                        EcjWalk::Cycle => {
                            no_problems = false;
                        }
                        EcjWalk::Tagged => {
                            self.ecj_tag[c] = true;
                        }
                        EcjWalk::Clean | EcjWalk::Partial => {}
                    }
                }
                Res::Package(_) | Res::Other => {
                    self.ecj_tag[c] = true;
                    no_problems = false;
                    if let Some(q) = ct.qualifier()
                        && let Res::Class(owner) = self.resolve(&q, c, &mut Vec::new())
                        && self.ecj_state[owner] == 0
                    {
                        self.ecj_visit_enclosing(owner);
                        self.ecj_visit(owner);
                    }
                    if let Some(q) = ct.qualifier()
                        && let Res::Class(owner) = self.resolve(&q, c, &mut Vec::new())
                        && self.ecj_state[owner] == 1
                    {
                        self.ecj_tag[owner] = true;
                        let at = self.ecj_ref_span(c, &ct);
                        let d = if owner == c {
                            let arg = self.ecj_readable(c);
                            Diagnostic::error(messages::HIERARCHY_CIRCULARITY_SELF_REFERENCE)
                                .arg(arg)
                                .at(at)
                        } else {
                            let first = self.ecj_readable(c);
                            let second = self.ecj_readable(owner);
                            Diagnostic::error(messages::HIERARCHY_CIRCULARITY)
                                .arg(first)
                                .arg(second)
                                .at(at)
                        };
                        self.out.errors.push((c, d));
                    }
                }
            }
        }
        self.ecj_state[c] = 2;
        if no_problems && self.ecj_tag[c] {
            let at = self.sources.decl(c).and_then(|decl| {
                let token = decl_name(&decl)?;
                let class = &self.sources.classes()[c];
                let file = self.sources.files[class.file].file;
                Some(token_span(file, &token))
            });
            if let Some(at) = at {
                let arg = self.sources.classes()[c].simple_name.to_string();
                let d = Diagnostic::error(messages::HIERARCHY_HAS_PROBLEMS)
                    .arg(arg)
                    .at(at);
                self.out.errors.push((c, d));
            }
        }
    }
}

impl Sources {
    pub(crate) fn compute_cycles(&self, model: &Model) -> Cycles {
        let n = self.classes().len();
        let mut checker = Checker {
            imports: Default::default(),
            sources: self,
            model,
            acyclic: vec![false; n],
            erroneous: vec![false; n],
            state: vec![0; n],
            file_state: vec![0; self.files.len()],
            frames: Vec::new(),
            appended: vec![Vec::new(); n],
            seen: Vec::new(),
            binaries: Vec::new(),
            acyclic_binaries: rustc_hash::FxHashSet::default(),
            erroneous_binaries: rustc_hash::FxHashSet::default(),
            error_found: false,
            partial: false,
            ecj_state: vec![0; n],
            ecj_tag: vec![false; n],
            ecj_tag_binaries: rustc_hash::FxHashSet::default(),
            ecj_parents_resolved: rustc_hash::FxHashSet::default(),
            ecj_unit: 0,
            ecj_local: None,
            out: Cycles {
                qualifier_order: Default::default(),
                inherited_interfaces: Default::default(),
                cyclic: vec![false; n],
                bad_supertype: vec![false; n],
                erroneous: vec![false; n],
                errors: Vec::new(),
                ecj_cycle_refs: rustc_hash::FxHashSet::default(),
                javac_erroneous_refs: rustc_hash::FxHashSet::default(),
            },
        };
        for c in 0..n {
            if self.classes()[c].kind == NestKind::Local {
                let _read = self.local_enter_unit(model, c);
                checker.complete_hierarchy(c);
            } else if self.classes()[c].kind != NestKind::Anonymous {
                let _read = merapi_model::ReadUnit::enter_phase(model, 2, c);
                checker.complete_hierarchy(c);
            }
        }
        if self.options.ecj.active {
            let classes = self.classes();
            let mut placed = vec![false; n];
            let mut order: Vec<usize> = Vec::with_capacity(n);
            let mut stack: Vec<usize> = Vec::new();
            for c in (0..n).rev() {
                if classes[c].kind == NestKind::Top {
                    stack.push(c);
                }
            }
            while let Some(c) = stack.pop() {
                if placed[c] {
                    continue;
                }
                placed[c] = true;
                order.push(c);
                let mut members = classes[c].members.clone();
                members.sort_by(|&a, &b| {
                    let na = classes[a].simple_name.to_string();
                    let nb = classes[b].simple_name.to_string();
                    na.encode_utf16().cmp(nb.encode_utf16())
                });
                for m in members.into_iter().rev() {
                    stack.push(m);
                }
            }
            for (c, is_placed) in placed.iter().enumerate() {
                if !is_placed {
                    order.push(c);
                }
            }
            for c in order {
                checker.ecj_unit = self.classes()[c].file;
                checker.ecj_local = None;
                if self.classes()[c].kind == NestKind::Local {
                    let _read = self.local_enter_unit(model, c);
                    checker.ecj_visit(c);
                } else if self.classes()[c].kind != NestKind::Anonymous {
                    let _read = merapi_model::ReadUnit::enter_phase(model, 2, c);
                    checker.ecj_visit(c);
                }
            }
            let refs: Vec<(usize, merapi_span::TextSize)> = checker
                .out
                .errors
                .iter()
                .filter(|(_, d)| {
                    d.key == messages::HIERARCHY_CIRCULARITY
                        || d.key == messages::HIERARCHY_CIRCULARITY_SELF_REFERENCE
                })
                .filter_map(|(index, d)| {
                    d.primary
                        .as_ref()
                        .map(|label| (*index, label.span.range.start()))
                })
                .collect();
            checker.out.ecj_cycle_refs.extend(refs);
        }
        checker.out
    }
}
