use merapi_diag::Diagnostic;
use merapi_model::Type;
use merapi_span::{Symbol, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::{Attr, LocalInfo, pref, start};
use crate::enter::node_span;
use crate::ir::*;
use crate::messages;
use crate::resolve::Selection;

#[derive(PartialEq)]
enum ResourceBinding {
    Local(LocalId),
    Captured(u32, LocalId),
    Field(MemberRef),
}

fn resource_expr_name(attr: &Attr<'_, '_>, v: &Expr) -> Symbol {
    match &v.kind {
        ExprKind::Local(id) => attr.locals[id.index()].name,
        ExprKind::Captured { name, .. } => *name,
        ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => field.name,
        ExprKind::Seq { then, .. } => resource_expr_name(attr, then),
        _ => Symbol::intern(""),
    }
}

fn resource_binding(e: &ast::Expr, v: &Expr) -> Option<ResourceBinding> {
    let mut root = e.clone();
    while let ast::Expr::FieldAccess(access) = &root {
        root = access.receiver()?;
    }
    let named = matches!(root, ast::Expr::NameExpr(_));
    let mut v = v;
    while let ExprKind::Field { receiver, .. } = &v.kind
        && named
        && resource_binding(&root, receiver).is_some()
    {
        v = receiver;
    }
    match &v.kind {
        ExprKind::Local(id) => Some(ResourceBinding::Local(*id)),
        ExprKind::Captured { frame, local, .. } => Some(ResourceBinding::Captured(*frame, *local)),
        ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
            Some(ResourceBinding::Field(*field))
        }
        _ => None,
    }
}

impl Attr<'_, '_> {
    fn ecj_duplicate_resource(
        &mut self,
        known: &mut Vec<ResourceBinding>,
        e: &ast::Expr,
        v: &Expr,
    ) {
        let Some(binding) = resource_binding(e, v) else {
            return;
        };
        if !known.contains(&binding) {
            known.push(binding);
            return;
        }
        let range = crate::unused::trimmed_range(e.syntax());
        let shown = e.syntax().text().to_string();
        self.diags.push(
            merapi_diag::Diagnostic::warning(crate::ecj_messages::DUPLICATE_RESOURCE)
                .arg(shown.trim())
                .at(merapi_span::Span::new(self.cx.file, range)),
        );
    }

    pub(crate) fn ecj_type_ref_span(&self, tn: &ast::Type) -> merapi_span::Span {
        let mut span = node_span(self.cx.file, start(tn.syntax()), tn.syntax());
        if let Some(args) = tn.syntax().children().find(|n| n.kind() == TYPE_ARGUMENTS) {
            span.range = merapi_span::TextRange::new(span.range.start(), args.text_range().start());
        }
        span
    }

    fn opt_block(&mut self, b: Option<ast::Block>, node: &SyntaxNode) -> Block {
        match b {
            Some(b) => self.block(&b),
            None => Block {
                stmts: Vec::new(),
                end: node.text_range().end(),
            },
        }
    }

    pub(crate) fn lub_classes(&self, types: &[Type]) -> Type {
        let Some(first) = types.first() else {
            return Type::Error;
        };
        let Some(mut c) = first.class_id() else {
            return first.clone();
        };
        loop {
            let candidate = Type::class(c);
            if types.iter().all(|t| self.types().is_subtype(t, &candidate)) {
                return candidate;
            }
            match self
                .model()
                .complete(c)
                .ok()
                .and_then(|i| i.superclass_id())
            {
                Some(s) => c = s,
                None => return self.syms().object_type(),
            }
        }
    }

    fn close_method(
        &mut self,
        ty: &Type,
        pos: merapi_span::TextSize,
    ) -> Option<(InvokeKind, MemberRef, Box<[Type]>)> {
        let class = self.types().erasure(ty).class_id()?;
        let (cands, _, _) =
            self.method_candidates_at(pos, crate::resolve::CAPTURE_CLOSE, ty, class, "close", None);
        match self.select(&cands, &[]) {
            Selection::Found(i, _) => {
                let cand = cands[i].clone();
                let (kind, member) = self.invoke_kind(&cand, class, false);
                Some((kind, member, cand.thrown.clone()))
            }
            _ => None,
        }
    }

