use merapi_model::{Flags, MethodId, Type, Wildcard};
use merapi_span::TextSize;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::Attr;
use crate::ir::Expr;
use crate::lint_messages::ATTEMPT_TO_USE_VALUE_BASED_WHERE_IDENTITY_EXPECTED as KEY;
use crate::lint_messages::ATTEMPT_TO_USE_VALUE_BASED_WHERE_IDENTITY_EXPECTED_DECL as ROOT_KEY;

impl Attr<'_, '_> {
    pub(crate) fn identity_on(&self) -> bool {
        let options = &self.cx.sources.options;
        options.javac >= 25
            && options.lints & crate::lint::IDENTITY != 0
            && self.suppress & crate::lint::IDENTITY == 0
    }

    fn identity_warn(&mut self, pos: TextSize) {
        let at = crate::enter::span(self.cx.file, pos, pos);
        self.warn("identity", KEY, at, &[]);
    }

    pub(crate) fn identity_decl_at(
        &mut self,
        ty: &Type,
        pos: TextSize,
        outer: crate::lint::LintSet,
        decl: &SyntaxNode,
    ) {
        self.identity_decl_with(ty, || pos, outer, decl);
    }

    fn identity_decl_with(
        &mut self,
        ty: &Type,
        pos: impl FnOnce() -> TextSize,
        outer: crate::lint::LintSet,
        decl: &SyntaxNode,
    ) {
        if !candidate(ty) {
            return;
        }
        if self.cx.sources.options.javac >= 26 {
            if self.identity_on() && self.requires_identity(ty, &mut Vec::new()) {
                self.identity_warn(pos());
            }
            return;
        }
        let saved = std::mem::replace(&mut self.suppress, outer);
        if self.identity_on() && self.requires_identity(ty, &mut Vec::new()) {
            let pos = pos();
            let at = crate::enter::span(self.cx.file, pos, pos);
            let anchor = decl
                .parent()
                .map_or_else(|| crate::attr::start(decl), |p| crate::attr::start(&p));
            self.warn("identity", ROOT_KEY, at, &[]);
            if let Some(d) = self.diags.last_mut()
                && d.key == ROOT_KEY
            {
                d.secondary.push(merapi_diag::Label {
                    span: crate::enter::span(self.cx.file, anchor, anchor),
                    message: None,
                });
            }
        }
        self.suppress = saved;
    }

    pub(crate) fn identity_var_pos(&self, var: &SyntaxNode, decl: &SyntaxNode) -> TextSize {
        if self.cx.sources.options.javac >= 26 {
            crate::attr::start(var)
        } else {
            crate::attr::start(decl)
        }
    }

    pub(crate) fn identity_decl_node(
        &mut self,
        ty: &Type,
        node: &SyntaxNode,
        outer: crate::lint::LintSet,
        decl: &SyntaxNode,
    ) {
        self.identity_decl_with(ty, || crate::enter::javac_type_pos(node), outer, decl);
    }

    pub(crate) fn identity_decl_declarator(
        &mut self,
        ty: &Type,
        node: &SyntaxNode,
        declarator: Option<&SyntaxNode>,
        outer: crate::lint::LintSet,
        decl: &SyntaxNode,
    ) {
        self.identity_decl_with(ty, || declarator_type_pos(node, declarator), outer, decl);
    }

    fn value_based(&self, ty: &Type) -> bool {
        value_based(self.model(), ty)
    }

    fn requires_identity(&self, ty: &Type, _seen: &mut Vec<Type>) -> bool {
        requires_identity(self.model(), ty)
    }

    pub(crate) fn identity_type_at(&mut self, ty: &Type, pos: TextSize) {
        if candidate(ty) && self.identity_on() && self.requires_identity(ty, &mut Vec::new()) {
            self.identity_warn(pos);
        }
    }

