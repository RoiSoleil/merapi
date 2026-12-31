use merapi_diag::MessageKey;
use merapi_model::{ClassId, MethodId, MethodInfo, PrimitiveType, Type};
use merapi_span::{Span, Symbol};

use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};

use crate::attr::{Attr, start};
use crate::deferred::{MemberLints, RecordLints};
use crate::generics::TypeOps;
use crate::ir::{BinaryOp, Const};
use crate::lint_messages as lm;
use crate::types::{fits, prim_widens};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SerialKind {
    Class,
    Enum,
    Record,
    Interface,
}

fn integral_value(c: &Const) -> Option<i64> {
    match c {
        Const::Int(v) => Some(i64::from(*v)),
        Const::Long(v) => Some(*v),
        _ => None,
    }
}

#[inline]
pub(crate) fn is_reported_class(cx: &crate::attr::ClassCx<'_>, class: ClassId) -> bool {
    !cx.model.is_known_unreported(class) && settle_reported_class(cx, class)
}

fn settle_reported_class(cx: &crate::attr::ClassCx<'_>, class: ClassId) -> bool {
    let reported = may_report_class(cx, class);
    if !reported {
        cx.model.mark_unreported(class);
    }
    reported
}

fn may_be_auxiliary(
    cx: &crate::attr::ClassCx<'_>,
    class: ClassId,
    info: &merapi_model::ClassInfo,
) -> bool {
    if info.nesting != merapi_model::Nesting::TopLevel {
        return false;
    }
    let simple = info.simple_name.as_str();
    let sources = cx.sources;
    match sources.class_index(class) {
        Some(i) => {
            let data = &sources.files[sources.classes()[i].file];
            !info.flags.contains(merapi_model::Flags::PUBLIC)
                && data.path.file_stem().is_none_or(|s| s != simple)
        }
        None => info
            .source_file
            .and_then(|file| file.as_str().strip_suffix(".java"))
            .is_some_and(|stem| stem != simple),
    }
}

fn may_report_class(cx: &crate::attr::ClassCx<'_>, class: ClassId) -> bool {
    use merapi_model::Flags;
    let auxiliary = const { crate::lint::category_bit("auxiliaryclass") };
    let model = cx.model;
    let deprecated = Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0);
    let preview = Flags(Flags::PREVIEW_API.0 | Flags::PREVIEW_REFLECTIVE.0);
    let Ok(info) = model.complete(class) else {
        return true;
    };
    cx.sources.options.lints & auxiliary != 0 && may_be_auxiliary(cx, class, info)
        || cx.preview
        || info.flags.intersects(preview)
        || cx
            .sources
            .class_deprecation(model, class)
            .intersects(deprecated)
        || crate::lint::is_proprietary(model, class)
        || matches!(info.nesting, merapi_model::Nesting::Member { outer }
            if is_reported_class(cx, outer))
}

pub(crate) fn is_reported_type(cx: &crate::attr::ClassCx<'_>, ty: &Type) -> bool {
    match ty {
        Type::Class(c) => {
            is_reported_class(cx, c.class) || c.args.iter().any(|a| is_reported_type(cx, a))
        }
        Type::Array(element) => is_reported_type(cx, element),
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Extends(t) | merapi_model::Wildcard::Super(t) => {
                is_reported_type(cx, t)
            }
            _ => false,
        },
        Type::TypeVar(_) | Type::Primitive(_) => false,
        _ => true,
    }
}

pub(crate) fn supertype_deprecations(
    cx: &crate::attr::ClassCx<'_>,
    decl: &ast::TypeDecl,
) -> Vec<merapi_diag::Diagnostic> {
    let object = cx.types.syms.object;
    let superclass = cx.info.superclass.iter();
    let mut supertypes = superclass
        .filter(|t| t.class_id() != Some(object))
        .chain(cx.info.interfaces.iter());
    if !supertypes.any(|t| is_reported_type(cx, t)) {
        return Vec::new();
    }
    let (extends, implements) = match decl {
        ast::TypeDecl::ClassDecl(d) => (d.extends_clause(), d.implements_clause()),
        ast::TypeDecl::InterfaceDecl(d) => (d.extends_clause(), None),
        ast::TypeDecl::EnumDecl(d) => (None, d.implements_clause()),
        ast::TypeDecl::RecordDecl(d) => (None, d.implements_clause()),
        _ => (None, None),
    };
    if extends.is_none() && implements.is_none() {
        return Vec::new();
    }
    let mut attr = Attr::new(cx, false);
    let clauses = extends.iter().flat_map(|e| e.types());
    let types: Vec<(ast::Type, Type)> = clauses
        .chain(implements.iter().flat_map(|e| e.types()))
        .map(|t| {
            let ty = attr.signature_type(&t, None);
            (t, ty)
        })
        .collect();
    attr.diags.clear();
    attr.type_enter = Some(crate::attr::TypeEnterPhase::Hierarchy);
    for (t, ty) in &types {
        if let (ast::Type::ClassType(ct), Type::Class(c)) = (t, ty) {
            attr.lint_deprecated_type(c.class, ct.syntax());
        }
    }
    attr.type_enter = Some(crate::attr::TypeEnterPhase::Header);
    let parameterized = |t: &ast::Type| {
        let mut below = t.syntax().descendants();
        below.any(|n| n.kind() == SyntaxKind::TYPE_ARGUMENTS)
    };
    for (t, ty) in types.iter().filter(|(t, _)| parameterized(t)) {
        attr.deprecated_in(t, ty);
    }
    attr.diags
}

pub(crate) fn signature_deprecations(
    cx: &crate::attr::ClassCx<'_>,
    members: &[ast::Member],
) -> (Vec<merapi_diag::Diagnostic>, RecordLints, Vec<MemberLints>) {
    let mut out = Vec::new();
    let interleaved = cx.sources.options.javac <= 25;
    let mut per_member: Vec<MemberLints> = Vec::new();
    let mut method_of: Vec<Option<usize>> = vec![None; members.len()];
    for (mi, m) in cx.header.methods.iter().enumerate() {
        if let crate::enter::MethodSource::Declared { member } = *m
            && let Some(slot) = method_of.get_mut(member)
        {
            *slot = Some(mi);
        }
    }
    if let Some(node) = cx.sources.class_node(cx.index) {
        let mut attr = Attr::new(cx, false);
        let at = attr.span_at(cx.sources.class_pos(cx.index), &node);
        attr.lint_default_ctor(at);
        out.extend(attr.diags);
    }
    let header = cx
        .sources
        .class_node(cx.index)
        .and_then(ast::RecordDecl::cast)
        .and_then(|r| r.header());
    let Some(header) = header else {
        for (index, member) in members.iter().enumerate() {
            if interleaved {
                per_member.push(member_lints(cx, method_of[index], member, &mut out));
            } else {
                member_signature_deprecations(cx, method_of[index], member, [0, 2, 1, 3], &mut out);
            }
        }
        return (out, RecordLints::default(), per_member);
    };
    let components: Vec<ast::RecordComponent> = header.components().collect();
    let reported = std::cell::Cell::new(false);
    let component_types = |out: &mut Vec<merapi_diag::Diagnostic>, only: Option<&str>| {
        if reported.replace(cx.sources.options.ecj.active) {
            return;
        }
        let mut attr = Attr::new(cx, false);
        for c in &components {
            if only.is_some_and(|n| c.name().is_none_or(|t| t.text() != n)) {
                continue;
            }
            if let Some(t) = c.ty() {
                attr.deprecated_in_type(&t);
            }
        }
        out.extend(attr.diags);
    };
    let erased_components: Vec<Type> = cx
        .header
        .record
        .as_ref()
        .map(|r| {
            r.components
                .iter()
                .map(|(_, t, _)| cx.types.erasure(t))
                .collect()
        })
        .unwrap_or_default();
    let canonical = members.iter().enumerate().position(|(member, m)| match m {
        ast::Member::CompactConstructorDecl(_) => true,
        ast::Member::ConstructorDecl(_) => cx
            .header
            .methods
            .iter()
            .position(|s| *s == crate::enter::MethodSource::Declared { member })
            .and_then(|i| cx.info.methods.get(i))
            .is_some_and(|info| {
                info.params.len() == erased_components.len()
                    && info
                        .params
                        .iter()
                        .zip(&erased_components)
                        .all(|(a, b)| cx.types.erasure(a) == *b)
            }),
        _ => false,
    });
    if interleaved && !cx.sources.options.defers_lints() {
        component_types(&mut out, None);
        if canonical.is_none() {
            component_types(&mut out, None);
        }
        for (index, member) in members.iter().enumerate() {
            let mut lints = member_lints(cx, method_of[index], member, &mut out);
            if matches!(member, ast::Member::CompactConstructorDecl(_)) {
                component_types(&mut lints.own, None);
                keep_deferred(cx, &mut lints.own, &mut out);
            }
            per_member.push(lints);
        }
        return (out, RecordLints::default(), per_member);
    }
    if interleaved {
        let queues = |now: &mut Vec<merapi_diag::Diagnostic>| {
            let mut attr = Attr::new(cx, false);
            let mut lints = MemberLints::default();
            for c in &components {
                if let Some(t) = c.ty() {
                    attr.deprecated_in_type(&t);
                }
                let mut queue = std::mem::take(&mut attr.diags);
                keep_deferred(cx, &mut queue, now);
                lints.push(c.syntax().text_range(), queue);
            }
            lints
        };
        let fields = RecordLints {
            components: queues(&mut out),
            implicit_constructor: canonical.is_none(),
        };
        if fields.implicit_constructor {
            queues(&mut out);
        }
        for (index, member) in members.iter().enumerate() {
            let mut lints = member_lints(cx, method_of[index], member, &mut out);
            if matches!(member, ast::Member::CompactConstructorDecl(_)) {
                let parameters = queues(&mut out).drain();
                lints.push(member.syntax().text_range(), parameters);
            }
            per_member.push(lints);
        }
        return (out, fields, per_member);
    }
    component_types(&mut out, None);
    let has_ctor = members.iter().any(|m| {
        matches!(
            m,
            ast::Member::ConstructorDecl(_) | ast::Member::CompactConstructorDecl(_)
        )
    });
    let is_ctor = |m: &ast::Member| {
        matches!(
            m,
            ast::Member::ConstructorDecl(_) | ast::Member::CompactConstructorDecl(_)
        )
    };
    if !has_ctor {
        component_types(&mut out, None);
    }
    for (index, member) in members.iter().enumerate().filter(|(_, m)| is_ctor(m)) {
        match member {
            ast::Member::CompactConstructorDecl(_) => component_types(&mut out, None),
            _ => {
                member_signature_deprecations(cx, method_of[index], member, [0, 2, 1, 3], &mut out)
            }
        }
    }
    for (index, member) in members.iter().enumerate().filter(|(_, m)| !is_ctor(m)) {
        member_signature_deprecations(cx, method_of[index], member, [0, 2, 1, 3], &mut out);
    }
    if canonical.is_none() && has_ctor {
        component_types(&mut out, None);
    }
    for c in &components {
        let Some(name) = c.name() else {
            continue;
        };
        let explicit = members.iter().any(|m| match m {
            ast::Member::MethodDecl(md) => {
                md.name().is_some_and(|n| n.text() == name.text())
                    && md.parameters().is_none_or(|p| p.params().next().is_none())
            }
            _ => false,
        });
        if !explicit {
            component_types(&mut out, Some(name.text()));
        }
    }
    (out, RecordLints::default(), per_member)
}