    pub(crate) fn try_stmt(&mut self, t: &ast::TryStmt, node: &SyntaxNode) -> StmtKind {
        if self.cx.sources.options.ecj.active
            && (t.resources().is_some_and(|spec| {
                spec.resources().any(|r| {
                    r.declarator().is_some_and(|d| {
                        d.initializer().is_none()
                            && d.syntax().children_with_tokens().any(|e| e.kind() == EQ)
                    })
                })
            }) || t.catches().any(|c| {
                !c.syntax()
                    .children_with_tokens()
                    .any(|e| e.kind() == L_PAREN)
                    || c.parameter().is_some_and(|param| param.name().is_none())
            }))
        {
            return StmtKind::Empty;
        }
        let id = self.cx.next_id();
        self.scopes.push(Vec::new());
        let mut resources = Vec::new();
        let auto_closeable = Type::class(self.syms().auto_closeable);
        let throwable = self.syms().throwable_type();
        if let Some(spec) = t.resources() {
            let spec_broken = self.cx.sources.options.ecj.active
                && spec
                    .resources()
                    .any(|r| r.declarator().is_some_and(|d| d.initializer().is_none()));
            let mut known = Vec::new();
            for r in spec.resources() {
                let rnode = r.syntax().clone();
                self.check_annotation_types(&rnode, |a| crate::annotate::DeclKind::Local {
                    var: r.ty().is_some_and(|t| a.is_var_local(&t)),
                });
                let find = self.find_begin();
                let (var, init, declared, pos, ty, non_null) = match r.declarator() {
                    Some(d) => {
                        let Some(name_tok) = d.name() else {
                            continue;
                        };
                        let name = Symbol::intern(&ast::token_name(&name_tok));
                        let name_pos = name_tok.text_range().start();
                        let at = node_span(self.cx.file, name_pos, &rnode);
                        let init_node = d.initializer();
                        let type_mark = self.diags.len();
                        if self.defers_lints() {
                            if let Some(t) = r.ty()
                                && !matches!(&t, ast::Type::ClassType(c) if self.is_var_type(c))
                            {
                                self.validate_node(&t, true);
                            }
                            self.settle_lints(type_mark, Some(d.syntax()));
                        }
                        self.deprecated_no_effect(r.modifiers().as_ref(), at);
                        self.check_variable_modifiers(r.modifiers().as_ref(), true, name, at);
                        let is_var_decl =
                            matches!(r.ty(), Some(ast::Type::ClassType(c)) if self.is_var_type(&c));
                        let (ty, init) = if is_var_decl {
                            match &init_node {
                                Some(e) => {
                                    let v = self.value(e);
                                    if v.ty == Type::Null {
                                        let at = match self.syms().ecj {
                                            true => merapi_span::Span::new(
                                                at.file,
                                                name_tok.text_range(),
                                            ),
                                            false => at,
                                        };
                                        let name = name.to_string();
                                        self.error(messages::CANT_INFER_NULL, at, &[name]);
                                        (Type::Error, v)
                                    } else {
                                        let ty = match self.syms().ecj {
                                            true => v.ty.clone(),
                                            false => self.inferred_local_type(&v, &v.ty),
                                        };
                                        (ty, v)
                                    }
                                }
                                None => (Type::Error, Expr::error(name_pos)),
                            }
                        } else {
                            let mut ty = match r.ty() {
                                Some(t) => {
                                    let ty = self.resolve_type_node(&t);
                                    if !self.defers_lints() {
                                        self.validate_type(&t, &ty, true);
                                    }
                                    ty
                                }
                                None => Type::Error,
                            };
                            for _ in 0..d.dims() {
                                ty = Type::array(ty);
                            }
                            let init = match &init_node {
                                Some(e) => self.initializer(e, &ty),
                                None => Expr::error(name_pos),
                            };
                            (ty, init)
                        };
                        let non_null = matches!(
                            init_node.as_ref().map(strip_parens),
                            Some(ast::Expr::NewExpr(_))
                        );
                        if !matches!(ty, Type::Error)
                            && (!self.cx.sources.options.ecj.active
                                || (init_node.is_some() && !spec_broken))
                            && !self.types().is_subtype(&ty, &auto_closeable)
                        {
                            let shown = self.display(&ty);
                            let at = if self.cx.sources.options.ecj.active {
                                r.ty().map(|t| self.span_of(t.syntax())).unwrap_or(at)
                            } else {
                                at
                            };
                            let closeable = match self.syms().ecj {
                                true => "AutoCloseable".to_string(),
                                false => self.display(&auto_closeable),
                            };
                            self.error(messages::TRY_NOT_APPLICABLE, at, &[shown, closeable]);
                        }
                        let var = self.declare_local(
                            name,
                            ty.clone(),
                            name_pos,
                            Some(at),
                            LocalInfo {
                                is_final: true,
                                constant: None,
                                has_init: true,
                                kind: VarKind::Resource,
                            },
                        );
                        known.push(ResourceBinding::Local(var));
                        if let Some(tnode) = r.ty() {
                            if self.declared_type_annotations(&tnode) {
                                self.lint_type_annotations(tnode.syntax());
                            }
                            let (mut annos, preceding_len) = if is_var_decl {
                                let collected = self.collect_type_annos(r.syntax(), &tnode, &ty);
                                let len = collected.len();
                                (collected, len)
                            } else {
                                self.collect_type_annos_parts(
                                    r.syntax(),
                                    &tnode,
                                    &ty,
                                    vec![(0u8, 0u8); d.dims()],
                                )
                            };
                            let mark = self.diags.len();
                            let dims_annos = self.dims_annotations(d.syntax(), 0);
                            annos.splice(preceding_len..preceding_len, dims_annos);
                            self.defer_type_annotation_diags(mark);
                            self.locals[var.index()].annos = annos;
                        }
                        (var, init, true, name_pos, ty, non_null)
                    }
                    None => {
                        let Some(e) = r.expr() else {
                            continue;
                        };
                        let v = self.value(&e);
                        let pos = self.pref_of(e.syntax());
                        let at = self.span_of(e.syntax());
                        let is_var_ref = matches!(
                            v.kind,
                            ExprKind::Local(_)
                                | ExprKind::Captured { .. }
                                | ExprKind::This
                                | ExprKind::OuterThis { .. }
                                | ExprKind::Field { .. }
                                | ExprKind::StaticField { .. }
                                | ExprKind::Error
                        ) || matches!(&v.kind, ExprKind::Seq { then, .. }
                            if matches!(then.kind, ExprKind::StaticField { .. }));
                        let invalid_expr = !is_var_ref || matches!(e, ast::Expr::ParenExpr(_));
                        if self.syms().ecj {
                            if invalid_expr {
                                self.error(messages::TRY_WITH_RESOURCES_EXPR_NEEDS_VAR, at, &[]);
                            } else if !v.is_error()
                                && !self.types().is_subtype(&v.ty, &auto_closeable)
                            {
                                let shown = self.display(&v.ty);
                                let closeable = match self.syms().ecj {
                                    true => "AutoCloseable".to_string(),
                                    false => self.display(&auto_closeable),
                                };
                                self.error(messages::TRY_NOT_APPLICABLE, at, &[shown, closeable]);
                            }
                        } else if !v.is_error() && !self.types().is_subtype(&v.ty, &auto_closeable)
                        {
                            let shown = self.display(&v.ty);
                            let closeable = self.display(&auto_closeable);
                            self.error(messages::TRY_NOT_APPLICABLE, at, &[shown, closeable]);
                        }
                        if self.syms().ecj && !self.speculative && is_var_ref {
                            self.ecj_duplicate_resource(&mut known, &e, &v);
                        }
                        let ty = v.ty.clone();
                        let var = self.synthetic_local("twrVar", ty.clone(), pos);
                        (var, v, false, pos, ty, false)
                    }
                };
                let (close_name, close_start, close_end) = if declared {
                    let name = self.locals[var.index()].name;
                    let end = pos + TextSize::from(name.as_str().len() as u32);
                    (name, pos, end)
                } else {
                    let name = resource_expr_name(self, &init);
                    let range = r
                        .expr()
                        .map(|e| crate::unused::trimmed_range(e.syntax()))
                        .unwrap_or_else(|| crate::unused::trimmed_range(&rnode));
                    (name, range.start(), range.end())
                };
                self.find_end(find, &rnode);
                if declared {
                    let at = node_span(self.cx.file, pos, &rnode);
                    self.lint_resource_close(&ty, at);
                }
                let closeable = self
                    .types()
                    .erasure(&ty)
                    .class_id()
                    .is_some_and(|c| self.types().is_subclass(c, self.syms().auto_closeable));
                if !declared && !closeable && !matches!(ty, Type::Error) {
                    let target = Type::class(self.syms().auto_closeable);
                    self.locals[var.index()].ty = target;
                }
                let resolved_close = self.close_method(&ty, pos);
                let close_error = if closeable && resolved_close.is_none() && !self.syms().ecj {
                    self.types().erasure(&ty).class_id().map(|class| {
                        Box::new(
                            Diagnostic::error(messages::CANT_RESOLVE_METHOD)
                                .arg("close")
                                .arg("")
                                .arg(self.cx.sources.location(self.model(), class))
                                .at(self.span_at(start(node), node)),
                        )
                    })
                } else {
                    None
                };
                let (close_kind, close, close_thrown) = match resolved_close {
                    Some(c) if closeable => c,
                    Some((_, _, thrown)) => (
                        InvokeKind::Interface,
                        MemberRef {
                            owner: self.syms().auto_closeable,
                            name: Symbol::intern("close"),
                            descriptor: Symbol::intern("()V"),
                            owner_is_interface: true,
                        },
                        thrown,
                    ),
                    None => (
                        InvokeKind::Interface,
                        MemberRef {
                            owner: self.syms().auto_closeable,
                            name: Symbol::intern("close"),
                            descriptor: Symbol::intern("()V"),
                            owner_is_interface: true,
                        },
                        Box::new([]) as Box<[Type]>,
                    ),
                };
                let primary = self.synthetic_local("t$", throwable.clone(), pos);
                let suppressed = self.synthetic_local("x2", throwable.clone(), pos);
                resources.push(Resource {
                    var,
                    init,
                    declared,
                    pos,
                    close_name,
                    close_start,
                    close_end,
                    close,
                    close_kind,
                    close_thrown,
                    close_error,
                    non_null,
                    primary,
                    suppressed,
                });
            }
        }
        let body = self.opt_block(t.body(), node);
        self.scopes.pop();
        let mut catches = Vec::new();
        for c in t.catches() {
            let cnode = c.syntax().clone();
            let cpos = start(&cnode);
            let Some(param) = c.parameter() else {
                continue;
            };
            let kind = match self.syms().ecj {
                true => crate::annotate::DeclKind::Local { var: false },
                false => crate::annotate::DeclKind::Parameter,
            };
            self.check_annotation_types(param.syntax(), |_| kind);
            let type_nodes = param.types();
            let multi = type_nodes.len() > 1;
            if crate::annotate::green_has_annotation(&param.syntax().green()) {
                for tn in &type_nodes {
                    self.lint_type_annotations(tn.syntax());
                }
            }
            let mut alts: Vec<(Type, TextSize)> = Vec::new();
            let mut alt_annos: Vec<Vec<crate::annotate::PathAnno>> = Vec::new();
            let ecj = self.cx.sources.options.ecj.active;
            let mut ecj_stopped = false;
            let mut ecj_unresolved = false;
            let mut ecj_alt_error = false;
            let mut ecj_seen: Vec<(Type, merapi_span::Span)> = Vec::new();
            let param_span = param
                .name()
                .map(|tok| crate::enter::token_span(self.cx.file, &tok));
            for tn in &type_nodes {
                if ecj_stopped {
                    alts.push((Type::Error, start(tn.syntax())));
                    alt_annos.push(Vec::new());
                    continue;
                }
                let ty = self.resolve_type_node(tn);
                if ecj
                    && multi
                    && (match &ty {
                        Type::Error => match tn {
                            ast::Type::ClassType(ct) if ct.type_arguments().is_some() => true,
                            ast::Type::ClassType(_) => {
                                self.scope.ecj_unresolved_member_qualifier(tn)
                            }
                            _ => false,
                        },
                        _ => {
                            matches!(tn, ast::Type::ClassType(ct) if ct.type_arguments().is_some())
                                && self.scope.inaccessible_member_type(&ty)
                        }
                    })
                {
                    alts.push((Type::Error, start(tn.syntax())));
                    alt_annos.push(Vec::new());
                    ecj_stopped = true;
                    continue;
                }
                if ecj {
                    self.validate_ecj_clause_type(tn, &ty);
                }
                self.declared_type_annotations(tn);
                let annos = self.collect_type_annos(param.syntax(), tn, &ty);
                let tpos = start(tn.syntax());
                let at = node_span(self.cx.file, tpos, tn.syntax());
                if ecj {
                    let ref_span = self.ecj_type_ref_span(tn);
                    if matches!(ty, Type::Error) {
                        ecj_unresolved = true;
                        alts.push((ty, tpos));
                        alt_annos.push(annos);
                        continue;
                    }
                    let hidden = self.scope.inaccessible_member_type(&ty);
                    let hidden_param = hidden
                        && matches!(tn, ast::Type::ClassType(ct) if ct.type_arguments().is_some());
                    let bound_param = crate::enter::is_bound_parameterized_type(&ty);
                    if bound_param && !hidden_param {
                        let span = if multi {
                            ref_span
                        } else {
                            param_span.unwrap_or(at)
                        };
                        let args = [self.display(&ty)];
                        self.error(messages::PARAMETERIZED_THROWS_TYPE, span, &args);
                        ecj_alt_error = true;
                    }
                    if matches!(ty, Type::TypeVar(_)) {
                        let span = if multi {
                            ref_span
                        } else {
                            param_span.unwrap_or(at)
                        };
                        let args = [self.display(&ty)];
                        self.error(messages::INVALID_TYPE_VAR_CATCH, span, &args);
                        ecj_alt_error = true;
                    }
                    if !hidden_param && !self.types().is_subtype(&ty, &throwable) {
                        let args = [self.display(&ty)];
                        self.error(messages::CANNOT_THROW_TYPE, ref_span, &args);
                        ecj_alt_error = true;
                    }
                    if multi {
                        for (p, pspan) in &ecj_seen {
                            if self.types().is_subtype(p, &ty) {
                                let args = [self.display(p), self.display(&ty)];
                                self.error(
                                    messages::MULTICATCH_TYPES_MUST_BE_DISJOINT,
                                    *pspan,
                                    &args,
                                );
                                ecj_alt_error = true;
                            } else if self.types().is_subtype(&ty, p) {
                                let args = [self.display(&ty), self.display(p)];
                                self.error(
                                    messages::MULTICATCH_TYPES_MUST_BE_DISJOINT,
                                    ref_span,
                                    &args,
                                );
                                ecj_alt_error = true;
                            }
                        }
                    }
                    ecj_seen.push((ty.clone(), ref_span));
                    if matches!(ty, Type::TypeVar(_)) {
                        if multi {
                            alts.push((Type::Error, tpos));
                        } else {
                            alts.push((ty, tpos));
                        }
                        alt_annos.push(annos);
                        continue;
                    }
                    if !self.types().is_subtype(&ty, &throwable) {
                        alts.push((Type::Error, tpos));
                    } else {
                        alts.push((ty, tpos));
                    }
                    alt_annos.push(annos);
                    continue;
                }
                if matches!(ty, Type::Error) {
                    alts.push((ty, tpos));
                    alt_annos.push(annos);
                    continue;
                }
                if matches!(ty, Type::TypeVar(_)) {
                    self.type_found_req(&ty, "class", tn.syntax());
                    alts.push((Type::Error, tpos));
                    alt_annos.push(annos);
                    continue;
                }
                if !self.types().is_subtype(&ty, &throwable) {
                    let args = [self.display(&ty), self.display(&throwable)];
                    self.error(messages::INCOMPATIBLE_TYPES, at, &args);
                    alts.push((Type::Error, tpos));
                    alt_annos.push(annos);
                    continue;
                }
                if multi {
                    let previous: Vec<Type> = alts
                        .iter()
                        .map(|(t, _)| t.clone())
                        .filter(|t| !matches!(t, Type::Error))
                        .collect();
                    for p in previous {
                        let sub = self.types().is_subtype(&ty, &p);
                        let sup = self.types().is_subtype(&p, &ty);
                        if sub || sup {
                            let (a, b) = if sub { (&ty, &p) } else { (&p, &ty) };
                            let args = [self.display(a), self.display(b)];
                            self.error(messages::MULTICATCH_TYPES_MUST_BE_DISJOINT, at, &args);
                        }
                    }
                }
                alts.push((ty, tpos));
                alt_annos.push(annos);
            }
            if ecj && multi && !ecj_stopped && !alts.is_empty() && ecj_unresolved && !ecj_alt_error
            {
                let last = type_nodes
                    .last()
                    .map_or_else(|| param.syntax(), |t| t.syntax());
                let at = node_span(self.cx.file, start(type_nodes[0].syntax()), last);
                self.error(messages::CANNOT_THROW_TYPE, at, &["Object".to_string()]);
            }
            let good: Vec<Type> = alts
                .iter()
                .map(|(t, _)| t.clone())
                .filter(|t| !matches!(t, Type::Error))
                .collect();
            let param_ty = if good.is_empty() {
                Type::Error
            } else if multi {
                let lub = match self.types().mt {
                    Some(mt) => mt.lub(&good),
                    None => self.lub_classes(&good),
                };
                match &lub {
                    Type::Class(c) if !ecj && !self.site_class_accessible(c.class) => {
                        Type::union(c.class)
                    }
                    _ => lub,
                }
            } else {
                good[0].clone()
            };
            let explicit_final = param.modifiers().is_some_and(|m| m.has(FINAL_KW));
            self.scopes.push(Vec::new());
            let local = match param.name() {
                Some(tok) => {
                    let name = Symbol::intern(&ast::token_name(&tok));
                    let npos = tok.text_range().start();
                    let at = node_span(self.cx.file, npos, param.syntax());
                    self.deprecated_no_effect(param.modifiers().as_ref(), at);
                    self.check_variable_modifiers(param.modifiers().as_ref(), true, name, at);
                    self.declare_local(
                        name,
                        param_ty,
                        npos,
                        Some(at),
                        LocalInfo {
                            is_final: explicit_final || multi,
                            constant: None,
                            has_init: false,
                            kind: if multi {
                                VarKind::MultiCatchParam
                            } else {
                                VarKind::CatchParam
                            },
                        },
                    )
                }
                None => self.synthetic_local("e$", param_ty, cpos),
            };
            let body = self.opt_block(c.body(), &cnode);
            self.scopes.pop();
            catches.push(Catch {
                param: local,
                types: alts,
                annos: alt_annos,
                body,
                pos: cpos,
            });
        }
        let finalizer = t.finally().map(|f| self.opt_block(f.body(), f.syntax()));
        let end = match (&finalizer, catches.last()) {
            (Some(f), _) => f.end,
            (None, Some(c)) => c.body.end,
            (None, None) => body.end,
        };
        StmtKind::Try(Box::new(TryStmt {
            id,
            resources,
            body,
            catches,
            finalizer,
            end,
        }))
    }

