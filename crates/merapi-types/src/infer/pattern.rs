use std::sync::Arc;

use merapi_model::{CapturedType, ClassId, ClassType, InferVar, Type, Wildcard};

use super::{BoundKind, IResult, InferenceContext, VarKind};
use crate::types::{Types, contains_any, has_any_params};
use crate::warn::Warner;

const RENAMED_PARAMETERS_SINCE: u32 = 28;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Projection {
    Upwards,
    Downwards,
}

impl Projection {
    fn complement(self) -> Projection {
        match self {
            Projection::Upwards => Projection::Downwards,
            Projection::Downwards => Projection::Upwards,
        }
    }
}

struct PatternInference {
    ic: InferenceContext,
    vars: Vec<InferVar>,
    captured: usize,
    pattern: Type,
    selectors: Vec<Type>,
}

struct TypeProjection<'a, 'm> {
    types: &'a Types<'m>,
    vars: &'a [Type],
    seen: Vec<u64>,
}

impl Types<'_> {
    pub fn instantiate_pattern_type(&self, expr: &Type, pattern: ClassId) -> Option<Type> {
        if expr.class_id() == Some(pattern) {
            return Some(expr.clone());
        }
        self.resolved_pattern(&self.pattern_inference(expr, pattern)?)
    }

    pub fn ecj_pattern_type(&self, expr: &Type, pattern: ClassId) -> Option<Type> {
        match self.pattern_inference(expr, pattern) {
            Some(found)
                if self.ecj_pattern_unresolved(&found, pattern)
                    || self.ecj_lower_bound_misses(expr, pattern) =>
            {
                None
            }
            Some(found) => self.resolved_pattern(&found),
            None => (expr.class_id() == Some(pattern)).then(|| expr.clone()),
        }
    }

    fn resolved_pattern(&self, found: &PatternInference) -> Option<Type> {
        let fresh = found.ic.instantiate_pattern_vars(self, &found.vars).ok()?;
        let substituted = found.ic.as_inst_type(self, &found.pattern);
        Some(self.upward(&substituted, &fresh))
    }

    fn pattern_inference(&self, expr: &Type, pattern: ClassId) -> Option<PatternInference> {
        let declared = self.declared_type(pattern);
        let mut origins = all_params(&declared);
        let mut captured = 0;
        let mut exprs: Vec<Type> = Vec::new();
        let mut todo = vec![expr.clone()];
        while let Some(current) = todo.pop() {
            match &current {
                Type::Intersection(_) => {
                    todo.extend(self.direct_supertypes(&current).into_iter().rev());
                }
                Type::Class(_) => {
                    let t = self.capture(&current);
                    for arg in self.type_args(&t) {
                        if matches!(arg, Type::Captured(c) if !c.is_fresh())
                            && !origins[..captured].contains(arg)
                        {
                            origins.insert(0, arg.clone());
                            captured += 1;
                        }
                    }
                    exprs.insert(0, t);
                }
                Type::TypeVar(_) | Type::Captured(_) => {
                    let upper = self.skip_type_vars(&current);
                    if upper == current {
                        return None;
                    }
                    todo.push(upper);
                }
                _ => exprs.insert(0, current),
            }
        }
        let ic = InferenceContext::new(self);
        let vars: Vec<InferVar> = origins.iter().map(|_| ic.fresh_var(self)).collect();
        let undets: Vec<Type> = vars.iter().map(|&v| Type::Infer(v)).collect();
        let shared = match self.javac >= RENAMED_PARAMETERS_SINCE {
            true => captured,
            false => origins.len(),
        };
        for (i, origin) in origins.iter().enumerate() {
            let own = matches!(origin, Type::TypeVar(_));
            let (from, to) = match own {
                true => (&origins[..], &undets[..]),
                false => (&origins[..shared], &undets[..shared]),
            };
            let declared = self.subst_all(&self.get_bounds(origin), from, to);
            let (lower, kind) = match origin {
                Type::Captured(c) => (Some(self.subst(&c.lower, from, to)), VarKind::Captured),
                _ => (None, VarKind::Normal),
            };
            ic.add_var(self, vars[i], origin.clone(), declared, lower, kind, false);
        }
        for &v in &vars[..captured] {
            ic.set_normal(v);
        }
        let pattern = self.subst(&declared, &origins, &undets);
        let mut selectors = Vec::new();
        for e in &exprs {
            let Type::Class(c) = e else {
                continue;
            };
            if !has_any_params(e) {
                continue;
            }
            let sup = self.as_super(&pattern, c.class)?;
            let selector = self.subst(e, &origins[..shared], &undets[..shared]);
            if !self.is_same_type_in(&sup, &selector, &[&ic]) {
                return None;
            }
            selectors.push(selector);
        }
        ic.do_incorporation(self, &mut Warner::new()).ok()?;
        Some(PatternInference {
            ic,
            vars,
            captured,
            pattern,
            selectors,
        })
    }

    fn ecj_pattern_unresolved(&self, found: &PatternInference, pattern: ClassId) -> bool {
        let open = |v: InferVar| found.ic.filtered_bounds(v, BoundKind::Eq).is_empty();
        let linked = |a: InferVar, b: InferVar| {
            let same = |x, y| {
                let bounds = found.ic.bound_list(x, BoundKind::Eq);
                bounds.contains(&Type::Infer(y))
            };
            same(a, b) || same(b, a)
        };
        let (betas, alphas) = found.vars.split_at(found.captured);
        let own = all_params(&self.declared_type(pattern));
        let undets: Vec<Type> = alphas.iter().map(|&v| Type::Infer(v)).collect();
        found.selectors.iter().any(|selector| {
            let Type::Class(c) = selector else {
                return false;
            };
            let formals: Vec<Type> = self
                .own_type_params(c.class)
                .iter()
                .map(|v| Type::TypeVar(*v))
                .collect();
            c.args.iter().zip(&formals).any(|(arg, formal)| {
                let Type::Infer(beta) = arg else {
                    return false;
                };
                betas.contains(beta) && open(*beta) && {
                    let theirs = self.subst_all(&self.get_bounds(formal), &formals, &c.args);
                    alphas.iter().zip(&own).any(|(alpha, param)| {
                        linked(*alpha, *beta) && open(*alpha) && {
                            let ours = self.subst_all(&self.get_bounds(param), &own, &undets);
                            let known = found.ic.filtered_bounds(*alpha, BoundKind::Upper);
                            let others: Vec<Type> = undets
                                .iter()
                                .filter(|u| **u != Type::Infer(*alpha))
                                .cloned()
                                .collect();
                            let implied = |a: &Type| {
                                a.class_id().is_some_and(|class| {
                                    !contains_any(a, &others)
                                        && known.iter().any(|k| {
                                            !theirs.contains(k) && self.as_super(k, class).is_some()
                                        })
                                })
                            };
                            ours.iter()
                                .filter(|a| !implied(a))
                                .any(|a| theirs.iter().any(|b| self.bounds_clash(a, b)))
                        }
                    })
                }
            })
        })
    }

    fn ecj_lower_bound_misses(&self, expr: &Type, pattern: ClassId) -> bool {
        let own = all_params(&self.declared_type(pattern));
        let selector = match expr {
            Type::Intersection(_) => {
                let mut parts = self.direct_supertypes(expr).into_iter();
                return parts.any(|t| self.ecj_lower_bound_misses(&t, pattern));
            }
            Type::TypeVar(_) | Type::Captured(_) => {
                let upper = self.skip_type_vars(expr);
                return upper != *expr && self.ecj_lower_bound_misses(&upper, pattern);
            }
            Type::Class(c) => c,
            _ => return false,
        };
        let declared = self.declared_type(pattern);
        let Some(Type::Class(found)) = self.as_super(&declared, selector.class) else {
            return false;
        };
        let wildcard = |t: &Type| matches!(t, Type::Wildcard(_));
        found.args.iter().zip(&selector.args).any(|(formal, arg)| {
            let lower = match arg {
                Type::Wildcard(w) => match &**w {
                    Wildcard::Super(b) => b,
                    _ => return false,
                },
                Type::Captured(c) => match &c.wildcard {
                    Wildcard::Super(b) => b,
                    _ => return false,
                },
                _ => return false,
            };
            let Type::Class(formal) = formal else {
                return false;
            };
            let Some(Type::Class(lower)) = self.as_super(lower, formal.class) else {
                return false;
            };
            let mut formals = formal.args.iter().filter(|f| contains_any(f, &own));
            if lower.args.is_empty() {
                return formals.next().is_some();
            }
            formal.args.iter().zip(&lower.args).any(|(f, l)| {
                contains_any(f, &own)
                    && match f {
                        Type::Wildcard(f) => {
                            matches!(&**f, Wildcard::Super(_))
                                && matches!(l, Type::Wildcard(l)
                                    if !matches!(&**l, Wildcard::Super(_)))
                        }
                        _ => wildcard(l),
                    }
            })
        })
    }

    fn bounds_clash(&self, a: &Type, b: &Type) -> bool {
        let (Some(x), Some(y)) = (a.class_id(), b.class_id()) else {
            return false;
        };
        let (a, b) = match (self.as_super(a, y), self.as_super(b, x)) {
            (Some(a), _) => (a, b.clone()),
            (_, Some(b)) => (a.clone(), b),
            _ => return false,
        };
        has_any_params(&a) && has_any_params(&b) && a != b
    }

    pub fn upward(&self, t: &Type, vars: &[Type]) -> Type {
        TypeProjection {
            types: self,
            vars,
            seen: Vec::new(),
        }
        .project(t, Projection::Upwards)
    }
}