    pub(crate) fn identity_type_node(&mut self, ty: &Type, node: &SyntaxNode) {
        if candidate(ty) && self.identity_on() && self.requires_identity(ty, &mut Vec::new()) {
            self.identity_warn(crate::enter::javac_type_pos(node));
        }
    }

    pub(crate) fn identity_type_params(
        &mut self,
        vars: &[merapi_model::TypeVarId],
        list: Option<ast::TypeParameters>,
        outer: Option<(crate::lint::LintSet, &SyntaxNode)>,
    ) {
        let Some(list) = list else {
            return;
        };
        for (p, v) in list.params().zip(vars.iter()) {
            let pos = p.name().map_or_else(
                || crate::attr::start(p.syntax()),
                |t| t.text_range().start(),
            );
            match outer {
                Some((outer, decl)) => self.identity_decl_at(&Type::TypeVar(*v), pos, outer, decl),
                None => self.identity_type_at(&Type::TypeVar(*v), pos),
            }
        }
    }

    pub(crate) fn identity_type_args(
        &mut self,
        method: Option<MethodId>,
        list: Option<ast::TypeArguments>,
        types: Option<&[Type]>,
    ) {
        let (Some(list), Some(types)) = (list, types) else {
            return;
        };
        if !self.identity_on() {
            return;
        }
        let nodes: Vec<ast::Type> = list.args().collect();
        for (n, t) in nodes.iter().zip(types.iter()) {
            self.identity_type_node(t, n.syntax());
        }
        let Some(m) = method.and_then(|id| self.model().method(id)) else {
            return;
        };
        if !m.flags.contains(Flags::REQUIRES_IDENTITY) {
            return;
        }
        let marked: Vec<usize> = m
            .type_params
            .iter()
            .enumerate()
            .filter(|(_, v)| {
                self.model()
                    .type_var_info(**v)
                    .is_some_and(|i| i.requires_identity)
            })
            .map(|(i, _)| i)
            .collect();
        for i in marked {
            if let (Some(n), Some(t)) = (nodes.get(i), types.get(i))
                && self.value_based(t)
            {
                self.identity_warn(crate::enter::javac_type_pos(n.syntax()));
            }
        }
    }

    pub(crate) fn identity_args(
        &mut self,
        method: Option<MethodId>,
        flags: Flags,
        args: &[Expr],
        list: Option<ast::ArgList>,
    ) {
        if !flags.contains(Flags::REQUIRES_IDENTITY) || !self.identity_on() {
            return;
        }
        let Some(m) = method.and_then(|id| self.model().method(id)) else {
            return;
        };
        let positions: Vec<TextSize> = list
            .iter()
            .flat_map(|l| l.args())
            .map(|a| crate::attr::pref(a.syntax()))
            .collect();
        let marks: Vec<bool> = (0..m.params.len())
            .map(|i| {
                m.parameters
                    .get(i)
                    .is_some_and(|p| p.flags.contains(Flags::REQUIRES_IDENTITY))
            })
            .collect();
        let Some(last) = marks.len().checked_sub(1) else {
            return;
        };
        for (i, a) in args.iter().enumerate() {
            if marks[i.min(last)]
                && self.value_based(&a.ty)
                && let Some(pos) = positions.get(i)
            {
                self.identity_warn(*pos);
            }
        }
    }
}

pub(crate) fn declarator_type_pos(ty: &SyntaxNode, declarator: Option<&SyntaxNode>) -> TextSize {
    declarator
        .and_then(|d| {
            d.children()
                .find(|c| c.kind() == merapi_syntax::SyntaxKind::DIMS)
        })
        .and_then(|dims| {
            dims.descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == merapi_syntax::SyntaxKind::L_BRACK)
        })
        .map_or_else(
            || crate::enter::javac_type_pos(ty),
            |t| t.text_range().start(),
        )
}

fn value_based(model: &merapi_model::Model, ty: &Type) -> bool {
    match ty {
        Type::Class(c) => model
            .complete(c.class)
            .is_ok_and(|i| i.flags.contains(Flags::VALUE_BASED)),
        _ => false,
    }
}