fn member_signature_deprecations(
    cx: &crate::attr::ClassCx<'_>,
    method: Option<usize>,
    member: &ast::Member,
    warnings: [usize; 4],
    out: &mut Vec<merapi_diag::Diagnostic>,
) {
    let (found, _) = signature_lints(cx, method, member);
    if found.is_empty() {
        return;
    }
    for (errors, order) in [(true, [0, 2, 1, 3]), (false, warnings)] {
        for group in order {
            out.extend(
                found
                    .iter()
                    .filter(|(g, _, d)| *g == group && is_error(d) == errors)
                    .map(|(_, _, d)| d.clone()),
            );
        }
    }
}

fn is_error(d: &merapi_diag::Diagnostic) -> bool {
    d.severity == merapi_diag::Severity::Error
}

fn keep_deferred(
    cx: &crate::attr::ClassCx<'_>,
    lints: &mut Vec<merapi_diag::Diagnostic>,
    now: &mut Vec<merapi_diag::Diagnostic>,
) {
    let options = &cx.sources.options;
    let later = |d: &merapi_diag::Diagnostic| {
        if options.defers_lints() {
            is_error(d) || crate::deferred::is_deferred(d, options.javac)
        } else {
            d.key.code != lm::AUXILIARY_CLASS_ACCESSED.code
        }
    };
    if !lints.iter().all(later) {
        let (keep, immediate) = lints.drain(..).partition(later);
        *lints = keep;
        now.extend::<Vec<_>>(immediate);
    }
}

fn member_lints(
    cx: &crate::attr::ClassCx<'_>,
    method: Option<usize>,
    member: &ast::Member,
    now: &mut Vec<merapi_diag::Diagnostic>,
) -> MemberLints {
    let node = member.syntax();
    let mut lints = MemberLints::default();
    if !cx.sources.options.defers_lints() {
        member_signature_deprecations(cx, method, member, [0, 1, 2, 3], &mut lints.own);
        keep_deferred(cx, &mut lints.own, now);
        return lints;
    }
    let (mut found, strict) = signature_lints(cx, method, member);
    match member {
        ast::Member::FieldDecl(f) => {
            if found.is_empty() && !cx.sources.has_dangling() {
                return lints;
            }
            for d in f.declarators() {
                let range = d.syntax().text_range();
                let mut types: Vec<_> = found.iter().map(|(_, _, d)| d.clone()).collect();
                keep_deferred(cx, &mut types, now);
                cx.sources.repeat_entered(cx, &mut types);
                let mut queue = cx.sources.dangling_at(cx.file, range.start());
                queue.append(&mut types);
                lints.push(range, queue);
            }
        }
        ast::Member::MethodDecl(_)
        | ast::Member::ConstructorDecl(_)
        | ast::Member::CompactConstructorDecl(_) => {
            let dangling = match cx.sources.has_dangling() {
                true => cx.sources.dangling_at(cx.file, start(node)),
                false => Vec::new(),
            };
            if strict {
                let at = crate::enter::node_span(cx.file, name_pos(node), node);
                lints.own.extend(crate::enter::strictfp_warning(
                    merapi_model::Flags::STRICT,
                    at,
                ));
            }
            if found.is_empty() {
                cx.sources.repeat_entered(cx, &mut lints.own);
                lints.own.splice(0..0, dangling);
                return lints;
            }
            let javac = cx.sources.options.javac;
            for group in [0, 2, 1, 3] {
                now.extend(
                    found
                        .extract_if(.., |(g, _, d)| {
                            *g == group && !is_error(d) && !crate::deferred::is_deferred(d, javac)
                        })
                        .map(|(_, _, d)| d),
                );
            }
            let of = |group: usize, error: bool| {
                found
                    .iter()
                    .filter(move |(g, _, d)| *g == group && is_error(d) == error)
                    .map(|(_, _, d)| d.clone())
            };
            let errors: Vec<_> = [0, 2, 1, 3].into_iter().flat_map(|g| of(g, true)).collect();
            lints
                .own
                .extend([0, 1, 3].into_iter().flat_map(|g| of(g, false)));
            cx.sources.repeat_entered(cx, &mut lints.own);
            lints.own.splice(0..0, errors.into_iter().chain(dangling));
            for (group, range, d) in found {
                if group == 2 && !is_error(&d) {
                    lints.push(range, vec![d]);
                }
            }
            for (_, queue) in &mut lints.rest {
                cx.sources.repeat_entered(cx, queue);
            }
        }
        _ => {}
    }
    lints
}

type SignatureLint = (usize, merapi_span::TextRange, merapi_diag::Diagnostic);

fn signature_lints(
    cx: &crate::attr::ClassCx<'_>,
    method: Option<usize>,
    member: &ast::Member,
) -> (Vec<SignatureLint>, bool) {
    let mut found = Vec::new();
    let mut attr = Attr::new(cx, false);
    if let Some(mi) = method {
        for v in cx.info.methods[mi].type_params.iter() {
            if let Some(info) = cx.model.type_var_info(*v) {
                attr.scope.vars.push((info.name, *v, false));
            }
        }
    }
    let mut ty = None;
    let (mods, tps, params, throws) = match member {
        ast::Member::FieldDecl(f) => {
            ty = f.ty();
            (f.modifiers(), None, None, None)
        }
        ast::Member::MethodDecl(m) => {
            ty = m.return_type();
            (
                m.modifiers(),
                m.type_parameters(),
                m.parameters(),
                m.throws_clause(),
            )
        }
        ast::Member::ConstructorDecl(c) => (
            c.modifiers(),
            c.type_parameters(),
            c.parameters(),
            c.throws_clause(),
        ),
        ast::Member::CompactConstructorDecl(c) => (c.modifiers(), None, None, None),
        _ => return (found, false),
    };
    attr.suppress |= crate::lint::decl_suppressions(member.syntax(), mods.as_ref());
    let info = method.and_then(|mi| cx.info.methods.get(mi));
    let mut visit = |group: usize, owner: Option<&SyntaxNode>, t: ast::Type, known| {
        let ty = attr.signature_type(&t, known);
        attr.deprecated_in(&t, &ty);
        if !attr.diags.is_empty() {
            let range = owner.unwrap_or_else(|| t.syntax()).text_range();
            found.extend(attr.diags.drain(..).map(|d| (group, range, d)));
        }
    };
    for b in tps.iter().flat_map(|t| t.params()).flat_map(|p| p.bounds()) {
        visit(0, None, b, None);
    }
    if let Some(t) = ty {
        visit(1, None, t, info.and_then(|i| return_type(i, member)));
    }
    for (i, p) in params.iter().flat_map(|l| l.params()).enumerate() {
        if let Some(t) = p.ty() {
            visit(
                2,
                Some(p.syntax()),
                t,
                info.and_then(|m| parameter_type(m, i, &p)),
            );
        }
    }
    for t in throws.iter().flat_map(|t| t.types()) {
        visit(3, None, t, None);
    }
    let strict = mods.is_some_and(|m| m.has(SyntaxKind::STRICTFP_KW));
    (found, strict)
}

fn element_type(t: &Type, dims: usize) -> Option<&Type> {
    (0..dims).try_fold(t, |t, _| match t {
        Type::Array(e) => Some(&**e),
        _ => None,
    })
}

pub(crate) fn parameter_type<'t>(
    info: &'t MethodInfo,
    index: usize,
    p: &ast::Parameter,
) -> Option<&'t Type> {
    let dims = p.dims() + usize::from(p.is_varargs());
    element_type(info.params.get(index)?, dims)
}

pub(crate) fn return_type<'t>(info: &'t MethodInfo, member: &ast::Member) -> Option<&'t Type> {
    match member {
        ast::Member::MethodDecl(m) => element_type(&info.ret, m.extra_dims()),
        _ => None,
    }
}

fn field_positions(members: &[ast::Member]) -> Vec<(String, merapi_span::TextSize)> {
    let mut out = Vec::new();
    for member in members {
        if let ast::Member::FieldDecl(f) = member {
            for d in f.declarators() {
                if let Some(t) = d.name() {
                    out.push((t.text().to_string(), t.text_range().start()));
                }
            }
        }
    }
    out
}

