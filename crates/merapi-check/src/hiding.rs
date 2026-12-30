use merapi_diag::Diagnostic;
use merapi_model::{ClassId, FieldId, FieldLookup, Flags, Model, Type};
use merapi_span::{Span, Symbol, TextRange, TextSize};

use merapi_syntax::SyntaxKind;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::{Attr, ClassCx};
use crate::ecj_messages as em;
use crate::enter::{Lookup, MethodSource, NestKind, Sources, is_class_level};
use crate::ir::VarKind;
use crate::unused::Short;

enum Hidden {
    Local,
    Field(ClassId, FieldId),
}

impl Attr<'_, '_> {
    fn field_valid(&self, f: FieldId, instance: bool) -> bool {
        self.model()
            .field(f)
            .is_some_and(|i| i.flags.contains(Flags::STATIC) || instance)
    }

    fn hidden_in_outers(
        &self,
        name: Symbol,
        mut instance: impl FnMut(bool) -> bool,
    ) -> Option<Hidden> {
        for level in &self.cx.outers {
            if level.locals.iter().any(|l| l.name == name) {
                return Some(Hidden::Local);
            }
            match self
                .lookup_accessible_field(level.class, name.as_str(), level.class)
                .0
            {
                FieldLookup::Found(f) => {
                    return self
                        .field_valid(f, instance(level.instance && !level.early))
                        .then_some(Hidden::Field(level.class, f));
                }
                FieldLookup::Ambiguous(..) => return None,
                FieldLookup::NotFound => {}
            }
        }
        None
    }

    fn hidden_variable(&self, name: Symbol) -> Option<Hidden> {
        if !self.class_header {
            match self
                .lookup_accessible_field(self.cx.class, name.as_str(), self.cx.class)
                .0
            {
                FieldLookup::Found(f) => {
                    return self
                        .field_valid(f, !self.is_static)
                        .then_some(Hidden::Field(self.cx.class, f));
                }
                FieldLookup::Ambiguous(..) => return None,
                FieldLookup::NotFound => {}
            }
        }
        let is_static = self.is_static;
        self.hidden_in_outers(name, |instance| instance && !is_static)
    }

    fn field_owner_name(&self, site: ClassId, f: FieldId) -> String {
        let short = Short(self.model());
        if f.class == site {
            return short.short_class(site);
        }
        let this = if site == self.cx.class {
            self.cx.this_type.clone()
        } else {
            self.cx
                .outers
                .iter()
                .find(|l| l.class == site)
                .map_or(Type::Error, |l| l.this_type.clone())
        };
        match self.types().mt.and_then(|mt| mt.as_super(&this, f.class)) {
            Some(t @ Type::Class(_)) => short.short_type(&t),
            _ => short.short_class(f.class),
        }
    }

    pub(crate) fn ecj_site_name(&self, site: &Type, class: ClassId) -> String {
        if !self.cx.sources.options.ecj.active {
            return self.types().class_symbol(class);
        }
        let short = Short(self.model());
        let shown = short.short_type(site);
        if !shown.is_empty() {
            return shown;
        }
        short.short_class(class)
    }

    pub(crate) fn check_local_hiding(&self, name: Symbol, kind: VarKind, pos: TextSize) {
        let checks = self.cx.sources.options.ecj;
        if !checks.local_hiding || name.as_str() == "_" || self.lookup_local(name).is_some() {
            return;
        }
        let parameter = matches!(
            kind,
            VarKind::Param | VarKind::CatchParam | VarKind::MultiCatchParam
        );
        let d = match self.hidden_variable(name) {
            None => return,
            Some(Hidden::Local) => Diagnostic::warning(if parameter {
                em::ARGUMENT_HIDING_LOCAL
            } else {
                em::LOCAL_HIDING_LOCAL
            })
            .arg(name.as_str()),
            Some(Hidden::Field(site, f)) => {
                if self.method_params {
                    let model = self.model();
                    let record_component = model
                        .field(f)
                        .is_some_and(|i| !i.flags.contains(Flags::STATIC))
                        && model
                            .complete(f.class)
                            .is_ok_and(|c| c.flags.contains(Flags::RECORD));
                    let (kind, owner) = self.owner_desc();
                    let canonical = record_component && kind == "constructor";
                    let special = kind == "constructor" || owner.starts_with("set");
                    if canonical || !checks.special_param_hiding && special && !record_component {
                        return;
                    }
                }
                Diagnostic::warning(if parameter {
                    em::ARGUMENT_HIDING_FIELD
                } else {
                    em::LOCAL_HIDING_FIELD
                })
                .arg(name.as_str())
                .arg(self.field_owner_name(site, f))
            }
        };
        let at = Span::new(self.cx.file, self.name_range(pos, name.as_str()));
        self.cx.sources.ecj_warn(d.at(at));
    }