impl InferenceContext {
    fn set_normal(&self, v: InferVar) {
        if let Some(idx) = self.index(v) {
            self.vars.borrow_mut()[idx].kind = VarKind::Normal;
        }
    }

    fn instantiate_pattern_vars(&self, types: &Types, vars: &[InferVar]) -> IResult<Vec<Type>> {
        let undets: Vec<Type> = vars.iter().map(|&v| Type::Infer(v)).collect();
        let mut fresh = Vec::new();
        let mut todo = Vec::new();
        for &v in vars {
            if let Some(eq) = self.filtered_bounds(v, BoundKind::Eq).into_iter().next() {
                self.set_inst(v, eq);
                continue;
            }
            let uppers = self.bound_list(v, BoundKind::Upper);
            let lowers = self.origins(types, &self.bound_list(v, BoundKind::Lower));
            let lower = match lowers.len() {
                0 => Type::Null,
                1 => lowers[0].clone(),
                _ => types.lub(&lowers),
            };
            let recursive = uppers.iter().any(|u| contains_any(u, &undets));
            let upper = if recursive {
                types.bounds_to_upper(self.origins(types, &uppers))
            } else {
                types.glb_all(&uppers)
            };
            let var = CapturedType::unnamed(upper, lower);
            if recursive {
                todo.push((v, var.clone()));
            }
            fresh.push(Type::Captured(var.clone()));
            self.set_inst(v, Type::Captured(var));
        }
        for (v, var) in todo {
            let bounds = self.bound_list(v, BoundKind::Upper);
            let upper = types.glb_all(&self.as_inst_types(types, &bounds));
            if matches!(upper, Type::Error) {
                return Err(self.bound_error(types, v, BoundKind::Upper));
            }
            var.set_upper(upper);
        }
        Ok(fresh)
    }
}