pub(crate) fn autocloseable_class(
    cx: &crate::attr::ClassCx<'_>,
    members: &[ast::Member],
    decl_pos: merapi_span::TextSize,
    class_node: &SyntaxNode,
) -> Vec<merapi_diag::Diagnostic> {
    let mut attr = Attr::new(cx, false);
    let this = cx.this_type.clone();
    let Some(close) = attr.interrupted_close(&this, false) else {
        return Vec::new();
    };
    let shown = attr.display(&this);
    if close.class == cx.class && cx.sources.options.javac >= 26 {
        let pos = members
            .iter()
            .find_map(|m| match m {
                ast::Member::MethodDecl(md)
                    if md.name().is_some_and(|n| n.text() == "close")
                        && md.parameters().is_none_or(|p| p.params().next().is_none()) =>
                {
                    Some(name_pos(md.syntax()))
                }
                _ => None,
            })
            .unwrap_or(decl_pos);
        let at = attr.span_at(pos, class_node);
        attr.warn(
            "try",
            lm::TRY_RESOURCE_CAN_THROW_INTERRUPTED_EXC,
            at,
            &[shown],
        );
    } else {
        let at = attr.span_at(decl_pos, class_node);
        attr.warn("try", lm::TRY_RESOURCE_THROWS_INTERRUPTED_EXC, at, &[shown]);
    }
    attr.diags
}

type FirstReference<'a> = &'a dyn Fn(Symbol) -> Option<merapi_span::TextSize>;

type FirstReferences = rustc_hash::FxHashMap<Symbol, merapi_span::TextSize>;

pub(crate) fn first_references<'u>(
    class: ClassId,
    methods: &[crate::ir::MethodUnit],
    initializers: &[crate::ir::Initializer],
    constants: &[(merapi_span::TextSize, crate::ir::Expr)],
    nested: impl Iterator<Item = &'u crate::ir::ClassUnit>,
) -> FirstReferences {
    use crate::ir::{Expr, ExprKind, Initializer, MethodUnit, Stmt};
    struct Scan {
        class: ClassId,
        enclosing: Vec<Symbol>,
        first: FirstReferences,
    }
    impl Scan {
        fn expr(&mut self, e: &Expr) {
            let depth = self.enclosing.len();
            match &e.kind {
                ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. }
                    if field.owner == self.class && !self.enclosing.contains(&field.name) =>
                {
                    let first = self.first.entry(field.name).or_insert(e.pos);
                    *first = e.pos.min(*first);
                    self.enclosing.push(field.name);
                }
                ExprKind::Lambda(l) => self.stmts(&l.body.stmts),
                _ => {}
            }
            e.for_each_child(&mut |c| self.expr(c));
            self.enclosing.truncate(depth);
        }

        fn stmts(&mut self, all: &[Stmt]) {
            for s in all {
                s.visit_parts(&mut |part| match part {
                    crate::walk::Part::Expr(e) => self.expr(e),
                    crate::walk::Part::Stmt(s) => self.stmts(std::slice::from_ref(s)),
                });
            }
        }

        fn members(
            &mut self,
            methods: &[MethodUnit],
            initializers: &[Initializer],
            constants: &[(merapi_span::TextSize, Expr)],
        ) {
            for body in methods.iter().filter_map(|m| m.body.as_ref()) {
                self.stmts(&body.stmts);
            }
            for i in initializers {
                match i {
                    Initializer::Field { value, .. } => self.expr(value),
                    Initializer::Block { body, .. } => self.stmts(&body.stmts),
                }
            }
            for (_, value) in constants {
                self.expr(value);
            }
        }
    }
    let mut scan = Scan {
        class,
        enclosing: Vec::new(),
        first: FirstReferences::default(),
    };
    scan.members(methods, initializers, constants);
    for unit in nested {
        scan.members(&unit.methods, &unit.initializers, &unit.constant_inits);
    }
    scan.first
}

pub(crate) fn class_lints(
    cx: &crate::attr::ClassCx<'_>,
    first_reference: FirstReference<'_>,
    members: &[ast::Member],
    decl_pos: merapi_span::TextSize,
    class_node: &SyntaxNode,
) -> Vec<merapi_diag::Diagnostic> {
    let mut attr = Attr::new(cx, false);
    let at = attr.span_at(decl_pos, class_node);
    if cx.sources.options.lints & const { crate::lint::category_bit("serial") } != 0 {
        attr.lint_serial(members, at, class_node, first_reference);
    }
    attr.diags
}

impl Attr<'_, '_> {
    fn lint_default_ctor(&mut self, at: Span) {
        use merapi_model::Flags;
        let cx = self.cx;
        let info = cx.info;
        let model = self.model();
        if cx.sources.options.lints & const { crate::lint::category_bit("missing-explicit-ctor") }
            == 0
            || cx.sources.options.source < 9
            || info.flags.contains(Flags::ENUM)
            || info
                .superclass_id()
                .is_some_and(|c| model.class_name(c).as_str() == "java/lang/Record")
            || !info
                .flags
                .intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
            || !cx
                .header
                .methods
                .contains(&crate::enter::MethodSource::DefaultConstructor)
        {
            return;
        }
        let mut current = info.nesting;
        for _ in 0..64 {
            match current {
                merapi_model::Nesting::TopLevel => break,
                merapi_model::Nesting::Member { outer } => {
                    let Ok(o) = model.complete(outer) else {
                        return;
                    };
                    if !o
                        .flags
                        .intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
                    {
                        return;
                    }
                    current = o.nesting;
                }
                _ => return,
            }
        }
        let name = model.class_name(cx.class);
        let Some((package, _)) = name.as_str().rsplit_once('/') else {
            return;
        };
        let module = model.class_module(cx.class);
        let Some(minfo) = crate::modules::effective_module_info(model, cx.sources, module) else {
            return;
        };
        let exported = minfo
            .exports
            .iter()
            .any(|e| e.package.as_str() == package && e.to.is_empty());
        if exported {
            let args = [
                self.types().class_symbol(cx.class),
                package.replace('/', "."),
                model.module_name(module).to_string(),
            ];
            self.warn(
                "missing-explicit-ctor",
                lm::MISSING_EXPLICIT_CTOR,
                at,
                &args,
            );
        }
    }

    fn close_methods(&self, mt: &merapi_types::Types<'_>, site: &Type) -> Vec<MethodId> {
        use merapi_model::Flags;
        let mut classes: Vec<ClassId> = Vec::new();
        let mut current = mt.supertype(site).and_then(|t| t.class_id());
        if let Some(class) = site.class_id() {
            current = Some(class);
        }
        while let Some(class) = current {
            classes.push(class);
            current = self
                .model()
                .complete(class)
                .ok()
                .and_then(|info| info.superclass_id());
        }
        for class in mt.closure(site).iter().filter_map(Type::class_id) {
            if !classes.contains(&class) {
                classes.push(class);
            }
        }
        classes
            .into_iter()
            .flat_map(|c| {
                let mut found = self.model().methods_named(c, "close").unwrap_or_default();
                found.retain(|m| m.class == c);
                found
            })
            .filter(|&m| {
                self.model().method(m).is_some_and(|info| {
                    info.params.is_empty()
                        && !info
                            .flags
                            .intersects(Flags(Flags::PRIVATE.0 | Flags::SYNTHETIC.0))
                })
            })
            .collect()
    }

    fn resolved_close(&self, site: &Type) -> Option<(MethodId, Vec<Type>)> {
        use merapi_model::Flags;
        let mt = self.types().mt?;
        let is_abstract = |m: MethodId| {
            mt.method_flags(m)
                .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
        };
        let better = |a: MethodId, b: MethodId| {
            self.types().is_subclass(a.class, b.class)
                || !self.types().is_subclass(b.class, a.class) && !is_abstract(a) && is_abstract(b)
        };
        let mut best: Vec<MethodId> = Vec::new();
        for m in self.close_methods(mt, site) {
            if best.iter().all(|&b| better(m, b)) {
                best = vec![m];
            } else if !best.iter().all(|&b| better(b, m)) {
                best.insert(0, m);
            }
        }
        if best.len() > 1 {
            best.reverse();
            best.swap(0, 1);
            if !best.iter().all(|&m| is_abstract(m)) {
                return None;
            }
        }
        let mut thrown = best
            .iter()
            .map(|&m| mt.method_type(site, m).throws.to_vec());
        let first = thrown.next()?;
        Some((
            best[0],
            thrown.fold(first, |a, b| mt.intersect_thrown(&a, &b)),
        ))
    }

    fn interrupted_close(&self, ty: &Type, use_site: bool) -> Option<MethodId> {
        use merapi_model::Flags;
        let mut site = ty.clone();
        while let (Type::TypeVar(v), Some(mt)) = (&site, self.types().mt) {
            site = mt.type_var_upper(*v);
        }
        let auto = self.syms().auto_closeable;
        if matches!(site, Type::Error)
            || !self.types().is_subtype(ty, &Type::class(auto))
            || self.types().is_same_type(ty, &Type::class(auto))
        {
            return None;
        }
        let (close, thrown) = self.resolved_close(&site)?;
        let overrides = self.types().is_subclass(close.class, auto)
            || self.cx.sources.options.javac >= 26
                && self.model().method(close).is_some_and(|info| {
                    !info
                        .flags
                        .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
                });
        let declared = use_site || close.class != auto || self.cx.sources.options.javac <= 25;
        (overrides && declared && self.throws_interrupted(&thrown)).then_some(close)
    }

    fn throws_interrupted(&self, thrown: &[Type]) -> bool {
        let Some(ie) = self.model().find("java/lang/InterruptedException") else {
            return false;
        };
        let ie = Type::class(ie);
        thrown.iter().any(|t| self.types().is_subtype(&ie, t))
    }

    pub(crate) fn lint_intersection_close(&mut self, site: &Type, at: Span) {
        if self.interrupted_close(site, false).is_some() {
            let shown = self.display(site);
            self.warn("try", lm::TRY_RESOURCE_THROWS_INTERRUPTED_EXC, at, &[shown]);
        }
    }

    pub(crate) fn lint_resource_close(&mut self, ty: &Type, at: Span) {
        if self.interrupted_close(ty, true).is_some() {
            let shown = self.display(ty);
            self.warn("try", lm::TRY_RESOURCE_THROWS_INTERRUPTED_EXC, at, &[shown]);
        }
    }

    fn serializable(&self, ty: &Type, name: &str) -> bool {
        match self.model().find(name) {
            Some(s) => self.types().is_subtype(ty, &Type::class(s)),
            None => false,
        }
    }