    pub(crate) fn check_field_hiding(&self, field: FieldId, at: Span) {
        if !self.cx.sources.options.ecj.field_hiding {
            return;
        }
        let model = self.model();
        let Some(info) = model.field(field) else {
            return;
        };
        let name = info.name;
        if self.serial_exempt(field) {
            return;
        }
        let short = Short(model);
        let me = short.short_class(self.cx.class);
        let superclass = model
            .complete(self.cx.class)
            .ok()
            .and_then(|c| c.superclass_id());
        if let Some(sup) = superclass
            && let FieldLookup::Found(f) = self
                .lookup_accessible_field(sup, name.as_str(), self.cx.class)
                .0
        {
            let d = Diagnostic::warning(em::FIELD_HIDING_FIELD)
                .arg(me)
                .arg(name.as_str())
                .arg(self.field_owner_name(self.cx.class, f));
            self.cx.sources.ecj_warn(d.at(at));
            return;
        }
        let d = match self.hidden_in_outers(name, |instance| instance) {
            None => return,
            Some(Hidden::Local) => Diagnostic::warning(em::FIELD_HIDING_LOCAL)
                .arg(me)
                .arg(name.as_str()),
            Some(Hidden::Field(site, f)) => Diagnostic::warning(em::FIELD_HIDING_FIELD)
                .arg(me)
                .arg(name.as_str())
                .arg(self.field_owner_name(site, f)),
        };
        self.cx.sources.ecj_warn(d.at(at));
    }

    fn serial_exempt(&self, field: FieldId) -> bool {
        let model = self.model();
        let Some(info) = model.field(field) else {
            return false;
        };
        let flags = Flags(Flags::STATIC.0 | Flags::PRIVATE.0 | Flags::FINAL.0);
        if !info.flags.contains(flags) {
            return false;
        }
        let shape = match info.name.as_str() {
            "serialVersionUID" => {
                matches!(info.ty, Type::Primitive(merapi_model::PrimitiveType::Long))
            }
            "serialPersistentFields" => matches!(&info.ty, Type::Array(e)
                if e.class_id().is_some_and(|c| model.class_name(c).as_str() == "java/io/ObjectStreamField")),
            _ => false,
        };
        shape
            && self.types().mt.is_some_and(|mt| {
                mt.closure(&self.cx.this_type).iter().any(|t| {
                    t.class_id()
                        .is_some_and(|c| model.class_name(c).as_str() == "java/io/Serializable")
                })
            })
    }
}

pub(crate) fn check_type_parameter_hiding(
    cx: &ClassCx<'_>,
    class_node: &SyntaxNode,
    members: &[ast::Member],
) {
    if !cx.sources.options.ecj.type_hiding {
        return;
    }
    let class_static = cx.info.flags.contains(Flags::STATIC)
        || !matches!(
            cx.info.nesting,
            merapi_model::Nesting::Member { .. }
                | merapi_model::Nesting::Local { .. }
                | merapi_model::Nesting::Anonymous { .. }
        );
    let class_params = class_node.children().find_map(ast::TypeParameters::cast);
    check_params(cx, class_node, class_params, class_static);
    for member in members {
        let (node, is_static) = match member {
            ast::Member::MethodDecl(m) => (
                m.syntax(),
                m.modifiers()
                    .is_some_and(|mods| mods.has(merapi_syntax::SyntaxKind::STATIC_KW)),
            ),
            ast::Member::ConstructorDecl(c) => (c.syntax(), false),
            _ => continue,
        };
        let params = node.children().find_map(ast::TypeParameters::cast);
        check_params(cx, node, params, is_static);
    }
}

