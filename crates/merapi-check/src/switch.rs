use std::ops::Range;
use std::sync::Arc;

use merapi_model::{ClassId, PrimitiveType, Type};
use merapi_span::{Span, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use merapi_types::ArgType;

use crate::attr::{Attr, pref, start};
use crate::generics::TypeOps;
use crate::infer::capture_identity;
use crate::ir::*;
use crate::messages;
use crate::patterns::Bindings;
use crate::resolve::Resolved;

pub(crate) type YieldArgs<'c> = Vec<(u32, u32, ArgType<'c>, bool, Option<i32>)>;

pub(crate) struct YieldCx<'c> {
    pub target: TargetId,
    pub expected: Option<Type>,
    pub found: Vec<(TextSize, Type, Option<Const>)>,
    pub args: Option<YieldArgs<'c>>,
    pub reference_result: bool,
    pub mismatches: Vec<Range<usize>>,
    pub failed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SelKind {
    Int,
    String,
    Enum(ClassId),
    Pattern,
    Error,
}

fn ecj_omitted_cases(nodes: &[ast::SwitchCase]) -> bool {
    let mut preceding = 0;
    for case in nodes {
        for part in case.syntax().children() {
            let first = part.first_token().map(|t| t.kind());
            let label = matches!(
                part.kind(),
                merapi_syntax::SyntaxKind::SWITCH_LABEL | merapi_syntax::SyntaxKind::DEFAULT_LABEL
            );
            let default = label && first == Some(merapi_syntax::SyntaxKind::DEFAULT_KW);
            if default && preceding > 1 {
                return crate::ecj_spans::has_leading_tag(&part, "$CASES-OMITTED$");
            }
            preceding += 1;
        }
    }
    false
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

fn string_literals(e: &ast::Expr) -> bool {
    match strip_parens(e) {
        ast::Expr::Literal(_) => true,
        ast::Expr::BinaryExpr(b) => {
            b.lhs().is_some_and(|l| string_literals(&l))
                && b.rhs().is_some_and(|r| string_literals(&r))
        }
        _ => false,
    }
}

fn is_null_literal(e: &ast::Expr) -> bool {
    matches!(strip_parens(e), ast::Expr::Literal(l) if matches!(l.value(), ast::LiteralValue::Null))
}

fn case_label_of(case: &ast::SwitchCase) -> Option<ast::SwitchLabel> {
    match case {
        ast::SwitchCase::SwitchGroup(g) => g.label(),
        ast::SwitchCase::SwitchRule(r) => r.label(),
    }
}

fn yielded(s: &SwitchStmt) -> Vec<&Expr> {
    let mut found = Vec::new();
    let mut todo: Vec<&Stmt> = s
        .cases
        .iter()
        .rev()
        .flat_map(|c| c.stmts.iter().rev())
        .collect();
    while let Some(stmt) = todo.pop() {
        if let StmtKind::Yield { target, value } = &stmt.kind
            && *target == s.target
        {
            found.push(value);
        }
        let mut inner = Vec::new();
        stmt.visit_parts(&mut |part| {
            if let crate::walk::Part::Stmt(st) = part {
                inner.push(st);
            }
        });
        todo.extend(inner.into_iter().rev());
    }
    found
}

pub(crate) fn switch_results(sw: &ast::SwitchExpr) -> Vec<ast::Expr> {
    fn scan(node: &SyntaxNode, out: &mut Vec<ast::Expr>) {
        for child in node.children() {
            match child.kind() {
                LAMBDA_EXPR | CLASS_BODY | SWITCH_EXPR => {}
                YIELD_STMT => {
                    if let Some(e) = ast::YieldStmt::cast(child).and_then(|y| y.expr()) {
                        out.push(e);
                    }
                }
                _ => scan(&child, out),
            }
        }
    }
    let mut out = Vec::new();
    let Some(block) = sw.block() else {
        return out;
    };
    for case in block.cases() {
        match case {
            ast::SwitchCase::SwitchRule(r) => match r.body() {
                Some(ast::Stmt::ExprStmt(es)) => out.extend(es.expr()),
                Some(b) => scan(b.syntax(), &mut out),
                None => {}
            },
            ast::SwitchCase::SwitchGroup(g) => {
                for st in g.statements() {
                    scan(st.syntax(), &mut out);
                }
            }
        }
    }
    out
}

pub(crate) fn pattern_has_bindings(p: &Pattern) -> bool {
    match &p.kind {
        PatternKind::Binding(v) => v.is_some(),
        PatternKind::Any => false,
        PatternKind::Record { components, .. } => {
            components.iter().any(|c| pattern_has_bindings(&c.pattern))
        }
    }
}

fn ecj_result_type(
    prims: &[PrimitiveType],
    found: &[(TextSize, Type, Option<Const>)],
) -> Option<PrimitiveType> {
    use PrimitiveType::*;
    if prims.contains(&Boolean) {
        return None;
    }
    let constant = |i: usize| match (prims[i], &found[i].2) {
        (Int, Some(Const::Int(v))) => Some(*v),
        _ => None,
    };
    let definite = |p: PrimitiveType| {
        prims.iter().enumerate().any(|(i, q)| {
            *q == p
                && !constant(i)
                    .is_some_and(|v| (i32::from(i16::MIN)..=i32::from(u16::MAX)).contains(&v))
        })
    };
    let found = [Double, Float, Long, Int, Short, Byte, Char]
        .into_iter()
        .find(|p| definite(*p))?;
    let narrow = matches!(found, Short | Byte | Char);
    let widened = found != Char && definite(Char)
        || (0..prims.len()).any(|i| constant(i).is_some_and(|v| !crate::types::fits(found, v)));
    Some(if narrow && widened { Int } else { found })
}

fn switch_label_broken(block: &Option<ast::SwitchBlock>) -> bool {
    block.iter().flat_map(|b| b.cases()).any(|case| {
        let label = match case {
            ast::SwitchCase::SwitchGroup(g) => g.label(),
            ast::SwitchCase::SwitchRule(r) => r.label(),
        };
        label.is_some_and(|label| {
            let mut seen = false;
            for case_label in label.labels() {
                seen = true;
                if let ast::CaseLabel::CaseConstant(cc) = case_label
                    && cc.expr().is_none()
                {
                    return true;
                }
            }
            !seen
                && !label
                    .syntax()
                    .children_with_tokens()
                    .any(|e| e.kind() == DEFAULT_KW)
        })
    })
}

fn may_have_results(switch: &SyntaxNode) -> bool {
    let mut below = switch.descendants();
    below.any(|n| matches!(n.kind(), SWITCH_RULE | YIELD_STMT))
}

impl<'a, 'c> Attr<'a, 'c> {
    pub(crate) fn switch_stmt(&mut self, sw: &ast::SwitchStmt, node: &SyntaxNode) -> StmtKind {
        if self.cx.sources.options.ecj.active && switch_label_broken(&sw.block()) {
            return StmtKind::Empty;
        }
        let s = self.switch_common(sw.selector(), sw.block(), node, false);
        StmtKind::Switch(Box::new(s))
    }

    pub(crate) fn switch_expr(&mut self, sw: &ast::SwitchExpr, target: Option<Type>) -> Expr {
        self.switch_expr_with(sw, target, None).0
    }

    pub(crate) fn switch_arg(
        &mut self,
        sw: &ast::SwitchExpr,
    ) -> Option<(Expr, Option<ArgType<'c>>)> {
        self.types().mt?;
        if !may_have_results(sw.syntax()) {
            return None;
        }
        let mark = self.diags.len();
        let found = crate::find::mark();
        let (v, args) = self.switch_expr_with(sw, None, Some(Vec::new()));
        self.diags.truncate(mark);
        crate::find::truncate(found);
        let arg = args.filter(|a| !a.is_empty()).map(|args| {
            let mut positions = Vec::with_capacity(args.len());
            let mut keys = Vec::with_capacity(args.len());
            let mut branches = Vec::with_capacity(args.len());
            let mut constants = Vec::with_capacity(args.len());
            let mut ecj_error = false;
            for (pos, key, arg, error, constant) in args {
                positions.push(pos);
                keys.push(key);
                branches.push(arg);
                constants.push(constant);
                ecj_error |= error;
            }
            ArgType::Deferred(std::rc::Rc::new(crate::lambda::ConditionalArg {
                settled: None,
                branches,
                positions,
                keys,
                wrapper: "",
                display: self.deferred_display(&ast::Expr::SwitchExpr(sw.clone())),
                bad_branch: None,
                ecj_error,
                ecj: self.syms().ecj,
                constants,
            }))
        });
        Some((v, arg))
    }

    fn switch_expr_with(
        &mut self,
        sw: &ast::SwitchExpr,
        target: Option<Type>,
        args: Option<YieldArgs<'c>>,
    ) -> (Expr, Option<YieldArgs<'c>>) {
        let node = sw.syntax();
        let pos = start(node);
        if self.cx.sources.options.ecj.active
            && (sw.selector().is_none() || switch_label_broken(&sw.block()))
        {
            return (Expr::error(pos), None);
        }
        let target = target.filter(|t| !matches!(t, Type::Error));
        let from = self.diags.len();
        self.yields.push(YieldCx {
            target: TargetId(u32::MAX),
            expected: target.clone(),
            found: Vec::new(),
            args,
            reference_result: false,
            mismatches: Vec::new(),
            failed: false,
        });
        let mut s = self.switch_common(sw.selector(), sw.block(), node, true);
        let cx = self.yields.pop().unwrap_or(YieldCx {
            target: s.target,
            expected: None,
            found: Vec::new(),
            args: None,
            reference_result: false,
            mismatches: Vec::new(),
            failed: false,
        });
        s.info.reference_result = cx.reference_result;
        let ecj_failed =
            self.cx.sources.options.ecj.active && (cx.failed || !cx.mismatches.is_empty());
        if ecj_failed {
            self.ecj_drop_mismatches(from, cx.mismatches, !cx.failed);
        }
        let at = self.span_at(pos, node);
        if s.cases.is_empty() {
            self.error(messages::SWITCH_EXPRESSION_EMPTY, at, &[]);
        } else if cx.found.is_empty() {
            self.error(messages::SWITCH_EXPRESSION_NO_RESULT_EXPRESSIONS, at, &[]);
        }
        let ty = match &target {
            Some(_) if ecj_failed => Type::Error,
            Some(t) => t.clone(),
            None => {
                let found = match cx.found.iter().any(|(_, t, _)| !capture_identity(t)) {
                    true => None,
                    false => Some(self.cond_type(&cx.found)),
                };
                let wild = |t: &Type| !self.syms().ecj && !capture_identity(t);
                let joined = match found.as_ref().is_none_or(wild) {
                    true => Some(yielded(&s))
                        .filter(|values| values.len() == cx.found.len())
                        .and_then(|values| self.joined_branches(node, pos, &values)),
                    false => None,
                };
                let ty = joined
                    .or(found)
                    .unwrap_or_else(|| self.cond_type(&cx.found));
                let target_id = s.target;
                for c in s.cases.iter_mut() {
                    for st in c.stmts.iter_mut() {
                        self.coerce_yields(st, target_id, &ty);
                    }
                }
                ty
            }
        };
        let mut e = Expr::new(ExprKind::Switch(Box::new(s)), ty, pos);
        e.literal = true;
        (e, cx.args)
    }

    fn coerce_yields(&self, s: &mut Stmt, target: TargetId, ty: &Type) {
        if let StmtKind::Yield { target: t, value } = &mut s.kind
            && *t == target
        {
            let v = std::mem::replace(value, Expr::error(s.pos));
            *value = self.coerce_result(v, ty);
            return;
        }
        for part in s.parts_mut() {
            if let crate::walk::PartMut::Stmt(st) = part {
                self.coerce_yields(st, target, ty);
            }
        }
    }

    pub(crate) fn branch_fits(&self, other: &Type, t: &Type) -> bool {
        let types = self.types();
        match types.mt {
            Some(mt) if !self.syms().ecj && self.cx.sources.options.javac < 28 => {
                self.captured_fits(other, &mt.capture(t))
            }
            _ => types.is_subtype(other, t),
        }
    }

    pub(crate) fn captured_fits(&self, other: &Type, t: &Type) -> bool {
        let types = self.types();
        match types.mt {
            Some(mt) if !self.syms().ecj && self.cx.sources.options.javac < 28 => {
                mt.is_subtype_unchecked(other, t, &mut merapi_types::Warner::new())
            }
            _ => types.is_subtype(other, t),
        }
    }

    pub(crate) fn cond_type_despite_errors(&self, types: &[Type]) -> Type {
        let error = |t: &Type| matches!(t, Type::Error);
        if !self.classifying || self.syms().ecj || types.first().is_none_or(error) {
            return Type::Error;
        }
        let boxed = |t: &Type| match t {
            Type::Primitive(p) => self.syms().boxed(*p),
            other => other.clone(),
        };
        let boxed: Vec<Type> = types.iter().map(boxed).collect();
        let accepts = |t: &&Type| {
            let fits = |o: &Type| o == *t || error(t) || error(o) || self.branch_fits(o, t);
            boxed.iter().all(fits)
        };
        boxed.iter().find(accepts).cloned().unwrap_or(Type::Error)
    }

    pub(crate) fn cond_type(&self, found: &[(TextSize, Type, Option<Const>)]) -> Type {
        let types: Vec<Type> = found.iter().map(|(_, t, _)| t.clone()).collect();
        let Some(first) = types.first() else {
            return self.syms().object_type();
        };
        if types.iter().any(|t| matches!(t, Type::Error)) {
            return self.cond_type_despite_errors(&types);
        }
        if types
            .iter()
            .skip(1)
            .all(|t| self.types().is_same_type(first, t))
        {
            return first.clone();
        }
        let unboxed: Vec<Option<PrimitiveType>> = types
            .iter()
            .map(|t| match t {
                Type::Primitive(p) => Some(*p),
                other if self.syms().ecj => self.syms().unboxed(other),
                other => self.unboxed(other),
            })
            .collect();
        if unboxed.iter().all(Option::is_some) {
            use PrimitiveType::*;
            let prims: Vec<PrimitiveType> = unboxed.iter().map(|p| p.unwrap_or(Int)).collect();
            if self.syms().ecj
                && let Some(p) = ecj_result_type(&prims, found)
            {
                return Type::Primitive(p);
            }
            for (i, p) in prims.iter().enumerate() {
                if !matches!(p, Byte | Short | Char) {
                    continue;
                }
                let same = |j: usize| {
                    j == i || prims[j] == *p && found[i].2.is_none() && found[j].2.is_none()
                };
                let ok = prims.iter().enumerate().filter(|(j, _)| !same(*j)).all(|(j, q)| {
                    *q == Int
                        && matches!(&found[j].2, Some(Const::Int(v)) if crate::types::fits(*p, *v))
                });
                if ok {
                    return Type::Primitive(*p);
                }
            }
            for cand in [Byte, Char, Short, Int, Long, Float, Double, Boolean] {
                if prims.iter().all(|p| {
                    *p == cand
                        || (*p != Boolean && cand != Boolean && crate::types::prim_widens(*p, cand))
                }) {
                    return Type::Primitive(cand);
                }
            }
        }
        let boxed: Vec<Type> = types
            .iter()
            .map(|t| match t {
                Type::Primitive(p) => self.syms().boxed(*p),
                other => other.clone(),
            })
            .collect();
        let widest = |fits: &dyn Fn(&Type, &Type) -> bool| {
            boxed.iter().enumerate().find_map(|(i, t)| {
                let mut others = boxed.iter().enumerate().filter(|(j, _)| *j != i);
                others.all(|(_, o)| fits(o, t)).then(|| t.clone())
            })
        };
        if let Some(t) = widest(&|o, t| self.branch_fits(o, t))
            .or_else(|| widest(&|o, t| self.types().is_subtype(o, t)))
        {
            return t;
        }
        let refs: Vec<Type> = boxed
            .into_iter()
            .filter(|t| !matches!(t, Type::Null))
            .collect();
        match self.types().mt {
            Some(mt) if !refs.is_empty() => mt.lub(&refs),
            _ => self.syms().object_type(),
        }
    }

    pub(crate) fn yield_stmt(&mut self, y: &ast::YieldStmt, node: &SyntaxNode) -> StmtKind {
        let pos = start(node);
        let Some(e) = y.expr() else {
            let Some(cx) = self.yields.last_mut() else {
                return StmtKind::Empty;
            };
            cx.found.push((pos, Type::Error, None));
            if let Some(args) = cx.args.as_mut() {
                args.push((
                    u32::from(pos),
                    u32::from(pos),
                    ArgType::Standalone(Type::Error),
                    true,
                    None,
                ));
            }
            let target = cx.target;
            let value = Expr::error(pos);
            return StmtKind::Yield { target, value };
        };
        let Some(cx) = self.yields.last() else {
            let at = self.span_at(pos, node);
            let key = if matches!(e, ast::Expr::ParenExpr(_)) {
                messages::NO_SWITCH_EXPRESSION_QUALIFY
            } else {
                messages::NO_SWITCH_EXPRESSION
            };
            self.error(key, at, &[]);
            let _ = self.expr(&e);
            return StmtKind::Empty;
        };
        let target = cx.target;
        let value = self.yield_value(&e);
        StmtKind::Yield { target, value }
    }

    fn yield_value(&mut self, e: &ast::Expr) -> Expr {
        let Some(cx) = self.yields.last() else {
            return self.value(e);
        };
        let expected = cx.expected.clone();
        let collect = cx.args.is_some();
        let value = match &expected {
            Some(t) => self.yield_to(e, t),
            None if collect => {
                let (v, arg, poly) = self.arg_of(e);
                let error = self.ecj_arg_error(e, &v, &arg, poly.is_some());
                let pos = self.pref_of(self.javac_unwrapped(e).syntax());
                let arg = self.branch_arg(e, &v, arg);
                if let Some(args) = self.yields.last_mut().and_then(|cx| cx.args.as_mut()) {
                    args.push((
                        u32::from(pos),
                        crate::lambda::placeholder_key(e),
                        arg,
                        error,
                        crate::lambda::int_constant(&v),
                    ));
                }
                v
            }
            None => self.value(e),
        };
        let reference_result = expected.is_none()
            && !self.cx.sources.options.ecj.active
            && self.reference_result(e, &value);
        let pos = self.pref_of(e.syntax());
        if let Some(cx) = self.yields.last_mut() {
            cx.reference_result |= reference_result;
            cx.found
                .push((pos, value.ty.clone(), value.constant.clone()));
        }
        value
    }

    fn reference_result(&self, e: &ast::Expr, value: &Expr) -> bool {
        let mut value = value;
        while let ExprKind::Convert { expr, .. }
        | ExprKind::Unbox { expr, .. }
        | ExprKind::CheckCast(expr) = &value.kind
        {
            value = expr;
        }
        match (crate::lambda::strip_parens(e), &value.kind) {
            (ast::Expr::MethodCall(_), ExprKind::Invoke { .. }) => {
                self.returns_method_variable(value)
            }
            (ast::Expr::SwitchExpr(_), ExprKind::Switch(sw)) => sw.info.reference_result,
            (
                ast::Expr::ConditionalExpr(c),
                ExprKind::Conditional {
                    then, otherwise, ..
                },
            ) => [(c.then_expr(), then), (c.else_expr(), otherwise)]
                .iter()
                .any(|(e, v)| e.as_ref().is_some_and(|e| self.reference_result(e, v))),
            _ => false,
        }
    }

    fn yield_to(&mut self, e: &ast::Expr, target: &Type) -> Expr {
        if self.syms().ecj {
            self.ecj_expect(e, target);
        }
        let inner = crate::lambda::strip_parens(e);
        let functional = crate::lambda::is_functional_expr(&inner);
        let v = self.expr_targeted(e, target);
        if functional || v.is_error() {
            if let Some(cx) = self.yields.last_mut() {
                let conditional = matches!(inner, ast::Expr::ConditionalExpr(_));
                cx.failed |= v.is_error() && !(conditional && self.ecj_poly_failed);
            }
            return v;
        }
        if matches!(v.ty, Type::Void) {
            let at = self.span_of(e.syntax());
            self.error(messages::VOID_NOT_ALLOWED, at, &[]);
            return Expr::error(v.pos);
        }
        let v = self.with_cached_capture(v, target);
        if let Some(key) = self.conversion_error(&v, target) {
            let key = if key == messages::POSSIBLE_LOSS {
                messages::POSSIBLE_LOSS_IN_SWITCH_EXPRESSION
            } else if key == messages::INCOMPATIBLE_TYPES {
                messages::INCOMPATIBLE_IN_SWITCH_EXPRESSION
            } else {
                key
            };
            let at = self.span_of(e.syntax());
            let args = [self.display(&self.shown_type(&v)), self.display(target)];
            let from = self.diags.len();
            if !self.ecj_uninferred_diamond(&inner, at) {
                let [found, req] = &args;
                let detail = match key {
                    k if k == messages::POSSIBLE_LOSS_IN_SWITCH_EXPRESSION => {
                        Some(format!("possible lossy conversion from {found} to {req}"))
                    }
                    k if k == messages::INCOMPATIBLE_IN_SWITCH_EXPRESSION => {
                        Some(format!("{found} cannot be converted to {req}"))
                    }
                    _ => None,
                };
                let detail = detail.filter(|_| self.nested_context(e.syntax()));
                match detail {
                    Some(d) => {
                        let fragment = self.in_context(e.syntax(), &d);
                        self.functional_error(at, &fragment, &fragment);
                    }
                    None => self.error(key, at, &args),
                }
            }
            let to = self.diags.len();
            let generic = self.ecj_generic_call(&inner, &v);
            if let Some(cx) = self.yields.last_mut() {
                cx.failed |= generic;
                if !generic {
                    cx.mismatches.push(from..to);
                }
            }
            return Expr::new(v.kind, Type::Error, v.pos);
        }
        self.assign_convert(v, target, e.syntax())
    }

    fn classify(
        &mut self,
        selector: &Expr,
        has_pattern_labels: bool,
        sel_node: Option<&SyntaxNode>,
        sel_at: Option<Span>,
    ) -> SelKind {
        if selector.is_error() {
            return SelKind::Error;
        }
        let syms = self.syms();
        let prim = match &selector.ty {
            Type::Primitive(p) => Some(*p),
            t => syms.unboxed(t),
        };
        let int_switch = matches!(
            prim,
            Some(
                PrimitiveType::Int
                    | PrimitiveType::Char
                    | PrimitiveType::Short
                    | PrimitiveType::Byte
            )
        );
        if selector.ty.is_primitive() && !int_switch {
            if self.primitive_patterns_removed() {
                if !self.syms().ecj && self.cx.sources.options.javac < 21 {
                    if let Some(at) = sel_at {
                        let level = self.cx.sources.options.source;
                        let feature = crate::features::Feature::PatternSwitch;
                        self.diags.push(feature.diagnostic(level, at));
                    }
                    return SelKind::Pattern;
                }
                if let Some(at) = sel_at {
                    let shown = self.display(&selector.ty);
                    self.error(messages::SELECTOR_TYPE_NOT_ALLOWED, at, &[shown]);
                }
                return SelKind::Error;
            }
            if let Some(node) = sel_node {
                let range = || crate::unused::trimmed_range(node);
                self.ecj_preview_conversion(&selector.ty, &selector.ty, range);
            }
            if self.syms().ecj && !self.cx.preview {
                if let Some(at) = sel_node.map(|n| self.span_of(n)) {
                    let shown = self.display(&selector.ty);
                    self.error(messages::SELECTOR_TYPE_NOT_ALLOWED, at, &[shown]);
                }
                return SelKind::Error;
            }
            if let (Some(n), Some(at)) = (sel_node, sel_at) {
                self.check_preview_primitive_at(n, at);
            }
            return SelKind::Pattern;
        }
        let enum_class = self.enum_class_of(&selector.ty);
        let string = syms.is_string(&selector.ty);
        if !int_switch && !string && enum_class.is_none() {
            let feature = crate::features::Feature::PatternSwitch;
            let level = self.cx.sources.options.source;
            let void_selector = self.syms().ecj && matches!(selector.ty, Type::Void);
            if self.syms().ecj {
                if !feature.allowed_in(level) && !void_selector {
                    if let Some(at) = sel_node.map(|n| self.span_of(n)) {
                        let shown = self.display(&selector.ty);
                        self.error(messages::SELECTOR_TYPE_NOT_ALLOWED, at, &[shown]);
                    }
                    return SelKind::Error;
                }
            } else if let Some(at) = sel_at {
                self.feature_check(feature, at);
            }
        }
        if has_pattern_labels {
            return SelKind::Pattern;
        }
        if int_switch {
            return SelKind::Int;
        }
        if string {
            return SelKind::String;
        }
        if let Some(e) = enum_class {
            return SelKind::Enum(e);
        }
        SelKind::Pattern
    }

    fn switch_common(
        &mut self,
        selector: Option<ast::Expr>,
        block: Option<ast::SwitchBlock>,
        node: &SyntaxNode,
        expression: bool,
    ) -> SwitchStmt {
        let selector_node = selector.clone();
        let mut selector = match &selector {
            Some(e) if self.syms().ecj => {
                let v = self.expr(e);
                if matches!(v.ty, Type::Void) {
                    let range = crate::unused::trimmed_range(e.syntax());
                    let at = Span::new(self.cx.file, range);
                    self.error(crate::ecj_messages::VOID_EXPRESSION, at, &[]);
                }
                v
            }
            Some(e) => self.value(e),
            None => Expr::error(start(node)),
        };
        if let Some(paren) = selector_node.as_ref().and_then(|e| e.syntax().parent()) {
            selector.set_start(paren.text_range().start());
            selector.literal |= selector.is_retyped();
        }
        if self.incomplete(&selector.ty)
            && !self.syms().ecj
            && let Some(class) = self.walks_missing(&selector.ty, &Type::Null)
        {
            let at = self.span_at(start(node), node);
            selector = self.missing_result(class, at);
        }
        let cases_ast: Vec<ast::SwitchCase> = block.iter().flat_map(|b| b.cases()).collect();
        let has_pattern_labels = cases_ast.iter().any(|c| {
            case_label_of(c).is_some_and(|l| {
                l.labels().any(|x| match x {
                    ast::CaseLabel::CasePattern(_) => true,
                    ast::CaseLabel::CaseConstant(cc) => {
                        cc.expr().is_some_and(|e| is_null_literal(&e))
                    }
                    ast::CaseLabel::DefaultLabel(_) => false,
                })
            })
        });
        let has_case_patterns = cases_ast.iter().any(|c| {
            case_label_of(c).is_some_and(|l| {
                l.labels()
                    .any(|x| matches!(x, ast::CaseLabel::CasePattern(_)))
            })
        });
        let sel_at = node
            .children()
            .find(|c| c.kind() == PAREN_EXPR)
            .map(|c| self.span_at(start(&c), &c))
            .or_else(|| selector_node.as_ref().map(|e| self.span_of(e.syntax())));
        let kind = self.classify(
            &selector,
            has_pattern_labels,
            selector_node.as_ref().map(|e| e.syntax()),
            sel_at,
        );
        let syms = self.syms();
        let seltype = selector.ty.clone();
        let check_error_labels = !syms.ecj
            && matches!(seltype, Type::Error)
            && cases_ast.iter().filter_map(case_label_of).any(|label| {
                label.labels().any(|item| {
                    matches!(item, ast::CaseLabel::CaseConstant(cc)
                    if cc.expr().is_some_and(|e| !matches!(e, ast::Expr::NameExpr(_))))
                })
            });
        let uncaptured = self.uncaptured_operand(&selector);
        let sel_prim = match &seltype {
            Type::Primitive(p) => Some(*p),
            t => syms.unboxed(t),
        };
        let enum_class = self.enum_class_of(&seltype);
        let string_switch = syms.is_string(&seltype);
        let int_switch = matches!(
            sel_prim,
            Some(
                PrimitiveType::Int
                    | PrimitiveType::Char
                    | PrimitiveType::Short
                    | PrimitiveType::Byte
            )
        );
        let boolean_switch = sel_prim == Some(PrimitiveType::Boolean);
        let pattern_switch = kind == SelKind::Pattern;
        let switch_kind = match kind {
            SelKind::String => SwitchKind::String,
            _ => SwitchKind::Int,
        };
        let label_ty = match (kind, sel_prim) {
            (SelKind::Int, Some(p)) => Type::Primitive(p),
            (SelKind::String, _) => syms.string_type(),
            _ => Type::Error,
        };
        let mut enum_map: Option<MemberRef> = None;
        let target = self.switch_target(expression);
        if let Some(cx) = self.yields.last_mut()
            && expression
        {
            cx.target = target;
        }
        let mut cases = Vec::new();
        let mut seen: Vec<Const> = Vec::new();
        let mut seen_enums: Vec<(ClassId, Symbol)> = Vec::new();
        if self.syms().ecj {
            for label in cases_ast.iter().filter_map(case_label_of) {
                self.ecj_mixed_labels(&label);
            }
        }
        let mut has_default = false;
        let mut has_unconditional = false;
        let mut has_null = false;
        let mut last_pattern_erroneous = false;
        let mut unconditional_label: Option<(usize, usize)> = None;
        let mut case_kind: Option<bool> = None;
        let mut mixing_error = false;
        let mut label_positions: Vec<Vec<TextSize>> = Vec::new();
        let mut case_nodes: Vec<SyntaxNode> = Vec::new();
        self.scopes.push(Vec::new());
        for case in &cases_ast {
            let (label, rule, cnode) = match case {
                ast::SwitchCase::SwitchGroup(g) => (g.label(), false, g.syntax().clone()),
                ast::SwitchCase::SwitchRule(r) => (r.label(), true, r.syntax().clone()),
            };
            let cpos = start(&cnode);
            let label_uses_start = self.case_label_uses.len();
            let label_refs_start = self.case_label_refs.len();
            let label_exprs_start = self.case_label_exprs.len();
            match case_kind {
                None => case_kind = Some(rule),
                Some(k) if k != rule && !mixing_error => {
                    if !self.syms().ecj {
                        let at = self.span_at(cpos, &cnode);
                        self.error(messages::DIFFERENT_CASE_KINDS, at, &[]);
                    } else if let Some(label) = label.as_ref()
                        && self.cx.sources.options.source >= 14
                    {
                        let range = crate::unused::trimmed_range(label.syntax());
                        let at = Span::new(self.cx.file, range);
                        self.error(crate::ecj_messages::MIXED_CASE_KINDS, at, &[]);
                    }
                    mixing_error = true;
                }
                _ => {}
            }
            let mut labels = Vec::new();
            let mut pats: Vec<(CaseLabel, TextSize)> = Vec::new();
            let mut is_default = false;
            let mut current: Option<Bindings> = None;
            let mut guard_expr: Option<Expr> = None;
            let mut guard_bindings: Option<Bindings> = None;
            let mut positions = Vec::new();
            if let Some(label) = &label {
                let label_kw = label
                    .syntax()
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == DEFAULT_KW);
                if let Some(kw) = label_kw {
                    let after = std::iter::successors(kw.next_token(), |t| t.next_token())
                        .find(|t| !t.kind().is_trivia());
                    let label_pos = match after {
                        Some(t) if !self.syms().ecj && self.cx.sources.options.javac < 21 => t,
                        _ => kw.clone(),
                    };
                    let at = self.span_at(label_pos.text_range().start(), label.syntax());
                    if has_default {
                        self.error(messages::DUPLICATE_DEFAULT_LABEL, at, &[]);
                    } else if has_unconditional {
                        self.error(messages::UNCONDITIONAL_PATTERN_AND_DEFAULT, at, &[]);
                    } else if boolean_switch
                        && !self.syms().ecj
                        && !self.primitive_patterns_removed()
                        && both_booleans(&seen)
                    {
                        self.error(messages::DEFAULT_AND_BOTH_BOOLEAN_VALUES, at, &[]);
                    }
                    has_default = true;
                    is_default = true;
                    positions.push(kw.text_range().start());
                    current = Some(Bindings::default());
                }
                for l in label.labels() {
                    let lpos = start(l.syntax());
                    positions.push(lpos);
                    let lat = self.span_at(lpos, l.syntax());
                    let mut lb = Bindings::default();
                    match l {
                        ast::CaseLabel::DefaultLabel(_) => {
                            if has_default {
                                let mut lat = lat;
                                if self.syms().ecj && label.labels().count() == 1 {
                                    lat.range = crate::unused::trimmed_range(label.syntax());
                                }
                                self.error(messages::DUPLICATE_DEFAULT_LABEL, lat, &[]);
                            } else if has_unconditional {
                                self.error(messages::UNCONDITIONAL_PATTERN_AND_DEFAULT, lat, &[]);
                            } else if boolean_switch
                                && !self.syms().ecj
                                && !self.primitive_patterns_removed()
                                && both_booleans(&seen)
                            {
                                self.error(messages::DEFAULT_AND_BOTH_BOOLEAN_VALUES, lat, &[]);
                            }
                            has_default = true;
                            is_default = true;
                            let after_null = matches!(pats.last(), Some((CaseLabel::Null, _)))
                                && pats.len() == 1;
                            if self.syms().ecj && !(after_null && positions.len() == 2) {
                                let key = crate::ecj_messages::CASE_DEFAULT_ONLY_AS_SECOND;
                                self.error(key, lat, &[]);
                            }
                        }
                        ast::CaseLabel::CaseConstant(cc) => {
                            let Some(e) = cc.expr() else {
                                continue;
                            };
                            if is_null_literal(&e) {
                                let feature = crate::features::Feature::CaseNull;
                                let level = self.cx.sources.options.source;
                                let at = self.span_of(e.syntax());
                                if self.syms().ecj {
                                    if !feature.allowed_in(level) {
                                        self.diags.push(
                                            merapi_diag::Diagnostic::error(
                                                messages::JAVA_FEATURE_NOT_SUPPORTED,
                                            )
                                            .arg("Pattern Matching in Switch")
                                            .arg("21")
                                            .arg(level.to_string())
                                            .at(at),
                                        );
                                    }
                                } else {
                                    self.feature_check(feature, at);
                                }
                                if has_null {
                                    self.error(messages::DUPLICATE_CASE_LABEL, lat, &[]);
                                }
                                has_null = true;
                                if seltype.is_primitive() {
                                    let at = self.span_of(e.syntax());
                                    let shown = self.display(&seltype);
                                    let (key, null) = match self.syms().ecj {
                                        true => {
                                            (crate::ecj_messages::INCOMPATIBLE_CASE_TYPE, "null")
                                        }
                                        false => (messages::INCOMPATIBLE_TYPES, "<null>"),
                                    };
                                    self.error(key, at, &[null.to_string(), shown]);
                                }
                                pats.push((CaseLabel::Null, lpos));
                                lb.null_pattern = true;
                            } else if let (Some(ec), false) = (enum_class, kind == SelKind::Error) {
                                if pattern_switch {
                                    if let Some(name) =
                                        self.enum_label_name(&e, ec, &mut seen_enums, lat)
                                    {
                                        pats.push((CaseLabel::Enum { class: ec, name }, lpos));
                                    }
                                } else if let Some(c) = self.enum_case_label(
                                    &e,
                                    ec,
                                    &mut enum_map,
                                    &mut seen,
                                    cpos,
                                    &cnode,
                                    start(node),
                                ) {
                                    labels.push((c, self.pref_of(e.syntax())));
                                    let name = match strip_parens(&e) {
                                        ast::Expr::NameExpr(n) => n.name(),
                                        ast::Expr::FieldAccess(f) => f.name(),
                                        _ => None,
                                    };
                                    if let Some(t) = name {
                                        let name = Symbol::intern(&ast::token_name(&t));
                                        if self.syms().ecj {
                                            let range = t.text_range();
                                            self.ecj_deprecated_constant(ec, name.as_str(), range);
                                        }
                                        pats.push((CaseLabel::Enum { class: ec, name }, lpos));
                                    }
                                }
                            } else if kind == SelKind::Error {
                                if check_error_labels {
                                    let v = self.value(&e);
                                    if !v.is_error()
                                        && v.constant.is_none()
                                        && self.enum_constant_of(&v).is_none()
                                    {
                                        self.error(
                                            messages::STRING_CONST_REQ,
                                            self.span_of(e.syntax()),
                                            &[],
                                        );
                                    }
                                } else if seltype.is_primitive()
                                    && self.primitive_patterns_removed()
                                {
                                    let v = self.value(&e);
                                    if !v.is_error() {
                                        let ty = v.ty.clone();
                                        let value = v.constant.clone();
                                        let c = self.assign_convert(v, &seltype, e.syntax());
                                        if let (false, Some(k)) = (c.is_error(), value) {
                                            if seen.iter().any(|known| known.same_value(&k)) {
                                                let at = self.span_at(cpos, &cnode);
                                                self.duplicate_case(&e, at);
                                            } else {
                                                seen.push(k.clone());
                                            }
                                            pats.push((CaseLabel::Const(k, ty), lpos));
                                        }
                                    }
                                } else {
                                    let mark = self.diags.len();
                                    let found_mark = crate::find::mark();
                                    let _ = self.value(&e);
                                    self.diags.truncate(mark);
                                    crate::find::truncate(found_mark);
                                }
                            } else if pattern_switch {
                                self.pattern_switch_constant(
                                    &e,
                                    &seltype,
                                    string_switch,
                                    int_switch,
                                    &mut seen,
                                    &mut seen_enums,
                                    &mut pats,
                                    lpos,
                                    lat,
                                    cpos,
                                    &cnode,
                                );
                            } else if let Some(c) = self.case_constant(
                                &e,
                                switch_kind,
                                &seltype,
                                &label_ty,
                                &mut seen,
                                cpos,
                                &cnode,
                            ) {
                                labels.push((c, self.pref_of(e.syntax())));
                            }
                        }
                        ast::CaseLabel::CasePattern(cp) => {
                            let Some(p) = cp.pattern() else {
                                continue;
                            };
                            self.loose_selector = self.inferred_operand(&selector);
                            let pattern = self.pattern(&p, &seltype);
                            let bindings = std::mem::take(&mut self.pattern_bindings);
                            let pat_at = self.span_at(start(p.syntax()), p.syntax());
                            let primary = self.tested_type(&pattern, &seltype);
                            let mixed = primary.is_primitive()
                                || seltype.is_primitive()
                                || matches!(seltype, Type::Void);
                            let mut rejected = false;
                            if self.syms().ecj && (mixed || kind == SelKind::Error) {
                                if kind != SelKind::Error
                                    && !matches!(primary, Type::Error)
                                    && !is_record_pattern(&pattern)
                                    && !self.ecj_primitive_route(&seltype, &primary)
                                {
                                    rejected = true;
                                    let shown = self.display(&primary);
                                    if primary.is_primitive() && !self.cx.preview {
                                        let key =
                                            crate::ecj_messages::UNEXPECTED_SWITCH_PATTERN_TYPE;
                                        self.error(key, pat_at, &[shown]);
                                    } else {
                                        let args = [self.display(&seltype), shown];
                                        self.error(messages::INCOMPATIBLE_TYPES, pat_at, &args);
                                    }
                                }
                            } else if primary.is_primitive() && self.primitive_patterns_removed() {
                                self.class_or_array_required(p.syntax(), &primary);
                            } else if kind != SelKind::Error || !self.primitive_patterns_removed() {
                                if primary.is_primitive() && primary != seltype {
                                    self.check_preview_primitive(p.syntax());
                                }
                                let applies = match self.syms().ecj {
                                    true => {
                                        let operand =
                                            selector_node.as_ref().map_or(node, |e| e.syntax());
                                        self.ecj_pattern_applies(
                                            pat_at,
                                            &seltype,
                                            &p,
                                            &primary,
                                            operand,
                                            crate::ecj_pattern::PatternSite::Case,
                                        )
                                    }
                                    false => None,
                                };
                                let missing = applies.is_none()
                                    && !self.types().is_castable(&seltype, &primary)
                                    && self.permitted_misses(&seltype, &primary, start(node), node);
                                if !missing && applies.is_none() {
                                    let _ = self.castable_written_pattern(
                                        pat_at, &seltype, &primary, &p, uncaptured,
                                    );
                                }
                            }
                            let mut bindings = bindings;
                            if self.syms().ecj && beside_pattern(cp.syntax()) {
                                self.ecj_named_patterns(&bindings);
                                bindings.clear();
                            }
                            lb.when_true = bindings;
                            if guard_bindings.is_none()
                                && let Some(g) = label.guard().and_then(|g| g.expr())
                            {
                                let scope = lb.when_true.clone();
                                let gv = self.in_bindings(&scope, |a| a.boolean_expr(&g));
                                let gb = self.take_bindings();
                                if gv.constant.as_ref().and_then(Const::as_bool) == Some(false) {
                                    let at = self.span_of(g.syntax());
                                    self.error(
                                        messages::GUARD_HAS_CONSTANT_EXPRESSION_FALSE,
                                        at,
                                        &[],
                                    );
                                }
                                guard_expr = Some(gv);
                                guard_bindings = Some(gb);
                            }
                            let unguarded =
                                guard_expr.as_ref().is_none_or(|g| {
                                    g.constant.as_ref().and_then(Const::as_bool) == Some(true)
                                }) && !label.guard().is_some_and(|_| guard_expr.is_none());
                            let erased_pt = if primary.is_primitive()
                                && self.primitive_patterns_removed()
                                || rejected
                                || self.syms().ecj && kind == SelKind::Error
                            {
                                Type::Error
                            } else {
                                self.types().erasure(&primary)
                            };
                            let is_record = matches!(pattern.kind, PatternKind::Record { .. });
                            let unconditional = unguarded
                                && !is_record
                                && !matches!(erased_pt, Type::Error)
                                && if self.primitive_patterns_removed() {
                                    let boxed = match self.types().erasure(&seltype) {
                                        Type::Primitive(p) => self.syms().boxed(p),
                                        t => t,
                                    };
                                    self.types().is_subtype(&boxed, &erased_pt)
                                } else {
                                    self.unconditionally_exact(&seltype, &erased_pt)
                                };
                            if unconditional {
                                if has_unconditional {
                                    if !self.syms().ecj {
                                        self.error(
                                            messages::DUPLICATE_UNCONDITIONAL_PATTERN,
                                            pat_at,
                                            &[],
                                        );
                                    }
                                } else if has_default && !self.syms().ecj {
                                    self.error(
                                        messages::UNCONDITIONAL_PATTERN_AND_DEFAULT,
                                        pat_at,
                                        &[],
                                    );
                                } else if boolean_switch
                                    && !self.syms().ecj
                                    && !self.primitive_patterns_removed()
                                    && both_booleans(&seen)
                                {
                                    self.error(
                                        messages::UNCONDITIONAL_PATTERN_AND_BOTH_BOOLEAN_VALUES,
                                        pat_at,
                                        &[],
                                    );
                                }
                                has_unconditional = true;
                                if unconditional_label.is_none() || !self.syms().ecj {
                                    unconditional_label = Some((cases.len(), pats.len()));
                                }
                            }
                            last_pattern_erroneous = matches!(erased_pt, Type::Error);
                            pats.push((CaseLabel::Pattern(pattern), lpos));
                        }
                    }
                    let at = self.span_at(lpos, &cnode);
                    current = Some(self.case_bindings(at, current, lb));
                }
            }
            let mut current = current.unwrap_or_default();
            if let Some(gb) = guard_bindings.take() {
                let at = self.span_at(cpos, &cnode);
                current = self.and_bindings(at, &current, &gb);
            }
            let label_uses = self.case_label_uses.split_off(label_uses_start);
            let label_refs = self.case_label_refs.split_off(label_refs_start);
            let label_exprs = self.case_label_exprs.split_off(label_exprs_start);
            let mut stmts = Vec::new();
            let mut end = cnode.text_range().end();
            let scope = current.when_true.clone();
            self.scopes.push(scope);
            match case {
                ast::SwitchCase::SwitchGroup(g) => {
                    for s in g.statements() {
                        self.stmt_into(&s, &mut stmts);
                    }
                }
                ast::SwitchCase::SwitchRule(r) => {
                    self.scopes.push(Vec::new());
                    if let Some(b) = r.body() {
                        end = b
                            .syntax()
                            .last_token()
                            .map(|t| t.text_range().start())
                            .unwrap_or(end);
                        match (&b, expression) {
                            (ast::Stmt::ExprStmt(es), true) => {
                                let spos = start(b.syntax());
                                if let Some(e) = es.expr() {
                                    let y = self.rule_yield(&e);
                                    stmts.push(Stmt { kind: y, pos: spos });
                                }
                            }
                            _ => self.stmt_into(&b, &mut stmts),
                        }
                    }
                    self.scopes.pop();
                }
            }
            self.scopes.pop();
            if let Some(scope) = self.scopes.last_mut() {
                for st in &stmts {
                    if let StmtKind::Local { local, .. } = st.kind {
                        scope.push(local);
                    }
                }
            }
            let completes = crate::flow::can_complete_normally(
                self.cx.file,
                &Block {
                    stmts: stmts.clone(),
                    end,
                },
            );
            label_positions.push(positions);
            case_nodes.push(cnode.clone());
            cases.push(Case {
                labels,
                is_default,
                rule,
                stmts,
                pos: cpos,
                end,
                pats,
                guard: guard_expr,
                completes,
                label_uses,
                label_exprs,
                label_refs,
            });
        }
        self.scopes.pop();
        self.targets.pop();
        let error_primitive_patterns = kind == SelKind::Error
            && seltype.is_primitive()
            && self.primitive_patterns_removed()
            && cases.iter().any(|c| {
                c.pats
                    .iter()
                    .any(|(l, _)| matches!(l, CaseLabel::Pattern(_) | CaseLabel::Null))
            });
        if pattern_switch && !self.syms().ecj {
            let selector = sel_at.filter(|_| !expression && self.cx.sources.options.javac < 27);
            self.walk_pattern_types(&cases, selector, node);
        }
        if pattern_switch || error_primitive_patterns {
            self.check_case_structure(&cases, &label_positions, &case_nodes, has_default);
            if !matches!(seltype, Type::Void) {
                self.check_dominance(
                    &cases,
                    &label_positions,
                    &case_nodes,
                    &cases_ast,
                    unconditional_label,
                );
            }
        }
        if self.syms().ecj
            && self.cx.preview
            && boolean_switch
            && has_default
            && both_booleans(&seen)
        {
            let at = Span::new(self.cx.file, crate::unused::trimmed_range(node));
            self.error(messages::DEFAULT_AND_BOTH_BOOLEAN_VALUES, at, &[]);
        }
        let ecj_reference = self.syms().ecj
            && kind == SelKind::Pattern
            && enum_class.is_none()
            && !seltype.is_primitive()
            && self.syms().unboxed(&seltype).is_none();
        let last_pattern_erroneous = last_pattern_erroneous && !ecj_reference;
        let unconditional = has_default || has_unconditional || last_pattern_erroneous;
        if last_pattern_erroneous
            && !has_default
            && !has_unconditional
            && kind != SelKind::Error
            && (expression || pattern_switch)
            && self.cx.sources.options.ecj.active
            && let Some(selector) = &selector_node
        {
            self.ecj_not_exhaustive(
                &seltype,
                &cases,
                &cases_ast,
                enum_class,
                expression,
                &[],
                selector.syntax(),
            );
        }
        if let (SelKind::Enum(class), Some(selector)) = (kind, &selector_node)
            && match has_default {
                true => self.cx.sources.options.ecj.enum_case_despite_default,
                false => !expression && self.cx.sources.options.ecj.active,
            }
        {
            self.ecj_missing_constants(&cases, &cases_ast, class, selector.syntax(), has_default);
        }
        let nulls_or_patterns = || {
            let labels = cases.iter().flat_map(|c| &c.pats);
            labels
                .into_iter()
                .any(|(l, _)| matches!(l, CaseLabel::Pattern(_) | CaseLabel::Null))
        };
        if let (Some(class), Some(selector)) = (enum_class, &selector_node)
            && !expression
            && has_default
            && self.cx.sources.options.ecj.enum_case_despite_default
            && nulls_or_patterns()
            && !ecj_omitted_cases(&cases_ast)
        {
            let names = self.enum_constant_names(class);
            let constants = Self::ecj_label_constants(&cases, &cases_ast, &names);
            if constants.len() < names.len() {
                let range = crate::unused::trimmed_range(selector.syntax());
                let at = Span::new(self.cx.file, range);
                self.error(messages::NOT_EXHAUSTIVE_STATEMENT, at, &[]);
            }
        }
        if !expression
            && kind != SelKind::Error
            && match enum_class {
                Some(_) => !has_default,
                None => !unconditional && !pattern_switch,
            }
            && self.cx.sources.options.ecj.missing_default
            && let Some(selector) = &selector_node
        {
            self.ecj_missing_default(enum_class, selector.syntax());
        }
        let needs_exhaustive =
            pattern_switch && (!matches!(seltype, Type::Void) || has_null || has_case_patterns);
        let mut exhaustive = false;
        let mut missing = Vec::new();
        let error_primitive =
            kind == SelKind::Error && seltype.is_primitive() && self.primitive_patterns_removed();
        if !unconditional
            && (expression || needs_exhaustive || error_primitive_patterns)
            && (kind != SelKind::Error || error_primitive)
        {
            let (ok, m) = match ecj_reference {
                true => {
                    let inferred = cases_ast
                        .iter()
                        .filter_map(case_label_of)
                        .flat_map(|l| l.syntax().descendants().collect::<Vec<_>>())
                        .filter_map(ast::TypePattern::cast)
                        .filter(|p| matches!(p.ty(), Some(ast::Type::ClassType(c)) if crate::attr::is_var(&c)))
                        .map(|p| start(p.syntax()))
                        .collect();
                    self.ecj_exhausts(&seltype, &cases, inferred)
                }
                false => {
                    let boolean = boolean_switch && !error_primitive;
                    self.exhausts(&seltype, uncaptured, &cases, boolean, sel_at)
                }
            };
            exhaustive = ok;
            if !ok
                && self.cx.sources.options.ecj.active
                && let Some(selector) = &selector_node
            {
                self.ecj_not_exhaustive(
                    &seltype,
                    &cases,
                    &cases_ast,
                    enum_class,
                    expression,
                    &m,
                    selector.syntax(),
                );
            }
            missing = if self.cx.sources.options.exhaustive_details {
                m
            } else {
                Vec::new()
            };
        }
        if kind == SelKind::Error && !error_primitive {
            exhaustive = true;
        }
        if self.syms().ecj && !self.ecj_rejected_patterns(&cases_ast).is_empty() {
            exhaustive = true;
        }
        let temps = match kind {
            SelKind::String => {
                let pos = start(node);
                Some([
                    self.synthetic_local("s$", syms.string_type(), pos),
                    self.synthetic_local("tmp$", Type::Primitive(PrimitiveType::Int), pos),
                ])
            }
            _ => None,
        };
        let end = node
            .last_token()
            .map(|t| t.text_range().start())
            .unwrap_or(node.text_range().end());
        let paren = node
            .descendants_with_tokens()
            .find(|e| e.kind() == L_PAREN)
            .map_or(start(node), |e| e.text_range().start());
        let selector = match kind {
            SelKind::Int => {
                let sel = self.coerce(selector, &label_ty);
                self.coerce(sel, &Type::Primitive(PrimitiveType::Int))
            }
            SelKind::Enum(ec) => {
                let map = match enum_map {
                    Some(m) => Some(m),
                    None if !self.local_enum(ec) => self.enum_map_field(ec, start(node)),
                    None => None,
                };
                self.enum_selector(selector, ec, map, start(node))
            }
            _ => selector,
        };
        SwitchStmt {
            target,
            selector,
            kind: switch_kind,
            cases,
            temps,
            end,
            pos: start(node),
            info: SwitchInfo {
                pattern: pattern_switch,
                enum_selector: enum_class.is_some(),
                unconditional,
                exhaustive,
                needs_exhaustive,
                restart: false,
                no_null_check: false,
                endpos_lost: matches!(kind, SelKind::String | SelKind::Enum(_)),
                reference_result: false,
                paren,
            },
            missing,
        }
    }

    fn ecj_label_constants(
        cases: &[Case],
        nodes: &[ast::SwitchCase],
        names: &[Symbol],
    ) -> Vec<Symbol> {
        nodes
            .iter()
            .filter_map(case_label_of)
            .flat_map(|l| l.labels())
            .filter_map(|l| match l {
                ast::CaseLabel::CaseConstant(c) => match strip_parens(&c.expr()?) {
                    ast::Expr::NameExpr(n) => n.name(),
                    ast::Expr::FieldAccess(f) => f.name().filter(|t| {
                        let name = ast::token_name(t);
                        cases.iter().flat_map(|c| &c.pats).any(|(l, _)| {
                                matches!(l, CaseLabel::Enum { name: n, .. } if n.as_str() == &*name)
                            })
                    }),
                    _ => None,
                },
                _ => None,
            })
            .map(|t| Symbol::intern(&ast::token_name(&t)))
            .filter(|n| names.contains(n))
            .collect()
    }

    fn ecj_targeted_fields(&self, nodes: &[ast::SwitchCase]) -> usize {
        let (Some(first), Some(last)) = (nodes.first(), nodes.last()) else {
            return 0;
        };
        let range = TextRange::new(
            first.syntax().text_range().start(),
            last.syntax().text_range().end(),
        );
        let targeted = self.diags.iter().filter(|d| {
            d.key == crate::ecj_messages::ENUM_SWITCH_CANNOT_TARGET_FIELD
                && d.primary
                    .as_ref()
                    .is_some_and(|l| range.contains_range(l.span.range))
        });
        targeted.count()
    }

    fn ecj_missing_constants(
        &mut self,
        cases: &[Case],
        nodes: &[ast::SwitchCase],
        class: ClassId,
        selector: &SyntaxNode,
        despite_default: bool,
    ) {
        let names = self.enum_constant_names(class);
        let constants = Self::ecj_label_constants(cases, nodes, &names);
        let labels = nodes.len() - usize::from(despite_default);
        let listed = constants.len() + self.ecj_targeted_fields(nodes);
        if listed < labels || listed == names.len() {
            return;
        }
        let key = match despite_default {
            true if ecj_omitted_cases(nodes) => return,
            true => crate::ecj_messages::MISSING_ENUM_CONSTANT_CASE_DESPITE_DEFAULT,
            false => crate::ecj_messages::MISSING_ENUM_CONSTANT_CASE,
        };
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(selector));
        let shown = self.ecj_short_type(&Type::class(class));
        for name in names.iter().filter(|n| !constants.contains(n)) {
            self.diags.push(
                merapi_diag::Diagnostic::warning(key)
                    .arg(shown.clone())
                    .arg(name.as_str())
                    .at(at),
            );
        }
    }

    fn ecj_missing_default(&mut self, enum_class: Option<ClassId>, selector: &SyntaxNode) {
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(selector));
        let d = match enum_class {
            Some(class) => {
                let shown = self.ecj_short_type(&Type::class(class));
                merapi_diag::Diagnostic::warning(crate::ecj_messages::MISSING_ENUM_DEFAULT_CASE)
                    .arg(shown)
            }
            None => merapi_diag::Diagnostic::warning(crate::ecj_messages::MISSING_DEFAULT_CASE),
        };
        self.diags.push(d.at(at));
    }

    fn ecj_rejected_patterns(&self, nodes: &[ast::SwitchCase]) -> Vec<TextSize> {
        let patterns: Vec<merapi_span::TextRange> = nodes
            .iter()
            .filter_map(case_label_of)
            .flat_map(|l| l.labels())
            .filter_map(|l| match l {
                ast::CaseLabel::CasePattern(p) => {
                    Some(crate::unused::trimmed_range(p.pattern()?.syntax()))
                }
                _ => None,
            })
            .collect();
        self.diags
            .iter()
            .filter(|d| {
                d.severity == merapi_diag::Severity::Error
                    && d.key.code != messages::PATTERN_TYPE_CANNOT_INFER.code
                    && d.key.code != messages::PATTERN_DOMINATED.code
                    && d.key.code != messages::INVALID_CASE_LABEL_COMBINATION.code
                    && d.key.code != messages::INCORRECT_NUMBER_OF_NESTED_PATTERNS.code
            })
            .filter_map(|d| d.primary.as_ref())
            .filter(|l| l.span.file == self.cx.file && patterns.contains(&l.span.range))
            .map(|l| l.span.range.start())
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn ecj_not_exhaustive(
        &mut self,
        seltype: &Type,
        cases: &[Case],
        nodes: &[ast::SwitchCase],
        enum_class: Option<ClassId>,
        expression: bool,
        missing: &[String],
        selector: &SyntaxNode,
    ) {
        let failed = !self.ecj_rejected_patterns(nodes).is_empty();
        if failed {
            return;
        }
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(selector));
        if let Some(class) = enum_class {
            let plain = cases.iter().all(|c| {
                c.pats
                    .iter()
                    .all(|(l, _)| matches!(l, CaseLabel::Enum { .. }))
            });
            let names = self.enum_constant_names(class);
            let constants = Self::ecj_label_constants(cases, nodes, &names);
            let listed = constants.len() + self.ecj_targeted_fields(nodes);
            if plain && (listed < nodes.len() || listed == names.len()) {
                return;
            }
            if expression {
                for _ in names.iter().filter(|n| !constants.contains(n)) {
                    self.error(messages::NOT_EXHAUSTIVE, at, &[]);
                }
                return;
            }
        }
        let records = cases.iter().any(|c| {
            c.pats.iter().any(|(l, _)| {
                matches!(l, CaseLabel::Pattern(p) if matches!(p.kind, PatternKind::Record { .. }))
            })
        });
        let sealed = self.ecj_sealed(seltype);
        let listed =
            self.cx.sources.options.source >= 27 && (records || sealed) && !missing.is_empty();
        let key = match (expression, listed) {
            (true, false) => crate::ecj_messages::SWITCH_EXPRESSION_LACKS_DEFAULT,
            (true, true) => crate::ecj_messages::SWITCH_EXPRESSION_LACKS_PATTERNS,
            (false, false) => messages::NOT_EXHAUSTIVE_STATEMENT,
            (false, true) => crate::ecj_messages::ENHANCED_SWITCH_LACKS_PATTERNS,
        };
        match listed {
            true => {
                let shown: Vec<String> = missing.iter().map(|m| simple_pattern(m)).collect();
                self.error(key, at, &[shown.join(", ")]);
            }
            false => self.error(key, at, &[]),
        }
    }

    fn rule_yield(&mut self, e: &ast::Expr) -> StmtKind {
        self.analyze_stmt(e.syntax(), |a| a.rule_yield_unanalyzed(e))
    }

    fn rule_yield_unanalyzed(&mut self, e: &ast::Expr) -> StmtKind {
        let Some(cx) = self.yields.last() else {
            return StmtKind::Expr(self.expr(e));
        };
        let target = cx.target;
        let value = self.yield_value(e);
        StmtKind::Yield { target, value }
    }

    pub(crate) fn unconditionally_exact(&self, sel: &Type, pattern: &Type) -> bool {
        let types = self.types();
        if sel.is_primitive() || pattern.is_primitive() {
            return types.is_unconditionally_exact(sel, pattern);
        }
        let s = types.erasure(sel);
        let s = match &s {
            Type::TypeVar(_) | Type::Captured(_) => types.erasure(&types.upper_bound(sel)),
            _ => s,
        };
        types.is_subtype(&s, pattern)
    }

    fn enum_label_name(
        &mut self,
        e: &ast::Expr,
        enum_class: ClassId,
        seen: &mut Vec<(ClassId, Symbol)>,
        label_at: Span,
    ) -> Option<Symbol> {
        if !matches!(e, ast::Expr::NameExpr(_)) && !self.allows_pattern_switch() {
            let at = self.span_of(e.syntax());
            self.error(messages::ENUM_LABEL_MUST_BE_UNQUALIFIED_ENUM, at, &[]);
            return None;
        }
        let label = self.ecj_enum_label(e);
        let name = match &label {
            ast::Expr::NameExpr(n) => n.name().map(|t| ast::token_name(&t).to_string()),
            ast::Expr::FieldAccess(f) => {
                let mark = self.diags.len();
                let ok = f.receiver().is_some_and(|r| {
                    matches!(self.qualifier(&r, true, false), Resolved::Type(c) if c == enum_class)
                });
                if !ok && !self.syms().ecj {
                    self.diags.truncate(mark);
                }
                if ok {
                    f.name().map(|t| ast::token_name(&t).to_string())
                } else {
                    None
                }
            }
            _ => None,
        };
        let names = self.enum_constant_names(enum_class);
        let Some(name) = name.filter(|n| names.iter().any(|c| c.as_str() == n)) else {
            if self.ecj_unknown_enum_label(e, enum_class) {
                return None;
            }
            if !self.allows_pattern_switch() {
                let at = self.span_of(e.syntax());
                self.error(messages::ENUM_LABEL_MUST_BE_UNQUALIFIED_ENUM, at, &[]);
                return None;
            }
            let (class, sym) = self.other_enum_label(e, enum_class)?;
            if seen.contains(&(class, sym)) {
                self.duplicate_case(e, label_at);
                return None;
            }
            seen.push((class, sym));
            return (class == enum_class).then_some(sym);
        };
        self.ecj_check_parentheses(e);
        let sym = Symbol::intern(&name);
        if seen.contains(&(enum_class, sym)) {
            self.duplicate_case(e, label_at);
            return None;
        }
        seen.push((enum_class, sym));
        if self.syms().ecj {
            self.ecj_deprecated_constant(enum_class, sym.as_str(), label_at.range);
        }
        Some(sym)
    }

    #[allow(clippy::too_many_arguments)]
    fn pattern_switch_constant(
        &mut self,
        e: &ast::Expr,
        seltype: &Type,
        string_switch: bool,
        int_switch: bool,
        seen: &mut Vec<Const>,
        seen_enums: &mut Vec<(ClassId, Symbol)>,
        pats: &mut Vec<(CaseLabel, TextSize)>,
        lpos: TextSize,
        lat: Span,
        cpos: TextSize,
        cnode: &SyntaxNode,
    ) {
        if self.syms().ecj && matches!(seltype, Type::Void) {
            let _ = self.value(e);
            return;
        }
        if let Some(constant) = self.qualified_enum_constant(e) {
            self.enum_constant_label(e, seltype, constant, seen_enums, pats, lpos, lat);
            return;
        }
        if let ast::Expr::NameExpr(n) = strip_parens(e)
            && let Some(tok) = n.name()
            && self
                .lookup_local(Symbol::intern(&ast::token_name(&tok)))
                .is_none()
            && self.is_type_name(&strip_parens(e))
        {
            let at = self.span_of(e.syntax());
            match self.syms().ecj {
                true => {
                    let name = ast::token_name(&tok).to_string();
                    self.error(messages::CANT_RESOLVE_VAR, at, &[name]);
                }
                false => self.error(messages::PATTERN_EXPECTED, at, &[]),
            }
            return;
        }
        if self.selected_label_fails(e, seltype) {
            return;
        }
        let v = self.value(e);
        if v.is_error() {
            return;
        }
        if !self.cx.sources.options.ecj.active {
            crate::lower::ClassDefScan {
                model: self.model(),
                scan_lambdas: true,
            }
            .class_defs_in(&v, &mut self.cx.label_classes.borrow_mut());
        }
        if self.cx.sources.options.ecj.active && self.ecj_not_enum_constant(e, &v, seltype) {
            return;
        }
        if let Some(constant) = self.enum_constant_of(&v) {
            self.record_label_receiver(&v);
            self.enum_constant_label(e, seltype, constant, seen_enums, pats, lpos, lat);
            return;
        }
        if !self.case_label_assignable(&v, seltype, e.syntax()) {
            return;
        }
        let own_ty = v.ty.clone();
        let v = if string_switch {
            self.assign_convert(v, seltype, e.syntax())
        } else if int_switch {
            let prim = match seltype {
                Type::Primitive(p) => Type::Primitive(*p),
                t => self
                    .syms()
                    .unboxed(t)
                    .map(Type::Primitive)
                    .unwrap_or_else(|| t.clone()),
            };
            self.assign_convert(v, &prim, e.syntax())
        } else {
            v
        };
        if v.is_error() {
            return;
        }
        let Some(c) = v.constant.clone() else {
            let at = self.span_of(e.syntax());
            let key = if string_switch {
                messages::STRING_CONST_REQ
            } else if int_switch {
                messages::CONST_EXPR_REQ
            } else {
                messages::PATTERN_OR_ENUM_REQ
            };
            self.error(key, at, &[]);
            return;
        };
        let cty = v.ty.clone();
        let lfdb = matches!(
            cty,
            Type::Primitive(
                PrimitiveType::Long
                    | PrimitiveType::Float
                    | PrimitiveType::Double
                    | PrimitiveType::Boolean
            )
        );
        let lfdb = lfdb && !self.primitive_patterns_removed();
        let unboxed_sel = match seltype {
            Type::Primitive(p) => Some(*p),
            t => self.syms().unboxed(t),
        };
        let same = matches!(cty, Type::Primitive(p) if Some(p) == unboxed_sel);
        if lfdb && (same || !self.cx.sources.options.ecj.active) {
            self.check_preview_primitive(e.syntax());
            let label = e.syntax().ancestors().find_map(ast::SwitchLabel::cast);
            if let Some(label) = label {
                self.ecj_preview_conversion(&cty, seltype, || {
                    let start = crate::unused::trimmed_range(label.syntax()).start();
                    let labels = label.syntax().children().last();
                    let end = labels.map_or(start, |l| crate::unused::trimmed_range(&l).end());
                    TextRange::new(start, end)
                });
            }
        }
        let ecj_string = self.cx.sources.options.ecj.active
            && !string_switch
            && self.syms().is_string(&cty)
            && !string_literals(e);
        if !string_switch && !int_switch && !(lfdb && same) && !ecj_string {
            if self.syms().ecj {
                self.ecj_incompatible_case(&cty, seltype, e.syntax());
                return;
            }
            let args = [self.display(&cty), self.display(seltype)];
            self.error(messages::CONSTANT_LABEL_NOT_COMPATIBLE, lat, &args);
            return;
        }
        if seen.iter().any(|known| known.same_value(&c)) {
            let at = match self.syms().ecj {
                true => self.span_of(e.syntax()),
                false => self.span_at(cpos, cnode),
            };
            self.error(messages::DUPLICATE_CASE_LABEL, at, &[]);
            if self.syms().ecj {
                return;
            }
        }
        seen.push(c.clone());
        let label_ty = if string_switch || ecj_string {
            self.syms().string_type()
        } else {
            match unboxed_sel {
                Some(PrimitiveType::Char) if self.syms().ecj => own_ty,
                Some(p) if self.syms().ecj => Type::Primitive(p),
                _ => own_ty,
            }
        };
        pats.push((CaseLabel::Const(c, label_ty), lpos));
    }

    fn duplicate_case(&mut self, constant: &ast::Expr, label: Span) {
        let at = match self.syms().ecj {
            true => self.span_of(constant.syntax()),
            false => label,
        };
        self.error(messages::DUPLICATE_CASE_LABEL, at, &[]);
    }

    #[allow(clippy::too_many_arguments)]
    fn enum_constant_label(
        &mut self,
        e: &ast::Expr,
        seltype: &Type,
        (class, name): (ClassId, Symbol),
        seen_enums: &mut Vec<(ClassId, Symbol)>,
        pats: &mut Vec<(CaseLabel, TextSize)>,
        lpos: TextSize,
        lat: Span,
    ) {
        if !self.enum_label_assignable(class, seltype, e) {
            return;
        }
        let mut label = (class, name);
        if self.cx.sources.options.ecj.active {
            self.ecj_check_parentheses(e);
            label.1 = Symbol::intern(&strip_parens(e).syntax().text().to_string());
        }
        if seen_enums.contains(&label) {
            self.duplicate_case(e, lat);
            if self.syms().ecj {
                return;
            }
        }
        seen_enums.push(label);
        pats.push((CaseLabel::Enum { class, name }, lpos));
    }

    fn enum_label_assignable(&mut self, class: ClassId, seltype: &Type, e: &ast::Expr) -> bool {
        let constant = Expr::new(ExprKind::Null, Type::class(class), start(e.syntax()));
        self.case_label_assignable(&constant, seltype, e.syntax())
    }

    fn case_label_assignable(&mut self, v: &Expr, seltype: &Type, node: &SyntaxNode) -> bool {
        let captured = self
            .types()
            .mt
            .map_or_else(|| seltype.clone(), |mt| mt.capture(seltype));
        if !self.cx.sources.options.ecj.active {
            return !self.assign_convert(v.clone(), &captured, node).is_error();
        }
        if self.conversion_error(v, &captured).is_none() {
            return true;
        }
        self.ecj_incompatible_case(&v.ty, &captured, node);
        false
    }

    fn ecj_incompatible_case(&mut self, found: &Type, selector: &Type, node: &SyntaxNode) {
        let at = self.span_of(node);
        let anchor = node
            .ancestors()
            .find(|n| matches!(n.kind(), SWITCH_STMT | SWITCH_EXPR))
            .and_then(|n| n.children().find(|c| c.kind() == PAREN_EXPR))
            .and_then(ast::ParenExpr::cast)
            .and_then(|p| p.expr())
            .map_or_else(|| pref(node), |e| start(e.syntax()));
        let selector = crate::ecj_spans::anchor_captures(&self.ecj_captured_type(selector), anchor);
        let args = [self.ecj_found_display(found, node), selector];
        self.error(crate::ecj_messages::INCOMPATIBLE_CASE_TYPE, at, &args);
    }

    pub(crate) fn ecj_enum_label(&self, e: &ast::Expr) -> ast::Expr {
        if self.cx.sources.options.ecj.active {
            strip_parens(e)
        } else {
            e.clone()
        }
    }

    pub(crate) fn ecj_check_parentheses(&mut self, e: &ast::Expr) {
        if self.cx.sources.options.ecj.active && matches!(e, ast::Expr::ParenExpr(_)) {
            let at = self.span_of(e.syntax());
            self.error(crate::ecj_messages::ENUM_CONSTANT_IN_PARENTHESES, at, &[]);
        }
    }

    fn ecj_not_enum_constant(&mut self, e: &ast::Expr, v: &Expr, seltype: &Type) -> bool {
        let Some(class) = self.enum_class_of(&v.ty) else {
            return false;
        };
        if v.constant.is_some() {
            return false;
        }
        if !self.enum_label_assignable(class, seltype, e) {
            return true;
        }
        let label = strip_parens(e);
        let named = matches!(label, ast::Expr::NameExpr(_));
        if named && self.enum_constant_of(v).is_some() {
            return false;
        }
        let field_of = |v: &Expr| match &v.kind {
            ExprKind::StaticField { field, .. } | ExprKind::Field { field, .. } => {
                Some((field.owner, field.name))
            }
            _ => None,
        };
        let mut at = self.span_of(e.syntax());
        let field = match &label {
            ast::Expr::NameExpr(_) => field_of(v),
            ast::Expr::FieldAccess(f) => match f.receiver() {
                Some(r) if matches!(r, ast::Expr::NameExpr(_)) => {
                    let mark = self.diags.len();
                    let receiver = self.value(&r);
                    self.diags.truncate(mark);
                    let field = field_of(&receiver);
                    if field.is_some() {
                        at = self.span_of(r.syntax());
                    }
                    field
                }
                _ => None,
            },
            _ => None,
        };
        match field {
            Some((owner, name)) => {
                let args = [self.display(&Type::class(owner)), name.to_string()];
                self.error(
                    crate::ecj_messages::ENUM_SWITCH_CANNOT_TARGET_FIELD,
                    at,
                    &args,
                );
            }
            None => self.error(messages::PATTERN_OR_ENUM_REQ, at, &[]),
        }
        true
    }

    pub(crate) fn ecj_unknown_enum_label(&mut self, e: &ast::Expr, enum_class: ClassId) -> bool {
        if !self.cx.sources.options.ecj.active {
            return false;
        }
        let token = match strip_parens(e) {
            ast::Expr::NameExpr(n) => n.name(),
            ast::Expr::FieldAccess(f) => {
                let mark = self.diags.len();
                let owner = f.receiver().map(|r| self.qualifier(&r, true, false));
                self.diags.truncate(mark);
                f.name()
                    .filter(|_| matches!(owner, Some(Resolved::Type(c)) if c == enum_class))
            }
            _ => None,
        };
        let Some(token) = token else {
            return false;
        };
        let name = ast::token_name(&token).to_string();
        let found = self.model().find_field(enum_class, &name).ok();
        let field = found.and_then(|f| f.found());
        let info = field.and_then(|f| self.model().field(f).map(|i| (i.flags, i.ty.clone())));
        let ty = info.as_ref().map(|(_, t)| t.clone());
        let non_static = info
            .as_ref()
            .is_some_and(|(flags, _)| !flags.contains(merapi_model::Flags::STATIC));
        let qualified = matches!(strip_parens(e), ast::Expr::FieldAccess(_));
        let at = match strip_parens(e) {
            ast::Expr::NameExpr(_) => self.span_of(e.syntax()),
            _ => Span::new(self.cx.file, token.text_range()),
        };
        if non_static && qualified {
            let owner = self.display(&Type::class(enum_class));
            let arg = format!("{owner}.{name}");
            let at = self.span_at(start(e.syntax()), e.syntax());
            self.error(messages::NON_STATIC_VAR, at, &[arg]);
            return true;
        }
        match field.map(|f| f.class) {
            Some(owner) if non_static && self.is_static => {
                let at = self.span_of(e.syntax());
                self.error(messages::NON_STATIC_VAR, at, std::slice::from_ref(&name));
                let args = [self.display(&Type::class(owner)), name];
                self.error(
                    crate::ecj_messages::ENUM_SWITCH_CANNOT_TARGET_FIELD,
                    at,
                    &args,
                );
            }
            Some(_) if ty.as_ref().is_some_and(|t| self.enum_class_of(t).is_none()) => {
                let ty = ty.unwrap_or(Type::Error);
                self.ecj_incompatible_case(&ty, &Type::class(enum_class), e.syntax());
            }
            Some(owner) => {
                let args = [self.display(&Type::class(owner)), name];
                self.error(
                    crate::ecj_messages::ENUM_SWITCH_CANNOT_TARGET_FIELD,
                    at,
                    &args,
                );
            }
            None => self.error(messages::CANT_RESOLVE_VAR_NO_LOCATION, at, &[name]),
        }
        true
    }

    fn record_label_receiver(&mut self, v: &Expr) {
        if let ExprKind::Seq { first, .. } = &v.kind {
            self.case_label_exprs.push(Expr::clone(first));
        }
    }

    fn enum_constant_of(&self, v: &Expr) -> Option<(ClassId, Symbol)> {
        let field = match &v.kind {
            ExprKind::StaticField { field, .. } => field,
            ExprKind::Seq { then, .. } => return self.enum_constant_of(then),
            _ => return None,
        };
        let class = self.enum_class_of(&Type::class(field.owner))?;
        if class != field.owner {
            let body = self.model().complete(field.owner).ok()?;
            if body.fields.iter().any(|f| f.name == field.name) {
                return None;
            }
        }
        self.enum_constant_names(class)
            .contains(&field.name)
            .then_some((class, field.name))
    }

    fn qualified_enum_constant(&mut self, e: &ast::Expr) -> Option<(ClassId, Symbol)> {
        let ast::Expr::FieldAccess(f) = strip_parens(e) else {
            return None;
        };
        let r = f.receiver()?;
        let mark = self.diags.len();
        let found_mark = crate::find::mark();
        let q = self.qualifier(&r, true, false);
        self.diags.truncate(mark);
        crate::find::truncate(found_mark);
        let Resolved::Type(c) = q else {
            return None;
        };
        let name = Symbol::intern(&ast::token_name(&f.name()?));
        let info = self.model().complete(c).ok()?;
        if !info.flags.contains(merapi_model::Flags::ENUM) {
            return None;
        }
        self.enum_constant_names(c)
            .contains(&name)
            .then_some((c, name))
    }

    pub(crate) fn other_enum_label(
        &mut self,
        e: &ast::Expr,
        enum_class: ClassId,
    ) -> Option<(ClassId, Symbol)> {
        let at = self.span_of(e.syntax());
        let seltype = Type::class(enum_class);
        if let Some((class, name)) = self.qualified_enum_constant(e) {
            self.enum_label_assignable(class, &seltype, e);
            return Some((class, name));
        }
        if self.selected_label_fails(e, &seltype) {
            return None;
        }
        if self.is_type_name(e) {
            self.error(messages::ENUM_LABEL_MUST_BE_ENUM_CONSTANT, at, &[]);
            return None;
        }
        let v = self.value(e);
        if v.is_error() {
            return None;
        }
        if self.cx.sources.options.ecj.active && self.ecj_not_enum_constant(e, &v, &seltype) {
            return None;
        }
        let assignable = self.case_label_assignable(&v, &seltype, e.syntax());
        if let Some(constant) = self.enum_constant_of(&v) {
            self.record_label_receiver(&v);
            return Some(constant);
        }
        if !assignable {
            return None;
        }
        self.error(messages::ENUM_LABEL_MUST_BE_ENUM_CONSTANT, at, &[]);
        None
    }

    fn selected_label_fails(&mut self, e: &ast::Expr, seltype: &Type) -> bool {
        if self.syms().ecj || !matches!(e, ast::Expr::FieldAccess(_)) {
            return false;
        }
        let mark = self.diags.len();
        let found_mark = crate::find::mark();
        let resolved = self.qualifier(e, true, false);
        match resolved {
            Resolved::Error if self.diags.len() > mark => true,
            Resolved::Type(class) => {
                let label = Expr::new(ExprKind::Null, Type::class(class), pref(e.syntax()));
                !self.case_label_assignable(&label, seltype, e.syntax())
            }
            _ => {
                self.diags.truncate(mark);
                crate::find::truncate(found_mark);
                false
            }
        }
    }

    fn is_type_name(&mut self, e: &ast::Expr) -> bool {
        let mark = self.diags.len();
        let found_mark = crate::find::mark();
        let r = self.qualifier(e, true, false);
        self.diags.truncate(mark);
        crate::find::truncate(found_mark);
        matches!(r, Resolved::Type(_) | Resolved::TypeVar(_))
    }

    fn check_case_structure(
        &mut self,
        cases: &[Case],
        positions: &[Vec<TextSize>],
        nodes: &[SyntaxNode],
        _has_default: bool,
    ) {
        for (i, c) in cases.iter().enumerate() {
            let lp = &positions[i];
            let node = &nodes[i];
            let first_is_default_kw = c.is_default && c.pats.is_empty() && lp.len() == 1;
            if first_is_default_kw {
                continue;
            }
            let at = |a: &Self, k: usize| a.label_span(lp[k], node);
            let kinds: Vec<u8> = self.label_kinds(c, lp);
            if kinds.is_empty() {
                continue;
            }
            if self.syms().ecj {
                continue;
            }
            match kinds[0] {
                1 => {
                    if kinds.len() > 1 {
                        if kinds[1] == 3 {
                            if kinds.len() > 2 {
                                let a = at(self, 2);
                                self.error(messages::INVALID_CASE_LABEL_COMBINATION, a, &[]);
                            }
                        } else {
                            let a = at(self, 1);
                            self.error(messages::INVALID_CASE_LABEL_COMBINATION, a, &[]);
                        }
                    }
                }
                0 => {
                    for (k, kind) in kinds.iter().enumerate().skip(1) {
                        if *kind != 0 {
                            let a = at(self, k);
                            self.error(messages::INVALID_CASE_LABEL_COMBINATION, a, &[]);
                            break;
                        }
                    }
                }
                _ => {
                    if kinds.len() > 1 {
                        let all_underscore = c.pats.iter().all(|(l, _)| match l {
                            CaseLabel::Pattern(p) => !pattern_has_bindings(p),
                            _ => true,
                        });
                        if !all_underscore {
                            let a = at(self, 1);
                            self.error(messages::FLOWS_THROUGH_FROM_PATTERN, a, &[]);
                        }
                        for (k, kind) in kinds.iter().enumerate().skip(1) {
                            if *kind == 0 || *kind == 1 {
                                let a = at(self, k);
                                self.error(messages::INVALID_CASE_LABEL_COMBINATION, a, &[]);
                                break;
                            }
                        }
                    }
                }
            }
        }
        let group = cases.first().is_some_and(|c| !c.rule);
        if group && self.syms().ecj {
            self.ecj_pattern_fall_through(cases, nodes, positions);
        } else if group {
            let mut previous_completes = false;
            for (i, c) in cases.iter().enumerate() {
                let first_pattern = match c.pats.first() {
                    Some((CaseLabel::Pattern(p), _)) if !c.is_default || !c.pats.is_empty() => {
                        Some(p)
                    }
                    _ => None,
                };
                let binds = first_pattern.is_some_and(|p| {
                    pattern_has_bindings(p) || c.guard.is_some() && self.guard_has_bindings(c)
                });
                let lpos = positions[i].first().copied().unwrap_or(c.pos);
                if previous_completes && !c.stmts.is_empty() && first_pattern.is_some() && binds {
                    let at = self.span_at(lpos, &nodes[i]);
                    self.error(messages::FLOWS_THROUGH_TO_PATTERN, at, &[]);
                } else if c.stmts.is_empty()
                    && first_pattern.is_some()
                    && binds
                    && cases[i + 1..].iter().any(|n| !n.stmts.is_empty())
                {
                    let at = self.span_at(lpos, &nodes[i]);
                    self.error(messages::FLOWS_THROUGH_FROM_PATTERN, at, &[]);
                }
                previous_completes = c.completes;
            }
        }
    }

    fn ecj_named_patterns(&mut self, bindings: &[LocalId]) {
        for id in bindings {
            let local = &self.locals[id.index()];
            let range = self.name_range(local.pos, local.name.as_str());
            let at = Span::new(self.cx.file, range);
            self.error(crate::ecj_messages::NAMED_PATTERN_VARIABLES, at, &[]);
        }
    }

    fn ecj_mixed_labels(&mut self, label: &ast::SwitchLabel) {
        let kind = |l: &ast::CaseLabel| match l {
            ast::CaseLabel::CasePattern(_) => 2,
            ast::CaseLabel::DefaultLabel(_) => 3,
            ast::CaseLabel::CaseConstant(c) => {
                u8::from(c.expr().is_some_and(|e| is_null_literal(&e)))
            }
        };
        let labels: Vec<ast::CaseLabel> = label.labels().collect();
        let mut nulls = 0;
        for (k, l) in labels.iter().enumerate() {
            nulls += usize::from(kind(l) == 1);
            if k == 0 {
                continue;
            }
            let range = crate::unused::trimmed_range(l.syntax());
            if (kind(l) == 2) != (kind(&labels[k - 1]) == 2) {
                let guard = label.guard().filter(|_| k + 1 == labels.len());
                let end = guard.map_or(range.end(), |g| {
                    crate::unused::trimmed_range(g.syntax()).end()
                });
                let at = Span::new(self.cx.file, TextRange::new(range.start(), end));
                self.error(messages::INVALID_CASE_LABEL_COMBINATION, at, &[]);
            }
            if nulls == 1 && matches!(kind(l), 0 | 1) {
                let at = Span::new(self.cx.file, range);
                self.error(crate::ecj_messages::NULL_CASE_ONLY_OR_FIRST, at, &[]);
            }
        }
    }

    fn ecj_pattern_fall_through(
        &mut self,
        cases: &[Case],
        nodes: &[SyntaxNode],
        positions: &[Vec<TextSize>],
    ) {
        let binds: Vec<bool> = cases
            .iter()
            .map(|c| {
                c.pats
                    .iter()
                    .any(|(l, _)| matches!(l, CaseLabel::Pattern(p) if pattern_has_bindings(p)))
                    || c.guard.is_some() && self.guard_has_bindings(c)
            })
            .collect();
        let mut labels = cases.iter().flat_map(|c| &c.pats);
        let patterns = labels.any(|(l, _)| matches!(l, CaseLabel::Pattern(_)));
        for i in 1..cases.len() {
            let at = |k: usize| positions[k].first().copied().unwrap_or(cases[k].pos);
            let previous = &cases[i - 1];
            if previous.stmts.is_empty() && binds[i - 1] {
                let start = at(i - 1);
                let label = nodes[i - 1].descendants().find(|n| {
                    n.kind() == merapi_syntax::SyntaxKind::SWITCH_LABEL
                        && n.text_range().contains(start)
                });
                let at = match label {
                    Some(n) => Span::new(self.cx.file, crate::unused::trimmed_range(&n)),
                    None => self.span_at(start, &nodes[i - 1]),
                };
                self.error(messages::FLOWS_THROUGH_FROM_PATTERN, at, &[]);
            }
            let falls = match previous.stmts.is_empty() {
                true => patterns,
                false => previous.completes,
            };
            if falls && binds[i] {
                let at = self.span_at(at(i), &nodes[i]);
                self.error(messages::FLOWS_THROUGH_TO_PATTERN, at, &[]);
            }
        }
    }

    fn guard_has_bindings(&self, c: &Case) -> bool {
        fn expr(e: &Expr) -> bool {
            if let ExprKind::PatternTest { pattern, .. } = &e.kind
                && pattern_has_bindings(pattern)
            {
                return true;
            }
            let mut found = false;
            e.for_each_child(&mut |x| found |= expr(x));
            found
        }
        c.guard.as_ref().is_some_and(expr)
    }

    fn label_span(&self, pos: TextSize, node: &SyntaxNode) -> merapi_span::Span {
        let label = self
            .syms()
            .ecj
            .then(|| node.token_at_offset(pos).right_biased())
            .flatten()
            .and_then(|t| {
                t.parent_ancestors()
                    .find(|n| matches!(n.kind(), CASE_CONSTANT | CASE_PATTERN | DEFAULT_LABEL))
            });
        match label {
            Some(l) => self.span_of(&l),
            None => self.span_at(pos, node),
        }
    }

    fn label_kinds(&self, c: &Case, lp: &[TextSize]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut pi = 0;
        for &p in lp {
            match c.pats.get(pi) {
                Some((l, lpos)) if *lpos == p => {
                    out.push(match l {
                        CaseLabel::Null => 1,
                        CaseLabel::Pattern(_) => 2,
                        _ => 0,
                    });
                    pi += 1;
                }
                _ => {
                    if c.is_default {
                        out.push(3);
                    } else {
                        out.push(0);
                    }
                }
            }
        }
        out
    }

    fn check_dominance(
        &mut self,
        cases: &[Case],
        positions: &[Vec<TextSize>],
        nodes: &[SyntaxNode],
        cases_ast: &[ast::SwitchCase],
        unconditional: Option<(usize, usize)>,
    ) {
        let options = &self.cx.sources.options;
        let ecj = options.ecj.active;
        let exact_constants = !ecj && !self.primitive_patterns_removed();
        let exact_values = exact_constants && options.javac >= EXACT_CONSTANTS_SINCE;
        let ecj_values = options.ecj.active && self.cx.preview;
        let closed = unconditional.filter(|_| exact_values && self.cx.preview || ecj_values);
        let rejected = match options.ecj.active {
            true => self.ecj_rejected_patterns(cases_ast),
            false => Vec::new(),
        };
        let mut prior: Vec<(usize, usize)> = Vec::new();
        let mut seen_default = false;
        let mut seen_default_label = false;
        let mut warned = false;
        for (ci, c) in cases.iter().enumerate() {
            let lp = &positions[ci];
            let kinds = self.label_kinds(c, lp);
            let mut pi = 0;
            for (k, kind) in kinds.iter().enumerate() {
                let at = self.label_span(lp[k], &nodes[ci]);
                if *kind == 3 {
                    seen_default = true;
                    seen_default_label |= matches!(c.pats.first(), Some((CaseLabel::Null, _)));
                    continue;
                }
                let Some((label, _)) = c.pats.get(pi) else {
                    continue;
                };
                let cur = pi;
                pi += 1;
                if matches!(label, CaseLabel::Null) {
                    if seen_default {
                        self.error(messages::PATTERN_DOMINATED, at, &[]);
                    }
                    continue;
                }
                if matches!(label, CaseLabel::Pattern(p) if rejected.contains(&p.pos)) {
                    continue;
                }
                let is_pattern = matches!(label, CaseLabel::Pattern(_));
                let default_dominates = if self.cx.sources.options.ecj.active {
                    is_pattern
                } else {
                    !warned && (is_pattern || seen_default_label)
                };
                let unresolved = ecj && matches!(self.label_type(label), Type::Error);
                if seen_default && default_dominates && !unresolved {
                    self.error(messages::PATTERN_DOMINATED, at, &[]);
                    warned = true;
                }
                let current_ty = self.label_type(label);
                for &(tc, tl) in prior.iter().rev() {
                    let test_case = &cases[tc];
                    let test_label = &test_case.pats[tl].0;
                    if is_pattern && ecj && unconditional == Some((tc, tl)) {
                        self.error(messages::PATTERN_DOMINATED, at, &[]);
                        break;
                    }
                    if closed == Some((tc, tl)) {
                        self.error(messages::PATTERN_DOMINATED, at, &[]);
                        continue;
                    }
                    let test_ty = self.label_type(test_label);
                    if matches!(current_ty, Type::Error) || matches!(test_ty, Type::Error) {
                        continue;
                    }
                    let unguarded = test_case
                        .guard
                        .as_ref()
                        .is_none_or(|g| g.constant.as_ref().and_then(Const::as_bool) == Some(true));
                    let dominated = match (label, test_label) {
                        (CaseLabel::Pattern(cp), CaseLabel::Pattern(tp)) => {
                            (tc == ci || unguarded) && self.pattern_dominated(tp, cp)
                        }
                        (CaseLabel::Pattern(_), _) => false,
                        (label, CaseLabel::Pattern(_)) if exact_constants => {
                            let value = match label {
                                CaseLabel::Const(value, _) if exact_values => Some(value),
                                _ => None,
                            };
                            unguarded
                                && (self.unconditionally_exact(&current_ty, &test_ty)
                                    || value.is_some_and(|value| {
                                        exact_value(value, &current_ty, &test_ty)
                                    }))
                        }
                        (_, CaseLabel::Pattern(_)) => {
                            let boxed = match &current_ty {
                                Type::Primitive(p) => self.syms().boxed(*p),
                                t => t.clone(),
                            };
                            let covered = |value: &Const| {
                                test_ty.is_primitive() && exact_value(value, &current_ty, &test_ty)
                            };
                            let constant = match label {
                                CaseLabel::Const(value, _) if ecj_values => Some(value),
                                _ => None,
                            };
                            unguarded
                                && (self.types().is_subtype(&boxed, &test_ty)
                                    || constant.is_some_and(covered))
                        }
                        _ => false,
                    };
                    if dominated {
                        self.error(messages::PATTERN_DOMINATED, at, &[]);
                        if self.syms().ecj {
                            break;
                        }
                    }
                }
                prior.push((ci, cur));
            }
        }
    }

    fn walk_pattern_types(&mut self, cases: &[Case], selector: Option<Span>, node: &SyntaxNode) {
        let labels = cases
            .iter()
            .flat_map(|c| c.pats.iter().map(move |(l, _)| (c, l)));
        let patterns = labels.filter(|(_, l)| matches!(l, CaseLabel::Pattern(_)));
        let types: Vec<(Type, bool)> = patterns
            .map(|(c, l)| (self.label_type(l), c.guard.is_some()))
            .collect();
        if !types.iter().any(|(t, _)| self.incomplete(t)) {
            return;
        }
        for (i, (t, guarded)) in types.iter().enumerate() {
            let mut prior = types[..i].iter().map(|(s, _)| s);
            let walked = prior.find_map(|s| self.walks_missing(t, s));
            let missing = t.class_id().filter(|_| selector.is_some() && !guarded);
            let missing = missing.and_then(|c| self.missing_direct_supertype(c));
            let at = match walked {
                Some(_) => Some(self.span_at(start(node), node)),
                None => selector,
            };
            if let (Some(class), Some(at)) = (walked.or(missing), at) {
                self.push_missing(class, at, self.diags.len());
                return;
            }
        }
    }

    fn missing_direct_supertype(&self, class: ClassId) -> Option<ClassId> {
        self.members_missing(class)?;
        let info = self.model().complete(class).ok()?;
        let mut direct = info.supertype_ids();
        direct.find(|&c| crate::enter::is_unresolved_class(self.model(), c))
    }

    fn label_type(&self, l: &CaseLabel) -> Type {
        match l {
            CaseLabel::Pattern(p) => self.types().erasure(&p.ty),
            CaseLabel::Const(_, t) => t.clone(),
            CaseLabel::Enum { class, .. } => Type::class(*class),
            CaseLabel::Null => Type::Null,
        }
    }

    fn pattern_dominated(&self, existing: &Pattern, current: &Pattern) -> bool {
        if self.syms().ecj
            && (matches!(existing.ty, Type::Error) || matches!(current.ty, Type::Error))
        {
            return false;
        }
        let et = self.types().erasure(&existing.ty);
        let ct = self.types().erasure(&current.ty);
        if !self.syms().ecj
            && self.cx.sources.options.javac < crate::patterns::PRIMITIVE_PATTERNS_SINCE
            && (et.is_primitive() || ct.is_primitive())
        {
            return et == ct && matches!(current.kind, PatternKind::Binding(_) | PatternKind::Any);
        }
        let primitive_exact = matches!(
            (&existing.ty, &current.ty),
            (Type::Primitive(_), Type::Primitive(_))
        ) && self.types().is_unconditionally_exact(&ct, &et);
        if !primitive_exact && !self.unconditionally_exact(&ct, &et) {
            return false;
        }
        match (&current.kind, &existing.kind) {
            (PatternKind::Binding(_) | PatternKind::Any, e) => {
                matches!(e, PatternKind::Binding(_) | PatternKind::Any)
            }
            (PatternKind::Record { .. }, PatternKind::Binding(_) | PatternKind::Any) => true,
            (
                PatternKind::Record { components: cc, .. },
                PatternKind::Record { components: ec, .. },
            ) => {
                cc.len() == ec.len()
                    && cc
                        .iter()
                        .zip(ec.iter())
                        .all(|(c, e)| self.pattern_dominated(&e.pattern, &c.pattern))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn case_constant(
        &mut self,
        e: &ast::Expr,
        kind: SwitchKind,
        seltype: &Type,
        label_ty: &Type,
        seen: &mut Vec<Const>,
        case_pos: TextSize,
        case_node: &SyntaxNode,
    ) -> Option<Const> {
        let mark = self.diags.len();
        let v = self.value(e);
        if v.is_error() && !self.syms().ecj && matches!(e, ast::Expr::FieldAccess(_)) {
            let found = self.diags.split_off(mark);
            if !self.selected_label_fails(e, seltype) {
                self.diags.extend(found);
            }
            return None;
        }
        if let crate::ir::ExprKind::Local(id) = v.kind {
            self.case_label_uses.push((id, v.pos));
        } else if crate::lower::may_prune_in(&v, self.cx.class, None, false) {
            self.case_label_refs.push(v.clone());
            self.cx.label_refs.borrow_mut().push(v.clone());
        }
        if v.is_error() || matches!(label_ty, Type::Error) {
            return None;
        }
        if self.cx.sources.options.ecj.active
            && !self.case_label_assignable(&v, seltype, e.syntax())
        {
            return None;
        }
        let at = self.span_of(e.syntax());
        if kind == SwitchKind::Int
            && !seltype.is_primitive()
            && self
                .assign_convert(v.clone(), seltype, e.syntax())
                .is_error()
        {
            return None;
        }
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
            self.duplicate_case(e, label_at);
            return None;
        }
        seen.push(c.clone());
        Some(c)
    }
}

fn beside_pattern(node: &SyntaxNode) -> bool {
    [node.prev_sibling(), node.next_sibling()]
        .into_iter()
        .flatten()
        .any(|n| n.kind() == CASE_PATTERN)
}

fn is_record_pattern(pattern: &Pattern) -> bool {
    matches!(pattern.kind, PatternKind::Record { .. })
}

const EXACT_CONSTANTS_SINCE: u32 = 26;

fn both_booleans(seen: &[Const]) -> bool {
    [0, 1]
        .iter()
        .all(|value| seen.iter().any(|known| known.as_int() == Some(*value)))
}

fn exact_value(value: &Const, from: &Type, to: &Type) -> bool {
    use PrimitiveType::*;
    let (Type::Primitive(from), Type::Primitive(to)) = (from, to) else {
        return false;
    };
    if matches!(from, Boolean) || matches!(to, Boolean) {
        return from != to && matches!(from, Boolean);
    }
    let integer = match value {
        Const::Int(v) => i128::from(*v),
        Const::Long(v) => i128::from(*v),
        Const::Float(v) => match exact_integer(f64::from(*v)) {
            Some(v) => v,
            None => return matches!(to, Double | Float),
        },
        Const::Double(v) => match (exact_integer(*v), to) {
            (_, Double) => return true,
            (_, Float) => return f64::from(*v as f32).to_bits() == v.to_bits() || v.is_nan(),
            (Some(v), _) => v,
            (None, _) => return false,
        },
        Const::String(_) => return false,
    };
    match to {
        Byte => i8::try_from(integer).is_ok(),
        Short => i16::try_from(integer).is_ok(),
        Char => u16::try_from(integer).is_ok(),
        Int => i32::try_from(integer).is_ok(),
        Long => i64::try_from(integer).is_ok(),
        Float => (integer as f32) as i128 == integer,
        Double => (integer as f64) as i128 == integer,
        Boolean => false,
    }
}

fn exact_integer(value: f64) -> Option<i128> {
    let negative_zero = value == 0.0 && value.is_sign_negative();
    (value.is_finite() && value.fract() == 0.0 && value.abs() < 1e30 && !negative_zero)
        .then_some(value as i128)
}

fn simple_pattern(pattern: &str) -> String {
    let mut out = String::new();
    let mut word = 0;
    for c in pattern.chars() {
        match c {
            '.' => out.truncate(word),
            ',' => {
                out.push_str(", ");
                word = out.len();
            }
            _ => {
                out.push(c);
                if !c.is_alphanumeric() && c != '_' && c != '$' {
                    word = out.len();
                }
            }
        }
    }
    out
}