    fn ecj_needs_serial_version(&self) -> bool {
        use merapi_model::Flags;
        let info = self.cx.info;
        let model = self.model();
        let named = |t: &Type, name: &str| {
            t.class_id()
                .is_some_and(|c| model.class_name(c).as_str() == name)
        };
        let method = |name: &str, param: Option<&str>| {
            info.methods.iter().find(|m| {
                m.name.as_str() == name
                    && m.params.len() == usize::from(param.is_some())
                    && param.is_none_or(|p| named(&m.params[0], p))
            })
        };
        let throws_only = |m: &merapi_model::MethodInfo, name: &str| {
            m.throws.len() == 1 && named(&m.throws[0], name)
        };
        let stream = |name: &str, param: &str| {
            method(name, Some(param)).is_some_and(|m| {
                m.flags == Flags::PRIVATE
                    && matches!(m.ret, Type::Void)
                    && throws_only(m, "java/io/IOException")
            })
        };
        let replaced = method("writeReplace", None).is_some_and(|m| {
            named(&m.ret, "java/lang/Object") && throws_only(m, "java/io/ObjectStreamException")
        });
        let declared = info.fields.iter().any(|f| {
            f.name.as_str() == "serialVersionUID"
                && f.flags.contains(Flags(Flags::STATIC.0 | Flags::FINAL.0))
                && f.ty == Type::Primitive(merapi_model::PrimitiveType::Long)
        });
        !declared
            && !replaced
            && !self.serializable(&self.cx.this_type, "java/io/Externalizable")
            && !(stream("writeObject", "java/io/ObjectOutputStream")
                && stream("readObject", "java/io/ObjectInputStream"))
    }

    fn lint_serial(
        &mut self,
        members: &[ast::Member],
        at: Span,
        node: &SyntaxNode,
        first_reference: FirstReference<'_>,
    ) {
        use merapi_model::Flags;
        let info = self.cx.info;
        let anonymous =
            self.cx.sources.classes()[self.cx.index].kind == crate::enter::NestKind::Anonymous;
        if anonymous
            || info.flags.contains(Flags::ANNOTATION)
            || !self.serializable(&self.cx.this_type, "java/io/Serializable")
        {
            return;
        }
        if self.syms().ecj
            && info
                .superclass_id()
                .and_then(|c| self.model().complete(c).ok())
                .is_some_and(|i| i.flags.contains(Flags::FINAL))
        {
            return;
        }
        let kind = if info.is_interface() {
            SerialKind::Interface
        } else if info.flags.contains(Flags::ENUM) {
            SerialKind::Enum
        } else if info
            .superclass_id()
            .is_some_and(|c| self.model().class_name(c).as_str() == "java/lang/Record")
        {
            SerialKind::Record
        } else {
            SerialKind::Class
        };
        let svuid_only = self.checks_only_svuid();
        if svuid_only && matches!(kind, SerialKind::Enum | SerialKind::Interface) {
            return;
        }
        if !svuid_only && kind != SerialKind::Class {
            self.serial_special(kind, members, node);
            return;
        }
        let name = self.display(&Type::class(self.cx.class));
        if !svuid_only {
            self.serial_ctor_access(at);
        }
        let missing = match self.cx.sources.options.ecj.active {
            true => self.ecj_needs_serial_version(),
            false => {
                kind == SerialKind::Class
                    && !info
                        .fields
                        .iter()
                        .any(|f| f.name.as_str() == "serialVersionUID")
            }
        };
        if missing {
            let (at, name) = if self.cx.sources.options.ecj.active {
                match ast::TypeDecl::cast(node.clone()).and_then(|d| crate::enter::decl_name(&d)) {
                    Some(tok) => (
                        Span::new(self.cx.file, tok.text_range()),
                        ast::token_name(&tok).to_string(),
                    ),
                    None => (at, String::new()),
                }
            } else {
                (at, name)
            };
            self.warn("serial", lm::MISSING_SVUID, at, std::slice::from_ref(&name));
        }
        if self.syms().ecj {
            return;
        }
        let spf = info
            .fields
            .iter()
            .any(|f| f.name.as_str() == "serialPersistentFields");
        let positions = field_positions(members);
        let header = self.cx.header;
        let mut elems: Vec<(Option<usize>, Option<usize>)> = Vec::new();
        for (mi, member) in members.iter().enumerate() {
            match member {
                ast::Member::FieldDecl(_) => {
                    for (fi, fs) in header.fields.iter().enumerate() {
                        if fs.member == mi {
                            elems.push((Some(fi), None));
                        }
                    }
                }
                ast::Member::MethodDecl(_) => {
                    if let Some(i) = header
                        .methods
                        .iter()
                        .position(|m| *m == crate::enter::MethodSource::Declared { member: mi })
                    {
                        elems.push((None, Some(i)));
                    }
                }
                _ => {}
            }
        }
        for fi in 0..info.fields.len() {
            if !elems.iter().any(|(f, _)| *f == Some(fi)) {
                elems.push((Some(fi), None));
            }
        }
        let externalizable = self.serializable(&self.cx.this_type, "java/io/Externalizable");
        let mut appropriate: Vec<(Symbol, Span)> = Vec::new();
        for (field, method) in elems {
            if svuid_only
                && field.is_none_or(|fi| info.fields[fi].name.as_str() != "serialVersionUID")
            {
                continue;
            }
            if let Some(mi) = method {
                if let Some(found) = self.serial_method(mi, members, node, externalizable) {
                    appropriate.push(found);
                }
                continue;
            }
            let Some(fi) = field else {
                continue;
            };
            let f = &info.fields[fi];
            if f.flags.contains(Flags::SYNTHETIC) {
                continue;
            }
            let pos = positions
                .iter()
                .find(|(n, _)| n == f.name.as_str())
                .map(|(_, p)| *p)
                .unwrap_or(at.range.start());
            let mut warn = |this: &mut Self, key: MessageKey, args: &[String]| {
                this.warn_serial_field(key, f.name, pos, node, first_reference, args);
            };
            if !svuid_only
                && !spf
                && !f.flags.contains(Flags::TRANSIENT)
                && !f.flags.contains(Flags::STATIC)
            {
                let ty = f.ty.clone();
                if !ty.is_primitive() && !self.serializable(&ty, "java/io/Serializable") {
                    warn(self, lm::NON_SERIALIZABLE_INSTANCE_FIELD, &[]);
                } else if let Type::Array(_) = ty {
                    let mut element = ty.clone();
                    while let Type::Array(e) = element {
                        element = (*e).clone();
                    }
                    if !element.is_primitive()
                        && !crate::enter::is_erroneous_type(self.model(), &element)
                        && !self.serializable(&element, "java/io/Serializable")
                    {
                        let shown = self.display(&element);
                        warn(self, lm::NON_SERIALIZABLE_INSTANCE_FIELD_ARRAY, &[shown]);
                    }
                }
            }
            match f.name.as_str() {
                "serialVersionUID" => self.serial_svuid(fi, &mut warn),
                "serialPersistentFields" => {
                    let wanted = Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::FINAL.0;
                    if f.flags.0 & wanted != wanted {
                        warn(self, lm::IMPROPER_SPF, &[]);
                    }
                    let osf = self
                        .model()
                        .find("java/io/ObjectStreamField")
                        .map(|c| Type::Array(std::sync::Arc::new(Type::class(c))));
                    if osf.is_none_or(|t| !self.types().is_same_type(&f.ty, &t)) {
                        warn(self, lm::OSF_ARRAY_SPF, &[]);
                    }
                    if externalizable {
                        warn(self, lm::INEFFECTUAL_SERIAL_FIELD_EXTERNALIZABLE, &[]);
                    }
                    let init = header
                        .fields
                        .get(fi)
                        .and_then(|fs| match members.get(fs.member) {
                            Some(ast::Member::FieldDecl(d)) => d
                                .declarators()
                                .nth(fs.declarator)
                                .and_then(|v| v.initializer()),
                            _ => None,
                        });
                    if let Some(init) = init
                        && matches!(&init, ast::Expr::Literal(l) if l.syntax().text() == "null")
                    {
                        let at = self.span_at(start(init.syntax()), init.syntax());
                        self.warn("serial", lm::SPF_NULL_INIT, at, &[]);
                    }
                }
                _ => {}
            }
        }
        if self.cx.sources.options.value_classes() {
            self.value_serial(&appropriate, at);
        }
    }

    fn checks_only_svuid(&self) -> bool {
        let options = &self.cx.sources.options;
        options.javac < 18 && !options.ecj.active
    }

    fn warn_serial_field(
        &mut self,
        key: MessageKey,
        name: Symbol,
        declared: merapi_span::TextSize,
        node: &SyntaxNode,
        first_reference: FirstReference<'_>,
        args: &[String],
    ) {
        let first = match self.syms().ecj {
            true => None,
            false => first_reference(name).filter(|p| *p < declared),
        };
        let count = self.diags.len();
        let at = self.span_at(first.unwrap_or(declared), node);
        self.warn("serial", key, at, args);
        if first.is_some() {
            for d in &mut self.diags[count..] {
                d.declared_at = Some(declared);
            }
        }
    }

    fn serial_svuid(&mut self, fi: usize, warn: &mut dyn FnMut(&mut Self, MessageKey, &[String])) {
        use merapi_model::Flags;
        let f = &self.cx.info.fields[fi];
        let name = self.display(&Type::class(self.cx.class));
        let args = std::slice::from_ref(&name);
        let first_only = self.checks_only_svuid();
        if !(f.flags.contains(Flags::STATIC) && f.flags.contains(Flags::FINAL)) {
            warn(self, lm::IMPROPER_SVUID, args);
            if first_only {
                return;
            }
        }
        if f.ty != Type::Primitive(PrimitiveType::Long) {
            warn(self, lm::LONG_SVUID, args);
            if first_only {
                return;
            }
        }
        if crate::body::field_constant(self.cx, fi).is_none() {
            warn(self, lm::CONSTANT_SVUID, args);
        }
    }

