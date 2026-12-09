use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Model};
use merapi_span::Symbol;
use merapi_syntax::ast::{self, AstNode};

use crate::enter::{NestKind, Sources, decl_keyword_pos, node_span};
use crate::messages;

#[derive(Default)]
pub struct Cycles {
    pub cyclic: Vec<bool>,
    pub errors: Vec<(usize, Diagnostic)>,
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
    state: Vec<u8>,
    file_state: Vec<u8>,
    seen: Vec<usize>,
    binaries: Vec<ClassId>,
    error_found: bool,
    out: Cycles,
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

    fn global(&self, ctx: usize, name: &str) -> Res {
        let file_index = self.sources.classes()[ctx].file;
        let file = &self.sources.files[file_index];
        let package = file.package.as_str();
        let imports = self.imports(file_index);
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
                        res = self.member(&res, seg, ctx, &mut Vec::new());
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
                let owner = self.import_owner(ctx, file_index, &import.texts);
                if matches!(owner, Res::Class(_) | Res::Binary(_))
                    && let found @ (Res::Class(_) | Res::Binary(_)) =
                        self.member(&owner, name, ctx, &mut Vec::new())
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
        if let Some(c) = self
            .sources
            .find(self.model, file_index, &format!("java/lang/{name}"))
        {
            return self.of(Some(c));
        }
        Res::Package(name.to_string())
    }

    fn import_owner(&self, ctx: usize, file_index: usize, texts: &[String]) -> Res {
        for k in (1..=texts.len()).rev() {
            if let Some(c) = self
                .sources
                .find(self.model, file_index, &texts[..k].join("/"))
            {
                let mut res = self.of(Some(c));
                for seg in &texts[k..] {
                    res = self.member(&res, seg, ctx, &mut Vec::new());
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
        self.global(ctx, name)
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

    fn check_symbol(&mut self, res: &Res) {
        match res {
            Res::Class(i) => self.check_class(*i),
            Res::Binary(c) => self.check_binary(*c),
            _ => {}
        }
    }

    fn scan_class_type(&mut self, ct: &ast::ClassType, ctx: usize) -> Res {
        let Some(name) = class_type_name(ct) else {
            return Res::Other;
        };
        let res = match ct.qualifier() {
            Some(q) => {
                let owner = self.scan_class_type(&q, ctx);
                self.member(&owner, &name, ctx, &mut Vec::new())
            }
            None => self.simple(ctx, &name, &mut Vec::new()),
        };
        self.check_symbol(&res);
        res
    }

    fn check_binary(&mut self, c: ClassId) {
        if self.binaries.contains(&c) || self.binaries.len() > 256 {
            return;
        }
        self.binaries.push(c);
        for sup in self.supertypes(&Res::Binary(c), &mut Vec::new()) {
            self.check_symbol(&sup);
        }
        self.binaries.pop();
    }

    fn check_class(&mut self, c: usize) {
        if self.acyclic[c] {
            return;
        }
        if let Some(start) = self.seen.iter().position(|&s| s == c) {
            self.error_found = true;
            let class = &self.sources.classes()[c];
            if let Some(decl) = self.sources.decl(c) {
                let file = self.sources.files[class.file].file;
                let at = node_span(file, decl_keyword_pos(&decl), decl.syntax());
                let d = Diagnostic::error(messages::CYCLIC_INHERITANCE)
                    .arg(self.display(c))
                    .at(at);
                self.out.errors.push((c, d));
            }
            for &s in &self.seen[start..] {
                self.out.cyclic[s] = true;
                self.acyclic[s] = true;
            }
            return;
        }
        self.seen.push(c);
        let binaries = std::mem::take(&mut self.binaries);
        for t in supertype_nodes(self.sources, c) {
            if let Some(ct) = class_type(&t) {
                self.scan_class_type(&ct, c);
            }
        }
        self.binaries = binaries;
        let class = &self.sources.classes()[c];
        if class.kind == NestKind::Member
            && let Some(o) = class.outer
        {
            self.check_class(o);
        }
        self.seen.pop();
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
                if let Res::Class(owner) = self.import_owner(ctx, file_index, texts) {
                    let owner_file = classes[owner].file;
                    if owner_file != file_index && self.file_state[owner_file] == 0 {
                        for (c, class) in classes.iter().enumerate() {
                            if class.file == owner_file && class.kind != NestKind::Anonymous {
                                self.ensure(c);
                            }
                        }
                    }
                }
            }
        }
        self.file_state[file_index] = 2;
    }

    fn ensure(&mut self, c: usize) {
        if self.state[c] != 0 {
            return;
        }
        self.ensure_static_import_owners(self.sources.classes()[c].file);
        if self.state[c] != 0 {
            return;
        }
        self.state[c] = 1;
        for q in self.qualifier_classes(c) {
            self.ensure(q);
        }
        if !self.acyclic[c] {
            self.error_found = false;
            self.seen.clear();
            self.binaries.clear();
            self.check_class(c);
            if !self.error_found {
                self.acyclic[c] = true;
            }
        }
        self.state[c] = 2;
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
            state: vec![0; n],
            file_state: vec![0; self.files.len()],
            seen: Vec::new(),
            binaries: Vec::new(),
            error_found: false,
            out: Cycles {
                cyclic: vec![false; n],
                errors: Vec::new(),
            },
        };
        for c in 0..n {
            if self.classes()[c].kind == NestKind::Local {
                let _read = self.local_enter_unit(model, c);
                checker.ensure(c);
            } else if self.classes()[c].kind != NestKind::Anonymous {
                let _read = merapi_model::ReadUnit::enter_phase(model, 2, c);
                checker.ensure(c);
            }
        }
        checker.out
    }
}
