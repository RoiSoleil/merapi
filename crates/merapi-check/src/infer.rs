use std::rc::Rc;
use std::sync::Arc;

use merapi_model::{ClassId, MethodId, Type};
use merapi_span::{Span, TextSize};
use merapi_syntax::SyntaxKind::{
    ARG_LIST, ARRAY_ACCESS, CAST_EXPR, CONDITIONAL_EXPR, EXPR_STMT, FIELD_ACCESS, FOREACH_STMT,
    INSTANCEOF_EXPR, LAMBDA_EXPR, LOCAL_VAR_DECL, METHOD_CALL, METHOD_REF, PAREN_EXPR, SWITCH_EXPR,
    SWITCH_STMT, VARIABLE_DECLARATOR, YIELD_STMT,
};
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use merapi_types::{
    ArgType, CandidateOutcome, Instantiated, Instantiation, MethodCheckError, MethodType, Phase,
    Selection, Target,
};

use crate::attr::Attr;
use crate::generics::TypeOps;
use crate::ir::*;
use crate::messages;
use crate::resolve::Cand;

pub struct CallArgs<'c> {
    pub exprs: Vec<Expr>,
    pub types: Vec<ArgType<'c>>,
    pub poly: Vec<Option<ast::Expr>>,
    pub list: Option<ast::ArgList>,
}

impl CallArgs<'_> {
    pub(crate) fn ecj_poly_text(&self, i: usize, inferred: bool, ty: &Type) -> Option<String> {
        let node = self.poly.get(i)?.as_ref()?;
        let call = match self.types.get(i) {
            Some(ArgType::Call(p)) => is_poly_call(node) && p.returns_inferred_type(),
            _ => {
                matches!(crate::lambda::strip_parens(node), ast::Expr::NewExpr(n) if new_is_diamond(&n))
            }
        };
        match call && !inferred {
            true => crate::attr::Attr::ecj_uninferred_text(node),
            false => crate::attr::Attr::ecj_poly_text(node, ty),
        }
    }

    pub fn has_poly(&self) -> bool {
        self.poly.iter().any(Option::is_some)
    }

    pub fn standalone(exprs: Vec<Expr>) -> Self {
        let types = exprs
            .iter()
            .map(|e| ArgType::Standalone(e.ty.clone()))
            .collect();
        CallArgs {
            exprs,
            types,
            poly: Vec::new(),
            list: None,
        }
    }

    pub fn has_erroneous_type(&self) -> bool {
        self.types
            .iter()
            .any(|t| matches!(t, ArgType::Standalone(Type::Error)))
    }

    pub fn has_error(&self) -> bool {
        self.exprs
            .iter()
            .zip(&self.types)
            .any(|(e, t)| e.is_error() && !matches!(t, ArgType::Deferred(_)))
    }
}

type PolyState<'c> = (Vec<Option<ast::Expr>>, Vec<ArgType<'c>>, usize);

pub struct CallContext {
    pub expected: Option<Type>,
    pub poly: bool,
    pub forced: Option<Box<merapi_types::Instantiated>>,
    pub plain: bool,
}

pub enum Outcome {
    Selected(Cand, u8),
    Partial(Type),
    Failed,
}

fn selected_cand(
    base: &Cand,
    params: Arc<[Type]>,
    ret: Type,
    thrown: Box<[Type]>,
    unchecked_infer: bool,
) -> Cand {
    Cand {
        owner: base.owner,
        name: base.name,
        params,
        unerased_params: base.unerased_params.clone(),
        varargs: base.varargs,
        flags: base.flags,
        ret,
        descriptor: base.descriptor,
        thrown,
        infer: false,
        raw_site: base.raw_site.clone(),
        erased_params_changed: base.erased_params_changed,
        bad_type_args: None,
        bad_bound: base.bad_bound,
        unchecked_targs: base.unchecked_targs,
        unchecked_infer,
        propagated: false,
        unsolved_params: 0,
        equivalents: base.equivalents,
        inherited: base.inherited,
        method: base.method,
        via: base.via,
        inaccessible: base.inaccessible,
        unmerged: false,
        overridden_varargs: None,
        may_be_bad: std::cell::Cell::new(None),
    }
}

fn cand_from_method_type(base: &Cand, mt: &MethodType, unchecked: bool) -> Cand {
    selected_cand(
        base,
        Arc::from(mt.params.as_ref()),
        mt.ret.clone(),
        mt.throws.clone(),
        unchecked,
    )
}

fn cand_from_owned_method_type(base: &Cand, mt: MethodType, unchecked: bool) -> Cand {
    let MethodType {
        params: original,
        ret,
        throws,
        ..
    } = mt;
    let params: Arc<[Type]> = original.into();
    selected_cand(base, params, ret, throws, unchecked)
}

const SOLVES_OUTER_CONTEXTS_SINCE: u32 = 25;

pub(crate) fn capture_identity(t: &Type) -> bool {
    match t {
        Type::Class(c) => {
            !c.args.iter().any(|a| matches!(a, Type::Wildcard(_)))
                && c.outer.as_ref().is_none_or(capture_identity)
        }
        _ => true,
    }
}

fn element_value(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::ArrayElement { .. } => true,
        ExprKind::CheckCast(e) => element_value(e),
        _ => false,
    }
}

fn is_standalone(node: &SyntaxNode) -> bool {
    let mut value = node.clone();
    while let Some(parent) = value.parent() {
        match parent.kind() {
            PAREN_EXPR | CONDITIONAL_EXPR => value = parent,
            YIELD_STMT | EXPR_STMT => match parent.ancestors().find(|a| a.kind() == SWITCH_EXPR) {
                Some(switch) => value = switch,
                None => return false,
            },
            LOCAL_VAR_DECL | VARIABLE_DECLARATOR => {
                let mut declarations = parent.ancestors().take(2);
                return declarations.any(|d| {
                    d.children()
                        .any(|c| ast::ClassType::cast(c).is_some_and(|c| crate::attr::is_var(&c)))
                });
            }
            kind => {
                return matches!(
                    kind,
                    FIELD_ACCESS
                        | METHOD_CALL
                        | METHOD_REF
                        | ARRAY_ACCESS
                        | INSTANCEOF_EXPR
                        | CAST_EXPR
                        | SWITCH_EXPR
                        | SWITCH_STMT
                        | FOREACH_STMT
                );
            }
        }
    }
    false
}

pub(crate) fn strip(e: &ast::Expr) -> ast::Expr {
    let mut e = e.clone();
    while let ast::Expr::ParenExpr(p) = &e {
        match p.expr() {
            Some(x) => e = x,
            None => break,
        }
    }
    e
}

fn capture_changes(t: &Type) -> bool {
    match t {
        Type::Class(c) => {
            c.args.iter().any(|a| matches!(a, Type::Wildcard(_)))
                || c.outer.as_ref().is_some_and(capture_changes)
        }
        _ => false,
    }
}

fn method_call_is_constructor(mc: &ast::MethodCall) -> bool {
    use merapi_syntax::SyntaxKind::{IDENT, SUPER_KW, THIS_KW, UNDERSCORE};
    for child in mc.syntax().green().children() {
        if matches!(child, rowan::NodeOrToken::Token(_)) {
            match merapi_syntax::SyntaxKind::from_raw(child.kind().0) {
                IDENT | UNDERSCORE => return false,
                THIS_KW | SUPER_KW => return true,
                _ => {}
            }
        }
    }
    false
}

pub(crate) fn new_is_diamond(n: &ast::NewExpr) -> bool {
    let mut ty = None;
    let new_green = n.syntax().green();
    for child in new_green.children() {
        if let rowan::NodeOrToken::Node(node) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(node.kind().0);
            if ast::ClassType::can_cast(kind) {
                ty = Some(node);
            }
        }
    }
    let Some(ty) = ty else {
        return false;
    };
    let mut args = None;
    for child in ty.children() {
        if let rowan::NodeOrToken::Node(node) = child {
            let kind = merapi_syntax::SyntaxKind::from_raw(node.kind().0);
            if ast::TypeArguments::can_cast(kind) {
                args = Some(node);
                break;
            }
        }
    }
    let Some(args) = args else {
        return false;
    };
    !args.children().any(|child| child.as_node().is_some())
}

pub(crate) type PolyArgCache<'c> =
    rustc_hash::FxHashMap<(merapi_span::TextRange, merapi_syntax::SyntaxKind), CachedArg<'c>>;

#[derive(Clone)]
pub(crate) enum CachedArg<'c> {
    Call(Expr, std::rc::Rc<merapi_types::PartialCall<'c>>),
    Branches(Option<ArgType<'c>>),
}

fn is_conditional_expr(e: &ast::Expr) -> bool {
    match e {
        ast::Expr::ConditionalExpr(_) => true,
        ast::Expr::ParenExpr(_) => matches!(strip(e), ast::Expr::ConditionalExpr(_)),
        _ => false,
    }
}

pub fn is_poly_call(e: &ast::Expr) -> bool {
    let owned = matches!(e, ast::Expr::ParenExpr(_)).then(|| strip(e));
    match owned.as_ref().unwrap_or(e) {
        ast::Expr::MethodCall(mc) => !method_call_is_constructor(mc),
        ast::Expr::NewExpr(n) => new_is_diamond(n),
        _ => false,
    }
}

fn targets_agree(logged: Option<&Type>, current: Option<&Type>) -> bool {
    match (logged, current) {
        (None, None) => true,
        (Some(l), Some(c)) => same_shape(l, c),
        _ => false,
    }
}

fn same_shape(a: &Type, b: &Type) -> bool {
    use merapi_model::Wildcard;
    match (a, b) {
        (Type::Infer(_) | Type::Captured(_), _) => true,
        (Type::Class(x), Type::Class(y)) => {
            x.class == y.class
                && x.args.len() == y.args.len()
                && x.args
                    .iter()
                    .zip(y.args.iter())
                    .all(|(p, q)| same_shape(p, q))
                && match (&x.outer, &y.outer) {
                    (None, None) => true,
                    (Some(p), Some(q)) => same_shape(p, q),
                    _ => false,
                }
        }
        (Type::Array(p), Type::Array(q)) => same_shape(p, q),
        (Type::Wildcard(p), Type::Wildcard(q)) => match (&**p, &**q) {
            (Wildcard::Unbounded, Wildcard::Unbounded) => true,
            (Wildcard::Extends(p), Wildcard::Extends(q))
            | (Wildcard::Super(p), Wildcard::Super(q)) => same_shape(p, q),
            _ => false,
        },
        (Type::Intersection(p), Type::Intersection(q)) => {
            if p.components.iter().any(synthetic) {
                p.components.len() == q.components.len()
                    && p.components
                        .iter()
                        .all(|p| q.components.iter().any(|q| same_shape(p, q)))
            } else {
                a == b
            }
        }
        _ => a == b,
    }
}

fn synthetic(t: &Type) -> bool {
    match t {
        Type::Infer(_) | Type::Captured(_) => true,
        Type::Class(c) => c.args.iter().any(synthetic) || c.outer.as_ref().is_some_and(synthetic),
        Type::Array(e) => synthetic(e),
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Unbounded => false,
            merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => synthetic(b),
        },
        Type::Intersection(i) => i.components.iter().any(synthetic),
        _ => false,
    }
}

fn phase_number(p: Phase) -> u8 {
    match p {
        Phase::Basic => 1,
        Phase::Box => 2,
        Phase::Varargs => 3,
    }
}

impl<'a, 'c> Attr<'a, 'c> {
    fn detail_message(&self, d: &merapi_types::MethodCheckDetail) -> String {
        self.detail_message_at(d, 4)
    }

    pub(crate) fn detail_message_at(
        &self,
        d: &merapi_types::MethodCheckDetail,
        base: usize,
    ) -> String {
        use merapi_types::MethodCheckDetail as D;
        match d {
            D::Functional { .. } => crate::lambda::render_detail(self, d, base),
            D::InconvertibleTypes { found, req } => format!(
                "{} cannot be converted to {}",
                self.display(found),
                self.display(req)
            ),
            D::PossibleLossOfPrecision { found, req } => format!(
                "possible lossy conversion from {} to {}",
                self.display(found),
                self.display(req)
            ),
            D::Inference(e) if self.syms().ecj => self.inference_message(e),
            D::Inference(e) => {
                let shown = self.inference_message(e);
                shown.replace("\n    ", &format!("\n{}", " ".repeat(base + 2)))
            }
            D::Other(s) => s.clone(),
        }
    }