    fn serial_special(&mut self, kind: SerialKind, members: &[ast::Member], node: &SyntaxNode) {
        let cx = self.cx;
        let newer = cx.sources.options.javac >= 22;
        let externalizable = kind != SerialKind::Interface
            && newer
            && self.serializable(&cx.this_type, "java/io/Externalizable");
        if kind == SerialKind::Enum && newer {
            let file = cx.sources.classes()[cx.index].file;
            for constant in cx.sources.enum_constants(cx.index) {
                let Some(index) = constant
                    .body()
                    .and_then(|b| cx.sources.class_at(file, b.syntax()))
                else {
                    continue;
                };
                let model = cx.model;
                let (Ok(info), Some(header)) = (
                    model.complete(cx.sources.classes()[index].id),
                    cx.sources.header(model, index),
                ) else {
                    continue;
                };
                let body = cx.sources.members(index);
                self.serial_members(kind, info, header, &body, node, externalizable);
            }
        }
        self.serial_members(kind, cx.info, cx.header, members, node, externalizable);
    }

    fn serial_members(
        &mut self,
        kind: SerialKind,
        info: &merapi_model::ClassInfo,
        header: &crate::enter::Header,
        members: &[ast::Member],
        node: &SyntaxNode,
        externalizable: bool,
    ) {
        use merapi_model::Flags;
        for (mi, member) in members.iter().enumerate() {
            match member {
                ast::Member::FieldDecl(d) => {
                    for v in d.declarators() {
                        let Some(t) = v.name() else {
                            continue;
                        };
                        let name = t.text().to_string();
                        if !matches!(name.as_str(), "serialVersionUID" | "serialPersistentFields") {
                            continue;
                        }
                        let at = self.span_at(t.text_range().start(), node);
                        match (kind, name.as_str()) {
                            (SerialKind::Enum, _) => {
                                self.warn("serial", lm::INEFFECTUAL_SERIAL_FIELD_ENUM, at, &[name]);
                            }
                            (SerialKind::Record, "serialPersistentFields") => {
                                self.warn("serial", lm::INEFFECTUAL_SERIAL_FIELD_RECORD, at, &[]);
                            }
                            (SerialKind::Interface, "serialPersistentFields") => {
                                self.warn(
                                    "serial",
                                    lm::INEFFECTUAL_SERIAL_FIELD_INTERFACE,
                                    at,
                                    &[],
                                );
                            }
                            _ => {
                                if let Some(fi) =
                                    info.fields.iter().position(|f| f.name.as_str() == name)
                                {
                                    self.serial_svuid(fi, &mut |this, key, args| {
                                        this.warn("serial", key, at, args);
                                    });
                                }
                            }
                        }
                    }
                }
                ast::Member::MethodDecl(_) => {
                    let Some(i) = header
                        .methods
                        .iter()
                        .position(|m| *m == crate::enter::MethodSource::Declared { member: mi })
                    else {
                        continue;
                    };
                    let Some(m) = info.methods.get(i) else {
                        continue;
                    };
                    let name = m.name.as_str();
                    let at = self.span_at(name_pos(member.syntax()), node);
                    let shown = name.to_string();
                    let serial = matches!(
                        name,
                        "writeObject"
                            | "writeReplace"
                            | "readObject"
                            | "readObjectNoData"
                            | "readResolve"
                    );
                    match kind {
                        SerialKind::Enum => {
                            if serial {
                                self.warn(
                                    "serial",
                                    lm::INEFFECTUAL_SERIAL_METHOD_ENUM,
                                    at,
                                    &[shown],
                                );
                            } else if externalizable && self.extern_method(m) {
                                self.warn(
                                    "serial",
                                    lm::INEFFECTUAL_EXTERN_METHOD_ENUM,
                                    at,
                                    &[shown],
                                );
                            }
                        }
                        SerialKind::Record => match name {
                            "writeReplace" | "readResolve" => {
                                self.serial_method(i, members, node, false);
                            }
                            "writeExternal" | "readExternal" => {
                                if externalizable && self.extern_method(m) {
                                    self.warn(
                                        "serial",
                                        lm::INEFFECTUAL_EXTERNALIZABLE_METHOD_RECORD,
                                        at,
                                        &[shown],
                                    );
                                }
                            }
                            _ if serial => {
                                self.warn(
                                    "serial",
                                    lm::INEFFECTUAL_SERIAL_METHOD_RECORD,
                                    at,
                                    &[shown],
                                );
                            }
                            _ => {}
                        },
                        SerialKind::Interface => match name {
                            "readObject" | "readObjectNoData" | "writeObject" => {
                                if !m.flags.contains(Flags::PRIVATE) {
                                    self.warn(
                                        "serial",
                                        lm::NON_PRIVATE_METHOD_WEAKER_ACCESS,
                                        at,
                                        &[],
                                    );
                                }
                            }
                            "writeReplace" | "readResolve" if m.flags.contains(Flags::DEFAULT) => {
                                self.warn("serial", lm::DEFAULT_INEFFECTIVE, at, &[]);
                            }
                            _ => {}
                        },
                        SerialKind::Class => {}
                    }
                }
                _ => {}
            }
        }
    }

    fn extern_method(&self, m: &merapi_model::MethodInfo) -> bool {
        use merapi_model::Flags;
        let arg = match m.name.as_str() {
            "writeExternal" => "java/io/ObjectOutput",
            "readExternal" => "java/io/ObjectInput",
            _ => return false,
        };
        m.flags.contains(Flags::PUBLIC)
            && !m.flags.contains(Flags::STATIC)
            && m.ret == Type::Void
            && m.params.len() == 1
            && self
                .model()
                .find(arg)
                .is_some_and(|c| self.types().is_same_type(&m.params[0], &Type::class(c)))
    }

    fn serial_method(
        &mut self,
        mi: usize,
        members: &[ast::Member],
        node: &SyntaxNode,
        externalizable: bool,
    ) -> Option<(Symbol, Span)> {
        use merapi_model::Flags;
        let m = self.cx.info.methods.get(mi)?;
        let name = m.name.as_str();
        if !matches!(
            name,
            "writeObject" | "writeReplace" | "readObject" | "readObjectNoData" | "readResolve"
        ) {
            return None;
        }
        let member = match self.cx.header.methods.get(mi) {
            Some(crate::enter::MethodSource::Declared { member }) => members.get(*member),
            _ => None,
        };
        let member = member?;
        let before = self.diags.len();
        let at = self.span_at(name_pos(member.syntax()), node);
        let shown = name.to_string();
        let one = std::slice::from_ref(&shown);
        let find = |this: &Self, n: &str| this.model().find(n).map(Type::class);
        let private_instance = matches!(name, "writeObject" | "readObject" | "readObjectNoData");
        if private_instance {
            if !m.flags.contains(Flags::PRIVATE) {
                self.warn("serial", lm::SERIAL_METHOD_NOT_PRIVATE, at, one);
            }
            if m.flags.contains(Flags::STATIC) {
                self.warn("serial", lm::SERIAL_METHOD_STATIC, at, one);
            }
        } else if m
            .flags
            .intersects(Flags(Flags::STATIC.0 | Flags::ABSTRACT.0))
        {
            self.warn("serial", lm::SERIAL_CONCRETE_INSTANCE_METHOD, at, one);
        }
        let expected = if private_instance {
            Type::Void
        } else {
            Type::class(self.syms().object)
        };
        if !self.types().is_same_type(&expected, &m.ret) {
            let args = [shown.clone(), self.display(&m.ret), self.display(&expected)];
            self.warn(
                "serial",
                lm::SERIAL_METHOD_UNEXPECTED_RETURN_TYPE,
                at,
                &args,
            );
        }
        let arg_type = match name {
            "writeObject" => Some("java/io/ObjectOutputStream"),
            "readObject" => Some("java/io/ObjectInputStream"),
            _ => None,
        };
        match arg_type {
            Some(arg) => {
                if m.params.len() != 1 {
                    let args = [shown.clone(), m.params.len().to_string()];
                    self.warn("serial", lm::SERIAL_METHOD_ONE_ARG, at, &args);
                } else if let Some(t) = find(self, arg)
                    && !self.types().is_same_type(&m.params[0], &t)
                {
                    let args = [shown.clone(), self.display(&t), self.display(&m.params[0])];
                    self.warn("serial", lm::SERIAL_METHOD_PARAMETER_TYPE, at, &args);
                }
            }
            None => {
                if !m.params.is_empty() {
                    let first = match member {
                        ast::Member::MethodDecl(d) => d
                            .parameters()
                            .and_then(|l| l.params().next())
                            .and_then(|p| p.name())
                            .map(|t| t.text_range().start()),
                        _ => None,
                    };
                    let pat = first.map(|p| self.span_at(p, node)).unwrap_or(at);
                    self.warn("serial", lm::SERIAL_METHOD_NO_ARGS, pat, one);
                }
            }
        }
        let declared: &[&str] = match name {
            "writeObject" => &["java/io/IOException"],
            "readObject" => &["java/io/IOException", "java/lang/ClassNotFoundException"],
            _ => &["java/io/ObjectStreamException"],
        };
        let unchecked: Vec<Type> = ["java/lang/RuntimeException", "java/lang/Error"]
            .iter()
            .filter_map(|n| find(self, n))
            .collect();
        let declared: Vec<Type> = declared.iter().filter_map(|n| find(self, n)).collect();
        for t in m.throws.iter() {
            if unchecked.iter().any(|u| self.types().is_subtype(t, u)) {
                continue;
            }
            if !declared.iter().any(|d| self.types().is_subtype(t, d)) {
                let args = [shown.clone(), self.display(t)];
                self.warn("serial", lm::SERIAL_METHOD_UNEXPECTED_EXCEPTION, at, &args);
                break;
            }
        }
        if private_instance && externalizable {
            self.warn(
                "serial",
                lm::INEFFECTUAL_SERIAL_METHOD_EXTERNALIZABLE,
                at,
                one,
            );
        }
        (self.diags.len() == before).then_some((m.name, at))
    }

