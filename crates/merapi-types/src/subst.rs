use std::sync::Arc;

use merapi_model::{ClassType, Type, TypeVarId, Wildcard};

use crate::types::Types;

impl Types<'_> {
    pub fn subst(&self, t: &Type, from: &[Type], to: &[Type]) -> Type {
        let (from, to) = align(from, to);
        if from.is_empty() {
            return t.clone();
        }
        self.subst_opt(t, from, to).unwrap_or_else(|| t.clone())
    }

    pub fn subst_all(&self, ts: &[Type], from: &[Type], to: &[Type]) -> Vec<Type> {
        ts.iter().map(|t| self.subst(t, from, to)).collect()
    }

    pub(crate) fn subst_type_var_bounds(
        &self,
        var: TypeVarId,
        from: &[Type],
        to: &[Type],
    ) -> Vec<Type> {
        match self.model.type_var_info(var) {
            Some(info) => {
                let mut out = Vec::with_capacity(
                    info.class_bound.is_some() as usize + info.interface_bounds.len(),
                );
                if let Some(first) = &info.class_bound {
                    out.push(self.subst(first, from, to));
                }
                for bound in info.interface_bounds.iter() {
                    out.push(self.subst(bound, from, to));
                }
                if out.is_empty() {
                    out.push(self.object_type());
                }
                out
            }
            None => vec![self.object_type()],
        }
    }

    pub(crate) fn subst_opt(&self, t: &Type, from: &[Type], to: &[Type]) -> Option<Type> {
        match t {
            Type::TypeVar(v) => from
                .iter()
                .position(|f| matches!(f, Type::TypeVar(u) if u == v))
                .and_then(|i| {
                    (!matches!(to[i], Type::TypeVar(u) if u == *v)).then(|| to[i].clone())
                }),
            Type::Infer(v) => from
                .iter()
                .position(|f| matches!(f, Type::Infer(u) if u == v))
                .and_then(|i| (!matches!(to[i], Type::Infer(u) if u == *v)).then(|| to[i].clone())),
            Type::Captured(c) => from
                .iter()
                .position(|f| matches!(f, Type::Captured(x) if x.id() == c.id()))
                .map(|i| to[i].clone()),
            Type::Class(c) => {
                if c.args.is_empty() && c.outer.is_none() {
                    return None;
                }
                let outer = c.outer.as_ref().and_then(|o| self.subst_opt(o, from, to));
                let mut args: Option<Vec<Type>> = None;
                for (i, a) in c.args.iter().enumerate() {
                    if let Some(n) = self.subst_opt(a, from, to) {
                        let v = args.get_or_insert_with(|| {
                            let mut v = Vec::with_capacity(c.args.len());
                            v.extend(c.args[..i].iter().cloned());
                            v
                        });
                        v.push(n);
                    } else if let Some(v) = args.as_mut() {
                        v.push(a.clone());
                    }
                }
                if outer.is_none() && args.is_none() {
                    return None;
                }
                Some(Type::Class(Arc::new(ClassType {
                    class: c.class,
                    args: args
                        .map(Vec::into_boxed_slice)
                        .unwrap_or_else(|| c.args.clone()),
                    outer: outer.or_else(|| c.outer.clone()),
                    union: false,
                })))
            }
            Type::Array(e) => self.subst_opt(e, from, to).map(Type::array),
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => None,
                Wildcard::Extends(b) => {
                    let nb = self.subst_opt(b, from, to)?;
                    let nb = match &nb {
                        Type::Wildcard(inner) if !matches!(**inner, Wildcard::Super(_)) => {
                            self.wild_upper_bound(&nb)
                        }
                        _ => nb,
                    };
                    Some(Type::Wildcard(Arc::new(Wildcard::Extends(nb))))
                }
                Wildcard::Super(b) => {
                    let nb = self.subst_opt(b, from, to)?;
                    Some(Type::Wildcard(Arc::new(Wildcard::Super(nb))))
                }
            },
            Type::Intersection(i) => {
                let mut comps: Option<Vec<Type>> = None;
                for (n, c) in i.components.iter().enumerate() {
                    if let Some(replaced) = self.subst_opt(c, from, to) {
                        let out = comps.get_or_insert_with(|| {
                            let mut out = Vec::with_capacity(i.components.len());
                            out.extend(i.components[..n].iter().cloned());
                            out
                        });
                        out.push(replaced);
                    } else if let Some(out) = comps.as_mut() {
                        out.push(c.clone());
                    }
                }
                comps.map(|comps| Type::intersection(comps, i.all_interfaces))
            }
            _ => None,
        }
    }

    pub(crate) fn subst_tvar_opt(
        &self,
        t: &Type,
        from: &[TypeVarId],
        to: &[TypeVarId],
    ) -> Option<Type> {
        let (from, to) = if from.len() > to.len() {
            (&from[from.len() - to.len()..], to)
        } else {
            (from, &to[to.len() - from.len()..])
        };
        if from.is_empty() {
            return None;
        }
        match t {
            Type::TypeVar(v) => from
                .iter()
                .position(|u| u == v)
                .and_then(|i| (to[i] != *v).then(|| Type::TypeVar(to[i]))),
            Type::Class(c) => {
                if c.args.is_empty() && c.outer.is_none() {
                    return None;
                }
                let outer = c
                    .outer
                    .as_ref()
                    .and_then(|o| self.subst_tvar_opt(o, from, to));
                let mut args: Option<Vec<Type>> = None;
                for (i, a) in c.args.iter().enumerate() {
                    if let Some(n) = self.subst_tvar_opt(a, from, to) {
                        let v = args.get_or_insert_with(|| {
                            let mut v = Vec::with_capacity(c.args.len());
                            v.extend(c.args[..i].iter().cloned());
                            v
                        });
                        v.push(n);
                    } else if let Some(v) = args.as_mut() {
                        v.push(a.clone());
                    }
                }
                if outer.is_none() && args.is_none() {
                    return None;
                }
                Some(Type::Class(Arc::new(ClassType {
                    class: c.class,
                    args: args
                        .map(Vec::into_boxed_slice)
                        .unwrap_or_else(|| c.args.clone()),
                    outer: outer.or_else(|| c.outer.clone()),
                    union: false,
                })))
            }
            Type::Array(e) => self.subst_tvar_opt(e, from, to).map(Type::array),
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => None,
                Wildcard::Extends(b) => {
                    let nb = self.subst_tvar_opt(b, from, to)?;
                    let nb = match &nb {
                        Type::Wildcard(inner) if !matches!(**inner, Wildcard::Super(_)) => {
                            self.wild_upper_bound(&nb)
                        }
                        _ => nb,
                    };
                    Some(Type::Wildcard(Arc::new(Wildcard::Extends(nb))))
                }
                Wildcard::Super(b) => {
                    let nb = self.subst_tvar_opt(b, from, to)?;
                    Some(Type::Wildcard(Arc::new(Wildcard::Super(nb))))
                }
            },
            Type::Intersection(i) => {
                let mut comps: Option<Vec<Type>> = None;
                for (n, c) in i.components.iter().enumerate() {
                    if let Some(replaced) = self.subst_tvar_opt(c, from, to) {
                        let out = comps.get_or_insert_with(|| {
                            let mut out = Vec::with_capacity(i.components.len());
                            out.extend(i.components[..n].iter().cloned());
                            out
                        });
                        out.push(replaced);
                    } else if let Some(out) = comps.as_mut() {
                        out.push(c.clone());
                    }
                }
                comps.map(|comps| Type::intersection(comps, i.all_interfaces))
            }
            _ => None,
        }
    }

    pub(crate) fn subst_tvars(&self, t: &Type, from: &[TypeVarId], to: &[TypeVarId]) -> Type {
        self.subst_tvar_opt(t, from, to)
            .unwrap_or_else(|| t.clone())
    }
}

pub(crate) fn align<'a>(from: &'a [Type], to: &'a [Type]) -> (&'a [Type], &'a [Type]) {
    if from.len() > to.len() {
        (&from[from.len() - to.len()..], to)
    } else {
        (from, &to[to.len() - from.len()..])
    }
}
