use std::sync::Arc;

use merapi_model::{ClassId, Flags, Model, Type, TypeVarId, Wildcard};
use merapi_span::Symbol;

use crate::types::{Types, prim_widens};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Conversion {
    Ok,
    Unchecked,
    No,
}

pub trait TypeOps {
    fn type_params(&self, class: ClassId) -> &[TypeVarId];
    fn this_type(&self, class: ClassId) -> Type;
    fn is_generic(&self, class: ClassId) -> bool;
    fn is_raw(&self, t: &Type) -> bool;
    fn subst(&self, t: &Type, from: &[TypeVarId], to: &[Type]) -> Type;
    fn as_super(&self, t: &Type, class: ClassId) -> Option<Type>;
    fn member_type(&self, site: &Type, owner: ClassId, t: &Type) -> Type;
    fn upper_bound(&self, t: &Type) -> Type;
    fn is_subtype(&self, s: &Type, t: &Type) -> bool;
    fn is_subtype_unchecked(&self, s: &Type, t: &Type) -> Conversion;
    fn is_same_type(&self, s: &Type, t: &Type) -> bool;
    fn contains_type(&self, t: &Type, s: &Type) -> bool;
    fn is_castable(&self, s: &Type, t: &Type) -> Conversion;
    fn is_reifiable(&self, t: &Type) -> bool;
    fn type_var_bounds(&self, v: TypeVarId) -> Vec<Type>;
    fn member_erasure(&self, origin: ClassId, owner: ClassId, t: &Type) -> Type;

    fn method_member_erasures(
        &self,
        origin: ClassId,
        owner: ClassId,
        tvars: &[TypeVarId],
        members: &[&Type],
    ) -> Vec<Type> {
        if origin == owner || tvars.is_empty() {
            return members
                .iter()
                .map(|m| self.member_erasure(origin, owner, m))
                .collect();
        }
        let to: Vec<Type> = tvars
            .iter()
            .map(|&v| match self.type_var_bounds(v).first() {
                Some(b) => self.member_erasure(origin, owner, b),
                None => self.member_erasure(origin, owner, &Type::TypeVar(v)),
            })
            .collect();
        members
            .iter()
            .map(|m| self.member_erasure(origin, owner, &self.subst(m, tvars, &to)))
            .collect()
    }
}

pub(crate) fn mentions(t: &Type, vars: &[TypeVarId]) -> bool {
    match t {
        Type::TypeVar(v) => vars.contains(v),
        Type::Class(c) => {
            c.args.iter().any(|a| mentions(a, vars))
                || c.outer.as_ref().is_some_and(|o| mentions(o, vars))
        }
        Type::Array(c) => mentions(c, vars),
        Type::Wildcard(w) => match &**w {
            Wildcard::Unbounded => false,
            Wildcard::Extends(b) | Wildcard::Super(b) => mentions(b, vars),
        },
        _ => false,
    }
}

fn wildcard(w: Wildcard) -> Type {
    Type::Wildcard(Arc::new(w))
}

