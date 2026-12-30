use std::sync::Arc;

use merapi_model::{ClassId, Flags, Type, TypeVarId, Wildcard};
use merapi_span::Span;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};

use crate::attr::Attr;
use crate::generics::TypeOps;
use crate::messages;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PatternSite {
    Case,
    Component,
    Instanceof,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fit {
    Safe,
    Unsafe,
    Mismatch,
}

impl Attr<'_, '_> {
    pub(crate) fn ecj_pattern_applies(
        &mut self,
        at: Span,
        expr: &Type,
        pattern: &ast::Pattern,
        ty: &Type,
        operand: &SyntaxNode,
        site: PatternSite,
    ) -> Option<bool> {
        if matches!(ty, Type::Error) {
            return None;
        }
        let written = match (pattern, ty) {
            (ast::Pattern::RecordPattern(p), Type::Class(c)) if raw_syntax(p) => {
                Type::class(c.class)
            }
            _ => ty.clone(),
        };
        let captured = match self.types().mt {
            Some(mt) if site != PatternSite::Component => mt.capture(expr),
            _ => expr.clone(),
        };
        let fit = self.ecj_fit(&written, &captured)?;
        if fit == Fit::Safe {
            return Some(true);
        }
        let joined = operand.kind() != SyntaxKind::RECORD_PATTERN
            && ast::Expr::cast(operand.clone()).is_some_and(|e| {
                matches!(
                    crate::lambda::strip_parens(&e),
                    ast::Expr::ConditionalExpr(_)
                        | ast::Expr::SwitchExpr(_)
                        | ast::Expr::ArrayAccess(_)
                )
            });
        let from = match joined {
            true => self.ecj_operand_display(&self.ecj_direct_capture(expr), operand),
            false => self.ecj_operand_display(expr, operand),
        };
        let shown = |t: &Type| self.ecj_short_type(t);
        let (key, args) = match fit {
            Fit::Safe | Fit::Unsafe => (messages::UNSAFE_CAST, [from, shown(&written)]),
            Fit::Mismatch if site == PatternSite::Component => (
                crate::ecj_messages::RECORD_COMPONENT_MISMATCH,
                [from, shown(&written)],
            ),
            Fit::Mismatch if site == PatternSite::Instanceof => (
                messages::INCOMPATIBLE_TYPES_CONDITIONAL,
                [from, shown(&written)],
            ),
            Fit::Mismatch if self.types().is_reifiable(ty) => {
                (messages::INCOMPATIBLE_TYPES, [from, shown(ty)])
            }
            Fit::Mismatch => (messages::INCOMPARABLE_TYPES, [from, shown(&written)]),
        };
        self.error(key, at, &args);
        Some(false)
    }

    pub(crate) fn ecj_component_mismatch(
        &mut self,
        at: Span,
        expr: &Type,
        class: ClassId,
        operand: &SyntaxNode,
    ) {
        let written = Type::class(class);
        if self.ecj_fit(&written, expr) == Some(Fit::Mismatch) {
            let args = [
                self.ecj_operand_display(expr, operand),
                self.ecj_short_type(&written),
            ];
            let key = crate::ecj_messages::RECORD_COMPONENT_MISMATCH;
            self.error(key, at, &args);
        }
    }

    pub(crate) fn ecj_record_type(&self, expr: &Type, record: ClassId) -> Option<Type> {
        let types = self.types();
        if expr.class_id() == Some(record) && self.ecj_raw(expr) {
            return self.instantiate_pattern_type(&self.syms().object_type(), record);
        }
        let captured = match types.mt {
            Some(mt) => mt.capture(expr),
            None => expr.clone(),
        };
        match self.ecj_fit(&Type::class(record), &captured) {
            Some(Fit::Mismatch) => None,
            _ => types.mt?.ecj_pattern_type(expr, record),
        }
    }

    pub(crate) fn ecj_nested_target(
        &self,
        record: &Type,
        component: &Type,
        index: usize,
    ) -> Option<Type> {
        let class = record.class_id()?;
        let info = self.model().complete(class).ok()?;
        let declared = &info.record_components.get(index)?.ty;
        let (Type::Class(formal), Type::Class(actual)) = (declared, component) else {
            return None;
        };
        let ground = |t: &Type| {
            !matches!(t, Type::Class(c)
                if c.args.iter().any(|a| matches!(a, Type::Wildcard(_))))
        };
        let solved = |v: &TypeVarId, captured: &merapi_model::CapturedType| {
            self.types().type_var_bounds(*v).iter().all(ground)
                || matches!(&captured.wildcard, Wildcard::Extends(b) if ground(b))
        };
        let lower = |(f, a): (&Type, &Type)| {
            matches!((f, a), (Type::Wildcard(f), Type::Wildcard(a))
                if matches!((&**f, &**a),
                    (Wildcard::Super(Type::TypeVar(v)), Wildcard::Super(Type::Captured(c)))
                        if solved(v, c)))
        };
        let mut pairs = formal.args.iter().zip(&actual.args);
        pairs.any(lower).then(|| component.clone())
    }

    fn ecj_fit(&self, cast: &Type, expr: &Type) -> Option<Fit> {
        if !matches!(cast, Type::Class(_)) {
            return None;
        }
        let mut unsafe_cast = false;
        Some(match self.ecj_cast_fits(cast, expr, &mut unsafe_cast)? {
            false => Fit::Mismatch,
            true if unsafe_cast => Fit::Unsafe,
            true => Fit::Safe,
        })
    }

    fn ecj_supertype(&self, t: &Type, of: &Type) -> Option<Type> {
        let types = self.types();
        let target = of.class_id()?;
        let Type::Class(c) = t else {
            return types.as_super(t, target);
        };
        let Some(mt) = types.mt.filter(|_| c.class != target && self.ecj_raw(t)) else {
            return types.as_super(t, target);
        };
        let supers = mt.direct_supertypes(&types.this_type(c.class));
        supers.iter().find_map(|s| {
            let class = s.class_id()?;
            self.ecj_supertype(&Type::class(class), of)
        })
    }

    fn ecj_cast_fits(&self, cast: &Type, expr: &Type, unsafe_cast: &mut bool) -> Option<bool> {
        let types = self.types();
        let source = match expr {
            Type::Class(c) => c.class,
            Type::TypeVar(_) | Type::Captured(_) => {
                let found = self.ecj_supertype(expr, cast);
                if found.is_none() {
                    let bounds = self.ecj_bounds(expr);
                    if bounds.is_empty() {
                        return None;
                    }
                    for bound in &bounds {
                        if !self.ecj_cast_fits(cast, bound, unsafe_cast)? {
                            return Some(false);
                        }
                    }
                }
                let narrowing = found.is_none();
                return Some(self.ecj_checked(cast, expr, found, narrowing, unsafe_cast));
            }
            Type::Intersection(i) => {
                for part in i.explicit_components() {
                    if self.ecj_cast_fits(cast, part, unsafe_cast)? {
                        return Some(true);
                    }
                }
                return Some(false);
            }
            _ => return None,
        };
        let target = cast.class_id()?;
        let (from, to) = (types.is_interface(source), types.is_interface(target));
        if from && target == self.syms().object {
            return Some(true);
        }
        let up = self.ecj_supertype(expr, cast);
        if up.is_some() && !(from && !to) {
            return Some(self.ecj_checked(cast, expr, up, false, unsafe_cast));
        }
        if !from && to && types.is_final(source) {
            return Some(false);
        }
        let down = self.ecj_supertype(cast, expr);
        if down.is_some() {
            return Some(self.ecj_checked(cast, expr, down, true, unsafe_cast));
        }
        if !from && !to || from && !to && types.is_final(target) {
            return Some(false);
        }
        let (a, b) = match from && !to || from && to {
            true => (cast, expr),
            false => (expr, cast),
        };
        if self.ecj_disjoint(a, b, 0) {
            return Some(false);
        }
        self.ecj_checked(cast, expr, None, true, unsafe_cast);
        let (a, b) = match from && !to {
            true => (cast, expr),
            false => (expr, cast),
        };
        Some(self.ecj_raw(cast) || !self.ecj_supertypes_clash(a, b))
    }

    fn ecj_raw(&self, t: &Type) -> bool {
        matches!(t, Type::Class(c) if c.args.is_empty()) && self.types().is_raw(t)
    }

    fn ecj_checked(
        &self,
        cast: &Type,
        expr: &Type,
        found: Option<Type>,
        narrowing: bool,
        unsafe_cast: &mut bool,
    ) -> bool {
        let types = self.types();
        if found.as_ref() == Some(cast) {
            return true;
        }
        let reifiable = types.is_reifiable(cast);
        if let Some(found) = &found
            && (!reifiable || !types.is_reifiable(expr))
        {
            let distinct = match narrowing {
                true => match self.ecj_nested_supertype(cast, expr) {
                    Some((_, true)) => Some(true),
                    Some((nested, _)) => self.ecj_provably_distinct(&nested, expr),
                    None => self.ecj_provably_distinct(found, expr),
                },
                false => self.ecj_provably_distinct(cast, found),
            };
            if distinct == Some(true) {
                return false;
            }
        }
        if !reifiable {
            *unsafe_cast |= match &found {
                None => true,
                Some(found) => self.ecj_unsafe(cast, expr, found, narrowing),
            };
        }
        true
    }

    fn ecj_nested_supertype(&self, cast: &Type, expr: &Type) -> Option<(Type, bool)> {
        let types = self.types();
        let (Type::Class(c), Type::Class(e)) = (cast, expr) else {
            return None;
        };
        if c.args.is_empty() {
            return None;
        }
        let formals = types.type_params(c.class);
        let Type::Class(found) = self.ecj_supertype(&types.this_type(c.class), expr)? else {
            return None;
        };
        let wildcard = |v: &TypeVarId| {
            let i = formals.iter().position(|f| f == v)?;
            match c.args.get(i) {
                Some(Type::Wildcard(w)) => {
                    let bound = types.type_var_bounds(*v).into_iter().next();
                    let bound = bound.unwrap_or_else(|| self.syms().object_type());
                    Some((w.clone(), (c.class, i), types.erasure(&bound)))
                }
                _ => None,
            }
        };
        let foreign = found.args.iter().zip(&e.args).any(|(f, e)| {
            matches!((f, e), (Type::Class(_), Type::Class(_))) && nested_elsewhere(f, &wildcard)
        });
        let args = found.args.iter().map(|a| match a {
            Type::Class(_) | Type::Array(_) => doubled_wildcards(a, &wildcard),
            _ => a.clone(),
        });
        let found = Type::Class(Arc::new(merapi_model::ClassType {
            class: found.class,
            args: args.collect(),
            outer: found.outer.clone(),
            union: false,
        }));
        Some((types.subst(&found, formals, &c.args), foreign))
    }

    fn ecj_unsafe(&self, cast: &Type, expr: &Type, found: &Type, narrowing: bool) -> bool {
        let types = self.types();
        let (Type::Class(c), Type::Class(f)) = (cast, found) else {
            return true;
        };
        if self.ecj_raw(found) {
            return true;
        }
        let contained = |s: &[Type], t: &[Type]| {
            s.len() == t.len() && s.iter().zip(t).all(|(s, t)| types.contains_type(t, s))
        };
        let unbounded =
            |t: &Type| matches!(t, Type::Wildcard(w) if matches!(&**w, Wildcard::Unbounded));
        if f.args.is_empty() {
            return narrowing
                && c.args.iter().zip(types.type_params(c.class)).any(|(a, p)| {
                    !unbounded(a)
                        && !matches!(a, Type::Wildcard(w) if matches!(&**w, Wildcard::Extends(b)
                            if types.type_var_bounds(*p).iter().any(|u| types.is_subtype(u, b))))
                });
        }
        if !narrowing {
            return !contained(&f.args, &c.args);
        }
        let Type::Class(e) = expr else {
            return true;
        };
        if !contained(&e.args, &f.args) {
            return true;
        }
        let object = self.syms().object_type();
        c.args.iter().enumerate().any(|(i, a)| {
            if unbounded(a) {
                return false;
            }
            let mut args = c.args.to_vec();
            args[i] = match *a == object {
                true => self.syms().boxed(merapi_model::PrimitiveType::Boolean),
                false => object.clone(),
            };
            let alternate = Type::Class(Arc::new(merapi_model::ClassType {
                class: c.class,
                args: args.into_boxed_slice(),
                outer: c.outer.clone(),
                union: false,
            }));
            self.ecj_supertype(&alternate, expr).as_ref() == Some(found)
        })
    }

    pub(crate) fn ecj_disjoint(&self, a: &Type, b: &Type, depth: u32) -> bool {
        let (Some(x), Some(y)) = (a.class_id(), b.class_id()) else {
            return false;
        };
        if depth > 1000 {
            return false;
        }
        let types = self.types();
        let related = |t: &Type, s: &Type| self.ecj_supertype(t, s).is_some();
        let sealed = |c| {
            self.model()
                .complete(c)
                .is_ok_and(|i| i.flags.contains(Flags::SEALED))
        };
        let (from, to) = (types.is_interface(x), types.is_interface(y));
        if from && !to {
            return self.ecj_disjoint(b, a, depth + 1);
        }
        if related(a, b) || (from == to && related(b, a)) {
            return false;
        }
        if !to || !from && types.is_final(x) {
            return true;
        }
        if sealed(x) {
            let permitted = self.ecj_permitted(a);
            return permitted.iter().all(|p| self.ecj_disjoint(p, b, depth + 1));
        }
        let permitted = self.ecj_permitted(b);
        sealed(y) && permitted.iter().all(|p| self.ecj_disjoint(a, p, depth + 1))
    }

    fn ecj_supertypes_clash(&self, a: &Type, b: &Type) -> bool {
        let Some(mt) = self.types().mt else {
            return false;
        };
        let mut seen = vec![a.clone()];
        let mut next = 0;
        while next < seen.len() {
            let current = seen[next].clone();
            if self
                .ecj_supertype(b, &current)
                .is_some_and(|m| self.ecj_provably_distinct(&m, &current) == Some(true))
            {
                return true;
            }
            for t in mt.direct_supertypes(&current) {
                if !seen.contains(&t) {
                    seen.push(t);
                }
            }
            next += 1;
        }
        false
    }
}

type CastWildcard = (Arc<Wildcard>, (ClassId, usize), Type);

fn nested_elsewhere(t: &Type, wildcard: &dyn Fn(&TypeVarId) -> Option<CastWildcard>) -> bool {
    match t {
        Type::Class(c) => c.args.iter().enumerate().any(|(i, a)| match a {
            Type::TypeVar(v) => wildcard(v).is_some_and(|(_, at, _)| at != (c.class, i)),
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(Type::TypeVar(v)) | Wildcard::Super(Type::TypeVar(v)) => {
                    wildcard(v).is_some()
                }
                Wildcard::Extends(b) | Wildcard::Super(b) => nested_elsewhere(b, wildcard),
                Wildcard::Unbounded => false,
            },
            a => nested_elsewhere(a, wildcard),
        }),
        Type::Array(e) => nested_elsewhere(e, wildcard),
        _ => false,
    }
}

