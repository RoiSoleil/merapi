use merapi_model::{Type, Wildcard};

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
        for (i, (actual, bound)) in c.args.iter().zip(bounds.iter()).enumerate() {
            if self.is_type_arg_erroneous(actual) || is_erroneous(bound) {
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
        cap.args
            .iter()
            .zip(bounds.iter())
            .zip(c.args.iter())
            .position(|((arg, bound), actual)| {
                matches!(arg, Type::Captured(cv) if matches!(cv.upper(), Type::Error))
                    && !is_erroneous(bound)
                    && !self.is_type_arg_erroneous(actual)
            })
    }

    fn is_type_arg_erroneous(&self, t: &Type) -> bool {
        match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => false,
                Wildcard::Extends(b) | Wildcard::Super(b) => self.is_type_arg_erroneous(b),
            },
            Type::TypeVar(v) => self.is_type_arg_erroneous(&self.type_var_upper(*v)),
            Type::Captured(c) => {
                self.is_type_arg_erroneous(c.upper()) || self.is_type_arg_erroneous(&c.lower)
            }
            _ => is_erroneous(t),
        }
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

fn is_erroneous(t: &Type) -> bool {
    crate::types::mentions(t, &mut |x| matches!(x, Type::Error))
}
