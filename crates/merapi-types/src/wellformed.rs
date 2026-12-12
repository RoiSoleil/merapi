use merapi_model::{ClassId, ClassSource, Type, Wildcard};

use crate::types::Types;
use crate::warn::Warner;

impl Types<'_> {
    pub fn first_incompatible_type_arg(&self, t: &Type) -> Option<usize> {
        let Type::Class(c) = t else {
            return None;
        };
        let formals = self.formals(c.class);
        let actuals = self.allparams(t);
        let own = self.own_type_params(c.class);
        let bounds: Vec<Type> = own
            .iter()
            .map(|&v| self.subst(&self.type_var_upper(v), &formals, &actuals))
            .collect();
        let declared_binary = is_binary_origin(self.model(), c.class);
        for (i, (actual, bound)) in c.args.iter().zip(bounds.iter()).enumerate() {
            if self.is_type_arg_erroneous(actual)
                || self.declared_bound_source_erroneous(
                    &self.type_var_upper(own[i]),
                    &formals,
                    &actuals,
                    declared_binary,
                )
            {
                continue;
            }
            if !self.check_extends(actual, bound) {
                return Some(i);
            }
        }
        self.first_erroneous_capture(t, &bounds)
    }

    pub fn first_erroneous_capture(&self, t: &Type, bounds: &[Type]) -> Option<usize> {
        let Type::Class(c) = t else {
            return None;
        };
        if !c.args.iter().any(|a| matches!(a, Type::Wildcard(_))) {
            return None;
        }
        let Type::Class(cap) = self.capture(t) else {
            return None;
        };
        let formals = self.formals(c.class);
        let actuals = self.allparams(t);
        let own = self.own_type_params(c.class);
        let declared_binary = is_binary_origin(self.model(), c.class);
        cap.args
            .iter()
            .zip(bounds.iter())
            .zip(c.args.iter())
            .enumerate()
            .find_map(|(i, ((arg, _bound), actual))| {
                let bound_erroneous = own.get(i).is_some_and(|&v| {
                    self.declared_bound_source_erroneous(
                        &self.type_var_upper(v),
                        &formals,
                        &actuals,
                        declared_binary,
                    )
                });
                (matches!(arg, Type::Captured(cv) if self.is_erroneous(cv.upper()))
                    && !bound_erroneous
                    && !self.is_type_arg_erroneous(actual))
                .then_some(i)
            })
    }

    pub fn declared_bound_source_erroneous(
        &self,
        declared: &Type,
        formals: &[Type],
        actuals: &[Type],
        declared_binary: bool,
    ) -> bool {
        match declared {
            Type::Error => true,
            Type::Class(c) => {
                if is_unresolved_class(self.model(), c.class) {
                    return !declared_binary;
                }
                c.args.iter().any(|a| {
                    self.declared_bound_source_erroneous(a, formals, actuals, declared_binary)
                }) || c.outer.as_ref().is_some_and(|o| {
                    self.declared_bound_source_erroneous(o, formals, actuals, declared_binary)
                })
            }
            Type::Array(e) => {
                self.declared_bound_source_erroneous(e, formals, actuals, declared_binary)
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => false,
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    self.declared_bound_source_erroneous(b, formals, actuals, declared_binary)
                }
            },
            Type::Intersection(i) => {
                i.components.len() <= 1
                    && i.components.iter().any(|c| {
                        self.declared_bound_source_erroneous(c, formals, actuals, declared_binary)
                    })
            }
            Type::TypeVar(v) => match formals
                .iter()
                .position(|f| matches!(f, Type::TypeVar(x) if x == v))
            {
                Some(i) => actuals
                    .get(i)
                    .is_some_and(|a| self.is_actual_source_erroneous(a)),
                None => self.is_actual_source_erroneous(declared),
            },
            Type::Captured(_) => self.is_actual_source_erroneous(declared),
            _ => false,
        }
    }

    fn is_actual_source_erroneous(&self, t: &Type) -> bool {
        self.actual_source_erroneous_inner(t, &mut Vec::new(), &mut Vec::new())
    }

    fn actual_source_erroneous_inner(
        &self,
        t: &Type,
        vars: &mut Vec<merapi_model::TypeVarId>,
        caps: &mut Vec<u64>,
    ) -> bool {
        match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => false,
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    self.actual_source_erroneous_inner(b, vars, caps)
                }
            },
            Type::TypeVar(v) => {
                if self
                    .model()
                    .type_var_info(*v)
                    .is_some_and(|info| info.bound_diagnosed)
                {
                    return true;
                }
                if vars.contains(v) {
                    return false;
                }
                vars.push(*v);
                self.type_var_bounds(*v)
                    .iter()
                    .any(|b| self.actual_source_erroneous_inner(b, vars, caps))
            }
            Type::Captured(c) => {
                if caps.contains(&c.id()) {
                    return false;
                }
                caps.push(c.id());
                self.actual_source_erroneous_inner(c.upper(), vars, caps)
                    || self.actual_source_erroneous_inner(&c.lower, vars, caps)
            }
            Type::Array(e) => self.actual_source_erroneous_inner(e, vars, caps),
            Type::Intersection(i) => i
                .components
                .iter()
                .any(|c| self.actual_source_erroneous_inner(c, vars, caps)),
            _ => self.is_erroneous(t),
        }
    }

    fn is_type_arg_erroneous(&self, t: &Type) -> bool {
        match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => false,
                Wildcard::Extends(b) | Wildcard::Super(b) => self.is_type_arg_erroneous(b),
            },
            Type::TypeVar(v) => {
                self.model()
                    .type_var_info(*v)
                    .is_some_and(|info| info.bound_diagnosed)
                    || self.is_type_arg_erroneous(&self.type_var_upper(*v))
            }
            Type::Captured(c) => {
                self.is_type_arg_erroneous(c.upper()) || self.is_type_arg_erroneous(&c.lower)
            }
            _ => self.is_erroneous(t),
        }
    }

    fn is_erroneous(&self, t: &Type) -> bool {
        crate::types::mentions(t, &mut |x| {
            matches!(x, Type::Error)
                || matches!(x, Type::Class(c) if is_unresolved_class(self.model(), c.class))
        })
    }

    pub fn check_extends(&self, a: &Type, bound: &Type) -> bool {
        match a {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => true,
                Wildcard::Extends(_) => {
                    let mut w = Warner::new();
                    self.is_castable(bound, &self.wild_upper_bound(a), &mut w)
                }
                Wildcard::Super(_) => !self.not_soft_subtype(&self.wild_lower_bound(a), bound),
            },
            _ => {
                let a = self.cvar_upper_bound(a);
                self.is_subtype(&a, bound)
            }
        }
    }
}

fn is_unresolved_class(model: &merapi_model::Model, class: ClassId) -> bool {
    matches!(model.source(class), ClassSource::Missing)
        && !model.source_requested(model.class_name(class).as_str())
}

fn is_binary_origin(model: &merapi_model::Model, class: ClassId) -> bool {
    matches!(
        model.source(class),
        ClassSource::ClassPath(_) | ClassSource::Bytes(_) | ClassSource::Platform
    )
}