    fn identity_failures(
        &self,
        t: &Type,
        visited: &mut Vec<merapi_model::TypeVarId>,
        out: &mut Vec<Type>,
    ) {
        if let Type::TypeVar(v) = t {
            if visited.contains(v) {
                return;
            }
            visited.push(*v);
            for b in crate::generics::TypeOps::type_var_bounds(self.types(), *v) {
                self.identity_failures(&b, visited, out);
            }
            return;
        }
        let t = t.clone();
        if let Type::Intersection(it) = &t {
            for c in it.explicit_components() {
                self.identity_failures(c, visited, out);
            }
            return;
        }
        let concrete_value = self.value_classes_enabled()
            && t.class_id().is_some_and(|c| {
                self.model().complete(c).is_ok_and(|i| {
                    i.flags.contains(merapi_model::Flags::VALUE_CLASS)
                        && !i.flags.contains(merapi_model::Flags::ABSTRACT)
                })
            });
        if !t.is_reference() || matches!(t, Type::Null) || concrete_value {
            out.push(t);
        }
    }

    pub(crate) fn synchronized_stmt(
        &mut self,
        s: &ast::SynchronizedStmt,
        node: &SyntaxNode,
    ) -> StmtKind {
        let lock = match s.lock() {
            Some(e) => {
                let v = self.value(&e);
                let mut failures = Vec::new();
                if !v.is_error() {
                    self.identity_failures(&v.ty, &mut Vec::new(), &mut failures);
                }
                if !failures.is_empty() {
                    let at = self.span_at(start(node), node);
                    let key = if self.value_classes_enabled() {
                        messages::TYPE_FOUND_REQ_IDENTITY
                    } else {
                        messages::TYPE_FOUND_REQ_REFERENCE
                    };
                    for t in &failures {
                        let shown = self.display(t);
                        self.error(key, at, &[shown]);
                    }
                    Expr::error(v.pos)
                } else {
                    let value_based = v.ty.class_id().is_some_and(|c| {
                        self.model()
                            .complete(c)
                            .is_ok_and(|i| i.flags.contains(merapi_model::Flags::VALUE_BASED))
                    });
                    if value_based {
                        let at = self.span_at(start(node), node);
                        let category = if self.cx.sources.options.javac >= 25 {
                            "identity"
                        } else {
                            "synchronization"
                        };
                        self.warn(
                            category,
                            crate::lint_messages::ATTEMPT_TO_SYNCHRONIZE_ON_VALUE_BASED,
                            at,
                            &[],
                        );
                    }
                    v
                }
            }
            None => Expr::error(start(node)),
        };
        let temp = self.synthetic_local("lock$", self.syms().object_type(), start(node));
        let body = self.opt_block(s.body(), node);
        StmtKind::Synchronized { lock, temp, body }
    }