fn check_params(
    cx: &ClassCx<'_>,
    decl: &SyntaxNode,
    params: Option<ast::TypeParameters>,
    static_context: bool,
) {
    let Some(params) = params else {
        return;
    };
    let short = Short(cx.model);
    for p in params.params() {
        let Some(tok) = p.name() else {
            continue;
        };
        let name = ast::token_name(&tok);
        if name == "_" && cx.sources.options.source >= 22 {
            continue;
        }
        let hidden = match cx.scope.lookup_type_in_scope(&name, decl) {
            Lookup::Found(c) if implicit_class(cx.sources, c) => continue,
            Lookup::Found(c) => short.short_class(c),
            Lookup::TypeVar(v, false) if !static_context => short.type_var_name(v),
            _ => continue,
        };
        cx.sources.ecj_warn(
            Diagnostic::warning(em::TYPE_PARAMETER_HIDING)
                .arg(name.to_string())
                .arg(hidden)
                .at(Span::new(cx.file, tok.text_range())),
        );
    }
}

#[derive(Clone)]
enum Visible {
    None,
    Invalid,
    Found(ClassId),
    ClassParam(ClassId, Symbol),
    MethodParam(ClassId, SyntaxNode),
}

enum Seg {
    Method {
        node: SyntaxNode,
        owner: Option<ClassId>,
    },
    Class {
        index: usize,
        id: ClassId,
        in_header: bool,
        static_only: bool,
    },
}

#[derive(Clone)]
enum LocalKind {
    None,
    Duplicate,
    HidingType(ClassId),
    ClassParam(ClassId),
    MethodParam(ClassId, SyntaxNode),
    Enclosing,
}

struct LocalInfo {
    kind: LocalKind,
    enclosing: bool,
}

fn prior_local_type(node: &SyntaxNode, name: &str) -> bool {
    let name_of = |n: &SyntaxNode| {
        ast::TypeDecl::cast(n.clone())
            .and_then(|d| crate::enter::decl_name(&d))
            .map(|t| ast::token_name(&t).to_string())
    };
    let begin = node.text_range().start();
    let mut current = node.clone();
    while let Some(parent) = current.parent() {
        if matches!(
            parent.kind(),
            SyntaxKind::CLASS_BODY | SyntaxKind::ENUM_BODY | SyntaxKind::COMPILATION_UNIT
        ) {
            break;
        }
        if parent.children().any(|c| {
            c.text_range().end() <= begin
                && crate::enter::class_decl_kind(c.kind())
                && name_of(&c).as_deref() == Some(name)
        }) {
            return true;
        }
        current = parent;
    }
    false
}