fn doubled_wildcards(t: &Type, wildcard: &dyn Fn(&TypeVarId) -> Option<CastWildcard>) -> Type {
    match t {
        Type::Class(c) => Type::Class(Arc::new(merapi_model::ClassType {
            class: c.class,
            args: c
                .args
                .iter()
                .map(|a| doubled_wildcards(a, wildcard))
                .collect(),
            outer: c.outer.clone(),
            union: false,
        })),
        Type::Array(e) => Type::Array(Arc::new(doubled_wildcards(e, wildcard))),
        Type::Wildcard(w) => {
            let nested = match &**w {
                Wildcard::Super(Type::TypeVar(v)) => match wildcard(v) {
                    Some((w, _, bound)) => match &*w {
                        Wildcard::Extends(b) => Wildcard::Super(b.clone()),
                        _ => Wildcard::Super(bound),
                    },
                    None => return t.clone(),
                },
                Wildcard::Extends(Type::TypeVar(v)) => {
                    match wildcard(v).as_ref().map(|(w, ..)| &**w) {
                        Some(Wildcard::Super(b)) => Wildcard::Super(b.clone()),
                        _ => return t.clone(),
                    }
                }
                Wildcard::Super(b) => Wildcard::Super(doubled_wildcards(b, wildcard)),
                Wildcard::Extends(b) => Wildcard::Extends(doubled_wildcards(b, wildcard)),
                Wildcard::Unbounded => Wildcard::Unbounded,
            };
            Type::Wildcard(Arc::new(nested))
        }
        _ => t.clone(),
    }
}

fn raw_syntax(p: &ast::RecordPattern) -> bool {
    use merapi_syntax::ast::AstNode;
    p.ty().is_some_and(|t| {
        !t.syntax()
            .descendants_with_tokens()
            .any(|e| e.kind() == SyntaxKind::LT)
    })
}