    pub(crate) fn assert_stmt(&mut self, a: &ast::AssertStmt, node: &SyntaxNode) -> StmtKind {
        let cond = self.condition(a.condition(), node);
        let detail = a.detail().map(|d| self.value(&d));
        let pos = start(node);
        let dropped = !self.syms().ecj && crate::ir::lowered_bool(&cond) == Some(true);
        if !dropped && !crate::flow::is_true(&cond) {
            if self.cx.info.is_interface() {
                let top = self.cx.sources.outermost(self.cx.index);
                self.cx
                    .sources
                    .register_interface_assert(self.cx.model, top, self.cx.class, pos);
            } else {
                self.cx.uses_assert.set(true);
            }
        }
        let at = self.span_at(pos, node);
        let args: Vec<Expr> = detail.iter().cloned().collect();
        let call = if args.iter().any(Expr::is_error) {
            Expr::error(pos)
        } else {
            self.resolve_ctor_call(self.syms().assertion_error, args, pos, at)
        };
        let (error_ctor, detail) = match call.kind {
            ExprKind::Invoke { method, args, .. } => (method, args.into_iter().next()),
            _ => (
                MemberRef {
                    owner: self.syms().assertion_error,
                    name: Symbol::intern("<init>"),
                    descriptor: Symbol::intern("()V"),
                    owner_is_interface: false,
                },
                detail,
            ),
        };
        StmtKind::Assert {
            cond,
            detail: detail.map(Box::new),
            error_ctor,
        }
    }