fn segments(sources: &Sources, file_index: usize, node: &SyntaxNode) -> Vec<Seg> {
    let mut segs = Vec::new();
    let mut prev = node.clone();
    let mut pending_static = false;
    for anc in node.ancestors().skip(1) {
        match anc.kind() {
            SyntaxKind::METHOD_DECL
            | SyntaxKind::CONSTRUCTOR_DECL
            | SyntaxKind::COMPACT_CONSTRUCTOR_DECL => {
                segs.push(Seg::Method {
                    node: anc.clone(),
                    owner: None,
                });
                if anc
                    .children()
                    .find_map(ast::Modifiers::cast)
                    .is_some_and(|m| m.has(SyntaxKind::STATIC_KW))
                {
                    pending_static = true;
                }
            }
            SyntaxKind::FIELD_DECL => {
                let in_interface = anc.parent().and_then(|b| b.parent()).is_some_and(|c| {
                    matches!(
                        c.kind(),
                        SyntaxKind::INTERFACE_DECL | SyntaxKind::ANNOTATION_TYPE_DECL
                    )
                });
                if in_interface
                    || anc
                        .children()
                        .find_map(ast::Modifiers::cast)
                        .is_some_and(|m| m.has(SyntaxKind::STATIC_KW))
                {
                    pending_static = true;
                }
            }
            SyntaxKind::INITIALIZER => {
                if ast::Initializer::cast(anc.clone()).is_some_and(|i| i.is_static()) {
                    pending_static = true;
                }
            }
            _ if is_class_level(&anc) => {
                if let Some(idx) = sources.class_at(file_index, &anc) {
                    let in_header = !matches!(
                        prev.kind(),
                        SyntaxKind::CLASS_BODY | SyntaxKind::ENUM_BODY | SyntaxKind::RECORD_HEADER
                    ) && !matches!(
                        anc.kind(),
                        SyntaxKind::CLASS_BODY | SyntaxKind::COMPILATION_UNIT
                    );
                    segs.push(Seg::Class {
                        index: idx,
                        id: sources.classes()[idx].id,
                        in_header,
                        static_only: pending_static,
                    });
                    if sources.classes()[idx].static_ctx {
                        pending_static = true;
                    }
                }
            }
            _ => {}
        }
        prev = anc;
    }
    for i in 0..segs.len() {
        if matches!(segs[i], Seg::Method { .. }) {
            let owner = segs[i + 1..].iter().find_map(|s| match s {
                Seg::Class { id, .. } => Some(*id),
                Seg::Method { .. } => None,
            });
            if let Seg::Method { owner: o, .. } = &mut segs[i] {
                *o = owner;
            }
        }
    }
    segs
}

fn seg_visible(sources: &Sources, model: &Model, seg: &Seg, name: &str, sym: Symbol) -> Visible {
    match seg {
        Seg::Method { node, owner } => {
            let Some(owner) = owner else {
                return Visible::None;
            };
            let named = node
                .children()
                .find_map(ast::TypeParameters::cast)
                .is_some_and(|tps| {
                    tps.params()
                        .any(|p| p.name().is_some_and(|t| &*ast::token_name(&t) == name))
                });
            if named {
                Visible::MethodParam(*owner, node.clone())
            } else {
                Visible::None
            }
        }
        Seg::Class {
            index,
            id,
            in_header,
            static_only,
        } => {
            if !in_header
                && let Some(c) = sources.member_classes_named(*index, sym)
                && !member_collides_with_enclosing(sources, *index, sym)
            {
                return Visible::Found(c);
            }
            if sources.class_vars(*index).iter().any(|(n, _)| *n == sym) {
                return if *static_only {
                    Visible::Invalid
                } else {
                    Visible::ClassParam(*id, sources.classes()[*index].simple_name)
                };
            }
            if !in_header && let Some(c) = sources.find_member_type(model, *id, name) {
                return Visible::Found(c);
            }
            if sources.classes()[*index].simple_name == sym {
                return Visible::Found(*id);
            }
            Visible::None
        }
    }
}

pub(crate) fn member_collides_with_enclosing(
    sources: &Sources,
    declaring_index: usize,
    sym: Symbol,
) -> bool {
    let mut cur = Some(declaring_index);
    for _ in 0..64 {
        let Some(i) = cur else {
            break;
        };
        if sources.classes()[i].simple_name == sym {
            return true;
        }
        cur = sources.classes()[i].outer;
    }
    false
}

fn global_visible(sources: &Sources, model: &Model, file_index: usize, sym: Symbol) -> Visible {
    if let Some(&c) = sources.scope(model, file_index).single.get(&sym) {
        return Visible::Found(c);
    }
    let tops: Vec<usize> = sources.files[file_index]
        .classes
        .iter()
        .copied()
        .filter(|&i| sources.classes()[i].kind == NestKind::Top)
        .collect();
    for &i in &tops {
        if sources.classes()[i].simple_name == sym {
            return Visible::Found(sources.classes()[i].id);
        }
    }
    Visible::None
}