    pub(crate) fn mentions_method_tvar(&self, ty: &Type) -> bool {
        match ty {
            Type::TypeVar(v) => matches!(
                self.model().type_var_info(*v).map(|i| i.owner),
                Some(merapi_model::TypeVarOwner::Method(_))
            ),
            Type::Class(c) => {
                c.args.iter().any(|a| self.mentions_method_tvar(a))
                    || c.outer
                        .as_ref()
                        .is_some_and(|o| self.mentions_method_tvar(o))
            }
            Type::Array(e) => self.mentions_method_tvar(e),
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Unbounded => false,
                merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                    self.mentions_method_tvar(b)
                }
            },
            Type::Intersection(i) => i.components.iter().any(|c| self.mentions_method_tvar(c)),
            _ => false,
        }
    }

    fn arg_detail(e: &MethodCheckError) -> Option<&merapi_types::MethodCheckDetail> {
        match e {
            MethodCheckError::ArgMismatch { detail, .. }
            | MethodCheckError::VarargsMismatch { detail, .. } => Some(detail),
            _ => None,
        }
    }

    fn ecj_allocation_span(&self, at: Span) -> Span {
        let root = self.cx.sources.root(self.cx.scope.file_index);
        let node = match root.syntax().covering_element(at.range) {
            rowan::NodeOrToken::Node(n) => Some(n),
            rowan::NodeOrToken::Token(t) => t.parent(),
        };
        node.into_iter()
            .flat_map(|n| n.ancestors())
            .find(|n| n.kind() == merapi_syntax::SyntaxKind::NEW_EXPR)
            .map_or(at, |n| {
                Span::new(self.cx.file, crate::attr::parenthesized_range(&n))
            })
    }

    fn diamond_detail_class(&self, detail: &merapi_types::MethodCheckDetail) -> Option<ClassId> {
        use merapi_types::{InferenceError as E, MethodCheckDetail as D};
        let var_class = |t: &Type| -> Option<ClassId> {
            let Type::TypeVar(v) = t else {
                return None;
            };
            match self.model().type_var_info(*v)?.owner {
                merapi_model::TypeVarOwner::Class(c) => Some(c),
                _ => None,
            }
        };
        match detail {
            D::Inference(E::NoConformingInstance { vars, from, .. }) => {
                let class = from.class_id()?;
                (!vars.is_empty() && vars.iter().all(|v| var_class(v) == Some(class)))
                    .then_some(class)
            }
            D::Inference(
                E::IncompatibleBounds { var, .. }
                | E::IncompatibleEqBounds { var, .. }
                | E::IncompatibleUpperBounds { var, .. },
            ) => var_class(var),
            D::InconvertibleTypes { found, .. } => found.class_id(),
            _ => None,
        }
    }

    fn diamond_arg(
        &self,
        cargs: &CallArgs,
        detail: &merapi_types::MethodCheckDetail,
    ) -> Option<(ClassId, usize, Vec<usize>)> {
        if self.syms().ecj {
            return None;
        }
        let class = self.diamond_detail_class(detail)?;
        let mut hits = Vec::new();
        for (i, t) in cargs.types.iter().enumerate() {
            let ArgType::Call(p) = t else {
                continue;
            };
            let Some(m) = p.method else {
                continue;
            };
            if m.class != class {
                continue;
            }
            if self
                .model()
                .method(m)
                .is_some_and(|info| info.is_constructor())
            {
                hits.push(i);
            }
        }
        let first = *hits.first()?;
        Some((class, first, hits))
    }

    fn diamond_wrapped_detail(
        &self,
        detail: &merapi_types::MethodCheckDetail,
        class: ClassId,
        indent: usize,
    ) -> String {
        let inner = crate::lambda::indent(&self.detail_message_at(detail, 4), indent - 4);
        format!(
            "cannot infer type arguments for {}<>\n{}reason: {}",
            self.types().class_symbol(class),
            " ".repeat(indent),
            inner
        )
    }

    fn failure_reason(&self, c: &Cand, cargs: &CallArgs, e: &MethodCheckError) -> String {
        match &c.bad_type_args {
            Some(reason) if c.inaccessible => reason.clone(),
            _ => self.check_error_message_diamond(cargs, e),
        }
    }

    fn check_error_message_diamond(&self, cargs: &CallArgs, e: &MethodCheckError) -> String {
        let Some(detail) = Self::arg_detail(e) else {
            return self.check_error_message(e);
        };
        let Some((class, _, _)) = self.diamond_arg(cargs, detail) else {
            return self.check_error_message(e);
        };
        let wrapped = self.diamond_wrapped_detail(detail, class, 6);
        let vars = |v: &[Type]| self.types().display_list(v);
        match e {
            MethodCheckError::ArgMismatch {
                infer_vars: None, ..
            } => format!("argument mismatch; {wrapped}"),
            MethodCheckError::ArgMismatch {
                infer_vars: Some(v),
                ..
            } => format!(
                "cannot infer type-variable(s) {}\n    (argument mismatch; {wrapped})",
                vars(v)
            ),
            MethodCheckError::VarargsMismatch {
                infer_vars: None, ..
            } => format!("varargs mismatch; {wrapped}"),
            MethodCheckError::VarargsMismatch {
                infer_vars: Some(v),
                ..
            } => format!(
                "cannot infer type-variable(s) {}\n    (varargs mismatch; {wrapped})",
                vars(v)
            ),
            _ => self.check_error_message(e),
        }
    }

    fn compressed_diamond(
        &mut self,
        cargs: &CallArgs,
        detail: &merapi_types::MethodCheckDetail,
        formals: &[Type],
        varargs: bool,
    ) -> bool {
        if !self.cx.sources.options.compact_diags || self.syms().ecj {
            return false;
        }
        let Some((class, _, hits)) = self.diamond_arg(cargs, detail) else {
            return false;
        };
        let target = match detail {
            merapi_types::MethodCheckDetail::Inference(
                merapi_types::InferenceError::NoConformingInstance { to, .. },
            ) => Some(to.clone()),
            merapi_types::MethodCheckDetail::InconvertibleTypes { req, .. } => Some(req.clone()),
            _ => None,
        };
        let formal_at = |i: usize| -> Option<Type> {
            let last = formals.last()?;
            if i + 1 < formals.len() || !varargs {
                formals.get(i).cloned()
            } else {
                match last {
                    Type::Array(c) => Some((**c).clone()),
                    t => Some(t.clone()),
                }
            }
        };
        let chosen = match &target {
            Some(target) => {
                let matched: Vec<usize> = hits
                    .iter()
                    .copied()
                    .filter(|&i| formal_at(i).as_ref() == Some(target))
                    .collect();
                if matched.len() == 1 {
                    Some(matched[0])
                } else if hits.len() == 1 {
                    Some(hits[0])
                } else {
                    None
                }
            }
            None => {
                if hits.len() == 1 {
                    Some(hits[0])
                } else {
                    None
                }
            }
        };
        let Some(idx) = chosen else {
            return false;
        };
        let Some(node) = cargs.poly.get(idx).and_then(|p| p.as_ref()) else {
            return false;
        };
        let owned = matches!(node, ast::Expr::ParenExpr(_)).then(|| strip(node));
        let ast::Expr::NewExpr(n) = owned.as_ref().unwrap_or(node) else {
            return false;
        };
        let Some(ct) = n.ty() else {
            return false;
        };
        let tvars: Vec<Type> = self
            .types()
            .type_params(class)
            .iter()
            .map(|v| Type::TypeVar(*v))
            .collect();
        let text = self.numbered(&tvars, || {
            format!(
                "{}{}",
                self.diamond_wrapped_detail(detail, class, 4),
                self.shown_where_clause(&tvars)
            )
        });
        let at = self.diamond_span(&ct);
        self.error(messages::COMPRESSED_PROB, at, &[text.clone(), text]);
        true
    }

    pub fn inference_message(&self, e: &merapi_types::InferenceError) -> String {
        use merapi_types::{BoundKind as K, InferenceError as E};
        let list = |ts: &[Type]| self.types().display_list(ts);
        let frag = |(k, ts): &(K, Vec<Type>)| match k {
            K::Eq => format!("equality constraints: {}", list(ts)),
            K::Lower => format!("lower bounds: {}", list(ts)),
            K::Upper => format!("upper bounds: {}", list(ts)),
        };
        match e {
            E::IncompatibleEqBounds { var, bounds } => format!(
                "inference variable {} has incompatible equality constraints {}",
                self.display(var),
                list(bounds)
            ),
            E::IncompatibleUpperBounds { var, bounds } => format!(
                "inference variable {} has incompatible upper bounds {}",
                self.display(var),
                list(bounds)
            ),
            E::IncompatibleBounds { var, first, second } => format!(
                "inference variable {} has incompatible bounds\n    {}\n    {}",
                self.display(var),
                frag(first),
                frag(second)
            ),
            E::InferredDoNotConform {
                kind,
                inferred,
                bounds,
            } => {
                let (what, label) = match kind {
                    K::Eq => ("equality constraint(s)", "equality constraints(s)"),
                    K::Lower => ("lower bound(s)", "lower bound(s)"),
                    K::Upper => ("upper bound(s)", "upper bound(s)"),
                };
                format!(
                    "inferred type does not conform to {what}\n    inferred: {}\n    {label}: {}",
                    self.display(inferred),
                    list(bounds)
                )
            }
            E::NoUniqueMaximalInstance { var, bounds } => format!(
                "no unique maximal instance exists for type variable {} with upper bounds {}",
                self.display(var),
                list(bounds)
            ),
            E::NoUniqueMinimalInstance { var, bounds } => format!(
                "no unique minimal instance exists for type variable {} with lower bounds {}",
                self.display(var),
                list(bounds)
            ),
            E::NoConformingInstance { vars, from, to } => format!(
                "no instance(s) of type variable(s) {} exist so that {} conforms to {}",
                list(vars),
                self.display(from),
                self.display(to)
            ),
            E::NoProgress => String::new(),
        }
    }

    pub fn check_error_message(&self, e: &MethodCheckError) -> String {
        let vars = |v: &[Type]| self.types().display_list(v);
        match e {
            MethodCheckError::ArityMismatch { infer_vars: None } => {
                "actual and formal argument lists differ in length".to_string()
            }
            MethodCheckError::ArityMismatch {
                infer_vars: Some(v),
            } => format!(
                "cannot infer type-variable(s) {}\n    (actual and formal argument lists differ in length)",
                vars(v)
            ),
            MethodCheckError::ArgMismatch {
                infer_vars: None,
                detail,
                ..
            } => format!("argument mismatch; {}", self.detail_message(detail)),
            MethodCheckError::ArgMismatch {
                infer_vars: Some(v),
                detail,
                ..
            } => format!(
                "cannot infer type-variable(s) {}\n    (argument mismatch; {})",
                vars(v),
                self.detail_message(detail)
            ),
            MethodCheckError::VarargsMismatch {
                infer_vars: None,
                detail,
            } => format!("varargs mismatch; {}", self.detail_message(detail)),
            MethodCheckError::VarargsMismatch {
                infer_vars: Some(v),
                detail,
            } => format!(
                "cannot infer type-variable(s) {}\n    (varargs mismatch; {})",
                vars(v),
                self.detail_message(detail)
            ),
            MethodCheckError::WrongNumberTypeArgs { required } => {
                format!("wrong number of type arguments; required {required}")
            }
            MethodCheckError::ExplicitParamDoNotConform { arg, bounds } => format!(
                "explicit type argument {} does not conform to declared bound(s) {}",
                self.display(arg),
                vars(bounds)
            ),
            MethodCheckError::Inference(e) => self.inference_message(e),
        }
    }

    pub(crate) fn method_tvars(&self, m: Option<merapi_model::MethodId>) -> Vec<Type> {
        m.and_then(|m| self.model().method(m))
            .map(|i| i.type_params.iter().map(|v| Type::TypeVar(*v)).collect())
            .unwrap_or_default()
    }

    pub fn call_args(&mut self, list: Option<ast::ArgList>) -> CallArgs<'c> {
        let Some(list) = list else {
            return CallArgs {
                exprs: Vec::new(),
                types: Vec::new(),
                poly: Vec::new(),
                list: None,
            };
        };
        let args = list.args();
        let cap = args.size_hint().0;
        let mut out = CallArgs {
            exprs: Vec::with_capacity(cap),
            types: Vec::with_capacity(cap),
            poly: Vec::new(),
            list: Some(list.clone()),
        };
        let mark = self.diags.len();
        for a in args {
            let (e, t, poly) = self.arg_of(&a);
            let idx = out.exprs.len();
            out.exprs.push(e);
            out.types.push(t);
            if !out.poly.is_empty() {
                out.poly.push(poly);
            } else if poly.is_some() {
                out.poly.resize(idx, None);
                out.poly.push(poly);
            }
        }
        self.deferred_args = (0, 0);
        if self.diags.len() > mark && !self.syms().ecj {
            self.delay_deferred_args(&list, mark);
        }
        out
    }

    #[cold]
    fn delay_deferred_args(&mut self, list: &ast::ArgList, mark: usize) {
        let mut ranges = Vec::new();
        for arg in list.args() {
            if self.is_deferred_arg(&arg) {
                ranges.push(arg.syntax().text_range());
            }
        }
        let deferred = |d: &mut merapi_diag::Diagnostic| {
            let at = d.primary.as_ref().map(|l| l.span.range.start());
            at.is_some_and(|at| ranges.iter().any(|r| r.contains_inclusive(at)))
        };
        let mut late: Vec<_> = self.diags.extract_if(mark.., deferred).collect();
        self.deferred_args = (self.diags.len(), late.len());
        self.diags.append(&mut late);
    }

    fn branches_arg(
        &mut self,
        a: &ast::Expr,
        attribute: impl FnOnce(&mut Self) -> Option<ArgType<'c>>,
    ) -> Option<ArgType<'c>> {
        let key = (a.syntax().text_range(), a.syntax().kind());
        if let Some(CachedArg::Branches(arg)) = self.poly_args.get(&key) {
            return arg.clone();
        }
        let arg = attribute(self);
        self.poly_args.insert(key, CachedArg::Branches(arg.clone()));
        arg
    }

    pub(crate) fn arg_of(&mut self, a: &ast::Expr) -> (Expr, ArgType<'c>, Option<ast::Expr>) {
        let speculate = self.types().mt.is_some();
        if speculate {
            let owned = matches!(a, ast::Expr::ParenExpr(_)).then(|| strip(a));
            let inner = owned.as_ref().unwrap_or(a);
            let mut poly_call = false;
            if self
                .ecj_provisional
                .is_some_and(|r| r.contains_range(a.syntax().text_range()))
                && implicit_lambda(inner)
            {
                let pos = crate::attr::start(a.syntax());
                let e = Expr::new(ExprKind::Null, Type::Null, pos);
                return (e, ArgType::Standalone(Type::Null), None);
            }
            match inner {
                ast::Expr::LambdaExpr(l) if self.ecj_mixed_var_param(l).is_none() => {
                    let pos = crate::attr::start(a.syntax());
                    let placeholder = Expr::new(ExprKind::Error, Type::Error, pos);
                    return (placeholder, self.lambda_arg(l), Some(a.clone()));
                }
                ast::Expr::ConditionalExpr(c) => {
                    if let Some(t) = self.branches_arg(a, |s| s.conditional_arg(c)) {
                        let pos = crate::attr::start(a.syntax());
                        let placeholder = Expr::new(ExprKind::Error, Type::Error, pos);
                        return (placeholder, t, Some(a.clone()));
                    }
                }
                ast::Expr::SwitchExpr(sw) => {
                    let arg = |s: &mut Self| s.switch_arg(sw).and_then(|(_, arg)| arg);
                    if let Some(t) = self.branches_arg(a, arg) {
                        let pos = crate::attr::start(a.syntax());
                        let placeholder = Expr::new(ExprKind::Error, Type::Error, pos);
                        return (placeholder, t, Some(a.clone()));
                    }
                }
                ast::Expr::MethodRef(m) => {
                    let pos = crate::attr::start(a.syntax());
                    let placeholder = Expr::new(ExprKind::Error, Type::Error, pos);
                    return match self.method_ref_arg(m, pos) {
                        Some(t) => (placeholder, t, Some(a.clone())),
                        None => (placeholder, ArgType::Standalone(Type::Error), None),
                    };
                }
                ast::Expr::MethodCall(mc) => {
                    poly_call = !method_call_is_constructor(mc);
                }
                ast::Expr::NewExpr(n) => {
                    poly_call = new_is_diamond(n);
                }
                _ => {}
            }
            if poly_call {
                let key = (a.syntax().text_range(), a.syntax().kind());
                if let Some(CachedArg::Call(e, p)) = self.poly_args.get(&key) {
                    return (e.clone(), ArgType::Call(p.clone()), Some(a.clone()));
                }
                let mark = self.diags.len();
                let found_mark = crate::find::mark();
                let nested_mark = self.cx.nested.borrow().len();
                self.poly_mode = true;
                self.last_partial = None;
                let e = self.value(a);
                self.poly_mode = false;
                let partial = self.last_partial.take();
                if let Some(p) = partial.filter(|_| !matches!(e.ty, Type::Error)) {
                    self.diags.truncate(mark);
                    crate::find::truncate(found_mark);
                    self.cx.nested.borrow_mut().truncate(nested_mark);
                    let cached = CachedArg::Call(e.clone(), p.clone());
                    self.poly_args.insert(key, cached);
                    return (e, ArgType::Call(p), Some(a.clone()));
                }
                let t = ArgType::Standalone(self.arg_capture(&e));
                return (e, t, None);
            }
        }
        let e = self.value(a);
        let t = ArgType::Standalone(self.arg_capture(&e));
        (e, t, None)
    }

    pub(crate) fn shown_type(&self, e: &Expr) -> Type {
        let plain = matches!(
            e.kind,
            ExprKind::ArrayElement { .. }
                | ExprKind::New { .. }
                | ExprKind::Conditional { .. }
                | ExprKind::Switch { .. }
        );
        match self.syms().ecj || plain {
            true => e.ty.clone(),
            false => self.arg_capture(e),
        }
    }

    pub(crate) fn comparable(&self, s: &Type, t: &Type) -> bool {
        let captured = self.captured_wildcards(t);
        self.castable_from(s, captured.as_ref().unwrap_or(t)) != crate::generics::Conversion::No
    }

    pub(crate) fn castable_from(&self, s: &Type, t: &Type) -> crate::generics::Conversion {
        let captured = self.captured_wildcards(s);
        let found = self
            .types()
            .is_castable_conv(captured.as_ref().unwrap_or(s), t);
        match found {
            crate::generics::Conversion::Unchecked if self.ecj_array_from_interface(s, t) => {
                crate::generics::Conversion::Ok
            }
            crate::generics::Conversion::Ok
                if self.ecj_unsafe_from_variable(s, t) || self.ecj_unsafe_unrelated(s, t) =>
            {
                crate::generics::Conversion::Unchecked
            }
            _ => found,
        }
    }

    fn ecj_array_from_interface(&self, s: &Type, t: &Type) -> bool {
        match (s, t) {
            (Type::Array(s), Type::Array(t)) => self.ecj_array_from_interface(s, t),
            (Type::Class(c), Type::Array(_)) => {
                self.syms().ecj
                    && matches!(
                        self.model().class_name(c.class).as_str(),
                        "java/lang/Cloneable" | "java/io/Serializable"
                    )
            }
            _ => false,
        }
    }

    fn captured_wildcards(&self, t: &Type) -> Option<Type> {
        let wild = !self.syms().ecj && matches!(t, Type::Class(_)) && crate::types::has_wildcard(t);
        let types = self.types().mt.filter(|_| wild)?;
        Some(types.capture(t))
    }

    pub(crate) fn arg_capture(&self, e: &Expr) -> Type {
        if matches!(e.ty, Type::Class(_))
            && (self.cx.sources.options.ecj.active || !capture_identity(&e.ty))
        {
            self.mref_capture(e.pos, crate::mref::CAPTURE_ARG, &e.ty)
        } else {
            e.ty.clone()
        }
    }

    #[cold]
    pub(crate) fn joined_branches(
        &self,
        node: &SyntaxNode,
        pos: TextSize,
        branches: &[&Expr],
    ) -> Option<Type> {
        let mt = self.types().mt?;
        let ecj = self.syms().ecj;
        let failed = |b: &&Expr| matches!(b.ty, Type::Error | Type::Void);
        if branches.iter().any(failed) || !is_standalone(node) {
            return None;
        }
        let written: Vec<Type> = branches
            .iter()
            .map(|b| match &b.ty {
                Type::Primitive(p) => self.syms().boxed(*p),
                t => t.clone(),
            })
            .collect();
        let captured: Vec<Type> = branches
            .iter()
            .zip(&written)
            .map(|(b, t)| match element_value(b) {
                _ if ecj => mt.capture(t),
                true => t.clone(),
                false if b.ty.is_primitive() => t.clone(),
                false => self.arg_capture(b),
            })
            .collect();
        let widest = |i: &usize| {
            let mut others = captured.iter().enumerate().filter(|(j, _)| j != i);
            others.all(|(_, o)| self.captured_fits(o, &captured[*i]))
        };
        let (first, others) = captured.split_first()?;
        let joined = if others.iter().all(|t| mt.is_same_type(first, t)) {
            first.clone()
        } else if let Some(i) = (0..captured.len()).find(widest) {
            if captured[i] != written[i] {
                return Some(written[i].clone());
            }
            captured[i].clone()
        } else {
            let mut found = captured;
            found.retain(|t| !matches!(t, Type::Null));
            mt.lub(&found)
        };
        if !ecj {
            let key = (pos, crate::mref::CAPTURE_ARG, joined.clone());
            let mut captures = self.cx.mref_captures.borrow_mut();
            captures.insert(key, joined.clone());
        }
        Some(joined)
    }

    pub(crate) fn uncaptured_value(&self, e: &Expr) -> bool {
        matches!(e.kind, ExprKind::Conditional { .. } | ExprKind::Switch(_))
            && !self.syms().ecj
            && !capture_identity(&e.ty)
            && self.captured_as_is(e)
    }

    pub(crate) fn uncaptured_operand(&self, e: &Expr) -> bool {
        self.uncaptured_value(e)
            || !self.syms().ecj && matches!(e.kind, ExprKind::ArrayElement { .. })
    }

    #[cold]
    fn captured_as_is(&self, e: &Expr) -> bool {
        let key = (e.pos, crate::mref::CAPTURE_ARG, e.ty.clone());
        self.cx.mref_captures.borrow().get(&key) == Some(&e.ty)
    }

    pub(crate) fn castable_value(&self, e: &Expr, t: &Type) -> crate::generics::Conversion {
        match self.uncaptured_value(e) {
            true => self.types().is_castable_conv(&e.ty, t),
            false => self.castable_from(&e.ty, t),
        }
    }

    pub(crate) fn branch_capture(&self, e: &Expr) -> Option<Type> {
        let upper = self.captured_upper(e)?;
        let captures = self.cx.mref_captures.borrow();
        let key = (e.pos, crate::mref::CAPTURE_ARG, upper);
        captures.get(&key).cloned()
    }

    fn captured_upper(&self, e: &Expr) -> Option<Type> {
        let Type::Captured(_) = &e.ty else {
            return None;
        };
        let mt = self.types().mt?;
        Some(mt.cvar_upper_bound(&e.ty)).filter(|t| !capture_identity(t))
    }

    pub(crate) fn branch_arg(&self, node: &ast::Expr, e: &Expr, arg: ArgType<'c>) -> ArgType<'c> {
        let ArgType::Standalone(_) = &arg else {
            return arg;
        };
        let Some(upper) = self.captured_upper(e) else {
            return arg;
        };
        let mut outer = node.syntax().ancestors().skip(1).map(|n| n.kind());
        match outer.find(|k| matches!(k, ARG_LIST | LAMBDA_EXPR)) {
            Some(ARG_LIST) => {
                let captured = self.mref_capture(e.pos, crate::mref::CAPTURE_ARG, &upper);
                ArgType::Standalone(captured)
            }
            _ => arg,
        }
    }

    fn compressed_functional(&mut self, e: &MethodCheckError) -> bool {
        if !self.cx.sources.options.compact_diags && !self.syms().ecj {
            return false;
        }
        let MethodCheckError::ArgMismatch {
            infer_vars: None,
            detail,
            ..
        } = e
        else {
            return false;
        };
        let Some(pos) = detail.position() else {
            return false;
        };
        let frag = crate::lambda::render_detail(self, detail, 2);
        let at = Span::new(
            self.cx.file,
            merapi_span::TextRange::empty(merapi_span::TextSize::from(pos)),
        );
        let mut inner = detail;
        while let merapi_types::MethodCheckDetail::Functional {
            nested: Some(n), ..
        } = inner
        {
            inner = n;
        }
        let ecj = match inner {
            merapi_types::MethodCheckDetail::InconvertibleTypes { found, req }
            | merapi_types::MethodCheckDetail::PossibleLossOfPrecision { found, req } => format!(
                "Type mismatch: cannot convert from {} to {}",
                self.display(found),
                self.display(req)
            ),
            _ => frag.clone(),
        };
        self.error(messages::COMPRESSED_PROB, at, &[frag, ecj]);
        true
    }

    fn compressed_mismatch(
        &mut self,
        c: &Cand,
        e: &MethodCheckError,
        cargs: &CallArgs,
        at: Span,
    ) -> bool {
        if self.syms().ecj {
            return self.compressed_functional(e);
        }
        if !self.cx.sources.options.compact_diags {
            return false;
        }
        let MethodCheckError::ArgMismatch {
            infer_vars,
            detail,
            arg,
        } = e
        else {
            return false;
        };
        if infer_vars.is_some()
            && let merapi_types::MethodCheckDetail::Functional { message, .. } = detail
            && message.starts_with(crate::mref::UNRESOLVED_MARK)
        {
            return false;
        }
        let vars = infer_vars.as_deref().unwrap_or_default();
        if detail
            .direct_types()
            .iter()
            .any(|t| vars.iter().any(|v| crate::types::mentions_type(t, v)))
        {
            return false;
        }
        let params = self.member_params(c);
        if self.compressed_diamond(cargs, detail, &params, c.varargs) {
            return true;
        }
        let mut cause = detail;
        while let merapi_types::MethodCheckDetail::Functional {
            nested: Some(nested),
            ..
        } = cause
        {
            cause = nested;
        }
        let at = match (detail, detail.position(), arg) {
            _ if matches!(cause, merapi_types::MethodCheckDetail::Inference(_)) => at,
            (_, Some(pos), Some(i))
                if matches!(cause, merapi_types::MethodCheckDetail::Functional { .. })
                    && cargs
                        .poly
                        .get(*i)
                        .and_then(Option::as_ref)
                        .is_some_and(|node| {
                            matches!(strip(node), ast::Expr::ConditionalExpr(c)
                            if [c.then_expr(), c.else_expr()].into_iter().flatten().any(|b| {
                                let b = strip(&b);
                                matches!(b, ast::Expr::LambdaExpr(_))
                                    && u32::from(crate::attr::start(b.syntax())) == pos
                            }))
                        }) =>
            {
                at
            }
            (merapi_types::MethodCheckDetail::Functional { symbols: true, .. }, Some(pos), _)
                if cargs.poly.iter().flatten().any(|a| {
                    matches!(strip(a), ast::Expr::LambdaExpr(l)
                        if u32::from(crate::attr::start(l.syntax())) == pos)
                }) =>
            {
                at
            }
            (_, Some(pos), _) => Span::new(
                self.cx.file,
                merapi_span::TextRange::empty(merapi_span::TextSize::from(pos)),
            ),
            (_, None, Some(i)) => {
                let pos = match cargs.poly.get(*i) {
                    Some(Some(a)) => crate::attr::pref(a.syntax()),
                    _ => match cargs.exprs.get(*i) {
                        Some(a) => self.upcast_pos.get(&a.pos).copied().unwrap_or(a.pos),
                        None => return false,
                    },
                };
                Span::new(self.cx.file, merapi_span::TextRange::empty(pos))
            }
            _ => return false,
        };
        let shown = detail.shown_types();
        let text = self.numbered(&shown, || {
            let frag = crate::lambda::render_detail(self, detail, 2);
            format!("{frag}{}", self.where_clause(&shown))
        });
        self.error(messages::COMPRESSED_PROB, at, &[text.clone(), text]);
        true
    }

    fn finish_failed_call(&mut self, recover: Option<&Cand>, selected: bool, cargs: &CallArgs) {
        if self.speculative {
            return;
        }
        let ranges: Vec<merapi_span::TextRange> = cargs
            .poly
            .iter()
            .flatten()
            .map(|a| a.syntax().text_range())
            .collect();
        for r in &ranges {
            self.clear_pending_unchecked_refs(*r);
        }
        if let (Some(c), Some(mt)) = (recover, self.types().mt) {
            let formals = if selected {
                self.recovery_formals(c, cargs.types.len())
            } else {
                Self::inapplicable_formals(c, cargs.types.len())
            };
            for (i, (arg, formal)) in cargs.types.iter().zip(formals.iter()).enumerate() {
                if let Some(Some(node)) = cargs.poly.get(i)
                    && !selected
                    && self.recover_lambda_argument(node, formal)
                {
                    continue;
                }
                if let ArgType::Deferred(d) = arg {
                    let mut warn = merapi_types::Warner::new();
                    let mut cx = merapi_types::ArgCheck::recovery(mt, &mut warn);
                    let _ = d.check(&mut cx, formal, &mut merapi_types::PendingNodes::default());
                }
            }
        }
        for r in ranges {
            self.warn_pending_unchecked_refs(r);
        }
        if !selected {
            if recover.is_none() {
                for node in cargs.poly.iter().flatten() {
                    self.recover_lambda_argument(node, &Type::Error);
                }
            }
            self.javac_recover_calls(cargs);
        }
    }

    fn report_ambivalent_lambdas(
        &mut self,
        failing: &[(Cand, MethodCheckError)],
        cargs: &CallArgs<'c>,
    ) {
        let Some(mt) = self.types().mt.filter(|_| !self.syms().ecj) else {
            return;
        };
        for (i, node) in cargs.poly.iter().enumerate() {
            let Some(ast::Expr::LambdaExpr(l)) = node.as_ref().map(crate::lambda::strip_parens)
            else {
                continue;
            };
            let valued = |(c, e): &(Cand, MethodCheckError)| {
                matches!(e, MethodCheckError::ArgMismatch { .. })
                    && c.params.get(i).is_some_and(|p| {
                        let found = mt.find_descriptor_type(p);
                        found.is_ok_and(|d| !matches!(d.ret, Type::Void))
                    })
            };
            if failing.iter().any(valued)
                && let Some(body) = l.body_block()
                && self.ambivalent_lambda(&l)
            {
                let at = self.span_of(body.syntax());
                self.error(messages::LAMBDA_BODY_NEITHER_VALUE_NOR_VOID, at, &[]);
            }
        }
    }

    #[cold]
    #[allow(clippy::too_many_arguments)]
    fn recheck_repaired_call(
        &mut self,
        cand: &Cand,
        error: &MethodCheckError,
        site: &Type,
        cargs: &CallArgs<'c>,
        targs: Option<&[Type]>,
        name: &str,
        site_class: ClassId,
    ) {
        let (Some(mt), Some(m), Some(list)) = (self.types().mt, cand.method, &cargs.list) else {
            return;
        };
        let missing = cand.params.len().saturating_sub(cargs.types.len());
        if self.syms().ecj
            || self.speculative
            || !matches!(error, MethodCheckError::ArityMismatch { .. })
            || missing == 0
            || !cargs.has_poly()
        {
            return;
        }
        let mut exprs = cargs.exprs.clone();
        let mut types = cargs.types.clone();
        let mut poly = cargs.poly.clone();
        for _ in 0..missing {
            exprs.push(Expr::error(crate::attr::start(list.syntax())));
            types.push(ArgType::Standalone(Type::Error));
            poly.push(None);
        }
        let list = list.clone();
        let Err(e) = mt.check_method(site, m, &types, targs, Phase::Box, Target::None) else {
            return;
        };
        let text = self.check_error_message(&e);
        let functional = matches!(&e, MethodCheckError::ArgMismatch { detail, .. }
            if matches!(detail, merapi_types::MethodCheckDetail::Functional { .. }));
        let repaired = [
            "missing return value",
            "unexpected return value",
            "missing.ret.val",
            "unexpected.ret.val",
        ];
        if !functional || repaired.iter().any(|m| text.contains(m)) {
            return;
        }
        let at = self.span_at(crate::attr::start(list.syntax()), list.syntax());
        let repaired = CallArgs {
            exprs,
            types,
            poly,
            list: Some(list),
        };
        self.report_inferred_inapplicable(
            &[(cand.clone(), e)],
            &repaired,
            name,
            site_class,
            at,
            false,
            false,
            None,
            false,
        );
    }

    fn recovery_formals(&self, c: &Cand, n: usize) -> Vec<Type> {
        let tvars = self.method_tvars(c.method);
        let erased: Vec<Type> = tvars.iter().map(|v| self.types().erasure(v)).collect();
        let erase = |t: &Type| match self.types().mt {
            Some(mt) if !tvars.is_empty() => mt.subst(t, &tvars, &erased),
            _ => t.clone(),
        };
        let declared: Option<Vec<Type>> = c
            .infer
            .then(|| {
                c.method
                    .and_then(|m| self.model().method(m))
                    .map(|i| i.params.to_vec())
            })
            .flatten();
        let params = declared.as_deref().unwrap_or(&c.params);
        let k = params.len();
        let varargs = c.flags.contains(merapi_model::Flags::VARARGS);
        (0..n)
            .map(|i| match params.get(i) {
                Some(p) if i + 1 < k || !varargs || n == k => erase(p),
                _ => match params.last() {
                    Some(Type::Array(e)) if varargs => erase(e),
                    _ => Type::Error,
                },
            })
            .collect()
    }

    fn inapplicable_formals(c: &Cand, n: usize) -> Vec<Type> {
        (0..n)
            .map(|i| c.params.get(i).cloned().unwrap_or(Type::Error))
            .collect()
    }

    fn recovery_candidate(failing: &[(Cand, MethodCheckError)], n: usize) -> Option<&Cand> {
        let chosen = match failing {
            [(c, _)] => Some(c),
            _ => {
                let kept: Vec<&Cand> = failing
                    .iter()
                    .map(|(c, _)| c)
                    .filter(|c| {
                        let k = c.params.len();
                        n == k || (c.flags.contains(merapi_model::Flags::VARARGS) && n + 1 >= k)
                    })
                    .collect();
                match kept[..] {
                    [c] => Some(c),
                    _ => None,
                }
            }
        };
        chosen.filter(|c| !c.infer)
    }

    pub fn take_call_context(&mut self) -> CallContext {
        CallContext {
            expected: self.expected.take(),
            poly: std::mem::replace(&mut self.poly_mode, false),
            forced: self.forced.take(),
            plain: std::mem::take(&mut self.ecj_plain_call),
        }
    }

    pub fn arg_type_display(&self, a: &ArgType) -> String {
        match (a, self.types().mt) {
            (ArgType::Standalone(t), _) => self.display(t),
            (ArgType::Call(p), Some(mt)) if self.speculative => self.display(&p.return_type(mt)),
            (ArgType::Call(p), Some(mt)) => self.display(&p.recovery_return_type(mt)),
            (other, Some(mt)) => other.display(mt),
            (_, None) => String::new(),
        }
    }

    fn ecj_missing_bound_candidate(
        &mut self,
        cands: &[Cand],
        cargs: &CallArgs<'c>,
        targs: Option<&[Type]>,
        ctor: bool,
    ) -> Option<MethodId> {
        if !self.cx.sources.options.ecj.active || targs.is_some() {
            return None;
        }
        let mut arg_tys: Vec<Type> = Vec::new();
        for t in cargs.types.iter() {
            match t {
                ArgType::Standalone(t) => arg_tys.push(t.clone()),
                _ => return None,
            }
        }
        if arg_tys
            .iter()
            .any(|t| crate::enter::is_erroneous_type(self.model(), t))
        {
            return None;
        }
        for cand in cands.iter() {
            let Some(m) = cand.method else {
                continue;
            };
            let Some(info) = self.model().method(m) else {
                continue;
            };
            if info.type_params.is_empty() && *cand.params == arg_tys {
                return None;
            }
        }
        let mt = self.types().mt?;
        for cand in cands.iter() {
            let Some(m) = cand.method else {
                continue;
            };
            let Some(info) = self.model().method(m).cloned() else {
                continue;
            };
            if info.type_params.is_empty() {
                continue;
            }
            let formals: &[Type] = cand.unerased_params.as_deref().unwrap_or(&cand.params);
            let mut occurs = std::collections::HashSet::new();
            for p in formals.iter() {
                self.ecj_decl_scan_vars(p, &info.type_params, &mut occurs);
            }
            if occurs.is_empty() {
                continue;
            }
            if self
                .ecj_decl_missing_info(cand, arg_tys.len(), ctor, false, false, false, false, false)
                .is_none()
            {
                continue;
            }
            if mt
                .infer_type_args(&info.type_params, formals, &info.ret, &arg_tys, None)
                .is_some()
            {
                return Some(m);
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn resolve_inferred(
        &mut self,
        site_ty: &Type,
        cands: &[Cand],
        cargs: &mut CallArgs<'c>,
        targs: Option<&[Type]>,
        ctx: CallContext,
        diamond: Option<ClassId>,
        name: &str,
        site_class: ClassId,
        at: Span,
        call_at: Span,
    ) -> Outcome {
        let mark = self.diags.len();
        let hidden = self.hidden_candidates.take();
        let mut out = self.resolve_inferred_inner(
            hidden.as_deref(),
            site_ty,
            cands,
            cargs,
            targs,
            ctx,
            diamond,
            name,
            site_class,
            at,
            call_at,
        );
        if let Outcome::Selected(c, _) = &mut out
            && c.flags.contains(merapi_model::Flags::ABSTRACT)
            && !c.thrown.is_empty()
            && !(c.unchecked_infer && self.cx.sources.options.ecj.active)
            && let Some(base) = cands.iter().find(|b| b.method == c.method)
        {
            c.thrown = self.inherited_thrown(base, &c.thrown);
        }
        if cfg!(debug_assertions) && matches!(out, Outcome::Failed) {
            self.assert_failure_reported(mark, site_ty, cands, cargs, targs, name);
        }
        if matches!(out, Outcome::Failed) {
            self.argument_errors_last(cargs.list.as_ref(), mark);
        }
        out
    }

    pub(crate) fn inherited_thrown(&self, base: &Cand, inferred: &[Type]) -> Box<[Type]> {
        let Some(info) = base.method.and_then(|m| self.model().method(m)) else {
            return inferred.into();
        };
        base.thrown
            .iter()
            .map(|t| match info.throws.iter().position(|d| d == t) {
                Some(i) => inferred.get(i).cloned(),
                None if crate::generics::mentions(t, &info.type_params) => None,
                None => Some(t.clone()),
            })
            .collect::<Option<_>>()
            .unwrap_or_else(|| inferred.into())
    }

    #[cold]
    pub(crate) fn with_hidden_errors(
        &self,
        failing: Vec<(Cand, MethodCheckError)>,
        hidden: &crate::resolve::HiddenCands,
        site: &Type,
        cargs: &CallArgs<'c>,
        targs: Option<&[Type]>,
    ) -> Vec<(Cand, MethodCheckError)> {
        let Some(mt) = self.types().mt else {
            return failing;
        };
        let mut out = Vec::new();
        let mut basic = Vec::new();
        for c in &hidden.cands {
            if !c.inaccessible {
                out.extend(failing.iter().find(|(f, _)| f.method == c.method).cloned());
                continue;
            }
            let Some(m) = c.method else {
                continue;
            };
            let mut error = None;
            for phase in Phase::ALL {
                if phase.varargs() && !c.varargs {
                    continue;
                }
                match mt.check_method(site, m, &cargs.types, targs, phase, Target::None) {
                    Ok(_) => {
                        let mut c = c.clone();
                        c.bad_type_args = Some(self.access_error_reason(&c));
                        let applicable = MethodCheckError::ArityMismatch {
                            infer_vars: Some(Vec::new()),
                        };
                        if phase == Phase::Basic {
                            basic.push(c.method);
                        }
                        error = Some((c, applicable));
                        break;
                    }
                    Err(e) => error = Some((c.clone(), e)),
                }
            }
            out.extend(error);
        }
        if out.len() <= failing.len() {
            return failing;
        }
        let cands: Vec<Cand> = out.iter().map(|(c, _)| c.clone()).collect();
        let all: Vec<usize> = (0..cands.len()).collect();
        let mut order = crate::resolve::scope_order(&cands, &all);
        if let [first, next, ..] = order.as_mut_slice()
            && basic.contains(&cands[*first].method)
            && !basic.contains(&cands[*next].method)
        {
            std::mem::swap(first, next);
        }
        order.into_iter().rev().map(|i| out[i].clone()).collect()
    }

    fn assert_failure_reported(
        &self,
        mark: usize,
        site: &Type,
        cands: &[Cand],
        cargs: &CallArgs<'c>,
        targs: Option<&[Type]>,
        name: &str,
    ) {
        let error = |d: &merapi_diag::Diagnostic| d.severity == merapi_diag::Severity::Error;
        let erroneous = |t: &Type| crate::enter::is_erroneous_type(self.model(), t);
        let known = self.speculative
            || self.constant_only
            || self.suppress_ctor_errors
            || cargs.has_error()
            || cargs.has_erroneous_type()
            || erroneous(site)
            || targs.is_some_and(|ts| ts.iter().any(erroneous))
            || cands
                .iter()
                .any(|c| erroneous(&c.ret) || c.params.iter().any(erroneous))
            || self
                .diags
                .get(mark..)
                .is_some_and(|new| new.iter().any(error));
        assert!(known, "the call of `{name}` failed without a diagnostic");
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn resolve_inferred_inner(
        &mut self,
        hidden: Option<&crate::resolve::HiddenCands>,
        site_ty: &Type,
        cands: &[Cand],
        cargs: &mut CallArgs<'c>,
        targs: Option<&[Type]>,
        ctx: CallContext,
        diamond: Option<ClassId>,
        name: &str,
        site_class: ClassId,
        at: Span,
        call_at: Span,
    ) -> Outcome {
        let ecj_decl_name = self.ecj_decl_name.take();
        let diamond_at = if diamond.is_some() {
            self.diamond_at.take()
        } else {
            None
        };
        let Some(mt) = self.types().mt else {
            return Outcome::Failed;
        };
        let CallContext {
            expected,
            poly,
            forced,
            plain,
        } = ctx;
        let expected_missing = self.cx.sources.options.ecj.active
            && expected.as_ref().is_some_and(|t| {
                crate::enter::is_erroneous_type(self.model(), t)
                    || crate::enter::mentions_unresolved_class(self.model(), t)
                    || self.may_be_bad_class(t)
            });
        let key = u32::from(call_at.range.start());
        let forced = match forced {
            None if !poly => self
                .nested_insts
                .get(&key)
                .filter(|i| {
                    i.logged_target
                        .as_ref()
                        .is_none_or(|t| targets_agree(t.as_ref(), expected.as_ref()))
                })
                .cloned()
                .map(Box::new),
            f => f,
        };
        if let Some(i) = forced
            && let Some(m) = i.method
            && let Some(base) = cands.iter().find(|c| c.method == Some(m))
        {
            let phase = phase_number(i.phase);
            if let Some((from, to)) = &i.captured_ret {
                self.cx.mref_captures.borrow_mut().insert(
                    (
                        call_at.range.start(),
                        crate::mref::CAPTURE_ARG,
                        from.clone(),
                    ),
                    to.clone(),
                );
            }
            let ecj_polys = self.ecj_poly_state(base, cargs);
            let mut cand = cand_from_method_type(base, &i.method_type, i.unchecked);
            cand.propagated = i.propagated && !self.cx.sources.options.ecj.active;
            if self.cx.sources.options.javac < SOLVES_OUTER_CONTEXTS_SINCE {
                cand.unsolved_params = i.unsolved_params;
            }
            self.reattribute_poly(
                &cand,
                phase,
                cargs,
                &i.poly_args,
                i.nested(),
                expected_missing,
            );
            if self.explicit_lambda_failed(
                base, phase, cargs, diamond, name, site_class, call_at, diamond_at,
            ) {
                return Outcome::Failed;
            }
            if let Some(state) = ecj_polys
                && self.ecj_failed_inference(
                    base,
                    cargs,
                    state,
                    name,
                    None,
                    plain.then_some((site_ty, i.phase)),
                )
            {
                return Outcome::Failed;
            }
            if !poly && let Some(log) = self.resolved.as_mut() {
                let mut i = *i;
                i.logged_target = Some(expected);
                log.push((key, i));
            }
            return Outcome::Selected(cand, phase);
        }
        let checked = !self.syms().ecj && self.cx.sources.options.javac >= 25;
        if cargs.has_error() && !checked || self.syms().ecj && cargs.has_erroneous_type() {
            self.finish_failed_call(None, false, cargs);
            return Outcome::Failed;
        }
        let captured_site;
        let site: &Type = if capture_changes(site_ty) {
            captured_site = mt.capture(site_ty);
            &captured_site
        } else {
            site_ty
        };
        let diamond_outer = match site_ty {
            Type::Class(c) if diamond.is_some() => c.outer.clone(),
            _ => None,
        };
        if !self.cx.sources.options.ecj.active
            && !poly
            && targs.is_none()
            && cargs
                .types
                .iter()
                .all(|t| matches!(t, ArgType::Standalone(_)))
        {
            let nargs = cargs.types.len();
            let fast_index = if cands.len() == 1 {
                cands[0].method.is_some().then_some(0)
            } else {
                let mut found = None;
                let mut multiple_viable = false;
                for (i, c) in cands.iter().enumerate() {
                    if c.method.is_none() || c.bad_type_args.is_some() {
                        continue;
                    }
                    let n = c.params.len();
                    let viable = n == nargs || (c.varargs && n > 0 && nargs + 1 >= n);
                    if viable {
                        if found.is_some() {
                            multiple_viable = true;
                            break;
                        }
                        found = Some(i);
                    }
                }
                if multiple_viable { None } else { found }
            };
            let fast_cand = fast_index.and_then(|i| cands.get(i));
            if let Some(base) = fast_cand
                && let Some(m) = base.method
            {
                let fast_target = if diamond.is_some() {
                    expected.is_none().then_some(Target::None)
                } else if base.infer {
                    let info = self.model().method(m);
                    let mentions = info.is_some_and(|info| self.mentions_method_tvar(&info.ret));
                    let top_level = info.is_some_and(|info| {
                        matches!(&info.ret, Type::TypeVar(v) if matches!(
                            self.model().type_var_info(*v).map(|i| i.owner),
                            Some(merapi_model::TypeVarOwner::Method(_))
                        ))
                    });
                    if !mentions || (expected.is_none() && !top_level) {
                        Some(match &expected {
                            Some(t) => Target::Assign(t),
                            None => Target::None,
                        })
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(target) = fast_target {
                    for phase in Phase::ALL {
                        if phase.varargs() && !base.varargs {
                            continue;
                        }
                        let checked = match diamond {
                            Some(c) => mt.check_diamond(
                                c,
                                diamond_outer.as_ref(),
                                m,
                                &cargs.types,
                                phase,
                                target,
                            ),
                            None => mt.check_method(site, m, &cargs.types, targs, phase, target),
                        };
                        let inst = match checked {
                            Ok(inst) => inst,
                            Err(_) => continue,
                        };
                        let phase_num = phase_number(phase);
                        match inst {
                            Instantiation::Done(i) => {
                                if self.resolved.is_some() {
                                    let cand =
                                        cand_from_method_type(base, &i.method_type, i.unchecked);
                                    self.reattribute_poly(
                                        &cand,
                                        phase_num,
                                        cargs,
                                        &i.poly_args,
                                        i.nested(),
                                        expected_missing,
                                    );
                                    if self.explicit_lambda_failed(
                                        base, phase_num, cargs, diamond, name, site_class, call_at,
                                        diamond_at,
                                    ) {
                                        return Outcome::Failed;
                                    }
                                    if let Some(log) = self.resolved.as_mut() {
                                        let mut i = *i;
                                        i.logged_target = Some(expected.clone());
                                        log.push((key, i));
                                    }
                                    return Outcome::Selected(cand, phase_num);
                                }
                                let Instantiated {
                                    method_type,
                                    unchecked,
                                    poly_args,
                                    nested,
                                    ..
                                } = *i;
                                let cand =
                                    cand_from_owned_method_type(base, method_type, unchecked);
                                self.reattribute_poly(
                                    &cand,
                                    phase_num,
                                    cargs,
                                    &poly_args,
                                    nested.as_deref().unwrap_or(&[]),
                                    expected_missing,
                                );
                                if self.explicit_lambda_failed(
                                    base, phase_num, cargs, diamond, name, site_class, call_at,
                                    diamond_at,
                                ) {
                                    return Outcome::Failed;
                                }
                                return Outcome::Selected(cand, phase_num);
                            }
                            Instantiation::Partial(p) => {
                                let ret = p.return_type(mt);
                                p.set_key(key);
                                self.last_partial = Some(Rc::clone(&p));
                                return Outcome::Partial(ret);
                            }
                        }
                    }
                }
            }
        }
        let mut ids_storage = Vec::new();
        let mut ids_inline = [MethodId {
            class: ClassId::from_index(0),
            index: 0,
        }; 8];
        let mut ids_len = 0usize;
        let mut all_viable = true;
        let nargs = cargs.types.len();
        for c in cands {
            let Some(m) = c.method else {
                continue;
            };
            if ids_len < ids_inline.len() {
                ids_inline[ids_len] = m;
                ids_len += 1;
            } else {
                if ids_storage.is_empty() {
                    ids_storage.extend_from_slice(&ids_inline);
                }
                ids_storage.push(m);
            }
            let n = c.params.len();
            if !(n == nargs || (c.varargs && n > 0 && nargs + 1 >= n)) {
                all_viable = false;
            }
        }
        let ids: &[MethodId] = if ids_storage.is_empty() {
            &ids_inline[..ids_len]
        } else {
            &ids_storage
        };
        let resolve_ids = |viable: &[MethodId]| match diamond {
            Some(c) => mt.resolve_diamond(c, diamond_outer.as_ref(), viable, &cargs.types),
            None => mt.resolve_viable_method(site, ids, viable, &cargs.types, targs),
        };
        let mut res = if all_viable {
            resolve_ids(ids)
        } else {
            let mut viable_storage = Vec::new();
            let mut viable_inline = [MethodId {
                class: ClassId::from_index(0),
                index: 0,
            }; 8];
            let mut viable_len = 0usize;
            for c in cands {
                let Some(m) = c.method else {
                    continue;
                };
                let n = c.params.len();
                if !(n == nargs || (c.varargs && n > 0 && nargs + 1 >= n)) {
                    continue;
                }
                if viable_len < viable_inline.len() {
                    viable_inline[viable_len] = m;
                    viable_len += 1;
                } else {
                    if viable_storage.is_empty() {
                        viable_storage.extend_from_slice(&viable_inline);
                    }
                    viable_storage.push(m);
                }
            }
            let viable_ids: &[MethodId] = if viable_storage.is_empty() {
                &viable_inline[..viable_len]
            } else {
                &viable_storage
            };
            let attempt = resolve_ids(viable_ids);
            if matches!(
                attempt.selection,
                Selection::Found(_) | Selection::Ambiguous(_)
            ) {
                attempt
            } else {
                resolve_ids(ids)
            }
        };
        if diamond.is_none()
            && let Some(missing) =
                self.ecj_missing_bound_candidate(cands, cargs, targs, name == "<init>")
        {
            match &res.selection {
                Selection::Found(m) if *m != missing => res.selection = Selection::Found(missing),
                Selection::Ambiguous(_) => res.selection = Selection::Found(missing),
                _ => {}
            }
        }
        let cand_of = |m| cands.iter().find(|c| c.method == Some(m)).cloned();
        if self.syms().ecj
            && let Selection::Ambiguous(v) = &res.selection
        {
            let found: Vec<Cand> = v.iter().filter_map(|&m| cand_of(m)).collect();
            let missing = |c: &Cand| c.params.iter().any(|p| matches!(p, Type::Error));
            let exact = found.iter().find(|c| {
                c.params.len() == cargs.types.len()
                    && c.params.iter().zip(&cargs.types).all(|(p, t)| {
                        !matches!(p, Type::Error)
                            && matches!(t, ArgType::Standalone(t) if self.types().is_same_type(p, t))
                    })
            });
            if found.iter().any(missing) {
                if let Some(m) = exact.and_then(|c| c.method) {
                    res.selection = Selection::Found(m);
                } else {
                    let closest = cands
                        .iter()
                        .find(|c| missing(c) && found.iter().any(|f| f.method == c.method));
                    if !cargs.has_erroneous_type()
                        && let Some(c) = closest
                    {
                        let ctor = diamond.is_some() || name == "<init>";
                        self.ecj_missing_parameter(c, cargs, name, ctor, at, ecj_decl_name);
                    }
                    self.finish_failed_call(None, false, cargs);
                    return Outcome::Failed;
                }
            }
        }
        match res.selection {
            Selection::Found(m) => {
                let Some(base) = cands.iter().find(|c| c.method == Some(m)) else {
                    self.finish_failed_call(None, false, cargs);
                    return Outcome::Failed;
                };
                if diamond.is_none() && self.ecj_failed_lambda_result(base, cargs, name, at) {
                    return Outcome::Failed;
                }
                let target = if poly {
                    Target::AnyPoly
                } else {
                    match &expected {
                        Some(t) => Target::Assign(t),
                        None => Target::None,
                    }
                };
                let inst = match diamond {
                    Some(c) => mt.check_diamond(
                        c,
                        diamond_outer.as_ref(),
                        m,
                        &cargs.types,
                        res.phase,
                        target,
                    ),
                    None => mt.check_method(site, m, &cargs.types, targs, res.phase, target),
                };
                match inst {
                    Ok(Instantiation::Done(i)) => {
                        let phase = phase_number(res.phase);
                        let ecj_polys = self.ecj_poly_state(base, cargs);
                        let cand = if !poly && self.resolved.is_some() {
                            let cand = cand_from_method_type(base, &i.method_type, i.unchecked);
                            self.reattribute_poly(
                                &cand,
                                phase,
                                cargs,
                                &i.poly_args,
                                i.nested(),
                                expected_missing,
                            );
                            if self.explicit_lambda_failed(
                                base, phase, cargs, diamond, name, site_class, call_at, diamond_at,
                            ) {
                                return Outcome::Failed;
                            }
                            if let Some(log) = self.resolved.as_mut() {
                                let mut i = *i;
                                i.logged_target = Some(expected.clone());
                                log.push((key, i));
                            }
                            cand
                        } else {
                            let Instantiated {
                                method_type,
                                unchecked,
                                poly_args,
                                nested,
                                ..
                            } = *i;
                            let cand = cand_from_owned_method_type(base, method_type, unchecked);
                            self.reattribute_poly(
                                &cand,
                                phase,
                                cargs,
                                &poly_args,
                                nested.as_deref().unwrap_or(&[]),
                                expected_missing,
                            );
                            if self.explicit_lambda_failed(
                                base, phase, cargs, diamond, name, site_class, call_at, diamond_at,
                            ) {
                                return Outcome::Failed;
                            }
                            cand
                        };
                        if let Some(state) = ecj_polys
                            && self.ecj_failed_inference(
                                base,
                                cargs,
                                state,
                                name,
                                expected.as_ref(),
                                plain.then_some((site, res.phase)),
                            )
                        {
                            return Outcome::Failed;
                        }
                        Outcome::Selected(cand, phase)
                    }
                    Ok(Instantiation::Partial(p)) => {
                        let ret = p.return_type(mt);
                        p.set_key(key);
                        self.last_partial = Some(Rc::clone(&p));
                        Outcome::Partial(ret)
                    }
                    Err(e) => {
                        let phase = phase_number(res.phase);
                        if self.ecj_infers_from_lambdas(base)
                            && diamond.is_none()
                            && matches!(e, MethodCheckError::Inference(_))
                            && let Some(target) = &expected
                            && let Some(call) =
                                cargs.list.as_ref().and_then(|l| l.syntax().parent())
                            && match self.ecj_inferred_type(
                                &call,
                                site,
                                m,
                                &cargs.types,
                                targs,
                                res.phase,
                            ) {
                                Some(found) => self.ecj_found_mismatch(&call, &found, target),
                                None => self.ecj_provisional_mismatch(&call, target),
                            }
                        {
                            self.finish_failed_call(Some(base), true, cargs);
                            return Outcome::Failed;
                        }
                        self.report_selected_error(
                            base,
                            e,
                            phase,
                            cargs,
                            diamond,
                            name,
                            site_class,
                            call_at,
                            diamond_at,
                            ecj_decl_name,
                            expected_missing,
                            false,
                        );
                        Outcome::Failed
                    }
                }
            }
            Selection::Inapplicable(list) => {
                let mref_fails =
                    !cargs.has_error() && !self.syms().ecj && self.javac_mref_arg_fails(cargs);
                if mref_fails && !self.speculative {
                    let single = match list.as_slice() {
                        [m] => self.model().method(*m).filter(|i| i.type_params.is_empty()),
                        _ => None,
                    };
                    self.recover_formals = single.map(|i| i.params.to_vec());
                    self.javac_recover_poly_args(cargs);
                    self.recover_formals = None;
                }
                if cargs.has_error() || mref_fails {
                    self.finish_failed_call(None, false, cargs);
                    return Outcome::Failed;
                }
                let mut failing: Vec<(Cand, MethodCheckError)> = list
                    .iter()
                    .filter_map(|m| {
                        let err = res.candidates.iter().rev().find_map(|c| {
                            if c.method != *m || self.syms().ecj && c.phase != res.phase {
                                return None;
                            }
                            match &c.outcome {
                                CandidateOutcome::Inapplicable(e) => Some(e.clone()),
                                CandidateOutcome::Applicable(_) => None,
                            }
                        })?;
                        Some((cand_of(*m)?, err))
                    })
                    .collect();
                self.report_ambivalent_lambdas(&failing, cargs);
                if let Some(hidden) = hidden {
                    failing = self.with_hidden_errors(failing, hidden, site, cargs, targs);
                }
                if self.suppress_ctor_errors && cargs.has_poly() && !failing.is_empty() {
                    let phase = phase_number(res.phase);
                    let cands: Vec<&Cand> = failing.iter().map(|(c, _)| c).collect();
                    self.report_hidden_ctor_arg_errors(&cands, phase, cargs, false);
                }
                if self.syms().ecj
                    && !self.suppress_ctor_errors
                    && !failing.is_empty()
                    && cargs.poly.iter().any(Option::is_some)
                {
                    let refs: Vec<&Cand> = failing.iter().map(|(c, _)| c).collect();
                    let arg_tys: Vec<Type> = cargs.exprs.iter().map(|a| a.ty.clone()).collect();
                    let ctor = diamond.is_some() || name == "<init>";
                    let closest = if ctor {
                        cands
                            .iter()
                            .find(|c| refs.iter().any(|r| r.method == c.method))
                            .unwrap_or(refs[0])
                            .clone()
                    } else {
                        refs[Self::ecj_best_guess(&refs, &arg_tys)].clone()
                    };
                    if closest.params.iter().any(|p| matches!(p, Type::Error)) {
                        self.ecj_missing_parameter(&closest, cargs, name, ctor, at, ecj_decl_name);
                        self.ecj_resolve_functional_args(&closest, cargs);
                        self.finish_failed_call(None, false, cargs);
                        return Outcome::Failed;
                    }
                    let mark = self.diags.len();
                    let resolved = self.ecj_resolve_functional_args(&closest, cargs);
                    let secondary = self.diags.split_off(mark);
                    let shown = closest
                        .unerased_params
                        .as_deref()
                        .unwrap_or(&closest.params);
                    let phase = if closest.varargs { 3 } else { 1 };
                    for (i, done) in resolved.into_iter().enumerate() {
                        if done && let Some(formal) = Self::arg_formal(shown, phase, i) {
                            cargs.poly[i] = None;
                            cargs.exprs[i].ty = formal;
                        }
                    }
                    self.report_inferred_inapplicable(
                        &failing,
                        cargs,
                        name,
                        site_class,
                        at,
                        ctor,
                        diamond.is_some(),
                        ecj_decl_name,
                        true,
                    );
                    self.diags.extend(secondary);
                    self.finish_failed_call(None, false, cargs);
                    return Outcome::Failed;
                }
                self.report_inferred_inapplicable(
                    &failing,
                    cargs,
                    name,
                    site_class,
                    at,
                    diamond.is_some() || name == "<init>",
                    diamond.is_some(),
                    ecj_decl_name,
                    true,
                );
                let mut recover = Self::recovery_candidate(&failing, cargs.types.len()).cloned();
                if let ([(cand, MethodCheckError::ArityMismatch { .. })], None, false) =
                    (failing.as_slice(), &recover, self.syms().ecj)
                {
                    let mut cand = cand.clone();
                    cand.params = self.recovery_formals(&cand, cargs.types.len()).into();
                    recover = Some(cand);
                }
                self.finish_failed_call(recover.as_ref(), false, cargs);
                if let [(cand, error)] = failing.as_slice()
                    && diamond.is_none()
                    && name != "<init>"
                {
                    self.recheck_repaired_call(cand, error, site, cargs, targs, name, site_class);
                }
                Outcome::Failed
            }
            Selection::Ambiguous(_) if cargs.has_error() => {
                self.finish_failed_call(None, false, cargs);
                Outcome::Failed
            }
            Selection::Ambiguous(v) => {
                let mut list: Vec<Cand> = v.iter().filter_map(|&m| cand_of(m)).collect();
                if self.cx.sources.options.ecj.active {
                    for c in &mut list {
                        if let Some(m) = c.method
                            && let Ok(Instantiation::Done(i)) = mt.check_method(
                                site,
                                m,
                                &cargs.types,
                                targs,
                                res.phase,
                                Target::None,
                            )
                        {
                            c.params = i.method_type.params.iter().cloned().collect();
                            c.ret = i.method_type.ret.clone();
                            c.thrown = i.method_type.throws.clone();
                        }
                    }
                    list.sort_by_key(|c| {
                        cands
                            .iter()
                            .position(|x| x.method == c.method)
                            .unwrap_or(usize::MAX)
                    });
                }
                if let (Some(a), Some(b)) = (list.first(), list.get(1)) {
                    let first = self.report_ambiguous_call(
                        site,
                        site_class,
                        [a, b],
                        &cargs.types,
                        targs,
                        name,
                        at,
                    );
                    if !self.syms().ecj
                        && diamond.is_none()
                        && let Some(m) = first
                        && let Some(base) = cand_of(m)
                    {
                        let target = if poly {
                            Target::AnyPoly
                        } else {
                            match &expected {
                                Some(t) => Target::Assign(t),
                                None => Target::None,
                            }
                        };
                        let checked =
                            mt.check_method(site, m, &cargs.types, targs, res.phase, target);
                        match checked {
                            Ok(Instantiation::Done(i)) => {
                                let phase = phase_number(res.phase);
                                let Instantiated {
                                    method_type,
                                    unchecked,
                                    poly_args,
                                    nested,
                                    ..
                                } = *i;
                                let cand =
                                    cand_from_owned_method_type(&base, method_type, unchecked);
                                self.reattribute_poly(
                                    &cand,
                                    phase,
                                    cargs,
                                    &poly_args,
                                    nested.as_deref().unwrap_or(&[]),
                                    false,
                                );
                                return Outcome::Selected(cand, phase);
                            }
                            Ok(Instantiation::Partial(_)) => {
                                self.finish_failed_call(Some(&base), true, cargs);
                                self.javac_recover_mrefs(cargs);
                                return Outcome::Failed;
                            }
                            Err(e) => {
                                self.report_selected_error(
                                    &base,
                                    e,
                                    phase_number(res.phase),
                                    cargs,
                                    diamond,
                                    name,
                                    site_class,
                                    call_at,
                                    diamond_at,
                                    ecj_decl_name,
                                    false,
                                    base.infer,
                                );
                                return Outcome::Failed;
                            }
                        }
                    }
                }
                self.finish_failed_call(None, false, cargs);
                Outcome::Failed
            }
            Selection::NotFound => {
                self.finish_failed_call(None, false, cargs);
                Outcome::Failed
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn report_selected_error(
        &mut self,
        base: &Cand,
        e: MethodCheckError,
        phase: u8,
        cargs: &CallArgs<'c>,
        diamond: Option<ClassId>,
        name: &str,
        site_class: ClassId,
        call_at: Span,
        diamond_at: Option<Span>,
        ecj_decl_name: Option<Span>,
        expected_missing: bool,
        inferred: bool,
    ) {
        if self.suppress_ctor_errors && cargs.has_poly() {
            self.report_hidden_ctor_arg_errors(&[base], phase, cargs, expected_missing);
        }
        if self.syms().ecj && !base.infer && !self.suppress_ctor_errors {
            let mark = self.diags.len();
            self.ecj_resolve_functional_args(base, cargs);
            if self.has_errors_since(mark) {
                self.finish_failed_call(None, true, cargs);
                return;
            }
        }
        if self.ecj_infers_from_lambdas(base) && self.ecj_lambda_return_mismatch(&e, cargs) {
            self.finish_failed_call(Some(base), true, cargs);
            return;
        }
        if self.syms().ecj && self.ecj_failed_lambda_target(base, &e, cargs, name) {
            self.finish_failed_call(Some(base), true, cargs);
            return;
        }
        if self.compressed_functional(&e) {
            self.finish_failed_call(Some(base), true, cargs);
            return;
        }
        let nested_vars = if !self.syms().ecj && diamond.is_none() {
            match &e {
                MethodCheckError::ArgMismatch {
                    infer_vars: Some(vars),
                    ..
                }
                | MethodCheckError::VarargsMismatch {
                    infer_vars: Some(vars),
                    ..
                } => {
                    let tvars = self.method_tvars(base.method);
                    (!vars.iter().all(|v| tvars.contains(v))).then(|| vars.clone())
                }
                MethodCheckError::Inference(e2) => {
                    let var = match e2 {
                        merapi_types::InferenceError::IncompatibleEqBounds { var, .. }
                        | merapi_types::InferenceError::IncompatibleUpperBounds { var, .. }
                        | merapi_types::InferenceError::IncompatibleBounds { var, .. }
                        | merapi_types::InferenceError::NoUniqueMaximalInstance { var, .. }
                        | merapi_types::InferenceError::NoUniqueMinimalInstance { var, .. } => {
                            Some(var.clone())
                        }
                        _ => None,
                    };
                    var.and_then(|var| {
                        let tvars = self.method_tvars(base.method);
                        (!tvars.contains(&var)).then(|| vec![var])
                    })
                }
                _ => None,
            }
        } else {
            None
        };
        if nested_vars.is_none()
            && !inferred
            && match e {
                MethodCheckError::ArgMismatch { ref infer_vars, .. } => {
                    (self.syms().ecj || infer_vars.is_none())
                        && !self.cx.sources.options.compact_diags
                }
                MethodCheckError::VarargsMismatch {
                    infer_vars: None, ..
                } => !self.syms().ecj,
                _ => false,
            }
        {
            self.report_inferred_inapplicable(
                &[(base.clone(), e)],
                cargs,
                name,
                site_class,
                call_at,
                diamond.is_some() || name == "<init>",
                diamond.is_some(),
                ecj_decl_name,
                false,
            );
            self.finish_failed_call(Some(base), true, cargs);
            return;
        }
        if let Some(c) = diamond
            && self.syms().ecj
        {
            let shown = format!("{}<>", self.types().simple_name(c));
            let at = self.ecj_allocation_span(call_at);
            self.error(messages::CANT_APPLY_DIAMOND, at, &[shown]);
            self.finish_failed_call(Some(base), true, cargs);
            return;
        }
        let tvars = match nested_vars {
            Some(vars) => vars,
            None => self.method_tvars(base.method),
        };
        let checked = true;
        let msg = self.numbered(&tvars, || {
            let reason = self.check_error_message_diamond(cargs, &e);
            let reason = match diamond {
                Some(c) => format!(
                    "cannot infer type arguments for {}<>\n    reason: {}",
                    self.types().class_symbol(c),
                    crate::lambda::indent(&reason, 2)
                ),
                None => reason,
            };
            format!("{reason}{}", self.shown_where_clause(&tvars))
        });
        let at = diamond_at.unwrap_or(call_at);
        let call = cargs.list.as_ref().and_then(|l| l.syntax().parent());
        let msg = match call.filter(|_| checked) {
            Some(call) if !self.syms().ecj => {
                let msg = self.in_context(&call, &msg.replace("\n  ", "\n"));
                msg.replace('\n', "\n  ")
            }
            _ => msg,
        };
        self.error(messages::PROB_FOUND_REQ, at, &[msg]);
        self.finish_failed_call(Some(base), true, cargs);
    }

    #[allow(clippy::too_many_arguments)]
    fn explicit_lambda_failed(
        &mut self,
        base: &Cand,
        phase: u8,
        cargs: &CallArgs<'c>,
        diamond: Option<ClassId>,
        name: &str,
        site_class: ClassId,
        call_at: Span,
        diamond_at: Option<Span>,
    ) -> bool {
        let Some((l, found, req, arg)) = self.explicit_mismatch.take() else {
            return false;
        };
        let detail = Self::explicit_mismatch_detail(l.syntax(), found, req);
        let tvars = self.method_tvars(base.method);
        let generic = base.infer || diamond.is_some();
        let infer_vars = generic.then_some(tvars);
        let e = match phase {
            3 => MethodCheckError::VarargsMismatch { infer_vars, detail },
            _ => MethodCheckError::ArgMismatch {
                infer_vars,
                detail,
                arg: Some(arg),
            },
        };
        if generic {
            self.report_selected_error(
                base, e, phase, cargs, diamond, name, site_class, call_at, diamond_at, None, false,
                true,
            );
        } else {
            self.report_inferred_inapplicable(
                &[(base.clone(), e)],
                cargs,
                name,
                site_class,
                call_at,
                name == "<init>",
                false,
                None,
                false,
            );
            self.finish_failed_call(Some(base), true, cargs);
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn reattribute_poly(
        &mut self,
        cand: &Cand,
        phase: u8,
        cargs: &mut CallArgs,
        polys: &[Option<merapi_types::PolyInstantiation>],
        nested: &[(u32, merapi_types::Instantiated)],
        expected_missing: bool,
    ) {
        if cargs.poly.is_empty() {
            return;
        }
        let mut installed = Vec::new();
        let generic = self.syms().ecj && !nested.is_empty() && self.ecj_generic_method(cand.method);
        for (k, i) in nested {
            if let std::collections::hash_map::Entry::Vacant(v) = self.nested_insts.entry(*k) {
                v.insert(i.clone());
                installed.push(*k);
                if generic {
                    self.casting().generic_nested.insert(*k);
                }
            }
        }
        self.reattribute_args(cand, phase, cargs, polys, expected_missing);
        for k in installed {
            self.nested_insts.remove(&k);
            if generic {
                self.casting().generic_nested.remove(&k);
            }
        }
    }

    fn ctor_arg_formal(&self, cand: &Cand, phase: u8, i: usize) -> Option<Type> {
        Self::arg_formal(&cand.params, phase, i)
    }

    fn arg_formal(params: &[Type], phase: u8, i: usize) -> Option<Type> {
        if phase == 3 && i + 1 >= params.len() {
            match params.last() {
                Some(Type::Array(c)) => Some((**c).clone()),
                Some(t) => Some(t.clone()),
                None => None,
            }
        } else {
            params.get(i).cloned()
        }
    }

    fn ecj_lambda_return_mismatch(&mut self, e: &MethodCheckError, cargs: &CallArgs) -> bool {
        let Some(detail) = Self::arg_detail(e) else {
            return false;
        };
        let mut inner = detail;
        while let merapi_types::MethodCheckDetail::Functional {
            nested: Some(n), ..
        } = inner
        {
            inner = n;
        }
        let (merapi_types::MethodCheckDetail::InconvertibleTypes { found, req }
        | merapi_types::MethodCheckDetail::PossibleLossOfPrecision { found, req }) = inner
        else {
            return false;
        };
        let Some(pos) = detail.position().map(merapi_span::TextSize::from) else {
            return false;
        };
        let Some(node) = cargs
            .poly
            .iter()
            .flatten()
            .filter_map(|p| match strip(p) {
                ast::Expr::LambdaExpr(l) => Some(l.syntax().clone()),
                _ => None,
            })
            .filter(|l| l.text_range().contains(pos) && crate::attr::start(l) != pos)
            .find_map(|l| {
                l.descendants().skip(1).find(|n| {
                    ast::Expr::can_cast(n.kind())
                        && (crate::attr::pref(n) == pos || crate::attr::start(n) == pos)
                })
            })
        else {
            return false;
        };
        let args = [self.display(found), self.display(req)];
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(&node));
        self.error(messages::INCOMPATIBLE_TYPES, at, &args);
        true
    }

    fn ecj_typed_return(&self, l: &ast::LambdaExpr) -> bool {
        let typed = |e: &ast::Expr| match strip(e) {
            ast::Expr::CastExpr(_) => true,
            ast::Expr::NewExpr(n) => self.ecj_new_type(&n).is_some(),
            _ => false,
        };
        match l.body_expr() {
            Some(e) => typed(&e),
            None => l
                .syntax()
                .descendants()
                .filter_map(ast::ReturnStmt::cast)
                .filter_map(|r| r.expr())
                .all(|e| typed(&e)),
        }
    }

    fn ecj_failed_lambda_target(
        &mut self,
        base: &Cand,
        e: &MethodCheckError,
        cargs: &CallArgs,
        name: &str,
    ) -> bool {
        if name == "<init>" {
            return false;
        }
        let MethodCheckError::ArgMismatch {
            infer_vars: Some(_),
            detail:
                merapi_types::MethodCheckDetail::Functional {
                    pos, symbols: true, ..
                },
            ..
        } = e
        else {
            return false;
        };
        if !base.infer {
            return false;
        }
        let pos = *pos;
        let root = self.cx.sources.root(self.cx.scope.file_index);
        let Some(lambda) = root
            .syntax()
            .descendants()
            .filter_map(ast::LambdaExpr::cast)
            .find(|l| u32::from(crate::attr::start(l.syntax())) == pos)
        else {
            return false;
        };
        let Some(call) = cargs.list.as_ref().and_then(|l| l.syntax().parent()) else {
            return false;
        };
        let Some(info) = base.method.and_then(|m| self.model().method(m)).cloned() else {
            return false;
        };
        let tvars = self.method_tvars(base.method);
        let shown: Vec<String> = tvars.iter().map(|v| self.display(v)).collect();
        let params: Vec<String> = info.params.iter().map(|p| self.display(p)).collect();
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(&call));
        self.error(
            crate::ecj_messages::CANNOT_INFER_INVOCATION_TYPE,
            at,
            &[shown.join(", "), format!("{name}({})", params.join(","))],
        );
        let at_target = self.lambda_target_span(&lambda, self.span_of(lambda.syntax()));
        self.functional_error(
            at_target,
            "",
            "The target type of this expression must be a functional interface",
        );
        true
    }

    fn ecj_infers_from_lambdas(&self, base: &Cand) -> bool {
        self.syms().ecj && base.infer && !self.speculative && !self.suppress_ctor_errors
    }

    pub(crate) fn ecj_missing_parameter(
        &mut self,
        cand: &Cand,
        cargs: &CallArgs,
        name: &str,
        ctor: bool,
        at: Span,
        name_at: Option<Span>,
    ) {
        let count = cargs.types.len();
        let Some((params, missing, _)) =
            self.ecj_decl_missing_info(cand, count, ctor, false, false, false, true, false)
        else {
            return;
        };
        let owner = self.ecj_short_type(&self.types().this_type(cand.owner));
        if ctor {
            let args = [owner, params, missing];
            self.error(messages::MISSING_TYPE_IN_CONSTRUCTOR, at, &args);
        } else {
            let args = [owner, name.to_string(), params, missing];
            self.error(
                messages::MISSING_TYPE_IN_METHOD,
                name_at.unwrap_or(at),
                &args,
            );
        }
    }

    fn ecj_poly_state(&self, base: &Cand, cargs: &CallArgs<'c>) -> Option<PolyState<'c>> {
        (self.ecj_infers_from_lambdas(base) && !cargs.poly.is_empty())
            .then(|| (cargs.poly.clone(), cargs.types.clone(), self.diags.len()))
    }

    fn ecj_call_mismatch(&mut self, node: &ast::Expr, arg: Option<&ArgType>, formal: &Type) {
        let (Some(ArgType::Call(p)), Some(mt)) = (arg, self.types().mt) else {
            return;
        };
        let found = p.ecj_return_type(mt);
        let fits = |a: &Type, b: &Type| {
            let e = Expr::new(
                ExprKind::Error,
                a.clone(),
                crate::attr::start(node.syntax()),
            );
            self.compatible(&e, b, true)
        };
        if matches!(formal, Type::TypeVar(_))
            || fits(&found, formal)
            || fits(&self.types().erasure(&found), &self.types().erasure(formal))
        {
            return;
        }
        let args = [self.display(&found), self.display(formal)];
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(node.syntax()));
        self.error(messages::INCOMPATIBLE_TYPES, at, &args);
    }

    fn ecj_tested_lambda(&self, cand: &Cand, cargs: &CallArgs, i: usize, formal: &Type) -> bool {
        let Some(ast::Expr::LambdaExpr(l)) = cargs.poly[i].as_ref().map(strip) else {
            return true;
        };
        if l.body_expr().is_none()
            || self
                .types()
                .mt
                .and_then(|mt| mt.find_descriptor_type(formal).ok())
                .is_none_or(|d| matches!(d.ret, Type::Void))
        {
            return true;
        }
        let phase = if cand.varargs { 3 } else { 1 };
        (cand.varargs || cand.params.len() == cargs.exprs.len())
            && cargs.exprs[..i].iter().enumerate().all(|(j, a)| {
                Self::arg_formal(&cand.params, phase, j)
                    .is_none_or(|p| self.compatible(a, &p, true))
            })
    }

    fn ecj_provisional_type(&mut self, call: &merapi_syntax::SyntaxNode) -> Option<Type> {
        let node = ast::Expr::cast(call.clone())?;
        let args = call.children().find(|n| n.kind() == ARG_LIST)?;
        let mark = self.diags.len();
        let found_mark = crate::find::mark();
        let nested_mark = self.cx.nested.borrow().len();
        let cache = std::mem::take(&mut self.poly_args);
        let provisional = self.ecj_provisional.replace(args.text_range());
        let quick = self.ecj_partial_type(&node);
        if quick.is_none() {
            self.diags.truncate(mark);
            self.poly_args = Default::default();
        }
        let e = match &quick {
            Some(_) => Expr::error(crate::attr::start(call)),
            None => self.value(&node),
        };
        self.ecj_provisional = provisional;
        self.poly_args = cache;
        self.diags.truncate(mark);
        crate::find::truncate(found_mark);
        self.cx.nested.borrow_mut().truncate(nested_mark);
        quick.or_else(|| (!e.is_error() && !matches!(e.ty, Type::Error)).then_some(e.ty))
    }

    fn ecj_partial_type(&mut self, node: &ast::Expr) -> Option<Type> {
        let poly = std::mem::replace(&mut self.poly_mode, true);
        let last = self.last_partial.take();
        let e = self.value(node);
        self.poly_mode = poly;
        let partial = std::mem::replace(&mut self.last_partial, last)?;
        let mt = self.types().mt.filter(|_| !matches!(e.ty, Type::Error))?;
        let ty = partial.ecj_return_type(mt);
        (!crate::resolve::mentions_inference_state(&ty)).then_some(ty)
    }

    fn ecj_provisional_mismatch(
        &mut self,
        call: &merapi_syntax::SyntaxNode,
        target: &Type,
    ) -> bool {
        if self.ecj_provisional.is_some() || target.is_primitive() {
            return false;
        }
        let Some(found) = self.ecj_provisional_type(call) else {
            return false;
        };
        self.ecj_found_mismatch(call, &found, target)
    }

    fn ecj_inferred_type(
        &self,
        call: &merapi_syntax::SyntaxNode,
        site: &Type,
        method: MethodId,
        args: &[ArgType],
        targs: Option<&[Type]>,
        phase: Phase,
    ) -> Option<Type> {
        let mt = self.types().mt?;
        let deferred = call
            .descendants()
            .filter_map(ast::Expr::cast)
            .any(|e| matches!(e, ast::Expr::MethodRef(_)) || implicit_lambda(&e));
        if deferred {
            return None;
        }
        match mt.check_method(site, method, args, targs, phase, Target::None) {
            Ok(Instantiation::Done(i)) => Some(i.method_type.ret.clone())
                .filter(|t| !crate::resolve::mentions_inference_state(t)),
            _ => None,
        }
    }

    fn ecj_found_mismatch(
        &mut self,
        call: &merapi_syntax::SyntaxNode,
        found: &Type,
        target: &Type,
    ) -> bool {
        if self.ecj_provisional.is_some() || target.is_primitive() {
            return false;
        }
        let shown = match crate::attr::mentions_captured(found) {
            true => self.ecj_captured_type(found),
            false => self.display(found),
        };
        let args = [shown, self.display(target)];
        if args[0] == args[1] {
            return false;
        }
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(call));
        self.error(messages::INCOMPATIBLE_TYPES, at, &args);
        true
    }

    fn ecj_failed_lambda_result(
        &mut self,
        base: &Cand,
        cargs: &mut CallArgs,
        name: &str,
        at: Span,
    ) -> bool {
        if !self.syms().ecj || !base.infer || self.suppress_ctor_errors || name == "<init>" {
            return false;
        }
        let failed = cargs
            .types
            .iter()
            .zip(&cargs.poly)
            .enumerate()
            .any(|(i, (t, n))| {
                let (ArgType::Deferred(d), Some(ast::Expr::LambdaExpr(l))) =
                    (t, n.as_ref().map(strip))
                else {
                    return false;
                };
                d.ecj_failed_result()
                    && self
                        .ecj_inferred_result(base, i)
                        .is_some_and(|(_, returned)| returned.contains(&true))
                    && !self.ecj_typed_return(&l)
            });
        if !failed {
            return false;
        }
        if self.speculative {
            return true;
        }
        let mark = self.diags.len();
        let resolved = self.ecj_resolve_functional_args(base, cargs);
        let secondary = self.diags.split_off(mark);
        let shown = base.unerased_params.as_deref().unwrap_or(&base.params);
        for (i, done) in resolved.into_iter().enumerate() {
            if done
                && let Some(formal) = Self::arg_formal(shown, if base.varargs { 3 } else { 1 }, i)
            {
                cargs.poly[i] = None;
                cargs.exprs[i].ty = formal;
            }
        }
        let error = MethodCheckError::ArityMismatch { infer_vars: None };
        self.report_inferred_inapplicable(
            &[(base.clone(), error)],
            cargs,
            name,
            base.owner,
            at,
            false,
            false,
            None,
            true,
        );
        self.diags.extend(secondary);
        self.finish_failed_call(None, false, cargs);
        true
    }

    fn ecj_inferred_result(&self, base: &Cand, i: usize) -> Option<(MethodType, Vec<bool>)> {
        let info = base.method.and_then(|m| self.model().method(m))?;
        let formal = Self::arg_formal(&info.params, if base.varargs { 3 } else { 1 }, i)?;
        let desc = self.types().mt?.find_descriptor_type(&formal).ok()?;
        let returned = self
            .method_tvars(base.method)
            .iter()
            .map(|v| crate::types::mentions_type(&desc.ret, v))
            .collect();
        Some((desc, returned))
    }

    fn ecj_failed_inference(
        &mut self,
        base: &Cand,
        cargs: &mut CallArgs<'c>,
        (polys, types, mark): PolyState<'c>,
        name: &str,
        target: Option<&Type>,
        plain: Option<(&Type, Phase)>,
    ) -> bool {
        let Some(info) = base.method.and_then(|m| self.model().method(m).cloned()) else {
            return false;
        };
        if !self.has_errors_since(mark) || name == "<init>" || self.ecj_provisional.is_some() {
            return false;
        }
        let tvars = self.method_tvars(base.method);
        let mentions = |t: &Type| tvars.iter().any(|v| crate::types::mentions_type(t, v));
        let mut failed = false;
        let mut nested = false;
        for (i, node) in polys.iter().enumerate() {
            let (Some(node), Some(e)) = (node.as_ref().map(strip), cargs.exprs.get(i)) else {
                continue;
            };
            match node {
                ast::Expr::LambdaExpr(l) if implicit_lambda(&ast::Expr::LambdaExpr(l.clone())) => {
                    let Some((desc, returned)) = self.ecj_inferred_result(base, i) else {
                        continue;
                    };
                    failed |= returned.contains(&true)
                        && failed_lambda_return(e)
                        && !self.ecj_typed_return(&l)
                        && !tvars.iter().zip(&returned).any(|(v, r)| {
                            *r && desc
                                .params
                                .iter()
                                .any(|p| crate::types::mentions_type(p, v))
                        });
                }
                ast::Expr::MethodCall(_) => {
                    nested |= (e.is_error() || matches!(e.ty, Type::Error))
                        && Self::arg_formal(&info.params, if base.varargs { 3 } else { 1 }, i)
                            .is_some_and(|f| mentions(&f));
                }
                _ => {}
            }
        }
        if !failed && !nested {
            return false;
        }
        let secondary = self.diags.split_off(mark);
        let Some(call) = cargs.list.as_ref().and_then(|l| l.syntax().parent()) else {
            self.diags.extend(secondary);
            return true;
        };
        if failed
            && let Some((site, phase)) = plain
            && let Some(m) = base.method
            && let Some(mt) = self.types().mt
        {
            let types: Vec<ArgType> = types
                .iter()
                .cloned()
                .zip(&polys)
                .map(|(t, n)| match n {
                    Some(n) if implicit_lambda(n) => ArgType::Standalone(Type::Null),
                    _ => t,
                })
                .collect();
            if let Ok(Instantiation::Done(i)) =
                mt.check_method(site, m, &types, None, phase, Target::None)
            {
                let mut cand = cand_from_method_type(base, &i.method_type, i.unchecked);
                cand.unerased_params = None;
                cargs.poly = polys;
                self.ecj_resolve_functional_args(&cand, cargs);
                return true;
            }
        }
        if !mentions(&info.ret) || vanilla_context(&call) {
            let shown: Vec<String> = tvars.iter().map(|v| self.display(v)).collect();
            let params: Vec<String> = info.params.iter().map(|p| self.display(p)).collect();
            self.error(
                crate::ecj_messages::CANNOT_INFER_INVOCATION_TYPE,
                Span::new(self.cx.file, crate::unused::trimmed_range(&call)),
                &[shown.join(", "), format!("{name}({})", params.join(", "))],
            );
        } else if nested && let Some(target) = target {
            let inferred = plain.zip(base.method).and_then(|((site, phase), m)| {
                self.ecj_inferred_type(&call, site, m, &types, None, phase)
            });
            match inferred {
                Some(found) => self.ecj_found_mismatch(&call, &found, target),
                None => self.ecj_provisional_mismatch(&call, target),
            };
        }
        self.diags.extend(secondary);
        true
    }

    fn ecj_resolve_functional_args(&mut self, cand: &Cand, cargs: &CallArgs) -> Vec<bool> {
        let mut resolved = vec![false; cargs.poly.len()];
        if self.speculative {
            return resolved;
        }
        let shown = cand.unerased_params.as_deref().unwrap_or(&cand.params);
        let phase = if cand.varargs { 3 } else { 1 };
        for (i, node) in cargs.poly.iter().enumerate() {
            let Some(node) = node else {
                continue;
            };
            let Some(formal) = Self::arg_formal(shown, phase, i) else {
                continue;
            };
            match strip(node) {
                ast::Expr::LambdaExpr(_) | ast::Expr::MethodRef(_) => {}
                ast::Expr::ConditionalExpr(_) => {
                    let _ = self.expr_targeted(node, &formal);
                    continue;
                }
                ast::Expr::MethodCall(_) => {
                    self.ecj_call_mismatch(node, cargs.types.get(i), &formal);
                    continue;
                }
                _ => continue,
            }
            let mark = self.diags.len();
            self.ecj_missing_formal = matches!(formal, Type::Error);
            self.expected = Some(formal.clone());
            let e = self.value(node);
            self.expected = None;
            self.ecj_missing_formal = false;
            resolved[i] = !self.has_errors_since(mark)
                && self.ecj_tested_lambda(cand, cargs, i, &formal)
                && !e.is_error()
                && match (cargs.types.get(i), self.types().mt) {
                    (Some(ArgType::Deferred(d)), Some(mt)) => {
                        let mut warn = merapi_types::Warner::new();
                        let mut cx = merapi_types::ArgCheck::recovery(mt, &mut warn);
                        d.check(&mut cx, &formal, &mut merapi_types::PendingNodes::default())
                            .is_ok()
                    }
                    _ => false,
                };
        }
        resolved
    }

    fn report_hidden_ctor_arg_errors(
        &mut self,
        cands: &[&Cand],
        phase: u8,
        cargs: &CallArgs,
        expected_missing: bool,
    ) {
        let prev_suppress = std::mem::replace(&mut self.suppress_ctor_errors, false);
        for (i, node) in cargs.poly.iter().enumerate() {
            let Some(node) = node else {
                continue;
            };
            let mut chosen = None;
            for &cand in cands {
                let Some(formal) = self.ctor_arg_formal(cand, phase, i) else {
                    continue;
                };
                if self
                    .types()
                    .mt
                    .is_some_and(|mt| mt.find_descriptor_type(&formal).is_ok())
                {
                    chosen = Some(cand);
                    break;
                }
                if chosen.is_none() {
                    chosen = Some(cand);
                }
            }
            let Some(cand) = chosen else {
                continue;
            };
            let Some(formal) = self.ctor_arg_formal(cand, phase, i) else {
                continue;
            };
            let prev_decl = self.ecj_decl_expected.take();
            if self.cx.sources.options.ecj.active && !expected_missing {
                self.ecj_decl_expected = cand.unerased_params.as_ref().and_then(|p| {
                    if cand.varargs && i + 1 >= p.len() {
                        match p.last() {
                            Some(Type::Array(e)) => Some((**e).clone()),
                            other => other.cloned(),
                        }
                    } else {
                        p.get(i).cloned()
                    }
                });
            }
            self.expected = Some(formal);
            if is_conditional_expr(node) {
                let _ = self.expr_targeted(node, &self.expected.clone().unwrap_or(Type::Error));
            } else {
                let _ = self.value(node);
            }
            self.expected = None;
            self.ecj_decl_expected = prev_decl;
        }
        self.suppress_ctor_errors = prev_suppress;
    }

    fn reattribute_args(
        &mut self,
        cand: &Cand,
        phase: u8,
        cargs: &mut CallArgs,
        polys: &[Option<merapi_types::PolyInstantiation>],
        expected_missing: bool,
    ) {
        let n = cand.params.len();
        for i in 0..cargs.poly.len() {
            let Some(node) = cargs.poly[i].take() else {
                continue;
            };
            if let Some(Some(p)) = polys.get(i) {
                self.forced = Some(p.instantiated.clone());
                self.ecj_plain_call = self.syms().ecj && self.method_tvars(cand.method).is_empty();
                let prev_suppress = std::mem::replace(&mut self.suppress_ctor_errors, false);
                let e = self.value(&node);
                self.suppress_ctor_errors = prev_suppress;
                self.forced = None;
                self.ecj_plain_call = false;
                cargs.types[i] = ArgType::Standalone(e.ty.clone());
                cargs.exprs[i] = e;
                continue;
            }
            let formal = if phase == 3 && i + 1 >= n {
                match cand.params.last() {
                    Some(Type::Array(c)) => (**c).clone(),
                    Some(t) => t.clone(),
                    None => Type::Error,
                }
            } else {
                cand.params.get(i).cloned().unwrap_or(Type::Error)
            };
            if self.speculative && matches!(cargs.types[i], ArgType::Deferred(_)) {
                cargs.exprs[i] = Expr::new(ExprKind::Error, formal.clone(), cargs.exprs[i].pos);
                cargs.types[i] = ArgType::Standalone(formal);
                continue;
            }
            let prev_decl = self.ecj_decl_expected.take();
            if self.cx.sources.options.ecj.active && !expected_missing {
                self.ecj_decl_expected = cand.unerased_params.as_ref().and_then(|p| {
                    if cand.varargs && i + 1 >= p.len() {
                        match p.last() {
                            Some(Type::Array(e)) => Some((**e).clone()),
                            other => other.cloned(),
                        }
                    } else {
                        p.get(i).cloned()
                    }
                });
            }
            let prev_suppress = std::mem::replace(&mut self.suppress_ctor_errors, false);
            let direct = !self.syms().ecj
                && match node.syntax().kind() {
                    LAMBDA_EXPR | CONDITIONAL_EXPR | SWITCH_EXPR => true,
                    PAREN_EXPR => {
                        let inner = strip(&node);
                        !matches!(inner, ast::Expr::CastExpr(_)) && !is_poly_call(&inner)
                    }
                    _ => false,
                };
            let prev_argument = std::mem::replace(&mut self.lambda_is_argument, direct);
            let e = if is_conditional_expr(&node) {
                self.expr_targeted(&node, &formal)
            } else {
                self.expected = Some(formal);
                self.ecj_missing_formal = matches!(cand.params.get(i), Some(Type::Error));
                self.ecj_plain_call = self.syms().ecj && self.method_tvars(cand.method).is_empty();
                let e = self.value(&node);
                self.expected = None;
                self.ecj_missing_formal = false;
                self.ecj_plain_call = false;
                e
            };
            self.suppress_ctor_errors = prev_suppress;
            self.ecj_decl_expected = prev_decl;
            self.lambda_is_argument = prev_argument;
            if let Some(mismatch) = self.explicit_mismatch.as_mut() {
                mismatch.3 = i;
                cargs.exprs[i] = e;
                return;
            }
            cargs.types[i] = ArgType::Standalone(e.ty.clone());
            cargs.exprs[i] = e;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn report_inferred_inapplicable(
        &mut self,
        failing: &[(Cand, MethodCheckError)],
        cargs: &CallArgs,
        name: &str,
        site: ClassId,
        at: Span,
        ctor: bool,
        diamond: bool,
        name_at: Option<Span>,
        closest_fallback: bool,
    ) {
        let from = self.diags.len();
        let mut filtered = Vec::new();
        if self.cx.sources.options.compact_diags && !self.syms().ecj && !diamond {
            filtered.extend(
                failing
                    .iter()
                    .filter(|(_, e)| {
                        !matches!(e, MethodCheckError::ArityMismatch { infer_vars: None })
                    })
                    .cloned(),
            );
        }
        let truncated = !filtered.is_empty() && filtered.len() != failing.len();
        self.report_inferred_filtered(
            if truncated { &filtered } else { failing },
            cargs,
            name,
            site,
            at,
            ctor,
            diamond,
            name_at,
            closest_fallback,
        );
        if truncated {
            self.mark_compressed(from);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn report_inferred_filtered(
        &mut self,
        failing: &[(Cand, MethodCheckError)],
        cargs: &CallArgs,
        name: &str,
        site: ClassId,
        at: Span,
        ctor: bool,
        diamond: bool,
        name_at: Option<Span>,
        closest_fallback: bool,
    ) {
        if diamond {
            let shown = format!("{}<>", self.types().class_symbol(site));
            match failing {
                [(c, e)] => {
                    if let Some(detail) = Self::arg_detail(e)
                        && (self.syms().ecj || matches!(e, MethodCheckError::ArgMismatch { .. }))
                        && self.compressed_diamond(cargs, detail, &c.params, c.varargs)
                    {
                        return;
                    }
                    if !self.syms().ecj && self.compressed_mismatch(c, e, cargs, at) {
                        return;
                    }
                    let tvars: Vec<Type> = self
                        .types()
                        .type_params(c.owner)
                        .iter()
                        .map(|v| Type::TypeVar(*v))
                        .collect();
                    let reason = self.numbered(&tvars, || {
                        format!(
                            "{}{}",
                            self.check_error_message_diamond(cargs, e),
                            self.shown_where_clause(&tvars)
                        )
                    });
                    self.error(messages::CANT_APPLY_DIAMOND_1, at, &[shown, reason]);
                }
                _ => {
                    let at = match self.syms().ecj {
                        true => self.ecj_allocation_span(at),
                        false => at,
                    };
                    self.error(messages::CANT_APPLY_DIAMOND, at, &[shown]);
                }
            }
            return;
        }
        let kind = if ctor { "constructor" } else { "method" };
        let shown = if ctor {
            self.types().simple_name(site)
        } else {
            name.to_string()
        };
        let ecj_args: Vec<Expr> = if self.cx.sources.options.ecj.active {
            cargs
                .exprs
                .iter()
                .zip(&cargs.types)
                .map(|(e, t)| {
                    if let (ArgType::Call(p), Some(mt)) = (t, self.types().mt) {
                        let mut e = e.clone();
                        e.ty = p.ecj_return_type(mt);
                        e
                    } else {
                        e.clone()
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let ecj_exprs: &[Expr] = if ecj_args.len() == cargs.exprs.len() {
            &ecj_args
        } else {
            &cargs.exprs
        };
        let found: Vec<String> = cargs
            .types
            .iter()
            .map(|a| self.arg_type_display(a))
            .collect();
        let found = found.join(",");
        if !(self.syms().ecj && closest_fallback)
            && let [(c, e)] = failing
            && self.compressed_mismatch(c, e, cargs, at)
        {
            return;
        }
        if closest_fallback
            && !diamond
            && self.cx.sources.options.ecj.active
            && failing.iter().all(|(_, e)| {
                !matches!(
                    e,
                    MethodCheckError::ExplicitParamDoNotConform { .. }
                        | MethodCheckError::WrongNumberTypeArgs { .. }
                )
            })
            && !crate::enter::is_erroneous_type(self.model(), &Type::class(site))
        {
            let mut arg_tys: Vec<Type> = Vec::new();
            let mut standalone = true;
            for t in cargs.types.iter() {
                match t {
                    ArgType::Standalone(t) => arg_tys.push(t.clone()),
                    _ => {
                        standalone = false;
                        break;
                    }
                }
            }
            if standalone
                && !arg_tys
                    .iter()
                    .any(|t| crate::enter::is_erroneous_type(self.model(), t))
            {
                let closest_cands: Vec<Cand> = failing.iter().map(|(c, _)| c.clone()).collect();
                if let Some(bi) = self.ecj_decl_closest(&closest_cands, &arg_tys)
                    && let Some((params, missing, _)) = self.ecj_decl_missing_info(
                        &closest_cands[bi],
                        arg_tys.len(),
                        ctor,
                        false,
                        false,
                        false,
                        true,
                        false,
                    )
                {
                    let owner = self.types().class_symbol(closest_cands[bi].owner);
                    if ctor {
                        self.error(
                            messages::MISSING_TYPE_IN_CONSTRUCTOR,
                            at,
                            &[owner, params, missing],
                        );
                    } else {
                        self.error(
                            messages::MISSING_TYPE_IN_METHOD,
                            name_at.unwrap_or(at),
                            &[owner, name.to_string(), params, missing],
                        );
                    }
                    return;
                }
            }
        }
        if let [(c, e)] = failing {
            let params = if self.syms().ecj {
                let (_, declared) = self.method_desc(c);
                if ctor { c.params.to_vec() } else { declared }
            } else {
                self.member_params(c)
            };
            if let Some(detail) = Self::arg_detail(e)
                && (self.syms().ecj || matches!(e, MethodCheckError::ArgMismatch { .. }))
                && self.compressed_diamond(cargs, detail, &params, c.varargs)
            {
                return;
            }
            let owner_ty = self.types().this_type(c.owner);
            let mut where_tys = params.clone();
            where_tys.push(owner_ty.clone());
            let (required, reason, owner_shown) = self.numbered(&where_tys, || {
                let required = if params.is_empty() {
                    "no arguments".to_string()
                } else {
                    self.types().display_list(&params)
                };
                let reason = format!(
                    "{}{}",
                    self.failure_reason(c, cargs, e),
                    self.where_clause(&where_tys)
                );
                (required, reason, self.display(&owner_ty))
            });
            let owner_kind = self.types().symbol_kind_name(c.owner).to_string();
            if matches!(
                e,
                MethodCheckError::WrongNumberTypeArgs { .. }
                    | MethodCheckError::ExplicitParamDoNotConform { .. }
            ) {
                self.error(
                    messages::CANT_APPLY_REASON,
                    at,
                    &[kind.to_string(), shown, owner_kind, owner_shown, reason],
                );
                return;
            }
            let key = if ctor {
                messages::CANT_APPLY_CTOR
            } else {
                messages::CANT_APPLY_METHOD
            };
            if self.cx.sources.options.ecj.active {
                let shown_params = c.unerased_params.as_deref().unwrap_or(&c.params);
                let (owner_shown, required, found) = self.ecj_inapplicable_texts(
                    c.owner,
                    shown_params,
                    c.varargs,
                    ecj_exprs,
                    Some(cargs),
                );
                let shown = if ctor { owner_shown.clone() } else { shown };
                self.error(
                    key,
                    at,
                    &[
                        shown,
                        String::new(),
                        owner_kind,
                        owner_shown,
                        required,
                        found,
                        reason,
                    ],
                );
                return;
            }
            let found = if cargs.types.is_empty() {
                "no arguments".to_string()
            } else {
                found
            };
            self.error(
                key,
                at,
                &[
                    shown,
                    String::new(),
                    owner_kind,
                    owner_shown,
                    required,
                    found,
                    reason,
                ],
            );
            return;
        }
        if self.cx.sources.options.ecj.active && failing.len() > 1 {
            let refs: Vec<&Cand> = failing.iter().map(|(c, _)| c).collect();
            let arg_tys: Vec<Type> = ecj_exprs.iter().map(|a| a.ty.clone()).collect();
            let c = refs[Self::ecj_best_guess(&refs, &arg_tys)];
            let owner_kind = self.types().javac_kind_name(c.owner).to_string();
            let shown_params = c.unerased_params.as_deref().unwrap_or(&c.params);
            let (owner_shown, required, found) = self.ecj_inapplicable_texts(
                c.owner,
                shown_params,
                c.varargs,
                ecj_exprs,
                Some(cargs),
            );
            let (key, shown) = if ctor {
                (messages::CANT_APPLY_CTOR, owner_shown.clone())
            } else {
                (messages::CANT_APPLY_METHOD, shown)
            };
            self.error(
                key,
                at,
                &[
                    shown,
                    String::new(),
                    owner_kind,
                    owner_shown,
                    required,
                    found,
                    String::new(),
                ],
            );
            return;
        }
        let mut details = Vec::new();
        for (c, e) in failing {
            let owner = self.types().class_display(c.owner);
            let (desc, _) = self.member_desc(c);
            let reason = self.failure_reason(c, cargs, e);
            details.push(self.inapplicable_detail(kind, &owner, &desc, &reason));
        }
        let details = self.inapplicable_details(details);
        let found = match cargs.types.is_empty() {
            true => "no arguments".to_string(),
            false => found,
        };
        let location = self.types().class_symbol(site);
        self.error(
            messages::CANT_APPLY_SYMBOLS,
            at,
            &[kind.to_string(), shown, found, details, location],
        );
    }
}

fn failed_lambda_return(e: &Expr) -> bool {
    fn failed(e: &Expr) -> bool {
        e.is_error() || matches!(e.ty, Type::Error)
    }
    fn stmt(s: &Stmt) -> bool {
        if let StmtKind::Return(Some(e)) = &s.kind {
            return failed(e);
        }
        s.any_part(&mut |part| match part {
            crate::walk::Part::Expr(_) => false,
            crate::walk::Part::Stmt(s) => stmt(s),
        })
    }
    let ExprKind::Lambda(l) = &e.kind else {
        return false;
    };
    l.body.stmts.iter().any(|s| match &s.kind {
        StmtKind::Expr(e) if l.expression => failed(e),
        _ => stmt(s),
    })
}

fn vanilla_context(call: &merapi_syntax::SyntaxNode) -> bool {
    let mut node = call.clone();
    while let Some(parent) = node.parent() {
        match parent.kind() {
            PAREN_EXPR => node = parent,
            METHOD_CALL | FIELD_ACCESS | EXPR_STMT | FOREACH_STMT => return true,
            _ => return false,
        }
    }
    false
}

pub(crate) fn implicit_lambda(node: &ast::Expr) -> bool {
    matches!(strip(node), ast::Expr::LambdaExpr(l)
        if !l.parameters().is_empty() && !l.has_explicit_types())
}
