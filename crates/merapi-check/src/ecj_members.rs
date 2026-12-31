use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, MethodId, Model, Nesting, Type};
use merapi_span::{TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxNode, SyntaxToken};

use crate::ecj_analyses::{Analysis, Uses};
use crate::ecj_messages as em;
use crate::ir::{ClassUnit, Expr, ExprKind, Initializer, InvokeKind, MemberRef, Stmt};
use crate::unused::{
    Short, Used, declaration, doc_comment, header_end, method_id, overridden, trimmed_range,
};

fn undocumented(node: &SyntaxNode) -> bool {
    let mods = node.children().find_map(ast::Modifiers::cast);
    crate::enter::deprecation_flags(mods.as_ref()) == 0
        && crate::enter::ecj_javadoc_deprecated(node)
}

fn has_error_type(t: &Type) -> bool {
    match t {
        Type::Error => true,
        Type::Array(e) => has_error_type(e),
        _ => false,
    }
}

fn params_display(short: &Short<'_>, model: &Model, id: MethodId, decl: &SyntaxNode) -> String {
    let Some(info) = model.method(id) else {
        return String::new();
    };
    if !info.params.iter().any(has_error_type) {
        return short.params(id);
    }
    let ast_params: Vec<ast::Parameter> = ast::MethodDecl::cast(decl.clone())
        .and_then(|m| m.parameters())
        .map(|l| l.params().collect())
        .unwrap_or_default();
    let varargs = info.flags.contains(Flags::VARARGS);
    let n = info.params.len();
    info.params
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if has_error_type(p) {
                let pnode = ast_params.get(i);
                if let Some(text) = pnode
                    .and_then(|p| p.ty())
                    .map(|t| t.syntax().text().to_string().trim().to_string())
                {
                    if varargs && i + 1 == n {
                        return format!("{}...", text.trim_end_matches("[]"));
                    }
                    return text;
                }
            }
            match p {
                Type::Array(e) if varargs && i + 1 == n => format!("{}...", short.short_type(e)),
                _ => short.short_type(p),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn outermost(model: &Model, mut class: ClassId) -> ClassId {
    while let Ok(info) = model.complete(class) {
        class = match info.nesting {
            Nesting::TopLevel => break,
            Nesting::Member { outer } => outer,
            Nesting::Local { enclosing } | Nesting::Anonymous { enclosing } => enclosing,
        };
    }
    class
}

fn previous(token: &SyntaxToken) -> Option<SyntaxToken> {
    std::iter::successors(token.prev_token(), |t| t.prev_token()).find(|t| !t.kind().is_trivia())
}

fn parameter_names(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.children()
        .filter(|n| n.kind() == TYPE_PARAMETERS)
        .flat_map(|n| n.children())
        .filter_map(|n| ast::TypeParameter::cast(n)?.name())
}

fn links_instance(
    model: &Model,
    mtypes: &merapi_types::Types<'_>,
    class: ClassId,
    decl: &SyntaxNode,
) -> bool {
    let Some(comment) = doc_comment(decl) else {
        return false;
    };
    let text = comment.text();
    let blank = |c: char| c.is_whitespace() || c == '*';
    let linked = text.match_indices('@').filter_map(|(at, _)| {
        let rest = &text[at + 1..];
        let tag = ["see", "linkplain", "link"]
            .iter()
            .find_map(|t| rest.strip_prefix(t))?;
        let name = tag.trim_start_matches(blank);
        let name = name.strip_prefix('#').filter(|_| tag.starts_with(blank))?;
        let end = name
            .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
            .unwrap_or(name.len());
        (!name[end..].starts_with('(')).then(|| &name[..end])
    });
    let supers = mtypes.closure(&mtypes.declared_type(class));
    let infos = || {
        supers
            .iter()
            .filter_map(|t| model.complete(t.class_id()?).ok())
    };
    linked.into_iter().any(|name| {
        !infos().any(|i| i.fields.iter().any(|f| f.name.as_str() == name))
            && infos()
                .flat_map(|i| i.methods.iter())
                .find(|m| {
                    m.name.as_str() == name
                        && (m.params.is_empty() || m.params.len() == 1 && m.is_varargs())
                })
                .is_some_and(|m| !m.flags.contains(Flags::STATIC))
    })
}

fn within_local_class(model: &merapi_model::Model, class: ClassId) -> bool {
    match model.complete(class).map(|info| info.nesting) {
        Ok(Nesting::Member { outer }) => within_local_class(model, outer),
        Ok(Nesting::Anonymous { .. } | Nesting::Local { .. }) => true,
        _ => false,
    }
}

impl Analysis<'_> {
    pub(crate) fn class_node(&self, class: ClassId) -> Option<SyntaxNode> {
        let index = self.sources.class_index(class)?;
        self.sources.class_node(index)
    }

    pub(crate) fn member(&self, class: &SyntaxNode, pos: TextSize) -> Option<SyntaxNode> {
        crate::unused::inside(&self.root, class, pos).find(|n| {
            matches!(
                n.kind(),
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
            )
        })
    }

    pub(crate) fn missing_deprecated(&mut self, unit: &ClassUnit) {
        let model = self.types.model;
        let short = Short(model);
        let Some(class) = self.class_node(unit.class) else {
            return;
        };
        if self.tainted.unparsed.contains(&self.file) {
            return;
        }
        let owner = short.short_class(unit.class);
        if undocumented(&class)
            && let Some(name) =
                ast::TypeDecl::cast(class.clone()).and_then(|d| crate::enter::decl_name(&d))
        {
            let d = Diagnostic::warning(em::TYPE_MISSING_DEPRECATED).arg(&owner);
            self.report(d, name.text_range());
        }
        let bodies = std::iter::once(class.clone())
            .chain(class.children())
            .filter(|n| matches!(n.kind(), CLASS_BODY | ENUM_BODY));
        for member in bodies.flat_map(|b| b.children()) {
            if !matches!(member.kind(), FIELD_DECL | ENUM_CONSTANT) || !undocumented(&member) {
                continue;
            }
            let constant = ast::EnumConstant::cast(member.clone()).and_then(|c| c.name());
            let fields = ast::FieldDecl::cast(member)
                .into_iter()
                .flat_map(|f| f.declarators().filter_map(|d| d.name()).collect::<Vec<_>>());
            for name in constant.into_iter().chain(fields) {
                let d = Diagnostic::warning(em::FIELD_MISSING_DEPRECATED)
                    .arg(&owner)
                    .arg(name.text());
                self.report(d, name.text_range());
            }
        }
        for m in &unit.methods {
            let Some(decl) = self.member(&class, m.pos).filter(undocumented) else {
                continue;
            };
            let Some(id) = method_id(model, unit, m) else {
                continue;
            };
            let d = Diagnostic::warning(em::METHOD_MISSING_DEPRECATED)
                .arg(m.name.as_str())
                .arg(params_display(&short, model, id, &decl))
                .arg(&owner);
            let name = self.root.token_at_offset(m.pos).right_biased();
            let named = name.map_or(m.pos, |t| t.text_range().end());
            self.report(d, TextRange::new(m.pos, header_end(&decl).unwrap_or(named)));
        }
    }

    pub(crate) fn static_methods(&mut self, units: &[ClassUnit], uses: &Uses, documentation: bool) {
        let model = self.types.model;
        let Some(mtypes) = self.types.mt else {
            return;
        };
        let nested: Vec<(TextRange, ClassId)> = units
            .iter()
            .filter_map(|u| Some((self.class_node(u.class)?.text_range(), u.class)))
            .collect();
        let sites = uses.files.get(&self.file).map_or(&[][..], Vec::as_slice);
        for unit in units {
            let Ok(info) = model.complete(unit.class) else {
                continue;
            };
            let inner = Flags(Flags::STATIC.0 | Flags::INTERFACE.0);
            let local = within_local_class(model, unit.class);
            let candidate = match info.nesting {
                _ if local => info.flags.contains(Flags::INTERFACE),
                Nesting::Member { .. } => info.flags.intersects(inner),
                _ => true,
            };
            let Some(class) = self.class_node(unit.class).filter(|_| candidate) else {
                continue;
            };
            for m in &unit.methods {
                let excluded = Flags(
                    Flags::STATIC.0
                        | Flags::ABSTRACT.0
                        | Flags::NATIVE.0
                        | Flags::SYNCHRONIZED.0
                        | Flags::DEFAULT.0,
                );
                let accessor =
                    m.params.is_empty() && info.record_components.iter().any(|c| c.name == m.name);
                if accessor || m.name.as_str() == "<init>" || m.flags.intersects(excluded) {
                    continue;
                }
                let Some(decl) = declaration(self.sources, unit, m) else {
                    continue;
                };
                let body = decl.children().find(|n| n.kind() == BLOCK);
                if body.is_none_or(|b| b.children().next().is_none())
                    || self.tainted.covers(self.file, &decl)
                {
                    continue;
                }
                let Some(id) = method_id(model, unit, m) else {
                    continue;
                };
                let member_of = |t: &Type| {
                    let nesting = t.class_id().and_then(|c| model.complete(c).ok());
                    nesting.is_some_and(
                        |i| matches!(i.nesting, Nesting::Member { outer } if outer == unit.class),
                    )
                };
                let generic = !info.type_params.is_empty();
                if generic
                    && model
                        .method(id)
                        .is_some_and(|i| member_of(&i.ret) || i.params.iter().any(member_of))
                    || uses
                        .referenced
                        .get(&id)
                        .is_some_and(|files| files.iter().any(|f| *f <= self.file))
                    || overridden(model, mtypes, id) != (false, false)
                    || documentation && links_instance(model, mtypes, unit.class, &decl)
                    || self.touches_instance(&class, &decl, &nested, sites)
                {
                    continue;
                }
                let settled = Flags(Flags::PRIVATE.0 | Flags::FINAL.0);
                let key = match m.flags.intersects(settled) || info.flags.contains(Flags::FINAL) {
                    true => em::METHOD_CAN_BE_STATIC,
                    false => em::METHOD_CAN_POTENTIALLY_BE_STATIC,
                };
                let short = Short(model);
                let d = Diagnostic::warning(key)
                    .arg(short.short_class(unit.class))
                    .arg(m.name.as_str())
                    .arg(short.params(id));
                let end = header_end(&decl).unwrap_or(m.pos);
                self.report(d, TextRange::new(m.pos, end));
            }
        }
    }

    fn touches_instance(
        &self,
        class: &SyntaxNode,
        decl: &SyntaxNode,
        nested: &[(TextRange, ClassId)],
        sites: &[(TextSize, Used)],
    ) -> bool {
        let model = self.types.model;
        let range = decl.text_range();
        let outside = |pos: TextSize, owner: ClassId| {
            !nested.iter().any(|(r, c)| {
                range.contains_range(*r) && r.contains(pos) && self.types.is_subclass(*c, owner)
            })
        };
        let mut tokens = decl
            .descendants_with_tokens()
            .filter_map(|e| e.into_token());
        let named = tokens.any(|t| {
            let pos = t.text_range().start();
            match t.kind() {
                THIS_KW | SUPER_KW => {
                    let types = nested
                        .iter()
                        .filter(|(r, _)| range.contains_range(*r) && r.contains(pos));
                    let qualifier = previous(&t)
                        .filter(|p| p.kind() == DOT)
                        .and_then(|p| previous(&p));
                    match qualifier {
                        Some(q) => !types.clone().any(|(_, c)| {
                            model
                                .complete(*c)
                                .is_ok_and(|i| i.simple_name.as_str() == q.text())
                        }),
                        None => {
                            types.clone().next().is_none()
                                && t.parent().is_some_and(|p| ast::Expr::can_cast(p.kind()))
                        }
                    }
                }
                IDENT => {
                    let type_use = t
                        .parent()
                        .is_some_and(|p| ast::Type::can_cast(p.kind()) || p.kind() == NAME);
                    type_use
                        && parameter_names(class).any(|p| p.text() == t.text())
                        && previous(&t).is_none_or(|p| p.kind() != DOT)
                        && !t
                            .parent_ancestors()
                            .take_while(|n| n != class)
                            .any(|n| parameter_names(&n).any(|p| p.text() == t.text()))
                }
                _ => false,
            }
        });
        if named {
            return true;
        }
        let first = sites.partition_point(|(pos, _)| *pos < range.start());
        sites[first..]
            .iter()
            .take_while(|(pos, _)| *pos < range.end())
            .any(|&(pos, what)| {
                let Some(token) = self.root.token_at_offset(pos).right_biased() else {
                    return false;
                };
                let bare = |name: &str| {
                    token.text() == name && previous(&token).is_none_or(|p| p.kind() != DOT)
                };
                match what {
                    Used::Field(id) => {
                        model.field(id).is_some_and(|f| {
                            !f.flags.contains(Flags::STATIC) && bare(f.name.as_str())
                        }) && outside(pos, id.class)
                    }
                    Used::Method(id) => {
                        model.method(id).is_some_and(|m| {
                            !m.flags.contains(Flags::STATIC) && bare(m.name.as_str())
                        }) && outside(pos, id.class)
                    }
                    Used::Class(c) => self.creates_inner(&token, c, &outside),
                    _ => false,
                }
            })
    }

    fn creates_inner(
        &self,
        token: &SyntaxToken,
        class: ClassId,
        outside: &dyn Fn(TextSize, ClassId) -> bool,
    ) -> bool {
        let Ok(info) = self.types.model.complete(class) else {
            return false;
        };
        let fixed = Flags(Flags::STATIC.0 | Flags::INTERFACE.0);
        let Nesting::Member { outer } = info.nesting else {
            return false;
        };
        let named = token
            .parent_ancestors()
            .take_while(|n| ast::Type::can_cast(n.kind()) || matches!(n.kind(), NAME | NAME_EXPR))
            .last();
        let Some(user) = named.and_then(|n| n.parent()) else {
            return false;
        };
        let pos = token.text_range().start();
        !info.flags.intersects(fixed)
            && match user.kind() {
                NEW_EXPR => {
                    ast::NewExpr::cast(user).is_some_and(|n| n.outer().is_none())
                        && outside(pos, outer)
                }
                METHOD_REF => {
                    user.last_token().is_some_and(|t| t.kind() == NEW_KW) && outside(pos, class)
                }
                _ => false,
            }
    }

    fn field_range(&self, name: &SyntaxToken, owner: ClassId) -> TextRange {
        let chained = |n: &SyntaxNode| {
            let mut node = Some(n.clone());
            while let Some(access) = node.as_ref().filter(|n| n.kind() == FIELD_ACCESS) {
                node = access.children().next();
            }
            node.is_some_and(|n| n.kind() == NAME_EXPR)
        };
        let chain = name
            .parent_ancestors()
            .take_while(|n| matches!(n.kind(), NAME_EXPR | FIELD_ACCESS) && chained(n))
            .last();
        let Some(chain) = chain.filter(|n| n.kind() == FIELD_ACCESS) else {
            return name.text_range();
        };
        let model = self.types.model;
        let generic = std::iter::successors(Some(owner), |c| {
            let info = model.complete(*c).ok()?;
            match info.nesting {
                Nesting::Member { outer } if !info.flags.contains(Flags::STATIC) => Some(outer),
                _ => None,
            }
        })
        .any(|c| model.complete(c).is_ok_and(|i| !i.type_params.is_empty()));
        if generic {
            return trimmed_range(&chain);
        }
        chain
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.text() == name.text())
            .map_or(name.text_range(), |t| t.text_range())
    }

    fn creation_range(&self, e: &Expr) -> Option<TextRange> {
        let token = self.root.token_at_offset(e.pos).right_biased()?;
        for n in token.parent_ancestors() {
            match n.kind() {
                METHOD_REF => return Some(trimmed_range(&n)),
                NEW_EXPR if matches!(e.kind, ExprKind::New { .. }) => {
                    return Some(trimmed_range(&n));
                }
                EXPR_STMT if matches!(e.kind, ExprKind::Invoke { .. }) => {
                    return Some(trimmed_range(&n));
                }
                CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                    let name = n
                        .children_with_tokens()
                        .filter_map(|c| c.into_token())
                        .find(|t| t.kind() == IDENT)?;
                    let start = name.text_range().start();
                    return Some(TextRange::new(start, header_end(&n)?));
                }
                kind if crate::enter::class_decl_kind(kind) || kind == CLASS_BODY => {
                    return crate::check::ecj_type_name_range(&n);
                }
                _ => {}
            }
        }
        None
    }

    pub(crate) fn synthetic_accesses(&mut self, unit: &ClassUnit, nestmates: bool) {
        let mut found = Vec::new();
        let mut walk = Accesses {
            analysis: self,
            current: unit.class,
            nestmates,
            referenced: false,
            found: &mut found,
        };
        for m in &unit.methods {
            if let Some(body) = &m.body {
                body.stmts.iter().for_each(|s| walk.stmt(s));
            }
        }
        for init in &unit.initializers {
            match init {
                Initializer::Field { value, .. } => walk.expr(value, false),
                Initializer::Block { body, .. } => body.stmts.iter().for_each(|s| walk.stmt(s)),
            }
        }
        for (d, range) in found {
            self.report(d, range);
        }
    }
}