    fn value_serial(&mut self, appropriate: &[(Symbol, Span)], at: Span) {
        use merapi_model::Flags;
        let model = self.model();
        let info = self.cx.info;
        let is_value = info.flags.contains(Flags::VALUE_CLASS);
        let number = model.find("java/lang/Number");
        let mut abstract_value_super = false;
        let mut sup = info.superclass_id();
        while let Some(c) = sup {
            if c == self.syms().object {
                break;
            }
            let Ok(si) = model.complete(c) else {
                break;
            };
            if si.flags.contains(Flags::VALUE_CLASS) && Some(c) != number {
                abstract_value_super = true;
                break;
            }
            sup = si.superclass_id();
        }
        let boxed = matches!(
            model.class_name(self.cx.class).as_str(),
            "java/lang/Boolean"
                | "java/lang/Byte"
                | "java/lang/Character"
                | "java/lang/Short"
                | "java/lang/Integer"
                | "java/lang/Long"
                | "java/lang/Float"
                | "java/lang/Double"
        );
        let declared = appropriate
            .iter()
            .any(|(n, _)| n.as_str() == "writeReplace");
        if !declared
            && (is_value || abstract_value_super)
            && !info.flags.contains(Flags::ABSTRACT)
            && !boxed
            && !self.inherits_write_replace()
        {
            let key = if is_value {
                lm::SERIALIZABLE_VALUE_CLASS_WITHOUT_WRITE_REPLACE_1
            } else {
                lm::SERIALIZABLE_VALUE_CLASS_WITHOUT_WRITE_REPLACE_2
            };
            self.warn("serial", key, at, &[]);
        }
        if is_value {
            for name in ["readObjectNoData", "writeObject", "readObject"] {
                if let Some((_, span)) = appropriate.iter().find(|(n, _)| n.as_str() == name) {
                    self.warn(
                        "serial",
                        lm::INEFFECTUAL_SERIAL_METHOD_VALUE_CLASS,
                        *span,
                        &[name.to_string()],
                    );
                }
            }
        }
    }

    fn inherits_write_replace(&self) -> bool {
        use merapi_model::Flags;
        let model = self.model();
        let mut class = Some(self.cx.class);
        let mut own = true;
        while let Some(c) = class {
            let Ok(ci) = model.complete(c) else {
                return false;
            };
            let found = ci.methods.iter().find(|m| {
                m.name.as_str() == "writeReplace"
                    && m.params.is_empty()
                    && (own || !m.flags.contains(Flags::PRIVATE))
            });
            if let Some(m) = found {
                let unchecked: Vec<Type> = ["java/lang/RuntimeException", "java/lang/Error"]
                    .iter()
                    .chain(["java/io/ObjectStreamException"].iter())
                    .filter_map(|n| model.find(n))
                    .map(Type::class)
                    .collect();
                return !m
                    .flags
                    .intersects(Flags(Flags::STATIC.0 | Flags::ABSTRACT.0))
                    && self
                        .types()
                        .is_same_type(&m.ret, &Type::class(self.syms().object))
                    && m.throws
                        .iter()
                        .all(|t| unchecked.iter().any(|u| self.types().is_subtype(t, u)));
            }
            own = false;
            class = ci.superclass_id();
        }
        false
    }

    fn serial_ctor_access(&mut self, at: Span) {
        use merapi_model::Flags;
        let info = self.cx.info;
        if self.serializable(&self.cx.this_type, "java/io/Externalizable") {
            let public_no_arg = info.methods.iter().any(|m| {
                m.is_constructor() && m.flags.contains(Flags::PUBLIC) && m.params.is_empty()
            });
            if !public_no_arg {
                self.warn(
                    "serial",
                    lm::EXTERNALIZABLE_MISSING_PUBLIC_NO_ARG_CTOR,
                    at,
                    &[],
                );
            }
            return;
        }
        let model = self.model();
        let mut current = info.superclass_id();
        for _ in 0..256 {
            let Some(c) = current else {
                return;
            };
            if !self.serializable(&Type::class(c), "java/io/Serializable") {
                break;
            }
            current = model.complete(c).ok().and_then(|i| i.superclass_id());
        }
        let Some(sup) = current else {
            return;
        };
        let Ok(sinfo) = model.complete(sup) else {
            return;
        };
        let inner = matches!(sinfo.nesting, merapi_model::Nesting::Member { .. })
            && !sinfo.flags.contains(Flags::STATIC)
            && !sinfo.is_interface();
        let bad = sinfo.methods.iter().any(|m| {
            m.is_constructor() && m.params.is_empty() && (m.flags.contains(Flags::PRIVATE) || inner)
        });
        if bad {
            let shown = crate::lints::qualified_name(model, sup);
            self.warn(
                "serial",
                lm::SERIALIZABLE_MISSING_ACCESS_NO_ARG_CTOR,
                at,
                &[shown],
            );
        }
    }

    pub(crate) fn lint_equals_hashcode(&mut self, at: Span) {
        use merapi_model::Flags;
        let info = self.cx.info;
        let anonymous =
            self.cx.sources.classes()[self.cx.index].kind == crate::enter::NestKind::Anonymous;
        let ecj = self.syms().ecj;
        if info.is_interface()
            || info.flags.contains(Flags::ENUM)
            || info.flags.contains(Flags::ANNOTATION)
            || !ecj && info.flags.contains(Flags::ABSTRACT)
        {
            return;
        }
        let model = self.model();
        if anonymous
            && !ecj
            && info
                .interfaces
                .first()
                .and_then(Type::class_id)
                .is_some_and(|i| model.class_name(i).as_str() == "java/util/Comparator")
        {
            return;
        }
        let declares = |methods: &[merapi_model::MethodInfo], name: &str, descriptor: &str| {
            methods.iter().any(|m| {
                m.name.as_str() == name
                    && m.descriptor.as_str() == descriptor
                    && !m.flags.contains(Flags::SYNTHETIC)
                    && (ecj || !m.flags.contains(Flags::ABSTRACT))
            })
        };
        if !declares(&info.methods, "equals", "(Ljava/lang/Object;)Z") {
            return;
        }
        let mut current = Some(self.cx.class);
        let mut hash = false;
        for _ in 0..256 {
            let Some(c) = current else {
                break;
            };
            if model.class_name(c).as_str() == "java/lang/Object" {
                break;
            }
            let Ok(ci) = model.complete(c) else {
                break;
            };
            if declares(&ci.methods, "hashCode", "()I") {
                hash = true;
                break;
            }
            current = ci.superclass_id();
        }
        if !hash {
            let at = match self.cx.sources.class_node(self.cx.index).filter(|_| ecj) {
                Some(node) => crate::check::ecj_type_name_range(&node)
                    .map_or(at, |range| Span::new(self.cx.file, range)),
                None => at,
            };
            let shown = if ecj {
                crate::unused::Short(model).short_class(self.cx.class)
            } else if anonymous {
                format!(
                    "<anonymous {}>",
                    model.class_name(self.cx.class).as_str().replace('/', ".")
                )
            } else {
                self.types().class_symbol(self.cx.class)
            };
            self.warn(
                "overrides",
                lm::OVERRIDE_EQUALS_BUT_NOT_HASHCODE,
                at,
                &[shown],
            );
        }
    }
}

pub(crate) fn type_name_pos(node: &SyntaxNode) -> merapi_span::TextSize {
    if node.kind() != SyntaxKind::CLASS_TYPE {
        return start(node);
    }
    let tokens: Vec<_> = node
        .children_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| !t.kind().is_trivia())
        .collect();
    match tokens.iter().rposition(|t| t.kind() == SyntaxKind::IDENT) {
        Some(i) if i > 0 && tokens[i - 1].kind() == SyntaxKind::DOT => {
            tokens[i - 1].text_range().start()
        }
        _ => start(node),
    }
}

pub(crate) fn name_pos(decl: &SyntaxNode) -> merapi_span::TextSize {
    decl.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == SyntaxKind::IDENT)
        .map(|t| t.text_range().start())
        .unwrap_or_else(|| start(decl))
}

pub(crate) fn qualified_name(model: &merapi_model::Model, class: ClassId) -> String {
    let flat = model.class_name(class).as_str().replace('/', ".");
    if let Ok(merapi_model::Nesting::Member { outer }) = model.complete(class).map(|i| i.nesting) {
        let outer_flat = model.class_name(outer).as_str().replace('/', ".");
        if let Some(simple) = flat.strip_prefix(&format!("{outer_flat}$")) {
            return format!("{}.{simple}", qualified_name(model, outer));
        }
    }
    flat
}

impl Attr<'_, '_> {
    pub(crate) fn deprecated_no_effect(&mut self, mods: Option<&ast::Modifiers>, at: Span) {
        if self.speculative || crate::enter::deprecation_flags(mods) == 0 {
            return;
        }
        self.warn(
            "deprecation",
            crate::lint_messages::DEPRECATED_ANNOTATION_HAS_NO_EFFECT,
            at,
            &["variable".to_string()],
        );
    }

    pub(crate) fn class_deprecation(&self, class: ClassId) -> merapi_model::Flags {
        self.cx.sources.class_deprecation(self.model(), class)
    }

    pub(crate) fn deprecated_in_type(&mut self, node: &ast::Type) {
        let mut ignored = Vec::new();
        let ty = self.scope.resolve_type(node, &mut ignored);
        self.deprecated_in(node, &ty);
    }

    pub(crate) fn parameterized_qualifier(&self, ct: &ast::ClassType) -> Option<(ast::Type, Type)> {
        let q = ct.qualifier()?;
        let mut cur = Some(q.clone());
        while let Some(c) = cur {
            if c.type_arguments().is_some() {
                let node = ast::Type::ClassType(q);
                let mut ignored = Vec::new();
                let ty = self.scope.resolve_type(&node, &mut ignored);
                return matches!(ty, Type::Class(_)).then_some((node, ty));
            }
            cur = c.qualifier();
        }
        None
    }