fn resolve_from(
    sources: &Sources,
    model: &Model,
    segs: &[Seg],
    from: usize,
    file_index: usize,
    name: &str,
    sym: Symbol,
) -> Visible {
    for seg in &segs[from.min(segs.len())..] {
        let v = seg_visible(sources, model, seg, name, sym);
        if !matches!(v, Visible::None) {
            return v;
        }
    }
    global_visible(sources, model, file_index, sym)
}

fn defined_in_type(segs: &[Seg], from: usize, c: ClassId) -> bool {
    segs[from.min(segs.len())..]
        .iter()
        .any(|s| matches!(s, Seg::Class { id, .. } if *id == c))
}

fn same_unit(sources: &Sources, model: &Model, file_index: usize, c: ClassId) -> bool {
    let mut cur = c;
    for _ in 0..64 {
        let Ok(info) = model.complete(cur) else {
            return false;
        };
        match info.nesting {
            merapi_model::Nesting::TopLevel => break,
            merapi_model::Nesting::Member { outer } => cur = outer,
            merapi_model::Nesting::Local { enclosing }
            | merapi_model::Nesting::Anonymous { enclosing } => cur = enclosing,
        }
    }
    sources.class_index(cur).is_some_and(|i| {
        sources.classes()[i].file == file_index && sources.classes()[i].kind == NestKind::Top
    })
}

fn enclosing_collision(
    sources: &Sources,
    model: &Model,
    segs: &[Seg],
    original: &Visible,
    file_index: usize,
    name: &str,
    sym: Symbol,
) -> bool {
    let declaring_matches = matches!(original, Visible::ClassParam(_, simple) if *simple == sym);
    for from in 0..=segs.len() {
        match resolve_from(sources, model, segs, from, file_index, name, sym) {
            Visible::ClassParam(..) | Visible::MethodParam(..) => {
                if declaring_matches {
                    return true;
                }
            }
            Visible::Invalid => {}
            Visible::Found(c) => {
                if defined_in_type(segs, from, c) {
                    return true;
                }
            }
            Visible::None => break,
        }
    }
    false
}

fn analyse_local(
    sources: &Sources,
    model: &Model,
    file_index: usize,
    node: &SyntaxNode,
    name: &str,
    sym: Symbol,
) -> LocalInfo {
    let none = LocalInfo {
        kind: LocalKind::None,
        enclosing: false,
    };
    if prior_local_type(node, name) {
        return LocalInfo {
            kind: LocalKind::Duplicate,
            enclosing: false,
        };
    }
    let segs = segments(sources, file_index, node);
    if let Some(c) = enclosing_local_type(sources, file_index, node, name) {
        if defined_in_type(&segs, 0, c) {
            return LocalInfo {
                kind: LocalKind::Enclosing,
                enclosing: true,
            };
        }
        return LocalInfo {
            kind: LocalKind::HidingType(c),
            enclosing: false,
        };
    }
    match resolve_from(sources, model, &segs, 0, file_index, name, sym) {
        Visible::None | Visible::Invalid => none,
        Visible::ClassParam(class, simple) => LocalInfo {
            enclosing: enclosing_collision(
                sources,
                model,
                &segs,
                &Visible::ClassParam(class, simple),
                file_index,
                name,
                sym,
            ),
            kind: LocalKind::ClassParam(class),
        },
        Visible::MethodParam(owner, method) => {
            let original = Visible::MethodParam(owner, method.clone());
            LocalInfo {
                enclosing: enclosing_collision(
                    sources, model, &segs, &original, file_index, name, sym,
                ),
                kind: LocalKind::MethodParam(owner, method),
            }
        }
        Visible::Found(c) => {
            if defined_in_type(&segs, 0, c) {
                if implicit_class(sources, c) {
                    none
                } else {
                    LocalInfo {
                        kind: LocalKind::Enclosing,
                        enclosing: true,
                    }
                }
            } else if same_unit(sources, model, file_index, c) {
                LocalInfo {
                    kind: LocalKind::HidingType(c),
                    enclosing: false,
                }
            } else {
                none
            }
        }
    }
}

