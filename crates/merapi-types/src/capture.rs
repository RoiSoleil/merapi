use std::sync::Arc;

use merapi_model::{CapturedType, ClassType, Type, Wildcard};

use crate::types::Types;

impl Types<'_> {
    pub fn capture(&self, t: &Type) -> Type {
        let Type::Class(c) = t else {
            return t.clone();
        };
        let mut current = t.clone();
        if let Some(outer) = &c.outer {
            let captured_outer = self.capture(outer);
            if &captured_outer != outer {
                current = Type::Class(Arc::new(ClassType {
                    class: c.class,
                    args: c.args.clone(),
                    outer: Some(captured_outer),
                }));
            }
        }
        let Type::Class(cls) = &current else {
            return current;
        };
        if cls.args.is_empty() || !cls.args.iter().any(|a| matches!(a, Type::Wildcard(_))) {
            return current;
        }
        if self.is_raw(&current) {
            return current;
        }
        let formals = self.own_type_params(cls.class);
        if formals.len() != cls.args.len() {
            return self.erasure(&current);
        }
        let a: Vec<Type> = formals.iter().map(|&v| Type::TypeVar(v)).collect();
        let mut s: Vec<Type> = Vec::with_capacity(cls.args.len());
        let mut caps: Vec<Option<Arc<CapturedType>>> = Vec::with_capacity(cls.args.len());
        for (i, arg) in cls.args.iter().enumerate() {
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
        Type::Class(Arc::new(ClassType {
            class: cls.class,
            args: s.into_boxed_slice(),
            outer: cls.outer.clone(),
        }))
    }

    pub fn capture_all(&self, ts: &[Type]) -> Vec<Type> {
        ts.iter().map(|t| self.capture(t)).collect()
    }

    pub fn recapture(&self, t: &Type) -> Type {
        self.capture(&self.uncapture(t))
    }

    fn uncapture(&self, t: &Type) -> Type {
        let Type::Class(c) = t else {
            return t.clone();
        };
        let outer = c.outer.as_ref().map(|o| self.uncapture(o));
        let args: Vec<Type> = c
            .args
            .iter()
            .map(|a| match a {
                Type::Captured(cap) if !cap.is_fresh() => {
                    Type::Wildcard(Arc::new(cap.wildcard.clone()))
                }
                _ => a.clone(),
            })
            .collect();
        Type::Class(Arc::new(ClassType {
            class: c.class,
            args: args.into_boxed_slice(),
            outer,
        }))
    }

    pub fn is_captured(&self, t: &Type) -> bool {
        matches!(t, Type::Captured(c) if !c.is_fresh())
    }
}