impl TypeProjection<'_, '_> {
    fn project(&mut self, t: &Type, kind: Projection) -> Type {
        if !matches!(t, Type::Captured(_)) && !contains_any(t, self.vars) {
            return t.clone();
        }
        match t {
            Type::Captured(c) if self.vars.contains(t) => {
                if self.seen.contains(&c.id()) {
                    return match kind {
                        Projection::Upwards => self.types.object_type(),
                        Projection::Downwards => Type::Null,
                    };
                }
                self.seen.push(c.id());
                let bound = match kind {
                    Projection::Upwards => c.upper(),
                    Projection::Downwards => &c.lower,
                };
                let projected = self.project(bound, kind);
                self.seen.pop();
                projected
            }
            Type::Array(e) => match self.project(e, kind) {
                Type::Null => Type::Null,
                e => Type::array(e),
            },
            Type::Intersection(i) => {
                let components = i
                    .explicit_components()
                    .iter()
                    .map(|c| self.project(c, kind))
                    .collect();
                self.types.make_intersection(components)
            }
            Type::Class(c) => {
                let outer = c.outer.as_ref().map(|o| self.project(o, kind));
                let formals = self.types.own_type_params(c.class);
                let mut args = Vec::with_capacity(c.args.len());
                for (i, arg) in c.args.iter().enumerate() {
                    let bound = match formals.get(i) {
                        Some(&f) => self.types.type_var_upper(f),
                        None => self.types.object_type(),
                    };
                    let recursive = formals
                        .iter()
                        .any(|&f| contains_any(&bound, &[Type::TypeVar(f)]));
                    match self.project_argument(arg, &bound, recursive, kind) {
                        Type::Null => return Type::Null,
                        a => args.push(a),
                    }
                }
                Type::Class(Arc::new(ClassType {
                    class: c.class,
                    args: args.into_boxed_slice(),
                    outer,
                    union: false,
                }))
            }
            _ => t.clone(),
        }
    }

    fn project_argument(
        &mut self,
        arg: &Type,
        declared: &Type,
        recursive: bool,
        kind: Projection,
    ) -> Type {
        if !contains_any(arg, self.vars) {
            return arg.clone();
        }
        let wildcard = match arg {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => Wildcard::Unbounded,
                Wildcard::Extends(b) => match self.project(b, kind) {
                    Type::Null => return Type::Null,
                    b => Wildcard::Extends(b),
                },
                Wildcard::Super(b) => match self.project(b, kind.complement()) {
                    Type::Null => Wildcard::Unbounded,
                    b => Wildcard::Super(b),
                },
            },
            _ if kind == Projection::Downwards => return Type::Null,
            _ => {
                let upper = self.project(arg, Projection::Upwards);
                let lower = self.project(arg, Projection::Downwards);
                if !self.types.is_same_type(&upper, &self.types.object_type())
                    && (recursive || !self.types.is_subtype(declared, &upper))
                {
                    Wildcard::Extends(upper)
                } else if !matches!(lower, Type::Null) {
                    Wildcard::Super(lower)
                } else {
                    Wildcard::Unbounded
                }
            }
        };
        Type::Wildcard(Arc::new(wildcard))
    }
}

fn all_params(declared: &Type) -> Vec<Type> {
    let mut out = Vec::new();
    let mut levels = Vec::new();
    let mut current = Some(declared);
    while let Some(Type::Class(c)) = current {
        levels.push(&c.args);
        current = c.outer.as_ref();
    }
    for args in levels.into_iter().rev() {
        out.extend(args.iter().cloned());
    }
    out
}
