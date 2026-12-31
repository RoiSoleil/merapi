use std::cell::{Cell, RefCell};

use merapi_diag::Diagnostic;
use merapi_model::{Flags, MethodInfo, Model, Type};
use merapi_span::{FileId, Span, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::stack;

use crate::attr::{Attr, ClassCx, LocalInfo, start};
use crate::deferred::MemberLints;
use crate::enter::{NestKind, Sources, node_span};
use crate::ir::*;

thread_local! {
    static EVALUATING: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
    static WAITING: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
    static MISSING: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
    static HEIGHT: Cell<usize> = const { Cell::new(0) };
}

fn constant_candidate(finfo: &merapi_model::FieldInfo, syms: &crate::types::Symtab) -> bool {
    finfo.flags.contains(Flags::FINAL) && (finfo.ty.is_primitive() || syms.is_string(&finfo.ty))
}

fn evaluated(model: &Model, sources: &Sources, key: (usize, usize)) -> bool {
    !model.completion_reads_tracked() || sources.constant_reads.get(model, &key).is_some()
}

pub fn source_field_constant(
    model: &Model,
    sources: &Sources,
    index: usize,
    field: usize,
) -> Option<Const> {
    let info = model.complete(sources.classes()[index].id).ok()?;
    if !constant_candidate(info.fields.get(field)?, &sources.syms) {
        return None;
    }
    if let Some((v, height)) = sources
        .field_constant_cell(index, field)
        .and_then(|cell| cell.get())
        && evaluated(model, sources, (index, field))
    {
        HEIGHT.set(HEIGHT.get().max(*height));
        return v.clone();
    }
    let outers = if sources.inside_local(index) {
        Vec::new()
    } else {
        crate::attr::member_outers(model, sources, index)
    };
    let cx = ClassCx::build(model, None, sources, index, outers)?;
    field_constant(&cx, field)
}

pub fn field_constant(cx: &ClassCx<'_>, field: usize) -> Option<Const> {
    let _frozen = merapi_model::ReadUnit::frozen();
    constant_at(cx, field, false)
}

pub fn declared_constant(cx: &ClassCx<'_>, field: usize) -> Option<Const> {
    constant_at(cx, field, cx.model.completion_reads_tracked())
}

fn constant_at(cx: &ClassCx<'_>, field: usize, afresh: bool) -> Option<Const> {
    let finfo = cx.info.fields.get(field)?;
    if !constant_candidate(finfo, cx.syms) {
        return None;
    }
    let cell = cx.sources.field_constant_cell(cx.index, field)?;
    let key = (cx.index, field);
    if let Some((v, height)) = cell.get()
        && !afresh
        && evaluated(cx.model, cx.sources, key)
    {
        HEIGHT.set(HEIGHT.get().max(*height));
        return v.clone();
    }
    if [&EVALUATING, &WAITING]
        .iter()
        .any(|keys| keys.with(|k| k.borrow().contains(&key)))
    {
        return None;
    }
    let links = EVALUATING.with(|e| e.borrow().len());
    let nested = links > 0;
    if nested && MISSING.get().is_some() {
        return None;
    }
    let source = cx.header.fields[field];
    let init = cx
        .members()
        .get(source.member)
        .and_then(|m| match m {
            ast::Member::FieldDecl(f) => f.declarators().nth(source.declarator),
            _ => None,
        })
        .and_then(|d| d.initializer());
    let room = init
        .as_ref()
        .is_none_or(|init| stack::has_room_for(init.syntax(), cx.syms.ecj));
    if !room || links == stack::LINKS_AT_ONCE {
        if let Some((v, height)) = cell.get() {
            HEIGHT.set(HEIGHT.get().max(*height));
            return v.clone();
        }
        match nested {
            true => MISSING.set(Some(key)),
            false => cx.sources.refuse_constant(),
        }
        return None;
    }
    let evaluate = || {
        let mut attr = Attr::new(cx, finfo.flags.contains(Flags::STATIC));
        attr.constant_only = true;
        let e = attr.initializer(init.as_ref()?, &finfo.ty);
        e.constant
    };
    let outer = HEIGHT.replace(0);
    let mut awaited = None;
    let value = loop {
        EVALUATING.with(|e| e.borrow_mut().push(key));
        let (value, reads) = match init {
            Some(_) => cx.model.logged_reads(evaluate),
            None => (None, None),
        };
        EVALUATING.with(|e| {
            let mut e = e.borrow_mut();
            if let Some(p) = e.iter().rposition(|k| *k == key) {
                e.remove(p);
            }
        });
        if nested && MISSING.get().is_some() {
            HEIGHT.set(outer);
            return None;
        }
        let Some(missing) = MISSING.take() else {
            if reads.is_some() {
                cx.sources.constant_reads.insert(key, (), reads);
            }
            break value;
        };
        if awaited.replace(missing) == Some(missing) {
            cx.sources.refuse_constant();
            break None;
        }
        WAITING.with(|w| w.borrow_mut().push(key));
        source_field_constant(cx.model, cx.sources, missing.0, missing.1);
        WAITING.with(|w| w.borrow_mut().pop());
        HEIGHT.set(0);
    };
    let height = HEIGHT.get() + 1;
    if height > stack::MAX_LINKS {
        cx.sources.refuse_constant();
    }
    HEIGHT.set(outer.max(height));
    let _ = cell.set((value, height));
    cell.get().and_then(|(value, _)| value.clone())
}

pub fn evaluate_deep_constants(model: &Model, sources: &Sources, files: &[FileId]) {
    for file in sources.files.iter().filter(|f| files.contains(&f.file)) {
        for &index in &file.classes {
            let class = &sources.classes()[index];
            if !matches!(class.kind, NestKind::Top | NestKind::Member) {
                continue;
            }
            let declared = |field: &usize| sources.field_constant_cell(index, *field).is_some();
            for field in (0..).take_while(declared) {
                source_field_constant(model, sources, index, field);
            }
        }
    }
}

impl Attr<'_, '_> {
    fn ecj_implicit_super(&mut self, mark: usize, at: Option<Span>, generated: bool) {
        let Some(at) = at.filter(|_| self.syms().ecj) else {
            return;
        };
        let header_error = {
            let supers = self.cx.sources.supers(self.model(), self.cx.index);
            supers.superclass_error
                || supers
                    .diagnostics
                    .iter()
                    .any(|d| d.severity == merapi_diag::Severity::Error)
        };
        if header_error {
            let mut i = mark;
            while i < self.diags.len() {
                if matches!(
                    self.diags[i].key,
                    crate::messages::NON_STATIC_THIS | crate::messages::ENCL_CLASS_REQUIRED
                ) {
                    self.diags.remove(i);
                } else {
                    i += 1;
                }
            }
        } else if let Some(superclass) = self.cx.info.superclass_id() {
            let class = &self.cx.sources.classes()[self.cx.index];
            let key = match class.kind {
                crate::enter::NestKind::Local => {
                    crate::ecj_messages::MISSING_ENCLOSING_INSTANCE_FOR_SUPER
                }
                crate::enter::NestKind::Member if class.has_outer_this => {
                    crate::ecj_messages::MISSING_ENCLOSING_INSTANCE_FOR_SUPER
                }
                _ => crate::ecj_messages::ENCLOSING_INSTANCE_IN_CTOR_CALL,
            };
            self.defer_missing_instance(mark, superclass, at.range, key);
        }
        for d in self.diags.iter_mut().skip(mark) {
            if d.key == crate::messages::CANT_APPLY_CTOR {
                d.key = match generated {
                    true => crate::ecj_messages::UNDEFINED_SUPER_IN_DEFAULT_CONSTRUCTOR,
                    false => crate::ecj_messages::UNDEFINED_IMPLICIT_SUPER,
                };
                d.args.truncate(1);
                d.primary = Diagnostic::error(d.key).at(at).primary;
            }
        }
    }
}

pub fn default_constructor(
    cx: &ClassCx<'_>,
    index: usize,
    pos: TextSize,
    decl: &SyntaxNode,
) -> (MethodUnit, Vec<Diagnostic>) {
    let minfo = &cx.info.methods[index];
    let mut attr = Attr::new(cx, false);
    attr.in_ctor = true;
    attr.ret = Some(Type::Void);
    let mut stmts = Vec::new();
    let is_enum = cx.sources.is_enum(cx.index);
    let mut params = Vec::new();
    if is_enum {
        let (a, b) = attr.declare_enum_params(pos);
        params.push(a);
        params.push(b);
    }
    if let Some(sup) = cx.info.superclass_id() {
        let at = node_span(cx.file, pos, decl);
        let call = if is_enum {
            attr.enum_super_call(pos, at)
        } else {
            attr.select_super = true;
            let name_span = match cx.sources.decl(cx.index) {
                Some(ast::TypeDecl::ClassDecl(d)) => {
                    d.name().map(|t| Span::new(cx.file, t.text_range()))
                }
                Some(ast::TypeDecl::InterfaceDecl(d)) => {
                    d.name().map(|t| Span::new(cx.file, t.text_range()))
                }
                Some(ast::TypeDecl::EnumDecl(d)) => {
                    d.name().map(|t| Span::new(cx.file, t.text_range()))
                }
                Some(ast::TypeDecl::RecordDecl(d)) => {
                    d.name().map(|t| Span::new(cx.file, t.text_range()))
                }
                Some(ast::TypeDecl::AnnotationTypeDecl(d)) => {
                    d.name().map(|t| Span::new(cx.file, t.text_range()))
                }
                _ => None,
            };
            attr.ecj_decl_ctor = Some((true, name_span, false));
            let mark = attr.diags.len();
            let call = attr.resolve_ctor_call(sup, Vec::new(), pos, at);
            attr.ecj_implicit_super(mark, name_span, true);
            attr.select_super = false;
            call
        };
        stmts.push(Stmt {
            kind: StmtKind::Expr(call),
            pos,
        });
    }
    let (signature, param_flags) = if is_enum {
        (
            Some(crate::enums::declared_signature(minfo.descriptor)),
            crate::enums::enum_param_flags(&attr.locals, &params),
        )
    } else {
        (
            minfo
                .generic_signature
                .then(|| Symbol::intern(&cx.model.method_signature(minfo))),
            Vec::new(),
        )
    };
    let unit = MethodUnit {
        name: minfo.name,
        descriptor: minfo.descriptor,
        flags: minfo.flags,
        kind: MethodKind::Constructor {
            calls_this: false,
            generated: true,
            implicit: true,
        },
        ret: Type::Void,
        params,
        locals: attr.locals,
        body: Some(Block { stmts, end: pos }),
        pos,
        header_end: pos,
        body_pos: pos,
        throws: minfo.throws.to_vec(),
        signature,
        frame: attr.frame,
        param_flags,
        param_names: Vec::new(),
        param_annos: Vec::new(),
    };
    (unit, attr.diags)
}

pub fn method(
    cx: &ClassCx<'_>,
    index: usize,
    member: &ast::Member,
    lints: MemberLints,
    annotation_suppress: crate::lint::LintSet,
) -> (MethodUnit, Vec<Diagnostic>) {
    method_with(
        cx,
        Some(index),
        &cx.info.methods[index],
        member,
        lints,
        annotation_suppress,
    )
}

pub fn method_with<'a>(
    cx: &ClassCx<'a>,
    index: Option<usize>,
    minfo: &'a MethodInfo,
    member: &ast::Member,
    mut lints: MemberLints,
    annotation_suppress: crate::lint::LintSet,
) -> (MethodUnit, Vec<Diagnostic>) {
    let is_static = minfo.flags.contains(Flags::STATIC);
    let is_ctor = minfo.is_constructor();
    let mut attr = Attr::new(cx, is_static);
    attr.ret = Some(minfo.ret.clone());
    for v in minfo.type_params.iter() {
        if let Some(info) = cx.model.type_var_info(*v) {
            attr.scope.vars.push((info.name, *v, false));
        }
    }
    let mods = match member {
        ast::Member::MethodDecl(m) => m.modifiers(),
        ast::Member::ConstructorDecl(c) => c.modifiers(),
        _ => None,
    };
    let params_node = match member {
        ast::Member::MethodDecl(m) => m.parameters(),
        ast::Member::ConstructorDecl(c) => c.parameters(),
        _ => None,
    };
    let ast_params: Vec<ast::Parameter> = params_node
        .as_ref()
        .map(|list| list.params().collect())
        .unwrap_or_default();
    let type_params = match member {
        ast::Member::MethodDecl(m) => m.type_parameters(),
        ast::Member::ConstructorDecl(c) => c.type_parameters(),
        _ => None,
    };
    let ret_type = match member {
        ast::Member::MethodDecl(m) => m.return_type(),
        _ => None,
    };
    let throws_clause = match member {
        ast::Member::MethodDecl(m) => m.throws_clause(),
        ast::Member::ConstructorDecl(c) => c.throws_clause(),
        _ => None,
    };
    let name_token = match member {
        ast::Member::MethodDecl(m) => crate::enter::green_name_tok(m.syntax()),
        ast::Member::ConstructorDecl(c) => crate::enter::green_name_tok(c.syntax()),
        ast::Member::CompactConstructorDecl(c) => crate::enter::green_name_tok(c.syntax()),
        _ => None,
    };
    let bodiless = Flags(Flags::ABSTRACT.0 | Flags::NATIVE.0);
    let body_node = match member {
        _ if cx.sources.options.ecj.active && minfo.flags.intersects(bodiless) => None,
        ast::Member::MethodDecl(m) => m.body(),
        ast::Member::ConstructorDecl(c) => c.body(),
        ast::Member::CompactConstructorDecl(c) => c.body(),
        _ => None,
    };
    attr.suppress |= crate::lint::suppressions(mods.as_ref()) | annotation_suppress;
    if minfo.flags.contains(Flags::DEPRECATED) {
        attr.suppress |= crate::lint::WITHIN_DEPRECATED;
    }
    attr.in_ctor = is_ctor;
    attr.ecj_canonical = cx.sources.options.ecj.active
        && index.is_some_and(|i| crate::records::canonical_kind(cx, i).is_some());
    attr.owner = if minfo.name.as_str() == "<init>" {
        crate::attr::OwnerDesc::Constructor {
            type_params: &minfo.type_params,
            params: &minfo.params,
        }
    } else {
        crate::attr::OwnerDesc::Method {
            name: minfo.name,
            type_params: &minfo.type_params,
            params: &minfo.params,
        }
    };
    if let ast::Member::MethodDecl(_) | ast::Member::ConstructorDecl(_) = member {
        let node = member.syntax();
        let at = attr.span_at(crate::lints::name_pos(node), node);
        attr.lint_dep_ann(minfo.flags.contains(Flags::DEPRECATED), mods.as_ref(), at);
    }
    let receiver = params_node.as_ref().and_then(|l| l.receiver());
    if let Some(r) = receiver {
        attr.receiver_annotations(&r);
    }
    attr.signature_types = true;
    let defers = attr.defers_lints();
    if defers {
        attr.diags.append(&mut lints.take(member.syntax()));
        for (i, p) in ast_params.iter().enumerate() {
            if let Some(t) = p.ty() {
                attr.validate_signature_type(&t, crate::lints::parameter_type(minfo, i, p));
            }
            attr.diags.append(&mut lints.take(p.syntax()));
            if let Some(mods) = p.modifiers()
                && let Some(tok) = crate::enter::green_name_tok(p.syntax())
            {
                let at = node_span(cx.file, tok.range.start(), p.syntax());
                attr.deprecated_no_effect(Some(&mods), at);
            }
        }
    }
    let params_first = !cx.sources.options.ecj.active;
    if params_first && !defers {
        for (i, p) in ast_params.iter().enumerate() {
            if let Some(t) = p.ty() {
                attr.validate_signature_type(&t, crate::lints::parameter_type(minfo, i, p));
            }
        }
    }
    if params_first && let ast::Member::MethodDecl(_) | ast::Member::ConstructorDecl(_) = member {
        attr.check_varargs_decl(minfo, params_node.clone(), mods.clone());
    }
    match member {
        ast::Member::MethodDecl(_) => {
            let target_void = ret_type
                .as_ref()
                .is_some_and(|t| matches!(t, ast::Type::VoidType(_)));
            attr.validate_type_params(type_params.clone());
            attr.note_fused_bound_annotation_errors(type_params.clone(), target_void);
            if let Some(t) = ret_type.as_ref() {
                attr.validate_signature_type(t, crate::lints::return_type(minfo, member));
            }
            for (i, p) in ast_params.iter().enumerate().filter(|_| !params_first) {
                if let Some(t) = p.ty() {
                    attr.validate_signature_type(&t, crate::lints::parameter_type(minfo, i, p));
                }
            }
            if cx.sources.options.ecj.active
                && let Some(clause) = throws_clause.as_ref()
            {
                for t in clause.types() {
                    attr.validate_ecj_clause_node(&t);
                }
            }
            if !params_first {
                attr.check_varargs_decl(minfo, params_node.clone(), mods.clone());
            }
        }
        ast::Member::ConstructorDecl(_) => {
            attr.validate_type_params(type_params.clone());
            for (i, p) in ast_params.iter().enumerate().filter(|_| !params_first) {
                if let Some(t) = p.ty() {
                    attr.validate_signature_type(&t, crate::lints::parameter_type(minfo, i, p));
                }
            }
            if cx.sources.options.ecj.active
                && let Some(clause) = throws_clause.as_ref()
            {
                for t in clause.types() {
                    attr.validate_ecj_clause_node(&t);
                }
            }
            if !params_first {
                attr.check_varargs_decl(minfo, params_node.clone(), mods.clone());
            }
        }
        ast::Member::CompactConstructorDecl(c) => {
            if let Some(header) = c
                .syntax()
                .ancestors()
                .find_map(ast::RecordDecl::cast)
                .and_then(|r| r.header())
            {
                attr.check_record_varargs(minfo, &header, Some(c));
            }
        }
        _ => {}
    }
    attr.signature_types = false;
    let hit = |t: &Type| crate::identity::requires_identity(cx.model, t);
    if crate::identity::enabled(cx)
        && (minfo.params.iter().any(hit)
            || hit(&minfo.ret)
            || minfo.type_params.iter().any(|v| hit(&Type::TypeVar(*v)))
            || matches!(member, ast::Member::CompactConstructorDecl(_)))
    {
        for (i, p) in ast_params.iter().enumerate() {
            if let (Some(t), Some(ty)) = (p.ty(), minfo.params.get(i)) {
                let saved = attr.suppress;
                let pmods = p.modifiers();
                attr.suppress |= crate::lint::variable_suppressions(pmods.as_ref());
                attr.identity_decl_node(ty, t.syntax(), saved, p.syntax());
                attr.suppress = saved;
            }
        }
        if let ast::Member::CompactConstructorDecl(_) = member
            && let Some(ast::TypeDecl::RecordDecl(d)) = cx.sources.decl(cx.index)
            && let Some(header) = d.header()
        {
            for (component, field) in header.components().zip(cx.info.fields.iter()) {
                if let Some(t) = component.ty() {
                    attr.identity_type_node(&field.ty, t.syntax());
                }
            }
        }
        let outer = cx.class_suppress;
        attr.identity_type_params(
            &minfo.type_params,
            type_params.clone(),
            Some((outer, member.syntax())),
        );
        if let ast::Member::MethodDecl(_) = member
            && let Some(t) = ret_type.as_ref()
            && minfo.ret != Type::Void
        {
            attr.identity_decl_node(&minfo.ret, t.syntax(), outer, member.syntax());
        }
    }
    let name_pos = name_token.as_ref().map(|t| t.range.start());
    let canonical = index.and_then(|i| crate::records::canonical_kind(cx, i));
    let compact = canonical == Some(crate::enter::CanonicalKind::Compact);
    let pos = name_pos.unwrap_or_else(|| start(member.syntax()));
    let mut params = Vec::new();
    let enum_ctor = is_ctor && cx.sources.is_enum(cx.index);
    if enum_ctor {
        let (a, b) = attr.declare_enum_params(start(member.syntax()));
        params.push(a);
        params.push(b);
    }
    if compact {
        params.extend(attr.declare_components(None));
        let saved = attr.suppress;
        attr.suppress = cx.class_suppress;
        if cx.sources.options.javac < 27
            && let ast::Member::CompactConstructorDecl(d) = member
        {
            attr.suppress |= crate::lint::suppressions(d.modifiers().as_ref());
        }
        attr.warn_raw_components();
        attr.suppress = saved;
        attr.in_compact = true;
        if matches!(member, ast::Member::CompactConstructorDecl(_))
            && let Some(tok) = name_token.as_ref()
        {
            attr.compact_at = Some(Span::new(cx.file, tok.range));
        }
    }
    let implicit_ctor_span = match (name_pos, &params_node) {
        (Some(s), Some(pl)) => Some(Span::new(
            cx.file,
            TextRange::new(s, pl.syntax().text_range().end()),
        )),
        _ => None,
    };
    attr.check_declared_method(minfo, name_pos, implicit_ctor_span, member.syntax());
    if params_node.is_some() {
        attr.method_params = true;
        for (i, p) in ast_params.iter().enumerate() {
            let ty = minfo.params.get(i).cloned().unwrap_or(Type::Error);
            let Some(tok) = crate::enter::green_name_tok(p.syntax()) else {
                continue;
            };
            let name = Symbol::intern(tok.as_str());
            let at = node_span(cx.file, tok.range.start(), p.syntax());
            if !attr.syms().ecj
                && p.syntax()
                    .green()
                    .children()
                    .any(|c| c.kind().0 == merapi_syntax::SyntaxKind::VOID_TYPE as u16)
                && let Some(ast::Type::VoidType(v)) = p.ty()
            {
                let at = attr.span_at(start(v.syntax()), v.syntax());
                attr.error(crate::messages::VOID_NOT_ALLOWED, at, &[]);
            }
            let pmods = p.modifiers();
            if !defers {
                attr.deprecated_no_effect(pmods.as_ref(), at);
            }
            let is_final = pmods.is_some_and(|m| m.has(merapi_syntax::SyntaxKind::FINAL_KW));
            params.push(attr.declare_local(
                name,
                ty,
                tok.range.start(),
                Some(at),
                LocalInfo {
                    is_final,
                    constant: None,
                    has_init: false,
                    kind: VarKind::Param,
                },
            ));
        }
        attr.method_params = false;
    }
    let trust_me_allowed =
        cx.sources.options.lints & const { crate::lint::category_bit("varargs") } != 0
            && (is_ctor
                || minfo.flags.intersects(merapi_model::Flags(
                    merapi_model::Flags::STATIC.0 | merapi_model::Flags::FINAL.0,
                ))
                || (minfo.flags.contains(merapi_model::Flags::PRIVATE)
                    && cx.sources.options.source >= 9));
    if trust_me_allowed
        && minfo.is_varargs()
        && minfo.flags.contains(merapi_model::Flags::SAFE_VARARGS)
        && let Some(Type::Array(elem)) = minfo.params.last()
        && !crate::generics::TypeOps::is_reifiable(attr.types(), elem)
    {
        attr.unsafe_varargs = params.last().copied();
    }
    let mut kind = MethodKind::Method;
    let body_pos = body_node.as_ref().map_or(pos, |b| start(b.syntax()));
    let body_at = attr.diags.len();
    let body = body_node.map(|b| {
        if !is_ctor {
            return attr.block(&b);
        }
        let all: Vec<ast::Stmt> = b.statements().collect();
        let mut prologue = Vec::new();
        let mut calls_this = false;
        let ctor_call = |s: &ast::Stmt| match s {
            ast::Stmt::ExprStmt(es) => match es.expr() {
                Some(ast::Expr::MethodCall(mc)) if mc.is_constructor_invocation() => {
                    Some((mc, es.clone()))
                }
                _ => None,
            },
            _ => None,
        };
        let explicit_at = all.iter().position(|s| ctor_call(s).is_some());
        let explicit = explicit_at.and_then(|i| ctor_call(&all[i]));
        let late_super = cx.sources.options.value_classes()
            && cx.info.flags.intersects(merapi_model::Flags(
                merapi_model::Flags::RECORD.0 | merapi_model::Flags::VALUE_CLASS.0,
            ));
        let mut implicit_super = None;
        attr.early_owner = Some(pos);
        attr.early_restricted = cx.sources.options.value_classes()
            && explicit.as_ref().is_some_and(|(mc, _)| {
                mc.name()
                    .is_some_and(|t| t.kind() == merapi_syntax::SyntaxKind::THIS_KW)
            });
        attr.scopes.push(Vec::new());
        let mut stmts_iter = all.into_iter();
        match explicit {
            Some((mc, es)) => {
                let early = explicit_at.unwrap_or(0);
                let feature = crate::features::Feature::FlexibleConstructors;
                let level = cx.sources.options.source;
                let misplaced = early > 0 && !feature.allowed_in(level);
                let at = node_span(cx.file, crate::attr::pref(mc.syntax()), mc.syntax());
                let ecj = cx.sources.options.ecj.active;
                let legacy = !ecj && cx.sources.options.javac < 22;
                if misplaced && ecj {
                    attr.diags.push(
                        Diagnostic::error(crate::messages::JAVA_FEATURE_NOT_SUPPORTED)
                            .arg("Flexible Constructor Bodies")
                            .arg("25")
                            .arg(level.to_string())
                            .at(merapi_span::Span::new(
                                cx.file,
                                crate::unused::statement_range(mc.syntax()),
                            )),
                    );
                }
                let saved = std::mem::replace(&mut attr.in_prologue, true);
                for s in stmts_iter.by_ref().take(early) {
                    attr.stmt_into(&s, &mut prologue);
                }
                attr.in_prologue = saved;
                if misplaced && legacy {
                    attr.diags.push(
                        Diagnostic::error(crate::messages::CALL_MUST_BE_FIRST_STMT_IN_CTOR)
                            .arg(mc.name().map(|t| t.text().to_string()).unwrap_or_default())
                            .at(at),
                    );
                }
                stmts_iter.next();
                let (call, is_this) = if legacy {
                    attr.ctor_invocation(&mc)
                } else {
                    attr.analyze_stmt(es.syntax(), |a| a.ctor_invocation(&mc))
                };
                let call = match attr.bad_class_use(&call, mc.syntax()) {
                    true => Expr::error(call.pos),
                    false => call,
                };
                calls_this = is_this;
                prologue.push(Stmt {
                    kind: StmtKind::Expr(call),
                    pos: start(es.syntax()),
                });
            }
            None => {
                if let Some(sup) = cx.info.superclass_id() {
                    let body_pos = start(b.syntax());
                    let at = node_span(cx.file, body_pos, member.syntax());
                    let call = if enum_ctor {
                        attr.enum_super_call(body_pos, at)
                    } else {
                        attr.select_super = true;
                        attr.ecj_decl_ctor = Some((true, implicit_ctor_span, false));
                        let mark = attr.diags.len();
                        let call = attr.resolve_ctor_call(sup, Vec::new(), body_pos, at);
                        attr.ecj_implicit_super(mark, implicit_ctor_span, false);
                        attr.select_super = false;
                        call
                    };
                    let call = Stmt {
                        kind: StmtKind::Expr(call),
                        pos: body_pos,
                    };
                    if late_super {
                        implicit_super = Some(call);
                    } else {
                        prologue.push(call);
                    }
                }
            }
        }
        kind = MethodKind::Constructor {
            calls_this,
            generated: false,
            implicit: false,
        };
        let rest: Vec<ast::Stmt> = stmts_iter.collect();
        let saved = attr.in_prologue;
        if implicit_super.is_some() {
            attr.in_prologue = true;
        }
        for s in rest {
            attr.stmt_into(&s, &mut prologue);
        }
        attr.in_prologue = saved;
        if compact {
            let at = if attr.syms().ecj {
                b.syntax().text_range().end()
            } else {
                pos
            };
            let assigns = attr.component_assignments(&params, at);
            prologue.extend(assigns);
        }
        prologue.extend(implicit_super);
        attr.scopes.pop();
        let end = b
            .syntax()
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == merapi_syntax::SyntaxKind::R_BRACE)
            .last()
            .map(|t| t.text_range().start())
            .unwrap_or_else(|| b.syntax().text_range().end());
        Block {
            stmts: prologue,
            end,
        }
    });
    attr.flush_type_annotations(body_at);
    if is_ctor && body.is_none() {
        kind = MethodKind::Constructor {
            calls_this: false,
            generated: false,
            implicit: true,
        };
    }
    let mut enum_flags = if enum_ctor {
        crate::enums::enum_param_flags(&attr.locals, &params)
    } else {
        Vec::new()
    };
    let mut canonical_names = Vec::new();
    if let Some(kind) = canonical {
        enum_flags = crate::records::param_flags_for(kind, &attr.locals, &params);
        canonical_names = params.iter().map(|p| attr.locals[p.index()].name).collect();
    }
    let header_end = {
        let node = member.syntax();
        let base = node.text_range().start();
        let green = node.green();
        let mut offset = base;
        let mut found: Option<TextSize> = None;
        for child in green.children() {
            if let rowan::NodeOrToken::Node(n) = child {
                let kind = merapi_syntax::SyntaxKind::from_raw(n.kind().0);
                if matches!(
                    kind,
                    merapi_syntax::SyntaxKind::PARAMETER_LIST
                        | merapi_syntax::SyntaxKind::THROWS_CLAUSE
                        | merapi_syntax::SyntaxKind::DIMS
                ) {
                    let end = offset + n.text_len();
                    found = Some(found.map_or(end, |max: TextSize| max.max(end)));
                }
            }
            offset += child.text_len();
        }
        found.unwrap_or(pos)
    };
    if cx.sources.options.ecj.super_invocation
        && !attr.ecj_super_invocation
        && let Some(index) = index
        && let Some(d) = cx.ecj_missing_super_invocation(index)
    {
        attr.diags.push(d);
    }
    let unit = MethodUnit {
        name: minfo.name,
        descriptor: minfo.descriptor,
        flags: minfo.flags,
        kind,
        ret: minfo.ret.clone(),
        params,
        locals: attr.locals,
        body,
        pos,
        header_end,
        body_pos,
        throws: minfo.throws.to_vec(),
        signature: if enum_ctor && !minfo.generic_signature {
            Some(crate::enums::declared_signature(minfo.descriptor))
        } else {
            minfo
                .generic_signature
                .then(|| Symbol::intern(&cx.model.method_signature(minfo)))
        },
        frame: attr.frame,
        param_flags: enum_flags,
        param_names: canonical_names,
        param_annos: Vec::new(),
    };
    (unit, attr.diags)
}