fn enclosing_local_type(
    sources: &Sources,
    file_index: usize,
    node: &SyntaxNode,
    name: &str,
) -> Option<ClassId> {
    let begin = node.text_range().start();
    let node_range = node.text_range();
    let mut found: Option<(u32, TextSize, ClassId)> = None;
    for (index, info) in sources.classes().iter().enumerate() {
        if info.kind != NestKind::Local
            || info.file != file_index
            || info.simple_name.as_str() != name
        {
            continue;
        }
        let Some(decl) = sources.class_node(index) else {
            continue;
        };
        let start = decl.text_range().start();
        if start >= begin || decl.text_range() == node_range {
            continue;
        }
        let Some(scope) = decl
            .ancestors()
            .skip(1)
            .find(|n| matches!(n.kind(), SyntaxKind::BLOCK | SyntaxKind::SWITCH_GROUP))
        else {
            continue;
        };
        let range = scope.text_range();
        if !range.contains_range(node_range) {
            continue;
        }
        let len = u32::from(range.end() - range.start());
        if found.is_none_or(|(best_len, best_start, _)| {
            len < best_len || len == best_len && start > best_start
        }) {
            found = Some((len, start, info.id));
        }
    }
    found.map(|(_, _, id)| id)
}

fn method_desc(
    sources: &Sources,
    model: &Model,
    owner: ClassId,
    method: &SyntaxNode,
) -> (String, String) {
    let name = ast::MethodDecl::cast(method.clone())
        .and_then(|m| m.name())
        .or_else(|| ast::ConstructorDecl::cast(method.clone()).and_then(|d| d.name()))
        .or_else(|| ast::CompactConstructorDecl::cast(method.clone()).and_then(|d| d.name()))
        .map(|t| ast::token_name(&t).to_string())
        .unwrap_or_default();
    let short = Short(model);
    let params = (|| {
        let owner_idx = sources.class_index(owner)?;
        let member = sources
            .members(owner_idx)
            .iter()
            .position(|m| m.syntax().text_range() == method.text_range())?;
        let mi = sources
            .header(model, owner_idx)?
            .methods
            .iter()
            .position(|m| matches!(m, MethodSource::Declared { member: x } if *x == member))?;
        let minfo = model.complete(owner).ok()?.methods.get(mi)?;
        let parts: Vec<String> = minfo
            .params
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if minfo.is_varargs()
                    && i + 1 == minfo.params.len()
                    && let Type::Array(e) = t
                {
                    return format!("{}...", short.short_type(e));
                }
                short.short_type(t)
            })
            .collect();
        Some(parts.join(", "))
    })()
    .unwrap_or_default();
    (name, params)
}

pub(crate) fn check_local_type_hiding(cx: &ClassCx<'_>) {
    if !cx.sources.options.ecj.active {
        return;
    }
    let Some(node) = cx.sources.class_node(cx.index) else {
        return;
    };
    let Some(decl) = ast::TypeDecl::cast(node.clone()) else {
        return;
    };
    let Some(name_tok) = crate::enter::decl_name(&decl) else {
        return;
    };
    let name = ast::token_name(&name_tok).to_string();
    let info = analyse_local(
        cx.sources,
        cx.model,
        cx.scope.file_index,
        &node,
        &name,
        Symbol::intern(&name),
    );
    let at = Span::new(cx.file, name_tok.text_range());
    let unnamed = name == "_" && cx.sources.options.source >= 22;
    let warn = cx.sources.options.ecj.type_hiding && !unnamed;
    let short = Short(cx.model);
    let enclosing = |cx: &ClassCx<'_>| {
        cx.sources.ecj_warn(
            Diagnostic::error(em::HIDING_ENCLOSING_TYPE)
                .arg(name.to_string())
                .at(at),
        );
    };
    match info.kind {
        LocalKind::ClassParam(class) => {
            if warn {
                cx.sources.ecj_warn(
                    Diagnostic::warning(em::TYPE_HIDING_TYPE_PARAMETER_FROM_TYPE)
                        .arg(name.to_string())
                        .arg(name.to_string())
                        .arg(short.short_class(class))
                        .at(at),
                );
            }
            if info.enclosing {
                enclosing(cx);
            }
        }
        LocalKind::MethodParam(owner, method) => {
            if warn {
                let (method_name, params) = method_desc(cx.sources, cx.model, owner, &method);
                cx.sources.ecj_warn(
                    Diagnostic::warning(em::TYPE_HIDING_TYPE_PARAMETER_FROM_METHOD)
                        .arg(name.to_string())
                        .arg(name.to_string())
                        .arg(method_name)
                        .arg(params)
                        .arg(short.short_class(owner))
                        .at(at),
                );
            }
            if info.enclosing {
                enclosing(cx);
            }
        }
        LocalKind::HidingType(c) => {
            if warn {
                cx.sources.ecj_warn(
                    Diagnostic::warning(em::TYPE_HIDING_TYPE)
                        .arg(name.to_string())
                        .arg(short.short_class(c))
                        .at(at),
                );
            }
        }
        LocalKind::Enclosing => enclosing(cx),
        LocalKind::None | LocalKind::Duplicate => {}
    }
}