struct Accesses<'s, 'a> {
    analysis: &'s Analysis<'a>,
    current: ClassId,
    nestmates: bool,
    referenced: bool,
    found: &'s mut Vec<(Diagnostic, TextRange)>,
}

impl Accesses<'_, '_> {
    fn stmt(&mut self, s: &Stmt) {
        let mut exprs: Vec<&Expr> = Vec::new();
        let mut stmts: Vec<&Stmt> = Vec::new();
        s.for_each_part(&mut |e| exprs.push(e), &mut |st| stmts.push(st));
        for e in exprs {
            self.expr(e, false);
        }
        for st in stmts {
            self.stmt(st);
        }
    }

    fn emulated(&self, m: &MemberRef, method: bool, receiver: Option<&Expr>) -> Option<ClassId> {
        let model = self.analysis.types.model;
        let (owner, flags) = crate::access::declared(model, m, method)?;
        if flags.contains(Flags::PRIVATE) {
            let hidden = owner != self.current
                && !(self.nestmates && outermost(model, owner) == outermost(model, self.current));
            return hidden.then_some(owner);
        }
        if !flags.contains(Flags::PROTECTED)
            || model.class_package(owner) == model.class_package(self.current)
        {
            return None;
        }
        let sub = |a: ClassId, b: ClassId| self.analysis.types.is_subclass(a, b);
        let qualifier = match receiver {
            Some(e) if !flags.contains(Flags::STATIC) => e.ty.class_id(),
            _ => None,
        };
        let direct = sub(self.current, owner) && qualifier.is_none_or(|q| sub(q, self.current));
        (!direct).then_some(owner)
    }

