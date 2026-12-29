use std::collections::HashMap;
use std::sync::Arc;

use merapi_model::{CapturedType, ClassType, IntersectionType, Type, Wildcard};

use crate::types::Types;

impl Types<'_> {
    pub fn capture(&self, t: &Type) -> Type {
        self.capture_opt(t).unwrap_or_else(|| t.clone())
    }

    pub(crate) fn capture_opt(&self, t: &Type) -> Option<Type> {
        let Type::Class(c) = t else {
            return None;
        };
        let mut outer_change: Option<Type> = None;
        if let Some(outer) = &c.outer {
            let captured_outer = self.capture(outer);
            if !captured_outer.exact_eq(outer) {
                outer_change = Some(captured_outer);
            }
        }
        if c.args.is_empty() || !c.args.iter().any(|a| matches!(a, Type::Wildcard(_))) {
            let outer = outer_change?;
            return Some(Type::Class(Arc::new(ClassType {
                class: c.class,
                args: c.args.clone(),
                outer: Some(outer),
                union: false,
            })));
        }
        let formals = self.own_type_params(c.class);
        if formals.len() != c.args.len() {
            return Some(self.erasure(t));
        }
        let a: Vec<Type> = formals.iter().map(|&v| Type::TypeVar(v)).collect();
        let mut s: Vec<Type> = Vec::with_capacity(c.args.len());
        let mut caps: Vec<Option<Arc<CapturedType>>> = Vec::with_capacity(c.args.len());
        for (i, arg) in c.args.iter().enumerate() {
            match arg {
                Type::Wildcard(w) => {
                    let initial = match &**w {
                        Wildcard::Extends(b) => b.clone(),
                        _ => self.object_type(),
                    };
                    let lower = match &**w {
                        Wildcard::Super(b) => b.clone(),
                        _ => Type::Null,
                    };
                    let cap = CapturedType::new((**w).clone(), Some(formals[i]), initial, lower);
                    s.push(Type::Captured(cap.clone()));
                    caps.push(Some(cap));
                }
                _ => {
                    s.push(arg.clone());
                    caps.push(None);
                }
            }
        }
        for (i, cap) in caps.iter().enumerate() {
            let Some(cap) = cap else {
                continue;
            };
            let ui = self.type_var_upper(formals[i]);
            let substituted = self.subst(&ui, &a, &s);
            let upper = match &cap.wildcard {
                Wildcard::Extends(b) => self.glb(b, &substituted),
                _ => substituted,
            };
            cap.set_upper(upper.clone());
            if !matches!(upper, Type::Error)
                && !matches!(cap.lower, Type::Error)
                && self.is_same_type(&upper, &cap.lower)
            {
                s[i] = upper;
            }
        }
        let outer = outer_change.or_else(|| c.outer.clone());
        Some(Type::Class(Arc::new(ClassType {
            class: c.class,
            args: s.into_boxed_slice(),
            outer,
            union: false,
        })))
    }

    pub fn capture_all(&self, ts: &[Type]) -> Vec<Type> {
        ts.iter().map(|t| self.capture(t)).collect()
    }

    pub fn recapture(&self, t: &Type) -> Type {
        let mut fresh: HashMap<u64, Arc<CapturedType>> = HashMap::new();
        let remapped = self.recapture_type(t, &mut fresh);
        self.capture(&remapped)
    }

    fn recapture_type(&self, t: &Type, fresh: &mut HashMap<u64, Arc<CapturedType>>) -> Type {
        match t {
            Type::Class(c) => {
                let outer = c.outer.as_ref().map(|o| self.recapture_type(o, fresh));
                let args: Vec<Type> = c
                    .args
                    .iter()
                    .map(|a| self.recapture_type(a, fresh))
                    .collect();
                Type::Class(Arc::new(ClassType {
                    class: c.class,
                    args: args.into_boxed_slice(),
                    outer,
                    union: false,
                }))
            }
            Type::Array(e) => Type::Array(Arc::new(self.recapture_type(e, fresh))),
            Type::Intersection(i) => {
                let components: Vec<Type> = i
                    .components
                    .iter()
                    .map(|c| self.recapture_type(c, fresh))
                    .collect();
                Type::Intersection(Arc::new(IntersectionType {
                    components: components.into_boxed_slice(),
                    all_interfaces: i.all_interfaces,
                }))
            }
            Type::Wildcard(w) => Type::Wildcard(Arc::new(match &**w {
                Wildcard::Unbounded => Wildcard::Unbounded,
                Wildcard::Extends(b) => Wildcard::Extends(self.recapture_type(b, fresh)),
                Wildcard::Super(b) => Wildcard::Super(self.recapture_type(b, fresh)),
            })),
            Type::Captured(cap) if !cap.is_fresh() => self.recapture_captured(cap, fresh),
            _ => t.clone(),
        }
    }

    fn recapture_captured(
        &self,
        cap: &Arc<CapturedType>,
        fresh: &mut HashMap<u64, Arc<CapturedType>>,
    ) -> Type {
        if let Some(existing) = fresh.get(&cap.id()) {
            return Type::Captured(existing.clone());
        }
        let wildcard = match &cap.wildcard {
            Wildcard::Unbounded => Wildcard::Unbounded,
            Wildcard::Extends(b) => Wildcard::Extends(self.recapture_type(b, fresh)),
            Wildcard::Super(b) => Wildcard::Super(self.recapture_type(b, fresh)),
        };
        let lower_src = cap.lower.clone();
        let lower = self.recapture_type(&lower_src, fresh);
        let upper_src = cap.upper().clone();
        let new_cap = CapturedType::new(wildcard, cap.formal, upper_src.clone(), lower);
        fresh.insert(cap.id(), new_cap.clone());
        let upper = self.recapture_type(&upper_src, fresh);
        new_cap.set_upper(upper);
        Type::Captured(new_cap)
    }

    pub fn is_captured(&self, t: &Type) -> bool {
        matches!(t, Type::Captured(c) if !c.is_fresh())
    }
}