fn implicit_class(sources: &Sources, id: ClassId) -> bool {
    sources.class_index(id).is_some_and(|i| {
        sources
            .class_node(i)
            .is_some_and(|n| n.kind() == SyntaxKind::COMPILATION_UNIT)
    })
}

pub(crate) fn check_member_enclosing_collision(cx: &ClassCx<'_>) {
    if !cx.sources.options.ecj.active {
        return;
    }
    let Some(outer) = cx.sources.classes()[cx.index].outer else {
        return;
    };
    if cx
        .sources
        .class_node(outer)
        .is_some_and(|n| n.kind() == SyntaxKind::COMPILATION_UNIT)
    {
        return;
    }
    let Some(node) = cx.sources.class_node(cx.index) else {
        return;
    };
    let Some(decl) = ast::TypeDecl::cast(node) else {
        return;
    };
    let Some(name_tok) = crate::enter::decl_name(&decl) else {
        return;
    };
    let name = ast::token_name(&name_tok).to_string();
    if member_collides_with_enclosing(cx.sources, outer, Symbol::intern(&name)) {
        cx.sources.ecj_warn(
            Diagnostic::error(em::HIDING_ENCLOSING_TYPE)
                .arg(name)
                .at(Span::new(cx.file, name_tok.text_range())),
        );
    }
}

fn collision_scope(node: &SyntaxNode) -> TextRange {
    let mut class_scope = None;
    let mut in_lambda = false;
    for anc in node.ancestors().skip(1) {
        if anc.kind() == SyntaxKind::LAMBDA_EXPR {
            in_lambda = true;
        }
        if !in_lambda
            && matches!(
                anc.kind(),
                SyntaxKind::METHOD_DECL
                    | SyntaxKind::CONSTRUCTOR_DECL
                    | SyntaxKind::COMPACT_CONSTRUCTOR_DECL
            )
        {
            return anc.text_range();
        }
        if class_scope.is_none() && is_class_level(&anc) {
            class_scope = Some(anc.text_range());
            if in_lambda {
                return anc.text_range();
            }
        }
    }
    class_scope.unwrap_or_else(|| node.text_range())
}

pub(crate) fn enclosing_collision_scopes(
    sources: &Sources,
    model: &Model,
    file_index: usize,
) -> Vec<TextRange> {
    let mut scopes = Vec::new();
    for idx in 0..sources.classes().len() {
        if sources.classes()[idx].kind != NestKind::Local
            || sources.classes()[idx].file != file_index
        {
            continue;
        }
        let Some(node) = sources.class_node(idx) else {
            continue;
        };
        let Some(decl) = ast::TypeDecl::cast(node.clone()) else {
            continue;
        };
        let Some(name_tok) = crate::enter::decl_name(&decl) else {
            continue;
        };
        let name = ast::token_name(&name_tok).to_string();
        let info = analyse_local(
            sources,
            model,
            file_index,
            &node,
            &name,
            Symbol::intern(&name),
        );
        if info.enclosing {
            scopes.push(collision_scope(&node));
        }
    }
    scopes
}