    fn field(&mut self, e: &Expr, read: bool, write: bool) {
        let (field, receiver) = match &e.kind {
            ExprKind::Field {
                field,
                receiver,
                inline,
                ..
            } if inline.is_none() => (field, Some(&**receiver)),
            ExprKind::StaticField { field, .. } => (field, None),
            _ => return,
        };
        let a = self.analysis;
        if e.constant.is_some() || a.tainted.dead(a.file, e.pos) {
            return;
        }
        let Some(owner) = self.emulated(field, false, receiver) else {
            return;
        };
        let Some(token) = a.root.token_at_offset(e.pos).right_biased() else {
            return;
        };
        let name = std::iter::successors(Some(token), |t| t.next_token())
            .find(|t| t.text() == field.name.as_str());
        let Some(name) = name else {
            return;
        };
        let through_super = previous(&name)
            .filter(|dot| dot.kind() == DOT)
            .and_then(|dot| previous(&dot))
            .filter(|t| t.kind() == SUPER_KW)
            .is_some_and(|t| previous(&t).is_none_or(|p| p.kind() != DOT));
        let private = crate::access::declared(a.types.model, field, false)
            .is_some_and(|(_, flags)| flags.contains(Flags::PRIVATE));
        if through_super && !private {
            return;
        }
        let range = a.field_range(&name, owner);
        for key in [
            read.then_some(em::EMULATED_FIELD_READ),
            write.then_some(em::EMULATED_FIELD_WRITE),
        ]
        .into_iter()
        .flatten()
        {
            let d = Diagnostic::warning(key)
                .arg(Short(a.types.model).short_class(owner))
                .arg(field.name.as_str());
            self.found.push((d, range));
        }
    }