impl Types<'_> {
    fn object(&self) -> Type {
        Type::class(self.syms.object)
    }

    fn normalize_wildcard(&self, w: Wildcard) -> Type {
        match w {
            Wildcard::Extends(Type::Wildcard(inner)) => match &*inner {
                Wildcard::Extends(b) => wildcard(Wildcard::Extends(b.clone())),
                _ => wildcard(Wildcard::Unbounded),
            },
            Wildcard::Super(Type::Wildcard(inner)) => match &*inner {
                Wildcard::Extends(b) | Wildcard::Super(b) => wildcard(Wildcard::Super(b.clone())),
                Wildcard::Unbounded => wildcard(Wildcard::Super(self.object())),
            },
            other => wildcard(other),
        }
    }

    fn subst_inner(&self, t: &Type, from: &[TypeVarId], to: &[Type]) -> Type {
        match t {
            Type::TypeVar(v) => match from.iter().position(|f| f == v) {
                Some(i) => to.get(i).cloned().unwrap_or(Type::Error),
                None => t.clone(),
            },
            Type::Class(c) => {
                if !mentions(t, from) {
                    return t.clone();
                }
                let args = c
                    .args
                    .iter()
                    .map(|a| self.subst_inner(a, from, to))
                    .collect();
                let outer = c.outer.as_ref().map(|o| self.subst_inner(o, from, to));
                Type::parameterized(c.class, args, outer)
            }
            Type::Array(component) => {
                if !mentions(component, from) {
                    return t.clone();
                }
                match self.subst_inner(component, from, to) {
                    Type::Wildcard(w) => Type::array(match &*w {
                        Wildcard::Extends(b) => b.clone(),
                        _ => self.object(),
                    }),
                    other => Type::array(other),
                }
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => t.clone(),
                Wildcard::Extends(b) => {
                    if !mentions(b, from) {
                        return t.clone();
                    }
                    self.normalize_wildcard(Wildcard::Extends(self.subst_inner(b, from, to)))
                }
                Wildcard::Super(b) => {
                    if !mentions(b, from) {
                        return t.clone();
                    }
                    self.normalize_wildcard(Wildcard::Super(self.subst_inner(b, from, to)))
                }
            },
            _ => t.clone(),
        }
    }

    pub(crate) fn with_enclosing(
        &self,
        c: &merapi_model::ClassType,
        info: &merapi_model::ClassInfo,
        outer: &Type,
    ) -> (Vec<TypeVarId>, Vec<Type>) {
        let mut from = Vec::new();
        let mut to = Vec::new();
        if !c.args.is_empty() {
            from.extend_from_slice(&info.type_params);
            to.extend_from_slice(&c.args);
        }
        let mut outer = Some(outer);
        while let Some(Type::Class(o)) = outer {
            if let Ok(info) = self.model.complete(o.class)
                && info.type_params.len() == o.args.len()
            {
                from.extend_from_slice(&info.type_params);
                to.extend_from_slice(&o.args);
            }
            outer = o.outer.as_ref();
        }
        (from, to)
    }

    fn as_super_depth(&self, t: &Type, class: ClassId, depth: u32) -> Option<Type> {
        if depth > 64 {
            return None;
        }
        match t {
            Type::Class(c) => {
                if c.class == class {
                    return Some(t.clone());
                }
                let info = self.model.complete(c.class).ok()?;
                let raw = c.args.is_empty() && !info.type_params.is_empty();
                let enclosing = c.outer.as_ref().filter(|_| !raw);
                let enclosing = enclosing.map(|outer| self.with_enclosing(c, info, outer));
                let (from, to) = match &enclosing {
                    Some((from, to)) => (from.as_slice(), to.as_slice()),
                    None if c.args.is_empty() => Default::default(),
                    None => (&*info.type_params, &*c.args),
                };
                let supers = info.superclass.iter().chain(info.interfaces.iter());
                for st in supers {
                    let st = if raw {
                        st.erasure(self.model)
                    } else if from.is_empty() {
                        st.clone()
                    } else {
                        self.subst_inner(st, from, to)
                    };
                    if let Some(found) = self.as_super_depth(&st, class, depth + 1) {
                        return Some(found);
                    }
                }
                if class == self.syms.object {
                    return Some(self.object());
                }
                None
            }
            Type::TypeVar(v) => {
                let bounds = self.type_var_bounds(*v);
                if bounds.is_empty() {
                    return self.as_super_depth(&self.object(), class, depth + 1);
                }
                bounds
                    .iter()
                    .find_map(|b| self.as_super_depth(b, class, depth + 1))
            }
            Type::Array(_) => {
                let syms = self.syms;
                (class == syms.object || class == syms.cloneable || class == syms.serializable)
                    .then(|| Type::class(class))
            }
            Type::Wildcard(_) => self.as_super_depth(&self.upper_bound(t), class, depth + 1),
            _ => None,
        }
    }

    fn is_subtype_depth(&self, s: &Type, t: &Type, depth: u32) -> bool {
        if depth > 64 {
            return false;
        }
        match (s, t) {
            (Type::Error, _) | (_, Type::Error) => true,
            (Type::Primitive(a), Type::Primitive(b)) => prim_widens(*a, *b),
            (Type::Null, t) => t.is_reference() || matches!(t, Type::Wildcard(_)),
            (Type::Primitive(_), _) | (_, Type::Primitive(_)) => false,
            (Type::Void, _) | (_, Type::Void) => s == t,
            (_, Type::Class(c)) if c.class == self.syms.object && c.args.is_empty() => true,
            (_, Type::Wildcard(w)) => match &**w {
                Wildcard::Super(l) => self.is_subtype_depth(s, l, depth + 1),
                _ => s == t,
            },
            (Type::TypeVar(a), Type::TypeVar(b)) if a == b => true,
            (Type::TypeVar(v), _) => {
                let bounds = self.type_var_bounds(*v);
                if bounds.is_empty() {
                    return self.is_subtype_depth(&self.object(), t, depth + 1);
                }
                bounds
                    .iter()
                    .any(|b| self.is_subtype_depth(b, t, depth + 1))
            }
            (Type::Wildcard(_), _) => self.is_subtype_depth(&self.upper_bound(s), t, depth + 1),
            (_, Type::TypeVar(_)) => false,
            (Type::Class(a), Type::Class(b)) => {
                if b.args.is_empty() {
                    return self.is_subclass(a.class, b.class);
                }
                let Some(sup) = self.as_super_depth(s, b.class, depth + 1) else {
                    return false;
                };
                let Type::Class(sup) = &sup else {
                    return false;
                };
                if sup.args.len() != b.args.len() {
                    return false;
                }
                b.args
                    .iter()
                    .zip(sup.args.iter())
                    .all(|(ta, sa)| self.contains_depth(ta, sa, depth + 1))
            }
            (Type::Array(a), Type::Array(b)) => match (&**a, &**b) {
                (Type::Primitive(x), Type::Primitive(y)) => x == y,
                (Type::Primitive(_), _) | (_, Type::Primitive(_)) => false,
                (x, y) => self.is_subtype_depth(x, y, depth + 1),
            },
            (Type::Array(_), Type::Class(b)) => {
                b.args.is_empty()
                    && (b.class == self.syms.cloneable || b.class == self.syms.serializable)
            }
            _ => s == t,
        }
    }

    fn contains_depth(&self, t: &Type, s: &Type, depth: u32) -> bool {
        match t {
            Type::Error => true,
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => true,
                Wildcard::Extends(u) => {
                    let upper = self.upper_bound(s);
                    self.is_subtype_depth(&upper, u, depth + 1)
                }
                Wildcard::Super(l) => match s {
                    Type::Wildcard(sw) => match &**sw {
                        Wildcard::Super(m) => self.is_subtype_depth(l, m, depth + 1),
                        _ => false,
                    },
                    other => self.is_subtype_depth(l, other, depth + 1),
                },
            },
            _ => !matches!(s, Type::Wildcard(_)) && self.is_same_type(t, s),
        }
    }

    fn provably_distinct(&self, a: &Type, b: &Type) -> bool {
        let concrete = |t: &Type| matches!(t, Type::Class(_) | Type::Array(_) | Type::Primitive(_));
        concrete(a) && concrete(b) && !self.is_same_type(a, b)
    }

    fn args_conflict(&self, s: &Type, t: &Type) -> bool {
        let (Some(sc), Some(tc)) = (s.as_class(), t.as_class()) else {
            return false;
        };
        if sc.args.is_empty() || tc.args.is_empty() {
            return false;
        }
        let check = |sub: &Type, sup: &merapi_model::ClassType| -> bool {
            match self.as_super(sub, sup.class) {
                Some(Type::Class(a)) if a.args.len() == sup.args.len() => a
                    .args
                    .iter()
                    .zip(sup.args.iter())
                    .any(|(x, y)| self.provably_distinct(x, y)),
                _ => false,
            }
        };
        if self.is_subclass(tc.class, sc.class) {
            check(t, sc)
        } else if self.is_subclass(sc.class, tc.class) {
            check(s, tc)
        } else {
            false
        }
    }
}