#[derive(Default)]
struct Seen {
    vars: [Option<merapi_model::TypeVarId>; 8],
    more: Vec<Type>,
}

impl Seen {
    fn insert(&mut self, ty: &Type) -> bool {
        if let Type::TypeVar(v) = ty {
            for slot in self.vars.iter_mut() {
                match slot {
                    Some(seen) if seen == v => return false,
                    Some(_) => {}
                    None => {
                        *slot = Some(*v);
                        return true;
                    }
                }
            }
        }
        if self.more.contains(ty) {
            return false;
        }
        self.more.push(ty.clone());
        true
    }
}

pub(crate) fn requires_identity(model: &merapi_model::Model, ty: &Type) -> bool {
    candidate(ty) && walk(model, ty, &mut Seen::default())
}

fn walk(model: &merapi_model::Model, ty: &Type, seen: &mut Seen) -> bool {
    match ty {
        Type::Wildcard(w) => match &**w {
            Wildcard::Unbounded => false,
            Wildcard::Extends(b) | Wildcard::Super(b) => walk(model, b, seen),
        },
        Type::TypeVar(v) => {
            if !seen.insert(ty) {
                return false;
            }
            let Some(info) = model.type_var_info(*v) else {
                return false;
            };
            let mut bounds = info.bounds();
            match (bounds.next(), bounds.next()) {
                (Some(b), None) => walk(model, b, seen),
                _ => false,
            }
        }
        Type::Captured(c) => {
            if !seen.insert(ty) {
                return false;
            }
            walk(model, c.upper(), seen) || walk(model, &c.lower, seen)
        }
        Type::Array(e) => walk(model, e, seen),
        Type::Class(c) => {
            if c.args.is_empty() && c.outer.is_none() {
                return false;
            }
            if !c.args.is_empty()
                && let Ok(info) = model.complete(c.class)
                && info.flags.contains(Flags::REQUIRES_IDENTITY)
                && info.type_params.iter().zip(c.args.iter()).any(|(v, a)| {
                    model.type_var_info(*v).is_some_and(|i| i.requires_identity)
                        && value_based(model, a)
                })
            {
                return true;
            }
            c.outer.as_ref().is_some_and(|o| walk(model, o, seen))
                || c.args.iter().any(|a| walk(model, a, seen))
        }
        _ => false,
    }
}

pub(crate) fn candidate(ty: &Type) -> bool {
    match ty {
        Type::Class(c) => !c.args.is_empty() || c.outer.is_some(),
        Type::Array(e) => candidate(e),
        Type::TypeVar(_) | Type::Captured(_) | Type::Wildcard(_) => true,
        _ => false,
    }
}

pub(crate) fn enabled(cx: &crate::attr::ClassCx<'_>) -> bool {
    cx.sources.options.javac >= 25 && cx.sources.options.lints & crate::lint::IDENTITY != 0
}