    fn method(&mut self, m: &MemberRef, owner: ClassId, range: Option<TextRange>) {
        let dead = |r: TextRange| self.analysis.tainted.dead(self.analysis.file, r.start());
        let range = range.filter(|r| !dead(*r));
        let model = self.analysis.types.model;
        let Ok(info) = model.complete(owner) else {
            return;
        };
        let index = info
            .methods
            .iter()
            .position(|i| i.name == m.name && i.descriptor == m.descriptor);
        let (Some(index), Some(range)) = (index, range) else {
            return;
        };
        let short = Short(model);
        let params = short.params(merapi_model::MethodId {
            class: owner,
            index: index as u32,
        });
        let shown = short.short_class(owner);
        let d = match m.name.as_str() {
            "<init>" => Diagnostic::warning(em::EMULATED_CONSTRUCTOR_ACCESS)
                .arg(shown)
                .arg(params),
            name => Diagnostic::warning(em::EMULATED_METHOD_ACCESS)
                .arg(shown)
                .arg(name)
                .arg(params),
        };
        self.found.push((d, range));
    }

    fn constructor(&mut self, m: &MemberRef, e: &Expr) {
        let model = self.analysis.types.model;
        let local = model.complete(m.owner).is_ok_and(|i| {
            matches!(i.nesting, Nesting::Local { .. } | Nesting::Anonymous { .. })
                || i.flags.contains(Flags::ENUM)
        });
        if local {
            return;
        }
        if let Some(owner) = self.emulated(m, true, None).filter(|_| {
            crate::access::declared(model, m, true).is_some_and(|(_, f)| f.contains(Flags::PRIVATE))
        }) {
            self.method(m, owner, self.analysis.creation_range(e));
        }
    }