    pub(crate) fn class_literal(&mut self, c: &ast::ClassLiteral, node: &SyntaxNode) -> Expr {
        let pos = pref(node);
        let ty = match c.class_type() {
            Some(ast::Type::VoidType(_)) => Type::Void,
            Some(t) => self.resolve_type_node(&t),
            None => Type::Error,
        };
        if matches!(ty, Type::Error) {
            return Expr::error(pos);
        }
        let mut element = &ty;
        while let Type::Array(e) = element {
            element = e;
        }
        if let Type::TypeVar(v) = element {
            if self.syms().ecj {
                let at = merapi_span::Span::new(self.cx.file, crate::unused::trimmed_range(node));
                let shown = self.display(&Type::TypeVar(*v));
                self.error(
                    crate::ecj_messages::ILLEGAL_CLASS_LITERAL_TYPE_VAR,
                    at,
                    &[shown],
                );
            } else {
                let at = self.span_at(pos, node);
                self.error(messages::CANT_DEREF_TYPE_VAR, at, &[]);
            }
            return Expr::error(pos);
        }
        if let Some(t) = c.class_type() {
            self.deprecated_in(&t, &ty);
        }
        let arg = match &ty {
            Type::Primitive(p) => self.syms().boxed(*p),
            Type::Void => self
                .model()
                .find("java/lang/Void")
                .map(Type::class)
                .unwrap_or(Type::Error),
            other => self.types().erasure(other),
        };
        let lit_ty = Type::parameterized(self.syms().class, vec![arg], None);
        Expr::new(ExprKind::ClassLit(ty), lit_ty, pos)
    }
}

fn strip_parens(e: &ast::Expr) -> ast::Expr {
    match e {
        ast::Expr::ParenExpr(p) => p
            .expr()
            .map(|i| strip_parens(&i))
            .unwrap_or_else(|| e.clone()),
        other => other.clone(),
    }
}
