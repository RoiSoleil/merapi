use std::sync::Arc;

use merapi_model::{PrimitiveType, Type};
use merapi_span::{Symbol, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::{Attr, LocalInfo, is_var, pref, start};
use crate::enter::node_span;
use crate::ir::*;
use crate::messages;
use crate::resolve::Selection;

impl Attr<'_, '_> {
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

    fn close_method(&mut self, ty: &Type) -> Option<(InvokeKind, MemberRef, Box<[Type]>)> {
        let class = self.types().erasure(ty).class_id()?;
        let (cands, _) = self.method_candidates(ty, class, "close", None);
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
        let id = self.cx.next_id();
        self.scopes.push(Vec::new());
        let mut resources = Vec::new();
        let auto_closeable = Type::class(self.syms().auto_closeable);
        let throwable = self.syms().throwable_type();
        if let Some(spec) = t.resources() {
            for r in spec.resources() {
                let rnode = r.syntax().clone();
                let (var, init, declared, pos, ty, non_null) = match r.declarator() {
                    Some(d) => {
                        let Some(name_tok) = d.name() else {
                            continue;
                        };
                        let name = Symbol::intern(&ast::token_name(&name_tok));
                        let name_pos = name_tok.text_range().start();
                        let at = node_span(self.cx.file, name_pos, &rnode);
                        let init_node = d.initializer();
                        let is_var_decl =
                            matches!(r.ty(), Some(ast::Type::ClassType(c)) if is_var(&c));
                        let (ty, init) = if is_var_decl {
                            match &init_node {
                                Some(e) => {
                                    let v = self.value(e);
                                    (v.ty.clone(), v)
                                }
                                None => (Type::Error, Expr::error(name_pos)),
                            }
                        } else {
                            let mut ty = match r.ty() {
                                Some(t) => self.resolve_type_node(&t),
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
                            && !self.types().is_subtype(&ty, &auto_closeable)
                        {
                            let shown = self.display(&ty);
                            self.error(
                                messages::TRY_NOT_APPLICABLE,
                                at,
                                &[shown, "AutoCloseable".to_string()],
                            );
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
                        (var, init, true, name_pos, ty, non_null)
                    }
                    None => {
                        let Some(e) = r.expr() else {
                            continue;
                        };
                        let v = self.value(&e);
                        let pos = pref(e.syntax());
                        let at = self.span_of(e.syntax());
                        let is_var_ref = matches!(
                            v.kind,
                            ExprKind::Local(_)
                                | ExprKind::Field { .. }
                                | ExprKind::StaticField { .. }
                                | ExprKind::Error
                        );
                        if !is_var_ref {
                            self.error(messages::TRY_WITH_RESOURCES_EXPR_NEEDS_VAR, at, &[]);
                        } else if !v.is_error() && !self.types().is_subtype(&v.ty, &auto_closeable)
                        {
                            let shown = self.display(&v.ty);
                            self.error(
                                messages::TRY_NOT_APPLICABLE,
                                at,
                                &[shown, "AutoCloseable".to_string()],
                            );
                        }
                        let ty = v.ty.clone();
                        let var = self.synthetic_local("twrVar", ty.clone(), pos);
                        (var, v, false, pos, ty, false)
                    }
                };
                let (close_kind, close, close_thrown) = match self.close_method(&ty) {
                    Some(c) => c,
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
                let primary = self.synthetic_local("t", throwable.clone(), pos);
                let suppressed = self.synthetic_local("x2", throwable.clone(), pos);
                resources.push(Resource {
                    var,
                    init,
                    declared,
                    pos,
                    close,
                    close_kind,
                    close_thrown,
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
            let type_nodes = param.types();
            let multi = type_nodes.len() > 1;
            let mut alts: Vec<(Type, TextSize)> = Vec::new();
            for tn in &type_nodes {
                let ty = self.resolve_type_node(tn);
                let tpos = start(tn.syntax());
                let at = node_span(self.cx.file, tpos, tn.syntax());
                if matches!(ty, Type::Error) {
                    alts.push((ty, tpos));
                    continue;
                }
                if !self.types().is_subtype(&ty, &throwable) {
                    let args = [self.display(&ty), self.display(&throwable)];
                    self.error(messages::INCOMPATIBLE_TYPES, at, &args);
                    alts.push((Type::Error, tpos));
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
            }
            let good: Vec<Type> = alts
                .iter()
                .map(|(t, _)| t.clone())
                .filter(|t| !matches!(t, Type::Error))
                .collect();
            let param_ty = if good.is_empty() {
                Type::Error
            } else if multi {
                self.lub_classes(&good)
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

    pub(crate) fn synchronized_stmt(
        &mut self,
        s: &ast::SynchronizedStmt,
        node: &SyntaxNode,
    ) -> StmtKind {
        let lock = match s.lock() {
            Some(e) => {
                let v = self.value(&e);
                if !v.is_error() && !v.ty.is_reference() {
                    let at = self.span_at(start(node), node);
                    let shown = self.display(&v.ty);
                    self.error(messages::TYPE_FOUND_REQ_REFERENCE, at, &[shown]);
                    Expr::error(v.pos)
                } else {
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
        if self.cx.info.is_interface() {
            self.unsupported(node, "assert statements in interfaces");
            return StmtKind::Empty;
        }
        let cond = self.condition(a.condition(), node);
        let detail = a.detail().map(|d| self.value(&d));
        self.cx.uses_assert.set(true);
        let pos = start(node);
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
            detail,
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

    pub(crate) fn switch_stmt(&mut self, sw: &ast::SwitchStmt, node: &SyntaxNode) -> StmtKind {
        let selector = match sw.selector() {
            Some(e) => self.value(&e),
            None => Expr::error(start(node)),
        };
        let syms = self.syms();
        let sel_prim = match &selector.ty {
            Type::Primitive(p) => Some(*p),
            t => syms.unboxed(t),
        };
        let is_string = syms.is_string(&selector.ty);
        let kind = match sel_prim {
            Some(
                PrimitiveType::Int
                | PrimitiveType::Char
                | PrimitiveType::Short
                | PrimitiveType::Byte,
            ) => SwitchKind::Int,
            _ if is_string => SwitchKind::String,
            _ if selector.is_error() => SwitchKind::Int,
            _ => {
                let is_enum = self.enum_class_of(&selector.ty).is_some();
                if !is_enum {
                    self.unsupported(node, "switch on this selector type (pattern matching)");
                    return StmtKind::Empty;
                }
                SwitchKind::Int
            }
        };
        let enum_class = if sel_prim.is_none() && !is_string {
            self.enum_class_of(&selector.ty)
        } else {
            None
        };
        let mut enum_map: Option<MemberRef> = None;
        let label_ty = match (kind, sel_prim) {
            (SwitchKind::Int, Some(p)) => Type::Primitive(p),
            (SwitchKind::Int, None) => Type::Error,
            _ => syms.string_type(),
        };
        let selector = match kind {
            _ if enum_class.is_some() => selector,
            SwitchKind::Int if !selector.is_error() => {
                let sel = self.coerce(selector, &label_ty);
                self.coerce(sel, &Type::Primitive(PrimitiveType::Int))
            }
            _ => selector,
        };
        let target = self.switch_target();
        let mut cases = Vec::new();
        let mut seen: Vec<Const> = Vec::new();
        let mut has_default = false;
        let mut case_kind: Option<bool> = None;
        self.scopes.push(Vec::new());
        if let Some(block) = sw.block() {
            for case in block.cases() {
                let (label, rule, cnode) = match &case {
                    ast::SwitchCase::SwitchGroup(g) => (g.label(), false, g.syntax().clone()),
                    ast::SwitchCase::SwitchRule(r) => (r.label(), true, r.syntax().clone()),
                };
                let cpos = start(&cnode);
                match case_kind {
                    None => case_kind = Some(rule),
                    Some(k) if k != rule => {
                        let at = self.span_at(cpos, &cnode);
                        self.error(messages::DIFFERENT_CASE_KINDS, at, &[]);
                    }
                    _ => {}
                }
                let mut labels = Vec::new();
                let mut is_default = false;
                if let Some(label) = &label {
                    if label.is_default() {
                        if has_default {
                            let at = self.span_at(cpos, &cnode);
                            self.error(messages::DUPLICATE_DEFAULT_LABEL, at, &[]);
                        }
                        is_default = true;
                    }
                    for l in label.labels() {
                        match l {
                            ast::CaseLabel::CaseConstant(cc) => {
                                let Some(e) = cc.expr() else {
                                    continue;
                                };
                                if let ast::Expr::Literal(l) = strip_parens(&e)
                                    && matches!(l.value(), ast::LiteralValue::Null)
                                {
                                    self.unsupported(cc.syntax(), "case null");
                                    continue;
                                }
                                if let Some(ec) = enum_class {
                                    if let Some(c) = self.enum_case_label(
                                        &e,
                                        ec,
                                        &mut enum_map,
                                        &mut seen,
                                        cpos,
                                        &cnode,
                                    ) {
                                        labels.push((c, pref(e.syntax())));
                                    }
                                    continue;
                                }
                                if let Some(c) =
                                    self.case_constant(&e, kind, &label_ty, &mut seen, cpos, &cnode)
                                {
                                    labels.push((c, pref(e.syntax())));
                                }
                            }
                            ast::CaseLabel::DefaultLabel(d) => {
                                if has_default || is_default {
                                    let at = self.span_of(d.syntax());
                                    self.error(messages::DUPLICATE_DEFAULT_LABEL, at, &[]);
                                }
                                is_default = true;
                            }
                            ast::CaseLabel::CasePattern(p) => {
                                self.unsupported(p.syntax(), "case patterns");
                            }
                        }
                    }
                    if label.guard().is_some() {
                        self.unsupported(label.syntax(), "case guards");
                    }
                }
                has_default |= is_default;
                let mut stmts = Vec::new();
                match &case {
                    ast::SwitchCase::SwitchGroup(g) => {
                        for s in g.statements() {
                            self.stmt_into(&s, &mut stmts);
                        }
                    }
                    ast::SwitchCase::SwitchRule(r) => {
                        self.scopes.push(Vec::new());
                        if let Some(b) = r.body() {
                            self.stmt_into(&b, &mut stmts);
                        }
                        self.scopes.pop();
                    }
                }
                cases.push(Case {
                    labels,
                    is_default,
                    rule,
                    stmts,
                    pos: cpos,
                });
            }
        }
        self.scopes.pop();
        self.targets.pop();
        let temps = match kind {
            SwitchKind::String => {
                let pos = start(node);
                Some([
                    self.synthetic_local("s$", syms.string_type(), pos),
                    self.synthetic_local("tmp$", Type::Primitive(PrimitiveType::Int), pos),
                ])
            }
            SwitchKind::Int => None,
        };
        let end = node.text_range().end();
        let end = node
            .last_token()
            .map(|t| t.text_range().start())
            .unwrap_or(end);
        let selector = match enum_class {
            Some(ec) if !selector.is_error() => {
                let map = match enum_map {
                    Some(m) => Some(m),
                    None if !self.local_enum(ec) => self.enum_map_field(ec),
                    None => None,
                };
                self.enum_selector(selector, ec, map)
            }
            _ => selector,
        };
        StmtKind::Switch(Box::new(SwitchStmt {
            target,
            selector,
            kind,
            cases,
            temps,
            end,
        }))
    }

    fn case_constant(
        &mut self,
        e: &ast::Expr,
        kind: SwitchKind,
        label_ty: &Type,
        seen: &mut Vec<Const>,
        case_pos: TextSize,
        case_node: &SyntaxNode,
    ) -> Option<Const> {
        let v = self.value(e);
        if v.is_error() || matches!(label_ty, Type::Error) {
            return None;
        }
        let at = self.span_of(e.syntax());
        let v = self.assign_convert(v, label_ty, e.syntax());
        if v.is_error() {
            return None;
        }
        let Some(c) = v.constant.clone() else {
            let key = match kind {
                SwitchKind::String => messages::STRING_CONST_REQ,
                SwitchKind::Int => messages::CONST_EXPR_REQ,
            };
            self.error(key, at, &[]);
            return None;
        };
        let c = match (kind, c) {
            (SwitchKind::Int, Const::Int(i)) => Const::Int(i),
            (SwitchKind::String, Const::String(s)) => Const::String(Arc::clone(&s)),
            _ => return None,
        };
        if seen.contains(&c) {
            let label_at = self.span_at(case_pos, case_node);
            self.error(messages::DUPLICATE_CASE_LABEL, label_at, &[]);
            return None;
        }
        seen.push(c.clone());
        Some(c)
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