    pub(crate) fn deprecated_in(&mut self, node: &ast::Type, ty: &Type) {
        match (node, ty) {
            (ast::Type::ArrayType(a), Type::Array(c)) => {
                if let Some(e) = a.element() {
                    self.deprecated_in(&e, c);
                }
            }
            (ast::Type::ClassType(ct), Type::Class(c)) => {
                if let Some((q, qt)) = self.parameterized_qualifier(ct) {
                    self.deprecated_in(&q, &qt);
                    self.ecj_name_type(c.class, ty);
                    self.lint_deprecated_name(c.class, ct.syntax());
                } else {
                    self.ecj_name_type(c.class, ty);
                    self.lint_deprecated_type(c.class, ct.syntax());
                }
                if let Some(args) = ct.type_arguments() {
                    for (n, a) in args.args().zip(c.args.iter()) {
                        self.deprecated_in(&n, a);
                    }
                }
            }
            (ast::Type::WildcardType(w), Type::Wildcard(wt)) => {
                if let (
                    Some(b),
                    merapi_model::Wildcard::Extends(t) | merapi_model::Wildcard::Super(t),
                ) = (w.bound(), &**wt)
                {
                    self.deprecated_in(&b, t);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn lint_deprecated_type(&mut self, class: ClassId, node: &SyntaxNode) {
        if !self.syms().ecj
            && !is_reported_class(self.cx, class)
            && self
                .model()
                .complete(class)
                .is_ok_and(|info| info.nesting == merapi_model::Nesting::TopLevel)
        {
            return;
        }
        if let Some(qualifier) = node.children().find(|n| n.kind() == SyntaxKind::CLASS_TYPE)
            && let Ok(merapi_model::Nesting::Member { outer }) =
                self.model().complete(class).map(|info| info.nesting)
        {
            let written = ast::ClassType::cast(qualifier.clone()).and_then(|q| {
                let node = ast::Type::ClassType(q);
                self.scope.resolve_type(&node, &mut Vec::new()).class_id()
            });
            self.lint_deprecated_type(written.unwrap_or(outer), &qualifier);
        }
        self.lint_deprecated_name(class, node);
    }

    pub(crate) fn lint_deprecated_name(&mut self, class: ClassId, node: &SyntaxNode) {
        let tokens: Vec<_> = node
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| !t.kind().is_trivia())
            .collect();
        match tokens.iter().rposition(|t| t.kind() == SyntaxKind::IDENT) {
            Some(i) => self.deprecated_at(class, &tokens, i, node),
            None => self.check_class_ref(class, start(node), node),
        }
    }

    fn written_qualifier(
        &self,
        tokens: &[merapi_syntax::SyntaxToken],
        node: &SyntaxNode,
    ) -> Option<ClassId> {
        if node.children().any(|n| n.kind() == SyntaxKind::CLASS_TYPE) {
            return None;
        }
        let names = tokens.iter().filter(|t| t.kind() == SyntaxKind::IDENT);
        let mut names = names.map(ast::token_name);
        let (model, sources) = (self.model(), self.cx.sources);
        let member = |c: ClassId, name: &str| sources.find_member_type(model, c, name);
        let name = names.next()?;
        if let crate::enter::Lookup::Found(first) = self.scope.lookup_type_in_scope(&name, node) {
            return names.try_fold(first, |c, name| member(c, &name));
        }
        let names: Vec<_> = std::iter::once(name).chain(names).collect();
        (2..=names.len()).find_map(|n| {
            let found = sources.find(model, self.cx.scope.file_index, &names[..n].join("/"))?;
            names[n..].iter().try_fold(found, |c, name| member(c, name))
        })
    }

    fn deprecated_at(
        &mut self,
        class: ClassId,
        tokens: &[merapi_syntax::SyntaxToken],
        i: usize,
        node: &SyntaxNode,
    ) {
        let dotted = i > 0 && tokens[i - 1].kind() == SyntaxKind::DOT;
        if dotted
            && i > 1
            && tokens[i - 2].kind() == SyntaxKind::IDENT
            && let Ok(merapi_model::Nesting::Member { outer }) =
                self.model().complete(class).map(|info| info.nesting)
        {
            let written = self.written_qualifier(&tokens[..i - 1], node);
            self.deprecated_at(written.unwrap_or(outer), tokens, i - 2, node);
        }
        let pos = if dotted {
            tokens[i - 1].text_range().start()
        } else {
            tokens[i].text_range().start()
        };
        self.check_class_ref(class, pos, node);
    }

    pub(crate) fn check_written_type(
        &mut self,
        ty: &Type,
        pos: merapi_span::TextSize,
        node: &SyntaxNode,
    ) {
        match ty {
            Type::Array(element) => self.check_written_type(element, pos, node),
            Type::Class(c) => {
                match &c.outer {
                    Some(outer) => self.check_written_type(outer, pos, node),
                    None => self.check_written_outer(c.class, pos, node),
                }
                self.check_class_ref(c.class, pos, node);
                for a in c.args.iter() {
                    self.check_written_type(a, pos, node);
                }
            }
            Type::Wildcard(w) => {
                if let merapi_model::Wildcard::Extends(t) | merapi_model::Wildcard::Super(t) = &**w
                {
                    self.check_written_type(t, pos, node);
                }
            }
            _ => {}
        }
    }

    fn check_written_outer(
        &mut self,
        class: ClassId,
        pos: merapi_span::TextSize,
        node: &SyntaxNode,
    ) {
        let nesting = self.model().complete(class).map(|info| info.nesting);
        if let Ok(merapi_model::Nesting::Member { outer }) = nesting {
            self.check_written_outer(outer, pos, node);
            self.check_class_ref(outer, pos, node);
        }
    }

    pub(crate) fn check_class_ref(
        &mut self,
        class: ClassId,
        pos: merapi_span::TextSize,
        node: &SyntaxNode,
    ) {
        if self.syms().ecj {
            self.ecj_deprecated_class(class, pos, node);
        } else if !is_reported_class(self.cx, class) {
            return;
        } else {
            self.check_auxiliary(class, pos, node);
            self.warn_deprecated_class(class, pos, node);
        }
        let preview = self
            .model()
            .complete(class)
            .map(|i| {
                merapi_model::Flags(
                    i.flags.0
                        & (merapi_model::Flags::PREVIEW_API.0
                            | merapi_model::Flags::PREVIEW_REFLECTIVE.0),
                )
            })
            .unwrap_or_default();
        if self.syms().ecj {
            if preview.contains(merapi_model::Flags::PREVIEW_API) {
                let range = crate::ecj_deprecation::preview_range(node, pos);
                self.ecj_preview_api(preview, class, None, range);
            }
        } else if preview.contains(merapi_model::Flags::PREVIEW_API) {
            let simple = self.types().class_symbol(class);
            let simple = if self.types().syms.raw {
                simple
            } else {
                merapi_diag::names::strip(&simple, self.types())
                    .rsplit('.')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            };
            let at = self.span_at(pos, node);
            self.check_preview_api(preview, class, simple, at);
        }
        if self.cx.preview
            && let Ok(info) = self.model().complete(class)
            && info.flags.contains(merapi_model::Flags::VALUE_CLASS)
        {
            let kind = if info.flags.contains(merapi_model::Flags::RECORD) {
                "record"
            } else {
                "class"
            };
            let simple = if self.types().syms.raw {
                self.types().class_symbol(class)
            } else {
                let simple = self.types().simple_name(class);
                merapi_diag::names::strip(&simple, self.types())
                    .rsplit('.')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            };
            let at = self.span_at(pos, node);
            if !self.constant_only {
                self.cx.uses_preview.set(true);
            }
            self.warn(
                "preview",
                crate::messages::DECLARED_USING_PREVIEW,
                at,
                &[kind.to_string(), simple],
            );
        }
        if self.syms().ecj {
            self.check_auxiliary(class, pos, node);
        }
        if !self.constant_only && crate::lint::is_proprietary(self.model(), class) {
            let simple = self.types().class_symbol(class);
            let simple = if self.types().syms.raw {
                simple
            } else {
                merapi_diag::names::strip(&simple, self.types())
                    .rsplit('.')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            };
            let at = self.span_at(pos, node);
            self.diags
                .push(crate::lint::proprietary_warning(&simple, at));
        }
    }

    fn check_auxiliary(&mut self, class: ClassId, pos: merapi_span::TextSize, node: &SyntaxNode) {
        use merapi_model::Flags;
        let bit = const { crate::lint::category_bit("auxiliaryclass") };
        let options = &self.cx.sources.options;
        if self.constant_only || options.lints & bit == 0 {
            return;
        }
        let model = self.model();
        let Ok(info) = model.complete(class) else {
            return;
        };
        let public = info.flags.contains(Flags::PUBLIC);
        if info.nesting != merapi_model::Nesting::TopLevel {
            return;
        }
        let simple = info.simple_name.as_str();
        let sources = self.cx.sources;
        let file = match sources.class_index(class) {
            Some(i) => {
                let data = &sources.files[sources.classes()[i].file];
                if public
                    || data.file == self.cx.file
                    || data.path.file_stem().is_some_and(|s| s == simple)
                {
                    return;
                }
                merapi_diag::display_path(&data.path)
            }
            None => match info.source_file {
                Some(sf)
                    if sf.as_str().ends_with(".java")
                        && sf.as_str() != format!("{simple}.java") =>
                {
                    sf.to_string()
                }
                _ => return,
            },
        };
        if !public && model.class_package(class) != model.class_package(self.cx.class) {
            return;
        }
        if !self.is_marked_auxiliary(class) {
            return;
        }
        let at = self.span_at(pos, node);
        let shown = if self.types().syms.raw {
            self.types().class_symbol(class)
        } else {
            simple.to_string()
        };
        let args = [shown, file];
        if options.javac >= 25 {
            self.warn("auxiliaryclass", lm::AUXILIARY_CLASS_ACCESSED, at, &args);
        } else if self.suppress & bit == 0 {
            let mut d = merapi_diag::Diagnostic::warning(lm::AUXILIARY_CLASS_ACCESSED).at(at);
            d.args = args.to_vec();
            self.diags.push(d);
        }
    }

    fn is_marked_auxiliary(&self, class: ClassId) -> bool {
        let sources = self.cx.sources;
        let (Some(phase), Some(named), Some(current)) = (
            self.type_enter,
            sources.class_index(class),
            sources.class_index(self.cx.class),
        ) else {
            return true;
        };
        let times = &crate::todo::completion(self.model(), sources).times;
        let now = match phase {
            crate::attr::TypeEnterPhase::Hierarchy => times.hierarchies[current],
            crate::attr::TypeEnterPhase::Header => times.headers[current],
        };
        times.headers[named] < now
    }

    pub(crate) fn warn_deprecated_class(
        &mut self,
        class: ClassId,
        pos: merapi_span::TextSize,
        node: &SyntaxNode,
    ) {
        use merapi_model::Flags;
        let flags = self.class_deprecation(class);
        if !flags.intersects(Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0))
            || self.outermost(class) == self.outermost(self.cx.class)
        {
            return;
        }
        let model = self.model();
        let location = match model.complete(class).map(|i| i.nesting) {
            Ok(merapi_model::Nesting::Member { outer }) => self.types().class_symbol(outer),
            _ => {
                let name = model.class_name(class);
                match name.as_str().rsplit_once('/') {
                    Some((package, _)) => package.replace('/', "."),
                    None => "unnamed package".to_string(),
                }
            }
        };
        let simple = self.types().class_symbol(class);
        let simple = if self.types().syms.raw {
            simple
        } else {
            merapi_diag::names::strip(&simple, self.types())
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_string()
        };
        let at = self.span_at(pos, node);
        if flags.contains(Flags::DEPRECATED_REMOVAL) {
            self.warn(
                "removal",
                crate::messages::HAS_BEEN_DEPRECATED_FOR_REMOVAL,
                at,
                &[simple, location],
            );
        } else {
            self.warn(
                "deprecation",
                crate::messages::HAS_BEEN_DEPRECATED,
                at,
                &[simple, location],
            );
        }
    }

    pub(crate) fn lint_dep_ann(
        &mut self,
        deprecated: bool,
        mods: Option<&ast::Modifiers>,
        at: Span,
    ) {
        if deprecated && !crate::enter::has_annotation(mods, "Deprecated") {
            self.warn("dep-ann", lm::MISSING_DEPRECATED_ANNOTATION, at, &[]);
        }
    }

    pub(crate) fn ecj_static_owner(&self, site: &Type, owner: ClassId) -> String {
        let short = crate::unused::Short(self.model());
        match self.types().as_super(site, owner) {
            Some(t @ Type::Class(_)) => short.short_type(&t),
            _ => short.short_class(owner),
        }
    }

    pub(crate) fn ecj_indirect(site: &Type, owner: ClassId) -> bool {
        !matches!(site, Type::Class(c) if c.class == owner)
    }

    pub(crate) fn ecj_static_field(
        &mut self,
        declaring: ClassId,
        site: &Type,
        via_type: bool,
        name: &str,
        at: Span,
    ) {
        let owner = self.ecj_static_owner(site, declaring);
        let args = [owner, name.to_string()];
        if !via_type {
            self.warn(
                "static",
                crate::ecj_messages::NON_STATIC_ACCESS_TO_STATIC_FIELD,
                at,
                &args,
            );
        }
        if Self::ecj_indirect(site, declaring) && self.class_accessible(declaring) {
            self.warn(
                "static",
                crate::ecj_messages::INDIRECT_ACCESS_TO_STATIC_FIELD,
                at,
                &args,
            );
        }
    }

    pub(crate) fn ecj_static_method(
        &mut self,
        cand: &crate::resolve::Cand,
        site: &Type,
        non_static: bool,
        at: Span,
    ) {
        let owner = self.ecj_static_owner(site, cand.owner);
        let varargs = cand.varargs;
        let n = cand.params.len();
        let params = cand
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| match p {
                Type::Array(e) if varargs && i + 1 == n => {
                    format!("{}...", self.ecj_render_type(e))
                }
                t => self.ecj_render_type(t),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let args = [owner, cand.name.to_string(), params];
        let interface = self
            .model()
            .complete(cand.owner)
            .is_ok_and(|i| i.flags.contains(merapi_model::Flags::INTERFACE));
        if non_static && !interface {
            self.warn(
                "static",
                crate::ecj_messages::NON_STATIC_ACCESS_TO_STATIC_METHOD,
                at,
                &args,
            );
        }
        if Self::ecj_indirect(site, cand.owner) {
            self.warn(
                "static",
                crate::ecj_messages::INDIRECT_ACCESS_TO_STATIC_METHOD,
                at,
                &args,
            );
        }
    }

    pub(crate) fn lint_static_select(&mut self, kind: &str, owner: ClassId, at: Span) {
        let anonymous = self.cx.sources.class_index(owner).is_some_and(|i| {
            self.cx.sources.classes()[i].kind == crate::enter::NestKind::Anonymous
        });
        if anonymous {
            self.warn(
                "static",
                lm::STATIC_NOT_QUALIFIED_BY_TYPE2,
                at,
                &[kind.to_string()],
            );
        } else {
            let shown = self.types().class_symbol(owner);
            self.warn(
                "static",
                lm::STATIC_NOT_QUALIFIED_BY_TYPE,
                at,
                &[kind.to_string(), shown],
            );
        }
    }

    pub(crate) fn lint_redundant_cast(
        &mut self,
        value: &crate::ir::Expr,
        target: &Type,
        clazz: &ast::Type,
        node: &SyntaxNode,
    ) {
        let found = &value.ty;
        if let crate::ir::ExprKind::Invoke { method, .. } = &value.kind {
            let model = self.model();
            let polymorphic = model
                .methods_named(method.owner, method.name.as_str())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|id| model.method(id))
                .any(|m| m.flags.contains(merapi_model::Flags::SIGNATURE_POLYMORPHIC));
            if polymorphic {
                return;
            }
        }
        let levels = std::iter::successors(Some(found), |t| t.as_class()?.outer.as_ref());
        let captured = levels.filter_map(Type::as_class).any(|c| {
            let mut args = c.args.iter();
            args.any(|a| matches!(a, Type::Wildcard(_)))
        });
        let erroneous = |t: &Type| match t {
            Type::Error => true,
            Type::Class(c) => crate::enter::is_unresolved_class(self.model(), c.class),
            _ => false,
        };
        if captured
            || !match erroneous(found) {
                true => self.names_visible_type(target),
                false => self.types().is_same_type(found, target),
            }
            || crate::enter::is_erroneous_type(self.model(), target)
            || clazz
                .syntax()
                .descendants()
                .any(|n| n.kind() == SyntaxKind::ANNOTATION)
        {
            return;
        }
        if value.is_error()
            && self.diags.last().is_some_and(|d| {
                d.key == crate::messages::INCOMPATIBLE_TYPES
                    && d.args.first() == Some(&self.display(&Type::Void))
            })
        {
            return;
        }
        let at = self.span_at(start(node), node);
        let args = [self.numbered(std::slice::from_ref(target), || {
            format!(
                "{}{}",
                self.display(target),
                self.where_clause(std::slice::from_ref(target))
            )
        })];
        self.warn("cast", lm::REDUNDANT_CAST, at, &args);
    }

    fn names_visible_type(&self, ty: &Type) -> bool {
        match ty {
            Type::Array(element) => self.names_visible_type(element),
            Type::Class(c) => {
                let model = self.model();
                let file = &self.cx.sources.files[self.cx.scope.file_index];
                let package = model.package_name(model.class_package(c.class));
                let at = Span::new(self.cx.file, merapi_span::TextRange::empty(0.into()));
                crate::modules::invisible_package(
                    model,
                    file.module,
                    package.as_str(),
                    at,
                    false,
                    None,
                )
                .is_none()
                    && c.args.iter().all(|a| self.names_visible_type(a))
            }
            _ => true,
        }
    }

    pub(crate) fn lint_binary(
        &mut self,
        bop: BinaryOp,
        operand: PrimitiveType,
        rhs: Option<&Const>,
        at: Span,
    ) {
        let Some(value) = rhs.and_then(integral_value) else {
            return;
        };
        let shifts = self.cx.sources.options.javac >= 26;
        let long = operand == PrimitiveType::Long;
        let int = operand == PrimitiveType::Int;
        match bop {
            BinaryOp::Div | BinaryOp::Rem if (int || long) && value == 0 => {
                self.warn("divzero", lm::DIV_ZERO, at, &[]);
            }
            BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr if shifts && (int || long) => {
                let max: i64 = if long { 0x3f } else { 0x1f };
                if value > max || value < -max {
                    let actual = (value as i32) & ((max - 1) as i32);
                    let target = if long { "long" } else { "int" };
                    self.warn(
                        "lossy-conversions",
                        lm::BIT_SHIFT_OUT_OF_RANGE,
                        at,
                        &[target.to_string(), value.to_string(), actual.to_string()],
                    );
                }
            }
            _ => {}
        }
    }

    pub(crate) fn lint_compound(
        &mut self,
        bop: BinaryOp,
        operand: PrimitiveType,
        value_ty: &Type,
        value: Option<&Const>,
        target: &Type,
        at: Span,
    ) {
        self.lint_binary(bop, operand, value, at);
        if matches!(bop, BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr)
            && self.cx.sources.options.javac >= 27
        {
            return;
        }
        let (Type::Primitive(found), Type::Primitive(req)) = (value_ty, target) else {
            return;
        };
        let numeric = |p: PrimitiveType| p != PrimitiveType::Boolean;
        if !numeric(*found) || !numeric(*req) || prim_widens(*found, *req) {
            return;
        }
        let constant_fits = matches!(
            found,
            PrimitiveType::Int | PrimitiveType::Short | PrimitiveType::Char | PrimitiveType::Byte
        ) && matches!(
            req,
            PrimitiveType::Byte | PrimitiveType::Short | PrimitiveType::Char
        ) && value.and_then(Const::as_int).is_some_and(|v| fits(*req, v));
        if constant_fits {
            return;
        }
        let args = [self.display(value_ty), self.display(target)];
        self.warn(
            "lossy-conversions",
            lm::POSSIBLE_LOSS_OF_PRECISION,
            at,
            &args,
        );
    }
}