impl TypeOps for Types<'_> {
    fn type_params(&self, class: ClassId) -> &[TypeVarId] {
        if let Some(mt) = self.mt {
            return mt.own_type_params(class);
        }
        match self.model.complete(class) {
            Ok(info) => &info.type_params,
            Err(_) => &[],
        }
    }

    fn this_type(&self, class: ClassId) -> Type {
        if let Some(mt) = self.mt {
            return mt.declared_type(class);
        }
        let params = self.type_params(class);
        if params.is_empty() {
            Type::class(class)
        } else {
            Type::parameterized(
                class,
                params.iter().map(|v| Type::TypeVar(*v)).collect(),
                None,
            )
        }
    }

    fn is_generic(&self, class: ClassId) -> bool {
        if let Some(mt) = self.mt {
            return mt.is_generic(class);
        }
        !self.type_params(class).is_empty()
    }

    fn is_raw(&self, t: &Type) -> bool {
        if let Some(mt) = self.mt {
            return mt.is_raw(t);
        }
        match t {
            Type::Class(c) => c.args.is_empty() && self.is_generic(c.class),
            Type::Array(c) => self.is_raw(c),
            _ => false,
        }
    }

    fn subst(&self, t: &Type, from: &[TypeVarId], to: &[Type]) -> Type {
        if let Some(mt) = self.mt {
            let from: Vec<Type> = from.iter().map(|v| Type::TypeVar(*v)).collect();
            return mt.subst(t, &from, to);
        }
        if from.is_empty() {
            return t.clone();
        }
        self.subst_inner(t, from, to)
    }

    fn as_super(&self, t: &Type, class: ClassId) -> Option<Type> {
        if let Some(mt) = self.mt {
            return mt.as_super(t, class);
        }
        self.as_super_depth(t, class, 0)
    }

    fn member_type(&self, site: &Type, owner: ClassId, t: &Type) -> Type {
        if let Some(mt) = self.mt {
            let site = match site {
                Type::TypeVar(_) | Type::Captured(_) => mt.capture(&mt.upper_bound(site)),
                _ => mt.capture(site),
            };
            return mt.member_type_of(&site, owner, t, false);
        }
        let params = self.type_params(owner);
        if params.is_empty() {
            return t.clone();
        }
        let base = match site {
            Type::Wildcard(_) => self.as_super(&self.upper_bound(site), owner),
            _ => self.as_super(site, owner),
        };
        match base {
            Some(Type::Class(c)) if c.args.is_empty() => t.erasure(self.model),
            Some(Type::Class(c)) => self.subst_inner(t, params, &c.args),
            _ => t.clone(),
        }
    }

    fn upper_bound(&self, t: &Type) -> Type {
        if let Some(mt) = self.mt {
            return match t {
                Type::Wildcard(_) => mt.wild_upper_bound(t),
                _ => t.clone(),
            };
        }
        match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) => self.upper_bound(b),
                _ => self.object(),
            },
            other => other.clone(),
        }
    }

    fn is_subtype(&self, s: &Type, t: &Type) -> bool {
        if let Some(mt) = self.mt {
            return mt.is_subtype(s, t);
        }
        self.is_subtype_depth(s, t, 0)
    }

    fn is_subtype_unchecked(&self, s: &Type, t: &Type) -> Conversion {
        if let Some(mt) = self.mt {
            let mut w = merapi_types::Warner::new();
            return if !mt.is_subtype_unchecked(s, t, &mut w) {
                Conversion::No
            } else if w.has_non_silent_unchecked() {
                Conversion::Unchecked
            } else {
                Conversion::Ok
            };
        }
        if let (Type::Array(a), Type::Array(b)) = (s, t) {
            return match (&**a, &**b) {
                (Type::Primitive(x), Type::Primitive(y)) => {
                    if x == y {
                        Conversion::Ok
                    } else {
                        Conversion::No
                    }
                }
                (x, y) => self.is_subtype_unchecked(x, y),
            };
        }
        if self.is_subtype(s, t) {
            return Conversion::Ok;
        }
        if let Type::TypeVar(v) = s {
            let bound = self
                .type_var_bounds(*v)
                .into_iter()
                .next()
                .unwrap_or_else(|| self.object());
            return self.is_subtype_unchecked(&bound, t);
        }
        if let Type::Class(tc) = t
            && !tc.args.is_empty()
            && let Some(sup) = self.as_super(s, tc.class)
            && self.is_raw(&sup)
        {
            return if self.is_reifiable(t) {
                Conversion::Ok
            } else {
                Conversion::Unchecked
            };
        }
        Conversion::No
    }

    fn is_same_type(&self, s: &Type, t: &Type) -> bool {
        if let Some(mt) = self.mt {
            return mt.is_same_type(s, t);
        }
        match (s, t) {
            (Type::Error, _) | (_, Type::Error) => true,
            (Type::Class(a), Type::Class(b)) => {
                a.class == b.class
                    && a.args.len() == b.args.len()
                    && a.args
                        .iter()
                        .zip(b.args.iter())
                        .all(|(x, y)| self.is_same_type(x, y))
            }
            (Type::Array(a), Type::Array(b)) => self.is_same_type(a, b),
            (Type::Wildcard(a), Type::Wildcard(b)) => match (&**a, &**b) {
                (Wildcard::Unbounded, Wildcard::Unbounded) => true,
                (Wildcard::Extends(x), Wildcard::Extends(y))
                | (Wildcard::Super(x), Wildcard::Super(y)) => self.is_same_type(x, y),
                (Wildcard::Unbounded, Wildcard::Extends(o))
                | (Wildcard::Extends(o), Wildcard::Unbounded) => {
                    o.class_id() == Some(self.syms.object)
                }
                _ => false,
            },
            _ => s == t,
        }
    }

    fn contains_type(&self, t: &Type, s: &Type) -> bool {
        if let Some(mt) = self.mt {
            return mt.contains_type(t, s);
        }
        self.contains_depth(t, s, 0)
    }

    fn is_castable(&self, s: &Type, t: &Type) -> Conversion {
        if let Some(mt) = self.mt {
            return match mt.is_unchecked_cast(s, t) {
                None => Conversion::No,
                Some(true) => Conversion::Unchecked,
                Some(false) => Conversion::Ok,
            };
        }
        if self.is_subtype(s, t) {
            return Conversion::Ok;
        }
        let es = self.erasure(s);
        let et = self.erasure(t);
        if !self.is_castable_erased(&es, &et) {
            return Conversion::No;
        }
        if self.args_conflict(s, t) {
            return Conversion::No;
        }
        if s.is_primitive() || t.is_primitive() || self.is_reifiable(t) {
            return Conversion::Ok;
        }
        if let Type::Class(tc) = t
            && let Some(sup) = self.as_super(t, s.class_id().unwrap_or(tc.class))
            && s.class_id().is_some()
            && self.is_same_type(&sup, s)
            && s.as_class().is_some_and(|c| !c.args.is_empty())
        {
            return Conversion::Ok;
        }
        Conversion::Unchecked
    }

    fn is_reifiable(&self, t: &Type) -> bool {
        if let Some(mt) = self.mt {
            return mt.is_reifiable(t);
        }
        match t {
            Type::Class(c) => {
                c.args
                    .iter()
                    .all(|a| matches!(a, Type::Wildcard(w) if matches!(**w, Wildcard::Unbounded)))
                    && c.outer.as_ref().is_none_or(|o| self.is_reifiable(o))
            }
            Type::Array(c) => self.is_reifiable(c),
            Type::TypeVar(_) | Type::Wildcard(_) => false,
            _ => true,
        }
    }

    fn type_var_bounds(&self, v: TypeVarId) -> Vec<Type> {
        if let Some(mt) = self.mt {
            return mt.type_var_bounds(v);
        }
        match self.model.type_var_info(v) {
            Some(info) => info.bounds().cloned().collect(),
            None => Vec::new(),
        }
    }

    fn member_erasure(&self, origin: ClassId, owner: ClassId, t: &Type) -> Type {
        if let Some(mt) = self.mt {
            return mt.member_erasure(origin, owner, t);
        }
        if origin == owner || self.type_params(owner).is_empty() {
            return t.erasure(self.model);
        }
        let site = self.this_type(origin);
        self.member_type(&site, owner, t).erasure(self.model)
    }
}

pub(crate) fn raw_members_name_a_variable(
    model: &Model,
    class: ClassId,
    name: Option<Symbol>,
) -> bool {
    fn leaf(ty: &Type) -> &Type {
        match ty {
            Type::Array(element) => leaf(element),
            ty => ty,
        }
    }
    let variable = |ty: &Type| matches!(leaf(ty), Type::TypeVar(_));
    model.complete(class).is_ok_and(|info| {
        info.methods
            .iter()
            .filter(|m| m.type_params.is_empty() && !m.flags.contains(Flags::STATIC))
            .filter(|m| name.is_none_or(|name| m.name == name))
            .any(|m| m.params.iter().chain(&m.throws).any(variable) || variable(&m.ret))
    })
}
