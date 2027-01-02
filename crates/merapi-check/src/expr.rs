use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use merapi_model::{
    CapturedType, ClassId, ClassType, FieldLookup, Flags, MethodId, PrimitiveType, Type, TypeVarId,
    Wildcard,
};
use merapi_span::{Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::{self, *};
use merapi_syntax::ast::{self, AstNode, LiteralValue};
use merapi_syntax::{SyntaxNode, SyntaxToken};

use crate::attr::{Attr, pref, start, token_of};
use crate::constfold;
use crate::ecj_deprecation::flagged;
use crate::generics::TypeOps;
use crate::ir::*;
use crate::messages;
use crate::resolve::{Resolved, Selection};
use crate::types::{binary_promote, fits, is_integral, is_numeric, unary_promote};

fn ecj_expr_null(e: &Expr) -> bool {
    if e.is_error() {
        return true;
    }
    match &e.kind {
        ExprKind::Field { receiver, .. }
        | ExprKind::ArrayLength(receiver)
        | ExprKind::NullCheck(receiver)
        | ExprKind::SelectorCheck(receiver)
        | ExprKind::Guarded(receiver) => ecj_expr_null(receiver),
        ExprKind::ArrayElement { array, .. } => ecj_expr_null(array),
        ExprKind::Invoke { receiver, args, .. } => {
            receiver.as_ref().is_some_and(|r| ecj_expr_null(r)) || args.iter().any(ecj_expr_null)
        }
        ExprKind::New { .. } => false,
        ExprKind::Binary { lhs, rhs, .. }
        | ExprKind::RefCompare { lhs, rhs, .. }
        | ExprKind::CondAnd(lhs, rhs)
        | ExprKind::CondOr(lhs, rhs)
        | ExprKind::Seq {
            first: lhs,
            then: rhs,
        } => ecj_expr_null(lhs) || ecj_expr_null(rhs),
        ExprKind::Conditional {
            cond,
            then,
            otherwise,
            ..
        } => ecj_expr_null(cond) || ecj_expr_null(then) || ecj_expr_null(otherwise),
        ExprKind::InstanceOf { expr, .. } | ExprKind::PatternTest { expr, .. } => {
            ecj_expr_null(expr)
        }
        ExprKind::Assign { target, value } | ExprKind::CompoundAssign { target, value, .. } => {
            ecj_expr_null(target) || ecj_expr_null(value)
        }
        ExprKind::StringConcat(list) => list.iter().any(ecj_expr_null),
        ExprKind::Bootstrap(call) => call.args.iter().any(ecj_expr_null),
        ExprKind::Indy(i) => i.args.iter().any(ecj_expr_null),
        ExprKind::MethodRef(m) => m.receiver.as_ref().is_some_and(|r| ecj_expr_null(r)),
        ExprKind::Switch(sw) => ecj_switch_null(sw),
        ExprKind::Let { stmts, expr } => stmts.iter().any(ecj_stmt_null) || ecj_expr_null(expr),
        ExprKind::Const
        | ExprKind::Null
        | ExprKind::Local(_)
        | ExprKind::This
        | ExprKind::StaticField { .. }
        | ExprKind::ClassLit(_)
        | ExprKind::AssertionsDisabled
        | ExprKind::OuterThis { .. }
        | ExprKind::Captured { .. }
        | ExprKind::Unary { .. }
        | ExprKind::Not(_)
        | ExprKind::CheckCast(_)
        | ExprKind::Convert { .. }
        | ExprKind::Box { .. }
        | ExprKind::Unbox { .. }
        | ExprKind::IncDec { .. }
        | ExprKind::Lambda(_)
        | ExprKind::NewArray { .. }
        | ExprKind::ArrayLiteral { .. } => false,
        ExprKind::Error => !matches!(e.ty, Type::Class(_) | Type::Array(_)),
    }
}

fn ecj_switch_null(sw: &SwitchStmt) -> bool {
    ecj_expr_null(&sw.selector)
        || sw.cases.iter().any(|c| {
            c.guard.as_ref().is_some_and(ecj_expr_null) || c.stmts.iter().any(ecj_stmt_null)
        })
}

fn ecj_stmt_null(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield { value: e, .. } => {
            ecj_expr_null(e)
        }
        StmtKind::Local { init, .. } => init.as_ref().is_some_and(ecj_expr_null),
        StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => {
            b.stmts.iter().any(ecj_stmt_null)
        }
        StmtKind::If {
            cond,
            then,
            otherwise,
        } => {
            ecj_expr_null(cond)
                || ecj_stmt_null(then)
                || otherwise.as_ref().is_some_and(|o| ecj_stmt_null(o))
        }
        StmtKind::While { cond, body, .. } => ecj_expr_null(cond) || ecj_stmt_null(body),
        StmtKind::DoWhile { body, cond, .. } => ecj_stmt_null(body) || ecj_expr_null(cond),
        StmtKind::For {
            init,
            cond,
            update,
            body,
            ..
        } => {
            init.iter().any(ecj_stmt_null)
                || cond.as_ref().is_some_and(ecj_expr_null)
                || update.iter().any(ecj_stmt_null)
                || ecj_stmt_null(body)
        }
        StmtKind::ForEachArray { array, body, .. } => ecj_expr_null(array) || ecj_stmt_null(body),
        StmtKind::Labeled { body, .. } => ecj_stmt_null(body),
        StmtKind::Return(e) => e.as_ref().is_some_and(ecj_expr_null),
        StmtKind::Try(t) => {
            t.resources.iter().any(|r| ecj_expr_null(&r.init))
                || t.body.stmts.iter().any(ecj_stmt_null)
                || t.catches
                    .iter()
                    .any(|c| c.body.stmts.iter().any(ecj_stmt_null))
                || t.finalizer
                    .as_ref()
                    .is_some_and(|f| f.stmts.iter().any(ecj_stmt_null))
        }
        StmtKind::Switch(sw) => ecj_switch_null(sw),
        StmtKind::Synchronized { lock, body, .. } => {
            ecj_expr_null(lock) || body.stmts.iter().any(ecj_stmt_null)
        }
        StmtKind::Assert { cond, detail, .. } => {
            ecj_expr_null(cond) || detail.as_deref().is_some_and(ecj_expr_null)
        }
        StmtKind::Break(_)
        | StmtKind::Continue(_)
        | StmtKind::LocalClass { .. }
        | StmtKind::Empty => false,
    }
}

fn ecj_arg_type_error(t: &merapi_types::ArgType<'_>) -> bool {
    match t {
        merapi_types::ArgType::Standalone(ty) => matches!(ty, Type::Error),
        merapi_types::ArgType::Call(_) => false,
        merapi_types::ArgType::Deferred(d) => d.ecj_argument_error(),
    }
}

fn is_condition(e: &Expr) -> bool {
    e.ty == bool_ty()
        && matches!(
            e.kind,
            ExprKind::Not(_)
                | ExprKind::CondAnd(..)
                | ExprKind::CondOr(..)
                | ExprKind::Binary { .. }
                | ExprKind::RefCompare { .. }
                | ExprKind::Conditional { .. }
                | ExprKind::Switch(_)
        )
}

impl Attr<'_, '_> {
    pub(crate) fn ecj_new_type(&self, n: &ast::NewExpr) -> Option<Type> {
        let ct = n.ty()?;
        let mut ignored = Vec::new();
        let ty = self
            .scope
            .resolve_type(&ast::Type::ClassType(ct), &mut ignored);
        if matches!(ty, Type::Error) {
            None
        } else {
            Some(ty)
        }
    }

    pub(crate) fn ecj_arg_pseudo_type(
        &self,
        node: &ast::Expr,
        expr: &Expr,
        ty: &merapi_types::ArgType<'_>,
        poly: bool,
    ) -> Type {
        if self.ecj_arg_error(node, expr, ty, poly) {
            return Type::Null;
        }
        let node = crate::lambda::strip_parens(node);
        if let ast::Expr::NewExpr(n) = &node
            && expr.is_error()
            && let Some(t) = self.ecj_new_type(n)
        {
            return t;
        }
        if poly {
            let mt = self.types().mt;
            let resolved = match ty {
                merapi_types::ArgType::Standalone(t) => Some(t.clone()),
                merapi_types::ArgType::Call(p) => mt.map(|mt| p.return_type(mt)),
                merapi_types::ArgType::Deferred(d) => mt.and_then(|mt| d.ecj_resolved_type(mt)),
            };
            return resolved.unwrap_or_else(|| expr.ty.clone());
        }
        expr.ty.clone()
    }

    pub(crate) fn ecj_arg_error(
        &self,
        node: &ast::Expr,
        expr: &Expr,
        ty: &merapi_types::ArgType<'_>,
        poly: bool,
    ) -> bool {
        if !self.cx.sources.options.ecj.active {
            return false;
        }
        if poly {
            match ty {
                merapi_types::ArgType::Call(_) => self.ecj_arg_null(node, expr),
                merapi_types::ArgType::Standalone(_) | merapi_types::ArgType::Deferred(_) => {
                    ecj_arg_type_error(ty)
                }
            }
        } else {
            self.ecj_arg_null(node, expr)
        }
    }

    fn ecj_arg_null(&self, node: &ast::Expr, expr: &Expr) -> bool {
        let node = crate::lambda::strip_parens(node);
        if let ast::Expr::NewExpr(n) = &node {
            return expr.is_error() && self.ecj_new_type(n).is_none();
        }
        let composite = matches!(
            node,
            ast::Expr::MethodCall(_)
                | ast::Expr::FieldAccess(_)
                | ast::Expr::BinaryExpr(_)
                | ast::Expr::ConditionalExpr(_)
                | ast::Expr::AssignExpr(_)
                | ast::Expr::NewExpr(_)
                | ast::Expr::InstanceofExpr(_)
                | ast::Expr::SwitchExpr(_)
                | ast::Expr::MethodRef(_)
                | ast::Expr::ArrayAccess(_)
                | ast::Expr::PrefixExpr(_)
                | ast::Expr::PostfixExpr(_)
        );
        if composite {
            ecj_expr_null(expr)
        } else {
            matches!(node, ast::Expr::NameExpr(_)) && expr.is_error()
        }
    }
}

pub(crate) fn ecj_instanceof_range(node: &SyntaxNode) -> TextRange {
    let mut outer = node.clone();
    while let Some(parent) = outer.parent().filter(|p| p.kind() == PAREN_EXPR) {
        if parent.parent().is_some_and(|p| {
            matches!(
                p.kind(),
                IF_STMT
                    | WHILE_STMT
                    | DO_STMT
                    | FOR_STMT
                    | SWITCH_STMT
                    | SWITCH_EXPR
                    | SYNCHRONIZED_STMT
            )
        }) {
            break;
        }
        outer = parent;
    }
    let range = crate::unused::trimmed_range(&outer);
    let tested = node.children().filter_map(ast::Type::cast).last();
    match tested.filter(|_| outer == *node) {
        Some(ast::Type::ClassType(t)) if t.type_arguments().is_some() => {
            let args = t.type_arguments().map(|a| a.syntax().text_range());
            let end = args.map_or(range.end(), |a| a.start());
            let name = t.name().map(|n| n.text_range().end());
            TextRange::new(range.start(), name.unwrap_or(end))
        }
        _ => range,
    }
}

fn bool_ty() -> Type {
    Type::Primitive(PrimitiveType::Boolean)
}

fn int_ty() -> Type {
    Type::Primitive(PrimitiveType::Int)
}

fn ast_last_ident(ty: &ast::Type) -> Option<String> {
    ty.syntax()
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == IDENT)
        .last()
        .map(|t| t.text().to_string())
}

fn ecj_same_shape(a: &Type, b: &Type) -> bool {
    match (a, b) {
        (
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_),
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_),
        ) => true,
        (Type::Class(x), Type::Class(y)) => {
            x.class == y.class
                && x.args.len() == y.args.len()
                && x.args
                    .iter()
                    .zip(y.args.iter())
                    .all(|(p, q)| ecj_same_shape(p, q))
        }
        (Type::Array(x), Type::Array(y)) => ecj_same_shape(x, y),
        (Type::Wildcard(x), Type::Wildcard(y)) => match (&**x, &**y) {
            (Wildcard::Unbounded, Wildcard::Unbounded) => true,
            (Wildcard::Extends(p), Wildcard::Extends(q))
            | (Wildcard::Super(p), Wildcard::Super(q)) => ecj_same_shape(p, q),
            _ => false,
        },
        _ => a == b,
    }
}

fn binary_op(kind: SyntaxKind) -> Option<BinaryOp> {
    Some(match kind {
        PLUS | PLUSEQ => BinaryOp::Add,
        MINUS | MINUSEQ => BinaryOp::Sub,
        STAR | STAREQ => BinaryOp::Mul,
        SLASH | SLASHEQ => BinaryOp::Div,
        PERCENT | PERCENTEQ => BinaryOp::Rem,
        SHL | SHLEQ => BinaryOp::Shl,
        SHR | SHREQ => BinaryOp::Shr,
        USHR | USHREQ => BinaryOp::Ushr,
        AMP | AMPEQ => BinaryOp::And,
        PIPE | PIPEEQ => BinaryOp::Or,
        CARET | CARETEQ => BinaryOp::Xor,
        EQ2 => BinaryOp::Eq,
        NEQ => BinaryOp::Ne,
        LT => BinaryOp::Lt,
        LTEQ => BinaryOp::Le,
        GT => BinaryOp::Gt,
        GTEQ => BinaryOp::Ge,
        _ => return None,
    })
}

pub(crate) enum QualifiedSuper {
    Class(ClassId, Type),
    Interface(ClassId, Type),
}

pub(crate) const CAPTURE_ORD: char = '\u{2}';

struct EcjDeclAsts {
    ret: Option<ast::Type>,
    params: Vec<Option<ast::Type>>,
    param_dims: Vec<usize>,
    param_varargs: Vec<bool>,
    thrown: Vec<Option<ast::Type>>,
    bounds: std::collections::HashMap<String, Vec<ast::Type>>,
    scope_index: Option<usize>,
}

impl EcjDeclAsts {
    fn empty() -> Self {
        EcjDeclAsts {
            ret: None,
            params: Vec::new(),
            param_dims: Vec::new(),
            param_varargs: Vec::new(),
            thrown: Vec::new(),
            bounds: std::collections::HashMap::new(),
            scope_index: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MissingKind {
    Method,
    Allocation,
    ExplicitCtor,
}

const ERASE_POLY_SIG_RETURN_TYPE: u32 = 24;
pub(crate) const INTERFACE_OBJECT_METHODS_SINCE: u32 = 18;

impl<'a, 'c> Attr<'a, 'c> {
    pub fn value(&mut self, e: &ast::Expr) -> Expr {
        let v = self.expr(e);
        if matches!(v.ty, Type::Void) {
            if self.syms().ecj {
                return match self.ecj_misused_void(e) {
                    true => Expr::error(v.pos),
                    false => v,
                };
            }
            self.misused_void(e);
            return Expr::error(v.pos);
        }
        v
    }

    #[cold]
    #[inline(never)]
    fn ecj_misused_void(&mut self, e: &ast::Expr) -> bool {
        let span = |node: &SyntaxNode| Span::new(self.cx.file, crate::unused::trimmed_range(node));
        let own = span(e.syntax());
        let mut child = e.syntax().clone();
        let mut parent = child.parent();
        while let Some(p) = parent.as_ref().filter(|p| p.kind() == PAREN_EXPR) {
            child = p.clone();
            parent = child.parent();
        }
        let void = self.display(&Type::Void);
        let Some(parent) = parent else {
            self.error(messages::VOID_NOT_ALLOWED, own, &[]);
            return true;
        };
        let whole = span(&parent);
        let first = parent.children().next().as_ref() == Some(&child);
        let int = PrimitiveType::Int.keyword().to_string();
        let boolean = PrimitiveType::Boolean.keyword().to_string();
        match parent.kind() {
            ARG_LIST => return false,
            IF_STMT | WHILE_STMT | DO_STMT | FOR_STMT => {
                self.error(messages::INCOMPATIBLE_TYPES, own, &[void, boolean]);
            }
            ASSERT_STMT | CONDITIONAL_EXPR if first => {
                self.error(messages::INCOMPATIBLE_TYPES, own, &[void, boolean]);
            }
            ASSERT_STMT | SYNCHRONIZED_STMT | SWITCH_STMT | SWITCH_EXPR => {
                self.error(crate::ecj_messages::VOID_EXPRESSION, own, &[]);
            }
            ARRAY_ACCESS if !first => {
                self.error(messages::INCOMPATIBLE_TYPES, own, &[void, int]);
            }
            CAST_EXPR => {
                let ty = ast::CastExpr::cast(parent.clone()).and_then(|c| c.ty());
                let ty = ty.map(|t| self.scope.resolve_type(&t, &mut Vec::new()));
                if let Some(ty) = ty.filter(|t| !matches!(t, Type::Error)) {
                    let args = [void, self.display(&ty)];
                    self.error(messages::INCONVERTIBLE_CAST, whole, &args);
                }
            }
            THROW_STMT => self.error(messages::CANNOT_THROW_TYPE, own, &[void]),
            FOREACH_STMT => self.error(messages::FOREACH_NOT_APPLICABLE, own, &[]),
            RETURN_STMT => self.error(crate::ecj_messages::VOID_RESULT, whole, &[]),
            LAMBDA_EXPR => self.error(crate::ecj_messages::VOID_RESULT, own, &[]),
            _ => self.error(messages::VOID_NOT_ALLOWED, own, &[]),
        }
        true
    }

    #[cold]
    #[inline(never)]
    fn misused_void(&mut self, e: &ast::Expr) {
        let at = self.span_of(e.syntax());
        let outside = e.syntax().ancestors().skip(1);
        let mut parents = outside.skip_while(|n| n.kind() == PAREN_EXPR);
        let Some(parent) = parents.next().filter(|_| !self.syms().ecj) else {
            self.error(messages::VOID_NOT_ALLOWED, at, &[]);
            return;
        };
        let first = || {
            let child = parent.children().next();
            child.is_some_and(|c| c.text_range().contains_range(e.syntax().text_range()))
        };
        let void = self.display(&Type::Void);
        let expected = match parent.kind() {
            FIELD_ACCESS | METHOD_CALL => {
                let dot = token_of(&parent, |k| k == DOT).map(|t| t.text_range().start());
                let name = parent
                    .children_with_tokens()
                    .filter_map(|c| c.into_token())
                    .filter(|t| t.kind() == IDENT)
                    .last();
                if let (Some(dot), Some(name)) = (dot, name) {
                    let at = self.span_at(dot, &parent);
                    let name = ast::token_name(&name).to_string();
                    let shown = match parent.kind() {
                        METHOD_CALL => format!("{name}()"),
                        _ => name,
                    };
                    self.error(messages::CANT_DEREF, at, &[void, shown]);
                    return;
                }
                None
            }
            ARRAY_ACCESS if first() => {
                let at = self.span_at(pref(&parent), &parent);
                self.error(messages::ARRAY_REQUIRED, at, &[void]);
                return;
            }
            SYNCHRONIZED_STMT | INSTANCEOF_EXPR if first() => {
                let at = match parent.kind() {
                    SYNCHRONIZED_STMT => self.span_of(&parent),
                    _ => at,
                };
                self.error(merapi_syntax::messages::ILLEGAL_START_OF_TYPE, at, &[]);
                return;
            }
            CAST_EXPR => {
                let ty = ast::CastExpr::cast(parent.clone()).and_then(|c| c.ty());
                let ty = ty.map(|t| self.scope.resolve_type(&t, &mut Vec::new()));
                if let Some(ty) = ty.filter(|t| !matches!(t, Type::Error)) {
                    let args = [void, self.display(&ty)];
                    self.error(messages::INCOMPATIBLE_TYPES, at, &args);
                }
                return;
            }
            FOREACH_STMT => {
                let statement = self.span_of(&parent);
                self.error(messages::VOID_NOT_ALLOWED, statement, &[]);
                self.error(messages::FOREACH_NOT_APPLICABLE, at, &[void]);
                return;
            }
            VARIABLE_DECLARATOR => {
                let name = parent
                    .children_with_tokens()
                    .filter_map(|c| c.into_token())
                    .find(|t| t.kind() == IDENT);
                if let Some(name) = name {
                    let at = self.span_at(name.text_range().start(), &parent);
                    let name = ast::token_name(&name).to_string();
                    self.error(messages::CANT_INFER_VOID, at, &[name]);
                    return;
                }
                None
            }
            IF_STMT | WHILE_STMT | DO_STMT | FOR_STMT => Some("boolean"),
            ASSERT_STMT | CONDITIONAL_EXPR if first() => Some("boolean"),
            THROW_STMT => {
                let at = self.span_of(&parent);
                let throwable = self.display(&self.syms().throwable_type());
                self.error(messages::INCOMPATIBLE_TYPES, at, &[void, throwable]);
                return;
            }
            _ => None,
        };
        match expected {
            Some(expected) => {
                let args = [void, expected.to_string()];
                self.error(messages::INCOMPATIBLE_TYPES, at, &args);
            }
            None => self.error(messages::VOID_NOT_ALLOWED, at, &[]),
        }
    }

    pub fn expr(&mut self, e: &ast::Expr) -> Expr {
        let keeps = match e {
            ast::Expr::ParenExpr(_)
            | ast::Expr::InstanceofExpr(_)
            | ast::Expr::ConditionalExpr(_) => true,
            ast::Expr::PrefixExpr(p) => p.op() == Some(BANG),
            ast::Expr::BinaryExpr(b) => matches!(b.op(), Some(AMP2 | PIPE2)),
            _ => false,
        };
        let start = e.syntax().text_range().start();
        merapi_model::set_read_pos(self.cx.file, u32::from(start));
        let mut v = self.expr_inner(e);
        if !matches!(v.kind, ExprKind::Box { .. } | ExprKind::Unbox { .. }) {
            v.set_start(start);
        }
        if !keeps {
            self.bindings = Default::default();
        }
        if self.bad_class_use(&v, e.syntax()) {
            return Expr::error(v.pos);
        }
        v
    }

    pub(crate) fn bad_class_of(&self, t: &Type) -> Option<ClassId> {
        self.bad_class_read(t)
            .or_else(|| self.bad_tv_bound(t, &mut HashSet::new(), &mut HashSet::new()))
    }

    pub(crate) fn bad_class_direct(&self, t: &Type) -> Option<ClassId> {
        self.model().probe(|| self.bad_class_read(t))
    }

    fn bad_class_read(&self, t: &Type) -> Option<ClassId> {
        let mut t = t;
        while let Type::Array(e) = t {
            t = e;
        }
        let class = match t {
            Type::Class(c) => c.class,
            Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_) => {
                self.types().erasure(t).class_id()?
            }
            _ => return None,
        };
        crate::enter::is_bad_class_file(self.model(), class).then_some(class)
    }

    pub(crate) fn bad_tv_bound_of(&self, t: &Type) -> Option<ClassId> {
        let look = || self.bad_tv_bound(t, &mut HashSet::new(), &mut HashSet::new());
        self.model().probe(look)
    }

    pub(crate) fn bad_class_anywhere_of(&self, t: &Type) -> Option<ClassId> {
        let look = || self.bad_class_anywhere(t, &mut HashSet::new(), &mut HashSet::new());
        self.model().probe(look)
    }

    pub(crate) fn bad_or_missing_class(&self, class: ClassId) -> bool {
        self.model().probe(|| {
            crate::enter::is_bad_class_file(self.model(), class)
                || (matches!(
                    self.model().source(class),
                    merapi_model::ClassSource::ClassPath(_) | merapi_model::ClassSource::Missing
                ) && self.model().complete(class).is_err())
        })
    }

    pub(crate) fn bad_direct_unreadable(&self, t: &Type) -> bool {
        let mut t = t;
        while let Type::Array(e) = t {
            t = e;
        }
        match t {
            Type::Class(c) => self.bad_or_missing_class(c.class),
            Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_) => self
                .types()
                .erasure(t)
                .class_id()
                .is_some_and(|c| self.bad_or_missing_class(c)),
            _ => false,
        }
    }

    pub(crate) fn bad_unreadable_anywhere_of(&self, t: &Type) -> bool {
        self.bad_unreadable_walk(t, &mut HashSet::new(), &mut HashSet::new())
            .is_some()
    }

    pub(crate) fn bad_unreadable_class(&self, t: &Type) -> Option<ClassId> {
        self.bad_unreadable_walk(t, &mut HashSet::new(), &mut HashSet::new())
    }

    fn bad_unreadable_walk(
        &self,
        t: &Type,
        seen_vars: &mut HashSet<TypeVarId>,
        seen_caps: &mut HashSet<u64>,
    ) -> Option<ClassId> {
        match t {
            Type::Array(e) => self.bad_unreadable_walk(e, seen_vars, seen_caps),
            Type::Class(c) => {
                if self.bad_or_missing_class(c.class) {
                    return Some(c.class);
                }
                c.args
                    .iter()
                    .find_map(|a| self.bad_unreadable_walk(a, seen_vars, seen_caps))
                    .or_else(|| {
                        c.outer
                            .as_ref()
                            .and_then(|o| self.bad_unreadable_walk(o, seen_vars, seen_caps))
                    })
            }
            Type::TypeVar(v) => {
                if !seen_vars.insert(*v) {
                    return None;
                }
                self.types()
                    .type_var_bounds(*v)
                    .iter()
                    .find_map(|b| self.bad_unreadable_walk(b, seen_vars, seen_caps))
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    self.bad_unreadable_walk(b, seen_vars, seen_caps)
                }
                Wildcard::Unbounded => None,
            },
            Type::Captured(cap) => {
                if !seen_caps.insert(cap.id()) {
                    return None;
                }
                self.bad_unreadable_walk(cap.upper(), seen_vars, seen_caps)
                    .or_else(|| self.bad_unreadable_walk(&cap.lower, seen_vars, seen_caps))
                    .or_else(|| {
                        cap.formal.and_then(|v| {
                            self.bad_unreadable_walk(&Type::TypeVar(v), seen_vars, seen_caps)
                        })
                    })
            }
            Type::Intersection(i) => i
                .components
                .iter()
                .find_map(|c| self.bad_unreadable_walk(c, seen_vars, seen_caps)),
            _ => None,
        }
    }

    pub(crate) fn bad_nested_of(&self, t: &Type) -> Option<ClassId> {
        match self.bad_class_of(t) {
            Some(_) => None,
            None => self.bad_class_anywhere_of(t),
        }
    }

    pub(crate) fn bad_wildcard_of(&self, t: &Type) -> Option<ClassId> {
        self.bad_wildcard_walk(t, &mut HashSet::new())
    }

    fn bad_wildcard_walk(&self, t: &Type, seen_caps: &mut HashSet<u64>) -> Option<ClassId> {
        match t {
            Type::Array(e) => self.bad_wildcard_walk(e, seen_caps),
            Type::Class(c) => {
                let mut parts = c.args.iter().chain(c.outer.as_ref());
                parts.find_map(|a| self.bad_wildcard_walk(a, seen_caps))
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => self.bad_class_anywhere_of(b),
                Wildcard::Unbounded => None,
            },
            Type::Intersection(i) => {
                let mut parts = i.components.iter();
                parts.find_map(|c| self.bad_wildcard_walk(c, seen_caps))
            }
            Type::Captured(cap) if seen_caps.insert(cap.id()) => self
                .bad_wildcard_walk(cap.upper(), seen_caps)
                .or_else(|| self.bad_wildcard_walk(&cap.lower, seen_caps)),
            _ => None,
        }
    }

    pub(crate) fn bad_wildcard_unreadable_of(&self, t: &Type) -> bool {
        self.bad_wildcard_unreadable_walk(t, &mut HashSet::new())
    }

    fn bad_wildcard_unreadable_walk(&self, t: &Type, seen_caps: &mut HashSet<u64>) -> bool {
        match t {
            Type::Array(e) => self.bad_wildcard_unreadable_walk(e, seen_caps),
            Type::Class(c) => {
                let mut parts = c.args.iter().chain(c.outer.as_ref());
                parts.any(|a| self.bad_wildcard_unreadable_walk(a, seen_caps))
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => self.bad_unreadable_anywhere_of(b),
                Wildcard::Unbounded => false,
            },
            Type::Intersection(i) => {
                let mut parts = i.components.iter();
                parts.any(|c| self.bad_wildcard_unreadable_walk(c, seen_caps))
            }
            Type::Captured(cap) if seen_caps.insert(cap.id()) => {
                self.bad_wildcard_unreadable_walk(cap.upper(), seen_caps)
                    || self.bad_wildcard_unreadable_walk(&cap.lower, seen_caps)
            }
            _ => false,
        }
    }

    fn bad_tv_bound(
        &self,
        t: &Type,
        seen_vars: &mut HashSet<TypeVarId>,
        seen_caps: &mut HashSet<u64>,
    ) -> Option<ClassId> {
        match t {
            Type::Array(e) => self.bad_tv_bound(e, seen_vars, seen_caps),
            Type::Class(c) => c
                .args
                .iter()
                .find_map(|a| self.bad_tv_bound(a, seen_vars, seen_caps))
                .or_else(|| {
                    c.outer
                        .as_ref()
                        .and_then(|o| self.bad_tv_bound(o, seen_vars, seen_caps))
                }),
            Type::TypeVar(v) => {
                if !seen_vars.insert(*v) {
                    return None;
                }
                self.types()
                    .type_var_bounds(*v)
                    .iter()
                    .find_map(|b| self.bad_class_anywhere(b, seen_vars, seen_caps))
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    self.bad_tv_bound(b, seen_vars, seen_caps)
                }
                Wildcard::Unbounded => None,
            },
            Type::Captured(cap) => {
                if !seen_caps.insert(cap.id()) {
                    return None;
                }
                self.bad_tv_bound(cap.upper(), seen_vars, seen_caps)
                    .or_else(|| self.bad_tv_bound(&cap.lower, seen_vars, seen_caps))
                    .or_else(|| {
                        cap.formal.and_then(|v| {
                            self.bad_tv_bound(&Type::TypeVar(v), seen_vars, seen_caps)
                        })
                    })
            }
            Type::Intersection(i) => i
                .components
                .iter()
                .find_map(|c| self.bad_tv_bound(c, seen_vars, seen_caps)),
            _ => None,
        }
    }

    fn bad_class_anywhere(
        &self,
        t: &Type,
        seen_vars: &mut HashSet<TypeVarId>,
        seen_caps: &mut HashSet<u64>,
    ) -> Option<ClassId> {
        match t {
            Type::Array(e) => self.bad_class_anywhere(e, seen_vars, seen_caps),
            Type::Class(c) => crate::enter::is_bad_class_file(self.model(), c.class)
                .then_some(c.class)
                .or_else(|| {
                    c.args
                        .iter()
                        .find_map(|a| self.bad_class_anywhere(a, seen_vars, seen_caps))
                })
                .or_else(|| {
                    c.outer
                        .as_ref()
                        .and_then(|o| self.bad_class_anywhere(o, seen_vars, seen_caps))
                }),
            Type::TypeVar(v) => {
                if !seen_vars.insert(*v) {
                    return None;
                }
                self.types()
                    .type_var_bounds(*v)
                    .iter()
                    .find_map(|b| self.bad_class_anywhere(b, seen_vars, seen_caps))
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    self.bad_class_anywhere(b, seen_vars, seen_caps)
                }
                Wildcard::Unbounded => None,
            },
            Type::Captured(cap) => {
                if !seen_caps.insert(cap.id()) {
                    return None;
                }
                self.bad_class_anywhere(cap.upper(), seen_vars, seen_caps)
                    .or_else(|| self.bad_class_anywhere(&cap.lower, seen_vars, seen_caps))
                    .or_else(|| {
                        cap.formal.and_then(|v| {
                            self.bad_class_anywhere(&Type::TypeVar(v), seen_vars, seen_caps)
                        })
                    })
            }
            Type::Intersection(i) => i
                .components
                .iter()
                .find_map(|c| self.bad_class_anywhere(c, seen_vars, seen_caps)),
            _ => None,
        }
    }

    fn prime_conditional_bad_branches(
        &self,
        cands: &[crate::resolve::Cand],
        poly: &[Option<ast::Expr>],
        types: &[merapi_types::ArgType<'_>],
        class: ClassId,
        prime_cand: Option<usize>,
    ) -> Vec<(merapi_types::BadBranch, bool, SyntaxNode)> {
        #[derive(PartialEq)]
        enum Shape {
            Nested,
            Scalar,
            Wildcard,
        }
        let formal_at = |cand: &crate::resolve::Cand, i: usize| -> Option<Type> {
            let params = cand.unerased_params.as_deref().unwrap_or(&cand.params);
            params
                .get(i)
                .cloned()
                .or_else(|| cand.varargs.then(|| params.last().cloned()).flatten())
        };
        let bad_any = |formal: &Type| -> bool {
            self.bad_class_of(formal).is_some()
                || self.bad_nested_of(formal).is_some()
                || self.bad_wildcard_of(formal).is_some()
                || self.bad_direct_unreadable(formal)
                || self.bad_unreadable_anywhere_of(formal)
        };
        let shape_of = |formal: &Type| -> Shape {
            if self.bad_wildcard_of(formal).is_some() || self.bad_wildcard_unreadable_of(formal) {
                Shape::Wildcard
            } else if self.bad_unreadable_anywhere_of(formal) && !self.bad_direct_unreadable(formal)
            {
                Shape::Nested
            } else {
                Shape::Scalar
            }
        };
        let mut out = Vec::new();
        for (i, t) in types.iter().enumerate() {
            let merapi_types::ArgType::Deferred(d) = t else {
                continue;
            };
            let Some(bb) = d.bad_branch() else {
                continue;
            };
            let found = prime_cand
                .and_then(|ci| cands.get(ci).and_then(|c| formal_at(c, i)).map(|f| (ci, f)))
                .or_else(|| {
                    cands.iter().enumerate().rev().find_map(|(ci, c)| {
                        let f = formal_at(c, i)?;
                        (self.bad_class_direct(&f) == Some(class)
                            || self.bad_nested_of(&f) == Some(class)
                            || self.bad_wildcard_of(&f) == Some(class)
                            || self.bad_class_of(&f) == Some(class))
                        .then_some((ci, f))
                    })
                })
                .or_else(|| {
                    cands.iter().enumerate().rev().find_map(|(ci, c)| {
                        let f = formal_at(c, i)?;
                        bad_any(&f).then_some((ci, f))
                    })
                });
            let Some((ci, formal)) = found else {
                continue;
            };
            let other_bad = cands
                .iter()
                .enumerate()
                .any(|(j, c)| j != ci && formal_at(c, i).is_some_and(|f| bad_any(&f)));
            let Some(arg_ast) = poly.get(i).and_then(Option::as_ref) else {
                continue;
            };
            let inner = crate::lambda::strip_parens(arg_ast);
            let Some(cond) = ast::ConditionalExpr::cast(inner.syntax().clone()) else {
                continue;
            };
            let branch_expr = if bb.branch == 0 {
                cond.then_expr()
            } else {
                cond.else_expr()
            };
            let Some(branch_expr) = (bb.question.then_some(arg_ast)).or(branch_expr.as_ref())
            else {
                continue;
            };
            let node = branch_expr.syntax().clone();
            let keep = !bb.question || shape_of(&formal) == Shape::Nested || other_bad;
            out.push((bb, keep, node));
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn bad_param_access(
        &mut self,
        cands: &[crate::resolve::Cand],
        exprs: &[Expr],
        poly: &[Option<ast::Expr>],
        types: &[merapi_types::ArgType<'_>],
        name: &str,
        site: ClassId,
        at: Span,
        inapplicable_at: Span,
    ) -> Option<ClassId> {
        if self.cx.sources.options.ecj.active {
            return None;
        }
        let prime = self.invoke_bad_candidate(cands, exprs, poly, types)?;
        let class = prime.class;
        if let Some(mut d) = crate::enter::bad_class_file(self.model(), class, at) {
            let has_inaccessible = cands.iter().any(|c| c.inaccessible);
            let filtered: Vec<crate::resolve::Cand> = if has_inaccessible {
                cands.iter().filter(|c| !c.inaccessible).cloned().collect()
            } else {
                Vec::new()
            };
            let accessible: &[crate::resolve::Cand] =
                if has_inaccessible { &filtered } else { cands };
            let mut selected_found = false;
            if prime.call == merapi_types::WildCall::Cant
                && poly.iter().all(Option::is_none)
                && !exprs.iter().any(Expr::is_error)
            {
                match self.select(accessible, exprs) {
                    Selection::None => {
                        if let Some((a, b, _)) = self.source_erroneous_ambiguous(accessible, exprs)
                        {
                            let (a, b) = (accessible[a].clone(), accessible[b].clone());
                            let saved = std::mem::take(&mut self.diags);
                            self.report_ambiguous(&a, &b, name, inapplicable_at);
                            let ambiguous = std::mem::replace(&mut self.diags, saved);
                            d.fallback = ambiguous.into_iter().take(1).collect();
                        } else if self.source_erroneous_applicable(accessible, exprs) {
                            selected_found = true;
                        } else {
                            let saved = std::mem::take(&mut self.diags);
                            self.report_inapplicable(
                                accessible,
                                exprs,
                                name,
                                site,
                                inapplicable_at,
                                name == "<init>",
                            );
                            let inapplicable = std::mem::replace(&mut self.diags, saved);
                            d.fallback = inapplicable.into_iter().take(1).collect();
                        }
                    }
                    Selection::Ambiguous(a, b) => {
                        let (a, b) = (accessible[a].clone(), accessible[b].clone());
                        let saved = std::mem::take(&mut self.diags);
                        self.report_ambiguous(&a, &b, name, inapplicable_at);
                        let ambiguous = std::mem::replace(&mut self.diags, saved);
                        d.fallback = ambiguous.into_iter().take(1).collect();
                    }
                    Selection::Found(_, phase) => {
                        let ambiguous = self.source_erroneous_ambiguous(accessible, exprs).filter(
                            |(_, _, err_phase)| {
                                *err_phase <= phase
                                    && !self.clean_beats_erroneous(accessible, exprs, *err_phase)
                            },
                        );
                        if let Some((a, b, _)) = ambiguous {
                            let (a, b) = (accessible[a].clone(), accessible[b].clone());
                            let saved = std::mem::take(&mut self.diags);
                            self.report_ambiguous(&a, &b, name, inapplicable_at);
                            let replacements = std::mem::replace(&mut self.diags, saved);
                            d.fallback = replacements.into_iter().take(1).collect();
                        } else {
                            selected_found = true;
                        }
                    }
                }
            }
            if d.fallback.is_empty()
                && exprs
                    .iter()
                    .any(|e| e.is_error() && self.bad_arg_types.contains_key(&e.pos))
                && d.args.get(1).is_some_and(|path| {
                    self.diags.iter().any(|o| {
                        o.key.code == d.key.code && o.args.get(1).is_some_and(|p| p == path)
                    })
                })
            {
                let kept = d.clone();
                d.fallback = vec![kept];
            }
            let branches =
                self.prime_conditional_bad_branches(cands, poly, types, class, prime.cand);
            let suppress_prime = !branches.is_empty() && branches.iter().all(|(_, keep, _)| !keep);
            let mut emitted_any = false;
            for (bb, keep, node) in &branches {
                if let Some(bd) = crate::enter::bad_class_file(
                    self.model(),
                    bb.class,
                    self.span_at(TextSize::from(bb.pos), node),
                ) {
                    self.diags.push(bd);
                    emitted_any = true;
                }
                if *keep && bb.class == class && d.fallback.is_empty() {
                    let kept = d.clone();
                    d.fallback = vec![kept];
                }
            }
            for (idx, &span_pos) in prime.spans.iter().enumerate() {
                let span = Span::new(
                    self.cx.file,
                    merapi_span::TextRange::empty(merapi_span::TextSize::from(span_pos)),
                );
                if let Some(mut branch_diag) =
                    crate::enter::bad_class_file(self.model(), class, span)
                {
                    match prime.call {
                        merapi_types::WildCall::Suppress => {
                            if idx == 0 {
                                let saved = std::mem::take(&mut self.diags);
                                self.report_inapplicable(
                                    accessible,
                                    exprs,
                                    name,
                                    site,
                                    inapplicable_at,
                                    name == "<init>",
                                );
                                let inapplicable = std::mem::replace(&mut self.diags, saved);
                                branch_diag.fallback = inapplicable.into_iter().take(1).collect();
                            }
                            if idx + 1 < prime.spans.len() {
                                branch_diag.repeat = true;
                            }
                        }
                        _ => {
                            branch_diag.repeat = true;
                        }
                    }
                    self.diags.push(branch_diag);
                }
            }
            match prime.call {
                merapi_types::WildCall::Cant => {
                    if d.fallback.is_empty() && !selected_found {
                        let saved = std::mem::take(&mut self.diags);
                        self.report_inapplicable(
                            accessible,
                            exprs,
                            name,
                            site,
                            inapplicable_at,
                            name == "<init>",
                        );
                        let inapplicable = std::mem::replace(&mut self.diags, saved);
                        d.fallback = inapplicable.into_iter().take(1).collect();
                    }
                    if !suppress_prime || !emitted_any {
                        self.diags.push(d);
                    }
                }
                merapi_types::WildCall::Apply => {}
                merapi_types::WildCall::Suppress => {}
            }
            if prime.call == merapi_types::WildCall::Apply {
                return None;
            }
        }
        Some(class)
    }

    pub(crate) fn bad_class_use(&mut self, v: &Expr, node: &SyntaxNode) -> bool {
        if v.is_error() {
            return false;
        }
        let mut eff = v;
        while let ExprKind::Seq { then, .. } = &eff.kind {
            eff = then;
        }
        let (params, method, args): (&[Type], Option<&MemberRef>, &[Expr]) = match &eff.kind {
            ExprKind::Invoke {
                param_types,
                method,
                args,
                ..
            } => (param_types, Some(method), args),
            ExprKind::New {
                param_types, args, ..
            } => (param_types, None, args),
            ExprKind::Field { .. } | ExprKind::StaticField { .. } => (&[], None, &[]),
            _ if matches!(node.kind(), METHOD_CALL | FIELD_ACCESS | NEW_EXPR) => (&[], None, &[]),
            _ => return false,
        };
        let mut bad_param = None;
        let mut null_only = true;
        for (i, t) in params.iter().enumerate() {
            if let Some(class) = self.bad_class_of(t) {
                bad_param.get_or_insert(class);
                if !args.get(i).is_some_and(|a| matches!(a.ty, Type::Null)) {
                    null_only = false;
                }
            }
        }
        let bad_return = self.bad_class_of(&v.ty);
        if bad_param.is_none() && bad_return.is_none() {
            return false;
        }
        if !self.cx.sources.options.ecj.active && null_only && bad_return.is_none() {
            let class = bad_param.expect("bad parameter");
            if let Some(mut d) =
                crate::enter::bad_class_file(self.model(), class, self.span_at(pref(node), node))
            {
                d.lower = true;
                self.diags.push(d);
            }
            return false;
        }
        let Some(class) = bad_param.or(bad_return) else {
            return false;
        };
        let mut pos = pref(node);
        let mut at_node = node.clone();
        let array = matches!(v.ty, Type::Array(_));
        let parent = node.parent();
        if array
            && let Some(parent) = &parent
            && parent.kind() == FIELD_ACCESS
            && parent.first_child().as_ref() == Some(node)
            && parent
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .any(|t| t.kind() == IDENT && t.text() == "length")
        {
            pos = pref(parent);
            at_node = parent.clone();
        } else if array
            && let Some(parent) = &parent
            && parent.kind() == BINARY_EXPR
        {
            pos = pref(parent);
            at_node = parent.clone();
        } else if array
            && let Some(decl) = parent.as_ref().and_then(|p| p.parent())
            && parent
                .as_ref()
                .is_some_and(|p| p.kind() == VARIABLE_DECLARATOR)
            && decl.kind() == LOCAL_VAR_DECL
            && decl
                .children()
                .find(|c| c.kind() != VARIABLE_DECLARATOR && c.kind() != MODIFIERS)
                .is_some_and(|t| t.text() == "var")
        {
            pos = pref(&decl);
            at_node = decl;
        } else if let Some(m) = method
            && node.kind() == METHOD_CALL
            && self.model().complete(m.owner).is_ok_and(|info| {
                info.methods.iter().any(|mi| {
                    mi.name == m.name && mi.descriptor == m.descriptor && !mi.type_params.is_empty()
                })
            })
        {
            pos = token_of(node, |k| k == DOT)
                .map(|t| t.text_range().start())
                .unwrap_or_else(|| start(node));
        }
        if let Some(d) =
            crate::enter::bad_class_file(self.model(), class, self.span_at(pos, &at_node))
        {
            self.diags.push(d);
        }
        if !self.cx.sources.options.ecj.active {
            self.bad_arg_types.insert(v.pos, v.ty.clone());
        }
        true
    }

    fn ecj_ctor_call_ref(&self, node: &SyntaxNode) -> bool {
        self.cx.sources.options.ecj.active
            && self.cx.sources.options.source < 25
            && in_ctor_call_args(node)
    }

    fn early_super_select(&self, sup: &SyntaxNode) -> bool {
        self.cx.sources.options.javac >= 28
            && self.in_prologue
            && sup
                .parent()
                .and_then(ast::FieldAccess::cast)
                .and_then(|f| f.receiver())
                .is_some_and(|r| r.syntax() == sup)
    }

    fn early_field_select(&mut self, this: &SyntaxNode, class: ClassId) -> bool {
        if self.cx.sources.options.javac < 28 {
            return false;
        }
        let Some(select) = this.parent().and_then(ast::FieldAccess::cast) else {
            return false;
        };
        if select.receiver().map(|r| r.syntax().clone()).as_ref() != Some(this) {
            return false;
        }
        let Some(name) = select.name() else {
            return false;
        };
        let text = ast::token_name(&name);
        let found = self
            .lookup_field(class, &text, self.cx.class)
            .found()
            .is_some();
        if found {
            let at = self.this_at(select.syntax());
            self.error(
                messages::CANT_REF_BEFORE_CTOR_CALLED,
                at,
                &[text.to_string()],
            );
        }
        found
    }

    fn expr_inner(&mut self, e: &ast::Expr) -> Expr {
        let node = e.syntax();
        let pos = pref(node);
        match e {
            ast::Expr::Literal(l) => self.literal(l, start(node)),
            ast::Expr::NameExpr(n) => match n.name() {
                Some(tok) => match self.resolve_simple(&tok, node, false, false) {
                    Resolved::Value(v) => v,
                    _ => Expr::error(pos),
                },
                None => Expr::error(pos),
            },
            ast::Expr::FieldAccess(_) => match self.qualifier(e, false, false) {
                Resolved::Value(v) => v,
                _ => Expr::error(pos),
            },
            ast::Expr::ThisExpr(t) => {
                let mut pos = pos;
                if let Some(q) = t.qualifier() {
                    match self.type_qualifier(&q) {
                        Resolved::Type(c) if c == self.cx.class => {
                            pos = self.this_at(node).range.start();
                        }
                        Resolved::Type(c) if self.outer_level_this(c).is_some() => {
                            let (ty, available) =
                                self.outer_level_this(c).unwrap_or((Type::Error, false));
                            if !available {
                                let early = self.outer_level_early(c);
                                if self.syms().ecj && !self.is_static {
                                    let range = crate::unused::trimmed_range(node);
                                    let at = Span::new(self.cx.file, range);
                                    let shown = self.display(&Type::class(c));
                                    self.error(messages::NO_ENCL_INSTANCE_IN_SCOPE, at, &[shown]);
                                    return Expr::error(pos);
                                }
                                let at = match self.syms().ecj {
                                    true => {
                                        Span::new(self.cx.file, crate::unused::trimmed_range(node))
                                    }
                                    false => self.this_at(node),
                                };
                                self.this_unavailable(early, at);
                                if early {
                                    self.early_field_select(node, c);
                                }
                                return Expr::error(pos);
                            }
                            let pos = self.this_at(node).range.start();
                            return Expr::new(ExprKind::OuterThis { class: c }, ty, pos);
                        }
                        Resolved::Type(c) => {
                            let at = self.this_at(node);
                            let shown = self.types().class_symbol(c);
                            self.error(messages::NOT_ENCL_CLASS, at, &[shown]);
                            return Expr::error(pos);
                        }
                        Resolved::TypeVar(_) => {
                            let at = self.this_at(node);
                            self.error(messages::CANT_DEREF_TYPE_VAR, at, &[]);
                            return Expr::error(pos);
                        }
                        _ => return Expr::error(pos),
                    }
                }
                if self.is_static {
                    let at = if t.qualifier().is_some() && !self.cx.sources.options.ecj.active {
                        self.this_at(node)
                    } else {
                        self.span_of(node)
                    };
                    self.error(messages::NON_STATIC_THIS, at, &["this".to_string()]);
                    return Expr::error(pos);
                }
                if self.in_prologue
                    && !self.early_lhs
                    && !self.early_field_select(node, self.cx.class)
                {
                    let ctor_call = self.syms().ecj && in_ctor_call(node);
                    let mut owner = node.clone();
                    while let Some(parent) = owner.parent().filter(|p| p.kind() == PAREN_EXPR) {
                        owner = parent;
                    }
                    let at = Span::new(self.cx.file, crate::unused::trimmed_range(&owner));
                    if ctor_call && self.cx.sources.options.source >= 25 {
                        if let Some((range, name)) = this_field_access(node) {
                            self.error(
                                messages::ECJ_EARLY_FIELD_READ,
                                Span::new(self.cx.file, range),
                                &[name],
                            );
                        } else if t.qualifier().is_none() {
                            self.error(
                                messages::ECJ_EARLY_CONSTRUCTION_EXPR,
                                at,
                                &["this".to_string()],
                            );
                        } else {
                            let at = self.this_at(node);
                            self.error(
                                messages::CANT_REF_BEFORE_CTOR_CALLED,
                                at,
                                &["this".to_string()],
                            );
                        }
                    } else if ctor_call && self.cx.sources.options.source < 25 {
                        self.error(messages::ECJ_THIS_SUPER_IN_CTOR_CALL, at, &[]);
                    } else {
                        let at = self.this_at(node);
                        self.error(
                            messages::CANT_REF_BEFORE_CTOR_CALLED,
                            at,
                            &["this".to_string()],
                        );
                    }
                }
                Expr::new(ExprKind::This, self.cx.this_type.clone(), pos)
            }
            ast::Expr::MethodCall(mc) => {
                if mc.is_constructor_invocation() && self.cx.sources.options.javac >= 22 {
                    return self.ctor_invocation(mc).0;
                }
                if mc.is_constructor_invocation() {
                    let at = self.span_of(node);
                    let name = mc.name().map(|t| t.text().to_string()).unwrap_or_default();
                    self.error(messages::CALL_MUST_BE_FIRST_STMT_IN_CTOR, at, &[name]);
                    return Expr::error(pos);
                }
                self.call(mc)
            }
            ast::Expr::NewExpr(n) => {
                let before = self.arg_missing;
                let out = self.new_expr(n);
                self.commit_arg_missing(before, n.syntax());
                out
            }
            ast::Expr::ArrayCreationExpr(a) => self.array_creation(a),
            ast::Expr::ArrayAccess(a) => self.array_access(a),
            ast::Expr::CastExpr(c) => self.cast(c),
            ast::Expr::ParenExpr(p) => match p.expr() {
                Some(inner) => {
                    let mut v = self.expr(&inner);
                    v.literal = v.is_retyped() || matches!(v.kind, ExprKind::Null);
                    if let ExprKind::StringConcat(parts) = &mut v.kind {
                        if let Some(first) = parts.first_mut() {
                            first.literal = false;
                        }
                        if let Some(last) = parts.last_mut() {
                            last.literal = false;
                        }
                    }
                    v
                }
                None => Expr::error(pos),
            },
            ast::Expr::PrefixExpr(p) => self.prefix(p),
            ast::Expr::PostfixExpr(p) => {
                let inc = p.op() == Some(PLUS2);
                self.incdec(p.operand(), inc, false, node)
            }
            ast::Expr::BinaryExpr(b) => self.binary(b),
            ast::Expr::InstanceofExpr(i) => self.instanceof(i),
            ast::Expr::ConditionalExpr(c) => self.conditional(c),
            ast::Expr::AssignExpr(a) => self.assign(a),
            ast::Expr::ArrayInitializer(_) => {
                let at = self.span_of(node);
                self.error(
                    merapi_diag::messages::NOT_IMPLEMENTED,
                    at,
                    &["array initializers outside declarations".to_string()],
                );
                Expr::error(pos)
            }
            ast::Expr::SuperExpr(_) => {
                self.unsupported(node, "super as a value");
                Expr::error(pos)
            }
            ast::Expr::LambdaExpr(l) => {
                let target = self.expected.take();
                self.lambda_expr(l, target)
            }
            ast::Expr::MethodRef(m) => {
                let target = self.expected.take();
                self.method_ref_expr(m, target)
            }
            ast::Expr::ClassLiteral(c) => self.class_literal(c, node),
            ast::Expr::StringTemplate(t) => {
                let pos = t
                    .fragment_tokens()
                    .first()
                    .map_or_else(|| start(node), |f| f.text_range().start());
                self.string_template(t, pos)
            }
            ast::Expr::SwitchExpr(sw) => {
                let target = self.expected.take();
                self.switch_expr(sw, target)
            }
            _ => {
                self.unsupported(node, "this expression");
                Expr::error(pos)
            }
        }
    }

    fn literal(&mut self, l: &ast::Literal, pos: TextSize) -> Expr {
        let prim = |p| Type::Primitive(p);
        let mut e = match l.value() {
            LiteralValue::Int(v) => Expr::constant(Const::Int(v), prim(PrimitiveType::Int), pos),
            LiteralValue::Long(v) => Expr::constant(Const::Long(v), prim(PrimitiveType::Long), pos),
            LiteralValue::Float(v) => {
                Expr::constant(Const::Float(v), prim(PrimitiveType::Float), pos)
            }
            LiteralValue::Double(v) => {
                Expr::constant(Const::Double(v), prim(PrimitiveType::Double), pos)
            }
            LiteralValue::Char(c) => {
                Expr::constant(Const::Int(c as i32), prim(PrimitiveType::Char), pos)
            }
            LiteralValue::Boolean(b) => {
                Expr::constant(Const::Int(b as i32), prim(PrimitiveType::Boolean), pos)
            }
            LiteralValue::String(units) => Expr::constant(
                Const::String(Arc::from(units)),
                self.syms().string_type(),
                pos,
            ),
            LiteralValue::Null => return Expr::new(ExprKind::Null, Type::Null, pos),
            LiteralValue::Invalid => Expr::error(pos),
        };
        e.literal = true;
        e
    }

    pub(crate) fn type_qualifier(&mut self, e: &ast::Expr) -> Resolved {
        match self.type_named(e) {
            Some(r) => r,
            None if dotted_name(e).is_some() => {
                self.missing_type_name(e, false);
                Resolved::Error
            }
            None => self.qualifier(e, true, false),
        }
    }

    pub(crate) fn missing_type_name(&mut self, e: &ast::Expr, reference: bool) {
        let node = e.syntax();
        if self.syms().ecj {
            let mut names = Vec::new();
            let mut current = Some(e.clone());
            while let Some(c) = current {
                let (name, next) = match &c {
                    ast::Expr::NameExpr(n) => (n.name(), None),
                    ast::Expr::FieldAccess(f) => (f.name(), f.receiver()),
                    _ => (None, None),
                };
                names.extend(name);
                current = next;
            }
            names.reverse();
            let segments: Vec<String> = names
                .iter()
                .map(|t| ast::token_name(t).to_string())
                .collect();
            let ranges: Vec<TextRange> = names.iter().map(|t| t.text_range()).collect();
            if let Some((shown, at)) = self
                .scope
                .ecj_missing_annotation_type(&segments, &ranges, node)
            {
                let key = match reference && shown != segments.join(".") {
                    true => messages::UNDEFINED_NAME,
                    false => messages::CANT_RESOLVE_TYPE,
                };
                self.error(key, at, &[shown, String::new()]);
            }
            return;
        }
        match e {
            ast::Expr::NameExpr(n) => {
                let Some(tok) = n.name() else {
                    return;
                };
                let name = ast::token_name(&tok).to_string();
                let at = self.span_at(tok.text_range().start(), node);
                let missing = self.scope.cant_resolve_unqualified(name, at);
                self.diags.push(missing);
            }
            ast::Expr::FieldAccess(f) => {
                let (Some(recv), Some(name)) = (f.receiver(), f.name()) else {
                    return;
                };
                let name = ast::token_name(&name).to_string();
                let at = self.span_at(pref(node), node);
                match self.type_named(&recv) {
                    Some(Resolved::Type(c)) => {
                        let location = self.types().location(c);
                        self.error(messages::CANT_RESOLVE_TYPE, at, &[name, location]);
                    }
                    Some(Resolved::TypeVar(_)) => {
                        self.error(messages::CANT_DEREF_TYPE_VAR, at, &[]);
                    }
                    Some(_) => {}
                    None => {
                        let Some(package) = dotted_name(&recv) else {
                            return;
                        };
                        let path = package.replace('.', "/");
                        let module = self.cx.sources.files[self.cx.scope.file_index].module;
                        if self
                            .cx
                            .sources
                            .package_reachable(self.model(), module, &path)
                        {
                            let location = format!("package {package}");
                            self.error(messages::CANT_RESOLVE_TYPE, at, &[name, location]);
                        } else {
                            self.error(messages::PACKAGE_DOES_NOT_EXIST, at, &[package]);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn type_named(&mut self, e: &ast::Expr) -> Option<Resolved> {
        let node = e.syntax();
        match e {
            ast::Expr::NameExpr(n) => {
                let tok = n.name()?;
                let name = ast::token_name(&tok);
                match self.scope.lookup_type(&name, node) {
                    crate::enter::Lookup::Found(c) => {
                        self.check_class_ref(c, pref(node), node);
                        Some(Resolved::Type(c))
                    }
                    crate::enter::Lookup::Ambiguous(a, b) => {
                        let (key, args) = self.cx.sources.type_ambiguity(self.model(), &name, a, b);
                        let at = self.span_at(tok.text_range().start(), node);
                        self.error(key, at, &args);
                        Some(Resolved::Error)
                    }
                    crate::enter::Lookup::TypeVar(v, _) => Some(Resolved::TypeVar(v)),
                    crate::enter::Lookup::Erroneous => {
                        let at = self.span_at(tok.text_range().start(), node);
                        self.diags.extend(self.scope.rejected_import(&name, at));
                        Some(Resolved::Error)
                    }
                    _ => None,
                }
            }
            ast::Expr::FieldAccess(f) => {
                let recv = f.receiver()?;
                let fname = f.name()?;
                match self.type_named(&recv) {
                    Some(Resolved::Type(c)) => {
                        let at = self.span_at(pref(node), node);
                        match self.selected_member_type(c, recv.syntax(), &fname, at) {
                            Ok(None) => None,
                            Ok(Some(m)) => {
                                self.check_class_ref(m, pref(node), node);
                                Some(Resolved::Type(m))
                            }
                            Err(()) => Some(Resolved::Error),
                        }
                    }
                    Some(Resolved::Error) => Some(Resolved::Error),
                    Some(_) => None,
                    None => {
                        let path = dotted_name(e)?.replace('.', "/");
                        let file_index = self.cx.scope.file_index;
                        let c = self.cx.sources.find(self.model(), file_index, &path)?;
                        if !self.class_accessible(c) {
                            return None;
                        }
                        self.check_class_ref(c, pref(node), node);
                        Some(Resolved::Type(c))
                    }
                }
            }
            _ => None,
        }
    }

    pub fn qualifier(&mut self, e: &ast::Expr, allow_type: bool, allow_pkg: bool) -> Resolved {
        let resolved = self.qualifier_inner(e, allow_type, allow_pkg);
        if let Resolved::Type(c) = &resolved {
            let node = e.syntax();
            self.check_class_ref(*c, pref(node), node);
        }
        resolved
    }

    fn qualifier_inner(&mut self, e: &ast::Expr, allow_type: bool, allow_pkg: bool) -> Resolved {
        if self.cx.sources.options.ecj.active && matches!(e, ast::Expr::ParenExpr(_)) {
            let inner = crate::lambda::strip_parens(e);
            if matches!(inner, ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_)) {
                let resolved = self.qualifier_inner(&inner, allow_type, false);
                if let Resolved::Type(_) = resolved {
                    let toks: Vec<_> = inner
                        .syntax()
                        .descendants_with_tokens()
                        .filter_map(|element| element.into_token())
                        .filter(|t| t.kind() == IDENT)
                        .collect();
                    if let Some(last) = toks.last() {
                        let at = Span::new(
                            self.cx.file,
                            merapi_span::TextRange::new(
                                e.syntax().text_range().start(),
                                last.text_range().end(),
                            ),
                        );
                        self.error(
                            messages::CANT_RESOLVE_VAR,
                            at,
                            &[
                                toks.iter()
                                    .map(|t| ast::token_name(t).to_string())
                                    .collect::<Vec<_>>()
                                    .join("."),
                                String::new(),
                            ],
                        );
                    }
                    return Resolved::Error;
                }
                return resolved;
            }
        }
        if !self.cx.sources.options.ecj.active
            && let ast::Expr::ParenExpr(p) = e
        {
            let Some(inner) = p.expr() else {
                return Resolved::Error;
            };
            let resolved = match &inner {
                ast::Expr::ParenExpr(_) | ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_) => {
                    self.qualifier_inner(&inner, allow_type, allow_pkg)
                }
                _ => Resolved::Value(self.value(&inner)),
            };
            if matches!(
                resolved,
                Resolved::Type(_) | Resolved::TypeVar(_) | Resolved::Package(_)
            ) {
                let at = self.span_at(start(e.syntax()), e.syntax());
                self.error(messages::ILLEGAL_PARENTHESIZED_EXPRESSION, at, &[]);
            }
            return resolved;
        }
        let node = e.syntax();
        match e {
            ast::Expr::NameExpr(n) => match n.name() {
                Some(tok) => self.resolve_simple(&tok, node, allow_type, allow_pkg),
                None => Resolved::Error,
            },
            ast::Expr::FieldAccess(f) => {
                let (Some(recv), Some(name)) = (f.receiver(), f.name()) else {
                    return Resolved::Error;
                };
                let mut iface_super = None;
                let ecj = self.syms().ecj;
                let before_28 = self.cx.sources.options.javac < 28;
                let super_receiver = matches!(&recv, ast::Expr::SuperExpr(_));
                let parent = node.parent();
                let assign = parent
                    .as_ref()
                    .and_then(|p| ast::AssignExpr::cast(p.clone()))
                    .filter(|a| {
                        a.lhs()
                            .is_some_and(|l| l.syntax().text_range() == node.text_range())
                    });
                let simple_super_assign = !ecj
                    && before_28
                    && super_receiver
                    && assign.as_ref().is_some_and(|a| a.op() == Some(EQ));
                let super_field_write = !ecj
                    && before_28
                    && super_receiver
                    && (assign.is_some()
                        || parent.as_ref().is_some_and(|p| match p.kind() {
                            POSTFIX_EXPR => ast::PostfixExpr::cast(p.clone()).is_some_and(|e| {
                                matches!(e.op(), Some(PLUS2 | MINUS2))
                                    && e.operand().is_some_and(|o| {
                                        o.syntax().text_range() == node.text_range()
                                    })
                            }),
                            PREFIX_EXPR => ast::PrefixExpr::cast(p.clone()).is_some_and(|e| {
                                matches!(e.op(), Some(PLUS2 | MINUS2))
                                    && e.operand().is_some_and(|o| {
                                        o.syntax().text_range() == node.text_range()
                                    })
                            }),
                            _ => false,
                        }));
                let site = match &recv {
                    ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_) => {
                        self.qualifier(&recv, true, allow_type)
                    }
                    ast::Expr::ParenExpr(_)
                        if self.cx.sources.options.ecj.active
                            && matches!(
                                crate::lambda::strip_parens(&recv),
                                ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_)
                            ) =>
                    {
                        self.qualifier(&recv, true, allow_type)
                    }
                    ast::Expr::ParenExpr(_)
                        if !self.cx.sources.options.ecj.active
                            && matches!(
                                crate::lambda::strip_parens(&recv),
                                ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_)
                            ) =>
                    {
                        self.qualifier(&recv, true, allow_type)
                    }
                    ast::Expr::SuperExpr(s) if s.qualifier().is_some() => {
                        let pos = pref(recv.syntax());
                        let c = match s.qualifier().map(|q| self.type_qualifier(&q)) {
                            Some(Resolved::Type(c)) => c,
                            Some(Resolved::TypeVar(_)) => {
                                let at = self.this_at(s.syntax());
                                self.error(messages::CANT_DEREF_TYPE_VAR, at, &[]);
                                return Resolved::Error;
                            }
                            _ => return Resolved::Error,
                        };
                        match self.qualified_super(c, s) {
                            Some(QualifiedSuper::Class(c, _)) => {
                                let sup = self
                                    .model()
                                    .complete(c)
                                    .ok()
                                    .and_then(|i| i.superclass.clone())
                                    .unwrap_or(Type::Error);
                                Resolved::Value(Expr::new(
                                    ExprKind::OuterThis { class: c },
                                    sup,
                                    pos,
                                ))
                            }
                            Some(QualifiedSuper::Interface(i, ty)) => {
                                iface_super = Some((i, s.clone()));
                                Resolved::Value(Expr::new(ExprKind::This, ty, pos))
                            }
                            None => return Resolved::Error,
                        }
                    }
                    ast::Expr::SuperExpr(_) => {
                        let misplaced = self.misplaced_super(recv.syntax());
                        if let Some(Type::Error) = misplaced {
                            return Resolved::Error;
                        }
                        if self.ecj_early_super(recv.syntax()) {
                            return Resolved::Error;
                        }
                        if misplaced.is_none()
                            && self.in_prologue
                            && !self.early_super_select(recv.syntax())
                            && !simple_super_assign
                        {
                            let at = self.span_of(recv.syntax());
                            self.error(
                                messages::CANT_REF_BEFORE_CTOR_CALLED,
                                at,
                                &["super".to_string()],
                            );
                        }
                        if misplaced.is_none() && self.erroneous_superclass() {
                            self.super_not_found(recv.syntax());
                            return Resolved::Error;
                        }
                        let sup = misplaced
                            .or_else(|| self.cx.info.superclass.clone())
                            .unwrap_or(Type::Error);
                        Resolved::Value(Expr::new(ExprKind::This, sup, pref(recv.syntax())))
                    }
                    other => Resolved::Value(self.value(other)),
                };
                if let (ast::Expr::SuperExpr(_), Resolved::Value(v)) = (&recv, &site)
                    && !self.early_lhs
                    && self.early_super_select(recv.syntax())
                    && let Some(c) = v.ty.class_id()
                {
                    self.early_field_select(recv.syntax(), c);
                }
                let mark = self.diags.len();
                let saved = self.missing_lookup.take();
                let resolved =
                    self.resolve_select(site, &name, node, recv.syntax(), allow_type, allow_pkg);
                let result = match &resolved {
                    Resolved::Value(e) => Some(e.pos),
                    _ => None,
                };
                if self.in_prologue
                    && super_field_write
                    && let Resolved::Value(v) = &resolved
                    && matches!(v.kind, ExprKind::Field { .. })
                {
                    let at = Span::new(self.cx.file, TextRange::empty(pref(node)));
                    self.error(
                        messages::CANT_REF_BEFORE_CTOR_CALLED,
                        at,
                        &[ast::token_name(&name).to_string()],
                    );
                }
                if self.missing_lookup.is_some() {
                    self.finish_missing_lookup(saved, result, false, None);
                } else {
                    self.missing_lookup = saved;
                }
                if matches!(resolved, Resolved::Type(_)) {
                    let annotations: Vec<ast::Annotation> =
                        node.children().filter_map(ast::Annotation::cast).collect();
                    if !annotations.is_empty() {
                        self.non_type_use_annotations(annotations.into_iter());
                    }
                }
                if let (Some((i, s)), Resolved::Value(_)) = (&iface_super, &resolved) {
                    let at = if self.syms().ecj {
                        if self.diags[mark..]
                            .iter()
                            .all(|d| d.severity != merapi_diag::Severity::Error)
                        {
                            self.diags.truncate(mark);
                        }
                        self.span_of(s.syntax())
                    } else {
                        let dot = token_of(s.syntax(), |k| k == DOT)
                            .map(|t| t.text_range().start())
                            .unwrap_or_else(|| start(s.syntax()));
                        self.span_at(dot, s.syntax())
                    };
                    let shown = self.types().class_symbol(*i);
                    self.error(messages::NOT_ENCL_CLASS, at, &[shown]);
                    return Resolved::Error;
                }
                resolved
            }
            other => Resolved::Value(self.value(other)),
        }
    }

    fn args(&mut self, list: Option<ast::ArgList>) -> Vec<Expr> {
        match list {
            Some(l) => l
                .args()
                .map(|a| match crate::lambda::strip_parens(&a) {
                    ast::Expr::LambdaExpr(le) => self.lambda_expr(&le, Some(Type::Error)),
                    ast::Expr::MethodRef(m) => self.method_ref_expr(&m, Some(Type::Error)),
                    _ => self.value(&a),
                })
                .collect(),
            None => Vec::new(),
        }
    }

    pub(crate) fn array_clone(&mut self, array: Expr, pos: TextSize) -> Expr {
        let ty = array.ty.clone();
        let erased = self.types().erasure(&ty);
        let desc = erased.descriptor(self.model());
        let owner = self
            .model()
            .enter_class(merapi_model::ModuleId::UNNAMED, &desc);
        Expr::new(
            ExprKind::Invoke {
                kind: InvokeKind::Virtual,
                receiver: Some(Box::new(array)),
                method: MemberRef {
                    owner,
                    name: merapi_span::Symbol::intern("clone"),
                    descriptor: merapi_span::Symbol::intern("()Ljava/lang/Object;"),
                    owner_is_interface: false,
                },
                args: Vec::new(),
                thrown: Box::new([]),
                param_types: Box::new([]),
            },
            ty,
            pos,
        )
    }

    pub(crate) fn misplaced_super(&mut self, node: &SyntaxNode) -> Option<Type> {
        let ecj = self.syms().ecj;
        let interface = self.cx.info.is_interface();
        if !interface && !self.is_static {
            return None;
        }
        let at = self.span_of(node);
        let shown = "super".to_string();
        if ecj {
            let key = match self.is_static {
                true => messages::NON_STATIC_THIS,
                false => messages::SUPER_IN_INTERFACE,
            };
            self.error(key, at, &[shown]);
            return Some(Type::Error);
        }
        let mut class = Some(self.cx.class);
        let found = loop {
            let Some(c) = class else { break None };
            if !self.types().is_interface(c)
                && let Some(index) = self.cx.sources.class_index(c)
                && !self
                    .cx
                    .sources
                    .supers(self.model(), index)
                    .erroneous_superclass
            {
                break Some(c);
            }
            class = self.cx.sources.outer_class(self.model(), c);
        };
        let Some(class) = found else {
            let location = self.types().location(self.cx.class);
            self.error(messages::CANT_RESOLVE_VAR, at, &[shown, location]);
            return Some(Type::Error);
        };
        self.error(messages::NON_STATIC_THIS, at, &[shown]);
        let info = self.model().complete(class).ok();
        Some(
            info.and_then(|i| i.superclass.clone())
                .unwrap_or(Type::Error),
        )
    }

    pub(crate) fn qualified_super(
        &mut self,
        c: ClassId,
        s: &ast::SuperExpr,
    ) -> Option<QualifiedSuper> {
        let dot = token_of(s.syntax(), |k| k == DOT)
            .map(|t| t.text_range().start())
            .unwrap_or_else(|| start(s.syntax()));
        let at = self.span_at(dot, s.syntax());
        let shown = self.types().class_symbol(c);
        let super_arg = ["super".to_string()];
        if self.syms().ecj && self.types().is_interface(c) {
            return self.ecj_interface_super(c, s);
        }
        if !self.types().is_interface(c) {
            if c == self.cx.class {
                if self.is_static {
                    let at = self.this_at(s.syntax());
                    self.error(messages::NON_STATIC_THIS, at, &super_arg);
                    return None;
                }
                if self.ecj_early_qualified_super(s) {
                    return None;
                }
                if self.in_prologue && !self.early_super_select(s.syntax()) {
                    self.error(messages::CANT_REF_BEFORE_CTOR_CALLED, at, &super_arg);
                    return None;
                }
                return Some(QualifiedSuper::Class(c, self.cx.this_type.clone()));
            }
            if let Some((ty, available)) = self.outer_level_this(c) {
                if !available {
                    let at = self.this_at(s.syntax());
                    self.error(messages::NON_STATIC_THIS, at, &super_arg);
                    return None;
                }
                return Some(QualifiedSuper::Class(c, ty));
            }
        } else if !self.is_static
            && let Some(iface) = self
                .cx
                .info
                .interfaces
                .iter()
                .find(|t| t.class_id() == Some(c))
                .cloned()
        {
            let redundant = self
                .cx
                .info
                .superclass_id()
                .into_iter()
                .chain(self.cx.info.interfaces.iter().filter_map(Type::class_id))
                .find(|&i| i != c && self.types().is_subclass(i, c));
            if let Some(i) = redundant {
                let other = self.types().class_symbol(i);
                self.error(
                    messages::ILLEGAL_DEFAULT_SUPER_CALL_REDUNDANT,
                    at,
                    &[shown, other],
                );
                return None;
            }
            if self.in_prologue && !self.early_super_select(s.syntax()) {
                self.error(messages::CANT_REF_BEFORE_CTOR_CALLED, at, &super_arg);
                return None;
            }
            return Some(QualifiedSuper::Interface(c, iface));
        }
        let at = if self.syms().ecj {
            self.span_of(s.syntax())
        } else {
            at
        };
        self.error(messages::NOT_ENCL_CLASS, at, &[shown]);
        None
    }

    pub(crate) fn javac_mref_arg_fails(&mut self, cargs: &crate::infer::CallArgs) -> bool {
        for node in cargs.poly.iter().flatten() {
            if let ast::Expr::MethodRef(m) = crate::lambda::strip_parens(node) {
                let mark = self.diags.len();
                let found_mark = crate::find::mark();
                let nested_mark = self.cx.nested.borrow().len();
                let saved_bindings = self.take_bindings();
                let failed = self.javac_recover_mref(&m);
                self.diags.truncate(mark);
                crate::find::truncate(found_mark);
                self.cx.nested.borrow_mut().truncate(nested_mark);
                self.bindings = saved_bindings;
                if failed {
                    return true;
                }
            }
        }
        false
    }

    pub(crate) fn javac_recover_poly_args(&mut self, cargs: &crate::infer::CallArgs) {
        if self.cx.sources.options.ecj.active {
            return;
        }
        let formals = self.recover_formals.take();
        for (i, node) in cargs.poly.iter().enumerate() {
            let Some(node) = node else {
                continue;
            };
            self.recover_params = formals.as_ref().and_then(|f| {
                let mt = self.types().mt?;
                let formal = mt.remove_wildcards(f.get(i)?);
                Some(mt.find_descriptor_type(&formal).ok()?.params.to_vec())
            });
            self.javac_recover_poly_arg(node);
            self.recover_params = None;
        }
    }

    pub(crate) fn javac_recover_calls(&mut self, cargs: &crate::infer::CallArgs) {
        if self.syms().ecj {
            return;
        }
        for node in cargs.poly.iter().flatten() {
            if matches!(
                crate::lambda::strip_parens(node),
                ast::Expr::MethodCall(_) | ast::Expr::NewExpr(_) | ast::Expr::ConditionalExpr(_)
            ) {
                self.javac_recover_call(node);
            }
        }
    }

    #[cold]
    pub(crate) fn argument_errors_last(&mut self, list: Option<&ast::ArgList>, mark: usize) {
        let Some(list) = list.filter(|_| !self.syms().ecj && !self.speculative) else {
            return;
        };
        let calls: Vec<TextRange> = list
            .args()
            .filter(|a| match crate::lambda::strip_parens(a) {
                ast::Expr::MethodCall(c) => c.type_arguments().is_none(),
                ast::Expr::NewExpr(n) => crate::infer::new_is_diamond(&n),
                ast::Expr::ConditionalExpr(_) | ast::Expr::SwitchExpr(_) => true,
                _ => false,
            })
            .map(|a| a.syntax().text_range())
            .collect();
        let file = self.cx.file;
        let within = |d: &merapi_diag::Diagnostic, ranges: &[TextRange]| {
            d.primary.as_ref().is_some_and(|l| {
                let start = l.span.range.start();
                l.span.file == file && ranges.iter().any(|r| r.contains(start))
            })
        };
        let whole = [list.syntax().text_range()];
        let first = self.diags[..mark]
            .iter()
            .rposition(|d| !within(d, &whole))
            .map_or(0, |i| i + 1);
        if calls.is_empty() || first == mark {
            return;
        }
        let tail = self.diags.split_off(first);
        let mut moved = Vec::new();
        for (i, d) in tail.into_iter().enumerate() {
            match first + i < mark && within(&d, &calls) {
                true => moved.push(d),
                false => self.diags.push(d),
            }
        }
        self.diags.append(&mut moved);
    }

    pub(crate) fn javac_recover_mrefs(&mut self, cargs: &crate::infer::CallArgs) {
        for node in cargs.poly.iter().flatten() {
            if matches!(crate::lambda::strip_parens(node), ast::Expr::MethodRef(_)) {
                self.javac_recover_call(node);
            }
        }
    }

    fn javac_recover_call(&mut self, node: &ast::Expr) {
        if self.speculative {
            return;
        }
        let mark = self.diags.len();
        match crate::lambda::strip_parens(node) {
            ast::Expr::MethodRef(_) => self.javac_recover_poly_arg(node),
            ast::Expr::ConditionalExpr(_) => self.javac_recover_poly_arg(node),
            _ => {
                let _ = self.value(node);
            }
        }
        let new = self.diags.split_off(mark);
        for d in new {
            let known = self.diags.iter().any(|o| {
                let at = |d: &merapi_diag::Diagnostic| d.primary.as_ref().map(|l| l.span);
                o.key == d.key && at(o) == at(&d)
            });
            if d.severity == merapi_diag::Severity::Error && !known {
                self.diags.push(d);
            }
        }
    }

    fn javac_recover_poly_arg(&mut self, node: &ast::Expr) {
        {
            match crate::lambda::strip_parens(node) {
                ast::Expr::LambdaExpr(l) => {
                    let formals = self.recover_params.take();
                    self.recover_lambda_body(&l, formals.as_deref(), &Type::Error);
                }
                ast::Expr::MethodRef(m) => {
                    let saved_bindings = self.take_bindings();
                    let _ = self.javac_recover_mref(&m);
                    self.bindings = saved_bindings;
                }
                ast::Expr::ConditionalExpr(c) => {
                    let saved = self.take_bindings();
                    if let Some(cond) = c.condition() {
                        let _ = self.value(&cond);
                    }
                    let cb = self.take_bindings();
                    for (branch, ids) in [
                        (c.then_expr(), &cb.when_true),
                        (c.else_expr(), &cb.when_false),
                    ] {
                        let Some(branch) = branch else {
                            continue;
                        };
                        self.in_bindings(ids, |s| match crate::lambda::strip_parens(&branch) {
                            ast::Expr::LambdaExpr(_)
                            | ast::Expr::MethodRef(_)
                            | ast::Expr::ConditionalExpr(_) => s.javac_recover_poly_arg(&branch),
                            _ => {
                                let _ = s.value(&branch);
                            }
                        });
                    }
                    self.bindings = saved;
                }
                _ => self.javac_recover_call(node),
            }
        }
    }

    fn ecj_missing_selection(
        &self,
        selection: &Selection,
        cands: &[crate::resolve::Cand],
        args: &[Expr],
    ) -> Option<(usize, bool)> {
        if !self.syms().ecj || cands.len() < 2 || matches!(selection, Selection::None) {
            return None;
        }
        let model = self.model();
        let missing = |c: &crate::resolve::Cand| {
            c.params.iter().any(|p| {
                matches!(p, Type::Error) || crate::enter::mentions_unresolved_class(model, p)
            })
        };
        if matches!(selection, Selection::Found(i, _) if missing(&cands[*i])) {
            return None;
        }
        let fits = |a: &Expr, p: &Type| {
            matches!(p, Type::Error)
                || crate::enter::mentions_unresolved_class(model, p)
                || self.compatible(a, p, true)
        };
        let index = cands.iter().position(|c| {
            let fixed = c.params.len() == args.len();
            missing(c)
                && args.len() >= c.params.len()
                && c.bad_type_args.is_none()
                && (fixed && args.iter().zip(c.params.iter()).all(|(a, p)| fits(a, p))
                    || c.varargs
                        && args
                            .iter()
                            .enumerate()
                            .all(|(i, a)| c.vararg_param_ref(i).is_none_or(|p| fits(a, p))))
        })?;
        let exact = cands.iter().position(|c| {
            !missing(c)
                && c.params.len() == args.len()
                && args
                    .iter()
                    .zip(c.params.iter())
                    .all(|(a, p)| self.types().is_same_type(&a.ty, p))
        });
        Some(exact.map_or((index, false), |i| (i, true)))
    }

    fn ecj_declaring_symbol(&self, site: ClassId, owner: ClassId) -> String {
        match self.syms().ecj && site != owner {
            true => self.ecj_static_owner(&self.types().this_type(site), owner),
            false => self.types().class_symbol(site),
        }
    }

    fn ecj_undefined_texts(
        &self,
        site: &Type,
        class: ClassId,
        cargs: &crate::infer::CallArgs,
    ) -> (String, String) {
        let nodes: Vec<ast::Expr> = cargs
            .list
            .as_ref()
            .map(|l| l.args().collect())
            .unwrap_or_default();
        let captured = crate::attr::mentions_captured(site);
        let mut captures = 0u32;
        let shown = match captured {
            true => self.ecj_render_type_into(site, &mut captures, &mut Vec::new()),
            false => self.ecj_site_name(site, class),
        };
        let args: Vec<String> = cargs
            .exprs
            .iter()
            .enumerate()
            .map(|(i, a)| {
                if let Some(text) = cargs
                    .ecj_poly_text(i, false, &a.ty)
                    .or_else(|| nodes.get(i).and_then(|n| Self::ecj_poly_text(n, &a.ty)))
                {
                    return text;
                }
                let ty = match Self::ecj_expr_captures(a) {
                    true => self.ecj_direct_capture(&a.ty),
                    false => a.ty.clone(),
                };
                match crate::attr::mentions_captured(&ty) {
                    true => self.ecj_render_type_into(&ty, &mut captures, &mut Vec::new()),
                    false => self.types().display(&ty),
                }
            })
            .collect();
        (shown, args.join(", "))
    }

    fn ecj_compact(text: &str) -> String {
        let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        collapsed
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(crate) fn ecj_uninferred_text(node: &ast::Expr) -> Option<String> {
        let inner = crate::lambda::strip_parens(node);
        let mut text = inner.syntax().text().to_string();
        let start = inner.syntax().text_range().start();
        let mut lambdas: Vec<ast::LambdaExpr> = Vec::new();
        for lambda in inner
            .syntax()
            .descendants()
            .filter_map(ast::LambdaExpr::cast)
        {
            let range = lambda.syntax().text_range();
            let nested =
                |outer: &ast::LambdaExpr| outer.syntax().text_range().contains_range(range);
            if !lambdas.last().is_some_and(nested) {
                lambdas.push(lambda);
            }
        }
        for lambda in lambdas.into_iter().rev() {
            let range = lambda.syntax().text_range() - start;
            let body = match lambda.body_expr() {
                Some(body) => Some(Self::ecj_uninferred_text(&body)?),
                None => None,
            };
            let shown = Self::ecj_poly_text(&ast::Expr::LambdaExpr(lambda), &Type::Error)?;
            let shown = body.map_or(shown.clone(), |b| shown.replacen("{}", &b, 1));
            text.replace_range(std::ops::Range::<usize>::from(range), &shown);
        }
        Some(Self::ecj_compact(&text))
    }

    pub(crate) fn ecj_poly_text(node: &ast::Expr, ty: &Type) -> Option<String> {
        let mut e = node.clone();
        let mut parens = 0;
        while let ast::Expr::ParenExpr(p) = &e {
            let inner = p.expr()?;
            parens += 1;
            e = inner;
        }
        match &e {
            ast::Expr::LambdaExpr(l) => {
                let params: Vec<String> = l
                    .parameters()
                    .iter()
                    .map(|p| {
                        let name = p.name().map(|t| t.text().to_string()).unwrap_or_default();
                        let mut out = String::new();
                        if let Some(m) = p.modifiers() {
                            for k in m.keywords() {
                                out.push_str(k.text());
                                out.push(' ');
                            }
                            for a in m.annotations() {
                                out.push_str(&Self::ecj_compact(&a.syntax().to_string()));
                                out.push(' ');
                            }
                        }
                        match p.ty() {
                            Some(t) => {
                                out.push_str(&Self::ecj_compact(&t.syntax().to_string()));
                                if p.is_varargs() {
                                    out.push_str("...");
                                }
                                out.push(' ');
                            }
                            None => out.push_str("<no type> "),
                        }
                        out.push_str(&name);
                        out
                    })
                    .collect();
                Some(format!(
                    "{}({}) -> {{}}{}",
                    "(".repeat(parens),
                    params.join(", "),
                    ")".repeat(parens)
                ))
            }
            ast::Expr::MethodRef(m) => {
                let lhs = Self::ecj_compact(&m.qualifier()?.syntax().to_string());
                let targs = m
                    .type_arguments()
                    .map(|t| Self::ecj_compact(&t.syntax().to_string()))
                    .unwrap_or_default();
                let name = m.name()?.text().to_string();
                Some(format!("{lhs}::{targs}{name}"))
            }
            ast::Expr::ConditionalExpr(c) if matches!(ty, Type::Error) => {
                let branch = |e: Option<ast::Expr>| {
                    let e = e?;
                    if let ast::Expr::LambdaExpr(l) = crate::lambda::strip_parens(&e)
                        && let Some(body) = l.body_expr()
                    {
                        let head = Self::ecj_poly_text(&e, ty)?;
                        let body = Self::ecj_compact(&body.syntax().to_string());
                        return Some(head.replacen("{}", &body, 1));
                    }
                    Self::ecj_poly_text(&e, ty)
                        .or_else(|| Some(Self::ecj_compact(&e.syntax().to_string())))
                };
                Some(format!(
                    "({} ? {} : {})",
                    Self::ecj_compact(&c.condition()?.syntax().to_string()),
                    branch(c.then_expr())?,
                    branch(c.else_expr())?
                ))
            }
            ast::Expr::SwitchExpr(s) => Some(format!(
                "switch ({}) {{ ... }}",
                Self::ecj_compact(&s.selector()?.syntax().to_string())
            )),
            ast::Expr::CastExpr(c) if matches!(ty, Type::Error) => {
                let text = Self::ecj_compact(&c.ty()?.syntax().to_string());
                let base = text.split('<').next().unwrap_or(&text);
                let start = base.rfind('.').map_or(0, |i| i + 1);
                Some(text[start..].to_string())
            }
            _ => None,
        }
    }

    fn ecj_method_not_visible(
        &mut self,
        cand: &crate::resolve::Cand,
        receiver: Option<&Type>,
        name: &str,
        name_tok: &SyntaxToken,
    ) {
        let declaring = cand.method.map(|m| m.class).unwrap_or(cand.owner);
        let shown = match receiver {
            Some(ty) => self.ecj_owner_display(ty, declaring),
            None => self.ecj_short_type(&Type::class(declaring)),
        };
        let params = self.ecj_orig_params(cand);
        if let Some(m) = cand.method
            && cand.flags.contains(Flags::PRIVATE)
        {
            self.cx.sources.record_use(
                crate::unused::Used::Method(m),
                self.cx.file,
                name_tok.text_range().start(),
            );
        }
        let at = Span::new(self.cx.file, name_tok.text_range());
        self.error(
            messages::ECJ_METHOD_NOT_VISIBLE,
            at,
            &[shown, name.to_string(), params],
        );
    }

    fn ecj_early_super(&mut self, node: &SyntaxNode) -> bool {
        if !self.in_prologue
            || !self.cx.sources.options.ecj.active
            || (self.cx.sources.options.source < 25 && !in_ctor_call_args(node))
        {
            return false;
        }
        let at = self.span_of(node);
        self.error(
            messages::ECJ_EARLY_CONSTRUCTION_EXPR,
            at,
            &["super".to_string()],
        );
        if self.ecj_ctor_call_ref(node) {
            self.error(messages::ECJ_THIS_SUPER_IN_CTOR_CALL, at, &[]);
        }
        true
    }

    fn ecj_early_qualified_super(&mut self, s: &ast::SuperExpr) -> bool {
        if !self.in_prologue
            || !self.cx.sources.options.ecj.active
            || (self.cx.sources.options.source < 25 && !in_ctor_call_args(s.syntax()))
        {
            return false;
        }
        let at = self.span_of(s.syntax());
        if self.ecj_ctor_call_ref(s.syntax()) {
            self.error(messages::ECJ_THIS_SUPER_IN_CTOR_CALL, at, &[]);
        }
        let shown: String = s
            .syntax()
            .text()
            .to_string()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        self.error(messages::ECJ_EARLY_CONSTRUCTION_EXPR, at, &[shown]);
        true
    }

    fn ecj_interface_super(&mut self, c: ClassId, s: &ast::SuperExpr) -> Option<QualifiedSuper> {
        let at = self.span_of(s.syntax());
        let mut current = None;
        let mut bypassed = None;
        for t in self.cx.info.interfaces.clone() {
            let Some(i) = t.class_id() else { continue };
            if i == c {
                current = Some(t);
            } else if self.types().is_subclass(i, c) {
                bypassed = Some(i);
            }
        }
        if let Some(b) = bypassed {
            let shown = crate::unused::Short(self.model()).short_class(c);
            let direct = self.model().class_name(b).as_str().replace('/', ".");
            self.error(
                messages::ILLEGAL_DEFAULT_SUPER_CALL_REDUNDANT,
                at,
                &[shown, direct],
            );
            return None;
        }
        let Some(iface) = current else {
            let shown = self.types().class_symbol(c);
            self.error(messages::NOT_ENCL_CLASS, at, &[shown]);
            return None;
        };
        if self.ecj_early_qualified_super(s) {
            return None;
        }
        if self.in_prologue && !self.early_super_select(s.syntax()) {
            self.error(
                messages::CANT_REF_BEFORE_CTOR_CALLED,
                at,
                &["super".to_string()],
            );
            return None;
        }
        if self.is_static {
            self.error(messages::NON_STATIC_THIS, at, &["super".to_string()]);
        }
        Some(QualifiedSuper::Interface(c, iface))
    }

    fn overriding_default_elsewhere(&self, qualifier: ClassId, sym: MethodId) -> Option<ClassId> {
        let mt = self.types().mt?;
        let name = self.model().method(sym)?.name;
        let direct: Vec<ClassId> = self
            .cx
            .info
            .superclass_id()
            .into_iter()
            .chain(self.cx.info.interfaces.iter().filter_map(Type::class_id))
            .collect();
        for sup in direct {
            if sup == qualifier || !self.types().is_subclass(sup, sym.class) {
                continue;
            }
            let Ok(closure) = self.model().self_and_supertypes(sup) else {
                continue;
            };
            let mut found: Vec<MethodId> = Vec::new();
            for c in closure {
                let Ok(info) = self.model().complete(c) else {
                    continue;
                };
                for (i, m) in info.methods.iter().enumerate() {
                    let id = MethodId {
                        class: c,
                        index: i as u32,
                    };
                    if m.name == name
                        && !m.flags.contains(Flags::STATIC)
                        && (id == sym || mt.overrides(id, sym, c, true))
                    {
                        found.push(id);
                    }
                }
            }
            let head = found.iter().copied().find(|&a| {
                !found
                    .iter()
                    .any(|&b| b.class != a.class && self.types().is_subclass(b.class, a.class))
            });
            if let Some(h) = head
                && h != sym
            {
                return Some(sup);
            }
        }
        None
    }

    pub fn call(&mut self, mc: &ast::MethodCall) -> Expr {
        if !self.cx.sources.options.ecj.active {
            let saved = self.missing_lookup.take();
            let before = self.arg_missing;
            let mark = self.erroneous_calls.len();
            let from = self.diags.len();
            let mut out = self.call_inner(mc);
            if self.erroneous_calls.len() > mark {
                let range = mc.syntax().text_range();
                if self.erroneous_calls.drain(mark..).any(|r| r == range) {
                    out = Expr::error(out.pos);
                }
            }
            if self.missing_lookup.is_none() {
                self.missing_lookup = saved;
            } else {
                let speculative_arg =
                    mc.type_arguments().is_none() && Self::invocation_arg(mc.syntax());
                let keep = mc
                    .args()
                    .filter(|_| self.cx.sources.options.javac >= 26)
                    .map(|a| a.syntax().clone());
                self.finish_missing_lookup(saved, Some(out.pos), speculative_arg, keep.as_ref());
            }
            self.commit_arg_missing(before, mc.syntax());
            let silent = match &out.kind {
                ExprKind::Invoke { args, .. } => args.iter().any(Expr::is_error),
                _ => out.is_error(),
            };
            if silent && !self.speculative && !self.has_errors_since(from) {
                self.report_missing_in_call(mc);
            }
            return out;
        }
        let saved = self.ecj_site.take();
        let out = self.call_inner(mc);
        self.ecj_site = saved;
        out
    }

    #[inline]
    pub(crate) fn missing_value_class(&self, t: &Type) -> Option<ClassId> {
        let syms = self.syms();
        match t {
            Type::Class(c) if c.class == syms.string || c.class == syms.object => return None,
            Type::Class(_) => {}
            _ => return None,
        }
        let found = crate::enter::missing_top_class(self.model(), t);
        found.filter(|&c| {
            !self.cx.sources.is_unresolved_name(c) && !self.model().may_be_annotation_enum(c)
        })
    }

    fn appended_missing(&self, operand: &Expr) -> Option<ClassId> {
        if self.syms().ecj || !self.incomplete(&operand.ty) {
            return None;
        }
        let exact = matches!(
            operand.kind,
            ExprKind::Local(_) | ExprKind::New { .. } | ExprKind::CheckCast(_)
        );
        match exact {
            true => self.walks_missing(&operand.ty, &Type::Null),
            false => None,
        }
    }

    #[inline]
    pub(crate) fn walked_missing(&self) -> Option<ClassId> {
        let walked = merapi_types::take_walked();
        match walked.is_empty() {
            true => None,
            false => self.walked_missing_slow(&walked),
        }
    }

    #[cold]
    #[inline(never)]
    fn walked_missing_slow(&self, walked: &[ClassId]) -> Option<ClassId> {
        walked.iter().find_map(|&c| self.members_missing(c))
    }

    #[cold]
    pub(crate) fn missing_result(&mut self, class: ClassId, at: Span) -> Expr {
        let d = crate::enter::missing_class_file(self.model(), class, at);
        self.diags.push(d);
        Expr::error(at.range.start())
    }

    fn lambda_parameter_site(&mut self, receiver: &ast::Expr) -> Option<SyntaxNode> {
        let ast::Expr::NameExpr(name) = crate::lambda::strip_parens(receiver) else {
            return None;
        };
        let text = name.syntax().text().to_string();
        let mut lambdas = name.syntax().ancestors().filter_map(ast::LambdaExpr::cast);
        let lambda = lambdas.find(|l| {
            let named = |p: &ast::Parameter| p.name().is_some_and(|n| n.text() == text.trim());
            l.parameters().iter().any(|p| p.ty().is_none() && named(p))
        })?;
        let list = lambda.syntax().ancestors().find(|a| a.kind() == ARG_LIST)?;
        let call = ast::MethodCall::cast(list.parent()?)?;
        if let Some(target) = call.receiver()
            && let Resolved::Value(value) = self.call_receiver_qualifier(&target)
            && crate::enter::missing_class(self.model(), &value.ty).is_some()
        {
            return Some(call.syntax().clone());
        }
        Some(lambda.syntax().clone())
    }

    #[cold]
    fn report_missing_in_call(&mut self, mc: &ast::MethodCall) {
        let (Some(name), Some(receiver)) = (mc.name(), mc.receiver()) else {
            return;
        };
        let mut fork = self.fork();
        fork.speculative = true;
        let ty = match fork.call_receiver_qualifier(&receiver) {
            Resolved::Value(e) => e.ty,
            Resolved::Type(c) => Type::class(c),
            _ => return,
        };
        let model = self.model();
        let node = mc.syntax();
        let site = fork
            .lambda_parameter_site(&receiver)
            .unwrap_or_else(|| node.clone());
        let dots = site.children_with_tokens().filter(|e| e.kind() == DOT);
        let dot = dots.last().map(|d| d.text_range().start());
        let mut at = self.span_at(dot.unwrap_or(start(&site)), &site);
        let mut found = match &ty {
            Type::Class(c) if crate::enter::is_unresolved_class(model, c.class) => {
                if let ast::Expr::MethodCall(inner) = crate::lambda::strip_parens(&receiver)
                    && let Some(args) = inner.args()
                {
                    at = self.span_at(start(args.syntax()), inner.syntax());
                }
                Some(c.class)
            }
            _ => crate::enter::missing_class(model, &ty),
        };
        if found.is_none()
            && let Some(site) = self.types().erasure(&ty).class_id()
        {
            let (cands, _) = self.method_candidates_shared(&ty, site, name.text(), None);
            let mut params = cands.iter().flat_map(|c| c.params.iter());
            found = params.find_map(|p| crate::enter::missing_class(model, p));
        }
        if let Some(class) = found.filter(|&c| !self.cx.sources.is_unresolved_name(c)) {
            let d = crate::enter::missing_class_file(model, class, at);
            self.diags.push(d);
        }
    }

    #[inline]
    pub(crate) fn start_missing_lookup(
        &mut self,
        class: ClassId,
        field: Option<&str>,
        at: Span,
        receiver: Option<TextSize>,
    ) {
        let unchained = receiver.is_none() || self.last_missing.is_none();
        if unchained && crate::enter::hierarchy_complete(self.model(), class) {
            return;
        }
        if !(self.cx.sources.options.ecj.active || self.speculative || self.constant_only) {
            self.start_missing_lookup_slow(class, field, at, receiver);
        }
    }

    #[inline(never)]
    fn start_missing_lookup_slow(
        &mut self,
        class: ClassId,
        field: Option<&str>,
        at: Span,
        receiver: Option<TextSize>,
    ) {
        let model = self.model();
        if (receiver.is_none() || self.last_missing.is_none())
            && !crate::enter::is_binary_class(model, class)
        {
            return;
        }
        if crate::find::active() {
            return;
        }
        let mark = self.diags.len();
        if let Some(index) = receiver.and_then(|pos| self.last_missing_index(pos)) {
            self.missing_lookup = Some((mark, crate::attr::MissingLookup::Chain(index)));
            return;
        }
        let hierarchy = self.cx.sources.hierarchy_missing(model, class);
        if hierarchy.is_empty() {
            return;
        }
        let missing = match field {
            None => hierarchy,
            Some(name) => crate::enter::javac_field_lookup_missing(model, class, name),
        };
        if missing.is_empty() {
            return;
        }
        if let Some(index) = self.diags.iter().position(|d| {
            d.key == messages::CANT_ACCESS_MISSING_OUTER
                && d.primary.as_ref().is_some_and(|l| l.span == at)
        }) {
            self.missing_lookup = Some((mark, crate::attr::MissingLookup::Chain(index)));
            return;
        }
        if let Some(d) = crate::enter::missing_lookup_access(model, &missing, at) {
            self.missing_lookup = Some((mark, crate::attr::MissingLookup::New(Box::new(d))));
        }
    }

    #[inline]
    pub(crate) fn ecj_missing_lookup(
        &self,
        class: ClassId,
        node: &SyntaxNode,
        unit_start: bool,
        interfaces: bool,
    ) {
        if self.cx.sources.options.ecj.active {
            self.ecj_missing_lookup_slow(class, node, unit_start, interfaces);
        }
    }

    #[inline(never)]
    fn ecj_missing_lookup_slow(
        &self,
        class: ClassId,
        node: &SyntaxNode,
        unit_start: bool,
        interfaces: bool,
    ) {
        if self.speculative || self.constant_only || crate::find::active() {
            return;
        }
        let model = self.model();
        if self.cx.sources.hierarchy_missing(model, class).is_empty() {
            return;
        }
        let direct_interface = if interfaces {
            model.complete(class).ok().and_then(|info| {
                info.interfaces
                    .iter()
                    .filter_map(Type::class_id)
                    .find(|&i| crate::enter::is_unresolved_class(model, i))
            })
        } else {
            None
        };
        let Some((missing, referencing)) = direct_interface
            .map(|i| (i, class))
            .or_else(|| crate::enter::ecj_superclass_missing(model, class))
        else {
            return;
        };
        let range = crate::unused::trimmed_range(node);
        let at = if unit_start {
            Span::new(
                self.cx.file,
                TextRange::new(TextSize::from(0), TextSize::from(0)),
            )
        } else {
            Span::new(self.cx.file, range)
        };
        let order = (
            (1u64 << 60) | ((self.cx.scope.file_index as u64) << 32),
            crate::enter::ECJ_INDIRECT_RESOLUTION,
            TextSize::from(0),
            0,
            String::new(),
            range.start(),
        );
        let types = self.types();
        let mut d = merapi_diag::Diagnostic::error(messages::INDIRECTLY_REFERENCED_MISSING_TYPE);
        if referencing == class {
            d = d
                .arg(types.raw_class_name(missing))
                .arg(types.raw_class_name(referencing))
                .at(at);
        }
        self.cx.sources.ecj_indirect_first(missing, order, d);
    }

    #[inline]
    pub(crate) fn ecj_walk(&self, from: &Type, to: &Type, node: &SyntaxNode) {
        if let Type::Class(c) = from
            && self.syms().ecj
            && !crate::enter::hierarchy_complete(self.model(), c.class)
            && self.ecj_reaches_superclass(c.class, to)
        {
            self.ecj_missing_lookup(c.class, node, true, false);
        }
    }

    #[inline]
    pub(crate) fn ecj_walk_cast(&self, from: &Type, to: &Type, node: &SyntaxNode) {
        if let (Type::Class(a), Type::Class(b)) = (from, to)
            && self.syms().ecj
            && !(crate::enter::hierarchy_complete(self.model(), a.class)
                && crate::enter::hierarchy_complete(self.model(), b.class))
        {
            self.ecj_walk_cast_slow(from, to, node);
        }
    }

    #[cold]
    #[inline(never)]
    fn ecj_walk_cast_slow(&self, from: &Type, to: &Type, node: &SyntaxNode) {
        if from == to {
            return;
        }
        let (Type::Class(from), Type::Class(to)) = (from, to) else {
            return;
        };
        for c in [from.class, to.class] {
            if !crate::enter::hierarchy_complete(self.model(), c) {
                self.ecj_missing_lookup(c, node, true, false);
            }
        }
    }

    #[cold]
    fn ecj_reaches_superclass(&self, from: ClassId, to: &Type) -> bool {
        let Type::Class(to) = to else {
            return false;
        };
        if to.class == from || to.class == self.syms().object {
            return false;
        }
        let types = self.types();
        if !types.is_interface(to.class) {
            return true;
        }
        let model = self.model();
        !model.complete(from).is_ok_and(|info| {
            let mut direct = info.interfaces.iter().filter_map(Type::class_id);
            direct.any(|i| i == to.class || types.is_subclass(i, to.class))
        })
    }

    #[cold]
    fn ecj_walk_call(
        &self,
        cands: &[crate::resolve::Cand],
        cargs: &crate::infer::CallArgs,
        site: ClassId,
        receiver: Option<&Type>,
        node: &SyntaxNode,
    ) {
        let tolerated = cands.iter().any(|c| {
            let mut types = c.params.iter().chain(std::iter::once(&c.ret));
            types.any(|t| crate::enter::mentions_unresolved_class(self.model(), t))
        });
        if tolerated {
            return;
        }
        let exact = self.ecj_exact_method(cands, site, cargs);
        if receiver.is_some_and(|r| !exact || matches!(r, Type::TypeVar(_))) {
            self.ecj_missing_lookup(site, node, false, false);
        }
        if !exact {
            self.ecj_walk_arguments(cands, &cargs.exprs, node, receiver.is_none());
        }
    }

    fn ecj_walk_arguments(
        &self,
        cands: &[crate::resolve::Cand],
        args: &[Expr],
        node: &SyntaxNode,
        unit_start: bool,
    ) {
        for (i, a) in args.iter().enumerate() {
            let Type::Class(c) = &a.ty else {
                continue;
            };
            if crate::enter::hierarchy_complete(self.model(), c.class) {
                continue;
            }
            let walked = cands.iter().any(|cand| {
                cand.params.len() == args.len()
                    && self.ecj_reaches_superclass(c.class, &cand.params[i])
            });
            if walked {
                self.ecj_missing_lookup(c.class, node, unit_start, false);
            }
        }
    }

    pub(crate) fn ecj_missing_functional(&self, pt: &Type, node: &SyntaxNode) -> bool {
        let Type::Class(c) = pt else {
            return false;
        };
        let model = self.model();
        if !self.syms().ecj || crate::enter::hierarchy_complete(model, c.class) {
            return false;
        }
        let missing = model.complete(c.class).ok().is_some_and(|info| {
            info.is_interface()
                && info
                    .interfaces
                    .iter()
                    .filter_map(Type::class_id)
                    .any(|i| crate::enter::is_unresolved_class(model, i))
        });
        if missing {
            self.ecj_missing_lookup(c.class, node, true, true);
        }
        missing
    }

    #[inline]
    pub(crate) fn ecj_missing_field(&self, class: ClassId, name: &str, node: &SyntaxNode) {
        if self.cx.sources.options.ecj.active
            && !crate::enter::hierarchy_complete(self.model(), class)
        {
            self.ecj_missing_field_slow(class, name, node);
        }
    }

    #[inline(never)]
    fn ecj_missing_field_slow(&self, class: ClassId, name: &str, node: &SyntaxNode) {
        let name = merapi_span::Symbol::intern(name);
        let model = self.model();
        let declared = model.complete(class).is_ok_and(|i| {
            i.fields
                .iter()
                .any(|f| f.name == name && !self.ecj_unresolved_type(&f.ty))
        });
        if !declared {
            self.ecj_missing_lookup(class, node, false, true);
        }
    }

    pub(crate) fn ecj_unresolved_type(&self, ty: &Type) -> bool {
        self.syms().ecj && crate::enter::mentions_unresolved_class(self.model(), ty)
    }

    fn ecj_exact_method(
        &self,
        cands: &[crate::resolve::Cand],
        site: ClassId,
        args: &crate::infer::CallArgs,
    ) -> bool {
        let model = self.model();
        !args.has_poly()
            && cands.iter().any(|c| {
                c.owner == site
                    && !c.flags.contains(Flags::BRIDGE)
                    && !(c.flags.contains(Flags::ABSTRACT) && !c.thrown.is_empty())
                    && c.method
                        .and_then(|m| model.method(m))
                        .is_some_and(|m| m.type_params.is_empty())
                    && c.params.len() == args.exprs.len()
                    && c.params.iter().zip(&args.exprs).all(|(p, e)| *p == e.ty)
            })
    }

    pub(crate) fn finish_missing_lookup(
        &mut self,
        saved: Option<(usize, crate::attr::MissingLookup)>,
        result: Option<TextSize>,
        speculative_arg: bool,
        keep: Option<&SyntaxNode>,
    ) {
        let Some((mark, lookup)) = std::mem::replace(&mut self.missing_lookup, saved) else {
            return;
        };
        let file = self.cx.file;
        let mut region = self.diags.split_off(mark.min(self.diags.len()));
        for d in &mut region {
            d.region = true;
        }
        let source = self.lambda_var_source();
        if let Some(keep) = keep {
            for d in &mut region {
                d.recovered = d.primary.as_ref().is_some_and(|l| {
                    l.span.file == file
                        && keep.text_range().contains_range(l.span.range)
                        && Self::recovered_arg_diag(keep, l.span.range, source)
                });
            }
        }
        let index = match lookup {
            crate::attr::MissingLookup::New(mut d) => {
                d.fallback.extend(region);
                d.repeat = speculative_arg;
                if speculative_arg {
                    self.arg_missing += 1;
                }
                self.diags.push(*d);
                self.diags.len() - 1
            }
            crate::attr::MissingLookup::Chain(index) => {
                self.diags[index].fallback.extend(region);
                index
            }
        };
        let span = self.diags[index].primary.as_ref().map(|l| l.span);
        self.last_missing = result.map(|pos| (pos, index, span));
    }

    fn recovered_arg_diag(args: &SyntaxNode, range: TextRange, source: u32) -> bool {
        let start = match args.covering_element(range) {
            rowan::NodeOrToken::Node(n) => n,
            rowan::NodeOrToken::Token(t) => match t.parent() {
                Some(p) => p,
                None => return true,
            },
        };
        let path: Vec<SyntaxNode> = start.ancestors().take_while(|n| n != args).collect();
        for (i, n) in path.iter().enumerate() {
            let Some(lambda) = ast::LambdaExpr::cast(n.clone()) else {
                continue;
            };
            if !crate::lambda::is_implicit(&lambda, source) {
                continue;
            }
            let unit = match i {
                0 => continue,
                1 => &path[0],
                _ if path[i - 1].kind() == BLOCK => &path[i - 2],
                _ => &path[i - 1],
            };
            let names: Vec<String> = lambda
                .parameters()
                .iter()
                .filter_map(|p| p.name().map(|t| t.text().to_string()))
                .collect();
            let uses_param = unit
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .any(|t| t.kind() == IDENT && names.iter().any(|n| n == t.text()));
            if uses_param {
                return false;
            }
        }
        true
    }

    #[inline]
    pub(crate) fn commit_arg_missing(&mut self, before: usize, node: &SyntaxNode) {
        if self.arg_missing > before {
            self.commit_arg_missing_slow(node);
        }
    }

    #[inline(never)]
    fn commit_arg_missing_slow(&mut self, node: &SyntaxNode) {
        if !Self::invocation_arg(node) {
            let at = self.span_of(node);
            self.diags
                .push(merapi_diag::Diagnostic::error(messages::CANT_ACCESS_MISSING_OUTER).at(at));
        }
    }

    pub(crate) fn invocation_arg(node: &SyntaxNode) -> bool {
        node.ancestors()
            .skip(1)
            .find(|a| a.kind() != PAREN_EXPR)
            .is_some_and(|a| a.kind() == ARG_LIST)
    }

    fn add_abstract_bound(
        &self,
        i: usize,
        f: crate::resolve::Cand,
        cands: &mut [crate::resolve::Cand],
        merges: &mut Vec<(usize, Vec<crate::resolve::Cand>)>,
    ) {
        let types = self.types();
        let known = merges.iter().position(|(at, _)| *at == i);
        let listed: Vec<ClassId> = match known {
            Some(at) => merges[at].1.iter().map(|c| c.owner).collect(),
            None => vec![cands[i].owner],
        };
        if listed.iter().all(|&o| types.is_subclass(o, f.owner)) {
            return;
        }
        if listed.iter().all(|&o| types.is_subclass(f.owner, o)) {
            merges.retain(|(at, _)| *at != i);
            cands[i] = f;
            return;
        }
        let thrown = self.merge_thrown(&cands[i], &f);
        match known {
            Some(at) => merges[at].1.push(f),
            None => merges.push((i, vec![f, cands[i].clone()])),
        }
        cands[i].thrown = thrown.into_boxed_slice();
    }

    fn merge_abstract_bounds(
        &self,
        site: &Type,
        i: usize,
        list: Vec<crate::resolve::Cand>,
        cands: &mut crate::resolve::CandidateVec,
    ) {
        let ids: Option<Vec<merapi_model::MethodId>> = list.iter().map(|c| c.method).collect();
        let (Some(mt), Some(ids)) = (self.types().mt, ids) else {
            return;
        };
        let merged = mt.merged_abstract(&ids, site);
        let thrown = std::mem::take(&mut cands[i].thrown);
        if let Some(id) = merged {
            if let Some(found) = list.iter().find(|c| c.method == Some(id)) {
                let mut found = found.clone();
                found.thrown = self.merge_all_thrown(site, &found, &list);
                cands[i] = found;
            } else {
                cands[i].thrown = thrown;
            }
            return;
        }
        let mut list = list.into_iter();
        if let (Some(mut second), Some(mut first)) = (list.next(), list.next()) {
            first.unmerged = true;
            second.unmerged = true;
            cands[i] = first;
            cands.push(second);
            for mut other in list {
                other.unmerged = true;
                cands.push(other);
            }
        }
        cands[i].thrown = thrown;
    }

    fn ecj_concrete_object_method(
        &self,
        cand: &crate::resolve::Cand,
        site: ClassId,
    ) -> Option<crate::resolve::Cand> {
        if !self.types().is_interface(cand.owner) || self.types().is_interface(site) {
            return None;
        }
        self.intersection_object_method(cand)
    }

    fn intersection_object_method(
        &self,
        cand: &crate::resolve::Cand,
    ) -> Option<crate::resolve::Cand> {
        let object = self.syms().object;
        let ty = Type::class(object);
        let (cands, _) = self.method_candidates(&ty, object, cand.name.as_str(), None);
        cands
            .iter()
            .find(|c| {
                c.params == cand.params
                    && c.flags.contains(Flags::PUBLIC)
                    && !c.flags.contains(Flags::ABSTRACT)
            })
            .cloned()
    }

    #[inline]
    fn arguments_first(&mut self, from: usize, receiver_end: usize) {
        if from < receiver_end
            && receiver_end < self.diags.len()
            && !self.syms().ecj
            && self.missing_lookup.is_none()
            && self.last_missing.is_none()
        {
            let (at, len) = self.deferred_args;
            let end = match at + len == self.diags.len() && at >= receiver_end {
                true => at,
                false => self.diags.len(),
            };
            self.diags[from..end].rotate_left(receiver_end - from);
        }
    }

    #[cold]
    fn receiver_error_args(&mut self, list: Option<ast::ArgList>, from: usize) {
        let receiver_end = self.diags.len();
        if self.syms().ecj {
            let _ = self.args(list);
            return;
        }
        let mut deferred = Vec::new();
        for arg in list.iter().flat_map(|l| l.args()) {
            match self.is_deferred_arg(&arg) {
                true => deferred.push(arg),
                false => {
                    let _ = self.value(&arg);
                }
            }
        }
        self.arguments_first(from, receiver_end);
        for arg in &deferred {
            match crate::lambda::strip_parens(arg) {
                ast::Expr::LambdaExpr(_)
                | ast::Expr::MethodRef(_)
                | ast::Expr::ConditionalExpr(_) => self.javac_recover_poly_arg(arg),
                _ => {
                    let _ = self.value(arg);
                }
            }
        }
    }

    pub(crate) fn drop_deferred_errors(&mut self, args: Option<ast::ArgList>) {
        for arg in args.iter().flat_map(|l| l.args()) {
            if self.is_deferred_arg(&arg) {
                let (file, range) = (self.cx.file, arg.syntax().text_range());
                self.diags.retain(|d| {
                    let at = d.primary.as_ref().map(|l| l.span);
                    !at.is_some_and(|s| s.file == file && range.contains_range(s.range))
                });
            }
        }
    }

    pub(crate) fn is_deferred_arg(&mut self, arg: &ast::Expr) -> bool {
        let mark = self.diags.len();
        let deferred = match crate::lambda::strip_parens(arg) {
            ast::Expr::LambdaExpr(_) | ast::Expr::MethodRef(_) => true,
            ast::Expr::ConditionalExpr(_) => true,
            ast::Expr::SwitchExpr(s) => self.switch_arg(&s).is_some_and(|(_, t)| t.is_some()),
            ast::Expr::MethodCall(c) => !c
                .syntax()
                .children()
                .any(|n| ast::TypeArguments::can_cast(n.kind())),
            ast::Expr::NewExpr(n) => crate::infer::new_is_diamond(&n),
            _ => false,
        };
        self.diags.truncate(mark);
        deferred
    }

    fn call_inner(&mut self, mc: &ast::MethodCall) -> Expr {
        let from = self.diags.len();
        let node = mc.syntax();
        let pos = pref(node);
        let Some(name_tok) = mc.name() else {
            return Expr::error(pos);
        };
        let name = ast::token_name(&name_tok);
        let args_node = mc.args();
        let type_args_node = mc.type_arguments();
        let ctx = self.take_call_context();
        let mut targ_annos: Vec<crate::annotate::TypeAnno> = Vec::new();
        let mut targ_names: Option<Vec<Option<String>>> = None;
        let targs = match type_args_node.clone() {
            Some(ta) => {
                let mut diags = Vec::new();
                let bare_primitive =
                    self.cx.sources.options.ecj.active && Self::targ_bare_primitive(&ta);
                let use_lenient = self.cx.sources.options.ecj.active && !bare_primitive;
                let resolved = if use_lenient {
                    self.scope.type_args_ecj_lenient(&ta, &mut diags)
                } else {
                    self.scope.type_args(&ta, &mut diags)
                };
                if bare_primitive {
                    diags.retain(|d| d.key == messages::TYPE_FOUND_REQ);
                }
                if self.cx.sources.options.ecj.active
                    && let Some(ts) = &resolved
                {
                    targ_names = Some(self.targ_missing_names(&ta, ts));
                }
                self.diags.extend(diags);
                if self.cx.sources.options.ecj.active
                    && let Some(resolved) = &resolved
                {
                    for (n, t) in ta.args().zip(resolved.iter()) {
                        self.deprecated_in(&n, t);
                        self.check_raw_type(t, n.syntax());
                    }
                }
                for (i, a) in ta.args().enumerate() {
                    let ty = resolved.as_ref().and_then(|ts| ts.get(i));
                    targ_annos.extend(
                        self.expr_type_annotations(a.syntax(), ty.unwrap_or(&Type::Error))
                            .into_iter()
                            .map(|(c, p, _)| (c, p, 0x49, i as u8)),
                    );
                }
                match resolved {
                    Some(t) => Some(t),
                    None => {
                        self.receiver_error_args(args_node.clone(), from);
                        return Expr::error(pos);
                    }
                }
            }
            None => None,
        };
        let receiver_node = mc.receiver();
        let at = match &receiver_node {
            None => self.span_at(name_tok.text_range().start(), node),
            Some(_) => {
                let dot = token_of(node, |k| k == DOT)
                    .map(|t| t.text_range().start())
                    .unwrap_or_else(|| name_tok.text_range().start());
                self.span_at(dot, node)
            }
        };
        enum Site {
            Implicit,
            Super,
            Type,
            Value(Expr),
        }
        let mut outer_super: Option<(ClassId, Type)> = None;
        let mut misplaced = None;
        let mut via_type_var = false;
        let mut bound_location: Option<String> = None;
        let mut intersection_members = false;
        let mut static_type_var: Option<TypeVarId> = None;
        let (site_class, mut site_ty, site) = match &receiver_node {
            None => (self.cx.class, self.cx.this_type.clone(), Site::Implicit),
            Some(ast::Expr::SuperExpr(s)) => {
                let qualified = match s.qualifier() {
                    Some(q) => match self.type_qualifier(&q) {
                        Resolved::Type(c) => match self.qualified_super(c, s) {
                            Some(QualifiedSuper::Class(c, ty)) => {
                                outer_super = Some((c, ty));
                                None
                            }
                            Some(QualifiedSuper::Interface(c, _)) => Some(c),
                            None => {
                                self.receiver_error_args(args_node.clone(), from);
                                return Expr::error(pos);
                            }
                        },
                        Resolved::TypeVar(_) => {
                            let at = self.this_at(s.syntax());
                            self.error(messages::CANT_DEREF_TYPE_VAR, at, &[]);
                            self.receiver_error_args(args_node.clone(), from);
                            return Expr::error(pos);
                        }
                        _ => {
                            self.receiver_error_args(args_node.clone(), from);
                            return Expr::error(pos);
                        }
                    },
                    None => {
                        misplaced = self.misplaced_super(s.syntax());
                        if let Some(Type::Error) = misplaced {
                            self.receiver_error_args(args_node.clone(), from);
                            return Expr::error(pos);
                        }
                        if self.ecj_early_super(s.syntax()) {
                            self.receiver_error_args(args_node.clone(), from);
                            return Expr::error(pos);
                        }
                        if misplaced.is_none() && self.in_prologue {
                            let at = self.span_of(s.syntax());
                            self.error(
                                messages::CANT_REF_BEFORE_CTOR_CALLED,
                                at,
                                &["super".to_string()],
                            );
                        }
                        None
                    }
                };
                match qualified {
                    Some(c) => {
                        let ty = self
                            .cx
                            .info
                            .interfaces
                            .iter()
                            .find(|t| t.class_id() == Some(c))
                            .cloned()
                            .unwrap_or_else(|| Type::class(c));
                        (c, ty, Site::Super)
                    }
                    None if outer_super.is_none()
                        && misplaced.is_none()
                        && self.erroneous_superclass() =>
                    {
                        self.super_not_found(s.syntax());
                        self.receiver_error_args(args_node.clone(), from);
                        return Expr::error(pos);
                    }
                    None => {
                        let sup = match &outer_super {
                            Some((c, _)) => self
                                .model()
                                .complete(*c)
                                .ok()
                                .and_then(|i| i.superclass.clone()),
                            None => misplaced
                                .clone()
                                .or_else(|| self.cx.info.superclass.clone()),
                        };
                        match sup {
                            Some(ty) => match ty.class_id() {
                                Some(c) => (c, ty, Site::Super),
                                None => return Expr::error(pos),
                            },
                            None => return Expr::error(pos),
                        }
                    }
                }
            }
            Some(r) => match self.visible_receiver(r, |attr| attr.call_receiver_qualifier(r)) {
                Resolved::Type(c) => (c, Type::class(c), Site::Type),
                Resolved::TypeVar(v) => {
                    via_type_var = true;
                    static_type_var = Some(v);
                    if !self.cx.sources.options.ecj.active {
                        bound_location = self.upper_intersection(&Type::TypeVar(v)).map(|t| {
                            format!("bound of type variable {}", self.types().display(&t))
                        });
                    }
                    let bounds = self.type_var_bound_classes(v);
                    let c = bounds
                        .iter()
                        .copied()
                        .find(|&b| {
                            self.model()
                                .methods_named(b, &name)
                                .is_ok_and(|m| !m.is_empty())
                        })
                        .unwrap_or(bounds[0]);
                    (c, Type::class(c), Site::Type)
                }
                Resolved::Value(v) => match &v.ty {
                    Type::Class(c) => (c.class, v.ty.clone(), Site::Value(v)),
                    Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_) => {
                        via_type_var = !self.cx.sources.options.ecj.active
                            && matches!(v.ty, Type::TypeVar(_) | Type::Captured(_));
                        intersection_members =
                            via_type_var && self.upper_intersection(&v.ty).is_some();
                        match self.types().erasure(&v.ty).class_id() {
                            Some(c) => (c, v.ty.clone(), Site::Value(v)),
                            None if matches!(
                                &v.ty,
                                Type::Captured(c) if matches!(c.upper(), Type::Array(_))
                            ) =>
                            {
                                if name == "clone"
                                    && !self.syms().ecj
                                    && args_node.as_ref().is_none_or(|a| a.args().next().is_none())
                                {
                                    let array = crate::resolve::array_bounded_site(v);
                                    let mut clone = self.array_clone(array, pos);
                                    clone.ty = self.syms().object_type();
                                    return clone;
                                }
                                (self.syms().object, v.ty.clone(), Site::Value(v))
                            }
                            None => return Expr::error(pos),
                        }
                    }
                    Type::Array(_) => {
                        if name == "clone"
                            && args_node.as_ref().is_none_or(|a| a.args().next().is_none())
                        {
                            if !self.site_type_accessible(&v.ty) {
                                let args = ["clone()".to_string(), "Array".to_string()];
                                self.error(messages::NOT_DEF_ACCESS_CLASS_INTF, at, &args);
                                return Expr::error(pos);
                            }
                            if let Some(receiver) = &receiver_node {
                                self.ecj_array_clone_cast(receiver);
                            }
                            return self.array_clone(v, pos);
                        }
                        (self.syms().object, v.ty.clone(), Site::Value(v))
                    }
                    Type::Primitive(p) if !self.cx.sources.options.ecj.active => {
                        let args = [p.keyword().to_string(), format!("{name}()")];
                        self.error(messages::CANT_DEREF, at, &args);
                        self.receiver_error_args(args_node.clone(), from);
                        return Expr::error(pos);
                    }
                    Type::Null | Type::Primitive(_) if self.cx.sources.options.ecj.active => {
                        let receiver = self.display(&v.ty);
                        let from = self.diags.len();
                        let args = self.args(args_node.clone());
                        if self.has_errors_since(from) && args.iter().any(Expr::is_error) {
                            return Expr::error(pos);
                        }
                        let nodes = args_node.iter().flat_map(|a| a.args());
                        let shown: Vec<String> = nodes
                            .zip(&args)
                            .map(|(e, a)| match a.is_error() {
                                true => Self::ecj_poly_text(&e, &a.ty)
                                    .unwrap_or_else(|| self.deferred_display(&e)),
                                false => self.ecj_captured_types(std::slice::from_ref(&a.ty)),
                            })
                            .collect();
                        let at = Span::new(self.cx.file, crate::unused::trimmed_range(node));
                        let shown = format!("{name}({})", shown.join(", "));
                        self.error(messages::CANT_DEREF, at, &[receiver, shown]);
                        return Expr::error(pos);
                    }
                    Type::Null => {
                        let shown = [self.display(&Type::Null), format!("{name}()")];
                        if self.syms().ecj {
                            self.receiver_error_args(args_node.clone(), from);
                            self.error(messages::CANT_DEREF, at, &shown);
                        } else {
                            self.error(messages::CANT_DEREF, at, &shown);
                            self.receiver_error_args(args_node.clone(), from);
                        }
                        return Expr::error(pos);
                    }
                    _ => {
                        self.receiver_error_args(args_node.clone(), from);
                        return Expr::error(pos);
                    }
                },
                _ => {
                    self.receiver_error_args(args_node.clone(), from);
                    return Expr::error(pos);
                }
            },
        };
        let receiver_end = self.diags.len();
        let mut cargs = self.call_args(args_node.clone());
        self.arguments_first(from, receiver_end);
        let deferred_args = self.deferred_args;
        let failed = !self.syms().ecj
            && self.classifying
            && (cargs.has_error() || self.branches_fail(&cargs));
        let tolerant = failed && self.erroneous_call == Some(node.text_range());
        if failed && !tolerant && !cargs.has_error() {
            return Expr::error(pos);
        }
        if !self.syms().ecj && cargs.has_error() && !tolerant {
            self.erroneous_calls.push(node.text_range());
        }
        if matches!(site, Site::Value(_) | Site::Type) {
            let receiver = match &site {
                Site::Value(v) => Some(v.pos),
                _ => None,
            };
            self.start_missing_lookup(site_class, None, at, receiver);
        }
        let prev_super = std::mem::replace(&mut self.select_super, matches!(site, Site::Super));
        let (mut cands, mut hidden) = match &site {
            Site::Value(v) => {
                let (cands, hidden, captured) = self.method_candidates_at_shared(
                    v.pos,
                    crate::resolve::CAPTURE_RECEIVER,
                    &site_ty,
                    site_class,
                    &name,
                    targs.as_deref(),
                );
                site_ty = captured;
                (cands, hidden)
            }
            _ => self.method_candidates_shared(&site_ty, site_class, &name, targs.as_deref()),
        };
        if self.syms().ecj
            && self.class_header
            && matches!(site, Site::Implicit)
            && site_class == self.cx.class
        {
            cands.clear();
            hidden = None;
        }
        if !(self.syms().ecj || self.speculative || self.constant_only)
            && self.missing_lookup.is_none()
            && cargs
                .exprs
                .iter()
                .any(|a| matches!(a.ty, Type::Null) || self.incomplete(&a.ty))
            && let Some(class) = self.missing_argument(&cands, &cargs.exprs)
        {
            let at = match site {
                Site::Value(_) | Site::Type => at,
                _ => self.span_at(start(node), node),
            };
            let d = crate::enter::missing_class_file(self.model(), class, at);
            self.missing_lookup = Some((
                self.diags.len(),
                crate::attr::MissingLookup::New(Box::new(d)),
            ));
        }
        self.select_super = prev_super;
        let mut site_class = site_class;
        let mut site = site;
        let mut outer_level = None;
        if cands.is_empty() && matches!(site, Site::Implicit) {
            for level in self.cx.outers.clone() {
                let (found, h) = self.method_candidates_shared(
                    &level.this_type,
                    level.class,
                    &name,
                    targs.as_deref(),
                );
                if !found.is_empty() || h.is_some() {
                    cands = found;
                    hidden = h;
                    site_class = level.class;
                    site_ty = level.this_type.clone();
                    outer_level = Some(level);
                    break;
                }
            }
        }
        let bounded_site = self.syms().ecj
            && match &site {
                Site::Value(v) => {
                    matches!(
                        v.ty,
                        Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_)
                    )
                }
                _ => static_type_var.is_some(),
            };
        if bound_location.is_some() || intersection_members || bounded_site {
            let types = self.types();
            let member = |c: &crate::resolve::Cand| {
                (bounded_site || !c.flags.contains(Flags::PRIVATE))
                    && !(c.is_static() && types.is_interface(c.owner))
            };
            if cands.iter().any(|c| !member(c)) {
                cands.retain(member);
            }
            if let Some(h) = &mut hidden {
                let filtered = h.cands.iter().any(|c| !member(c));
                if filtered {
                    Rc::make_mut(h).cands.retain(member);
                }
                if h.cands.is_empty() && (filtered || !bounded_site) {
                    hidden = None;
                }
            }
        }
        if let Site::Value(v) = &site
            && matches!(
                v.ty,
                Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_)
            )
        {
            let comps = self.receiver_components(&v.ty);
            let mut merges: Vec<(usize, Vec<crate::resolve::Cand>)> = Vec::new();
            let mut equivalents: Vec<usize> = Vec::new();
            for (i, b) in comps.iter().enumerate() {
                let Some(c) = self.types().erasure(b).class_id() else {
                    continue;
                };
                if c == site_class {
                    continue;
                }
                let (found, _, _) = self.method_candidates_at_shared(
                    v.pos,
                    crate::resolve::CAPTURE_RECEIVER + 1 + i as u32,
                    b,
                    c,
                    &name,
                    targs.as_deref(),
                );
                for f in found.iter() {
                    if intersection_members && f.flags.contains(Flags::PRIVATE)
                        || (intersection_members || bounded_site)
                            && f.is_static()
                            && self.types().is_interface(f.owner)
                    {
                        continue;
                    }
                    let erased: Vec<Type> =
                        f.params.iter().map(|p| self.types().erasure(p)).collect();
                    let dup = cands.iter().position(|x| {
                        x.params.len() == erased.len()
                            && x.params
                                .iter()
                                .zip(&erased)
                                .all(|(a, b)| self.types().erasure(a) == *b)
                            && (targs.is_none() || self.same_declared_params(&v.ty, x, f))
                            && !(x.flags.contains(Flags::ABSTRACT)
                                && f.flags.contains(Flags::ABSTRACT)
                                && self.method_tvars(x.method).is_empty()
                                && self.method_tvars(f.method).is_empty()
                                && self
                                    .one_more_specific((f.owner, &f.params), (x.owner, &x.params)))
                    });
                    equivalents.extend(dup);
                    match dup {
                        None => {
                            let mut f = f.clone();
                            f.via = Some(c);
                            cands.push(f);
                        }
                        Some(i)
                            if cands[i].flags.contains(Flags::ABSTRACT)
                                && f.flags.contains(Flags::ABSTRACT) =>
                        {
                            let mut f = f.clone();
                            f.via = Some(c);
                            self.add_abstract_bound(i, f, &mut cands, &mut merges);
                        }
                        Some(i) if comps.len() == 2 => {
                            self.limit_thrown_by_default(&mut cands[i], f)
                        }
                        Some(_) => {}
                    }
                }
            }
            for (i, list) in merges {
                self.merge_abstract_bounds(&v.ty, i, list, &mut cands);
            }
            for i in equivalents {
                cands[i].equivalents = true;
            }
        }
        let mut via_static_import = false;
        if cands.is_empty() && matches!(site, Site::Implicit) {
            let scope = self
                .cx
                .sources
                .scope(self.model(), self.cx.scope.file_index);
            let sym = merapi_span::Symbol::intern(&name);
            let single: Vec<ClassId> = scope
                .static_single
                .iter()
                .filter(|(_, n)| *n == sym)
                .map(|(c, _)| *c)
                .collect();
            let file = &self.cx.sources.files[self.cx.scope.file_index];
            let importing = self
                .model()
                .lookup_package(file.module, file.package.as_str());
            let mut on_demand_classes = scope.static_on_demand.clone();
            if !self.syms().ecj {
                let mut seen = Vec::new();
                on_demand_classes.retain(|c| {
                    if seen.contains(c) {
                        false
                    } else {
                        seen.push(*c);
                        true
                    }
                });
                on_demand_classes.reverse();
            }
            for (on_demand, classes) in [(false, single), (true, on_demand_classes)] {
                for c in classes {
                    if !on_demand
                        && !self.cx.sources.static_import_valid(
                            self.model(),
                            self.cx.scope.file_index,
                            c,
                            sym,
                        )
                    {
                        continue;
                    }
                    let (found, h) =
                        self.method_candidates_shared(&Type::class(c), c, &name, targs.as_deref());
                    if !on_demand
                        && hidden.is_none()
                        && let Some(h) = h
                    {
                        hidden = Some(Rc::new(crate::resolve::HiddenCands {
                            flags: h.flags,
                            cands: Vec::new(),
                            ecj_first: None,
                        }));
                    }
                    for f in found.iter() {
                        let importable = f.flags.contains(Flags::PUBLIC)
                            || !f.flags.contains(Flags::PRIVATE)
                                && self.model().class_package(f.owner) == importing;
                        if !f.is_static()
                            || on_demand && !importable
                            || cands.iter().any(|x: &crate::resolve::Cand| {
                                x.method.is_some() && x.method == f.method
                            })
                        {
                            continue;
                        }
                        if !via_static_import {
                            site_class = c;
                            via_static_import = true;
                        }
                        let mut f = f.clone();
                        f.via = Some(c);
                        cands.push(f);
                    }
                }
                if via_static_import {
                    break;
                }
            }
        }
        if tolerant {
            return self.call_despite_errors(&site_ty, &cands, &cargs, targs.as_deref(), pos);
        }
        if cands.is_empty() && crate::enter::is_bad_class_file(self.model(), site_class) {
            if let Some(d) = crate::enter::bad_class_file(self.model(), site_class, at) {
                self.diags.push(d);
            }
            return Expr::error(pos);
        }
        if self.cx.sources.options.ecj.active
            && !cands.is_empty()
            && !cargs.has_poly()
            && let Some(cand) = self.ecj_hidden_applies(hidden.as_deref(), &cands, &cargs.exprs)
        {
            let receiver = match &site {
                Site::Value(v) => Some(v.ty.clone()),
                Site::Type => None,
                _ => Some(site_ty.clone()),
            };
            self.ecj_method_not_visible(&cand, receiver.as_ref(), &name, &name_tok);
            return Expr::error(pos);
        }
        if self.cx.sources.options.ecj.active {
            self.ecj_site = Some(match &site {
                Site::Value(v) => v.ty.clone(),
                Site::Type => Type::class(site_class),
                _ => site_ty.clone(),
            });
            let incomplete = |c: ClassId| !crate::enter::hierarchy_complete(self.model(), c);
            let walked = |a: &Expr| matches!(&a.ty, Type::Class(c) if incomplete(c.class));
            let called = matches!(site, Site::Value(_) | Site::Type);
            if called && incomplete(site_class) || cargs.exprs.iter().any(walked) {
                let receiver = called.then_some(match &site {
                    Site::Value(v) => &v.ty,
                    _ => &site_ty,
                });
                self.ecj_walk_call(&cands, &cargs, site_class, receiver, node);
            }
        }
        if cands.is_empty() {
            let ecj = self.cx.sources.options.ecj.active;
            let arg_nodes: Vec<ast::Expr> = cargs
                .list
                .as_ref()
                .map(|l| l.args().collect())
                .unwrap_or_default();
            let bad_arg = cargs
                .exprs
                .iter()
                .zip(&cargs.types)
                .enumerate()
                .any(|(i, (a, t))| {
                    !matches!(t, merapi_types::ArgType::Deferred(_))
                        && crate::enter::is_erroneous_type(self.model(), &a.ty)
                        && !(ecj
                            && arg_nodes.get(i).is_some_and(|n| {
                                matches!(crate::lambda::strip_parens(n), ast::Expr::CastExpr(_))
                            }))
                });
            let bad_targ = !ecj
                && targs.as_deref().is_some_and(|ts| {
                    ts.iter()
                        .any(|t| crate::enter::is_erroneous_type(self.model(), t))
                });
            if bad_arg || bad_targ {
                self.javac_recover_poly_args(&cargs);
                if ecj
                    && let Some(hidden) = &hidden
                    && let Some(cand) = hidden.ecj_first.as_ref().or(hidden.cands.first())
                    && let Some(m) = cand.method
                    && cand.flags.contains(Flags::PRIVATE)
                {
                    self.cx.sources.record_use(
                        crate::unused::Used::Method(m),
                        self.cx.file,
                        name_tok.text_range().start(),
                    );
                }
                return Expr::error(pos);
            }
            if let Some(hidden) = &hidden
                && let Some(class) = self.bad_param_access(
                    &hidden.cands,
                    &cargs.exprs,
                    &cargs.poly,
                    &cargs.types,
                    &name,
                    site_class,
                    at,
                    at,
                )
            {
                self.bad_arg_types.insert(pos, Type::class(class));
                self.javac_recover_poly_args(&cargs);
                return Expr::error(pos);
            }
            if let Some(hidden) = hidden {
                if self.report_hidden_only(
                    &hidden,
                    &site_ty,
                    &cargs,
                    targs.as_deref(),
                    &name,
                    site_class,
                    at,
                    false,
                ) {
                    return Expr::error(pos);
                }
                let flags = hidden.flags;
                let mut owner = self.types().class_symbol(site_class);
                let mut desc = format!("{name}({})", self.arg_list(&cargs.exprs));
                if !self.cx.sources.options.ecj.active
                    && let [cand] = hidden.cands.as_slice()
                    && let Some(info) = cand.method.and_then(|m| self.model().method(m))
                {
                    owner = self.types().class_symbol(cand.owner);
                    let varargs = info.is_varargs();
                    let params = self
                        .types()
                        .method_params(cand.method, &info.params, varargs);
                    let tvars = crate::check::type_params_prefix(self.types(), &info.type_params);
                    desc = format!("{tvars}{name}({params})");
                }
                let key = match &site {
                    Site::Value(v)
                        if !(if self.cx.sources.options.ecj.active {
                            self.receiver_type_accessible(&v.ty)
                        } else {
                            self.site_type_accessible(&v.ty)
                        }) =>
                    {
                        messages::NOT_DEF_ACCESS_CLASS_INTF
                    }
                    _ => Self::access_error_key(flags),
                };
                if self.cx.sources.options.ecj.active
                    && key != messages::NOT_DEF_ACCESS_CLASS_INTF
                    && let Some(cand) = hidden.ecj_first.as_ref().or(hidden.cands.first())
                {
                    let receiver = match &site {
                        Site::Value(v) => Some(v.ty.clone()),
                        Site::Type => None,
                        _ => Some(site_ty.clone()),
                    };
                    let shape = std::slice::from_ref(cand);
                    let applies = cargs.has_poly()
                        || matches!(self.select(shape, &cargs.exprs), Selection::Found(..));
                    self.ecj_method_not_visible(cand, receiver.as_ref(), &name, &name_tok);
                    if let Some(Type::Captured(c)) = &receiver
                        && matches!(c.upper(), Type::Array(_))
                    {
                        return Expr::new(ExprKind::Error, self.syms().object_type(), pos);
                    }
                    if !applies {
                        return Expr::error(pos);
                    }
                    return self.hidden_result(cand, &cargs, pos);
                }
                if key == messages::NOT_DEF_ACCESS_CLASS_INTF
                    && let Site::Value(v) = &site
                    && self.hidden_cast_receiver(v)
                {
                    return Expr::error(pos);
                }
                self.error(key, at, &[desc, owner]);
                let found = match self.select(&hidden.cands, &cargs.exprs) {
                    Selection::Found(i, _) if !cargs.has_poly() => hidden.cands.get(i),
                    _ => None,
                };
                if let Some(cand) = found {
                    return self.hidden_result(cand, &cargs, pos);
                }
            } else {
                if crate::enter::mentions_unresolved_class(self.model(), &site_ty)
                    || matches!(&site, Site::Value(v) if crate::enter::mentions_unresolved_class(self.model(), &v.ty))
                    || cargs
                        .exprs
                        .iter()
                        .any(|a| crate::enter::mentions_unresolved_class(self.model(), &a.ty))
                {
                    self.javac_recover_poly_args(&cargs);
                    return Expr::error(pos);
                }
                if !self.cx.sources.options.ecj.active && self.javac_mref_arg_fails(&cargs) {
                    self.javac_recover_poly_args(&cargs);
                    return Expr::error(pos);
                }
                let location = match &site {
                    Site::Value(v) => self.value_location(v, node),
                    _ if let Some(loc) = &bound_location => loc.clone(),
                    _ if receiver_node.is_none()
                        && self.cx.sources.class_index(site_class).is_some_and(|i| {
                            self.cx.sources.generic_location_type(i).is_some()
                        }) =>
                    {
                        self.cx.sources.site_location(self.cx.model, site_class)
                    }
                    _ => self.types().location(site_class),
                };
                let (simple, args_text) = if self.cx.sources.options.ecj.active {
                    let shown = match &site {
                        Site::Value(v) if matches!(v.ty, Type::Captured(_)) => &v.ty,
                        _ => &site_ty,
                    };
                    self.ecj_undefined_texts(shown, site_class, &cargs)
                } else {
                    let simple = self.ecj_site_name(&site_ty, site_class);
                    (simple, self.call_args_text(&cargs))
                };
                let shown_targs = targs
                    .as_deref()
                    .filter(|_| !self.syms().ecj)
                    .map(|ts| self.types().display_list(ts));
                if !self.cx.sources.options.ecj.active
                    && receiver_node
                        .as_ref()
                        .is_some_and(|r| crate::resolve::this_or_super(r.syntax()))
                {
                    self.error(
                        match shown_targs.is_some() {
                            true => messages::CANT_RESOLVE_GENERIC_METHOD_NO_LOCATION,
                            false => messages::CANT_RESOLVE_METHOD_NO_LOCATION,
                        },
                        at,
                        &[name.to_string(), args_text, shown_targs.unwrap_or_default()],
                    );
                } else {
                    self.error(
                        match shown_targs.is_some() {
                            true => messages::CANT_RESOLVE_GENERIC_METHOD,
                            false => messages::CANT_RESOLVE_METHOD,
                        },
                        if self.cx.sources.options.ecj.active {
                            Span::new(self.cx.file, name_tok.text_range())
                        } else {
                            at
                        },
                        &[
                            name.to_string(),
                            args_text,
                            location,
                            simple,
                            shown_targs.unwrap_or_default(),
                        ],
                    );
                }
            }
            self.javac_recover_poly_args(&cargs);
            return Expr::error(pos);
        }
        let ecj_active = self.cx.sources.options.ecj.active;
        let mut combined_storage: Vec<crate::resolve::Cand> = Vec::new();
        let mut skip_bad = false;
        if !ecj_active && let Some(h) = &hidden {
            let may_be_bad = h.cands.iter().any(|c| self.cand_may_be_bad(c))
                || cands
                    .iter()
                    .filter(|c| c.via.is_some())
                    .any(|c| self.cand_may_be_bad(c));
            if may_be_bad {
                combined_storage.extend(h.cands.iter().cloned());
                combined_storage.extend(cands.iter().filter(|c| c.via.is_some()).cloned());
            } else {
                skip_bad = true;
            }
        }
        if ecj_active
            && cands.iter().any(|c| c.unmerged)
            && !(matches!(site_ty, Type::Class(_)) && self.types().is_interface(site_class))
        {
            let kept = self.ecj_valid_abstracts(&site_ty, &cands, &cargs, targs.as_deref(), &ctx);
            if let Some(kept) = kept {
                *cands = kept;
            }
        }
        if ecj_active
            && let Some((declared, method)) = cands
                .iter()
                .find_map(|c| c.overridden_varargs.map(|m| (c.flags, m)))
            && self.only_varargs_fits(&site_ty, &cands, method, &cargs, targs.as_deref())
            && let Some(info) = self.model().method(method)
        {
            let mut cand = self.member_cand(&site_ty, method.class, info, targs.as_deref());
            cand.method = Some(method);
            if !declared.contains(Flags::ABSTRACT) {
                let shown = self.ecj_short_type(&self.types().this_type(method.class));
                let params = self.ecj_orig_params(&cand);
                self.error(
                    crate::ecj_messages::OVERRIDDEN_BY_INAPPLICABLE,
                    Span::new(self.cx.file, name_tok.text_range()),
                    &[name.to_string(), params, shown],
                );
                return Expr::error(pos);
            }
            *cands = vec![cand];
        }
        let diag_cands: &[crate::resolve::Cand] = if hidden.is_some() && !ecj_active {
            &combined_storage
        } else {
            &cands
        };
        let use_infer = self.types().mt.is_some()
            && (cargs.has_poly()
                || cands.iter().any(|c| c.infer)
                || targs
                    .as_deref()
                    .is_some_and(|t| self.compares_declared(&cands, t, &cargs.exprs)))
            || hidden.as_ref().is_some_and(|h| self.infers_hidden(h));
        let mut expected_saved = None;
        let (mut cand, phase, args, arg_unchecked): (
            std::borrow::Cow<'_, crate::resolve::Cand>,
            u8,
            Vec<Expr>,
            Option<bool>,
        ) = if use_infer {
            if !skip_bad
                && let Some(class) = self.bad_param_access(
                    diag_cands,
                    &cargs.exprs,
                    &cargs.poly,
                    &cargs.types,
                    &name,
                    site_class,
                    at,
                    at,
                )
            {
                self.bad_arg_types.insert(pos, Type::class(class));
                return Expr::error(pos);
            }
            self.ecj_decl_name = Some(Span::new(self.cx.file, name_tok.text_range()));
            if self.cx.sources.options.ecj.active {
                expected_saved = ctx.expected.clone();
            } else if hidden.is_some() {
                self.hidden_candidates.clone_from(&hidden);
            }
            match self.resolve_inferred(
                &site_ty,
                &cands,
                &mut cargs,
                targs.as_deref(),
                ctx,
                None,
                &name,
                site_class,
                at,
                self.span_at(pos, node),
            ) {
                crate::infer::Outcome::Selected(c, p) => {
                    (std::borrow::Cow::Owned(c), p, cargs.exprs, None)
                }
                crate::infer::Outcome::Partial(ty) => {
                    let receiver = match site {
                        Site::Value(v) => Some(v),
                        _ => None,
                    };
                    return pending_call(receiver, cargs.exprs, ty, pos);
                }
                crate::infer::Outcome::Failed => return Expr::error(pos),
            }
        } else {
            let args = cargs.exprs;
            if !skip_bad
                && let Some(class) = self.bad_param_access(
                    diag_cands,
                    &args,
                    &[],
                    &cargs.types,
                    &name,
                    site_class,
                    at,
                    at,
                )
            {
                self.bad_arg_types.insert(pos, Type::class(class));
                return Expr::error(pos);
            }
            if self.syms().ecj && args.iter().any(|a| matches!(a.ty, Type::Error)) {
                return Expr::error(pos);
            }
            let selection = self.select(&cands, &args);
            let selection = match self.ecj_missing_selection(&selection, &cands, &args) {
                Some((i, true)) => Selection::Found(i, 1),
                Some((i, false)) => {
                    let cargs = crate::infer::CallArgs::standalone(args);
                    let at = Span::new(self.cx.file, name_tok.text_range());
                    self.ecj_missing_parameter(&cands[i], &cargs, &name, false, at, None);
                    return Expr::error(pos);
                }
                None => selection,
            };
            let selection = if matches!(selection, Selection::None)
                && self.cx.sources.options.ecj.active
                && let Some(ts) = &targs
                && let Some(ns) = &targ_names
                && ns.iter().any(|n| n.is_some())
                && cands.iter().filter(|c| c.bad_type_args.is_some()).count() == 1
                && let Some(bad) = cands.iter().find(|c| c.bad_type_args.is_some())
                && bad.params.len() == args.len()
                && self.ecj_array_bound_accept(bad, &site_ty, ts)
            {
                Selection::Found(
                    cands
                        .iter()
                        .position(|c| c.bad_type_args.is_some())
                        .unwrap(),
                    1,
                )
            } else {
                selection
            };
            let (index, phase) = match selection {
                Selection::Found(i, p) => (i, p),
                Selection::Ambiguous(_, _) if args.iter().any(Expr::is_error) => {
                    return Expr::error(pos);
                }
                Selection::Ambiguous(a, b) => {
                    let (a, b) = (cands[a].clone(), cands[b].clone());
                    let _ = self.report_ambiguous_call(
                        &site_ty,
                        site_class,
                        [&a, &b],
                        &cargs.types,
                        targs.as_deref(),
                        &name,
                        at,
                    );
                    return Expr::error(pos);
                }
                Selection::None => {
                    if self.cx.sources.options.ecj.active
                        && let Some(ts) = &targs
                        && let Some(ns) = &targ_names
                        && cands.iter().filter(|c| c.bad_type_args.is_some()).count() == 1
                        && let Some(bad) = cands.iter().find(|c| c.bad_type_args.is_some())
                        && let Some((inferred, param, bound)) =
                            self.ecj_bound_mismatch(bad, &site_ty, ts, ns)
                    {
                        let at_name = Span::new(self.cx.file, name_tok.text_range());
                        let owner = self.ecj_bound_owner_display(bad.owner);
                        let orig = self.ecj_orig_params(bad);
                        let shown_args = self.ecj_invocation_args(&args);
                        self.error(
                            messages::BOUND_MISMATCH_METHOD,
                            at_name,
                            &[
                                name.to_string(),
                                orig,
                                owner,
                                shown_args,
                                inferred,
                                param,
                                bound,
                            ],
                        );
                        return Expr::error(pos);
                    }
                    if !args.iter().any(Expr::is_error)
                        && !crate::enter::is_erroneous_type(self.model(), &site_ty)
                        && !matches!(&site, Site::Value(v) if crate::enter::is_erroneous_type(self.model(), &v.ty))
                        && !targs.as_deref().is_some_and(|ts| {
                            ts.iter()
                                .any(|t| crate::enter::is_erroneous_type(self.model(), t))
                        })
                    {
                        let closest_info = if self.cx.sources.options.ecj.active && targs.is_none()
                        {
                            let arg_tys: Vec<Type> = args.iter().map(|a| a.ty.clone()).collect();
                            self.ecj_decl_closest(&cands, &arg_tys).and_then(|bi| {
                                self.ecj_decl_missing_info(
                                    &cands[bi],
                                    args.len(),
                                    false,
                                    false,
                                    false,
                                    false,
                                    true,
                                    false,
                                )
                                .map(|info| (cands[bi].owner, info))
                            })
                        } else {
                            None
                        };
                        if let Some((owner, (params, missing, _))) = closest_info {
                            let at_name = Span::new(self.cx.file, name_tok.text_range());
                            let owner = self.types().class_symbol(owner);
                            self.error(
                                messages::MISSING_TYPE_IN_METHOD,
                                at_name,
                                &[owner, name.to_string(), params, missing],
                            );
                        } else {
                            let hidden = hidden.as_deref();
                            let listed = self.with_hidden(&cands, hidden, &args);
                            let mark = self.diags.len();
                            self.report_inapplicable(&listed, &args, &name, site_class, at, false);
                            self.argument_errors_last(cargs.list.as_ref(), mark);
                        }
                    }
                    return Expr::error(pos);
                }
            };
            let mut cand = std::borrow::Cow::Borrowed(&cands[index]);
            if cand.infer {
                self.needs_inference(node, "generic method calls without explicit type arguments");
                return Expr::error(pos);
            }
            let arg_unchecked = args.iter().enumerate().any(|(i, a)| {
                if !a.ty.is_reference() {
                    return false;
                }
                if phase < 3 {
                    cand.params
                        .get(i)
                        .is_some_and(|p| p.is_reference() && self.is_unchecked_conversion(&a.ty, p))
                } else {
                    cand.vararg_param_ref(i)
                        .is_some_and(|p| p.is_reference() && self.is_unchecked_conversion(&a.ty, p))
                }
            });
            let unchecked = cand.unchecked_targs || arg_unchecked;
            if unchecked {
                let cand = cand.to_mut();
                cand.ret = self.types().erasure(&cand.ret);
                cand.thrown = cand
                    .thrown
                    .iter()
                    .map(|t| self.types().erasure(t))
                    .collect();
            }
            (cand, phase, args, Some(arg_unchecked))
        };
        if !ecj_active && let Some(class) = self.walked_missing() {
            let at = match mc.receiver() {
                Some(_) => at,
                None => self.span_at(start(node), node),
            };
            return self.missing_result(class, at);
        }
        if !ecj_active
            && cand.owner != self.cx.class
            && let Some(class) = self.missing_value_class(&cand.ret)
        {
            let at = self.span_at(pos, node);
            return self.missing_result(class, at);
        }
        if !ecj_active && !self.speculative && !self.constant_only && cand.owner != self.cx.class {
            for (param, arg) in cand.params.iter().zip(&args) {
                if let Some(class) = self.missing_value_class(param) {
                    if !matches!(arg.ty, Type::Null) {
                        return self.missing_result(class, at);
                    }
                    self.cx
                        .sources
                        .probe_binary_dependencies
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        let decl_missing = if self.cx.sources.options.ecj.active {
            self.ecj_decl_missing_info(
                &cand,
                args.len(),
                false,
                false,
                targs.is_some(),
                node.parent().is_some_and(|p| p.kind() == EXPR_STMT),
                false,
                false,
            )
        } else {
            None
        };
        let param_missing = decl_missing.as_ref().is_some_and(|(_, _, p)| *p);
        let mut missing_reported = false;
        if self.cx.sources.options.ecj.active
            && let Some(ts) = &targs
            && let Some(ns) = &targ_names
            && let Some((inferred, param, bound)) = self.ecj_bound_mismatch(&cand, &site_ty, ts, ns)
        {
            let at_name = Span::new(self.cx.file, name_tok.text_range());
            let owner = self.ecj_bound_owner_display(cand.owner);
            let orig = self.ecj_orig_params(&cand);
            let shown_args = self.ecj_invocation_args(&args);
            self.error(
                messages::BOUND_MISMATCH_METHOD,
                at_name,
                &[
                    name.to_string(),
                    orig,
                    owner,
                    shown_args,
                    inferred,
                    param,
                    bound,
                ],
            );
            return Expr::error(pos);
        }
        if self.cx.sources.options.ecj.active
            && let Some(ns) = &targ_names
            && let Some((params, missing)) = self.ecj_missing_type_info(
                &cand,
                ns,
                args.len(),
                MissingKind::Method,
                node.parent().is_some_and(|p| p.kind() == EXPR_STMT),
            )
        {
            let at_name = Span::new(self.cx.file, name_tok.text_range());
            let owner = self.ecj_owner_display(&site_ty, cand.owner);
            self.error(
                messages::MISSING_TYPE_IN_METHOD,
                at_name,
                &[owner, name.to_string(), params, missing],
            );
            missing_reported = true;
        }
        let inference_missing = if !missing_reported
            && use_infer
            && self.cx.sources.options.ecj.active
            && !self.ecj_declared_missing(&cand)
        {
            self.ecj_inference_missing_for(&cand, &args, expected_saved.as_ref())
        } else {
            None
        };
        if let Some(missing) = inference_missing {
            let at_name = Span::new(self.cx.file, name_tok.text_range());
            let owner = self.ecj_owner_display(&site_ty, cand.owner);
            let params = cand
                .method
                .map(|m| crate::unused::Short(self.model()).params(m))
                .unwrap_or_default();
            self.error(
                messages::MISSING_TYPE_FOR_INFERENCE,
                at_name,
                &[owner, name.to_string(), params, missing],
            );
        } else if !missing_reported && let Some((params, missing, _)) = decl_missing {
            let at_name = Span::new(self.cx.file, name_tok.text_range());
            let owner = self.ecj_owner_display(&site_ty, cand.owner);
            self.error(
                messages::MISSING_TYPE_IN_METHOD,
                at_name,
                &[owner, name.to_string(), params, missing],
            );
        }
        if via_type_var
            && (cand.flags.contains(Flags::PRIVATE)
                || cand.is_static()
                    && self.types().is_interface(cand.owner)
                    && (self.cx.sources.options.ecj.active || self.cx.sources.options.javac >= 26))
        {
            let args_text = self.arg_list(&args);
            if cand.flags.contains(Flags::PRIVATE) {
                let desc = format!("{name}({})", self.types().display_list(&cand.params));
                let owner = self.types().class_symbol(cand.owner);
                let key = match &site {
                    Site::Value(v)
                        if matches!(v.ty, Type::Captured(_))
                            || !self.site_type_accessible(&v.ty) =>
                    {
                        messages::NOT_DEF_ACCESS_CLASS_INTF
                    }
                    _ => messages::PRIVATE_ACCESS,
                };
                self.error(key, at, &[desc, owner]);
            } else {
                let location = match (&site, static_type_var) {
                    (Site::Value(v), _)
                        if !self.cx.sources.options.ecj.active
                            && !matches!(
                                v.kind,
                                ExprKind::Local(_)
                                    | ExprKind::Field { .. }
                                    | ExprKind::StaticField { .. }
                            ) =>
                    {
                        format!("bound of type variable {}", self.types().display(&v.ty))
                    }
                    (Site::Value(v), _) => self.value_location(v, node),
                    (_, Some(v)) if !self.cx.sources.options.ecj.active => format!(
                        "bound of type variable {}",
                        self.types().display(&Type::TypeVar(v))
                    ),
                    _ => self.types().location(site_class),
                };
                let simple = self.ecj_site_name(&site_ty, site_class);
                self.error(
                    messages::CANT_RESOLVE_METHOD,
                    if self.cx.sources.options.ecj.active {
                        Span::new(self.cx.file, name_tok.text_range())
                    } else {
                        at
                    },
                    &[name.to_string(), args_text, location, simple],
                );
            }
            if self.cx.sources.options.ecj.active {
                return Expr::error(pos);
            }
        }
        if let Site::Value(v) = &site
            && !cand.flags.contains(Flags::PRIVATE)
            && !(if self.cx.sources.options.ecj.active {
                self.receiver_type_accessible(&v.ty)
            } else {
                self.site_type_accessible(&v.ty)
            })
        {
            if self.hidden_cast_receiver(v) {
                return Expr::error(pos);
            }
            let desc = format!("{}({})", name, self.types().display_list(&cand.params));
            if self.cx.sources.options.ecj.active
                && let Some(r) = &receiver_node
            {
                let shown = self.ecj_site_name(&v.ty, site_class);
                let at = Span::new(self.cx.file, crate::unused::trimmed_range(r.syntax()));
                self.error(messages::NOT_DEF_ACCESS_CLASS_INTF, at, &[desc, shown]);
                return Expr::error(pos);
            }
            let owner = self.types().class_symbol(cand.owner);
            self.error(messages::NOT_DEF_ACCESS_CLASS_INTF, at, &[desc, owner]);
            return Expr::new(ExprKind::Error, cand.ret.clone(), pos);
        }
        if self.cx.sources.options.ecj.active {
            self.ecj_record_inferred(node, &cand, targs.is_some());
            self.ecj_call_casts(
                receiver_node.as_ref(),
                Some(&site_ty),
                pos,
                &name,
                targs.as_deref(),
                args_node.clone(),
                &cands,
                &cand,
                &args,
                &cargs.types,
            );
        }
        if !(self.cx.sources.options.ecj.active
            && self.ecj_decl_direct_param_missing(&cand, targs.is_some()))
        {
            let forced = match (&site, &receiver_node) {
                (Site::Value(v), Some(r)) => self.ecj_forced_to_be_raw(v, r.syntax()),
                _ => false,
            };
            if !forced {
                self.check_raw_call(&cand, node, deferred_args);
            }
        }
        let resource_site = match &site {
            Site::Value(v) => match v.kind {
                ExprKind::Local(id) => self.info[id.index()].kind == VarKind::Resource,
                ExprKind::Captured { frame, local, .. } => self.cx.outers.iter().any(|l| {
                    l.locals
                        .iter()
                        .any(|o| o.frame == frame && o.local == local && o.resource)
                }),
                _ => false,
            },
            _ => false,
        };
        if resource_site && name == "close" && cand.params.is_empty() {
            self.warn(
                "try",
                crate::lint_messages::TRY_EXPLICIT_CLOSE_CALL,
                at,
                &[],
            );
        }
        if self.cx.sources.options.ecj.active {
            if cand.is_static() {
                let non_static = matches!(site, Site::Value(_));
                let whole = Span::new(self.cx.file, crate::unused::trimmed_range(node));
                let view = match site {
                    Site::Implicit => None,
                    Site::Type => Some(self.types().this_type(site_class)),
                    Site::Value(_) | Site::Super => Some(site_ty.clone()),
                };
                if let Some(view) = view {
                    self.ecj_static_method(&cand, &view, non_static, whole);
                }
            }
        } else if cand.is_static() && matches!(site, Site::Value(_) | Site::Super) {
            self.lint_static_select("method", cand.owner, at);
        }
        self.check_deprecated_cand(&cand, at);
        if self.syms().ecj
            && cand.name.as_str() == "yield"
            && matches!(site, Site::Implicit)
            && self.cx.sources.options.source >= 14
        {
            let at = Span::new(self.cx.file, crate::unused::trimmed_range(node));
            self.error(merapi_syntax::messages::INVALID_YIELD, at, &[]);
        }
        if self.syms().ecj && cand.flags.contains(merapi_model::Flags::PREVIEW_API) {
            let member = Some((cand.name.as_str(), cand.descriptor.as_str()));
            let range = crate::unused::trimmed_range(node);
            self.ecj_preview_api(cand.flags, cand.owner, member, range);
        }
        if self.syms().ecj && (flagged(cand.flags) || self.ecj_restriction(cand.owner).is_some()) {
            let view = match site {
                Site::Type => None,
                Site::Implicit => Some(self.ecj_implicit_owner(cand.owner)),
                Site::Value(_) | Site::Super => Some(site_ty.clone()),
            };
            let tokens = node.children_with_tokens().filter_map(|e| e.into_token());
            let named = tokens.filter(|t| t.kind() == IDENT).last();
            let range = named.map_or(at.range, |t| t.text_range());
            let receiver = match site {
                Site::Value(_) | Site::Super => self.types().erasure(&site_ty).class_id(),
                Site::Type | Site::Implicit => Some(site_class),
            };
            if receiver == Some(cand.owner) {
                self.ecj_restricted_cand(&cand, view.as_ref(), range);
            }
            self.ecj_deprecated_cand(&cand, view.as_ref(), range);
        }
        if via_static_import {
            let sym = merapi_span::Symbol::intern(&name);
            if self.cx.sources.options.ecj.active {
                let mut classes: Vec<ClassId> = Vec::new();
                for c in &cands {
                    if let Some(v) = c.via
                        && !classes.contains(&v)
                    {
                        classes.push(v);
                    }
                }
                let import_class = cand.via.unwrap_or(site_class);
                if !classes.contains(&import_class) {
                    classes.push(import_class);
                }
                for c in classes {
                    self.cx
                        .sources
                        .record_static_import(self.cx.scope.file_index, c, sym);
                }
            } else {
                let import_class = cand.via.unwrap_or(site_class);
                self.cx
                    .sources
                    .record_static_import(self.cx.scope.file_index, import_class, sym);
            }
        }
        if cand.flags.contains(Flags::RESTRICTED) {
            let (desc, _) = self.method_desc(&cand);
            let owner = self.types().class_symbol(cand.owner);
            self.warn(
                "restricted",
                crate::lint_messages::RESTRICTED_METHOD,
                at,
                &[owner, desc],
            );
        }
        if self.syms().ecj {
            self.ecj_unlikely_argument(&cand, &site_ty, &args, args_node.as_ref());
            if self.cx.sources.options.ecj.unused_type_arguments && has_type_arguments(node) {
                self.ecj_unused_type_arguments(&cand, Some(&site_ty), node);
            }
        }
        let call_at = self.span_at(pos, node);
        self.check_call_args(
            &cand,
            phase,
            &args,
            args_node.clone(),
            crate::gattr::CallCtx {
                at: call_at,
                param_missing,
                site: Some(&site_ty),
                arg_unchecked,
            },
        );
        if cand.flags.contains(Flags::REQUIRES_IDENTITY) {
            self.identity_args(cand.method, cand.flags, &args, args_node.clone());
        }
        if targs.is_some() {
            self.validate_type_arguments(type_args_node.as_ref());
            self.identity_type_args(cand.method, type_args_node.clone(), targs.as_deref());
            if let (Some(ts), Some(m), Some(list)) = (&targs, cand.method, type_args_node.clone()) {
                self.record_call_type_args(&list, m.class, m, ts);
            }
        }
        if !self.speculative
            && !self.cx.sources.options.ecj.active
            && self.cx.sources.options.warn_on_access
            && (self.serializable_lambda || self.serializable_ctx)
        {
            let owner = cand.method.map(|m| m.class).unwrap_or(cand.owner);
            let lambda = self.serializable_lambda;
            let erased: Vec<Type> = cand
                .params
                .iter()
                .map(|p| self.types().erasure(p))
                .collect();
            let sig = format!("{}({})", name, self.types().display_list(&erased));
            self.warn_serializable_access(
                owner,
                &sig,
                cand.flags.contains(Flags::PUBLIC),
                at,
                lambda,
            );
        }
        let polymorphic = cand.flags.contains(Flags::SIGNATURE_POLYMORPHIC);
        let mut param_types = cand.translated_params(self.types(), Some(&site_ty));
        let args = if polymorphic {
            let (params, ret) = self.polymorphic_signature(&cand, &args, node);
            param_types = params.into();
            cand.to_mut().ret = ret;
            args
        } else {
            if self.inaccessible_varargs(&cand, phase, args_node.as_ref(), pos, None, &args) {
                return Expr::error(pos);
            }
            self.warn_inexact_varargs(&cand, phase, &args, args_node.as_ref());
            self.warn_unsafe_varargs_args(&cand, phase, &args);
            self.convert_args(&param_types, phase, args, pos)
        };
        let super_call = matches!(site, Site::Super);
        if super_call
            && self.cx.sources.options.ecj.super_invocation
            && self.lambda.is_none()
            && let crate::attr::OwnerDesc::Method {
                name: owner,
                params,
                ..
            } = self.owner
            && owner.as_str() == name
            && params.len() == cand.params.len()
            && std::iter::zip(params.iter(), cand.params.iter())
                .all(|(p, q)| self.ecj_same_parameter(p, q))
        {
            self.ecj_super_invocation = true;
        }
        if super_call
            && cand.flags.contains(Flags::ABSTRACT)
            && self.syms().ecj
            && let Some(inherited) = self.ecj_concrete_object_method(&cand, site_class)
        {
            *cand.to_mut() = inherited;
        }
        if super_call && cand.flags.contains(Flags::ABSTRACT) {
            let desc = format!("{}({})", name, self.types().display_list(&cand.params));
            let owner = self.types().class_symbol(cand.owner);
            self.error(
                messages::ABSTRACT_CANT_BE_ACCESSED_DIRECTLY,
                at,
                &["method".to_string(), desc, owner],
            );
            return Expr::error(pos);
        }
        if super_call
            && self.types().is_interface(site_class)
            && let Some(sym) = cand.method
            && let Some(sup) = self.overriding_default_elsewhere(site_class, sym)
        {
            let call_pos = token_of(node, |k| k == L_PAREN)
                .or_else(|| {
                    args_node
                        .as_ref()
                        .and_then(|a| token_of(a.syntax(), |k| k == L_PAREN))
                })
                .map_or(pos, |t| t.text_range().start());
            let at = self.span_at(call_pos, node);
            let desc = format!("{}({})", name, self.types().display_list(&cand.params));
            let shown = [
                self.types().class_symbol(site_class),
                desc,
                self.types().class_symbol(sup),
            ];
            self.error(messages::ILLEGAL_DEFAULT_SUPER_CALL_OVERRIDDEN, at, &shown);
        }
        if !self.syms().ecj
            && !super_call
            && let Site::Value(v) = &site
            && matches!(name.as_ref(), "equals" | "hashCode" | "toString")
            && self.types().is_interface(cand.owner)
            && self.intersection_site(&v.ty)
            && let Some(inherited) = self.intersection_object_method(&cand)
        {
            let ret = cand.ret.clone();
            *cand.to_mut() = inherited;
            cand.to_mut().ret = ret;
        }
        let merged = cand.equivalents || cand.inherited && !cand.thrown.is_empty();
        let choice = (merged && !self.syms().ecj).then(|| {
            let receiver = match &site {
                Site::Value(v) if self.intersection_site(&v.ty) => &v.ty,
                _ => &site_ty,
            };
            self.inherited_choice(receiver, site_class, &cand)
        });
        if let Some((m, throws)) = choice.flatten()
            && let Some(info) = self.model().method(m)
        {
            let bounded = matches!(&site, Site::Value(v) if self.intersection_site(&v.ty));
            let cand = cand.to_mut();
            cand.method = Some(m);
            cand.owner = m.class;
            cand.flags = info.flags;
            cand.descriptor = info.descriptor;
            cand.via = cand.via.or(bounded.then_some(m.class));
            if info.type_params.is_empty() {
                cand.thrown = throws.into_boxed_slice();
            }
        }
        if let Some(mut c) = cand.via {
            if !self.syms().ecj
                && let Site::Value(v) = &site
                && let Some(erased) = self.types().erasure(&v.ty).class_id()
            {
                let inherited = self.types().is_subclass(erased, cand.owner);
                c = if inherited { erased } else { cand.owner };
            }
            site_class = c;
            if let Site::Value(v) = site {
                let vpos = match ast::MethodCall::cast(node.clone()).and_then(|c| c.receiver()) {
                    Some(r @ ast::Expr::ParenExpr(_)) if !self.syms().ecj => start(r.syntax()),
                    _ => v.pos,
                };
                let mut cast = Expr::new(ExprKind::CheckCast(Box::new(v)), Type::class(c), vpos);
                cast.literal = !self.syms().ecj;
                site = Site::Value(cast);
            }
        }
        let object = self.syms().object;
        let object_member = cand.owner == object
            && self.types().is_interface(site_class)
            && (self.cx.sources.options.javac < INTERFACE_OBJECT_METHODS_SINCE
                || matches!(&site, Site::Value(v) if self.intersection_site(&v.ty)));
        let owner = if object_member { object } else { site_class };
        let (kind, mut member) = self.invoke_kind(&cand, owner, super_call);
        if outer_level.is_some()
            && cand.is_static()
            && !self.cx.sources.options.ecj.active
            && self.class_accessible_at_run_time(cand.owner)
        {
            member.owner = cand.owner;
            member.owner_is_interface = self.types().is_interface(cand.owner);
        }
        if polymorphic {
            member.descriptor = merapi_span::Symbol::intern(
                &merapi_model::types::method_descriptor(&param_types, &cand.ret, self.model()),
            );
        }
        self.record_call(node, &cand, false, targs.is_some());
        let is_static = cand.is_static();
        let mut ret = self.types().upper_bound(&cand.ret);
        if name == "getClass"
            && cand.params.is_empty()
            && cand.owner == self.syms().object
            && !is_static
        {
            let erased = self.types().erasure(&site_ty);
            ret = Type::parameterized(
                self.syms().class,
                vec![Type::Wildcard(Arc::new(merapi_model::Wildcard::Extends(
                    erased,
                )))],
                None,
            );
        }
        if is_static
            && matches!(site, Site::Value(_) | Site::Super)
            && self.types().is_interface(cand.owner)
        {
            let shown = self.types().class_symbol(cand.owner);
            let call_at = match self
                .syms()
                .ecj
                .then(|| crate::ecj_spans::method_name(node))
                .flatten()
            {
                Some(range) => Span::new(self.cx.file, range),
                None => self.span_at(pos, node),
            };
            self.error(
                messages::ILLEGAL_STATIC_INTF_METH_CALL,
                call_at,
                &[shown, name.to_string()],
            );
            return Expr::error(pos);
        }
        if is_static {
            if self.cx.sources.options.ecj.active {
                let keys = self.ecj_capture_keys(&ret);
                self.cx
                    .sources
                    .record_ecj_capture(self.cx.scope.file_index, u32::from(pos), &keys);
            }
            let thrown = match &mut cand {
                std::borrow::Cow::Owned(c) => std::mem::take(&mut c.thrown),
                std::borrow::Cow::Borrowed(c) => c.thrown.clone(),
            };
            let mut call = Expr::new(
                ExprKind::Invoke {
                    kind,
                    receiver: None,
                    method: member,
                    args,
                    thrown,
                    param_types,
                },
                ret.clone(),
                pos,
            );
            call.annos = targ_annos;
            return match site {
                Site::Value(v) => Expr::new(
                    ExprKind::Seq {
                        first: Box::new(v),
                        then: Box::new(call),
                    },
                    ret,
                    pos,
                ),
                Site::Super if outer_super.is_some() => {
                    let (class, _) = outer_super.unwrap();
                    Expr::new(
                        ExprKind::Seq {
                            first: Box::new(Expr::new(
                                ExprKind::OuterThis { class },
                                site_ty.clone(),
                                pos,
                            )),
                            then: Box::new(call),
                        },
                        ret,
                        pos,
                    )
                }
                _ => call,
            };
        }
        let receiver = match site {
            Site::Value(v) => v,
            Site::Type | Site::Implicit | Site::Super => {
                let explicit = matches!(site, Site::Type) || via_static_import;
                let ecj_iface_super = self.syms().ecj
                    && matches!(site, Site::Super)
                    && outer_super.is_none()
                    && self.types().is_interface(site_class);
                if explicit || (self.is_static && !ecj_iface_super && misplaced.is_none()) {
                    let (name, params) = self.declared_method_text(&cand);
                    let at = match site {
                        Site::Type if self.syms().ecj => {
                            Span::new(self.cx.file, crate::unused::trimmed_range(node))
                        }
                        _ => at,
                    };
                    let owner = self.ecj_declaring_symbol(site_class, cand.owner);
                    self.error(messages::NON_STATIC_METHOD, at, &[name, params, owner]);
                    if self.syms().ecj {
                        return Expr::error(pos);
                    }
                }
                if let Some((c, ty)) = &outer_super {
                    Expr::new(ExprKind::OuterThis { class: *c }, ty.clone(), pos)
                } else if let Some(level) = &outer_level {
                    if level.early {
                        let owner = self.types().class_display(level.class);
                        self.error(messages::NO_ENCL_INSTANCE_IN_SCOPE, at, &[owner]);
                        if self.cx.sources.options.ecj.active {
                            return Expr::error(pos);
                        }
                    } else if !level.instance {
                        let (name, params) = self.declared_method_text(&cand);
                        let owner = self.ecj_declaring_symbol(site_class, cand.owner);
                        self.error(messages::NON_STATIC_METHOD, at, &[name, params, owner]);
                        if self.syms().ecj {
                            return Expr::error(pos);
                        }
                    }
                    Expr::new(
                        ExprKind::OuterThis { class: level.class },
                        level.this_type.clone(),
                        pos,
                    )
                } else {
                    if self.in_prologue && matches!(site, Site::Implicit) {
                        if self.cx.sources.options.ecj.active && in_ctor_call_args(node) {
                            let at = Span::new(self.cx.file, name_tok.text_range());
                            self.error(messages::ECJ_INSTANCE_METHOD_IN_CTOR_CALL, at, &[]);
                        } else {
                            let (name, params) = self.declared_method_text(&cand);
                            let desc = format!("{name}({params})");
                            self.error(messages::CANT_REF_BEFORE_CTOR_CALLED, at, &[desc]);
                        }
                    }
                    Expr::new(ExprKind::This, self.cx.this_type.clone(), pos)
                }
            }
        };
        if self.cx.sources.options.ecj.active {
            let keys = self.ecj_capture_keys(&ret);
            self.cx
                .sources
                .record_ecj_capture(self.cx.scope.file_index, u32::from(pos), &keys);
        }
        let thrown = match &mut cand {
            std::borrow::Cow::Owned(c) => std::mem::take(&mut c.thrown),
            std::borrow::Cow::Borrowed(c) => c.thrown.clone(),
        };
        let mut out = Expr::new(
            ExprKind::Invoke {
                kind,
                receiver: Some(Box::new(receiver)),
                method: member,
                args,
                thrown,
                param_types,
            },
            ret,
            pos,
        );
        out.annos = targ_annos;
        out
    }

    pub(crate) fn erroneous_superclass(&self) -> bool {
        self.cx
            .sources
            .supers(self.model(), self.cx.index)
            .erroneous_superclass
    }

    fn super_not_found(&mut self, node: &SyntaxNode) {
        let at = self.span_of(node);
        let location = self.types().location(self.cx.class);
        self.error(
            messages::CANT_RESOLVE_VAR,
            at,
            &["super".to_string(), location],
        );
    }

    pub(crate) fn qualifier_needs_null_check(&self, outer: &ast::Expr, q: &Expr) -> bool {
        let mut inner = outer.clone();
        let mut parenthesized = false;
        while let ast::Expr::ParenExpr(p) = &inner {
            parenthesized = true;
            match p.expr() {
                Some(e) => inner = e,
                None => break,
            }
        }
        match &inner {
            ast::Expr::NewExpr(_) => parenthesized,
            ast::Expr::ThisExpr(t) => {
                if t.qualifier().is_some() {
                    matches!(q.kind, ExprKind::OuterThis { .. })
                } else {
                    parenthesized
                }
            }
            ast::Expr::SuperExpr(_) => matches!(q.kind, ExprKind::OuterThis { .. }),
            _ => true,
        }
    }

    fn superclass_ref(&self) -> Option<ast::ClassType> {
        let node = self.cx.sources.class_node(self.cx.index)?;
        let clause = ast::ClassDecl::cast(node)?.extends_clause()?;
        match clause.types().next()? {
            ast::Type::ClassType(c) => Some(c),
            _ => None,
        }
    }

    fn unqualified_superclass(&self) -> bool {
        self.superclass_ref()
            .is_some_and(|c| c.qualifier().is_none())
    }

    fn enclosing_type_of(&self, mt: &merapi_types::Types, inner: ClassId) -> Option<Type> {
        use merapi_model::Nesting;
        let model = self.model();
        if !self.cx.sources.has_outer_instance(model, inner)
            || !crate::generics::TypeOps::type_params(self.types(), inner).is_empty()
        {
            return None;
        }
        let Ok(Nesting::Member { outer }) = model.complete(inner).map(|i| i.nesting) else {
            return None;
        };
        let mut current = self.cx.class;
        for _ in 0..64 {
            current = match model.complete(current).map(|i| i.nesting) {
                Ok(Nesting::Member { outer }) => outer,
                Ok(Nesting::Local { enclosing } | Nesting::Anonymous { enclosing }) => enclosing,
                _ => return None,
            };
            let this = crate::generics::TypeOps::this_type(self.types(), current);
            if let Some(found) = mt.as_super(&this, outer) {
                return Some(found);
            }
        }
        None
    }

    fn superclass_enclosing_type(
        &self,
        mt: &merapi_types::Types,
        sup: &merapi_model::ClassType,
    ) -> Option<Type> {
        use merapi_model::Nesting;
        let model = self.model();
        let Ok(Nesting::Member { outer }) = model.complete(sup.class).map(|i| i.nesting) else {
            return None;
        };
        let this_type = |c| crate::generics::TypeOps::this_type(self.types(), c);
        if sup.args.is_empty()
            && !crate::generics::TypeOps::type_params(self.types(), sup.class).is_empty()
        {
            return Some(Type::class(outer));
        }
        if let Some(o) = &sup.outer
            && (self.syms().ecj
                || !matches!(o, Type::Class(c) if c.args.is_empty()
                    && c.outer.as_ref().is_none_or(|o| mt.is_raw(o))))
        {
            return Some(o.clone());
        }
        if !self.unqualified_superclass() {
            let simple = self.superclass_ref().and_then(|c| c.qualifier());
            let site = simple
                .filter(|q| q.qualifier().is_none() && !self.syms().ecj)
                .and_then(|_| self.enclosing_type_of(mt, outer));
            return Some(match (Type::class(outer), site) {
                (Type::Class(c), Some(o)) if c.args.is_empty() => {
                    Type::Class(std::sync::Arc::new(merapi_model::ClassType {
                        class: outer,
                        args: Box::default(),
                        outer: Some(o),
                        union: false,
                    }))
                }
                (raw, _) => raw,
            });
        }
        let mut current = self.cx.class;
        for _ in 0..64 {
            current = match model.complete(current).map(|i| i.nesting) {
                Ok(Nesting::Member { outer }) => outer,
                Ok(Nesting::Local { enclosing } | Nesting::Anonymous { enclosing }) => enclosing,
                _ => break,
            };
            if let Some(found) = mt.as_super(&this_type(current), outer) {
                return Some(match self.syms().ecj {
                    true => Type::class(outer),
                    false => found,
                });
            }
        }
        if self.syms().ecj && !sup.args.is_empty() {
            return Some(this_type(outer));
        }
        Some(Type::class(outer))
    }

    fn check_super_qualifier(&mut self, r: &ast::Expr, v: &Expr, sup: &merapi_model::ClassType) {
        let Some(mt) = self.types().mt else {
            return;
        };
        let Some(outer) = self.superclass_enclosing_type(mt, sup) else {
            return;
        };
        if v.is_error() || matches!(v.ty, Type::Null) || matches!(outer, Type::Error) {
            return;
        }
        let mut warner = merapi_types::Warner::new();
        let found = match self.syms().ecj {
            true => v.ty.clone(),
            false => mt.capture(&v.ty),
        };
        if mt.is_subtype(&found, &outer) {
            return;
        }
        let strict = !self.syms().ecj && self.cx.sources.options.javac >= 28;
        if !strict && mt.is_subtype_unchecked(&found, &outer, &mut warner) {
            self.warn_unchecked_assign(self.span_of(r.syntax()), &found, &outer);
            return;
        }
        let shown = [self.display(&found), self.display(&outer)];
        self.error(
            messages::INCOMPATIBLE_TYPES,
            self.span_of(r.syntax()),
            &shown,
        );
    }

    pub fn ctor_invocation(&mut self, mc: &ast::MethodCall) -> (Expr, bool) {
        let before = self.arg_missing;
        let out = self.ctor_invocation_inner(mc);
        self.commit_arg_missing(before, mc.syntax());
        out
    }

    fn ctor_invocation_inner(&mut self, mc: &ast::MethodCall) -> (Expr, bool) {
        let node = mc.syntax();
        let pos = pref(node);
        let is_this = mc.name().is_some_and(|t| t.kind() == THIS_KW);
        if self.ecj_canonical {
            return (Expr::error(pos), is_this);
        }
        let at = match node.parent().filter(|p| p.kind() == EXPR_STMT) {
            Some(stmt) if self.cx.sources.options.ecj.active => self.span_at(start(node), &stmt),
            _ if !is_this && mc.receiver().is_some() => {
                let dot = token_of(node, |k| k == DOT)
                    .map(|t| t.text_range().start())
                    .unwrap_or_else(|| start(node));
                self.span_at(dot, node)
            }
            _ => self.span_at(start(node), node),
        };
        let prologue = std::mem::replace(&mut self.in_prologue, true);
        if self.syms().ecj
            && is_this
            && let Some(r) = mc.receiver()
        {
            let at = Span::new(self.cx.file, crate::unused::trimmed_range(r.syntax()));
            let shown = crate::unused::Short(self.model()).raw_short(self.cx.class);
            self.error(messages::ILLEGAL_QUALIFIER_NOT_INNER, at, &[shown]);
            let _ = self.value(&r);
        }
        let cargs = self.call_args(mc.args());
        if !is_this && !self.syms().ecj && self.cx.class == self.syms().object {
            let shown = self.display(&self.cx.this_type);
            self.error(messages::NO_SUPERCLASS, at, &[shown]);
            self.in_prologue = prologue;
            return (Expr::error(pos), false);
        }
        let site = if is_this {
            Some((self.cx.class, self.cx.this_type.clone()))
        } else {
            self.cx
                .info
                .superclass
                .clone()
                .and_then(|t| t.class_id().map(|c| (c, t)))
        };
        let Some((site, site_ty)) = site.filter(|_| is_this || !self.erroneous_superclass()) else {
            if let Some(receiver) = mc.receiver() {
                let _ = self.value(&receiver);
            }
            self.in_prologue = prologue;
            return (Expr::error(pos), is_this);
        };
        if !is_this
            && let Some(index) = self.cx.sources.class_index(self.cx.class)
            && self.cx.sources.supers(self.model(), index).superclass_error
        {
            self.in_prologue = prologue;
            return (Expr::error(pos), is_this);
        }
        let prev = std::mem::replace(&mut self.select_super, true);
        let ctx = crate::infer::CallContext {
            expected: None,
            poly: false,
            forced: None,
            plain: false,
        };
        if self.enum_params.is_some() && !is_this {
            self.select_super = prev;
            self.in_prologue = prologue;
            self.error(messages::CALL_TO_SUPER_NOT_ALLOWED_IN_ENUM_CTOR, at, &[]);
            return (Expr::error(pos), is_this);
        }
        let Ok((targs, targ_annos)) = self.ctor_type_args(node) else {
            self.select_super = prev;
            self.in_prologue = prologue;
            return (Expr::error(pos), is_this);
        };
        self.ecj_decl_ctor = Some((
            true,
            node.parent()
                .and_then(|p| token_of(&p, |k| k == SEMICOLON))
                .filter(|semi| semi.text_range().start() >= node.text_range().end())
                .map(|semi| {
                    let r = crate::unused::trimmed_range(node);
                    let span_start = match mc.receiver() {
                        Some(recv) => start(recv.syntax()),
                        None => mc
                            .name()
                            .map(|t| t.text_range().start())
                            .unwrap_or_else(|| r.start()),
                    };
                    Span::new(
                        self.cx.file,
                        TextRange::new(span_start, semi.text_range().end()),
                    )
                }),
            false,
        ));
        if self.cx.sources.options.ecj.active
            && let Some(ts) = &targs
            && let Some(ta) = node.children().find_map(ast::TypeArguments::cast)
        {
            let names = self.targ_missing_names(&ta, ts);
            let span_start = match mc.receiver() {
                Some(r) => start(r.syntax()),
                None => mc
                    .name()
                    .map(|t| t.text_range().start())
                    .unwrap_or(at.range.start()),
            };
            let mut span_end = node.text_range().end();
            let mut anc = node.parent();
            while let Some(a) = anc {
                if a.kind() == EXPR_STMT {
                    span_end = crate::unused::trimmed_range(&a).end();
                    break;
                }
                anc = a.parent();
            }
            self.ecj_missing_ctor = Some((
                Span::new(self.cx.file, TextRange::new(span_start, span_end)),
                MissingKind::ExplicitCtor,
                names,
            ));
        }
        let mut call = self
            .resolve_ctor_call_typed(site, &site_ty, cargs, ctx, false, targs.as_deref(), pos, at)
            .0;
        call.annos = targ_annos;
        if targs.is_some() {
            let explicit = node.children().find_map(ast::TypeArguments::cast);
            self.validate_type_arguments(explicit.as_ref());
        }
        if is_this && !call.is_error() {
            self.prepend_enum_args(&mut call, pos);
        }
        self.select_super = prev;
        let ecj = self.syms().ecj;
        let has_outer_instance = self.cx.sources.has_outer_instance(self.model(), site);
        let has_enclosing_type = self.cx.sources.outer_class(self.model(), site).is_some();
        if !is_this && !ecj && mc.receiver().is_some() && !has_outer_instance {
            let qualifier_at = mc
                .receiver()
                .map(|r| Span::new(self.cx.file, crate::unused::trimmed_range(r.syntax())));
            let shown = self.types().class_symbol(site);
            let at = qualifier_at.map_or(at, |s| {
                Span::new(self.cx.file, TextRange::empty(s.range.end()))
            });
            self.error(messages::ILLEGAL_QUALIFIER_NOT_INNER, at, &[shown]);
        }
        let qualifier = match mc.receiver() {
            Some(r) if !is_this => {
                if ecj && !has_enclosing_type {
                    Some(Expr::error(pref(r.syntax())))
                } else {
                    let mark = self.diags.len();
                    let v = self.value(&r);
                    if matches!(v.ty, Type::Null) && !ecj && has_outer_instance {
                        let shown = self.display(&v.ty);
                        self.error(
                            messages::TYPE_FOUND_REQ_REFERENCE,
                            self.span_of(r.syntax()),
                            &[shown],
                        );
                    }
                    if let Type::Class(sup) = &site_ty
                        && (if ecj {
                            has_enclosing_type
                        } else {
                            has_outer_instance
                        })
                        && (!ecj || self.diags.len() == mark)
                    {
                        self.check_super_qualifier(&r, &v, sup);
                    }
                    if ecj && !has_outer_instance && self.diags.len() > mark {
                        None
                    } else if self.qualifier_needs_null_check(&r, &v) {
                        let ty = v.ty.clone();
                        Some(Expr::new(ExprKind::NullCheck(Box::new(v)), ty, pos))
                    } else {
                        Some(v)
                    }
                }
            }
            _ => None,
        };
        if !call.is_error() {
            let qualifier_at = mc
                .receiver()
                .map(|r| Span::new(self.cx.file, crate::unused::trimmed_range(r.syntax())));
            self.add_ctor_outer(&mut call, site, qualifier, qualifier_at, at, pos);
        }
        self.in_prologue = prologue;
        let calls_this = if self.syms().ecj && mc.receiver().is_some() {
            false
        } else {
            is_this
        };
        (call, calls_this)
    }

    fn ecj_decl_ast_names(
        &self,
        decl: &EcjDeclAsts,
        ty: &ast::Type,
        mvars: &[TypeVarId],
    ) -> Vec<String> {
        let Some(idx) = decl.scope_index else {
            return Vec::new();
        };
        let scope = self.cx.sources.type_scope(self.model(), idx);
        if matches!(scope.ecj_preserved_type(ty), Type::TypeVar(_)) {
            return Vec::new();
        }
        if let ast::Type::ClassType(ct) = ty
            && ct.qualifier().is_none()
            && ct.type_arguments().is_none()
            && let Some(name_tok) = ct.name()
        {
            let simple = ast::token_name(&name_tok);
            if mvars.iter().any(|v| {
                <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), *v)
                    .is_some_and(|info| info.name.as_str() == simple)
            }) {
                return Vec::new();
            }
        }
        let mut declared: Vec<String> = Vec::new();
        for v in mvars {
            if let Some(info) =
                <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), *v)
            {
                declared.push(info.name.as_str().to_string());
            }
        }
        scope
            .ecj_missing_type_names(ty)
            .0
            .iter()
            .map(|s| s.as_str().to_string())
            .filter(|s| !declared.iter().any(|d| d == s))
            .collect()
    }

    fn ecj_record_component_tys(&self, idx: usize) -> Vec<Option<ast::Type>> {
        match self.cx.sources.decl(idx) {
            Some(ast::TypeDecl::RecordDecl(d)) => d
                .header()
                .map(|h| h.components().map(|c| c.ty()).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn ecj_decl_asts(&self, cand: &crate::resolve::Cand) -> EcjDeclAsts {
        let Some(m) = cand.method else {
            return EcjDeclAsts::empty();
        };
        self.ecj_decl_asts_of(m)
    }

    fn ecj_decl_params(&self, out: &mut EcjDeclAsts, params: Option<ast::ParameterList>) {
        let Some(params) = params else {
            return;
        };
        for p in params.params() {
            out.params.push(p.ty());
            out.param_dims.push(p.dims());
            out.param_varargs.push(p.is_varargs());
        }
    }

    fn ecj_record_component_params(&self, idx: usize, out: &mut EcjDeclAsts) {
        out.params = self.ecj_record_component_tys(idx);
        out.param_dims = vec![0; out.params.len()];
        out.param_varargs = vec![false; out.params.len()];
    }

    fn ecj_decl_asts_of(&self, m: MethodId) -> EcjDeclAsts {
        let mut out = EcjDeclAsts::empty();
        let Some(idx) = self.cx.sources.class_index(m.class) else {
            return out;
        };
        out.scope_index = Some(idx);
        let Some(header) = self.cx.sources.header(self.model(), idx) else {
            return out;
        };
        let Some(source) = header.methods.get(m.index as usize) else {
            return out;
        };
        match source {
            crate::enter::MethodSource::Declared { member } => {
                match self.cx.sources.member(idx, *member) {
                    Some(ast::Member::MethodDecl(md)) => {
                        out.ret = md.return_type();
                        self.ecj_decl_params(&mut out, md.parameters());
                        out.thrown = md
                            .throws_clause()
                            .map(|t| t.types().map(Some).collect())
                            .unwrap_or_default();
                        if let Some(tps) = md.type_parameters() {
                            for tp in tps.params() {
                                if let Some(name_tok) = tp.name() {
                                    out.bounds.insert(
                                        ast::token_name(&name_tok).to_string(),
                                        tp.bounds(),
                                    );
                                }
                            }
                        }
                    }
                    Some(ast::Member::ConstructorDecl(cd)) => {
                        self.ecj_decl_params(&mut out, cd.parameters());
                        out.thrown = cd
                            .throws_clause()
                            .map(|t| t.types().map(Some).collect())
                            .unwrap_or_default();
                        if let Some(tps) = cd.type_parameters() {
                            for tp in tps.params() {
                                if let Some(name_tok) = tp.name() {
                                    out.bounds.insert(
                                        ast::token_name(&name_tok).to_string(),
                                        tp.bounds(),
                                    );
                                }
                            }
                        }
                    }
                    Some(ast::Member::CompactConstructorDecl(_)) => {
                        self.ecj_record_component_params(idx, &mut out);
                    }
                    _ => {}
                }
            }
            crate::enter::MethodSource::RecordCanonical => {
                self.ecj_record_component_params(idx, &mut out);
            }
            crate::enter::MethodSource::RecordAccessor { component } => {
                out.ret = self
                    .ecj_record_component_tys(idx)
                    .into_iter()
                    .nth(*component)
                    .flatten();
            }
            _ => {}
        }
        out
    }

    pub(crate) fn ecj_descriptor_qualified_param_invalid(&self, sam: MethodId) -> bool {
        let decl = self.ecj_decl_asts_of(sam);
        let Some(idx) = decl.scope_index else {
            return false;
        };
        let scope = self.cx.sources.type_scope(self.model(), idx);
        decl.params
            .iter()
            .flatten()
            .any(|p| self.ecj_qualified_param_invalid(p, &scope))
    }

    fn ecj_qualified_param_invalid(
        &self,
        ty: &ast::Type,
        scope: &crate::enter::TypeScope<'_>,
    ) -> bool {
        match ty {
            ast::Type::ClassType(ct) => {
                let mut chain_param = ct.type_arguments().is_some_and(|a| !a.is_diamond());
                let mut qualifier = ct.qualifier();
                while let Some(q) = qualifier {
                    if q.type_arguments().is_some_and(|a| !a.is_diamond()) {
                        chain_param = true;
                        break;
                    }
                    qualifier = q.qualifier();
                }
                if ct.qualifier().is_some() && chain_param {
                    let preserved = scope.ecj_preserved_type(&ast::Type::ClassType(ct.clone()));
                    if self.ecj_spine_unresolved(&preserved) {
                        return true;
                    }
                }
                if ct.qualifier().is_some_and(|q| {
                    self.ecj_qualified_param_invalid(&ast::Type::ClassType(q), scope)
                }) {
                    return true;
                }
                ct.type_arguments().is_some_and(|ta| {
                    ta.args()
                        .any(|a| self.ecj_qualified_param_invalid(&a, scope))
                })
            }
            ast::Type::ArrayType(at) => at
                .element()
                .is_some_and(|e| self.ecj_qualified_param_invalid(&e, scope)),
            ast::Type::WildcardType(w) => w
                .bound()
                .is_some_and(|b| self.ecj_qualified_param_invalid(&b, scope)),
            _ => false,
        }
    }

    fn ecj_spine_unresolved(&self, ty: &Type) -> bool {
        match ty {
            Type::Error => true,
            Type::Class(c) => {
                crate::enter::is_unresolved_class(self.model(), c.class)
                    || c.outer
                        .as_ref()
                        .is_some_and(|o| self.ecj_spine_unresolved(o))
            }
            Type::Array(e) => self.ecj_spine_unresolved(e),
            Type::Intersection(i) => i.components.iter().any(|c| self.ecj_spine_unresolved(c)),
            _ => false,
        }
    }

    fn ecj_decl_direct_param_missing(
        &self,
        cand: &crate::resolve::Cand,
        explicit_targs: bool,
    ) -> bool {
        let mvars: Vec<TypeVarId> = cand
            .method
            .and_then(|m| self.model().method(m))
            .map(|i| i.type_params.to_vec())
            .unwrap_or_default();
        cand.params.iter().any(|p| {
            let mut seen = HashSet::new();
            self.ecj_decl_presence(p, false, &mvars, explicit_targs, &mut seen, false)
        })
    }

    fn ecj_class_var_bound_names(&self, v: TypeVarId) -> Option<Vec<String>> {
        let info = <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), v)?;
        let merapi_model::TypeVarOwner::Class(class) = info.owner else {
            return None;
        };
        let idx = self.cx.sources.class_index(class)?;
        let params = self.cx.sources.decl_type_params(idx)?;
        let first = params
            .params()
            .nth(v.index as usize)?
            .bounds()
            .into_iter()
            .next()?;
        let mut decl = EcjDeclAsts::empty();
        decl.scope_index = Some(idx);
        let names = self.ecj_decl_ast_names(&decl, &first, &[]);
        (!names.is_empty()).then_some(names)
    }

    fn ecj_class_var_direct_bound_names(&self, v: TypeVarId) -> Option<Vec<String>> {
        let info = <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), v)?;
        let merapi_model::TypeVarOwner::Class(class) = info.owner else {
            return None;
        };
        let idx = self.cx.sources.class_index(class)?;
        let params = self.cx.sources.decl_type_params(idx)?;
        let first = params
            .params()
            .nth(v.index as usize)?
            .bounds()
            .into_iter()
            .next()?;
        if !matches!(
            self.cx
                .sources
                .type_scope(self.model(), idx)
                .ecj_preserved_type(&first),
            Type::Class(c) if crate::enter::is_unresolved_class(self.model(), c.class)
        ) {
            return None;
        }
        let mut decl = EcjDeclAsts::empty();
        decl.scope_index = Some(idx);
        let names = self.ecj_decl_ast_names(&decl, &first, &[]);
        (!names.is_empty()).then_some(names)
    }

    fn ecj_decl_presence(
        &self,
        ty: &Type,
        thrown: bool,
        mvars: &[TypeVarId],
        explicit: bool,
        seen: &mut HashSet<TypeVarId>,
        class_bounds: bool,
    ) -> bool {
        match ty {
            Type::Error => true,
            Type::Class(c) => {
                crate::enter::is_unresolved_class(self.model(), c.class)
                    || c.outer.as_ref().is_some_and(|o| {
                        self.ecj_decl_presence(o, thrown, mvars, explicit, seen, class_bounds)
                    })
                    || c.args.iter().any(|a| {
                        self.ecj_decl_presence(a, thrown, mvars, explicit, seen, class_bounds)
                    })
            }
            Type::Array(e) => {
                self.ecj_decl_presence(e, thrown, mvars, explicit, seen, class_bounds)
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    self.ecj_decl_presence(b, thrown, mvars, explicit, seen, class_bounds)
                }
                Wildcard::Unbounded => false,
            },
            Type::Intersection(i) => i
                .components
                .iter()
                .any(|c| self.ecj_decl_presence(c, thrown, mvars, explicit, seen, class_bounds)),
            Type::TypeVar(v) => {
                if class_bounds && !mvars.contains(v) {
                    return self.ecj_class_var_bound_names(*v).is_some();
                }
                !thrown
                    && !explicit
                    && mvars.contains(v)
                    && seen.insert(*v)
                    && <merapi_model::Model as merapi_model::TypeContext>::type_var(
                        self.model(),
                        *v,
                    )
                    .is_some_and(|info| {
                        info.bounds().any(|b| {
                            self.ecj_decl_presence(b, false, mvars, explicit, seen, class_bounds)
                        })
                    })
            }
            Type::Captured(c) => {
                if class_bounds && !c.is_fresh() {
                    let class_names = c.formal.and_then(|v| self.ecj_class_var_bound_names(v));
                    match &c.wildcard {
                        Wildcard::Extends(b) => {
                            class_names.is_some()
                                && self.ecj_decl_presence(
                                    b,
                                    thrown,
                                    mvars,
                                    explicit,
                                    seen,
                                    class_bounds,
                                )
                        }
                        Wildcard::Unbounded => class_names.is_some(),
                        Wildcard::Super(_) => c
                            .formal
                            .and_then(|v| self.ecj_class_var_direct_bound_names(v))
                            .is_some(),
                    }
                } else {
                    self.ecj_decl_presence(&c.lower, thrown, mvars, explicit, seen, class_bounds)
                        || match &c.wildcard {
                            Wildcard::Extends(b) | Wildcard::Super(b) => self.ecj_decl_presence(
                                b,
                                thrown,
                                mvars,
                                explicit,
                                seen,
                                class_bounds,
                            ),
                            Wildcard::Unbounded => false,
                        }
                }
            }
            _ => false,
        }
    }

    pub(crate) fn ecj_missing_type(&self, ty: &Type) -> bool {
        self.ecj_decl_presence(ty, false, &[], true, &mut HashSet::new(), false)
    }

    fn ecj_declared_missing(&self, cand: &crate::resolve::Cand) -> bool {
        let Some(m) = cand.method else {
            return false;
        };
        let Some(info) = self.model().method(m) else {
            return false;
        };
        let decl = self.ecj_decl_asts_of(m);
        info.params.iter().any(|p| self.ecj_missing_type(p))
            || self.ecj_missing_type(&info.ret)
            || info.throws.iter().any(|t| self.ecj_missing_type(t))
            || info.type_params.iter().any(|v| {
                self.ecj_decl_presence(
                    &Type::TypeVar(*v),
                    false,
                    &info.type_params,
                    false,
                    &mut HashSet::new(),
                    false,
                )
            })
            || decl.bounds.values().flatten().any(|b| {
                !self
                    .ecj_decl_ast_names(&decl, b, &info.type_params)
                    .is_empty()
            })
            || decl.thrown.iter().flatten().any(|t| {
                !self
                    .ecj_decl_ast_names(&decl, t, &info.type_params)
                    .is_empty()
            })
    }

    pub(crate) fn ecj_missing_display(
        &self,
        method: MethodId,
        param: Option<usize>,
        selected: &Type,
    ) -> Option<String> {
        if !self.ecj_missing_type(selected) {
            return None;
        }
        let decl = self.ecj_decl_asts_of(method);
        let ast_ty = match param {
            Some(i) => decl.params.get(i).cloned().flatten(),
            None => decl.ret.clone(),
        };
        let shown = match (ast_ty, decl.scope_index) {
            (Some(a), Some(idx)) => {
                let preserved = self
                    .cx
                    .sources
                    .type_scope(self.model(), idx)
                    .ecj_preserved_type(&a);
                if self.ecj_missing_type(&preserved) {
                    preserved
                } else {
                    selected.clone()
                }
            }
            _ => selected.clone(),
        };
        let text = self.ecj_short_type(&shown);
        (!text.is_empty()).then_some(text)
    }

    pub(crate) fn ecj_owner_display(&self, site: &Type, owner: ClassId) -> String {
        let ty = self
            .types()
            .as_super(site, owner)
            .unwrap_or_else(|| Type::class(owner));
        self.ecj_short_type(&ty)
    }

    pub(crate) fn ecj_captured_type(&self, t: &Type) -> String {
        let mut captures = 0u32;
        let mut seen: Vec<(String, u32)> = Vec::new();
        self.ecj_captured_type_into(t, &mut captures, &mut seen)
    }

    pub(crate) fn ecj_render_type(&self, t: &Type) -> String {
        let mut captures = 0u32;
        let mut seen: Vec<(String, u32)> = Vec::new();
        self.ecj_render_type_into(t, &mut captures, &mut seen)
    }

    pub(crate) fn ecj_render_types(&self, ts: &[Type]) -> Vec<String> {
        let mut captures = 0u32;
        let mut seen: Vec<(String, u32)> = Vec::new();
        ts.iter()
            .map(|t| self.ecj_render_type_into(t, &mut captures, &mut seen))
            .collect()
    }

    pub(crate) fn ecj_render_args(&self, ts: &[Type]) -> Vec<String> {
        let mut captures = 0u32;
        ts.iter()
            .map(|t| {
                let mut seen: Vec<(String, u32)> = Vec::new();
                self.ecj_render_type_into(t, &mut captures, &mut seen)
            })
            .collect()
    }

    pub(crate) fn ecj_render_type_into(
        &self,
        t: &Type,
        captures: &mut u32,
        seen: &mut Vec<(String, u32)>,
    ) -> String {
        fn has_unresolved(t: &Type) -> bool {
            match t {
                Type::Error | Type::Infer(_) => true,
                Type::Array(e) => has_unresolved(e),
                Type::Class(c) => {
                    c.args.iter().any(has_unresolved)
                        || c.outer.as_ref().is_some_and(has_unresolved)
                }
                Type::Wildcard(w) => match &**w {
                    Wildcard::Extends(b) | Wildcard::Super(b) => has_unresolved(b),
                    Wildcard::Unbounded => false,
                },
                Type::Captured(c) => match &c.wildcard {
                    Wildcard::Extends(b) | Wildcard::Super(b) => has_unresolved(b),
                    Wildcard::Unbounded => false,
                },
                Type::Intersection(i) => i.components.iter().any(has_unresolved),
                _ => false,
            }
        }
        if has_unresolved(t) {
            self.types().display(t)
        } else {
            self.ecj_captured_type_into(t, captures, seen)
        }
    }

    pub(crate) fn ecj_operand_display(&self, t: &Type, node: &SyntaxNode) -> String {
        let fresh = self.ecj_direct_capture(t) != *t;
        let anchor = if fresh {
            pref(node)
        } else {
            crate::unused::trimmed_range(node).start()
        };
        crate::ecj_spans::anchor_captures(&self.ecj_found_display(t, node), anchor)
    }

    pub(crate) fn ecj_direct_capture(&self, t: &Type) -> Type {
        let Type::Class(c) = t else {
            return t.clone();
        };
        if c.args.is_empty()
            || !c.args.iter().any(|a| matches!(a, Type::Wildcard(_)))
            || self.types().is_raw(t)
        {
            return t.clone();
        }
        let formals: &[TypeVarId] = match self.types().mt {
            Some(mt) => mt.own_type_params(c.class),
            None => &[],
        };
        if formals.len() != c.args.len() {
            return t.clone();
        }
        let object = self.syms().object_type();
        let args: Vec<Type> = c
            .args
            .iter()
            .enumerate()
            .map(|(i, a)| match a {
                Type::Wildcard(w) => {
                    if matches!(&**w, Wildcard::Super(b) if b.class_id() == Some(self.model().object_class()))
                    {
                        object.clone()
                    } else {
                        let initial = match &**w {
                            Wildcard::Extends(b) => b.clone(),
                            _ => object.clone(),
                        };
                        let lower = match &**w {
                            Wildcard::Super(b) => b.clone(),
                            _ => Type::Null,
                        };
                        Type::Captured(CapturedType::new(
                            (**w).clone(),
                            Some(formals[i]),
                            initial,
                            lower,
                        ))
                    }
                }
                _ => a.clone(),
            })
            .collect();
        Type::Class(Arc::new(ClassType {
            class: c.class,
            args: args.into_boxed_slice(),
            outer: c.outer.clone(),
            union: false,
        }))
    }

    pub(crate) fn ecj_captured_types(&self, ts: &[Type]) -> String {
        let mut captures = 0u32;
        let mut seen: Vec<(String, u32)> = Vec::new();
        ts.iter()
            .map(|t| self.ecj_captured_type_into(t, &mut captures, &mut seen))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(crate) fn ecj_captured_type_into(
        &self,
        t: &Type,
        captures: &mut u32,
        seen: &mut Vec<(String, u32)>,
    ) -> String {
        match t {
            Type::Primitive(p) => p.keyword().to_string(),
            Type::Void => "void".to_string(),
            Type::Null => "null".to_string(),
            Type::Array(e) => format!("{}[]", self.ecj_captured_type_into(e, captures, seen)),
            Type::TypeVar(v) => self.ecj_short_type(&Type::TypeVar(*v)),
            Type::Captured(c) if c.is_fresh() && !c.is_unnamed() => {
                let name = c.name().map(|n| n.to_string()).unwrap_or_default();
                let key = format!("fresh{}", c.id());
                let start = format!("capture-Y#0-of {name}");
                if seen.iter().any(|(k, _)| *k == key) {
                    return start;
                }
                seen.push((key.clone(), 0));
                let bounds: Vec<String> = match c.upper() {
                    Type::Intersection(i) => i
                        .explicit_components()
                        .iter()
                        .map(|b| self.ecj_captured_type_into(b, captures, seen))
                        .collect(),
                    t => vec![self.ecj_captured_type_into(t, captures, seen)],
                };
                seen.retain(|(k, _)| *k != key);
                format!("{start} extends {}", bounds.join("&"))
            }
            Type::Captured(c) => {
                let wildcard_key = match &c.wildcard {
                    Wildcard::Unbounded => "?".to_string(),
                    Wildcard::Extends(b) if self.ecj_is_object(b) => "?".to_string(),
                    Wildcard::Extends(b) => format!("? extends {b:?}"),
                    Wildcard::Super(b) => format!("? super {b:?}"),
                };
                let key = match c.formal {
                    Some(v) => format!("{}:{}:{wildcard_key}", v.class.index(), v.index),
                    None => format!("cap{}:{wildcard_key}", c.id()),
                };
                let ordinal = match seen.iter().find(|(k, _)| *k == key) {
                    Some((_, n)) => *n,
                    None => {
                        *captures += 1;
                        seen.push((key, *captures));
                        *captures
                    }
                };
                let wildcard = match &c.wildcard {
                    Wildcard::Unbounded => "?".to_string(),
                    Wildcard::Extends(b) if self.ecj_is_object(b) => "?".to_string(),
                    Wildcard::Extends(b) => {
                        format!(
                            "? extends {}",
                            self.ecj_captured_type_into(b, captures, seen)
                        )
                    }
                    Wildcard::Super(b) => {
                        format!("? super {}", self.ecj_captured_type_into(b, captures, seen))
                    }
                };
                format!(
                    "capture#{CAPTURE_ORD}{}{CAPTURE_ORD}-of {wildcard}",
                    ordinal
                )
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => "?".to_string(),
                Wildcard::Extends(b) if self.ecj_is_object(b) => "?".to_string(),
                Wildcard::Extends(b) => {
                    format!(
                        "? extends {}",
                        self.ecj_captured_type_into(b, captures, seen)
                    )
                }
                Wildcard::Super(b) => {
                    format!("? super {}", self.ecj_captured_type_into(b, captures, seen))
                }
            },
            Type::Intersection(i) => i
                .components
                .iter()
                .map(|c| self.ecj_captured_type_into(c, captures, seen))
                .collect::<Vec<_>>()
                .join(" & "),
            Type::Class(c) => {
                let leaf = self
                    .model()
                    .class_name(c.class)
                    .as_str()
                    .rsplit(['/', '$'])
                    .next()
                    .unwrap_or("")
                    .to_string();
                let mut base = match &c.outer {
                    Some(outer) if self.ecj_member_class(c.class) => {
                        format!(
                            "{}.{}",
                            self.ecj_captured_type_into(outer, captures, seen),
                            leaf
                        )
                    }
                    _ => {
                        let plain = self.ecj_short_type(&Type::class(c.class));
                        if plain.is_empty() { leaf } else { plain }
                    }
                };
                if !c.args.is_empty() {
                    let args: Vec<String> = c
                        .args
                        .iter()
                        .map(|a| self.ecj_captured_type_into(a, captures, seen))
                        .collect();
                    base.push('<');
                    base.push_str(&args.join(","));
                    base.push('>');
                }
                base
            }
            Type::Error | Type::Infer(_) => String::new(),
        }
    }

    fn ecj_intersection_name(&self, target: &Type) -> String {
        if !matches!(target, Type::Intersection(_)) {
            return self.display(target);
        }
        let parts = self.ecj_intersection_parts(target);
        let names: Vec<String> = parts.iter().map(|c| self.ecj_short_type(c)).collect();
        names.join(" & ")
    }

    pub(crate) fn ecj_intersection_parts<'t>(&self, target: &'t Type) -> Vec<&'t Type> {
        let Type::Intersection(all) = target else {
            return vec![target];
        };
        let object = self.syms().object_type();
        let mut parts: Vec<&Type> = all.components.iter().filter(|c| **c != object).collect();
        let class = |t: &Type| t.class_id().is_some_and(|c| !self.types().is_interface(c));
        if !parts.first().is_some_and(|t| class(t)) {
            parts.sort_by_cached_key(|t| {
                let name = t.class_id().map(|c| self.model().class_name(c));
                let name = name.map(|n| n.as_str().replace(['/', '$'], "."));
                (!class(t), name)
            });
        }
        parts
    }

    fn ecj_member_class(&self, class: ClassId) -> bool {
        let info = self.model().complete(class);
        info.is_ok_and(|i| matches!(i.nesting, merapi_model::Nesting::Member { .. }))
    }

    pub(crate) fn ecj_short_type(&self, t: &Type) -> String {
        let short = crate::unused::Short(self.model());
        match t {
            Type::Primitive(p) => p.keyword().to_string(),
            Type::Void => "void".to_string(),
            Type::Null => "null".to_string(),
            Type::Array(e) => format!("{}[]", self.ecj_short_type(e)),
            Type::TypeVar(v) => short.type_var_name(*v),
            Type::Captured(_) => short.short_type(t),
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => "?".to_string(),
                Wildcard::Extends(b) if self.ecj_is_object(b) => "?".to_string(),
                Wildcard::Extends(b) => format!("? extends {}", self.ecj_short_type(b)),
                Wildcard::Super(b) => format!("? super {}", self.ecj_short_type(b)),
            },
            Type::Intersection(i) => i
                .components
                .iter()
                .map(|c| self.ecj_short_type(c))
                .collect::<Vec<_>>()
                .join(" & "),
            Type::Class(c) => {
                let leaf = self
                    .model()
                    .class_name(c.class)
                    .as_str()
                    .rsplit(['/', '$'])
                    .next()
                    .unwrap_or("")
                    .to_string();
                let mut base = match &c.outer {
                    Some(outer) if self.ecj_member_class(c.class) => {
                        format!("{}.{}", self.ecj_short_type(outer), leaf)
                    }
                    _ => {
                        let plain = short.short_type(&Type::class(c.class));
                        if plain.is_empty() { leaf } else { plain }
                    }
                };
                if !c.args.is_empty() {
                    let args: Vec<String> = c.args.iter().map(|a| self.ecj_short_type(a)).collect();
                    base.push('<');
                    base.push_str(&args.join(","));
                    base.push('>');
                }
                base
            }
            Type::Error | Type::Infer(_) => String::new(),
        }
    }

    fn ecj_inference_missing_for(
        &self,
        cand: &crate::resolve::Cand,
        args: &[Expr],
        expected: Option<&Type>,
    ) -> Option<String> {
        let m = cand.method?;
        let orig = self.model().method(m)?;
        if orig.type_params.is_empty() {
            return None;
        }
        if expected.is_some_and(|t| self.ecj_missing_type(t)) {
            return None;
        }
        let varargs = orig.flags.contains(Flags::VARARGS);
        let fixed = if varargs {
            orig.params.len().saturating_sub(1)
        } else {
            orig.params.len()
        };
        let mut missing = None;
        for (i, a) in args.iter().enumerate() {
            let Some((formal, text)) = self
                .cx
                .ecj_inference_missing
                .borrow()
                .get(&u32::from(a.pos))
                .cloned()
            else {
                continue;
            };
            let declared = if i < fixed {
                orig.params.get(i)
            } else if varargs {
                orig.params.last().map(|p| match p {
                    Type::Array(e) => &**e,
                    _ => p,
                })
            } else {
                None
            };
            if declared.is_some_and(|d| ecj_same_shape(d, &formal)) {
                missing = Some(text);
            }
        }
        missing
    }

    fn missing_leaf(&self, ty: &Type) -> bool {
        if crate::enter::is_erroneous_type(self.model(), ty) {
            return true;
        }
        match ty {
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => self.missing_leaf(b),
                Wildcard::Unbounded => false,
            },
            Type::Captured(c) => {
                self.missing_leaf(&c.lower)
                    || match &c.wildcard {
                        Wildcard::Extends(b) | Wildcard::Super(b) => self.missing_leaf(b),
                        Wildcard::Unbounded => false,
                    }
            }
            _ => false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ecj_decl_walk(
        &self,
        ty: &Type,
        ast_ty: Option<&ast::Type>,
        thrown: bool,
        decl: &EcjDeclAsts,
        mvars: &[TypeVarId],
        explicit: bool,
        seen: &mut HashSet<TypeVarId>,
        class_bounds: bool,
    ) -> Option<Vec<String>> {
        match ty {
            Type::Error => {
                let a = ast_ty?;
                let names = self.ecj_decl_ast_names(decl, a, mvars);
                (!names.is_empty()).then_some(names)
            }
            Type::Class(c) => {
                if crate::enter::is_unresolved_class(self.model(), c.class) {
                    let ast_is_var = match (ast_ty, decl.scope_index) {
                        (Some(a), Some(idx)) => {
                            matches!(
                                self.cx
                                    .sources
                                    .type_scope(self.model(), idx)
                                    .ecj_preserved_type(a),
                                Type::TypeVar(_)
                            ) || (if let ast::Type::ClassType(ct) = a
                                && ct.qualifier().is_none()
                                && ct.type_arguments().is_none()
                                && let Some(name_tok) = ct.name()
                            {
                                let simple = ast::token_name(&name_tok);
                                mvars.iter().any(|v| {
                                    <merapi_model::Model as merapi_model::TypeContext>::type_var(
                                        self.model(),
                                        *v,
                                    )
                                    .is_some_and(|info| info.name.as_str() == simple)
                                })
                            } else {
                                false
                            })
                        }
                        _ => false,
                    };
                    if !ast_is_var
                        && let Some(a) = ast_ty
                        && let Some(last) = a
                            .syntax()
                            .descendants_with_tokens()
                            .filter_map(|e| e.into_token())
                            .filter(|tok| tok.kind() == IDENT)
                            .last()
                    {
                        return Some(vec![last.text().to_string()]);
                    }
                    return Some(vec![self.types().simple_name(c.class)]);
                }
                let mut out = Vec::new();
                let (ast_outer, ast_args): (Option<ast::Type>, Vec<ast::Type>) = match ast_ty {
                    Some(ast::Type::ClassType(ct)) => (
                        ct.qualifier().map(ast::Type::ClassType),
                        ct.type_arguments()
                            .map(|ta| ta.args().collect())
                            .unwrap_or_default(),
                    ),
                    _ => (None, Vec::new()),
                };
                if let Some(outer) = &c.outer {
                    out.extend(self.ecj_decl_walk(
                        outer,
                        ast_outer.as_ref(),
                        thrown,
                        decl,
                        mvars,
                        explicit,
                        seen,
                        class_bounds,
                    )?);
                }
                for (i, a) in c.args.iter().enumerate() {
                    out.extend(self.ecj_decl_walk(
                        a,
                        ast_args.get(i),
                        thrown,
                        decl,
                        mvars,
                        explicit,
                        seen,
                        class_bounds,
                    )?);
                }
                Some(out)
            }
            Type::Array(e) => {
                let child = match ast_ty {
                    Some(ast::Type::ArrayType(at)) => at.element().or_else(|| ast_ty.cloned()),
                    other => other.cloned(),
                };
                self.ecj_decl_walk(
                    e,
                    child.as_ref(),
                    thrown,
                    decl,
                    mvars,
                    explicit,
                    seen,
                    class_bounds,
                )
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    let child = match ast_ty {
                        Some(ast::Type::WildcardType(wt)) => wt.bound().or_else(|| ast_ty.cloned()),
                        other => other.cloned(),
                    };
                    self.ecj_decl_walk(
                        b,
                        child.as_ref(),
                        thrown,
                        decl,
                        mvars,
                        explicit,
                        seen,
                        class_bounds,
                    )
                }
                Wildcard::Unbounded => Some(Vec::new()),
            },
            Type::Intersection(i) => {
                let ast_comps: Vec<ast::Type> = match ast_ty {
                    Some(ast::Type::IntersectionType(it)) => it.types().collect(),
                    _ => Vec::new(),
                };
                let mut out = Vec::new();
                for (idx, comp) in i.components.iter().enumerate() {
                    out.extend(self.ecj_decl_walk(
                        comp,
                        ast_comps.get(idx),
                        thrown,
                        decl,
                        mvars,
                        explicit,
                        seen,
                        class_bounds,
                    )?);
                }
                Some(out)
            }
            Type::TypeVar(v) => {
                if class_bounds && !mvars.contains(v) {
                    return self.ecj_class_var_bound_names(*v);
                }
                if thrown || explicit || !mvars.contains(v) || !seen.insert(*v) {
                    return Some(Vec::new());
                }
                let mut out = Vec::new();
                let info =
                    <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), *v);
                if let Some(info) = info
                    && let Some(bounds) = decl.bounds.get(info.name.as_str())
                {
                    for b in bounds {
                        out.extend(self.ecj_decl_ast_names(decl, b, mvars));
                    }
                    if !out.is_empty() {
                        return Some(out);
                    }
                }
                if let Some(info) =
                    <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), *v)
                {
                    for b in info.bounds() {
                        out.extend(self.ecj_decl_walk(
                            b,
                            None,
                            false,
                            decl,
                            mvars,
                            explicit,
                            seen,
                            class_bounds,
                        )?);
                    }
                }
                Some(out)
            }
            Type::Captured(c) => {
                if class_bounds && !c.is_fresh() {
                    let class_names = c.formal.and_then(|v| self.ecj_class_var_bound_names(v));
                    return match &c.wildcard {
                        Wildcard::Extends(b) => {
                            let bound_present = self.ecj_decl_presence(
                                b,
                                thrown,
                                mvars,
                                explicit,
                                seen,
                                class_bounds,
                            );
                            if bound_present {
                                class_names
                            } else {
                                Some(Vec::new())
                            }
                        }
                        Wildcard::Unbounded => class_names.or_else(|| Some(Vec::new())),
                        Wildcard::Super(_) => c
                            .formal
                            .and_then(|v| self.ecj_class_var_direct_bound_names(v))
                            .or_else(|| Some(Vec::new())),
                    };
                }
                let mut out = Vec::new();
                out.extend(self.ecj_decl_walk(
                    &c.lower,
                    None,
                    thrown,
                    decl,
                    mvars,
                    explicit,
                    seen,
                    class_bounds,
                )?);
                match &c.wildcard {
                    Wildcard::Extends(b) | Wildcard::Super(b) => {
                        out.extend(self.ecj_decl_walk(
                            b,
                            None,
                            thrown,
                            decl,
                            mvars,
                            explicit,
                            seen,
                            class_bounds,
                        )?);
                    }
                    Wildcard::Unbounded => {}
                }
                Some(out)
            }
            _ => Some(Vec::new()),
        }
    }

    pub(crate) fn ecj_decl_scan_vars(
        &self,
        ty: &Type,
        mvars: &[TypeVarId],
        occurs: &mut HashSet<TypeVarId>,
    ) {
        match ty {
            Type::TypeVar(v) if mvars.contains(v) => {
                occurs.insert(*v);
            }
            Type::Class(c) => {
                if let Some(o) = &c.outer {
                    self.ecj_decl_scan_vars(o, mvars, occurs);
                }
                for a in &c.args {
                    self.ecj_decl_scan_vars(a, mvars, occurs);
                }
            }
            Type::Array(e) => self.ecj_decl_scan_vars(e, mvars, occurs),
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    self.ecj_decl_scan_vars(b, mvars, occurs)
                }
                Wildcard::Unbounded => {}
            },
            Type::Intersection(i) => {
                for c in &i.components {
                    self.ecj_decl_scan_vars(c, mvars, occurs);
                }
            }
            Type::Captured(c) => {
                self.ecj_decl_scan_vars(&c.lower, mvars, occurs);
                match &c.wildcard {
                    Wildcard::Extends(b) | Wildcard::Super(b) => {
                        self.ecj_decl_scan_vars(b, mvars, occurs)
                    }
                    Wildcard::Unbounded => {}
                }
            }
            _ => {}
        }
    }

    pub(crate) fn ecj_decl_closest(
        &self,
        cands: &[crate::resolve::Cand],
        arg_tys: &[Type],
    ) -> Option<usize> {
        if cands.is_empty() {
            return None;
        }
        let mut best = 0usize;
        let mut best_matches: i32 = -1;
        for (i, cand) in cands.iter().enumerate() {
            let mut matches = 0i32;
            for (a, arg) in arg_tys.iter().enumerate() {
                let lo = if a == 0 { 0 } else { a - 1 };
                for p in lo..=a {
                    if p < cand.params.len() && cand.params[p] == *arg {
                        matches += 1;
                        break;
                    }
                }
            }
            if matches < best_matches {
                continue;
            }
            if matches == best_matches {
                let diff = |len: usize| -> i32 {
                    if len < arg_tys.len() {
                        2 * (arg_tys.len() - len) as i32
                    } else {
                        (len - arg_tys.len()) as i32
                    }
                };
                if diff(cand.params.len()) >= diff(cands[best].params.len()) {
                    continue;
                }
            }
            best_matches = matches;
            best = i;
        }
        Some(best)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ecj_decl_missing_info(
        &self,
        cand: &crate::resolve::Cand,
        arg_count: usize,
        is_ctor: bool,
        explicit_ctor: bool,
        explicit_targs: bool,
        expr_stmt: bool,
        closest: bool,
        class_bounds: bool,
    ) -> Option<(String, String, bool)> {
        let orig = cand.method.and_then(|m| self.model().method(m));
        let mvars: Vec<TypeVarId> = orig.map(|i| i.type_params.to_vec()).unwrap_or_default();
        let mut occurs: HashSet<TypeVarId> = HashSet::new();
        if let Some(i) = orig {
            self.ecj_decl_scan_vars(&i.ret, &mvars, &mut occurs);
            for p in i.params.iter() {
                self.ecj_decl_scan_vars(p, &mvars, &mut occurs);
            }
        }
        let mut seen = HashSet::new();
        let ret_direct = self.ecj_decl_presence(
            &cand.ret,
            false,
            &mvars,
            explicit_targs,
            &mut seen,
            class_bounds,
        );
        let param_direct: Vec<bool> = cand
            .params
            .iter()
            .map(|p| {
                let mut seen = HashSet::new();
                self.ecj_decl_presence(p, false, &mvars, explicit_targs, &mut seen, class_bounds)
            })
            .collect();
        let thrown_direct: Vec<bool> = cand
            .thrown
            .iter()
            .map(|t| {
                let mut seen = HashSet::new();
                self.ecj_decl_presence(t, true, &mvars, explicit_targs, &mut seen, class_bounds)
            })
            .collect();
        let direct_any =
            ret_direct || param_direct.iter().any(|b| *b) || thrown_direct.iter().any(|b| *b);
        let source_declared = cand
            .method
            .is_some_and(|m| self.cx.sources.class_index(m.class).is_some());
        if !direct_any && occurs.is_empty() && !source_declared {
            return None;
        }
        let decl = if source_declared {
            self.ecj_decl_asts(cand)
        } else {
            EcjDeclAsts::empty()
        };
        let ast_thrown_names: Vec<Vec<String>> = decl
            .thrown
            .iter()
            .map(|o| match o {
                Some(a) => self.ecj_decl_ast_names(&decl, a, &mvars),
                None => Vec::new(),
            })
            .collect();
        if !direct_any && occurs.is_empty() && ast_thrown_names.iter().all(|v| v.is_empty()) {
            return None;
        }
        let mut bound_names: std::collections::HashMap<TypeVarId, Vec<String>> =
            std::collections::HashMap::new();
        if !explicit_targs {
            for v in occurs.iter().copied() {
                let mut names = Vec::new();
                if let Some(info) =
                    <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), v)
                    && let Some(bounds) = decl.bounds.get(info.name.as_str())
                {
                    for b in bounds {
                        names.extend(self.ecj_decl_ast_names(&decl, b, &mvars));
                    }
                }
                if names.is_empty()
                    && let Some(info) = <merapi_model::Model as merapi_model::TypeContext>::type_var(
                        self.model(),
                        v,
                    )
                {
                    let info_bounds: Vec<Type> = info.bounds().cloned().collect();
                    for b in info_bounds.iter() {
                        let mut seen = HashSet::new();
                        if let Some(mut sub) = self.ecj_decl_walk(
                            b,
                            None,
                            false,
                            &decl,
                            &mvars,
                            explicit_targs,
                            &mut seen,
                            class_bounds,
                        ) {
                            names.append(&mut sub);
                        }
                    }
                }
                if !names.is_empty() {
                    bound_names.insert(v, names);
                }
            }
        }
        let bound_mode = !bound_names.is_empty();
        let (view_ret, view_params, view_thrown): (Type, Vec<Type>, Vec<Type>) = if bound_mode {
            let i = orig?;
            (i.ret.clone(), i.params.to_vec(), i.throws.to_vec())
        } else {
            (cand.ret.clone(), cand.params.to_vec(), cand.thrown.to_vec())
        };
        let walk_of = |this: &Self, ty: &Type, ast_ty: Option<&ast::Type>, thrown: bool| {
            let mut seen = HashSet::new();
            this.ecj_decl_walk(
                ty,
                ast_ty,
                thrown,
                &decl,
                &mvars,
                explicit_targs,
                &mut seen,
                class_bounds,
            )
        };
        let ret_walk = walk_of(self, &view_ret, decl.ret.as_ref(), false);
        let param_walks: Vec<Option<Vec<String>>> = view_params
            .iter()
            .enumerate()
            .map(|(i, p)| walk_of(self, p, decl.params.get(i).and_then(|o| o.as_ref()), false))
            .collect();
        let thrown_len = view_thrown.len().max(ast_thrown_names.len());
        let mut thrown_names: Vec<Option<Vec<String>>> = Vec::new();
        let mut thrown_presence: Vec<bool> = Vec::new();
        for i in 0..thrown_len {
            let model_names = if i < view_thrown.len() {
                walk_of(
                    self,
                    &view_thrown[i],
                    decl.thrown.get(i).and_then(|o| o.as_ref()),
                    true,
                )
            } else {
                Some(Vec::new())
            };
            let ast_names: Vec<String> = ast_thrown_names.get(i).cloned().unwrap_or_default();
            let mut seen = HashSet::new();
            let model_presence = i < view_thrown.len()
                && self.ecj_decl_presence(
                    &view_thrown[i],
                    true,
                    &mvars,
                    explicit_targs,
                    &mut seen,
                    class_bounds,
                );
            thrown_presence.push(model_presence || !ast_names.is_empty());
            let names = match &model_names {
                Some(v) if !v.is_empty() => model_names.clone(),
                _ if !ast_names.is_empty() => Some(ast_names),
                _ => model_names.clone(),
            };
            thrown_names.push(names);
        }
        let has_names = |o: &Option<Vec<String>>| o.as_ref().is_some_and(|v| !v.is_empty());
        let ret_presence = ret_direct || has_names(&ret_walk);
        let param_presence: Vec<bool> = param_walks
            .iter()
            .enumerate()
            .map(|(i, w)| param_direct.get(i).copied().unwrap_or(false) || has_names(w))
            .collect();
        let params_missing = param_presence.iter().any(|b| *b);
        let thrown_missing = thrown_presence.iter().any(|b| *b);
        if !closest && !is_ctor && expr_stmt && !params_missing && !thrown_missing {
            return None;
        }
        if !closest && cand.varargs && arg_count < view_params.len() {
            let supplied_clean = (0..arg_count).all(|i| !param_presence[i]);
            if is_ctor {
                if !explicit_ctor && supplied_clean {
                    return None;
                }
            } else if !ret_presence && supplied_clean {
                return None;
            }
        }
        let first_of = |names: &Option<Vec<String>>| -> Option<String> {
            names.as_ref().and_then(|v| v.first().cloned())
        };
        let mut missing: Option<String> = None;
        if ret_presence {
            missing = Some(first_of(&ret_walk)?);
        }
        if missing.is_none() {
            for (i, names) in param_walks.iter().enumerate() {
                if param_presence[i] {
                    missing = first_of(names);
                    break;
                }
            }
        }
        if missing.is_none() {
            for (i, names) in thrown_names.iter().enumerate() {
                if thrown_presence[i] {
                    missing = first_of(names);
                    break;
                }
            }
        }
        let missing = missing?;
        let display_params: Vec<Type> = if bound_mode {
            orig?.params.to_vec()
        } else {
            cand.params.to_vec()
        };
        let mut parts: Vec<String> = Vec::new();
        for (i, p) in display_params.iter().enumerate() {
            let vararg_last = cand.varargs && i + 1 == display_params.len();
            let mut shown = if vararg_last {
                match p {
                    Type::Array(e) => format!("{}...", self.types().display(e.as_ref())),
                    _ => format!("{}...", self.types().display(p)),
                }
            } else {
                self.types().display(p)
            };
            if shown.contains("<any>")
                && let Some(ast_ty) = decl.params.get(i).and_then(|o| o.as_ref())
                && let Some(idx) = decl.scope_index
            {
                let preserved = self
                    .cx
                    .sources
                    .type_scope(self.model(), idx)
                    .ecj_preserved_type(ast_ty);
                shown = if vararg_last {
                    match &preserved {
                        Type::Array(e) => format!("{}...", self.types().display(e.as_ref())),
                        _ => format!("{}...", self.types().display(&preserved)),
                    }
                } else {
                    self.types().display(&preserved)
                };
            }
            let names: Vec<String> = param_walks.get(i).cloned().flatten().unwrap_or_default();
            for name in names {
                if let Some(at) = shown.find("<any>") {
                    shown.replace_range(at..at + "<any>".len(), &name);
                }
            }
            if shown.contains("<any>") {
                return None;
            }
            parts.push(shown);
        }
        Some((parts.join(", "), missing, params_missing))
    }

    pub(crate) fn ecj_lambda_missing(
        &self,
        method: MethodId,
        params: &[Type],
        param_asts: &[Option<ast::Type>],
        ret: &Type,
        thrown: &[Type],
    ) -> Option<String> {
        let info = self.model().method(method)?;
        let mvars: Vec<TypeVarId> = info.type_params.to_vec();
        let mut seen = HashSet::new();
        let ret_pres = self.ecj_decl_presence(ret, false, &mvars, false, &mut seen, false);
        if ret_pres
            && let Some((_, missing, _)) =
                self.ecj_mref_missing_info(method, &[], ret, &[], false, false, false, &[], None)
        {
            return Some(missing);
        }
        for (i, ast) in param_asts.iter().enumerate() {
            let (Some(ast), Some(t)) = (ast, params.get(i)) else {
                continue;
            };
            let mut seen = HashSet::new();
            let pres = self.ecj_decl_presence(t, false, &mvars, true, &mut seen, false);
            if !pres {
                continue;
            }
            let (names, problem) = self.scope.ecj_missing_type_names(ast);
            if let Some(name) = names.first() {
                return Some(name.as_str().to_string());
            }
            if problem {
                continue;
            }
            if let Some(name) = ast_last_ident(ast) {
                return Some(name);
            }
        }
        self.ecj_mref_missing_info(
            method,
            &[],
            &Type::Void,
            thrown,
            false,
            false,
            false,
            &[],
            None,
        )
        .map(|(_, missing, _)| missing)
    }

    pub(crate) fn ecj_lambda_param_display(
        &self,
        method: MethodId,
        params: &[Type],
        index: usize,
    ) -> Option<String> {
        let expected = params.get(index)?;
        let decl = if self.cx.sources.class_index(method.class).is_some() {
            self.ecj_decl_asts_of(method)
        } else {
            EcjDeclAsts::empty()
        };
        let arrays = decl.param_dims.get(index).copied().unwrap_or(0)
            + usize::from(decl.param_varargs.get(index).copied().unwrap_or(false));
        Some(self.ecj_short_type_decl(
            expected,
            decl.params.get(index).and_then(|o| o.as_ref()),
            true,
            &decl,
            arrays,
        ))
    }

    pub(crate) fn ecj_sam_short_signature(&self, method: MethodId, params: &[Type]) -> String {
        let name = self
            .model()
            .method(method)
            .map(|i| i.name.to_string())
            .unwrap_or_default();
        let decl = if self.cx.sources.class_index(method.class).is_some() {
            self.ecj_decl_asts_of(method)
        } else {
            EcjDeclAsts::empty()
        };
        let parts: Vec<String> = params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let arrays = decl.param_dims.get(i).copied().unwrap_or(0)
                    + usize::from(decl.param_varargs.get(i).copied().unwrap_or(false));
                self.ecj_short_type_decl(
                    p,
                    decl.params.get(i).and_then(|o| o.as_ref()),
                    true,
                    &decl,
                    arrays,
                )
            })
            .collect();
        format!("{name}({})", parts.join(", "))
    }

    fn ecj_short_type_decl(
        &self,
        ty: &Type,
        ast_ty: Option<&ast::Type>,
        generics: bool,
        decl: &EcjDeclAsts,
        arrays: usize,
    ) -> String {
        if arrays > 0 {
            if let Type::Array(e) = ty {
                let mut out = self.ecj_short_type_decl(e, ast_ty, generics, decl, arrays - 1);
                out.push_str("[]");
                return out;
            }
            let mut out = self.ecj_short_type_decl(ty, ast_ty, generics, decl, 0);
            for _ in 0..arrays {
                out.push_str("[]");
            }
            return out;
        }
        match ty {
            Type::Primitive(p) => p.keyword().to_string(),
            Type::Void => "void".to_string(),
            Type::Class(c) => {
                if crate::enter::is_unresolved_class(self.model(), c.class)
                    || matches!(
                        self.model().source(c.class),
                        merapi_model::ClassSource::Missing
                    )
                    || crate::enter::is_bad_class_file(self.model(), c.class)
                {
                    return self.types().simple_name(c.class);
                }
                let ast_ct = match ast_ty {
                    Some(ast::Type::ClassType(ct)) => Some(ct.clone()),
                    _ => None,
                };
                let outer_ast = ast_ct
                    .as_ref()
                    .and_then(|ct| ct.qualifier())
                    .map(ast::Type::ClassType);
                let mut out = String::new();
                let outer = c.outer.clone().or_else(|| {
                    self.model()
                        .complete(c.class)
                        .ok()
                        .and_then(|info| match info.nesting {
                            merapi_model::Nesting::Member { outer } => Some(Type::class(outer)),
                            _ => None,
                        })
                });
                if let Some(outer) = &outer {
                    let show =
                        generics && self.cx.sources.has_outer_instance(self.model(), c.class);
                    out.push_str(&self.ecj_short_type_decl(
                        outer,
                        outer_ast.as_ref(),
                        show,
                        decl,
                        0,
                    ));
                    out.push('.');
                }
                out.push_str(&self.types().simple_name(c.class));
                if generics && !c.args.is_empty() {
                    let ast_args: Vec<ast::Type> = ast_ct
                        .as_ref()
                        .and_then(|ct| ct.type_arguments())
                        .map(|ta| ta.args().collect())
                        .unwrap_or_default();
                    out.push('<');
                    for (i, arg) in c.args.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        out.push_str(&self.ecj_short_type_decl(
                            arg,
                            ast_args.get(i),
                            true,
                            decl,
                            0,
                        ));
                    }
                    out.push('>');
                }
                out
            }
            Type::Array(e) => {
                let inner = match ast_ty {
                    Some(ast::Type::ArrayType(a)) => a.element(),
                    _ => None,
                };
                let mut out = self.ecj_short_type_decl(e, inner.as_ref(), true, decl, 0);
                out.push_str("[]");
                out
            }
            Type::TypeVar(v) => {
                <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), *v)
                    .map(|i| i.name.to_string())
                    .unwrap_or_else(|| "?".to_string())
            }
            Type::Wildcard(w) => {
                let bound_ast = match ast_ty {
                    Some(ast::Type::WildcardType(w)) => w.bound(),
                    _ => None,
                };
                match &**w {
                    Wildcard::Unbounded => "?".to_string(),
                    Wildcard::Extends(b) => {
                        format!(
                            "? extends {}",
                            self.ecj_short_type_decl(b, bound_ast.as_ref(), true, decl, 0)
                        )
                    }
                    Wildcard::Super(b) => {
                        format!(
                            "? super {}",
                            self.ecj_short_type_decl(b, bound_ast.as_ref(), true, decl, 0)
                        )
                    }
                }
            }
            Type::Error => {
                let scope = decl
                    .scope_index
                    .map(|idx| self.cx.sources.type_scope(self.model(), idx));
                if let (Some(a), Some(scope)) = (ast_ty, scope.as_ref())
                    && self.cx.sources.options.ecj.active
                {
                    let preserved = scope.ecj_preserved_type(a);
                    if !matches!(preserved, Type::Error) {
                        return self.ecj_short_type_decl(&preserved, Some(a), generics, decl, 0);
                    }
                    let (names, _) = scope.ecj_missing_type_names(a);
                    if let Some(name) = names.first() {
                        return name.as_str().to_string();
                    }
                }
                if let Some(a) = ast_ty
                    && let Some(name) = ast_last_ident(a)
                {
                    return name;
                }
                "<any>".to_string()
            }
            other => self.display(other),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ecj_mref_missing_info(
        &self,
        method: MethodId,
        params: &[Type],
        ret: &Type,
        thrown: &[Type],
        varargs: bool,
        is_ctor: bool,
        explicit_targs: bool,
        desc_params: &[Type],
        desc_ret: Option<&Type>,
    ) -> Option<(String, String, Vec<String>)> {
        let info = self.model().method(method)?;
        let cand = crate::resolve::Cand {
            owner: method.class,
            name: info.name,
            params: params.into(),
            unerased_params: None,
            varargs,
            flags: info.flags,
            ret: ret.clone(),
            descriptor: info.descriptor,
            thrown: thrown.to_vec().into_boxed_slice(),
            infer: false,
            raw_site: None,
            erased_params_changed: false,
            bad_type_args: None,
            bad_bound: None,
            unchecked_targs: false,
            unchecked_infer: false,
            propagated: false,
            unsolved_params: 0,
            equivalents: false,
            inherited: false,
            method: Some(method),
            via: None,
            inaccessible: false,
            unmerged: false,
            overridden_varargs: None,
            may_be_bad: std::cell::Cell::new(None),
        };
        let mvars: Vec<TypeVarId> = info.type_params.to_vec();
        let mut seen = HashSet::new();
        let ret_pres = self.ecj_decl_presence(ret, false, &mvars, explicit_targs, &mut seen, true);
        let param_pres: Vec<bool> = params
            .iter()
            .map(|p| {
                let mut seen = HashSet::new();
                self.ecj_decl_presence(p, false, &mvars, explicit_targs, &mut seen, true)
            })
            .collect();
        let thrown_model: Vec<bool> = thrown
            .iter()
            .map(|t| {
                let mut seen = HashSet::new();
                self.ecj_decl_presence(t, true, &mvars, explicit_targs, &mut seen, true)
            })
            .collect();
        let source_declared = self.cx.sources.class_index(method.class).is_some();
        let decl = if source_declared {
            self.ecj_decl_asts(&cand)
        } else {
            EcjDeclAsts::empty()
        };
        let mut ast_thrown: Vec<String> = Vec::new();
        for a in decl.thrown.iter().flatten() {
            ast_thrown.extend(self.ecj_decl_ast_names(&decl, a, &mvars));
        }
        let thrown_pres = thrown_model.iter().any(|b| *b) || !ast_thrown.is_empty();
        let clean = !ret_pres && !param_pres.iter().any(|b| *b) && !thrown_pres;
        let bound_only = clean
            && !explicit_targs
            && desc_ret.is_some_and(|r| {
                self.ecj_mref_bound_only_selected(method, &decl, &mvars, r, source_declared)
            });
        if clean && !bound_only {
            return None;
        }
        if !explicit_targs && !mvars.is_empty() {
            let mut seen = HashSet::new();
            let orig_ret = self.ecj_decl_presence(&info.ret, false, &mvars, false, &mut seen, true);
            let orig_param = info.params.iter().any(|p| {
                let mut seen = HashSet::new();
                self.ecj_decl_presence(p, false, &mvars, false, &mut seen, true)
            });
            let orig_thrown = info.throws.iter().any(|t| {
                let mut seen = HashSet::new();
                self.ecj_decl_presence(t, true, &mvars, false, &mut seen, true)
            });
            if !orig_ret && !orig_param && !orig_thrown && ast_thrown.is_empty() && !bound_only {
                return None;
            }
        }
        for (i, pres) in param_pres.iter().enumerate() {
            if *pres && desc_params.get(i) != Some(&params[i]) {
                return None;
            }
        }
        let (shown, missing, _) = self.ecj_decl_missing_info(
            &cand,
            params.len(),
            is_ctor,
            true,
            explicit_targs,
            false,
            false,
            true,
        )?;
        Some((shown, missing, ast_thrown))
    }

    fn ecj_mref_bound_only_selected(
        &self,
        method: MethodId,
        decl: &EcjDeclAsts,
        mvars: &[TypeVarId],
        desc_ret: &Type,
        source_declared: bool,
    ) -> bool {
        let Some(info) = self.model().method(method) else {
            return false;
        };
        let mut selected = false;
        for v in mvars {
            let Some(tv) =
                <merapi_model::Model as merapi_model::TypeContext>::type_var(self.model(), *v)
            else {
                continue;
            };
            let ast_bounds = source_declared
                .then(|| decl.bounds.get(tv.name.as_str()))
                .flatten();
            let first_present = if source_declared {
                ast_bounds
                    .and_then(|b| b.first())
                    .is_some_and(|b| !self.ecj_decl_ast_names(decl, b, mvars).is_empty())
            } else {
                let first = tv
                    .class_bound
                    .as_ref()
                    .or_else(|| tv.interface_bounds.first());
                first.is_some_and(|b| {
                    let mut seen = HashSet::new();
                    self.ecj_decl_presence(b, false, mvars, false, &mut seen, false)
                })
            };
            if !first_present {
                continue;
            }
            let mut occurs = HashSet::new();
            for p in info.params.iter() {
                self.ecj_decl_scan_vars(p, mvars, &mut occurs);
            }
            for t in info.throws.iter() {
                self.ecj_decl_scan_vars(t, mvars, &mut occurs);
            }
            if occurs.contains(v) {
                return false;
            }
            if !matches!(info.ret, Type::TypeVar(rv) if rv == *v) {
                continue;
            }
            let missing =
                |this: &Self, b: &ast::Type| !this.ecj_decl_ast_names(decl, b, mvars).is_empty();
            let extras_missing = if source_declared {
                ast_bounds.is_none_or(|b| b.iter().skip(1).all(|b| missing(self, b)))
            } else {
                let extras: &[Type] = if tv.class_bound.is_some() {
                    &tv.interface_bounds
                } else {
                    tv.interface_bounds.get(1..).unwrap_or(&[])
                };
                extras.is_empty()
            };
            if !extras_missing {
                return false;
            }
            if !matches!(desc_ret, Type::Void) {
                if desc_ret.is_primitive() {
                    return false;
                }
                let first = tv
                    .class_bound
                    .as_ref()
                    .or_else(|| tv.interface_bounds.first());
                let Some(first) = first else {
                    return false;
                };
                if self.types().is_subtype_unchecked(first, desc_ret)
                    == crate::generics::Conversion::No
                {
                    return false;
                }
            }
            selected = true;
        }
        selected
    }

    fn targ_missing_names(&self, ta: &ast::TypeArguments, targs: &[Type]) -> Vec<Option<String>> {
        ta.args()
            .zip(targs)
            .map(|(a, t)| {
                if !self.missing_leaf(t) {
                    return None;
                }
                a.syntax()
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .filter(|tok| tok.kind() == IDENT)
                    .last()
                    .map(|tok| tok.text().to_string())
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn missing_walk(
        &self,
        sub: &Type,
        orig: Option<&Type>,
        ast_ty: Option<&ast::Type>,
        ctx: Option<&str>,
        tyvars: &[TypeVarId],
        names: &[Option<String>],
        decl: &EcjDeclAsts,
        all: &mut Vec<String>,
        any: &mut Vec<String>,
    ) -> bool {
        let mapped = |v: &TypeVarId| -> Option<String> {
            tyvars
                .iter()
                .position(|x| x == v)
                .and_then(|i| names.get(i))
                .and_then(|n| n.clone())
        };
        match sub {
            Type::Error => {
                let mut name = match orig {
                    Some(Type::TypeVar(v)) => mapped(v),
                    _ => None,
                };
                if name.is_none()
                    && let Some(a) = ast_ty
                {
                    name = self.ecj_decl_ast_names(decl, a, tyvars).into_iter().next();
                }
                let name = name.or_else(|| ctx.map(str::to_string));
                let Some(name) = name else {
                    return false;
                };
                all.push(name.clone());
                any.push(name);
                true
            }
            Type::Class(c) => {
                let (o_outer, o_args): (Option<&Type>, &[Type]) = match orig {
                    Some(Type::Class(o)) => (o.outer.as_ref(), &o.args),
                    _ => (None, &[]),
                };
                let (ast_outer, ast_args): (Option<ast::Type>, Vec<ast::Type>) = match ast_ty {
                    Some(ast::Type::ClassType(ct)) => (
                        ct.qualifier().map(ast::Type::ClassType),
                        ct.type_arguments()
                            .map(|ta| ta.args().collect())
                            .unwrap_or_default(),
                    ),
                    _ => (None, Vec::new()),
                };
                let child_ctx = match orig {
                    Some(Type::TypeVar(v)) => mapped(v),
                    _ => None,
                };
                if let Some(outer) = &c.outer
                    && !self.missing_walk(
                        outer,
                        o_outer,
                        ast_outer.as_ref(),
                        child_ctx.as_deref(),
                        tyvars,
                        names,
                        decl,
                        all,
                        any,
                    )
                {
                    return false;
                }
                if crate::enter::is_unresolved_class(self.model(), c.class) {
                    let name = match orig {
                        Some(Type::TypeVar(v)) => mapped(v),
                        _ => None,
                    }
                    .or_else(|| child_ctx.clone())
                    .unwrap_or_else(|| self.types().simple_name(c.class));
                    all.push(name);
                }
                for (i, a) in c.args.iter().enumerate() {
                    if !self.missing_walk(
                        a,
                        o_args.get(i),
                        ast_args.get(i),
                        child_ctx.as_deref(),
                        tyvars,
                        names,
                        decl,
                        all,
                        any,
                    ) {
                        return false;
                    }
                }
                true
            }
            Type::Array(e) => {
                let child_ctx = match orig {
                    Some(Type::TypeVar(v)) => mapped(v),
                    _ => None,
                };
                let o = match orig {
                    Some(Type::Array(o)) => Some(o.as_ref()),
                    _ => None,
                };
                let child = match ast_ty {
                    Some(ast::Type::ArrayType(at)) => at.element().or_else(|| ast_ty.cloned()),
                    other => other.cloned(),
                };
                self.missing_walk(
                    e,
                    o,
                    child.as_ref(),
                    child_ctx.as_deref(),
                    tyvars,
                    names,
                    decl,
                    all,
                    any,
                )
            }
            Type::Wildcard(w) => {
                let child_ctx = match orig {
                    Some(Type::TypeVar(v)) => mapped(v),
                    _ => None,
                };
                let (b, ob) = match &**w {
                    Wildcard::Extends(b) => (
                        b,
                        match orig {
                            Some(Type::Wildcard(o)) => match &**o {
                                Wildcard::Extends(ob) => Some(ob),
                                _ => None,
                            },
                            _ => None,
                        },
                    ),
                    Wildcard::Super(b) => (
                        b,
                        match orig {
                            Some(Type::Wildcard(o)) => match &**o {
                                Wildcard::Super(ob) => Some(ob),
                                _ => None,
                            },
                            _ => None,
                        },
                    ),
                    Wildcard::Unbounded => return true,
                };
                let child = match ast_ty {
                    Some(ast::Type::WildcardType(wt)) => wt.bound().or_else(|| ast_ty.cloned()),
                    other => other.cloned(),
                };
                self.missing_walk(
                    b,
                    ob,
                    child.as_ref(),
                    child_ctx.as_deref(),
                    tyvars,
                    names,
                    decl,
                    all,
                    any,
                )
            }
            Type::Intersection(i) => {
                let child_ctx = match orig {
                    Some(Type::TypeVar(v)) => mapped(v),
                    _ => None,
                };
                let o_comps: &[Type] = match orig {
                    Some(Type::Intersection(o)) => &o.components,
                    _ => &[],
                };
                let ast_comps: Vec<ast::Type> = match ast_ty {
                    Some(ast::Type::IntersectionType(it)) => it.types().collect(),
                    _ => Vec::new(),
                };
                for (idx, comp) in i.components.iter().enumerate() {
                    if !self.missing_walk(
                        comp,
                        o_comps.get(idx),
                        ast_comps.get(idx),
                        child_ctx.as_deref(),
                        tyvars,
                        names,
                        decl,
                        all,
                        any,
                    ) {
                        return false;
                    }
                }
                true
            }
            Type::Captured(c) => {
                let mut sink = Vec::new();
                let lower_ok = self.missing_walk(
                    &c.lower, None, None, ctx, tyvars, names, decl, all, &mut sink,
                );
                let bound_ok = match &c.wildcard {
                    Wildcard::Extends(b) | Wildcard::Super(b) => {
                        self.missing_walk(b, None, None, ctx, tyvars, names, decl, all, &mut sink)
                    }
                    Wildcard::Unbounded => true,
                };
                lower_ok && bound_ok
            }
            _ => true,
        }
    }

    fn ecj_missing_type_info(
        &self,
        cand: &crate::resolve::Cand,
        targ_names: &[Option<String>],
        arg_count: usize,
        kind: MissingKind,
        expr_stmt: bool,
    ) -> Option<(String, String)> {
        if !targ_names.iter().any(|n| n.is_some()) {
            return None;
        }
        let (tyvars, orig_params, orig_ret, orig_thrown) =
            match cand.method.and_then(|m| self.model().method(m)) {
                Some(i) => (
                    i.type_params.to_vec(),
                    i.params.to_vec(),
                    Some(i.ret.clone()),
                    i.throws.to_vec(),
                ),
                None => (Vec::new(), Vec::new(), None, Vec::new()),
            };
        let decl = self.ecj_decl_asts(cand);
        let mut ret_all = Vec::new();
        let mut sink = Vec::new();
        if !self.missing_walk(
            &cand.ret,
            orig_ret.as_ref(),
            decl.ret.as_ref(),
            None,
            &tyvars,
            targ_names,
            &decl,
            &mut ret_all,
            &mut sink,
        ) {
            return None;
        }
        let mut per_param: Vec<Vec<String>> = Vec::new();
        let mut any_names: Vec<String> = Vec::new();
        for (i, p) in cand.params.iter().enumerate() {
            let mut all = Vec::new();
            let mut any = Vec::new();
            if !self.missing_walk(
                p,
                orig_params.get(i),
                decl.params.get(i).and_then(|o| o.as_ref()),
                None,
                &tyvars,
                targ_names,
                &decl,
                &mut all,
                &mut any,
            ) {
                return None;
            }
            any_names.extend(any);
            per_param.push(all);
        }
        let mut thrown_all = Vec::new();
        for (i, t) in cand.thrown.iter().enumerate() {
            let mut all = Vec::new();
            let mut s = Vec::new();
            if !self.missing_walk(
                t,
                orig_thrown.get(i),
                decl.thrown.get(i).and_then(|o| o.as_ref()),
                None,
                &tyvars,
                targ_names,
                &decl,
                &mut all,
                &mut s,
            ) {
                return None;
            }
            thrown_all.extend(all);
        }
        let params_missing = per_param.iter().any(|v| !v.is_empty());
        if ret_all.is_empty() && !params_missing && thrown_all.is_empty() {
            return None;
        }
        if kind == MissingKind::Method && expr_stmt && !params_missing && thrown_all.is_empty() {
            return None;
        }
        if kind != MissingKind::ExplicitCtor
            && cand.varargs
            && arg_count < cand.params.len()
            && (kind == MissingKind::Allocation || ret_all.is_empty())
            && per_param[..arg_count].iter().all(|v| v.is_empty())
        {
            return None;
        }
        let first = if !ret_all.is_empty() {
            ret_all[0].clone()
        } else if params_missing {
            per_param.iter().find(|v| !v.is_empty()).unwrap()[0].clone()
        } else {
            thrown_all[0].clone()
        };
        let mut parts: Vec<String> = Vec::new();
        for (i, p) in cand.params.iter().enumerate() {
            if cand.varargs && i + 1 == cand.params.len() {
                match p {
                    Type::Array(e) => parts.push(format!("{}...", self.types().display(e))),
                    _ => parts.push(format!("{}...", self.types().display(p))),
                }
            } else {
                parts.push(self.types().display(p));
            }
        }
        let mut shown = parts.join(", ");
        let mut rest = any_names.iter();
        let mut out = String::new();
        while let Some(at) = shown.find("<any>") {
            let Some(name) = rest.next() else {
                break;
            };
            out.push_str(&shown[..at]);
            out.push_str(name);
            shown = shown[at + "<any>".len()..].to_string();
        }
        out.push_str(&shown);
        Some((out, first))
    }

    fn targ_bare_primitive(ta: &ast::TypeArguments) -> bool {
        ta.syntax().descendants().any(|n| {
            n.kind() == VOID_TYPE
                || (n.kind() == PRIMITIVE_TYPE
                    && !n.parent().is_some_and(|p| p.kind() == ARRAY_TYPE))
        })
    }

    fn ecj_is_object(&self, ty: &Type) -> bool {
        matches!(ty, Type::Class(c) if c.class == self.syms().object && c.args.is_empty() && c.outer.is_none())
    }

    fn ecj_arg_compat(&self, x: &Type, y: &Type) -> bool {
        if x == y && !self.missing_leaf(x) {
            return true;
        }
        match y {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => true,
                Wildcard::Extends(b) => self.ecj_bound_compat(x, b),
                Wildcard::Super(b) => self.ecj_bound_compat(b, x),
            },
            _ => match x {
                Type::Wildcard(w) => match &**w {
                    Wildcard::Unbounded => !self.missing_leaf(y),
                    Wildcard::Extends(b) => self.ecj_bound_compat(b, y),
                    Wildcard::Super(b) => self.ecj_bound_compat(b, y),
                },
                _ => {
                    if !self.missing_leaf(x) && !self.missing_leaf(y) {
                        self.types().is_same_type(x, y)
                    } else {
                        false
                    }
                }
            },
        }
    }

    fn ecj_missing_compat(&self, a: &Type, bound: &Type) -> bool {
        if (a == bound && !self.missing_leaf(a)) || self.ecj_is_object(bound) {
            return true;
        }
        match (a, bound) {
            (Type::Class(ac), Type::Class(bc)) => {
                if crate::enter::is_unresolved_class(self.model(), ac.class) && ac.args.is_empty() {
                    return false;
                }
                let Some(view) = self.types().as_super(a, bc.class) else {
                    return false;
                };
                let Type::Class(vc) = &view else {
                    return false;
                };
                if vc.class != bc.class {
                    return false;
                }
                if bc.args.is_empty() || vc.args.is_empty() {
                    return true;
                }
                if vc.args.len() != bc.args.len() {
                    return false;
                }
                vc.args
                    .iter()
                    .zip(bc.args.iter())
                    .all(|(x, y)| self.ecj_arg_compat(x, y))
            }
            (Type::Array(ea), Type::Array(eb)) => self.ecj_bound_compat(ea, eb),
            (Type::Array(_), Type::Class(bc)) => self.types().as_super(a, bc.class).is_some(),
            _ => false,
        }
    }

    pub(crate) fn ecj_bound_compat(&self, a: &Type, bound: &Type) -> bool {
        if (a == bound && !self.missing_leaf(a)) || self.ecj_is_object(bound) {
            return true;
        }
        if !self.missing_leaf(a) && !self.missing_leaf(bound) {
            return self.types().is_subtype_unchecked(a, bound) != crate::generics::Conversion::No;
        }
        match a {
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) => self.ecj_bound_compat(b, bound),
                Wildcard::Super(b) => self.ecj_bound_compat(b, bound),
                Wildcard::Unbounded => true,
            },
            Type::Captured(c) => match &c.wildcard {
                Wildcard::Extends(b) => self.ecj_bound_compat(b, bound),
                Wildcard::Super(b) => self.ecj_bound_compat(b, bound),
                Wildcard::Unbounded => true,
            },
            _ => self.ecj_missing_compat(a, bound),
        }
    }

    pub(crate) fn ecj_mref_type_missing(&self, t: &Type) -> bool {
        self.ecj_mref_direct_missing(t) || self.may_be_bad_class(t)
    }

    fn ecj_mref_direct_missing(&self, t: &Type) -> bool {
        match t {
            Type::Error => true,
            Type::Class(c) => {
                if crate::enter::is_unresolved_class(self.model(), c.class) {
                    match &c.outer {
                        None => true,
                        Some(outer) => self.ecj_mref_direct_missing(outer),
                    }
                } else {
                    c.outer
                        .as_ref()
                        .is_some_and(|o| self.ecj_mref_direct_missing(o))
                        || c.args.iter().any(|a| self.ecj_mref_direct_missing(a))
                }
            }
            Type::Array(e) => self.ecj_mref_direct_missing(e),
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => self.ecj_mref_direct_missing(b),
                Wildcard::Unbounded => false,
            },
            Type::Captured(c) => {
                self.ecj_mref_direct_missing(&c.lower)
                    || match &c.wildcard {
                        Wildcard::Extends(b) | Wildcard::Super(b) => {
                            self.ecj_mref_direct_missing(b)
                        }
                        Wildcard::Unbounded => false,
                    }
            }
            Type::Intersection(i) => i.components.iter().any(|c| self.ecj_mref_direct_missing(c)),
            _ => false,
        }
    }

    pub(crate) fn ecj_mref_bounds(&self, mid: MethodId, v: TypeVarId) -> (bool, Vec<(Type, bool)>) {
        let Some(info) = self.model().type_var_info(v) else {
            return (false, Vec::new());
        };
        let decl = self.ecj_decl_asts_of(mid);
        if let Some(bounds) = decl.bounds.get(info.name.as_str())
            && !bounds.is_empty()
            && let Some(idx) = decl.scope_index
        {
            let mvars: Vec<TypeVarId> = self
                .model()
                .method(mid)
                .map(|i| i.type_params.to_vec())
                .unwrap_or_default();
            let mut scope = self.cx.sources.type_scope(self.model(), idx);
            for v in &mvars {
                if let Some(vinfo) = self.model().type_var_info(*v) {
                    scope.vars.push((vinfo.name, *v, false));
                }
            }
            let mut out: Vec<(Type, bool)> = Vec::new();
            for (i, b) in bounds.iter().enumerate() {
                let ty = scope.ecj_preserved_type(b);
                let (names, problem) = scope.ecj_missing_type_names(b);
                let missing = (!problem && !names.is_empty()) || self.may_be_bad_class(&ty);
                if i > 0
                    && !missing
                    && let Type::Class(c) = &ty
                    && !self.types().is_interface(c.class)
                {
                    continue;
                }
                out.push((ty, missing));
            }
            return (true, out);
        }
        (
            false,
            info.bounds()
                .map(|b| (b.clone(), self.ecj_mref_type_missing(b)))
                .collect(),
        )
    }

    fn ecj_decl_bound_display(
        &self,
        decl: &EcjDeclAsts,
        tvar: &merapi_model::TypeVarInfo,
        mvars: &[TypeVarId],
    ) -> Option<String> {
        let bounds = decl.bounds.get(tvar.name.as_str())?;
        let first = bounds.first()?;
        let names = self.ecj_decl_ast_names(decl, first, mvars);
        if names.is_empty() {
            return None;
        }
        let idx = decl.scope_index?;
        let scope = self.cx.sources.type_scope(self.model(), idx);
        let mut shown: Vec<String> = Vec::new();
        for (i, b) in bounds.iter().enumerate() {
            let ty = scope.ecj_preserved_type(b);
            let is_iface = matches!(&ty, Type::Class(c) if self.types().is_interface(c.class));
            if i == 0 || is_iface {
                shown.push(self.types().display(&ty));
            }
        }
        Some(shown.join(" & "))
    }

    fn ecj_type_var_bounds(
        &self,
        cand: &crate::resolve::Cand,
        site_ty: &Type,
        tvar: &merapi_model::TypeVarInfo,
    ) -> Vec<(Type, bool)> {
        let site_members = !cand.is_static() && self.types().is_generic(cand.owner);
        let mut bounds: Vec<(Type, bool)> = Vec::new();
        if let Some(cb) = &tvar.class_bound {
            bounds.push((
                if site_members {
                    self.types().member_type(site_ty, cand.owner, cb)
                } else {
                    cb.clone()
                },
                true,
            ));
        }
        for ib in tvar.interface_bounds.iter() {
            bounds.push((
                if site_members {
                    self.types().member_type(site_ty, cand.owner, ib)
                } else {
                    ib.clone()
                },
                false,
            ));
        }
        bounds
    }

    fn ecj_array_bound_accept(
        &self,
        cand: &crate::resolve::Cand,
        site_ty: &Type,
        targs: &[Type],
    ) -> bool {
        let Some(info) = cand.method.and_then(|m| self.model().method(m)) else {
            return false;
        };
        if cand.raw_site.is_some()
            || cand.varargs
            || info.type_params.is_empty()
            || targs.len() != info.type_params.len()
        {
            return false;
        }
        let decl = self.ecj_decl_asts(cand);
        let mut skipped_array = false;
        for (i, v) in info.type_params.iter().enumerate() {
            let Some(tvar) = self.model().type_var_info(*v) else {
                return false;
            };
            if self
                .ecj_decl_bound_display(&decl, tvar, &info.type_params)
                .is_some()
            {
                return false;
            }
            for (b, is_class) in self.ecj_type_var_bounds(cand, site_ty, tvar) {
                let bound_sub = self.types().subst(&b, &info.type_params, targs);
                if matches!(bound_sub, Type::Array(_)) {
                    skipped_array = true;
                    continue;
                }
                if is_class && self.ecj_is_object(&bound_sub) {
                    continue;
                }
                if !self.ecj_bound_compat(&targs[i], &bound_sub) {
                    return false;
                }
            }
        }
        skipped_array
    }

    fn ecj_bound_mismatch(
        &self,
        cand: &crate::resolve::Cand,
        site_ty: &Type,
        targs: &[Type],
        targ_names: &[Option<String>],
    ) -> Option<(String, String, String)> {
        let info = cand.method.and_then(|m| self.model().method(m))?;
        if cand.raw_site.is_some()
            || info.type_params.is_empty()
            || targs.len() != info.type_params.len()
        {
            return None;
        }
        let decl = self.ecj_decl_asts(cand);
        let mut missing_bounds: Vec<Option<String>> = Vec::new();
        for v in info.type_params.iter() {
            let tvar = self.model().type_var_info(*v)?;
            missing_bounds.push(self.ecj_decl_bound_display(&decl, tvar, &info.type_params));
        }
        for (i, v) in info.type_params.iter().enumerate() {
            let tvar = self.model().type_var_info(*v)?;
            let shown_targ = self.types().display(&targs[i]);
            let inferred = match targ_names.get(i).and_then(|n| n.as_deref()) {
                Some(n) => shown_targ.replace("<any>", n),
                None => shown_targ,
            };
            if let Some(bound) = &missing_bounds[i] {
                return Some((inferred, tvar.name.as_str().to_string(), bound.clone()));
            }
            let bounds = self.ecj_type_var_bounds(cand, site_ty, tvar);
            let bound_display = bounds
                .iter()
                .filter(|(b, _)| !matches!(b, Type::Array(_)))
                .map(|(b, _)| self.types().display(b))
                .collect::<Vec<_>>()
                .join(" & ");
            for (b, is_class) in &bounds {
                let bound_sub = self.types().subst(b, &info.type_params, targs);
                if matches!(bound_sub, Type::Array(_)) {
                    continue;
                }
                if *is_class && self.ecj_is_object(&bound_sub) {
                    continue;
                }
                if !self.ecj_bound_compat(&targs[i], &bound_sub) {
                    return Some((inferred, tvar.name.as_str().to_string(), bound_display));
                }
            }
        }
        None
    }

    fn ecj_bound_owner_display(&self, owner: ClassId) -> String {
        let simple = self.types().class_symbol(owner);
        let params = self.types().type_params(owner);
        if params.is_empty() {
            simple
        } else {
            let names: Vec<String> = params
                .iter()
                .map(|v| self.types().display(&Type::TypeVar(*v)))
                .collect();
            format!("{simple}<{}>", names.join(", "))
        }
    }

    pub(crate) fn ecj_orig_params(&self, cand: &crate::resolve::Cand) -> String {
        let Some(info) = cand.method.and_then(|m| self.model().method(m)) else {
            return self.types().display_list(&cand.params);
        };
        let mut parts = Vec::new();
        for (i, p) in info.params.iter().enumerate() {
            if info.is_varargs() && i + 1 == info.params.len() {
                match p {
                    Type::Array(e) => parts.push(format!("{}...", self.ecj_render_type(e))),
                    _ => parts.push(format!("{}...", self.ecj_render_type(p))),
                }
            } else {
                parts.push(self.ecj_render_type(p));
            }
        }
        parts.join(", ")
    }

    fn ecj_invocation_args(&self, args: &[Expr]) -> String {
        args.iter()
            .map(|a| match &a.ty {
                Type::Primitive(p) => self.types().display(&self.syms().boxed(*p)),
                Type::Null => "null".to_string(),
                t => self.types().display(t),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn record_call_type_args(
        &mut self,
        list: &ast::TypeArguments,
        class: ClassId,
        method: merapi_model::MethodId,
        types: &[Type],
    ) {
        if !self.cx.sources.options.ecj.null_types || self.speculative {
            return;
        }
        let Some(info) = self.model().method(method) else {
            return;
        };
        let entry = (class, info.name, info.descriptor, types.to_vec());
        self.cx
            .sources
            .ecj_call_targs
            .lock()
            .entry(self.cx.file)
            .or_default()
            .insert(start(list.syntax()), entry);
    }

    fn record_call_type_args_by_ref(
        &mut self,
        list: &ast::TypeArguments,
        method: &crate::ir::MemberRef,
        types: &[Type],
    ) {
        if self.speculative {
            return;
        }
        let entry = (method.owner, method.name, method.descriptor, types.to_vec());
        self.cx
            .sources
            .ecj_call_targs
            .lock()
            .entry(self.cx.file)
            .or_default()
            .insert(start(list.syntax()), entry);
    }

    pub(crate) fn ecj_wildcard_argument(&mut self, ta: &ast::TypeArguments) -> bool {
        if !self.syms().ecj {
            return false;
        }
        let mut found = false;
        for a in ta.args() {
            if let ast::Type::WildcardType(w) = &a {
                let at = Span::new(self.cx.file, crate::unused::trimmed_range(w.syntax()));
                self.error(messages::ECJ_WILDCARD_ARGUMENT, at, &[]);
                found = true;
            }
        }
        found
    }

    pub(crate) fn ctor_type_args(
        &mut self,
        node: &SyntaxNode,
    ) -> Result<(Option<Vec<Type>>, Vec<crate::annotate::TypeAnno>), ()> {
        let Some(ta) = node.children().find_map(ast::TypeArguments::cast) else {
            return Ok((None, Vec::new()));
        };
        let mut diags = Vec::new();
        if self.ecj_wildcard_argument(&ta) {
            return Err(());
        }
        let resolved = if self.cx.sources.options.ecj.active {
            self.scope.type_args_ecj_lenient(&ta, &mut diags)
        } else {
            self.scope.type_args(&ta, &mut diags)
        };
        self.diags.extend(diags);
        if self.syms().ecj {
            for (n, t) in ta.args().zip(resolved.iter().flatten()) {
                self.deprecated_in(&n, t);
            }
        }
        let mut annos = Vec::new();
        for (i, a) in ta.args().enumerate() {
            let ty = resolved.as_ref().and_then(|ts| ts.get(i));
            annos.extend(
                self.expr_type_annotations(a.syntax(), ty.unwrap_or(&Type::Error))
                    .into_iter()
                    .map(|(c, p, _)| (c, p, 0x48, i as u8)),
            );
        }
        resolved.map(|t| (Some(t), annos)).ok_or(())
    }

    pub(crate) fn defer_missing_instance(
        &mut self,
        mark: usize,
        class: ClassId,
        range: TextRange,
        key: merapi_diag::MessageKey,
    ) -> bool {
        let outer = self.cx.sources.instance_outer_class(self.model(), class);
        let found = self.diags.get(mark).filter(|_| self.syms().ecj);
        let missing = found.is_some_and(|d| {
            d.key == messages::NON_STATIC_THIS || d.key == messages::ENCL_CLASS_REQUIRED
        });
        let (true, true, Some(outer)) = (missing, self.diags.len() == mark + 1, outer) else {
            return false;
        };
        self.diags.truncate(mark);
        let shown = crate::unused::Short(self.model()).short_class(outer);
        self.error(key, Span::new(self.cx.file, range), &[shown]);
        true
    }

    pub fn add_ctor_outer(
        &mut self,
        call: &mut Expr,
        site: ClassId,
        qualifier: Option<Expr>,
        qualifier_at: Option<Span>,
        at: Span,
        pos: TextSize,
    ) {
        let sources = self.cx.sources;
        if !self.syms().ecj
            && sources.options.javac >= 25
            && let Some(node) = sources.class_node(self.cx.index)
            && self.local_class_from_static(site, &node, at.range.start())
        {
            *call = Expr::error(pos);
            return;
        }
        if !sources.has_outer_instance(self.model(), site) {
            if qualifier.is_some() && self.syms().ecj {
                let (at, shown) = if self.syms().ecj {
                    let shown = crate::unused::Short(self.model()).raw_short(site);
                    (qualifier_at.unwrap_or(at), shown)
                } else {
                    let shown = self.types().class_symbol(site);
                    let from = qualifier_at.map_or(at, |s| {
                        Span::new(self.cx.file, TextRange::empty(s.range.end()))
                    });
                    (from, shown)
                };
                self.error(messages::ILLEGAL_QUALIFIER_NOT_INNER, at, &[shown]);
            }
            return;
        }
        let outer = match qualifier {
            Some(q) => Some(q),
            None => self.outer_instance_of(site, true, Some(at), pos),
        };
        match outer {
            Some(o) => Self::insert_outer_arg(call, o),
            None => *call = Expr::error(pos),
        }
    }

    pub fn resolve_ctor_call(
        &mut self,
        site: ClassId,
        args: Vec<Expr>,
        pos: TextSize,
        at: Span,
    ) -> Expr {
        let site_ty = if site == self.cx.class {
            self.cx.this_type.clone()
        } else {
            match &self.cx.info.superclass {
                Some(t) if t.class_id() == Some(site) => t.clone(),
                _ => Type::class(site),
            }
        };
        let cargs = crate::infer::CallArgs {
            types: args
                .iter()
                .map(|a| merapi_types::ArgType::Standalone(a.ty.clone()))
                .collect(),
            poly: Vec::new(),
            list: None,
            exprs: args,
        };
        let ctx = crate::infer::CallContext {
            expected: None,
            poly: false,
            forced: None,
            plain: false,
        };
        let mut call = self
            .resolve_ctor_call_typed_with(site, &site_ty, cargs, ctx, false, None, pos, at, false)
            .0;
        if !call.is_error() {
            self.add_ctor_outer(&mut call, site, None, None, at, pos);
        }
        call
    }

    #[allow(clippy::too_many_arguments)]
    pub fn resolve_ctor_call_typed(
        &mut self,
        site: ClassId,
        site_ty: &Type,
        cargs: crate::infer::CallArgs<'c>,
        ctx: crate::infer::CallContext,
        diamond: bool,
        targs: Option<&[Type]>,
        pos: TextSize,
        at: Span,
    ) -> (Expr, Type) {
        self.resolve_ctor_call_typed_with(site, site_ty, cargs, ctx, diamond, targs, pos, at, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_ctor_call_typed_with(
        &mut self,
        site: ClassId,
        site_ty: &Type,
        cargs: crate::infer::CallArgs<'c>,
        ctx: crate::infer::CallContext,
        diamond: bool,
        targs: Option<&[Type]>,
        pos: TextSize,
        at: Span,
        cache_ctor: bool,
    ) -> (Expr, Type) {
        if !self.cx.sources.options.ecj.active {
            return self.resolve_ctor_call_inner(
                site, site_ty, cargs, ctx, diamond, targs, pos, at, cache_ctor,
            );
        }
        let object = (self.select_super
            && !diamond
            && self.cx.info.superclass_id() == Some(site)
            && self.types().is_final(site))
        .then(|| self.syms().object_type());
        let (site, site_ty) = match &object {
            Some(object) => (self.syms().object, object),
            None => (site, site_ty),
        };
        let saved = self.ecj_site.replace(site_ty.clone());
        let out = self.resolve_ctor_call_inner(
            site, site_ty, cargs, ctx, diamond, targs, pos, at, cache_ctor,
        );
        self.ecj_site = saved;
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_ctor_call_inner(
        &mut self,
        site: ClassId,
        site_ty: &Type,
        mut cargs: crate::infer::CallArgs<'c>,
        ctx: crate::infer::CallContext,
        diamond: bool,
        targs: Option<&[Type]>,
        pos: TextSize,
        at: Span,
        cache_ctor: bool,
    ) -> (Expr, Type) {
        let identity_new = self.identity_new.take();
        if self.select_super
            && site != self.syms().object
            && !self.syms().ecj
            && !self.cx.info.flags.contains(Flags::ENUM)
            && self.cx.info.superclass_id() == Some(site)
            && self.model().class_name(site).as_str() == "java/lang/Enum"
        {
            let name = Expr::constant(Const::String(Arc::from([])), self.syms().string_type(), pos);
            let ordinal = Expr::constant(Const::Int(0), Type::Primitive(PrimitiveType::Int), pos);
            cargs.types.splice(
                0..0,
                [&name, &ordinal].map(|arg| merapi_types::ArgType::Standalone(arg.ty.clone())),
            );
            cargs.exprs.splice(0..0, [name, ordinal]);
            cargs.poly.splice(0..0, [None, None]);
        }
        let ecj_decl_ctor = self.ecj_decl_ctor.take();
        let ecj_missing_ctor = self.ecj_missing_ctor.take();
        let ecj_hidden_ctor =
            self.cx.sources.options.ecj.active && self.inaccessible_member_class(site_ty).is_some();
        let ecj_args_bail = ecj_hidden_ctor
            && cargs.list.as_ref().is_some_and(|list| {
                list.args()
                    .zip(&cargs.exprs)
                    .zip(&cargs.types)
                    .enumerate()
                    .any(|(i, ((node, expr), ty))| {
                        self.ecj_arg_error(
                            &node,
                            expr,
                            ty,
                            cargs.poly.get(i).is_some_and(Option::is_some),
                        )
                    })
            });
        let (cands, hidden) = if diamond && self.types().is_interface(site) {
            let object = self.syms().object;
            self.ctor_candidates_for(&self.syms().object_type(), object, targs, cache_ctor)
        } else {
            self.ctor_candidates_for(site_ty, site, targs, cache_ctor)
        };
        let name = self.types().class_symbol(site);
        let bad_at = crate::enter::span(at.file, pos, at.range.end());
        let diag_cands: &[crate::resolve::Cand] = if self.cx.sources.options.ecj.active {
            &cands
        } else {
            hidden
                .as_ref()
                .map(|h| h.cands.as_slice())
                .unwrap_or(&cands)
        };
        if self.cx.sources.options.ecj.active && !cargs.has_poly() {
            let shown = if cands.is_empty() {
                hidden.as_ref().and_then(|h| h.ecj_first.clone())
            } else {
                self.ecj_hidden_applies(hidden.as_ref(), &cands, &cargs.exprs)
            };
            if let Some(cand) = shown {
                if self.inaccessible_member_class(site_ty).is_none() {
                    let owner = self.ecj_short_type(site_ty);
                    let params = self.ecj_orig_params(&cand);
                    self.error(messages::ECJ_CONSTRUCTOR_NOT_VISIBLE, at, &[owner, params]);
                }
                return (Expr::error(pos), Type::Error);
            }
        }
        if cands.is_empty() {
            if let Some(hidden) = &hidden
                && let Some(class) = self.bad_param_access(
                    &hidden.cands,
                    &cargs.exprs,
                    &cargs.poly,
                    &cargs.types,
                    "<init>",
                    site,
                    bad_at,
                    at,
                )
            {
                self.bad_arg_types.insert(pos, Type::class(class));
                return (Expr::error(pos), Type::Error);
            }
            let chosen = hidden.as_ref().filter(|h| {
                !self.syms().ecj && !diamond && !cargs.has_error() && !h.cands.is_empty()
            });
            if let Some(h) = chosen {
                if self.report_hidden_only(h, site_ty, &cargs, targs, "<init>", site, at, true) {
                    return (Expr::error(pos), Type::Error);
                }
                if let [cand] = h.cands.as_slice() {
                    let (_, params) = self.declared_method_text(cand);
                    let mut desc = format!("{name}({params})");
                    if !self.cx.sources.options.ecj.active
                        && let Some(info) = cand.method.and_then(|m| self.model().method(m))
                    {
                        let tvars =
                            crate::check::type_params_prefix(self.types(), &info.type_params);
                        desc = format!("{tvars}{desc}");
                    }
                    self.error(Self::access_error_key(cand.flags), at, &[desc, name]);
                    let created = site_ty.clone();
                    return (Expr::new(ExprKind::Error, created.clone(), pos), created);
                }
            }
            match hidden.as_ref().map(|h| h.flags) {
                Some(flags) => {
                    let mut desc = format!("{name}({})", self.arg_list(&cargs.exprs));
                    if !self.cx.sources.options.ecj.active
                        && let Some(h) = &hidden
                        && let [cand] = h.cands.as_slice()
                        && let Some(info) = cand.method.and_then(|m| self.model().method(m))
                    {
                        let params = self.types().method_params(
                            cand.method,
                            &info.params,
                            info.is_varargs(),
                        );
                        let mut tvars: Vec<merapi_model::TypeVarId> = if diamond {
                            self.model()
                                .complete(cand.owner)
                                .map(|c| c.type_params.to_vec())
                                .unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        tvars.extend(info.type_params.iter().copied());
                        let tvars = crate::check::type_params_prefix(self.types(), &tvars);
                        desc = format!("{tvars}{name}({params})");
                    }
                    self.error(Self::access_error_key(flags), at, &[desc, name]);
                }
                None if self.model().complete(site).is_ok_and(|i| {
                    !i.methods
                        .iter()
                        .any(merapi_model::MethodInfo::is_constructor)
                }) && !cargs.has_error() =>
                {
                    let simple = name.rsplit('.').next().unwrap_or(&name).to_string();
                    let args = self.call_args_text(&cargs);
                    let location = self.types().location(site);
                    self.error(
                        messages::CANT_RESOLVE_CONSTRUCTOR,
                        at,
                        &[simple, args, location],
                    );
                }
                None => {}
            }
            return (Expr::error(pos), Type::Error);
        }
        let use_infer = self.types().mt.is_some()
            && (diamond
                || cargs.has_poly()
                || cands.iter().any(|c| c.infer)
                || targs.is_some_and(|t| self.compares_declared(&cands, t, &cargs.exprs)))
            || hidden.as_ref().is_some_and(|h| self.infers_hidden(h));
        let mut created = site_ty.clone();
        if ecj_args_bail {
            let pseudo: Vec<Expr> = match &cargs.list {
                Some(list) => list
                    .args()
                    .zip(&cargs.exprs)
                    .zip(&cargs.types)
                    .enumerate()
                    .map(|(i, ((node, expr), ty))| {
                        let mut e = expr.clone();
                        e.ty = self.ecj_arg_pseudo_type(
                            &node,
                            expr,
                            ty,
                            cargs.poly.get(i).is_some_and(Option::is_some),
                        );
                        e
                    })
                    .collect(),
                None => cargs.exprs.clone(),
            };
            let valid = matches!(self.select(&cands, &pseudo), Selection::Found(..));
            let arg_tys: Vec<Type> = pseudo.iter().map(|a| a.ty.clone()).collect();
            if !valid
                && let Some(bi) = self.ecj_decl_closest(&cands, &arg_tys)
                && let Some(m) = cands[bi].method
            {
                self.cx.sources.record_use(
                    crate::unused::Used::Method(m),
                    at.file,
                    at.range.start(),
                );
            }
        }
        let selected = if use_infer {
            if let Some(class) = self.bad_param_access(
                diag_cands,
                &cargs.exprs,
                &cargs.poly,
                &cargs.types,
                "<init>",
                site,
                bad_at,
                at,
            ) {
                self.bad_arg_types.insert(pos, Type::class(class));
                return (Expr::error(pos), Type::Error);
            }
            if !diamond && !self.syms().ecj && hidden.is_some() {
                self.hidden_candidates = hidden.clone().map(std::rc::Rc::new);
            }
            match self.resolve_inferred(
                site_ty,
                &cands,
                &mut cargs,
                targs,
                ctx,
                diamond.then_some(site),
                "<init>",
                site,
                at,
                at,
            ) {
                crate::infer::Outcome::Selected(c, p) => {
                    let mut c = c;
                    if diamond {
                        created = std::mem::replace(&mut c.ret, Type::Void);
                    }
                    Some((c, p))
                }
                crate::infer::Outcome::Partial(ty) => {
                    return (Expr::new(ExprKind::Error, ty.clone(), pos), ty);
                }
                crate::infer::Outcome::Failed => return (Expr::error(pos), Type::Error),
            }
        } else {
            if diamond {
                self.needs_inference_at(at, "diamond class instance creation");
                return (Expr::error(pos), Type::Error);
            }
            if let Some(class) = self.bad_param_access(
                diag_cands,
                &cargs.exprs,
                &[],
                &cargs.types,
                "<init>",
                site,
                bad_at,
                at,
            ) {
                self.bad_arg_types.insert(pos, Type::class(class));
                return (Expr::error(pos), Type::Error);
            }
            let selection = self.select(&cands, &cargs.exprs);
            let missing = self.ecj_missing_selection(&selection, &cands, &cargs.exprs);
            match selection {
                Selection::Found(i, phase) if !matches!(missing, Some((_, false))) => {
                    Some((cands[i].clone(), phase))
                }
                _ if self.syms().ecj && cargs.has_erroneous_type() => None,
                _ if let Some((i, exact)) = missing => match exact {
                    true => Some((cands[i].clone(), 1)),
                    false => {
                        self.ecj_missing_parameter(&cands[i], &cargs, "<init>", true, at, None);
                        None
                    }
                },
                Selection::Ambiguous(_, _) if cargs.has_error() => None,
                Selection::Found(..) => None,
                Selection::Ambiguous(a, b) => {
                    let (a, b) = (cands[a].clone(), cands[b].clone());
                    self.report_ambiguous(&a, &b, &name, at);
                    None
                }
                Selection::None => {
                    if self.cx.sources.options.ecj.active
                        && let Some((span, _kind, ns)) = &ecj_missing_ctor
                        && let Some(ts) = targs
                        && cands.iter().filter(|c| c.bad_type_args.is_some()).count() == 1
                        && let Some(bad) = cands.iter().find(|c| c.bad_type_args.is_some())
                        && let Some((inferred, param, bound)) =
                            self.ecj_bound_mismatch(bad, site_ty, ts, ns)
                    {
                        let owner = self.types().class_symbol(bad.owner);
                        let shown_owner = self.ecj_bound_owner_display(bad.owner);
                        let orig = self.ecj_orig_params(bad);
                        let shown_args = self.ecj_invocation_args(&cargs.exprs);
                        self.error(
                            messages::BOUND_MISMATCH_CONSTRUCTOR,
                            *span,
                            &[owner, orig, shown_owner, shown_args, inferred, param, bound],
                        );
                    }
                    if !cargs.has_error()
                        && !crate::enter::is_erroneous_type(self.model(), site_ty)
                        && !targs.is_some_and(|ts| {
                            ts.iter()
                                .any(|t| crate::enter::is_erroneous_type(self.model(), t))
                        })
                    {
                        let closest_info = if self.cx.sources.options.ecj.active
                            && let Some((explicit_ctor, _, _)) = ecj_decl_ctor
                            && targs.is_none()
                        {
                            let arg_tys: Vec<Type> =
                                cargs.exprs.iter().map(|a| a.ty.clone()).collect();
                            self.ecj_decl_closest(&cands, &arg_tys).and_then(|bi| {
                                self.ecj_decl_missing_info(
                                    &cands[bi],
                                    cargs.exprs.len(),
                                    true,
                                    explicit_ctor,
                                    false,
                                    false,
                                    true,
                                    false,
                                )
                                .map(|info| (cands[bi].owner, info))
                            })
                        } else {
                            None
                        };
                        if let Some((owner, (params, missing, _))) = closest_info {
                            let at_span = ecj_decl_ctor
                                .as_ref()
                                .and_then(|(_, span, _)| *span)
                                .unwrap_or(at);
                            let owner = if ecj_decl_ctor
                                .is_some_and(|(_, _, created_owner)| created_owner)
                            {
                                self.ecj_site_name(&created, owner)
                            } else {
                                self.types().class_symbol(owner)
                            };
                            self.error(
                                messages::MISSING_TYPE_IN_CONSTRUCTOR,
                                at_span,
                                &[owner, params, missing],
                            );
                        } else {
                            let args = &cargs.exprs;
                            let listed = self.with_hidden(&cands, hidden.as_ref(), args);
                            let mark = self.diags.len();
                            self.report_inapplicable(&listed, args, &name, site, at, true);
                            self.argument_errors_last(cargs.list.as_ref(), mark);
                        }
                    }
                    None
                }
            }
        };
        let arg_list = cargs.list.take();
        let args = cargs.exprs;
        let call = match selected {
            Some((cand, phase)) => {
                if cand.infer {
                    self.needs_inference_at(
                        at,
                        "generic constructor calls without explicit type arguments",
                    );
                    return (Expr::error(pos), Type::Error);
                }
                let decl_missing = if self.cx.sources.options.ecj.active
                    && let Some((explicit_ctor, _, _)) = ecj_decl_ctor
                {
                    self.ecj_decl_missing_info(
                        &cand,
                        args.len(),
                        true,
                        explicit_ctor,
                        targs.is_some(),
                        false,
                        false,
                        false,
                    )
                } else {
                    None
                };
                let param_missing = decl_missing.as_ref().is_some_and(|(_, _, p)| *p);
                if !(self.cx.sources.options.ecj.active
                    && self.ecj_decl_direct_param_missing(&cand, targs.is_some()))
                    && let Some(raw) = &cand.raw_site
                    && cand.erased_params_changed
                {
                    let raw_at = self.unchecked_constructor_span(at);
                    self.warn_unchecked_call(&cand, raw, raw_at);
                    if self.cx.sources.options.ecj.active
                        && let Some((true, Some(anon_at), true)) = ecj_decl_ctor
                    {
                        self.warn_unchecked_call(&cand, raw, anon_at);
                    }
                }
                let param_types = cand.translated_params(self.types(), None);
                if self.cx.sources.options.ecj.active
                    && let Some(ts) = targs
                    && let Some((inferred, param, bound)) = self.ecj_bound_mismatch(
                        &cand,
                        site_ty,
                        ts,
                        ecj_missing_ctor
                            .as_ref()
                            .map_or(&[][..], |(_, _, ns)| ns.as_slice()),
                    )
                {
                    let owner = self.types().class_symbol(cand.owner);
                    let shown_owner = self.ecj_bound_owner_display(cand.owner);
                    let orig = self.ecj_orig_params(&cand);
                    let shown_args = self.ecj_invocation_args(&args);
                    let span = ecj_missing_ctor.as_ref().map_or(at, |(span, _, _)| *span);
                    self.error(
                        messages::BOUND_MISMATCH_CONSTRUCTOR,
                        span,
                        &[owner, orig, shown_owner, shown_args, inferred, param, bound],
                    );
                    return (Expr::error(pos), created);
                }
                let mut missing_reported = false;
                if self.cx.sources.options.ecj.active
                    && let Some((span, kind, ns)) = &ecj_missing_ctor
                    && targs.is_some()
                    && let Some((params, missing)) =
                        self.ecj_missing_type_info(&cand, ns, args.len(), *kind, false)
                {
                    let owner = self.types().class_symbol(cand.owner);
                    self.error(
                        messages::MISSING_TYPE_IN_CONSTRUCTOR,
                        *span,
                        &[owner, params, missing],
                    );
                    missing_reported = true;
                }
                if !missing_reported && let Some((params, missing, _)) = decl_missing {
                    let ctor_span = ecj_decl_ctor.and_then(|(_, span, _)| span);
                    let owner = if ecj_decl_ctor.is_some_and(|(_, _, created_owner)| created_owner)
                    {
                        self.ecj_site_name(&created, cand.owner)
                    } else {
                        self.types().class_symbol(cand.owner)
                    };
                    self.error(
                        messages::MISSING_TYPE_IN_CONSTRUCTOR,
                        ctor_span.unwrap_or(at),
                        &[owner, params, missing],
                    );
                }
                if let Some(made) = arg_list.as_ref().and_then(|l| l.syntax().parent()) {
                    self.record_call(&made, &cand, diamond, targs.is_some());
                }
                if self.cx.sources.options.ecj.active {
                    self.ecj_call_casts(
                        None,
                        Some(&created),
                        pos,
                        "<init>",
                        targs,
                        arg_list.clone(),
                        &cands,
                        &cand,
                        &args,
                        &cargs.types,
                    );
                }
                if !self.syms().ecj
                    && let Some(class) = self.walked_missing()
                {
                    return (self.missing_result(class, at), created);
                }
                if !ecj_args_bail {
                    self.check_deprecated_cand(&cand, at);
                    if self.syms().ecj {
                        let member = Some((cand.name.as_str(), cand.descriptor.as_str()));
                        self.ecj_preview_api(cand.flags, cand.owner, member, at.range);
                        let made = arg_list.as_ref().and_then(|l| l.syntax().parent());
                        if let Some(made) = made
                            .as_ref()
                            .filter(|_| self.cx.sources.options.ecj.unused_type_arguments)
                            .filter(|m| has_type_arguments(m))
                        {
                            self.ecj_unused_type_arguments(&cand, Some(&created), made);
                        }
                        let warned = flagged(cand.flags)
                            || diamond
                                && (self.cx.sources.options.ecj.deprecation
                                    && flagged(self.class_deprecation(cand.owner))
                                    || self.ecj_restriction(cand.owner).is_some());
                        let called = self.ecj_restriction(cand.owner).and_then(|_| {
                            let made = made.as_ref();
                            made.map_or_else(
                                || self.ecj_constant_range(at),
                                crate::ecj_deprecation::called_range,
                            )
                        });
                        let made = made.filter(|_| warned);
                        let whole = warned.then(|| self.ecj_implicit_range(at).unwrap_or(at.range));
                        let ranges = made.map_or([whole, None], |made| {
                            crate::ecj_deprecation::created_ranges(&made)
                        });
                        if diamond && let Some(range) = ranges[0] {
                            self.ecj_deprecated_diamond(cand.owner, &created, range);
                        }
                        if let Some(range) = called {
                            self.ecj_restricted_cand(&cand, Some(&created), range);
                        }
                        for range in ranges.into_iter().flatten() {
                            self.ecj_deprecated_cand(&cand, Some(&created), range);
                        }
                    }
                }
                self.check_call_args(
                    &cand,
                    phase,
                    &args,
                    arg_list.clone(),
                    crate::gattr::CallCtx {
                        at,
                        param_missing,
                        site: Some(&created),
                        arg_unchecked: None,
                    },
                );
                if let Some(clazz) = &identity_new {
                    self.identity_type_node(&created, clazz);
                }
                if self.inaccessible_varargs(
                    &cand,
                    phase,
                    arg_list.as_ref(),
                    pos,
                    Some(&created),
                    &args,
                ) {
                    return (Expr::error(pos), created);
                }
                self.warn_inexact_varargs(&cand, phase, &args, arg_list.as_ref());
                self.identity_args(cand.method, cand.flags, &args, arg_list);
                if let (Some(clazz), Some(_)) = (&identity_new, targs) {
                    let list = clazz
                        .parent()
                        .and_then(|n| n.children().find_map(ast::TypeArguments::cast));
                    self.identity_type_args(cand.method, list, targs);
                }
                self.warn_unsafe_varargs_args(&cand, phase, &args);
                let args = self.convert_args(&param_types, phase, args, pos);
                let member = MemberRef {
                    owner: site,
                    name: cand.name,
                    descriptor: cand.descriptor,
                    owner_is_interface: false,
                };
                Expr::new(
                    ExprKind::Invoke {
                        kind: InvokeKind::Special,
                        receiver: Some(Box::new(Expr::new(
                            ExprKind::This,
                            self.cx.this_type.clone(),
                            pos,
                        ))),
                        method: member,
                        args,
                        thrown: cand.thrown,
                        param_types,
                    },
                    Type::Void,
                    pos,
                )
            }
            None => Expr::error(pos),
        };
        (call, created)
    }

    fn erroneous_new(&mut self, n: &ast::NewExpr, pos: TextSize) -> Expr {
        let cargs = self.call_args(n.args());
        self.javac_recover_calls(&cargs);
        if let Some(body) = n.body() {
            self.recover_anonymous(&body, None, false);
        }
        Expr::error(pos)
    }

    pub(crate) fn type_found_req(&mut self, found: &Type, required: &str, node: &SyntaxNode) {
        let mut d = self.scope.type_found_req(found, required, node);
        d.where_clause = self.where_clause(std::slice::from_ref(found));
        self.diags.push(d);
    }

    pub(crate) fn new_expr_span(&self, node: &SyntaxNode, qualified: bool) -> Span {
        let new = match qualified && !self.syms().ecj {
            true => token_of(node, |k| k == NEW_KW),
            false => None,
        };
        let pos = new.map_or_else(|| start(node), |t| t.text_range().start());
        self.span_at(pos, node)
    }

    fn new_expr(&mut self, n: &ast::NewExpr) -> Expr {
        let node = n.syntax();
        let pos = start(node);
        let ctx = self.take_call_context();
        let qualifier = match n.outer() {
            Some(o) => {
                let v = self.expr(&o);
                if v.is_error() {
                    return self.erroneous_new(n, pos);
                }
                let ecj = self.syms().ecj;
                if !v.ty.is_reference()
                    || matches!(v.ty, Type::Null)
                    || ecj && matches!(v.ty, Type::Array(_))
                {
                    let (at, shown) = if ecj {
                        let shown = match v.ty {
                            Type::Null => "null".to_string(),
                            _ => self.display(&v.ty),
                        };
                        let range = crate::unused::trimmed_range(o.syntax());
                        (Span::new(self.cx.file, range), shown)
                    } else {
                        (self.span_of(o.syntax()), self.display(&v.ty))
                    };
                    let key = match v.ty {
                        Type::Void => messages::ENCLOSING_INSTANCE_VOID,
                        _ => messages::ENCLOSING_INSTANCE_NOT_REFERENCE,
                    };
                    self.error(key, at, &[shown]);
                    return self.erroneous_new(n, pos);
                }
                if !ecj {
                    let new = self.new_expr_span(node, true);
                    self.upcast_pos.insert(pos, new.range.start());
                }
                Some(v)
            }
            None => None,
        };
        if let Some(body) = n.body() {
            return self.anonymous_new(n, &body, qualifier, ctx);
        }
        let Some(ct) = n.ty() else {
            return Expr::error(pos);
        };
        self.created_type_annotations(&ct, false);
        let mut diags = Vec::new();
        let (created, diamond) = crate::enter::with_lenient_type_args(|| match &qualifier {
            Some(q) => self.qualified_member_type(q, &ct, &mut diags),
            None => self.scope.resolve_generic_class(&ct, &mut diags),
        });
        self.diags.extend(diags);
        if self.syms().ecj
            && ct.type_arguments().is_some()
            && self.inaccessible_member_class(&created).is_some()
        {
            let _ = self.call_args(n.args());
            return Expr::error(pos);
        }
        let new_annos: Vec<_> = self
            .collect_type_annos(node, &ast::Type::ClassType(ct.clone()), &created)
            .into_iter()
            .map(|(c, p, _)| (c, p, 0x44, 0))
            .collect();
        if self.new_wildcard_args(&ct, &created) {
            let _ = self.call_args(n.args());
            return Expr::error(pos);
        }
        if let Some(class) = created.class_id()
            && self.local_class_from_static(class, node, pos)
        {
            let _ = self.call_args(n.args());
            return Expr::new(ExprKind::Error, created, pos);
        }
        let non_generic = diamond && !self.check_diamond_generic(&ct, &created);
        let diamond = diamond && !non_generic;
        if diamond || (qualifier.is_some() && ct.type_arguments().is_some()) {
            self.diamond_inner_raw(&ct, &created, qualifier.as_ref().map(|q| &q.ty));
        }
        if diamond
            && node
                .children()
                .any(|c| ast::TypeArguments::can_cast(c.kind()))
        {
            self.diamond_explicit_params_error(&ct, &created);
            let _ = self.call_args(n.args());
            return Expr::error(pos);
        }
        if self.syms().ecj && qualifier.is_none() {
            self.ecj_parameterized_allocation(&ct, &created);
        }
        if let (Some(q), Some(class)) = (&qualifier, created.class_id()) {
            self.qualified_new_checks(n, &ct, q, class);
        }
        let variable = matches!(created, Type::TypeVar(_));
        if variable && !self.syms().ecj {
            self.type_found_req(&created, "class", ct.syntax());
        }
        let cargs = self.call_args(n.args());
        let args_failed = cargs.has_error();
        if args_failed && self.classifying && !self.syms().ecj && !variable {
            return match diamond {
                true => Expr::error(pos),
                false => self.creation_despite_errors(created, &cargs, None, pos),
            };
        }
        let at = self.new_expr_span(node, qualifier.is_some());
        if variable {
            if self.syms().ecj && !cargs.has_error() {
                let shown = self.display(&created);
                let at =
                    crate::sealed::type_ref_span(self.cx.file, &ast::Type::ClassType(ct.clone()));
                self.error(messages::ABSTRACT_INSTANTIATION, at, &[shown]);
                return Expr::new(ExprKind::Error, created, pos);
            }
            return Expr::error(pos);
        }
        let Some(class) = created.class_id() else {
            self.javac_recover_poly_args(&cargs);
            return Expr::error(pos);
        };
        if non_generic {
            return Expr::error(pos);
        }
        let Ok((targs, targ_annos)) = self.ctor_type_args(node) else {
            return Expr::error(pos);
        };
        if !diamond {
            self.validate_type(&ast::Type::ClassType(ct.clone()), &created, true);
        }
        let flags = self
            .model()
            .complete(class)
            .map(|i| i.flags)
            .unwrap_or(Flags(0));
        let enum_at = if self.syms().ecj {
            crate::sealed::type_ref_span(self.cx.file, &ast::Type::ClassType(ct.clone()))
        } else {
            at
        };
        if self.enum_instantiation_error(class, enum_at, &created) {
            if !diamond {
                return Expr::new(ExprKind::Error, created, pos);
            }
            return Expr::error(pos);
        }
        if flags.intersects(Flags(Flags::ABSTRACT.0 | Flags::INTERFACE.0)) {
            if self.syms().ecj {
                let name = crate::unused::Short(self.model()).short_type(&created);
                let at =
                    crate::sealed::type_ref_span(self.cx.file, &ast::Type::ClassType(ct.clone()));
                self.error(messages::ABSTRACT_INSTANTIATION, at, &[name]);
                return Expr::new(ExprKind::Error, created, pos);
            } else {
                self.drop_deferred_errors(n.args());
                let name = self.types().class_symbol(class);
                self.error(messages::ABSTRACT_INSTANTIATION, at, &[name]);
            }
            return Expr::error(pos);
        }
        let hidden_site = self.syms().ecj && self.inaccessible_member_class(&created).is_some();
        let site_ty = if diamond {
            self.diamond_at = Some(self.diamond_span(&ct));
            self.diamond_site(class, qualifier.as_ref(), &ct)
        } else {
            created
        };
        self.identity_new = self.identity_on().then(|| ct.syntax().clone());
        self.ecj_decl_ctor = Some((false, None, true));
        if self.cx.sources.options.ecj.active
            && let Some(ts) = &targs
            && let Some(ta) = node.children().find_map(ast::TypeArguments::cast)
        {
            let names = self.targ_missing_names(&ta, ts);
            if names.iter().any(|n| n.is_some()) {
                self.ecj_missing_ctor = Some((
                    Span::new(self.cx.file, crate::unused::trimmed_range(node)),
                    MissingKind::Allocation,
                    names,
                ));
            }
        }
        let allocated = self.syms().ecj.then(|| site_ty.clone());
        let prev_suppress = std::mem::replace(&mut self.suppress_ctor_errors, hidden_site);
        let mark = self.diags.len();
        let (call, created) = self.resolve_ctor_call_typed(
            class,
            &site_ty,
            cargs,
            ctx,
            diamond,
            targs.as_deref(),
            pos,
            at,
        );
        self.suppress_ctor_errors = prev_suppress;
        if diamond {
            self.show_diamond_constructor(mark, at, class);
        }
        if let Some(allocated) = allocated
            && call.is_error()
            && !diamond
            && !hidden_site
        {
            return Expr::new(ExprKind::Error, allocated, pos);
        }
        self.find_new_probe(node, &created);

        if matches!(call.kind, ExprKind::Error) && !call.is_error() {
            return call;
        }
        if let (ExprKind::Invoke { method, .. }, Some(ts), Some(list)) = (
            &call.kind,
            &targs,
            node.children().find_map(ast::TypeArguments::cast),
        ) && self.cx.sources.options.ecj.null_types
        {
            self.record_call_type_args_by_ref(&list, method, ts);
        }
        let mut e = match call.kind {
            ExprKind::Invoke {
                method,
                args,
                thrown,
                param_types,
                ..
            } => Expr::new(
                ExprKind::New {
                    class,
                    ctor: method,
                    args,
                    thrown,
                    param_types,
                    refs: Vec::new(),
                },
                created,
                pos,
            ),
            _ => return Expr::error(pos),
        };
        let sources = self.cx.sources;
        if sources.has_outer_instance(self.model(), class) {
            let mut deferred = false;
            let outer = match qualifier {
                Some(q) => {
                    let checked = match n.outer() {
                        Some(o) => self.qualifier_needs_null_check(&o, &q),
                        None => true,
                    };
                    if checked {
                        let ty = q.ty.clone();
                        Some(Expr::new(ExprKind::NullCheck(Box::new(q)), ty, pos))
                    } else {
                        Some(q)
                    }
                }
                None if self.syms().ecj
                    && self.model().complete(class).is_ok_and(|i| {
                        matches!(i.nesting, merapi_model::Nesting::Member { .. })
                    }) =>
                {
                    let mark = self.diags.len();
                    let outer = self.outer_instance_of(class, false, Some(at), pos);
                    deferred = outer.is_none()
                        && self.defer_missing_instance(
                            mark,
                            class,
                            crate::unused::trimmed_range(node),
                            crate::ecj_messages::MISSING_ENCLOSING_INSTANCE,
                        );
                    outer
                }
                None => self.outer_instance_of(class, false, Some(at), pos),
            };
            match outer {
                Some(o) => Self::insert_outer_arg(&mut e, o),
                None if deferred => return Expr::new(ExprKind::Error, e.ty.clone(), pos),
                None => return Expr::error(pos),
            }
        } else if qualifier.is_some() {
            if self.syms().ecj && !args_failed {
                self.unnecessary_enclosing_instance(n, &e.ty);
            }
            return Expr::new(ExprKind::Error, e.ty, pos);
        }
        e.annos = new_annos;
        e.annos.extend(targ_annos);
        if targs.is_some() {
            self.validate_type_arguments(
                node.children().find_map(ast::TypeArguments::cast).as_ref(),
            );
        }
        e
    }

    pub(crate) fn ecj_parameterized_allocation(&mut self, ct: &ast::ClassType, created: &Type) {
        self.ecj_parameterized_allocation_of(ct, created, false);
    }

    pub(crate) fn ecj_parameterized_allocation_of(
        &mut self,
        ct: &ast::ClassType,
        created: &Type,
        mut diamond: bool,
    ) {
        let mut q = ct.qualifier();
        let mut qualified_args = false;
        while let Some(c) = q {
            qualified_args |= c.type_arguments().is_some();
            q = c.qualifier();
        }
        if !qualified_args {
            return;
        }
        let Type::Class(c) = created else {
            return;
        };
        let sources = self.cx.sources;
        let mut cur = Some(c);
        while let Some(t) = cur {
            let member = self
                .model()
                .complete(t.class)
                .is_ok_and(|i| matches!(i.nesting, merapi_model::Nesting::Member { .. }));
            if member && !sources.has_outer_instance(self.model(), t.class) {
                return;
            }
            if !diamond && t.args.is_empty() && !self.types().type_params(t.class).is_empty() {
                return;
            }
            diamond = false;
            cur = match &t.outer {
                Some(Type::Class(o)) => Some(o),
                _ => None,
            };
        }
        let Some(outer) = &c.outer else {
            return;
        };
        let end = ct
            .name()
            .map_or(ct.syntax().text_range().end(), |n| n.text_range().end());
        let range = merapi_span::TextRange::new(ct.syntax().text_range().start(), end);
        let shown = [self.display(created), self.display(outer)];
        self.error(
            crate::ecj_messages::ILLEGAL_QUALIFIED_PARAMETERIZED_ALLOCATION,
            Span::new(self.cx.file, range),
            &shown,
        );
    }

    fn index_value(&mut self, e: &ast::Expr) -> Expr {
        let v = if !self.cx.sources.options.ecj.active
            && matches!(
                crate::lambda::strip_parens(e),
                ast::Expr::ConditionalExpr(_) | ast::Expr::SwitchExpr(_) | ast::Expr::MethodCall(_)
            ) {
            self.expr_to(e, &int_ty())
        } else {
            self.value(e)
        };
        if v.is_error() {
            return v;
        }
        let prim = match &v.ty {
            Type::Primitive(p) => Some(*p),
            other => self.unboxed(other),
        };
        match prim {
            Some(p) if is_integral(p) && unary_promote(p) == PrimitiveType::Int => {
                self.coerce(v, &int_ty())
            }
            _ => self.assign_convert(v, &int_ty(), e.syntax()),
        }
    }

    fn array_creation(&mut self, a: &ast::ArrayCreationExpr) -> Expr {
        let node = a.syntax();
        let pos = start(node);
        let Some(elem) = a.element_type() else {
            return Expr::error(pos);
        };
        let elem_node = elem;
        let elem = self.resolve_type_node(&elem_node);
        let check_raw = !self.cx.sources.options.ecj.active;
        self.validate_type(&elem_node, &elem, check_raw);
        let creation_annos = self.array_creation_annotations(node, &elem_node);
        let elem_annos: Vec<_> = self
            .collect_type_annos(node, &elem_node, &elem)
            .into_iter()
            .map(|(c, p, _)| (c, p, 0x44, 0))
            .collect();
        let hidden_elem = self.syms().ecj && self.inaccessible_member_class(&elem).is_some();
        if !hidden_elem && !matches!(elem, Type::Error) && !self.types().is_reifiable(&elem) {
            let initializer = node
                .children()
                .find(|c| self.syms().ecj && c.kind() == ARRAY_INITIALIZER);
            self.generic_array_creation(&elem, initializer.as_ref().unwrap_or(node));
            return Expr::error(pos);
        }
        let mut dims = Vec::new();
        for d in a.dim_exprs() {
            if let Some(e) = d.expr() {
                dims.push(self.index_value(&e));
            }
        }
        let total = dims.len() + a.extra_dims();
        let mut all_annos: Vec<_> = creation_annos
            .into_iter()
            .map(|(c, p, _)| (c, p, 0x44, 0))
            .collect();
        all_annos.extend(elem_annos.into_iter().map(|(c, p, code, idx)| {
            let mut np = vec![(0u8, 0u8); total];
            np.extend(p);
            (c, np, code, idx)
        }));
        let elem_annos = all_annos;
        if matches!(elem, Type::Error) {
            return Expr::error(pos);
        }
        let mut ty = elem;
        for _ in 0..total.max(1) {
            ty = Type::array(ty);
        }
        if let Some(init) = a.initializer() {
            let mut out = self.array_literal(&init, &ty);
            if !self.syms().ecj && out.pos != pos {
                self.upcast_pos.insert(out.pos, pos);
            }
            out.annos = elem_annos;
            return out;
        }
        if crate::check::array_dims(&ty) > 255 {
            let at = self.span_at(pos, node);
            self.error(messages::LIMIT_DIMENSIONS, at, &[]);
        }
        let mut out = Expr::new(ExprKind::NewArray { dims }, ty, pos);
        out.annos = elem_annos;
        out
    }

    fn generic_array_creation(&mut self, elem: &Type, node: &SyntaxNode) {
        let shown = self.display(element_of(elem));
        let at = match self.syms().ecj {
            true => Span::new(self.cx.file, crate::unused::trimmed_range(node)),
            false => self.span_at(start(node), node),
        };
        self.error(messages::GENERIC_ARRAY_CREATION, at, &[shown]);
    }

    pub fn array_literal(&mut self, init: &ast::ArrayInitializer, ty: &Type) -> Expr {
        let node = init.syntax();
        let pos = start(node);
        let component = match ty {
            Type::Array(c) => (**c).clone(),
            Type::Error => Type::Error,
            other => {
                let at = self.span_at(pos, node);
                let shown = self.display(other);
                self.error(messages::ILLEGAL_INITIALIZER, at, &[shown]);
                return Expr::error(pos);
            }
        };
        let generic = match element_of(&component) {
            Type::Class(c) if c.args.is_empty() && c.outer.is_none() => false,
            Type::Primitive(_) | Type::Error => false,
            _ => !self.types().is_reifiable(&component),
        };
        if generic && self.syms().ecj {
            self.generic_array_creation(&component, node);
        }
        let mut elements = Vec::new();
        for e in init.elements() {
            elements.push(self.initializer(&e, &component));
        }
        if generic {
            if !self.syms().ecj {
                self.generic_array_creation(&component, node);
            }
            return Expr::error(pos);
        }
        Expr::new(ExprKind::ArrayLiteral { elements }, ty.clone(), pos)
    }

    fn array_access(&mut self, a: &ast::ArrayAccess) -> Expr {
        let node = a.syntax();
        let pos = pref(node);
        let (Some(arr), Some(idx)) = (a.array(), a.index()) else {
            return Expr::error(pos);
        };
        let array = self.value(&arr);
        let index = self.index_value(&idx);
        let component = match &array.ty {
            Type::Array(c) => (**c).clone(),
            Type::Error => return Expr::error(pos),
            other => {
                let at = if self.cx.sources.options.ecj.active {
                    Span::new(
                        self.cx.file,
                        TextRange::new(start(node), node.text_range().end()),
                    )
                } else {
                    self.span_at(pos, node)
                };
                let shown = match other {
                    Type::Null if self.cx.sources.options.ecj.active => "null".to_string(),
                    _ => self.display(other),
                };
                self.error(messages::ARRAY_REQUIRED, at, &[shown]);
                return Expr::error(pos);
            }
        };
        Expr::new(
            ExprKind::ArrayElement {
                array: Box::new(array),
                index: Box::new(index),
            },
            component,
            pos,
        )
    }

    fn polymorphic_cast(&self, value: &Expr) -> bool {
        let options = &self.cx.sources.options;
        let ExprKind::Invoke { method, .. } = &value.kind else {
            return false;
        };
        if options.ecj.active || options.source >= ERASE_POLY_SIG_RETURN_TYPE {
            return false;
        }
        let model = self.model();
        let named = model.methods_named(method.owner, method.name.as_str());
        let mut methods = named.into_iter().flatten().filter_map(|m| model.method(m));
        methods.any(|m| m.flags.contains(Flags::SIGNATURE_POLYMORPHIC))
    }

    fn polymorphic_signature(
        &mut self,
        cand: &crate::resolve::Cand,
        args: &[Expr],
        node: &SyntaxNode,
    ) -> (Vec<Type>, Type) {
        let params: Vec<Type> = args
            .iter()
            .map(|a| match &a.ty {
                Type::Null => Type::class(
                    self.model()
                        .find("java/lang/Void")
                        .unwrap_or(self.syms().object),
                ),
                t => self.types().erasure(t),
            })
            .collect();
        if cand.ret != Type::class(self.syms().object) {
            return (params, cand.ret.clone());
        }
        let mut outer = node.parent();
        while let Some(p) = outer.as_ref().filter(|p| p.kind() == PAREN_EXPR) {
            outer = p.parent();
        }
        let direct = node.parent();
        let ret = match outer {
            Some(p) if p.kind() == CAST_EXPR => match ast::CastExpr::cast(p).and_then(|c| c.ty()) {
                Some(t) => {
                    let t = self.scope.resolve_type(&t, &mut Vec::new());
                    self.types().erasure(&t)
                }
                None => Type::class(self.syms().object),
            },
            _ if direct.is_some_and(|p| {
                p.kind() == EXPR_STMT
                    && !p.parent().is_some_and(|rule| {
                        rule.kind() == SWITCH_RULE
                            && rule
                                .ancestors()
                                .nth(2)
                                .is_some_and(|s| s.kind() == SWITCH_EXPR)
                    })
            }) =>
            {
                Type::Void
            }
            _ => Type::class(self.syms().object),
        };
        (params, ret)
    }

    fn cast(&mut self, c: &ast::CastExpr) -> Expr {
        let e = self.cast_expr(c);
        if self.ecj_casting.is_some() {
            self.ecj_take_expected(start(c.syntax()));
        }
        e
    }

    fn check_cast_bounds(&mut self, node: &ast::IntersectionType, comps: &[Type]) -> Option<Type> {
        let nodes: Vec<ast::Type> = node.types().collect();
        let mut target = None;
        for (t, c) in nodes.iter().zip(comps) {
            if c.is_primitive() {
                let d = self.scope.type_found_req(c, "reference", t.syntax());
                self.diags.push(d);
                target = Some(Type::Error);
            }
        }
        let mut seen = Vec::new();
        for (i, (t, c)) in nodes.iter().zip(comps).enumerate() {
            let at = self.span_at(crate::enter::javac_type_pos(t.syntax()), t.syntax());
            match c {
                Type::Class(class) => {
                    if i > 0 && !self.types().is_interface(class.class) {
                        self.error(messages::INTERFACE_EXPECTED, at, &[self.display(c)]);
                        target = Some(Type::Error);
                    } else if seen.contains(&class.class) {
                        self.error(messages::REPEATED_INTERFACE, at, &[]);
                    }
                    seen.push(class.class);
                }
                Type::TypeVar(_) if i == 0 => {
                    if let Some(next) = nodes.get(1) {
                        let next = next.syntax();
                        let at = self.span_at(crate::enter::javac_type_pos(next), next);
                        self.error(messages::TYPE_VAR_FOLLOWED_BY_BOUNDS, at, &[]);
                    }
                    return target.or_else(|| Some(c.clone()));
                }
                Type::TypeVar(_) | Type::Array(_) => {
                    let mut d = self.scope.type_found_req(c, "class", t.syntax());
                    d.where_clause = self.where_clause(std::slice::from_ref(c));
                    self.diags.push(d.at(at));
                    target = Some(Type::Error);
                }
                Type::Error if i == 0 => return Some(Type::Error),
                _ => {}
            }
            if i == 0 && target.is_some() {
                break;
            }
        }
        target
    }

    fn ecj_misplaced_primitive(&mut self, node: &ast::IntersectionType) -> bool {
        let mut later = node.types().skip(1);
        let Some(t) = later.find(|t| matches!(t, ast::Type::PrimitiveType(_))) else {
            return false;
        };
        let end = crate::unused::trimmed_range(t.syntax()).end();
        let start = t.syntax().text_range().start();
        let tokens = node.syntax().children_with_tokens();
        let ands = tokens.filter(|e| e.kind() == AMP && e.text_range().start() < start);
        let from = ands.last().map_or(start, |a| a.text_range().start());
        let at = Span::new(self.cx.file, TextRange::new(from, end));
        self.error(messages::MISPLACED_PACKAGE_TOKEN, at, &[]);
        true
    }

    fn ecj_check_cast_bounds(&mut self, node: &ast::IntersectionType, comps: &[Type]) -> bool {
        use crate::ecj_messages as em;
        let mut failed = false;
        let mut kept: Vec<Type> = Vec::new();
        'next: for (i, (t, c)) in node.types().zip(comps).enumerate() {
            let at = crate::sealed::type_ref_span(self.cx.file, &t);
            let interface = c.class_id().is_some_and(|c| self.types().is_interface(c));
            let key = match c {
                Type::Error => None,
                _ if crate::enter::mentions_unresolved_class(self.model(), c) => None,
                Type::Primitive(_) if i == 0 => Some(em::BASE_TYPE_IN_INTERSECTION_CAST),
                Type::Array(_) if i == 0 => Some(em::ARRAY_IN_INTERSECTION_CAST),
                _ if i > 0 && !interface => Some(em::BOUND_MUST_BE_AN_INTERFACE),
                _ if kept.contains(c) => Some(em::DUPLICATE_IN_INTERSECTION_CAST),
                _ => {
                    for prior in &mut kept {
                        if !prior
                            .class_id()
                            .is_some_and(|c| self.types().is_interface(c))
                        {
                            continue;
                        }
                        let inherits = |t: &Type, s: &Type| {
                            let found = s.class_id().and_then(|s| self.types().as_super(t, s));
                            found.as_ref() == Some(s)
                        };
                        if inherits(c, prior) {
                            *prior = c.clone();
                            continue 'next;
                        }
                        if inherits(prior, c) {
                            continue 'next;
                        }
                    }
                    kept.push(c.clone());
                    continue;
                }
            };
            failed = true;
            if let Some(key) = key {
                let shown = self.ecj_cast_name(c);
                self.error(key, at, &[shown]);
            }
        }
        if !failed && !self.speculative {
            let mut range = crate::unused::trimmed_range(node.syntax());
            let generic = node.types().next().is_some_and(
                |t| matches!(t, ast::Type::ClassType(t) if t.type_arguments().is_some()),
            );
            if !generic && let Some(last) = node.types().last() {
                let end = crate::sealed::type_ref_span(self.cx.file, &last)
                    .range
                    .end();
                range = TextRange::new(range.start(), end);
            }
            let at = Span::new(self.cx.file, range);
            let found = self.cx.ecj_cast_collision(&kept, at);
            failed = found.is_some();
            self.diags.extend(found);
        }
        failed
    }

    fn cast_expr(&mut self, c: &ast::CastExpr) -> Expr {
        let node = c.syntax();
        let pos = start(node);
        let (Some(ty), Some(inner)) = (c.ty(), c.expr()) else {
            return Expr::error(pos);
        };
        let (target, components) = match &ty {
            ast::Type::IntersectionType(it) => {
                let mut comps = Vec::new();
                if self.syms().ecj && self.ecj_misplaced_primitive(it) {
                    let mark = self.diags.len();
                    self.expr(&inner);
                    self.diags.truncate(mark);
                    return Expr::error(pos);
                }
                for t in it.types() {
                    let c = self.resolve_type_node(&t);
                    if self.syms().ecj {
                        self.validate_type(&t, &c, false);
                    } else {
                        self.deprecated_in(&t, &c);
                    }
                    let _ = self.collect_type_annos(node, &t, &c);
                    comps.push(c);
                }
                if self.syms().ecj && self.ecj_check_cast_bounds(it, &comps) {
                    self.expr(&inner);
                    return Expr::error(pos);
                }
                if !self.syms().ecj
                    && let Some(target) = self.check_cast_bounds(it, &comps)
                {
                    if matches!(target, Type::Error) {
                        self.expr(&inner);
                        return Expr::error(pos);
                    }
                    comps = vec![target];
                }
                if comps.len() == 1 {
                    (comps.remove(0), Vec::new())
                } else if comps.iter().any(|c| matches!(c, Type::Error)) {
                    (Type::Error, Vec::new())
                } else {
                    let t = match self.types().mt {
                        Some(mt) => mt.make_intersection(comps.clone()),
                        None => Type::intersection(comps.clone(), false),
                    };
                    if !self.speculative && !self.syms().ecj {
                        let found = self.cx.check_intersection(&comps, pos);
                        self.diags.extend(found);
                        let at = self.span_at(pos, node);
                        self.lint_intersection(&comps, at);
                    }
                    (t, comps)
                }
            }
            _ => {
                let t = self.resolve_type_node(&ty);
                self.validate_type(&ty, &t, false);
                let _ = self.collect_type_annos(node, &ty, &t);
                (t, Vec::new())
            }
        };
        if crate::annotate::green_has_annotation(&ty.syntax().green()) {
            self.validate_annotated_type(&ty);
        }
        let cast_annos: Vec<_> = match &ty {
            ast::Type::IntersectionType(it) => it
                .types()
                .enumerate()
                .flat_map(|(i, t)| {
                    self.expr_type_annotations(t.syntax(), components.get(i).unwrap_or(&target))
                        .into_iter()
                        .map(move |(c, p, _)| (c, p, 0x47, i as u8))
                })
                .collect(),
            _ => self
                .expr_type_annotations(ty.syntax(), &target)
                .into_iter()
                .map(|(c, p, _)| (c, p, 0x47, 0))
                .collect(),
        };
        self.identity_type_node(&target, ty.syntax());
        if self.cx.sources.options.ecj.active && !crate::lambda::is_functional_expr(&inner) {
            let keys = self.ecj_capture_keys(&target);
            self.cx.sources.record_ecj_capture(
                self.cx.scope.file_index,
                u32::from(ty.syntax().text_range().start()),
                &keys,
            );
        }
        if crate::lambda::is_functional_expr(&inner) {
            if matches!(target, Type::Error) {
                return Expr::error(pos);
            }
            self.expected = Some(target.clone());
            let mut v = self.expr(&inner);
            self.expected = None;
            if v.is_error() {
                return match self.syms().ecj {
                    true => Expr::new(ExprKind::Error, target, pos),
                    false => self.failed_assignment(target, pos),
                };
            }
            if self.syms().ecj && components.len() > 1 && self.ecj_unsafe_functional_cast(&target) {
                let at = self.span_of(inner.syntax());
                let name = self.ecj_intersection_name(&target);
                let args = [name.clone(), name];
                self.warn("unchecked", messages::UNCHECKED_CAST_TO_TYPE, at, &args);
            }
            let typed_like_target = matches!(v.kind, ExprKind::Seq { .. })
                && self.cx.sources.options.javac >= crate::mref::LEGACY_MREF_LAMBDA_BEFORE;
            if self.syms().ecj && !typed_like_target {
                for c in components.iter().skip(1) {
                    let erased = self.types().erasure(c);
                    v = Expr::new(ExprKind::CheckCast(Box::new(v)), erased, pos);
                }
            }
            fn attach_cast_annos(e: &mut Expr, annos: Vec<crate::annotate::TypeAnno>) {
                match &mut e.kind {
                    ExprKind::Seq { then, .. } => attach_cast_annos(then, annos),
                    _ => e.annos.extend(annos),
                }
            }
            if components.is_empty() || typed_like_target {
                v.ty = self.mref_capture(pos, crate::mref::CAPTURE_RESULT, &target);
                if !self.syms().ecj && components.is_empty() && !cast_annos.is_empty() {
                    let mut out = Expr::new(ExprKind::CheckCast(Box::new(v)), target, pos);
                    out.annos.extend(cast_annos);
                    out.literal = true;
                    return out;
                }
                attach_cast_annos(&mut v, cast_annos);
                return v;
            }
            let mut out = Expr::new(ExprKind::CheckCast(Box::new(v)), target, pos);
            out.annos.extend(cast_annos);
            return out;
        }
        let ecj_mark = self
            .cx
            .sources
            .options
            .ecj
            .active
            .then_some(self.diags.len());
        let mut v = self.value(&inner);
        if v.is_error() && !self.syms().ecj {
            self.lint_redundant_cast(&v, &target, &ty, node);
            return Expr::new(ExprKind::Error, target, pos);
        }
        if v.is_error() || matches!(target, Type::Error) {
            if self.syms().ecj && v.is_error() && !matches!(target, Type::Error) {
                return Expr::new(ExprKind::Error, target, pos);
            }
            return Expr::error(pos);
        }
        let inner_ok = ecj_mark.is_some_and(|n| {
            self.diags.get(n..).is_some_and(|new| {
                !new.iter()
                    .any(|d| d.severity == merapi_diag::Severity::Error)
            })
        });
        let syms = self.syms();
        let owned_s;
        let owned_t;
        let (cast_s, cast_t) = if crate::enter::mentions_unresolved_class(self.model(), &v.ty)
            || crate::enter::mentions_unresolved_class(self.model(), &target)
        {
            owned_s = crate::enter::unresolved_to_error(self.model(), &v.ty);
            owned_t = crate::enter::unresolved_to_error(self.model(), &target);
            (&owned_s, &owned_t)
        } else {
            (&v.ty, &target)
        };
        if (self.incomplete(&v.ty) || self.incomplete(&target))
            && self.conversion_misses(&v.ty, &target, pos, node)
        {
            return Expr::error(pos);
        }
        let ok = match (cast_s, cast_t) {
            (Type::Primitive(a), Type::Primitive(b)) => {
                (*a == PrimitiveType::Boolean) == (*b == PrimitiveType::Boolean)
            }
            (Type::Primitive(a), t) => self.types().is_subtype(&syms.boxed(*a), t),
            (Type::Null, Type::Primitive(_)) => false,
            (s, Type::Primitive(b)) => match self.unboxed(s) {
                Some(a) => crate::types::prim_widens(a, *b),
                None => match self.types().mt.filter(|_| !syms.ecj) {
                    Some(mt) => {
                        let s = mt.capture(s);
                        mt.is_castable(&s, &Type::Primitive(*b), &mut merapi_types::Warner::new())
                    }
                    None => self.types().is_castable(s, &syms.boxed(*b)),
                },
            },
            (s, t) => {
                let castable = match self.uncaptured_value(&v) {
                    true => self.types().is_castable_conv(s, t),
                    false => self.castable_from(s, t),
                } != crate::generics::Conversion::No;
                match syms.ecj {
                    true => {
                        let captured = self.ecj_direct_capture(s);
                        (castable || self.ecj_cast_ok(t, s, &captured))
                            && !self.ecj_enclosing_distinct(t, &captured)
                    }
                    false => castable,
                }
            }
        };
        if !ok {
            if self.permitted_misses(&v.ty, &target, pos, node) {
                return Expr::error(pos);
            }
            let at = self.span_of(inner.syntax());
            let args = if self.cx.sources.options.ecj.active {
                let captured = self.ecj_direct_capture(&v.ty);
                let source = if captured != v.ty {
                    self.ecj_captured_type(&captured)
                } else {
                    self.ecj_cast_name(&v.ty)
                };
                [source, self.ecj_cast_name(&target)]
            } else {
                let source = match self.types().mt.filter(|_| !self.uncaptured_value(&v)) {
                    Some(mt) => mt.capture(&v.ty),
                    None => v.ty.clone(),
                };
                [self.display(&source), self.display(&target)]
            };
            self.error(messages::INCONVERTIBLE_CAST, at, &args);
            if inner_ok {
                self.ecj_illegal_cast(node, &v.ty, &target);
            }
            return Expr::error(pos);
        }
        self.warn_unsafe_varargs_use(&v, &target);
        if self.syms().ecj
            && let Some(merged) = self.ecj_merged_branches(&v)
        {
            v.ty = merged;
        }
        let hidden_cast_type = self.syms().ecj
            && (self.inaccessible_member_class(&target).is_some()
                || self.inaccessible_member_class(&v.ty).is_some());
        let forced = self.ecj_forced_to_be_raw(&v, inner.syntax()) && self.types().is_raw(&v.ty);
        if !hidden_cast_type
            && !forced
            && v.ty.is_reference()
            && target.is_reference()
            && !crate::enter::mentions_unresolved_class(self.model(), &v.ty)
            && !crate::enter::mentions_unresolved_class(self.model(), &target)
            && !self.polymorphic_cast(&v)
            && (self.castable_value(&v, &target) == crate::generics::Conversion::Unchecked
                || self.syms().ecj
                    && matches!(&target, Type::Intersection(all) if all.components.iter().any(|c| {
                        self.types().is_castable_conv(&v.ty, c)
                            == crate::generics::Conversion::Unchecked
                    })))
        {
            let at = self.span_of(inner.syntax());
            let args = if self.cx.sources.options.ecj.active {
                let captured = self.ecj_direct_capture(&v.ty);
                let mut source = self.display(&v.ty);
                if captured != v.ty || source.contains("CAP#") {
                    source = self.ecj_captured_type(&captured);
                }
                [source, self.ecj_intersection_name(&target)]
            } else {
                let found = self.arg_capture(&v);
                [self.display(&found), self.display(&target)]
            };
            self.warn("unchecked", messages::UNCHECKED_CAST_TO_TYPE, at, &args);
        } else if self.cx.sources.options.ecj.active && components.len() <= 1 {
            self.check_raw_type(&target, ty.syntax());
        }
        if inner_ok {
            let unchecked = v.ty.is_reference()
                && target.is_reference()
                && self.castable_value(&v, &target) == crate::generics::Conversion::Unchecked;
            let polymorphic = match &v.kind {
                ExprKind::Invoke { method, .. } => self
                    .model()
                    .methods_named(method.owner, method.name.as_str())
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|id| self.model().method(id))
                    .any(|m| m.flags.contains(merapi_model::Flags::SIGNATURE_POLYMORPHIC)),
                _ => false,
            };
            self.ecj_cast(node, &inner, &v.ty, &target, unchecked, polymorphic);
        }
        self.lint_redundant_cast(&v, &target, &ty, node);
        let out = match (&v.ty, &target) {
            (s, t) if s.is_reference() && t.is_reference() && components.len() > 1 => {
                let source = s.clone();
                let mut v = v;
                let first = self.types().erasure(&target);
                if !self.syms().ecj
                    && matches!(inner, ast::Expr::ParenExpr(_))
                    && !matches!(v.kind, ExprKind::Lambda(_) | ExprKind::MethodRef(_))
                    && !self
                        .types()
                        .is_subtype(&self.types().erasure(&v.ty), &first)
                {
                    let at = v.pos;
                    v = Expr::new(ExprKind::CheckCast(Box::new(v)), first, at);
                }
                for c in components.iter().skip(1).filter(|_| self.syms().ecj) {
                    let erased = self.types().erasure(c);
                    if !self.types().is_subtype(&source, &erased) {
                        v = Expr::new(ExprKind::CheckCast(Box::new(v)), erased, pos);
                    }
                }
                Expr::new(ExprKind::CheckCast(Box::new(v)), target, pos)
            }
            (s, t) if s.is_reference() && t.is_reference() => {
                let creation = matches!(
                    v.kind,
                    ExprKind::NewArray { .. } | ExprKind::ArrayLiteral { .. }
                );
                let constant = v.constant.is_some() && self.syms().is_string(t);
                let functional = matches!(v.kind, ExprKind::Lambda(_) | ExprKind::MethodRef(_));
                if !creation
                    && !matches!(v.kind, ExprKind::Null)
                    && (constant || functional)
                    && self.types().is_subtype(s, t)
                {
                    let mut v = v;
                    v.ty = target;
                    v.forget_literal();
                    self.upcast_pos.insert(v.pos, pos);
                    if !constant {
                        v.annos.extend(cast_annos.iter().cloned());
                    }
                    v
                } else {
                    if !creation && self.types().is_subtype(s, t) {
                        self.upcast_pos.insert(v.pos, pos);
                    }
                    Expr::new(ExprKind::CheckCast(Box::new(v)), target, pos)
                }
            }
            _ => {
                let mut out = self.coerce(v, &target);
                out.move_to(pos);
                if target.is_reference() {
                    out.ty = target;
                } else {
                    out.literal = false;
                    clear_reference_result(&mut out);
                }
                if !self.syms().ecj && out.constant.is_none() && is_condition(&out) {
                    out = crate::transpatterns::materialize(out);
                }
                if !cast_annos.is_empty() && out.constant.is_none() {
                    let ty = out.ty.clone();
                    out = Expr::new(ExprKind::CheckCast(Box::new(out)), ty, pos);
                }
                out
            }
        };
        let mut out = out;
        if matches!(out.kind, ExprKind::CheckCast(_)) {
            out.annos = cast_annos;
        }
        out
    }

    fn instanceof(&mut self, i: &ast::InstanceofExpr) -> Expr {
        let node = i.syntax();
        let pos = pref(node);
        if let Some(p) = i.pattern() {
            return self.instanceof_pattern(i, &p);
        }
        let v = self.instanceof_plain(i, node, pos);
        self.bindings = Default::default();
        v
    }

    fn instanceof_plain(
        &mut self,
        i: &ast::InstanceofExpr,
        node: &SyntaxNode,
        pos: TextSize,
    ) -> Expr {
        let (Some(e), Some(ty)) = (i.expr(), i.ty()) else {
            return Expr::error(pos);
        };
        let v = self.value(&e);
        let target = self.resolve_type_node(&ty);
        self.validate_type(&ty, &target, false);
        let _ = self.collect_type_annos(node, &ty, &target);
        if let Some(mods) = node.children().find(|c| c.kind() == MODIFIERS) {
            let annos: Vec<_> = mods.children().filter(|c| c.kind() == ANNOTATION).collect();
            self.check_first_segment_annos(&annos, &ty, &target);
            if self.syms().ecj && !self.speculative {
                self.ecj_annotated_package(&annos, &ty);
            }
        }
        if v.is_error() && target.is_primitive() && self.primitive_patterns_removed() {
            self.class_or_array_required(ty.syntax(), &target);
        }
        if crate::annotate::green_has_annotation(&ty.syntax().green())
            || crate::enter::has_annotated_modifiers(node)
        {
            self.validate_annotated_type(&ty);
        }
        let mut inst_annos: Vec<_> = self
            .expr_type_annotations(ty.syntax(), &target)
            .into_iter()
            .map(|(c, p, _)| (c, p, 0x43, 0))
            .collect();
        if let Some(mods) = node.children().find(|c| c.kind() == MODIFIERS) {
            let path = self.preceding_path(&ty, &target);
            inst_annos.extend(
                self.expr_type_annotations(&mods, &Type::Error)
                    .into_iter()
                    .map(|(c, p, _)| {
                        let mut np = path.clone();
                        np.extend(p);
                        (c, np, 0x43, 0)
                    }),
            );
        }
        if v.is_error() || matches!(target, Type::Error) {
            return Expr::new(ExprKind::Error, bool_ty(), pos);
        }
        self.ecj_walk_cast(&v.ty, &target, node);
        self.ecj_preview_conversion(&target, &v.ty, || ecj_instanceof_range(node));
        if self.cx.sources.options.ecj.unnecessary_type_check {
            self.ecj_unnecessary_instanceof(&v.ty, &target, ecj_instanceof_range(node));
        }
        if (v.ty.is_primitive() || target.is_primitive()) && self.primitive_patterns_removed() {
            if v.ty.is_primitive() {
                let at = self.span_of(e.syntax());
                let shown = self.display(&v.ty);
                self.error(messages::TYPE_FOUND_REQ_REFERENCE, at, &[shown]);
            }
            if target.is_primitive() {
                self.class_or_array_required(ty.syntax(), &target);
            }
            return Expr::new(ExprKind::Error, bool_ty(), pos);
        }
        if v.ty.is_primitive() || target.is_primitive() {
            let ecj = self.syms().ecj;
            let boxed = match v.ty {
                Type::Primitive(p) if ecj && self.cx.sources.options.source >= 16 => {
                    Some(self.syms().boxed(p))
                }
                _ => None,
            };
            let boxed = boxed.filter(|_| {
                target.is_reference()
                    && !crate::enter::mentions_unresolved_class(self.model(), &target)
                    && !self.types().is_reifiable(&target)
            });
            if let Some(boxed) = &boxed
                && !self.types().is_subtype(boxed, &target)
            {
                let at = self.span_of(e.syntax());
                let args = [self.display(&v.ty), self.display(&target)];
                self.error(messages::UNSAFE_CAST, at, &args);
                return Expr::new(ExprKind::Error, bool_ty(), pos);
            }
            if ecj && boxed.is_none() && !self.ecj_primitive_route(&v.ty, &target) {
                let at = Span::new(self.cx.file, ecj_instanceof_range(node));
                let args = [
                    self.ecj_operand_display(&v.ty, e.syntax()),
                    self.display(&target),
                ];
                self.error(messages::INCOMPATIBLE_TYPES_CONDITIONAL, at, &args);
                return Expr::new(ExprKind::Error, bool_ty(), pos);
            }
            if v.ty.is_primitive() && !ecj {
                self.check_preview_primitive(e.syntax());
            }
            if target.is_primitive() && !ecj {
                self.check_preview_primitive(ty.syntax());
            }
            let castable = ecj
                || self.types().primitive_castable(&v.ty, &target)
                    && !(target.is_primitive() && crate::types::has_wildcard(&v.ty));
            if !castable {
                let at = self.span_of(e.syntax());
                let shown = self.captured_operand(at, &v.ty);
                let args = [self.display(&shown), self.display(&target)];
                self.error(messages::INCOMPATIBLE_TYPES, at, &args);
                return Expr::new(ExprKind::Error, bool_ty(), pos);
            }
            if !self.cx.preview && boxed.is_none() {
                return Expr::new(ExprKind::Error, bool_ty(), pos);
            }
            let pos = v.start();
            if v.ty.is_reference() {
                let pattern = Pattern {
                    kind: PatternKind::Any,
                    ty: target,
                    pos,
                };
                return Expr::new(
                    ExprKind::PatternTest {
                        expr: Box::new(v),
                        unerased: None,
                        pattern: Box::new(pattern),
                    },
                    bool_ty(),
                    pos,
                );
            }
            let always_stored = self.cx.sources.options.javac
                < crate::transpatterns::TYPE_TEST_WITHOUT_VARIABLE_SINCE;
            let test_after = |stmt: Option<StmtKind>, test: Expr| {
                Expr::new(
                    ExprKind::Let {
                        stmts: stmt.map(|kind| Stmt { kind, pos }).into_iter().collect(),
                        expr: Box::new(crate::transpatterns::materialize(test)),
                    },
                    bool_ty(),
                    pos,
                )
            };
            let holds = || Expr::constant(Const::Int(1), bool_ty(), pos);
            let exact = self.types().is_unconditionally_exact(&v.ty, &target);
            if exact && !always_stored {
                let evaluated = match v.kind {
                    ExprKind::Local(_) | ExprKind::StaticField { .. } => None,
                    _ if v.constant.is_some() => None,
                    ExprKind::Field { receiver, .. } => Some(StmtKind::Expr(*receiver)),
                    _ => Some(StmtKind::Expr(v)),
                };
                return test_after(evaluated, holds());
            }
            if let Type::Primitive(tp) = target {
                let owner =
                    crate::transpatterns::exact_conversions_owner(self.model(), self.syms().string);
                let exactness = |value: Expr, from: PrimitiveType| {
                    crate::transpatterns::exact_conversion_invoke(owner, value, from, tp, pos)
                        .unwrap_or_else(holds)
                };
                if !always_stored && let Type::Primitive(from) = v.ty {
                    return exactness(v, from);
                }
                let ty = v.ty.clone();
                let temp = self.synthetic_local("pv$", ty.clone(), pos);
                let stored = match &v.constant {
                    Some(c) => Expr::constant(c.clone(), ty.clone(), pos),
                    None => Expr::new(ExprKind::Local(temp), ty.clone(), pos),
                };
                let test = match &ty {
                    Type::Primitive(from) if !exact => exactness(stored, *from),
                    _ => holds(),
                };
                return test_after(
                    Some(StmtKind::Local {
                        local: temp,
                        init: Some(v),
                    }),
                    test,
                );
            }
            if !ecj {
                let temp = self.synthetic_local("pv$", v.ty.clone(), pos);
                return test_after(
                    Some(StmtKind::Local {
                        local: temp,
                        init: Some(v),
                    }),
                    holds(),
                );
            }
            let vp = match v.ty {
                Type::Primitive(p) => p,
                _ => unreachable!(),
            };
            let boxed_v = self.syms().boxed(vp);
            let boxed_expr = Expr::new(
                ExprKind::Box {
                    expr: Box::new(v),
                    prim: vp,
                },
                boxed_v,
                pos,
            );
            return Expr::new(
                ExprKind::InstanceOf {
                    expr: Box::new(boxed_expr),
                    test: target,
                },
                bool_ty(),
                pos,
            );
        }
        let hidden_target = self.syms().ecj && self.inaccessible_member_class(&target).is_some();
        if !hidden_target
            && v.ty.is_reference()
            && !self.types().is_reifiable(&target)
            && self.reifiable_instanceof(node, self.span_of(e.syntax()), &v.ty.clone(), &target)
                == Some(false)
        {
            return Expr::new(ExprKind::Error, bool_ty(), pos);
        }
        if self.cx.sources.options.ecj.active
            && !hidden_target
            && v.ty.is_reference()
            && !matches!(v.ty, Type::Null)
            && !crate::enter::mentions_unresolved_class(self.model(), &target)
            && !self.types().is_reifiable(&target)
        {
            let conv = self.castable_value(&v, &target);
            if !(matches!(v.ty, Type::TypeVar(_)) && self.types().is_subtype(&v.ty, &target))
                && (conv == crate::generics::Conversion::Unchecked
                    || !self.types().is_castable(&v.ty, &target))
            {
                let at = self.span_of(e.syntax());
                let shown = match v.ty {
                    Type::Intersection(_) => self.ecj_cast_name(&v.ty),
                    _ => self.ecj_operand_display(&v.ty, e.syntax()),
                };
                let args = [shown, self.display(&target)];
                self.error(messages::UNSAFE_CAST, at, &args);
                return Expr::new(ExprKind::Error, bool_ty(), pos);
            }
        }
        if !hidden_target
            && v.ty.is_reference()
            && !crate::enter::mentions_unresolved_class(self.model(), &target)
            && !self.types().is_reifiable(&target)
            && !(self.syms().ecj
                && matches!(v.ty, Type::TypeVar(_))
                && self.types().is_subtype(&v.ty, &target))
            && self.castable_value(&v, &target) == crate::generics::Conversion::Unchecked
        {
            let at = self.span_of(e.syntax());
            let found = if self.cx.sources.options.ecj.active {
                v.ty.clone()
            } else {
                self.arg_capture(&v)
            };
            let args = [self.display(&found), self.display(&target)];
            self.error(messages::INSTANCEOF_REIFIABLE_NOT_SAFE, at, &args);
            return Expr::new(ExprKind::Error, bool_ty(), pos);
        }
        if !v.ty.is_reference()
            || self.castable_value(&v, &target) == crate::generics::Conversion::No
        {
            if self.permitted_misses(&v.ty, &target, pos, node) {
                return Expr::error(pos);
            }
            if self.cx.sources.options.ecj.active {
                let at = Span::new(self.cx.file, ecj_instanceof_range(node));
                let args = [
                    self.ecj_operand_display(&v.ty, e.syntax()),
                    self.display(&target),
                ];
                self.error(messages::INCOMPATIBLE_TYPES_CONDITIONAL, at, &args);
            } else {
                let at = self.span_of(e.syntax());
                let found = self.arg_capture(&v);
                let args = [self.display(&found), self.display(&target)];
                self.error(messages::INCOMPATIBLE_TYPES, at, &args);
            }
            return Expr::new(ExprKind::Error, bool_ty(), pos);
        }
        let mut out = Expr::new(
            ExprKind::InstanceOf {
                expr: Box::new(v),
                test: target,
            },
            bool_ty(),
            pos,
        );
        out.annos = inst_annos;
        out
    }

    pub fn numeric_of(&self, ty: &Type) -> Option<PrimitiveType> {
        match ty {
            Type::Primitive(p) if is_numeric(*p) => Some(*p),
            Type::Primitive(_) => None,
            other => self.unboxed(other).filter(|p| is_numeric(*p)),
        }
    }

    pub fn boolean_of(&self, ty: &Type) -> bool {
        match ty {
            Type::Primitive(p) => *p == PrimitiveType::Boolean,
            other => self.unboxed(other) == Some(PrimitiveType::Boolean),
        }
    }

    fn prefix(&mut self, p: &ast::PrefixExpr) -> Expr {
        let node = p.syntax();
        let pos = start(node);
        let op = p.op();
        let operand = p.operand();
        if op == Some(MINUS)
            && let Some(ast::Expr::Literal(l)) = &operand
        {
            let mut e = self.literal(l, pos);
            if self.syms().ecj || e.is_error() || self.numeric_of(&e.ty).is_some() {
                e.constant = e
                    .constant
                    .as_ref()
                    .and_then(|c| constfold::unary(UnaryOp::Neg, c));
                return e;
            }
        }
        match op {
            Some(PLUS2) | Some(MINUS2) => {
                return self.incdec(operand, op == Some(PLUS2), true, node);
            }
            _ => {}
        }
        let Some(operand) = operand else {
            return Expr::error(pos);
        };
        let symbol_operand = matches!(
            crate::lambda::strip_parens(&operand),
            ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_)
        );
        let v = self.value(&operand);
        if op == Some(BANG) {
            self.bindings = self.take_bindings().negate();
        }
        if v.is_error() {
            return Expr::error(pos);
        }
        let symbol = match op {
            Some(PLUS) => "+",
            Some(MINUS) => "-",
            Some(TILDE) => "~",
            _ => "!",
        };
        let bad = |this: &mut Self, v: &Expr| {
            let at = this.span_at(pos, node);
            let shown = this.display(&this.shown_type(v));
            this.error(
                messages::BAD_UNARY_OPERAND,
                at,
                &[symbol.to_string(), shown],
            );
            Expr::error(pos)
        };
        if op == Some(BANG) {
            if !self.boolean_of(&v.ty) {
                return bad(self, &v);
            }
            let v = self.coerce(v, &bool_ty());
            let constant = v
                .constant
                .as_ref()
                .and_then(Const::as_int)
                .map(|b| Const::Int(b ^ 1));
            let mut e = Expr::new(ExprKind::Not(Box::new(v)), bool_ty(), pos);
            e.constant = constant;
            e.literal = symbol_operand;
            return e;
        }
        let Some(prim) = self.numeric_of(&v.ty) else {
            return bad(self, &v);
        };
        if op == Some(TILDE) && !is_integral(prim) {
            return bad(self, &v);
        }
        let promoted = unary_promote(prim);
        let ty = Type::Primitive(promoted);
        let symbol_operand = symbol_operand && v.constant.is_none();
        let v = self.coerce(v, &ty);
        if op == Some(PLUS) && !symbol_operand {
            let mut v = v;
            v.move_to(pos);
            return v;
        }
        let uop = match op {
            Some(PLUS) => UnaryOp::Plus,
            Some(MINUS) => UnaryOp::Neg,
            _ => UnaryOp::BitNot,
        };
        let constant = v.constant.as_ref().and_then(|c| constfold::unary(uop, c));
        let mut e = Expr::new(
            ExprKind::Unary {
                op: uop,
                operand: Box::new(v),
            },
            ty,
            pos,
        );
        e.constant = constant;
        e.literal = symbol_operand;
        e
    }

    fn drop_redundant_cast(&mut self, node: &SyntaxNode) {
        let at = self.span_at(start(node), node);
        self.diags.pop_if(|d| {
            d.key == crate::lint_messages::REDUNDANT_CAST
                && d.primary.as_ref().is_some_and(|p| p.span == at)
        });
    }

    fn reject_target(&mut self, target: &Expr, node: &ast::Expr) {
        if self.probing_target {
            return;
        }
        let node = crate::lambda::strip_parens(node);
        self.drop_redundant_cast(node.syntax());
        if !target.is_error() || self.typed_despite_errors(&node) {
            let at = self.span_of(node.syntax());
            self.error(messages::NOT_A_VARIABLE, at, &[]);
        }
    }

    fn typed_despite_errors(&mut self, node: &ast::Expr) -> bool {
        let mark = self.diags.len();
        let probing = std::mem::replace(&mut self.probing_target, true);
        let mut typed = |e: Option<ast::Expr>| {
            e.is_some_and(|e| {
                !self.expr(&e).is_error()
                    || self.typed_despite_errors(&crate::lambda::strip_parens(&e))
            })
        };
        let known = match node {
            ast::Expr::CastExpr(c) => {
                let failed = c.expr().is_some_and(|e| self.expr(&e).is_error());
                let ty = c.ty().map(|t| self.scope.resolve_type(&t, &mut Vec::new()));
                failed && ty.is_some_and(|t| !matches!(t, Type::Error))
            }
            ast::Expr::ConditionalExpr(c) => typed(c.then_expr()),
            ast::Expr::AssignExpr(a) => {
                let target = a.lhs().filter(|l| names_variable(l.syntax()));
                target.is_some_and(|l| is_variable_expr(&self.expr(&l)))
            }
            _ => false,
        };
        self.probing_target = probing;
        self.diags.truncate(mark);
        known
    }

    pub fn lvalue(&mut self, e: Expr, node: &SyntaxNode) -> Option<Expr> {
        let mut node = node.clone();
        while !self.cx.sources.options.ecj.active
            && node.kind() == PAREN_EXPR
            && let Some(inner) = node.children().find(|c| ast::Expr::can_cast(c.kind()))
        {
            node = inner;
        }
        let node = &node;
        let at = self.span_of(node);
        let mut e = e;
        match &e.kind {
            ExprKind::Error if self.syms().ecj || e.is_error() || !is_cast(node) => {
                return None;
            }
            _ if !names_variable(node) => {
                if is_cast(node) {
                    self.drop_redundant_cast(node);
                }
                self.error(messages::NOT_A_VARIABLE, at, &[]);
                return None;
            }
            ExprKind::This => {
                self.error(messages::CANT_ASSIGN_VAL_TO_THIS, at, &[]);
                return None;
            }
            ExprKind::ArrayLength(_) if !self.syms().ecj => {
                let args = ["final".to_string(), "length".to_string()];
                self.error(messages::CANT_ASSIGN_FINAL, at, &args);
                return Some(e);
            }
            ExprKind::ClassLit(_) => {
                self.error(
                    messages::CANT_ASSIGN_FINAL,
                    at,
                    &["static final".to_string(), "class".to_string()],
                );
                return None;
            }
            ExprKind::Local(id) => {
                let info = &self.info[id.index()];
                if info.is_final && info.has_init {
                    let tok_range = std::iter::successors(node.first_token(), |t| t.next_token())
                        .find(|t| !t.kind().is_trivia())
                        .map_or(at.range, |t| t.text_range());
                    self.cx.final_assigns.borrow_mut().push((
                        *id,
                        tok_range.start(),
                        tok_range.end(),
                    ));
                    let name = self.locals[id.index()].name.to_string();
                    if info.kind == VarKind::Resource {
                        self.error(messages::TRY_RESOURCE_MAY_NOT_BE_ASSIGNED, at, &[name]);
                    } else if self.syms().ecj && self.pattern_variable(*id) {
                        let key = crate::ecj_messages::PATTERN_VARIABLE_REASSIGNED;
                        self.error(key, at, &[name]);
                    } else {
                        self.error(
                            messages::CANT_ASSIGN_FINAL,
                            at,
                            &["final".to_string(), name],
                        );
                    }
                    return None;
                }
            }
            ExprKind::Field { field, named, .. } | ExprKind::StaticField { field, named, .. } => {
                if let Some((id, flags)) = self.field_flags(field)
                    && flags.contains(Flags::FINAL)
                {
                    let is_static = flags.contains(Flags::STATIC);
                    let own = id.class == self.cx.class;
                    let has_init = own && self.cx.field_has_init(id.index as usize);
                    let forbidden_receiver = self.cx.sources.options.ecj.active
                        && node.kind() == FIELD_ACCESS
                        && node.children().any(|c| c.kind() == PAREN_EXPR);
                    let assignable = *named
                        && !forbidden_receiver
                        && own
                        && (self.in_ctor || self.lambda_in_ctor && !self.syms().ecj)
                        && !self.in_compact
                        && is_static == self.is_static;
                    if self.in_compact
                        && self.cx.sources.options.ecj.active
                        && node.kind() == FIELD_ACCESS
                        && !ecj_name_reference(node)
                    {
                        let at = self.span_at(start(node), node);
                        self.error(
                            messages::ECJ_COMPACT_FINAL_FIELD_ASSIGNMENT,
                            at,
                            &[field.name.to_string()],
                        );
                        return None;
                    }
                    if has_init || !assignable {
                        let kind = if is_static { "static final" } else { "final" };
                        let owner = self.types().class_symbol(id.class);
                        self.error(
                            messages::CANT_ASSIGN_FINAL_FIELD,
                            at,
                            &[kind.to_string(), field.name.to_string(), owner],
                        );
                        self.error_before_static_lint(at);
                        return None;
                    }
                }
            }
            ExprKind::ArrayElement { .. } => {}
            ExprKind::Captured { frame, local, name } => {
                let (frame, local, name) = (*frame, *local, *name);
                let is_final = self.cx.outers.iter().any(|l| {
                    l.locals
                        .iter()
                        .any(|v| v.frame == frame && v.local == local && v.is_final)
                });
                if is_final {
                    self.error(
                        messages::CANT_ASSIGN_FINAL,
                        at,
                        &["final".to_string(), name.to_string()],
                    );
                    return None;
                }
            }
            ExprKind::Seq { then, .. } if matches!(then.kind, ExprKind::StaticField { .. }) => {
                if let ExprKind::StaticField { field, .. } = &then.kind
                    && let Some((id, flags)) = self.field_flags(field)
                    && flags.contains(Flags::FINAL)
                {
                    if self.in_compact
                        && self.cx.sources.options.ecj.active
                        && node.kind() == FIELD_ACCESS
                        && !ecj_name_reference(node)
                    {
                        let at = self.span_at(start(node), node);
                        self.error(
                            messages::ECJ_COMPACT_FINAL_FIELD_ASSIGNMENT,
                            at,
                            &[field.name.to_string()],
                        );
                        return None;
                    }
                    let owner = self.types().class_symbol(id.class);
                    self.error(
                        messages::CANT_ASSIGN_FINAL_FIELD,
                        at,
                        &["static final".to_string(), field.name.to_string(), owner],
                    );
                    self.error_before_static_lint(at);
                    return None;
                }
            }
            _ => {
                self.error(messages::NOT_A_VARIABLE, at, &[]);
                return None;
            }
        }
        e.constant = None;
        Some(e)
    }

    fn error_before_static_lint(&mut self, at: Span) {
        if self.syms().ecj {
            return;
        }
        let lint = self.diags.iter().rposition(|d| {
            d.lint == Some("static") && d.primary.as_ref().is_some_and(|l| l.span == at)
        });
        if let Some(lint) = lint {
            self.diags[lint..].rotate_right(1);
        }
    }

    pub(crate) fn field_flags(&self, field: &MemberRef) -> Option<(merapi_model::FieldId, Flags)> {
        let model = self.model();
        match model.find_field(field.owner, field.name.as_str()) {
            Ok(FieldLookup::Found(f)) => model.field(f).map(|i| (f, i.flags)),
            Ok(FieldLookup::Ambiguous(a, b)) => [a, b]
                .into_iter()
                .filter_map(|f| model.field(f).map(|i| (f, i.flags)))
                .find(|(f, flags)| self.accessible(f.class, *flags, field.owner)),
            _ => None,
        }
    }

    fn incdec(
        &mut self,
        operand: Option<ast::Expr>,
        increment: bool,
        prefix: bool,
        node: &SyntaxNode,
    ) -> Expr {
        let pos = pref(node);
        let Some(operand) = operand else {
            return Expr::error(pos);
        };
        let target = self.expr(&operand);
        if target.is_error() {
            if !self.syms().ecj && !names_variable(operand.syntax()) {
                self.reject_target(&target, &operand);
            }
            return Expr::error(pos);
        }
        if !is_variable_expr(&target) || !names_variable(operand.syntax()) {
            let is_this = matches!(target.kind, ExprKind::This);
            if self.syms().ecj && !is_this {
                let at = self.span_of(operand.syntax());
                self.error(messages::INC_NOT_VARIABLE, at, &["++".to_string()]);
                return Expr::error(pos);
            }
            self.lvalue(target, operand.syntax());
            return Expr::error(pos);
        }
        let Some(prim) = self.numeric_of(&target.ty) else {
            let at = self.span_at(pos, node);
            let symbol = if increment { "++" } else { "--" };
            if self.syms().ecj {
                let shown_ty = self
                    .unboxed(&target.ty)
                    .map(Type::Primitive)
                    .unwrap_or_else(|| self.shown_type(&target));
                let shown = self.display(&shown_ty);
                self.error(
                    messages::INCOMPATIBLE_TYPES,
                    self.span_of(node),
                    &[shown, "int".to_string()],
                );
            } else {
                let shown = self.display(&self.shown_type(&target));
                self.error(
                    messages::BAD_UNARY_OPERAND,
                    at,
                    &[symbol.to_string(), shown],
                );
            }
            return Expr::error(pos);
        };
        let target_ty = target.ty.clone();
        let Some(target) = self.lvalue(target, operand.syntax()) else {
            return self.failed_assignment(target_ty, pos);
        };
        let ty = target.ty.clone();
        Expr::new(
            ExprKind::IncDec {
                target: Box::new(target),
                increment,
                prefix,
                operand: prim,
            },
            ty,
            pos,
        )
    }

    fn bad_binary(
        &mut self,
        symbol: &str,
        a_ty: &Type,
        b_ty: &Type,
        pos: TextSize,
        node: &SyntaxNode,
    ) -> Expr {
        let [mut a, mut b] = [self.display(a_ty), self.display(b_ty)];
        if self.syms().ecj && a == b {
            a = self.types().display_full(a_ty);
            b = self.types().display_full(b_ty);
        }
        if !self.syms().ecj || node.kind() != BINARY_EXPR {
            let at = self.span_at(pos, node);
            self.error(
                messages::BAD_BINARY_OPERANDS,
                at,
                &[symbol.to_string(), a, b],
            );
            return Expr::error(pos);
        }
        let condition = |n: &SyntaxNode| {
            n.parent().is_some_and(|p| {
                ast::Stmt::can_cast(p.kind())
                    && !matches!(p.kind(), EXPR_STMT | RETURN_STMT | THROW_STMT | YIELD_STMT)
            })
        };
        let whole = node
            .ancestors()
            .skip(1)
            .take_while(|n| n.kind() == PAREN_EXPR && !condition(n))
            .last()
            .unwrap_or_else(|| node.clone());
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(&whole));
        match symbol {
            "==" | "!=" => self.error(messages::INCOMPARABLE_TYPES, at, &[a, b]),
            _ => self.error(
                messages::BAD_BINARY_OPERANDS,
                at,
                &[symbol.to_string(), a, b],
            ),
        }
        Expr::error(pos)
    }

    fn binary(&mut self, b: &ast::BinaryExpr) -> Expr {
        let node = b.syntax();
        let pos = self.pref_of(node);
        let (Some(l), Some(r), Some(op)) = (b.lhs(), b.rhs(), b.op()) else {
            return Expr::error(pos);
        };
        if matches!(op, AMP2 | PIPE2) {
            let lhs = self.value(&l);
            let lb = self.take_bindings();
            let scope = if op == AMP2 {
                lb.when_true.clone()
            } else {
                lb.when_false.clone()
            };
            let rhs = self.in_bindings(&scope, |a| a.value(&r));
            let rb = self.take_bindings();
            let at = self.span_at(pos, node);
            let combined = if op == AMP2 {
                self.and_bindings(at, &lb, &rb)
            } else {
                self.or_bindings(at, &lb, &rb)
            };
            let e = self.cond_binary(op, lhs, rhs, pos, node);
            self.bindings = combined;
            return e;
        }
        let lhs = self.value(&l);
        let rhs = self.value(&r);
        if lhs.is_error() || rhs.is_error() {
            return Expr::error(pos);
        }
        let Some(bop) = binary_op(op) else {
            return Expr::error(pos);
        };
        if self.cx.sources.options.ecj.active {
            self.ecj_operand_casts(op, &l, &lhs.ty, &r, &rhs.ty);
        }
        self.binary_values(bop, lhs, rhs, pos, node)
    }

    fn cond_binary(
        &mut self,
        op: SyntaxKind,
        lhs: Expr,
        rhs: Expr,
        pos: TextSize,
        node: &SyntaxNode,
    ) -> Expr {
        if lhs.is_error() || rhs.is_error() {
            return Expr::error(pos);
        }
        {
            let symbol = if op == AMP2 { "&&" } else { "||" };
            if !self.boolean_of(&lhs.ty) || !self.boolean_of(&rhs.ty) {
                return self.bad_binary(
                    symbol,
                    &self.shown_type(&lhs),
                    &self.shown_type(&rhs),
                    pos,
                    node,
                );
            }
            let lhs = self.coerce(lhs, &bool_ty());
            let rhs = self.coerce(rhs, &bool_ty());
            let constant = match (
                lhs.constant.as_ref().and_then(Const::as_bool),
                rhs.constant.as_ref().and_then(Const::as_bool),
            ) {
                (Some(a), Some(b)) => {
                    Some(Const::Int(if op == AMP2 { a && b } else { a || b } as i32))
                }
                _ => None,
            };
            let kind = if op == AMP2 {
                ExprKind::CondAnd(Box::new(lhs), Box::new(rhs))
            } else {
                ExprKind::CondOr(Box::new(lhs), Box::new(rhs))
            };
            let mut e = Expr::new(kind, bool_ty(), pos);
            e.constant = constant;
            e
        }
    }

    pub fn binary_values(
        &mut self,
        bop: BinaryOp,
        lhs: Expr,
        rhs: Expr,
        pos: TextSize,
        node: &SyntaxNode,
    ) -> Expr {
        let syms = self.syms();
        let symbol = bop.symbol();
        let rhs_constant = rhs.constant.clone();
        let rhs_at = match ast::BinaryExpr::cast(node.clone()).and_then(|b| b.rhs()) {
            Some(r) => self.span_of(r.syntax()),
            None => self.span_at(rhs.pos, node),
        };
        if bop == BinaryOp::Add && (syms.is_string(&lhs.ty) || syms.is_string(&rhs.ty)) {
            let at = crate::enter::first_token(node, merapi_syntax::SyntaxKind::PLUS).map_or_else(
                || self.span_at(pos, node),
                |tok| merapi_span::Span::new(self.cx.file, tok.text_range()),
            );
            if self.syms().ecj {
                self.ecj_char_array_operand(&lhs.ty, &rhs.ty, node);
            }
            let missing = self.appended_missing(&lhs);
            if let Some(class) = missing.or_else(|| self.appended_missing(&rhs)) {
                return self.missing_result(class, at);
            }
            return self.concat(lhs, rhs, pos, at);
        }
        let ln = self.numeric_of(&lhs.ty);
        let rn = self.numeric_of(&rhs.ty);
        let lb = self.boolean_of(&lhs.ty);
        let rb = self.boolean_of(&rhs.ty);
        let (operand, result, lhs, rhs) = match bop {
            BinaryOp::Add
            | BinaryOp::Sub
            | BinaryOp::Mul
            | BinaryOp::Div
            | BinaryOp::Rem
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => {
                let (Some(a), Some(b)) = (ln, rn) else {
                    return self.bad_binary(
                        symbol,
                        &self.shown_type(&lhs),
                        &self.shown_type(&rhs),
                        pos,
                        node,
                    );
                };
                let p = binary_promote(a, b);
                let ty = Type::Primitive(p);
                let result = if bop.is_comparison() {
                    bool_ty()
                } else {
                    ty.clone()
                };
                (p, result, self.coerce(lhs, &ty), self.coerce(rhs, &ty))
            }
            BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr => {
                let (Some(a), Some(b)) = (ln, rn) else {
                    return self.bad_binary(
                        symbol,
                        &self.shown_type(&lhs),
                        &self.shown_type(&rhs),
                        pos,
                        node,
                    );
                };
                if !is_integral(a) || !is_integral(b) {
                    return self.bad_binary(
                        symbol,
                        &self.shown_type(&lhs),
                        &self.shown_type(&rhs),
                        pos,
                        node,
                    );
                }
                let p = unary_promote(a);
                let ty = Type::Primitive(p);
                let rp = Type::Primitive(unary_promote(b));
                let rhs = self.coerce(rhs, &rp);
                let rhs = self.coerce(rhs, &int_ty());
                (p, ty.clone(), self.coerce(lhs, &ty), rhs)
            }
            BinaryOp::And | BinaryOp::Or | BinaryOp::Xor => {
                if lb && rb {
                    let ty = bool_ty();
                    (
                        PrimitiveType::Boolean,
                        ty.clone(),
                        self.coerce(lhs, &ty),
                        self.coerce(rhs, &ty),
                    )
                } else {
                    match (ln, rn) {
                        (Some(a), Some(b)) if is_integral(a) && is_integral(b) => {
                            let p = binary_promote(a, b);
                            let ty = Type::Primitive(p);
                            (p, ty.clone(), self.coerce(lhs, &ty), self.coerce(rhs, &ty))
                        }
                        _ => {
                            return self.bad_binary(
                                symbol,
                                &self.shown_type(&lhs),
                                &self.shown_type(&rhs),
                                pos,
                                node,
                            );
                        }
                    }
                }
            }
            BinaryOp::Eq | BinaryOp::Ne => {
                let any_prim = lhs.ty.is_primitive() || rhs.ty.is_primitive();
                if any_prim && ln.is_some() && rn.is_some() {
                    let p = binary_promote(
                        ln.unwrap_or(PrimitiveType::Int),
                        rn.unwrap_or(PrimitiveType::Int),
                    );
                    let ty = Type::Primitive(p);
                    (p, bool_ty(), self.coerce(lhs, &ty), self.coerce(rhs, &ty))
                } else if any_prim && lb && rb {
                    let ty = bool_ty();
                    (
                        PrimitiveType::Boolean,
                        bool_ty(),
                        self.coerce(lhs, &ty),
                        self.coerce(rhs, &ty),
                    )
                } else if lhs.ty.is_reference() && rhs.ty.is_reference() {
                    if (self.incomplete(&lhs.ty) || self.incomplete(&rhs.ty))
                        && !matches!(lhs.ty, Type::Null)
                        && !matches!(rhs.ty, Type::Null)
                        && self.conversion_misses(&lhs.ty, &rhs.ty, pos, node)
                    {
                        return Expr::error(pos);
                    }
                    let ecj = self.cx.sources.options.ecj.active;
                    if !self.comparable(&lhs.ty, &rhs.ty)
                        && !(ecj && self.ecj_comparable(&lhs.ty, &rhs.ty))
                        || ecj && {
                            let left = self.ecj_direct_capture(&lhs.ty);
                            let right = self.ecj_direct_capture(&rhs.ty);
                            self.ecj_enclosing_distinct(&left, &right)
                                && self.ecj_enclosing_distinct(&right, &left)
                        }
                    {
                        if self.permitted_misses(&lhs.ty, &rhs.ty, pos, node) {
                            return Expr::error(pos);
                        }
                        let at = if self.cx.sources.options.ecj.active {
                            let mut outer = node.clone();
                            while let Some(p) = outer.parent().filter(|p| p.kind() == PAREN_EXPR) {
                                outer = p;
                            }
                            self.span_at(start(&outer), &outer)
                        } else {
                            self.span_at(pos, node)
                        };
                        let args = match ast::BinaryExpr::cast(node.clone())
                            .and_then(|b| Some((b.lhs()?, b.rhs()?)))
                        {
                            Some((l, r)) if self.cx.sources.options.ecj.active => [
                                self.ecj_operand_display(&lhs.ty, l.syntax()),
                                self.ecj_operand_display(&rhs.ty, r.syntax()),
                            ],
                            _ => [
                                self.display(&self.shown_type(&lhs)),
                                self.display(&self.shown_type(&rhs)),
                            ],
                        };
                        self.error(messages::INCOMPARABLE_TYPES, at, &args);
                        return Expr::error(pos);
                    }
                    let constant = match (&lhs.constant, &rhs.constant) {
                        (Some(Const::String(a)), Some(Const::String(b))) => {
                            Some(Const::Int(((a == b) == (bop == BinaryOp::Eq)) as i32))
                        }
                        _ => None,
                    };
                    let mut e = Expr::new(
                        ExprKind::RefCompare {
                            equal: bop == BinaryOp::Eq,
                            lhs: Box::new(lhs),
                            rhs: Box::new(rhs),
                        },
                        bool_ty(),
                        pos,
                    );
                    e.constant = constant;
                    return e;
                } else {
                    return self.bad_binary(
                        symbol,
                        &self.shown_type(&lhs),
                        &self.shown_type(&rhs),
                        pos,
                        node,
                    );
                }
            }
        };
        self.lint_binary(bop, operand, rhs_constant.as_ref(), rhs_at);
        let unfolded = bop == BinaryOp::Ushr
            && operand == PrimitiveType::Long
            && rn == Some(PrimitiveType::Long)
            && !self.syms().ecj;
        let constant = match (&lhs.constant, &rhs.constant) {
            _ if unfolded => None,
            (Some(a), Some(b)) => constfold::binary(bop, operand, a, b),
            _ => None,
        };
        let mut e = Expr::new(
            ExprKind::Binary {
                op: bop,
                operand,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            },
            result,
            pos,
        );
        e.constant = constant;
        e
    }

    fn prim_of(ty: &Type) -> Option<PrimitiveType> {
        match ty {
            Type::Primitive(p) => Some(*p),
            _ => None,
        }
    }

    fn complete_string_builder(&mut self, at: merapi_span::Span) {
        let opts = &self.cx.sources.options;
        if opts.ecj.active || !(opts.string_concat_inline || opts.major_version < 53) {
            return;
        }
        let model = self.model();
        let sb = model
            .find_class(
                model.class_module(self.syms().string),
                "java/lang/StringBuilder",
            )
            .unwrap_or_else(|| {
                model.enter_class(
                    model.class_module(self.syms().string),
                    "java/lang/StringBuilder",
                )
            });
        if model.complete(sb).is_ok() {
            return;
        }
        if let Some(d) = self.diags.iter_mut().rev().find(|d| {
            d.key.code == messages::CANT_ACCESS_COMPLETION_FAILURE.code
                && d.key.raw == messages::CANT_ACCESS_COMPLETION_FAILURE.raw
                && d.args
                    .get(3)
                    .is_some_and(|a| a == "java.lang.StringBuilder")
        }) {
            if let Some(label) = &mut d.primary {
                label.span = at;
            }
            return;
        }
        if let Some(d) = crate::enter::bad_class_file_fresh(model, sb, at) {
            self.diags.push(d);
        }
    }

    fn concat(&mut self, lhs: Expr, rhs: Expr, pos: TextSize, at: merapi_span::Span) -> Expr {
        let string = self.syms().string_type();
        if let (Some(a), Some(b)) = (&lhs.constant, &rhs.constant) {
            let mut units = constfold::to_java_string(a, Self::prim_of(&lhs.ty));
            units.extend(constfold::to_java_string(b, Self::prim_of(&rhs.ty)));
            let value = Const::String(Arc::from(units));
            let mut parts = match lhs.kind {
                ExprKind::Const => Vec::new(),
                ExprKind::StringConcat(inner) => inner,
                _ => vec![lhs],
            };
            match rhs.kind {
                ExprKind::Const => {}
                ExprKind::StringConcat(inner) => parts.extend(inner),
                _ => parts.push(rhs),
            }
            if parts.is_empty() {
                return Expr::constant(value, string, pos);
            }
            let mut e = Expr::new(ExprKind::StringConcat(parts), string, pos);
            e.constant = Some(value);
            return e;
        }
        self.complete_string_builder(at);
        let mut parts = Vec::new();
        for side in [lhs, rhs] {
            match side.kind {
                ExprKind::StringConcat(inner) if side.constant.is_none() => parts.extend(inner),
                _ => {
                    if let Some(literal) = side.string_literal()
                        && let Some(last) = parts.last_mut()
                        && let Some(before) = last.string_literal()
                    {
                        let units = [&before[..], &literal[..]].concat();
                        last.constant = Some(Const::String(Arc::from(units)));
                    } else {
                        parts.push(side);
                    }
                }
            }
        }
        Expr::new(ExprKind::StringConcat(parts), string, pos)
    }

    pub fn expr_to(&mut self, e: &ast::Expr, target: &Type) -> Expr {
        self.expr_to_source(e, target).0
    }

    pub fn expr_to_source(&mut self, e: &ast::Expr, target: &Type) -> (Expr, Type, Option<Const>) {
        if self.cx.sources.options.ecj.active {
            self.ecj_expect(e, target);
        }
        let inner = crate::lambda::strip_parens(e);
        if let ast::Expr::ConditionalExpr(c) = &inner
            && poly_target(target)
        {
            if let Some(v) = self.conditional_to(c, target) {
                let constant = v.constant.clone();
                return (v, target.clone(), constant);
            }
            let v = self.expr(e);
            let v = self.with_cached_capture(v, target);
            let source = v.ty.clone();
            let constant = v.constant.clone();
            return (self.assign_convert(v, target, e.syntax()), source, constant);
        }
        let functional =
            crate::lambda::is_functional_expr(&inner) || matches!(inner, ast::Expr::SwitchExpr(_));
        let v = self.expr_targeted(e, target);
        if functional {
            let source = v.ty.clone();
            let constant = v.constant.clone();
            return (v, source, constant);
        }
        let v = self.with_cached_capture(v, target);
        let source = v.ty.clone();
        let constant = v.constant.clone();
        (self.assign_convert(v, target, e.syntax()), source, constant)
    }

    pub fn expr_targeted(&mut self, e: &ast::Expr, target: &Type) -> Expr {
        let inner = crate::lambda::strip_parens(e);
        if let ast::Expr::ConditionalExpr(c) = &inner
            && poly_target(target)
        {
            return match self.conditional_to(c, target) {
                Some(v) => v,
                None => self.expr(e),
            };
        }
        if crate::infer::is_poly_call(&inner)
            || crate::lambda::is_functional_expr(&inner)
            || matches!(inner, ast::Expr::SwitchExpr(_))
        {
            self.expected = Some(target.clone());
        }
        let v = self.expr(e);
        self.expected = None;
        v
    }

    pub(crate) fn conditional_to(
        &mut self,
        c: &ast::ConditionalExpr,
        target: &Type,
    ) -> Option<Expr> {
        let node = c.syntax();
        let pos = pref(node);
        let (Some(ce), Some(te), Some(ee)) = (c.condition(), c.then_expr(), c.else_expr()) else {
            return None;
        };
        if self.boolean_or_numeric_branches(&ce, &te, &ee) {
            self.ecj_poly_failed = false;
            return None;
        }
        let from = self.diags.len();
        let cond = self.boolean_expr(&ce);
        let cb = self.take_bindings();
        let (then, then_mismatch) =
            self.in_bindings(&cb.when_true, |a| a.conditional_branch_to(&te, target));
        let then_poly = self.ecj_poly_failed;
        let tb = self.take_bindings();
        let (otherwise, else_mismatch) =
            self.in_bindings(&cb.when_false, |a| a.conditional_branch_to(&ee, target));
        let else_poly = self.ecj_poly_failed;
        let fb = self.take_bindings();
        self.bindings = if self.boolean_of(target) {
            let at = self.span_at(pos, node);
            self.conditional_bindings(at, &cb, &tb, &fb)
        } else {
            Default::default()
        };
        if cond.is_error() || then.is_error() || otherwise.is_error() {
            if self.cx.sources.options.ecj.active {
                let then_failed = then.is_error() && then_mismatch.is_none();
                let else_failed = otherwise.is_error() && else_mismatch.is_none();
                if cond.is_error() || then_failed || else_failed {
                    let mismatches = then_mismatch.into_iter().chain(else_mismatch).collect();
                    self.ecj_drop_mismatches(from, mismatches, false);
                }
                self.ecj_poly_failed = !then_failed && !else_failed
                    || self.ecj_poly_branch(&te, then_failed, then_poly)
                    || self.ecj_poly_branch(&ee, else_failed, else_poly);
            }
            return Some(Expr::error(pos));
        }
        if self.incomplete(&then.ty) && self.operand_misses(&[&then.ty], pos) {
            return Some(Expr::error(pos));
        }
        let constant = match (
            cond.constant.as_ref().and_then(Const::as_bool),
            &then.constant,
            &otherwise.constant,
        ) {
            (Some(b), Some(t), Some(o)) => Some(if b { t.clone() } else { o.clone() }),
            _ => None,
        }
        .filter(|_| target.is_primitive() || *target == self.syms().string_type());
        let (mut cond, mut then, mut otherwise) = (cond, then, otherwise);
        let parens =
            self.conditional_lines((&ce, &mut cond), [(&te, &mut then), (&ee, &mut otherwise)]);
        let mut e = Expr::new(
            ExprKind::Conditional {
                cond: Box::new(cond),
                then: Box::new(then),
                otherwise: Box::new(otherwise),
                parens,
            },
            target.clone(),
            pos,
        );
        e.constant = constant;
        Some(e)
    }

    fn mismatch_text(key: merapi_diag::MessageKey, args: &[String; 2]) -> Option<String> {
        let [found, req] = args;
        if key == messages::POSSIBLE_LOSS_IN_CONDITIONAL {
            Some(format!("possible lossy conversion from {found} to {req}"))
        } else if key == messages::INCOMPATIBLE_IN_CONDITIONAL {
            Some(format!("{found} cannot be converted to {req}"))
        } else {
            None
        }
    }

    fn conditional_branch_to(
        &mut self,
        e: &ast::Expr,
        target: &Type,
    ) -> (Expr, Option<Range<usize>>) {
        let inner = crate::lambda::strip_parens(e);
        if crate::lambda::is_functional_expr(&inner) || matches!(inner, ast::Expr::SwitchExpr(_)) {
            return (self.expr_to(e, target), None);
        }
        let v = self.expr_targeted(e, target);
        let from = self.diags.len();
        if v.is_error() || matches!(v.ty, Type::Void) {
            let void = !v.is_error();
            if void && !self.syms().ecj {
                let at = self.span_of(e.syntax());
                if e.syntax()
                    .ancestors()
                    .skip(1)
                    .find(|a| !matches!(a.kind(), CONDITIONAL_EXPR | PAREN_EXPR))
                    .is_some_and(|a| a.kind() == ARG_LIST)
                {
                    self.error(messages::VOID_NOT_ALLOWED, at, &[]);
                    return (Expr::error(v.pos), None);
                }
                let args = [self.display(&v.ty), self.display(target)];
                self.error(messages::INCOMPATIBLE_IN_CONDITIONAL, at, &args);
                return (Expr::error(v.pos), Some(from..self.diags.len()));
            }
            let v = self.assign_convert(v, target, e.syntax());
            return (v, void.then_some(from..self.diags.len()));
        }
        let v = self.with_cached_capture(v, target);
        if let Some(key) = self.conversion_error(&v, target) {
            let key = if key == messages::POSSIBLE_LOSS {
                messages::POSSIBLE_LOSS_IN_CONDITIONAL
            } else if key == messages::INCOMPATIBLE_TYPES {
                messages::INCOMPATIBLE_IN_CONDITIONAL
            } else {
                key
            };
            let at = self.span_of(e.syntax());
            let args = [self.display(&self.shown_type(&v)), self.display(target)];
            if !self.ecj_uninferred_diamond(&inner, at) {
                let nested = e.syntax().ancestors().skip(1);
                let mut nested = nested.filter(|a| a.kind() == CONDITIONAL_EXPR);
                let detail = match nested.next().map(|c| self.in_context(&c, "")) {
                    Some(outer) if !outer.is_empty() => Self::mismatch_text(key, &args),
                    _ => None,
                };
                match detail {
                    Some(d) => {
                        let fragment = self.in_context(e.syntax(), &d);
                        self.functional_error(at, &fragment, &fragment);
                    }
                    None => self.error(key, at, &args),
                }
            }
            let mismatch = !self.ecj_generic_call(&inner, &v);
            let v = Expr::new(v.kind, Type::Error, v.pos);
            return (v, mismatch.then_some(from..self.diags.len()));
        }
        (self.assign_convert(v, target, e.syntax()), None)
    }

    fn ecj_poly_branch(&mut self, e: &ast::Expr, failed: bool, poly: bool) -> bool {
        match crate::lambda::strip_parens(e) {
            ast::Expr::SwitchExpr(_) => true,
            ast::Expr::ConditionalExpr(_) if failed => poly,
            ast::Expr::ConditionalExpr(_) => !self.boolean_or_numeric(e),
            _ => false,
        }
    }

    pub(crate) fn ecj_drop_mismatches(
        &mut self,
        from: usize,
        mut mismatches: Vec<Range<usize>>,
        keep_first: bool,
    ) {
        let reported = keep_first
            || self.diags.iter().enumerate().skip(from).any(|(i, d)| {
                d.severity == merapi_diag::Severity::Error
                    && !mismatches.iter().any(|r| r.contains(&i))
            });
        if !reported {
            return;
        }
        if keep_first && !mismatches.is_empty() {
            mismatches.remove(0);
        }
        for r in mismatches.into_iter().rev() {
            if r.end <= self.diags.len() {
                self.diags.drain(r);
            }
        }
    }

    pub(crate) fn with_cached_capture(&mut self, mut e: Expr, target: &Type) -> Expr {
        let upper = self.branch_capture(&e);
        if !self.cx.sources.options.ecj.active
            && upper.is_none()
            && crate::infer::capture_identity(&e.ty)
        {
            return e;
        }
        if self.conversion_error(&e, target).is_none() {
            return e;
        }
        let captured = upper.unwrap_or_else(|| self.arg_capture(&e));
        if captured != e.ty {
            let probe = Expr::new(ExprKind::Error, captured.clone(), e.pos);
            if self.conversion_error(&probe, target).is_none() {
                e.ty = captured;
            }
        }
        e
    }

    fn conditional_lines(
        &self,
        cond: (&ast::Expr, &mut Expr),
        branches: [(&ast::Expr, &mut Expr); 2],
    ) -> crate::ir::ParenPositions {
        if self.syms().ecj {
            return None;
        }
        let [then, otherwise] = branches;
        let parens = [&cond, &then, &otherwise].map(|(node, value)| self.kept_paren(node, value));
        parens.iter().any(Option::is_some).then(|| Box::new(parens))
    }

    fn kept_paren(&self, node: &ast::Expr, value: &Expr) -> Option<TextSize> {
        let ast::Expr::ParenExpr(_) = node else {
            return None;
        };
        let constant = |e: &Expr| e.constant.as_ref().and_then(Const::as_bool).is_some();
        let replaced = match crate::lambda::strip_parens(node) {
            ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_) => {
                value.constant.is_none()
                    && match &value.kind {
                        ExprKind::Captured { .. } => true,
                        ExprKind::Field { receiver, .. } => {
                            matches!(receiver.kind, ExprKind::OuterThis { .. })
                        }
                        ExprKind::StaticField { field, simple, .. } => {
                            let own = Type::class(self.cx.class);
                            *simple && self.types().as_super(&own, field.owner).is_none()
                        }
                        _ => false,
                    }
            }
            ast::Expr::ConditionalExpr(_) => {
                matches!(&value.kind, ExprKind::Conditional { cond, .. } if constant(cond))
            }
            ast::Expr::SwitchExpr(_) => !matches!(&value.kind, ExprKind::Switch(sw)
                if sw.kind == crate::ir::SwitchKind::Int
                    && (sw.info.pattern || !sw.info.enum_selector)),
            ast::Expr::BinaryExpr(_) => {
                matches!(&value.kind, ExprKind::CondAnd(lhs, _) | ExprKind::CondOr(lhs, _)
                    if constant(lhs))
            }
            _ => false,
        };
        (!replaced).then(|| start(node.syntax()))
    }

    fn conditional(&mut self, c: &ast::ConditionalExpr) -> Expr {
        let node = c.syntax();
        let pos = pref(node);
        let (Some(ce), Some(te), Some(ee)) = (c.condition(), c.then_expr(), c.else_expr()) else {
            return Expr::error(pos);
        };
        let cond = self.boolean_expr(&ce);
        let cb = self.take_bindings();
        let then = self.in_bindings(&cb.when_true, |a| a.value(&te));
        let tb = self.take_bindings();
        let otherwise = self.in_bindings(&cb.when_false, |a| a.value(&ee));
        let fb = self.take_bindings();
        let at = self.span_at(pos, node);
        let combined = self.conditional_bindings(at, &cb, &tb, &fb);
        self.ecj_walk_cast(&then.ty, &otherwise.ty, node);
        let (mut cond, mut then, mut otherwise) = (cond, then, otherwise);
        let lines =
            self.conditional_lines((&ce, &mut cond), [(&te, &mut then), (&ee, &mut otherwise)]);
        let mut r = self.conditional_rest(node, cond, then, otherwise, pos);
        if let ExprKind::Conditional { parens, .. } = &mut r.kind {
            *parens = lines;
        }
        self.bindings = combined;
        r
    }

    fn ecj_valid_abstracts(
        &self,
        site: &Type,
        cands: &[crate::resolve::Cand],
        cargs: &crate::infer::CallArgs,
        targs: Option<&[Type]>,
        ctx: &crate::infer::CallContext,
    ) -> Option<Vec<crate::resolve::Cand>> {
        use merapi_types::{Phase, Target};
        let (mt, target) = (self.types().mt?, ctx.expected.as_ref()?);
        let fits = |m: MethodId, target: Target<'_>| {
            let check = |p| mt.check_method(site, m, &cargs.types, targs, p, target);
            check(Phase::Basic).is_ok() || check(Phase::Box).is_ok()
        };
        let valid = |c: &crate::resolve::Cand| {
            c.method.is_none_or(|m| {
                let declared = self.model().method(m).map(|i| &i.ret);
                let dependent = declared.is_some_and(|r| self.mentions_method_tvar(r));
                let shape = match (declared, target) {
                    (Some(Type::Class(r)), Type::Class(t)) => {
                        self.types().is_subclass(r.class, t.class)
                    }
                    _ => true,
                };
                !c.unmerged
                    || !c.infer
                    || !dependent
                    || !fits(m, Target::None)
                    || shape && fits(m, Target::Assign(target))
            })
        };
        let kept: Vec<_> = cands.iter().filter(|c| valid(c)).cloned().collect();
        (!kept.is_empty() && kept.len() < cands.len()).then_some(kept)
    }

    #[cold]
    fn only_varargs_fits(
        &self,
        site: &Type,
        cands: &[crate::resolve::Cand],
        method: MethodId,
        cargs: &crate::infer::CallArgs,
        targs: Option<&[Type]>,
    ) -> bool {
        use merapi_types::{Phase, Target};
        let Some(mt) = self.types().mt else {
            return false;
        };
        let standalone: Vec<merapi_types::ArgType<'_>>;
        let args = match cargs.types.len() == cargs.exprs.len() {
            true => &cargs.types,
            false => {
                let found = cargs.exprs.iter().map(|a| self.arg_capture(a));
                standalone = found.map(merapi_types::ArgType::Standalone).collect();
                &standalone
            }
        };
        let fits = |m: MethodId| {
            let varargs = self.model().method(m).is_some_and(|i| i.is_varargs());
            let check = |p| mt.check_method(site, m, args, targs, p, Target::None);
            [Phase::Basic, Phase::Box, Phase::Varargs]
                .into_iter()
                .any(|p| (varargs || !p.varargs()) && check(p).is_ok())
        };
        fits(method)
            && !cands
                .iter()
                .filter_map(|c| c.method)
                .any(|m| m != method && fits(m))
    }

    fn unknown_reference(&mut self, arg: &SyntaxNode) -> bool {
        match arg.kind() {
            METHOD_REF => ast::MethodRef::cast(arg.clone()).is_some_and(|m| {
                let pos = start(m.syntax());
                !self.known_reference(arg) && self.method_ref_arg(&m, pos).is_none()
            }),
            PAREN_EXPR | CONDITIONAL_EXPR | SWITCH_EXPR | SWITCH_BLOCK | SWITCH_RULE
            | EXPR_STMT | YIELD_STMT | BLOCK => {
                arg.children().any(|child| self.unknown_reference(&child))
            }
            _ => false,
        }
    }

    #[cold]
    fn select_despite_errors(
        &mut self,
        site: &Type,
        methods: &[MethodId],
        cargs: &crate::infer::CallArgs,
        targs: Option<&[Type]>,
    ) -> Option<MethodId> {
        use merapi_types::Selection::{Ambiguous, Found};
        let args = cargs.list.iter().flat_map(|l| l.args());
        let args: Vec<ast::Expr> = args.collect();
        if args.iter().any(|a| self.unknown_reference(a.syntax())) {
            return None;
        }
        let resolution = self
            .types()
            .mt?
            .resolve_method(site, methods, &cargs.types, targs);
        match resolution.selection {
            Found(m) => Some(m),
            Ambiguous(found) => found.first().copied(),
            _ => None,
        }
    }

    #[cold]
    fn call_despite_errors(
        &mut self,
        site: &Type,
        cands: &[crate::resolve::Cand],
        cargs: &crate::infer::CallArgs,
        targs: Option<&[Type]>,
        pos: TextSize,
    ) -> Expr {
        let methods: Vec<MethodId> = cands.iter().filter_map(|c| c.method).collect();
        let found = self.select_despite_errors(site, &methods, cargs, targs);
        let ret = found.zip(self.types().mt);
        let ret = ret.map(|(m, mt)| mt.method_type(site, m).ret.clone());
        match ret.filter(|ret| !self.mentions_method_tvar(ret)) {
            Some(ret) => Expr::new(ExprKind::Null, ret, pos),
            None => Expr::error(pos),
        }
    }

    fn branches_fail(&mut self, cargs: &crate::infer::CallArgs) -> bool {
        let args = cargs.list.iter().flat_map(|l| l.args());
        let mut branches = args.filter(|arg| {
            let arg = crate::lambda::strip_parens(arg);
            matches!(
                arg,
                ast::Expr::ConditionalExpr(_) | ast::Expr::SwitchExpr(_)
            )
        });
        branches.any(|arg| self.unknown_reference(arg.syntax()))
    }

    #[cold]
    pub(crate) fn creation_despite_errors(
        &mut self,
        created: Type,
        cargs: &crate::infer::CallArgs,
        targs: Option<&[Type]>,
        pos: TextSize,
    ) -> Expr {
        let model = self.model();
        let constructors = created.class_id().and_then(|class| {
            let info = model.complete(class).ok()?;
            let methods = info.methods.iter().enumerate();
            let methods = methods
                .filter(|(_, m)| m.is_constructor() && self.accessible(class, m.flags, class));
            let ids = methods.map(|(index, _)| MethodId {
                class,
                index: index as u32,
            });
            Some(ids.collect::<Vec<_>>())
        });
        let constructors = constructors.unwrap_or_default();
        match self.select_despite_errors(&created, &constructors, cargs, targs) {
            Some(_) => Expr::new(ExprKind::Null, created, pos),
            None => Expr::error(pos),
        }
    }

    #[cold]
    fn hidden_result(
        &self,
        cand: &crate::resolve::Cand,
        cargs: &crate::infer::CallArgs,
        pos: TextSize,
    ) -> Expr {
        match cand.infer || cargs.has_error() {
            true => Expr::error(pos),
            false => Expr::new(ExprKind::Error, cand.ret.clone(), pos),
        }
    }

    fn infers_hidden(&self, hidden: &crate::resolve::HiddenCands) -> bool {
        !self.syms().ecj && self.types().mt.is_some() && hidden.cands.iter().any(|c| c.infer)
    }

    #[cold]
    #[allow(clippy::too_many_arguments)]
    fn report_hidden_only(
        &mut self,
        hidden: &crate::resolve::HiddenCands,
        site_ty: &Type,
        cargs: &crate::infer::CallArgs<'c>,
        targs: Option<&[Type]>,
        name: &str,
        site: ClassId,
        at: Span,
        ctor: bool,
    ) -> bool {
        if self.syms().ecj || cargs.has_error() || hidden.cands.is_empty() {
            return false;
        }
        if !cargs.has_poly() && !self.infers_hidden(hidden) {
            let found = self.select(&hidden.cands, &cargs.exprs);
            if !matches!(found, Selection::None) && hidden.cands.len() == 1 {
                return false;
            }
            let args = &cargs.exprs;
            let listed = self.with_hidden(&[], Some(hidden), args);
            self.report_inapplicable(&listed, args, name, site, at, ctor);
            return true;
        }
        let list = self.with_hidden_errors(Vec::new(), hidden, site_ty, cargs, targs);
        if let [(c, _)] = list.as_slice()
            && c.bad_type_args.is_some()
        {
            return false;
        }
        self.report_inferred_inapplicable(&list, cargs, name, site, at, ctor, false, None, true);
        self.javac_recover_poly_args(cargs);
        true
    }

    fn with_hidden<'l>(
        &mut self,
        cands: &'l [crate::resolve::Cand],
        hidden: Option<&crate::resolve::HiddenCands>,
        args: &[Expr],
    ) -> std::borrow::Cow<'l, [crate::resolve::Cand]> {
        let Some(hidden) = hidden.filter(|_| !self.syms().ecj) else {
            return std::borrow::Cow::Borrowed(cands);
        };
        let mut listed = hidden.cands.clone();
        let all: Vec<usize> = (0..listed.len()).collect();
        let first = crate::resolve::scope_order(&listed, &all);
        let mut basic = Vec::new();
        for (i, cand) in listed
            .iter_mut()
            .enumerate()
            .filter(|(_, c)| c.inaccessible)
        {
            if let Selection::Found(_, phase) = self.select(std::slice::from_ref(cand), args) {
                cand.bad_type_args = Some(self.access_error_reason(cand));
                if phase == 1 {
                    basic.push(i);
                }
            }
        }
        self.access_error_first = match first.as_slice() {
            [v, next, ..] if basic.contains(v) && !basic.contains(next) => listed[*v].method,
            _ => None,
        };
        std::borrow::Cow::Owned(listed)
    }

    pub(crate) fn access_error_reason(&self, cand: &crate::resolve::Cand) -> String {
        let (name, params) = self.declared_method_text(cand);
        let owner = self.types().class_symbol(cand.owner);
        let name = match name.strip_suffix("<init>") {
            Some(tvars) => format!("{tvars}{owner}"),
            None => name,
        };
        let reason = Self::access_error_key(cand.flags).javac;
        let reason = reason.replace("{0}", &format!("{name}({params})"));
        reason.replace("{1}", &owner)
    }

    fn declared_method_text(&self, cand: &crate::resolve::Cand) -> (String, String) {
        let types = self.types();
        let info = cand.method.and_then(|m| self.model().method(m));
        match info.filter(|_| !self.syms().ecj) {
            Some(m) => {
                let tvars = crate::check::type_params_prefix(types, &m.type_params);
                let params = types.method_params(cand.method, &m.params, m.is_varargs());
                (format!("{tvars}{}", m.name), params)
            }
            None => (cand.name.to_string(), types.display_list(&cand.params)),
        }
    }

    fn conditional_rest(
        &mut self,
        node: &SyntaxNode,
        cond: Expr,
        then: Expr,
        otherwise: Expr,
        pos: TextSize,
    ) -> Expr {
        if self.classifying && (then.is_error() || otherwise.is_error()) {
            let ty = self.cond_type_despite_errors(&[then.ty, otherwise.ty]);
            return Expr::new(ExprKind::Null, ty, pos);
        }
        if then.is_error() || otherwise.is_error() || cond.is_error() && self.syms().ecj {
            return Expr::error(pos);
        }
        if (self.incomplete(&then.ty) || self.incomplete(&otherwise.ty))
            && self.operand_misses(&[&then.ty, &otherwise.ty], pos)
        {
            return Expr::error(pos);
        }
        let wild = |t: &Type| !crate::infer::capture_identity(t);
        let found = match wild(&then.ty) || wild(&otherwise.ty) {
            true => None,
            false => Some(self.conditional_type(&then, &otherwise)),
        };
        let joined = match found.as_ref().is_none_or(|t| !self.syms().ecj && wild(t)) {
            true => self.joined_branches(node, pos, &[&then, &otherwise]),
            false => None,
        };
        let ty = joined
            .or(found)
            .unwrap_or_else(|| self.conditional_type(&then, &otherwise));
        if cond.is_error() {
            return Expr::new(ExprKind::Error, ty, pos);
        }
        let then = self.coerce_result(then, &ty);
        let otherwise = self.coerce_result(otherwise, &ty);
        let constant = match (
            cond.constant.as_ref().and_then(Const::as_bool),
            &then.constant,
            &otherwise.constant,
        ) {
            (Some(b), Some(t), Some(o)) => Some(if b { t.clone() } else { o.clone() }),
            _ => None,
        };
        let mut e = Expr::new(
            ExprKind::Conditional {
                cond: Box::new(cond),
                then: Box::new(then),
                otherwise: Box::new(otherwise),
                parens: None,
            },
            ty,
            pos,
        );
        e.constant = constant;
        e.literal = true;
        e
    }

    fn conditional_type(&self, a: &Expr, b: &Expr) -> Type {
        let syms = self.syms();
        if a.ty == b.ty {
            return a.ty.clone();
        }
        if self.boolean_of(&a.ty) && self.boolean_of(&b.ty) {
            return bool_ty();
        }
        if let (Some(pa), Some(pb)) = (self.numeric_of(&a.ty), self.numeric_of(&b.ty)) {
            if pa == pb {
                return Type::Primitive(pa);
            }
            use PrimitiveType::*;
            if matches!((pa, pb), (Byte, Short) | (Short, Byte)) {
                return Type::Primitive(Short);
            }
            for (narrow, other) in [(pa, b), (pb, a)] {
                if matches!(narrow, Byte | Short | Char)
                    && other.ty == Type::Primitive(Int)
                    && let Some(Const::Int(v)) = &other.constant
                    && fits(narrow, *v)
                {
                    return Type::Primitive(narrow);
                }
            }
            return Type::Primitive(binary_promote(pa, pb));
        }
        let boxed = |t: &Type| match t {
            Type::Primitive(p) => syms.boxed(*p),
            other => other.clone(),
        };
        let (x, y) = (boxed(&a.ty), boxed(&b.ty));
        if matches!(x, Type::Null) {
            return y;
        }
        if matches!(y, Type::Null) {
            return x;
        }
        if !syms.ecj && self.branch_fits(&y, &x) {
            x
        } else if self.branch_fits(&x, &y) || self.types().is_subtype(&x, &y) {
            y
        } else if self.types().is_subtype(&y, &x) {
            x
        } else {
            match self.types().mt {
                Some(mt) => mt.lub(&[x, y]),
                None => syms.object_type(),
            }
        }
    }

    fn check_early_assign(&mut self, target: &Expr, l: &ast::Expr) {
        let ExprKind::Field {
            receiver, field, ..
        } = &target.kind
        else {
            return;
        };
        if !matches!(receiver.kind, ExprKind::This) {
            return;
        }
        let at = self.span_of(l.syntax());
        let name = field.name.to_string();
        let options = &self.cx.sources.options;
        let feature = crate::features::Feature::FlexibleConstructors;
        let level = options.source;
        let flexible = feature.allowed_in(level);
        let force_preview = options.force_preview;
        let javac = options.javac;
        if options.ecj.active {
            self.check_early_assign_ecj(field, l, flexible);
            return;
        }
        let this_receiver = match crate::lambda::strip_parens(l) {
            ast::Expr::FieldAccess(f) => f
                .receiver()
                .map(|r| crate::lambda::strip_parens(&r))
                .filter(|r| matches!(r, ast::Expr::ThisExpr(_))),
            _ => None,
        };
        if force_preview && flexible {
            let at = match &this_receiver {
                Some(r) => self.this_at(r.syntax()),
                None => at,
            };
            self.feature_check(feature, at);
        }
        if !flexible && javac < 22 {
            if in_ctor_call_args(l.syntax()) {
                match this_receiver {
                    Some(r) => {
                        let at = self.this_at(r.syntax());
                        self.error(
                            messages::CANT_REF_BEFORE_CTOR_CALLED,
                            at,
                            &["this".to_string()],
                        );
                    }
                    None => self.error(messages::CANT_REF_BEFORE_CTOR_CALLED, at, &[name]),
                }
            }
            return;
        }
        if javac < 28
            && !flexible
            && let Some(r) = &this_receiver
        {
            let at = self.this_at(r.syntax());
            self.diags.push(feature.diagnostic(level, at));
        }
        let Some(index) = self.own_field_index(field) else {
            self.error(messages::CANT_REF_BEFORE_CTOR_CALLED, at, &[name]);
            return;
        };
        let has_init = self.cx.field_has_init(index);
        if self.early_restricted {
            let key = if has_init {
                messages::CANT_ASSIGN_INITIALIZED_BEFORE_CTOR_CALLED
            } else {
                messages::CANT_REF_BEFORE_CTOR_CALLED
            };
            self.error(key, at, &[name]);
            return;
        }
        if has_init && self.cx.info.fields[index].flags.contains(Flags::FINAL) {
            return;
        }
        if !flexible && (javac < 28 && this_receiver.is_none() || javac >= 28 && !has_init) {
            self.diags.push(feature.diagnostic(level, at));
        }
        if has_init {
            self.error(
                messages::CANT_ASSIGN_INITIALIZED_BEFORE_CTOR_CALLED,
                at,
                &[name],
            );
        }
    }

    fn own_field_index(&self, field: &MemberRef) -> Option<usize> {
        if field.owner != self.cx.class {
            return None;
        }
        self.cx
            .info
            .fields
            .iter()
            .position(|f| f.name == field.name && f.descriptor == field.descriptor)
    }

    fn check_early_assign_ecj(&mut self, field: &MemberRef, l: &ast::Expr, flexible: bool) {
        let lhs = crate::lambda::strip_parens(l);
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(lhs.syntax()));
        let name = field.name.to_string();
        if !flexible {
            if !in_ctor_call_args(l.syntax()) {
                return;
            }
            if matches!(lhs, ast::Expr::NameExpr(_)) {
                self.error(messages::CANT_REF_BEFORE_CTOR_CALLED, at, &[name]);
                return;
            }
        }
        let Some(index) = self.own_field_index(field) else {
            let declaring = self
                .field_flags(field)
                .map_or(field.owner, |(f, _)| f.class);
            let owner = self.ecj_site_name(&self.types().this_type(declaring), declaring);
            self.error(
                messages::SUPER_FIELD_ASSIGN_IN_EARLY_CONTEXT,
                at,
                &[name, owner],
            );
            return;
        };
        if self.cx.field_has_init(index) {
            self.error(
                messages::CANT_ASSIGN_INITIALIZED_BEFORE_CTOR_CALLED,
                at,
                &[name],
            );
        } else if !flexible {
            self.error(
                messages::JAVA_FEATURE_NOT_SUPPORTED,
                at,
                &[
                    "Flexible Constructor Bodies".to_string(),
                    "25".to_string(),
                    self.cx.sources.options.source.to_string(),
                ],
            );
        }
    }

    fn ecj_invalid_compound(
        &self,
        op: BinaryOp,
        target: &Type,
        value: &Type,
    ) -> Option<(Type, Type)> {
        let syms = self.syms();
        let unboxed = |t: &Type| match (self.numeric_of(t), self.boolean_of(t)) {
            (Some(p), _) => Type::Primitive(p),
            (None, true) => bool_ty(),
            _ => t.clone(),
        };
        let left = match syms.is_string(value) || matches!(value, Type::Null) {
            true => target.clone(),
            false => unboxed(target),
        };
        let right = match syms.is_string(&left) {
            true => value.clone(),
            false => unboxed(value),
        };
        let result = match (&left, &right) {
            _ if syms.is_string(&left) => (op == BinaryOp::Add).then_some(None),
            (Type::Class(c), r) if c.class == syms.object && syms.is_string(r) => {
                (op == BinaryOp::Add).then_some(None)
            }
            (Type::Primitive(a), Type::Primitive(b)) => match op {
                BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr => {
                    (is_integral(*a) && is_integral(*b)).then(|| Some(unary_promote(*a)))
                }
                BinaryOp::And | BinaryOp::Or | BinaryOp::Xor => match (a, b) {
                    (PrimitiveType::Boolean, PrimitiveType::Boolean) => {
                        Some(Some(PrimitiveType::Boolean))
                    }
                    _ => (is_integral(*a) && is_integral(*b)).then(|| Some(binary_promote(*a, *b))),
                },
                _ => (is_numeric(*a) && is_numeric(*b)).then(|| Some(binary_promote(*a, *b))),
            },
            _ => None,
        };
        match result {
            None => Some((left, right)),
            Some(Some(p)) if target.is_reference() && left != Type::Primitive(p) => {
                Some((target.clone(), right))
            }
            Some(_) => None,
        }
    }

    fn ecj_bad_compound(
        &mut self,
        op: BinaryOp,
        left: &Type,
        right: &Type,
        pos: TextSize,
        node: &SyntaxNode,
    ) -> Expr {
        let shown = |t: &Type| match t {
            Type::Null => "null".to_string(),
            _ => self.ecj_captured_types(&[self.mref_capture(pos, crate::mref::CAPTURE_ARG, t)]),
        };
        let (mut l, mut r) = (shown(left), shown(right));
        if l == r {
            let long = |t: &Type| match t.class_id() {
                Some(c) => self.cx.sources.canonical_name(self.model(), c),
                None => l.clone(),
            };
            (l, r) = (long(left), long(right));
        }
        let whole = node
            .ancestors()
            .skip(1)
            .take_while(|n| n.kind() == PAREN_EXPR)
            .last()
            .unwrap_or_else(|| node.clone());
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(&whole));
        self.error(
            messages::BAD_BINARY_OPERANDS,
            at,
            &[format!("{}=", op.symbol()), l, r],
        );
        Expr::error(pos)
    }

    fn failed_assignment(&self, ty: Type, pos: TextSize) -> Expr {
        match self.syms().ecj {
            true => Expr::error(pos),
            false => Expr::new(ExprKind::Error, ty, pos),
        }
    }

    fn ecj_direct_reference(e: &ast::Expr) -> Option<(ast::Expr, SyntaxToken)> {
        match crate::lambda::strip_parens(e) {
            ast::Expr::NameExpr(n) => {
                let token = n.name()?;
                Some((ast::Expr::NameExpr(n), token))
            }
            ast::Expr::FieldAccess(f) => {
                let token = f.name()?;
                Some((ast::Expr::FieldAccess(f), token))
            }
            ast::Expr::AssignExpr(a) if a.op() == Some(EQ) => Self::ecj_direct_reference(&a.lhs()?),
            ast::Expr::PrefixExpr(p) if matches!(p.op(), Some(PLUS2 | MINUS2)) => {
                Self::ecj_direct_reference(&p.operand()?)
            }
            _ => None,
        }
    }

    fn ecj_same_static_field(
        &self,
        left: (&ast::Expr, &crate::ir::MemberRef),
        right: (&ast::Expr, &crate::ir::MemberRef),
    ) -> bool {
        let declared = |field: &crate::ir::MemberRef| match self
            .model()
            .find_field(field.owner, field.name.as_str())
        {
            Ok(merapi_model::FieldLookup::Found(f)) => Some(f.class),
            _ => None,
        };
        let (Some(owner), Some(other)) = (declared(left.1), declared(right.1)) else {
            return false;
        };
        let view = |(node, field): (&ast::Expr, &crate::ir::MemberRef)| {
            let typed = match node {
                ast::Expr::FieldAccess(f) => !matches!(
                    f.receiver().as_ref().map(crate::lambda::strip_parens),
                    Some(ast::Expr::ThisExpr(_))
                ),
                _ => false,
            };
            match typed {
                true => self.types().as_super(&Type::class(field.owner), owner),
                false => Some(self.ecj_implicit_owner(owner)),
            }
        };
        owner == other && (self.types().type_params(owner).is_empty() || view(left) == view(right))
    }

    fn ecj_assignment_without_effect(
        &mut self,
        target: &Expr,
        value: &Expr,
        l: &ast::Expr,
        r: &ast::Expr,
        node: &SyntaxNode,
    ) {
        let variable = |e: &Expr| {
            matches!(
                e.kind,
                ExprKind::Local(_)
                    | ExprKind::Captured { .. }
                    | ExprKind::Field { .. }
                    | ExprKind::StaticField { .. }
            )
        };
        let distinct = match (&target.kind, &value.kind) {
            (ExprKind::Local(a), ExprKind::Local(b)) => a != b,
            (ExprKind::Field { field: a, .. }, ExprKind::Field { field: b, .. })
            | (ExprKind::StaticField { field: a, .. }, ExprKind::StaticField { field: b, .. }) => {
                a.name != b.name
            }
            (a, b) => std::mem::discriminant(a) != std::mem::discriminant(b),
        };
        if !variable(target)
            || variable(value) && distinct
            || matches!(
                value.kind,
                ExprKind::Invoke { .. } | ExprKind::New { .. } | ExprKind::Const
            )
        {
            return;
        }
        let (Some((assigned, name)), Some((read, other))) =
            (Self::ecj_direct_reference(l), Self::ecj_direct_reference(r))
        else {
            return;
        };
        if ast::token_name(&name) != ast::token_name(&other) {
            return;
        }
        let dotted = std::iter::successors(node.first_token(), |t| t.prev_token())
            .skip(1)
            .find(|t| !t.kind().is_trivia())
            .is_some_and(|t| t.kind() == DOT);
        if dotted {
            return;
        }
        let mut fork = self.fork();
        fork.speculative = true;
        let source = fork.expr(&read);
        let direct = |node: &ast::Expr, e: &Expr| match node {
            ast::Expr::FieldAccess(f) => {
                let this = matches!(
                    f.receiver().as_ref().map(crate::lambda::strip_parens),
                    Some(ast::Expr::ThisExpr(t)) if t.qualifier().is_none()
                );
                this || matches!(e.kind, ExprKind::StaticField { .. })
            }
            _ => true,
        };
        let same = match (&target.kind, &source.kind) {
            (ExprKind::Local(a), ExprKind::Local(b)) => a == b,
            (
                ExprKind::Captured { frame, local, .. },
                ExprKind::Captured {
                    frame: f, local: o, ..
                },
            ) => frame == f && local == o,
            (ExprKind::StaticField { field: a, .. }, ExprKind::StaticField { field: b, .. }) => {
                self.ecj_same_static_field((&assigned, a), (&read, b))
                    && self
                        .field_flags(a)
                        .is_some_and(|(_, flags)| !flags.contains(Flags::VOLATILE))
            }
            (ExprKind::Field { field: a, .. }, ExprKind::Field { field: b, .. }) => {
                a.owner == b.owner
                    && self
                        .field_flags(a)
                        .is_some_and(|(_, flags)| !flags.contains(Flags::VOLATILE))
            }
            _ => false,
        };
        let broken = || {
            let mut members = node.ancestors();
            members
                .find(|a| matches!(a.kind(), METHOD_DECL | CONSTRUCTOR_DECL | CLASS_BODY))
                .is_some_and(|m| m.descendants().any(|d| d.kind() == ERROR))
        };
        if same && direct(&assigned, target) && direct(&read, &source) && !broken() {
            let at = Span::new(self.cx.file, crate::unused::trimmed_range(node));
            self.cx.sources.ecj_warn(
                merapi_diag::Diagnostic::warning(crate::ecj_messages::ASSIGNMENT_NO_EFFECT)
                    .arg(ast::token_name(&name).to_string())
                    .at(at),
            );
        }
    }

    fn assign(&mut self, a: &ast::AssignExpr) -> Expr {
        let node = a.syntax();
        let pos = pref(node);
        let (Some(l), Some(r), Some(op)) = (a.lhs(), a.rhs(), a.op()) else {
            return Expr::error(pos);
        };
        let early = op == EQ
            && self.in_prologue
            && self.lambda.is_none()
            && match crate::lambda::strip_parens(&l) {
                ast::Expr::NameExpr(_) => true,
                ast::Expr::FieldAccess(f) => {
                    match f.receiver().as_ref().map(crate::lambda::strip_parens) {
                        Some(ast::Expr::ThisExpr(_)) => true,
                        Some(ast::Expr::SuperExpr(_)) => self.cx.sources.options.javac >= 28,
                        _ => false,
                    }
                }
                _ => false,
            };
        if self.syms().ecj && !names_reference(&l) {
            let at = self.span_of(l.syntax());
            self.error(messages::NOT_A_VARIABLE, at, &[]);
            return Expr::error(pos);
        }
        let saved_early = std::mem::replace(&mut self.early_lhs, early);
        let target = self.expr(&l);
        self.early_lhs = saved_early;
        if early {
            self.check_early_assign(&target, &l);
        }
        if !names_variable(l.syntax()) {
            self.reject_target(&target, &l);
            let _ = self.value(&r);
            return Expr::error(pos);
        }
        if op == EQ {
            let target_ty = target.ty.clone();
            let length = !self.syms().ecj && matches!(target.kind, ExprKind::ArrayLength(_));
            if is_cast(l.syntax()) && !target.is_error()
                || !length
                    && !matches!(
                        target.kind,
                        ExprKind::Error
                            | ExprKind::Local(_)
                            | ExprKind::Field { .. }
                            | ExprKind::StaticField { .. }
                            | ExprKind::ArrayElement { .. }
                            | ExprKind::Captured { .. }
                    )
                    && !matches!(&target.kind, ExprKind::Seq { then, .. } if matches!(then.kind, ExprKind::StaticField { .. }))
            {
                let this = matches!(target.kind, ExprKind::This);
                let _ = self.lvalue(target, l.syntax());
                let _ = self.value(&r);
                return match this {
                    true => self.failed_assignment(target_ty, pos),
                    false => Expr::error(pos),
                };
            }
            self.check_raw_assign(&target, l.syntax());
            let (value, source_ty, source_constant) = if let ast::Expr::ArrayInitializer(_) = r {
                let _ = self.value(&r);
                (Expr::error(pos), Type::Error, None)
            } else {
                self.expr_to_source(&r, &target_ty)
            };
            if self.cx.sources.options.ecj.active {
                self.check_raw_assign_ecj(
                    &target,
                    &source_ty,
                    &value.ty,
                    source_constant.as_ref(),
                    &r,
                    l.syntax(),
                );
            }
            if self.syms().ecj && !self.speculative {
                self.ecj_assignment_without_effect(&target, &value, &l, &r, node);
            }
            let Some(target) = self.lvalue(target, l.syntax()) else {
                return self.failed_assignment(target_ty, pos);
            };
            let ty = target.ty.clone();
            return Expr::new(
                ExprKind::Assign {
                    target: Box::new(target),
                    value: Box::new(value),
                },
                ty,
                pos,
            );
        }
        if is_cast(l.syntax()) && !target.is_error() {
            let _ = self.lvalue(target, l.syntax());
            let _ = self.value(&r);
            return Expr::error(pos);
        }
        let value = if self.syms().ecj {
            self.value(&r)
        } else {
            self.expr(&r)
        };
        if target.is_error() || value.is_error() {
            return self.failed_assignment(target.ty, pos);
        }
        let Some(bop) = binary_op(op) else {
            return Expr::error(pos);
        };
        if self.syms().ecj
            && is_variable_expr(&target)
            && let Some((left, right)) = self.ecj_invalid_compound(bop, &target.ty, &value.ty)
        {
            return self.ecj_bad_compound(bop, &left, &right, pos, node);
        }
        let symbol = bop.symbol();
        let ty = target.ty.clone();
        if matches!(value.ty, Type::Void) && !self.syms().ecj {
            self.bad_binary(symbol, &ty, &value.ty, pos, node);
            return self.failed_assignment(ty, pos);
        }
        let syms = self.syms();
        let value_ty = value.ty.clone();
        let value_constant = value.constant.clone();
        let value_at = self.span_of(r.syntax());
        if syms.is_string(&ty)
            && let Some(class) = self.appended_missing(&value)
        {
            let at = self.span_at(pos, node);
            return self.missing_result(class, at);
        }
        let string_target = syms.is_string(&ty)
            || (syms.is_string(&value.ty)
                && ty.is_reference()
                && self.types().is_castable(&Type::class(syms.string), &ty));
        if bop == BinaryOp::Add && !string_target && syms.is_string(&value.ty) {
            let args = [self.display(&self.shown_type(&value)), self.display(&ty)];
            self.error(messages::INCONVERTIBLE_CAST, value_at, &args);
            return self.failed_assignment(ty, pos);
        }
        let (operand, value) = if bop == BinaryOp::Add && string_target {
            (Operand::String, value)
        } else {
            let ln = self.numeric_of(&ty);
            let rn = self.numeric_of(&value.ty);
            let lb = self.boolean_of(&ty);
            let rb = self.boolean_of(&value.ty);
            match bop {
                BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr => match (ln, rn) {
                    (Some(a), Some(b)) if is_integral(a) && is_integral(b) => {
                        let rp = Type::Primitive(unary_promote(b));
                        let v = self.coerce(value, &rp);
                        (Operand::Prim(unary_promote(a)), self.coerce(v, &int_ty()))
                    }
                    _ => {
                        let _ = self.bad_binary(symbol, &ty, &self.shown_type(&value), pos, node);
                        return self.failed_assignment(ty, pos);
                    }
                },
                BinaryOp::And | BinaryOp::Or | BinaryOp::Xor if lb && rb => (
                    Operand::Prim(PrimitiveType::Boolean),
                    self.coerce(value, &bool_ty()),
                ),
                BinaryOp::And | BinaryOp::Or | BinaryOp::Xor => match (ln, rn) {
                    (Some(a), Some(b)) if is_integral(a) && is_integral(b) => {
                        let p = binary_promote(a, b);
                        (Operand::Prim(p), self.coerce(value, &Type::Primitive(p)))
                    }
                    _ => {
                        let _ = self.bad_binary(symbol, &ty, &self.shown_type(&value), pos, node);
                        return self.failed_assignment(ty, pos);
                    }
                },
                _ => match (ln, rn) {
                    (Some(a), Some(b)) => {
                        let p = binary_promote(a, b);
                        (Operand::Prim(p), self.coerce(value, &Type::Primitive(p)))
                    }
                    _ => {
                        let _ = self.bad_binary(symbol, &ty, &self.shown_type(&value), pos, node);
                        return self.failed_assignment(ty, pos);
                    }
                },
            }
        };
        if matches!(operand, Operand::String) {
            let at = crate::enter::first_token(node, merapi_syntax::SyntaxKind::PLUSEQ)
                .map_or_else(
                    || self.span_at(pos, node),
                    |tok| merapi_span::Span::new(self.cx.file, tok.text_range()),
                );
            self.complete_string_builder(at);
        }
        let target = self.lvalue(target, l.syntax());
        if let Operand::Prim(p) = operand
            && ty.is_reference()
        {
            let result = Type::Primitive(p);
            if !self.types().is_castable(&result, &ty) {
                let args = [self.display(&result), self.display(&ty)];
                self.error(messages::INCOMPATIBLE_TYPES, value_at, &args);
                return self.failed_assignment(ty, pos);
            }
        }
        let Some(target) = target else {
            let last = self.diags.last();
            return match last.is_some_and(|d| d.key == messages::NOT_A_VARIABLE) {
                true => Expr::error(pos),
                false => self.failed_assignment(ty, pos),
            };
        };
        if let Operand::Prim(p) = operand {
            self.lint_compound(bop, p, &value_ty, value_constant.as_ref(), &ty, value_at);
        }
        if self.cx.sources.options.ecj.active {
            self.ecj_compound_cast(op, &ty, &r, &value_ty);
        }
        Expr::new(
            ExprKind::CompoundAssign {
                op: bop,
                operand,
                target: Box::new(target),
                value: Box::new(value),
                dependent: false,
            },
            ty,
            pos,
        )
    }
}

fn clear_reference_result(e: &mut Expr) {
    match &mut e.kind {
        ExprKind::Switch(sw) => sw.info.reference_result = false,
        ExprKind::Convert { expr, .. } => clear_reference_result(expr),
        ExprKind::Conditional {
            then, otherwise, ..
        } => {
            clear_reference_result(then);
            clear_reference_result(otherwise);
        }
        _ => {}
    }
}

fn poly_target(t: &Type) -> bool {
    !matches!(t, Type::Void | Type::Error)
}

fn pending_call(receiver: Option<Expr>, args: Vec<Expr>, ty: Type, pos: TextSize) -> Expr {
    let stmts: Vec<Stmt> = receiver
        .into_iter()
        .chain(args)
        .filter(|e| !matches!(e.kind, ExprKind::Error))
        .map(|e| Stmt {
            pos: e.pos,
            kind: StmtKind::Expr(e),
        })
        .collect();
    let placeholder = Expr::new(ExprKind::Error, ty.clone(), pos);
    if stmts.is_empty() {
        return placeholder;
    }
    Expr::new(
        ExprKind::Let {
            stmts,
            expr: Box::new(placeholder),
        },
        ty,
        pos,
    )
}

fn dotted_name(e: &ast::Expr) -> Option<String> {
    match e {
        ast::Expr::NameExpr(n) => Some(ast::token_name(&n.name()?).to_string()),
        ast::Expr::FieldAccess(f) => {
            let recv = dotted_name(&f.receiver()?)?;
            Some(format!("{recv}.{}", ast::token_name(&f.name()?)))
        }
        _ => None,
    }
}

fn has_type_arguments(node: &SyntaxNode) -> bool {
    let green = node.green();
    let mut nodes = green.children().filter_map(|c| c.into_node());
    nodes.any(|n| n.kind() == rowan::SyntaxKind(TYPE_ARGUMENTS as u16))
}

fn names_reference(e: &ast::Expr) -> bool {
    let e = crate::lambda::strip_parens(e);
    !matches!(
        e,
        ast::Expr::MethodCall(_)
            | ast::Expr::NewExpr(_)
            | ast::Expr::BinaryExpr(_)
            | ast::Expr::InstanceofExpr(_)
            | ast::Expr::ArrayCreationExpr(_)
            | ast::Expr::Literal(_)
    ) && names_variable(e.syntax())
}

fn names_variable(node: &SyntaxNode) -> bool {
    if matches!(node.kind(), NAME_EXPR | FIELD_ACCESS | ARRAY_ACCESS) {
        return true;
    }
    let e = ast::Expr::cast(node.clone()).map(|e| crate::lambda::strip_parens(&e));
    !matches!(
        e,
        Some(
            ast::Expr::CastExpr(_)
                | ast::Expr::ConditionalExpr(_)
                | ast::Expr::SwitchExpr(_)
                | ast::Expr::AssignExpr(_)
        )
    )
}

fn is_cast(node: &SyntaxNode) -> bool {
    match node.kind() {
        CAST_EXPR => true,
        PAREN_EXPR => node.children().any(|c| is_cast(&c)),
        _ => false,
    }
}

fn is_variable_expr(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_)
        | ExprKind::Field { .. }
        | ExprKind::StaticField { .. }
        | ExprKind::ArrayElement { .. }
        | ExprKind::Captured { .. } => true,
        ExprKind::Seq { then, .. } => matches!(then.kind, ExprKind::StaticField { .. }),
        _ => false,
    }
}

fn this_field_access(node: &merapi_syntax::SyntaxNode) -> Option<(TextRange, String)> {
    let mut owner = node.clone();
    while let Some(parent) = owner.parent().filter(|p| p.kind() == PAREN_EXPR) {
        owner = parent;
    }
    let access = owner.parent().and_then(ast::FieldAccess::cast)?;
    if access.receiver().map(|r| r.syntax().clone()).as_ref() != Some(&owner) {
        return None;
    }
    let name = access.name()?;
    Some((
        crate::unused::trimmed_range(access.syntax()),
        ast::token_name(&name).to_string(),
    ))
}

fn in_ctor_call(node: &merapi_syntax::SyntaxNode) -> bool {
    for anc in node.ancestors() {
        match anc.kind() {
            LAMBDA_EXPR
            | CLASS_BODY
            | ENUM_BODY
            | METHOD_DECL
            | CONSTRUCTOR_DECL
            | COMPACT_CONSTRUCTOR_DECL => return false,
            METHOD_CALL
                if ast::MethodCall::cast(anc.clone())
                    .is_some_and(|mc| mc.is_constructor_invocation()) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

fn in_ctor_call_args(node: &merapi_syntax::SyntaxNode) -> bool {
    for anc in node.ancestors() {
        match anc.kind() {
            LAMBDA_EXPR
            | CLASS_BODY
            | ENUM_BODY
            | METHOD_DECL
            | CONSTRUCTOR_DECL
            | COMPACT_CONSTRUCTOR_DECL => return false,
            ARG_LIST
                if anc
                    .parent()
                    .and_then(ast::MethodCall::cast)
                    .is_some_and(|mc| mc.is_constructor_invocation()) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

fn ecj_name_reference(node: &SyntaxNode) -> bool {
    let mut cur = node.clone();
    loop {
        match cur.kind() {
            NAME_EXPR => return true,
            FIELD_ACCESS => match ast::FieldAccess::cast(cur.clone()).and_then(|f| f.receiver()) {
                Some(r) => cur = r.syntax().clone(),
                None => return false,
            },
            _ => return false,
        }
    }
}

fn element_of(ty: &Type) -> &Type {
    let mut element = ty;
    while let Type::Array(e) = element {
        element = e;
    }
    element
}