    fn reference(&mut self, m: &MemberRef, receiver: Option<&Expr>, e: &Expr) {
        let model = self.analysis.types.model;
        let Some((owner, flags)) = crate::access::declared(model, m, true) else {
            return;
        };
        if m.name.as_str() == "<init>" {
            return self.constructor(m, e);
        }
        let range = self.analysis.creation_range(e);
        if !flags.contains(Flags::PRIVATE) {
            if let Some(owner) = self.emulated(m, true, receiver) {
                self.method(m, owner, range);
            }
        } else if owner != self.current {
            let before = self.found.len();
            self.method(m, owner, range);
            for (d, _) in &mut self.found[before..] {
                d.key = em::EMULATED_REFERENCE;
            }
        }
    }

    fn expr(&mut self, e: &Expr, target: bool) {
        let assigned = match &e.kind {
            ExprKind::Assign { target, .. }
            | ExprKind::CompoundAssign { target, .. }
            | ExprKind::IncDec { target, .. } => Some(&**target),
            _ => None,
        };
        let mut children: Vec<&Expr> = Vec::new();
        e.for_each_child(&mut |c| children.push(c));
        for c in children {
            self.expr(c, assigned.is_some_and(|t| std::ptr::eq(t, c)));
        }
        if let ExprKind::Lambda(l) = &e.kind {
            let outer = std::mem::replace(&mut self.referenced, l.from_method_ref);
            l.body.stmts.iter().for_each(|s| self.stmt(s));
            self.referenced = outer;
        }
        match &e.kind {
            ExprKind::Field { .. } | ExprKind::StaticField { .. } if !target => {
                self.field(e, true, false)
            }
            ExprKind::Assign { target, .. } => self.field(target, false, true),
            ExprKind::CompoundAssign { target, .. } | ExprKind::IncDec { target, .. } => {
                self.field(target, true, true)
            }
            ExprKind::New { ctor, .. } => self.constructor(ctor, e),
            ExprKind::MethodRef(r) => self.reference(&r.method, r.receiver.as_deref(), e),
            ExprKind::Invoke {
                kind,
                receiver,
                method,
                ..
            } => {
                if method.name.as_str() == "<init>" {
                    self.constructor(method, e);
                } else {
                    let qualified = *kind == InvokeKind::Special
                        && receiver
                            .as_ref()
                            .is_some_and(|r| matches!(r.kind, ExprKind::OuterThis { .. }));
                    let owner = match qualified && !method.owner_is_interface {
                        true => crate::access::declared(self.analysis.types.model, method, true)
                            .map(|(c, _)| c),
                        false => self.emulated(method, true, receiver.as_deref()),
                    };
                    if self.referenced {
                        self.reference(method, receiver.as_deref(), e);
                    } else if let Some(owner) = owner {
                        let node = self.analysis.expression(e);
                        let illegal_annotation = node.as_ref().is_some_and(|n| {
                            n.descendants().any(|d| {
                                d.kind() == ANNOTATION
                                    && d.parent().is_some_and(|p| p.kind() == FIELD_ACCESS)
                            })
                        });
                        if !illegal_annotation {
                            let range = node.map(|n| trimmed_range(&n));
                            self.method(method, owner, range);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
