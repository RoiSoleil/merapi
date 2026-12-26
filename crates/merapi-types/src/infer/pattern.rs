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
        let pattern_type = self.subst(&declared, &origins, &undets);
        for e in &exprs {
            let Type::Class(c) = e else {
                continue;
            };
            if !has_any_params(e) {
                continue;
            }
            let sup = self.as_super(&pattern_type, c.class)?;
            if !self.is_same_type_in(
                &sup,
                &self.subst(e, &origins[..shared], &undets[..shared]),
                &[&ic],
            ) {
                return None;
            }
        }
        ic.do_incorporation(self, &mut Warner::new()).ok()?;
        let fresh = ic.instantiate_pattern_vars(self, &vars).ok()?;
        let substituted = ic.as_inst_type(self, &pattern_type);
        Some(self.upward(&substituted, &fresh))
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