pub(crate) fn class_decl(
    cx: &crate::attr::ClassCx<'_>,
    decl: &ast::TypeDecl,
) -> Vec<merapi_diag::Diagnostic> {
    let info = cx.info;
    let hit = |t: &Type| requires_identity(cx.model, t);
    if !enabled(cx)
        || !(info.superclass.as_ref().is_some_and(hit)
            || info.interfaces.iter().any(hit)
            || info.type_params.iter().any(|v| hit(&Type::TypeVar(*v)))
            || (matches!(decl, ast::TypeDecl::RecordDecl(_))
                && info.fields.iter().any(|f| hit(&f.ty))))
    {
        return Vec::new();
    }
    let mut attr = Attr::new(cx, false);
    let (extends, implements, params) = match decl {
        ast::TypeDecl::ClassDecl(d) => (
            d.extends_clause().and_then(|e| e.types().next()),
            d.implements_clause()
                .map(|i| i.types().collect::<Vec<_>>())
                .unwrap_or_default(),
            d.type_parameters(),
        ),
        ast::TypeDecl::InterfaceDecl(d) => (
            None,
            d.extends_clause()
                .map(|e| e.types().collect::<Vec<_>>())
                .unwrap_or_default(),
            d.type_parameters(),
        ),
        ast::TypeDecl::RecordDecl(d) => (
            None,
            d.implements_clause()
                .map(|i| i.types().collect::<Vec<_>>())
                .unwrap_or_default(),
            d.type_parameters(),
        ),
        ast::TypeDecl::EnumDecl(d) => (
            None,
            d.implements_clause()
                .map(|i| i.types().collect::<Vec<_>>())
                .unwrap_or_default(),
            None,
        ),
        _ => (None, Vec::new(), None),
    };
    if let (Some(node), Some(sup)) = (extends, &info.superclass)
        && sup.class_id() != Some(cx.syms.object)
    {
        attr.identity_type_node(sup, node.syntax());
    }
    for (node, ty) in implements.iter().zip(info.interfaces.iter()) {
        attr.identity_type_node(ty, node.syntax());
    }
    attr.identity_type_params(&info.type_params, params, None);
    if let ast::TypeDecl::RecordDecl(d) = decl
        && let Some(header) = d.header()
    {
        for (component, field) in header.components().zip(info.fields.iter()) {
            let Some(t) = component.ty() else {
                continue;
            };
            let outer = attr.suppress;
            attr.suppress |= crate::lint::suppressions(component.modifiers().as_ref());
            attr.identity_decl_node(&field.ty, t.syntax(), outer, component.syntax());
            attr.suppress = outer;
        }
    }
    attr.diags
}

pub(crate) fn anonymous(cx: &crate::attr::ClassCx<'_>) -> Vec<merapi_diag::Diagnostic> {
    if !enabled(cx) {
        return Vec::new();
    }
    let Some(anon) = cx.sources.classes()[cx.index].anon_info() else {
        return Vec::new();
    };
    let hit = |t: &Type| requires_identity(cx.model, t);
    if !(cx.info.superclass.as_ref().is_some_and(hit)
        || cx.info.interfaces.iter().any(hit)
        || anon.super_ctor.as_ref().is_some_and(|r| {
            cx.model.complete(r.owner).is_ok_and(|i| {
                i.methods.iter().any(|m| {
                    m.name == r.name
                        && m.descriptor == r.descriptor
                        && m.flags.contains(Flags::REQUIRES_IDENTITY)
                })
            })
        }))
    {
        return Vec::new();
    }
    let Some(body) = cx.sources.class_node(cx.index) else {
        return Vec::new();
    };
    let Some(ct) = body
        .parent()
        .and_then(ast::NewExpr::cast)
        .and_then(|n| n.ty())
    else {
        return Vec::new();
    };
    let mut attr = Attr::new(cx, false);
    let sup = cx
        .info
        .superclass
        .clone()
        .filter(|t| t.class_id() != Some(cx.syms.object))
        .or_else(|| cx.info.interfaces.first().cloned());
    if let Some(t) = sup {
        attr.identity_type_node(&t, ct.syntax());
    }
    if let Some(r) = &anon.super_ctor
        && let Ok(info) = cx.model.complete(r.owner)
        && let Some(m) = info
            .methods
            .iter()
            .find(|m| m.name == r.name && m.descriptor == r.descriptor)
        && m.flags.contains(Flags::REQUIRES_IDENTITY)
        && let Some(last) = m.params.len().checked_sub(1)
        && attr.identity_on()
    {
        let brace = crate::attr::start(&body);
        for (i, t) in anon.ctor_params.iter().enumerate() {
            let marked = m
                .parameters
                .get(i.min(last))
                .is_some_and(|p| p.flags.contains(Flags::REQUIRES_IDENTITY));
            if marked && attr.value_based(t) {
                attr.identity_warn(brace);
            }
        }
    }
    attr.diags
}
