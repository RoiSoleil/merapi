use std::sync::Arc;

use merapi_model::Type;
use rustc_hash::FxHashMap;

use crate::types::{Tsym, Types, contains_synthetic_var};

pub(crate) type MergeCache = FxHashMap<(Type, Type), Option<Type>>;

impl Types<'_> {
    pub fn rank(&self, t: &Type) -> u32 {
        match t {
            Type::Class(c) => {
                if let Some(r) = self.rank_cache.read().get(&c.class) {
                    return *r;
                }
                let r = self.compute_rank(t);
                self.rank_cache.write().insert(c.class, r);
                r
            }
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) | Type::Intersection(_) => {
                self.compute_rank(t)
            }
            _ => 0,
        }
    }

    fn compute_rank(&self, t: &Type) -> u32 {
        if let Type::Class(c) = t
            && c.class == self.syms.object
        {
            return 0;
        }
        let mut r = self.supertype(t).map(|s| self.rank(&s)).unwrap_or(0);
        for i in self.interfaces(t) {
            r = r.max(self.rank(&i));
        }
        r + 1
    }

    pub(crate) fn precedes(&self, a: &Type, b: &Type) -> bool {
        let (sa, sb) = (self.tsym(a), self.tsym(b));
        if sa == sb && sa != Tsym::Other {
            return false;
        }
        let a_class = matches!(a, Type::Class(_) | Type::Intersection(_));
        let b_class = matches!(b, Type::Class(_) | Type::Intersection(_));
        let a_var = matches!(a, Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_));
        let b_var = matches!(b, Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_));
        if a_class && b_class {
            let (ra, rb) = (self.rank(a), self.rank(b));
            return rb < ra || (rb == ra && self.symbol_name(a) < self.symbol_name(b));
        }
        if a_var && b_var {
            return self.is_subtype(a, b);
        }
        a_var
    }

    fn symbol_name(&self, t: &Type) -> Arc<str> {
        match t {
            Type::Class(c) => self.qualified_name(c.class),
            _ => Arc::from(""),
        }
    }

    pub fn closure(&self, t: &Type) -> Arc<[Type]> {
        let cacheable = !contains_synthetic_var(t);
        if cacheable && let Some(cl) = self.closure_cache.read().get(t) {
            return cl.clone();
        }
        let st = self.supertype(t);
        let mut cl: Vec<Type> = if !matches!(t, Type::Intersection(_)) {
            match &st {
                Some(s @ Type::Class(_)) => self.insert(&self.closure(s), t),
                Some(s @ (Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_))) => {
                    let mut v = vec![t.clone()];
                    v.extend(self.closure(s).iter().cloned());
                    v
                }
                _ => vec![t.clone()],
            }
        } else {
            match &st {
                Some(s) => self.closure(s).to_vec(),
                None => Vec::new(),
            }
        };
        for i in self.interfaces(t) {
            cl = self.union(&cl, &self.closure(&i));
        }
        let arc: Arc<[Type]> = cl.into();
        if cacheable {
            self.closure_cache.write().insert(t.clone(), arc.clone());
        }
        arc
    }

    pub(crate) fn insert(&self, cl: &[Type], t: &Type) -> Vec<Type> {
        self.insert_with(cl, t, &|a, b| self.tsym(a) == self.tsym(b))
    }

    pub(crate) fn insert_with(
        &self,
        cl: &[Type],
        t: &Type,
        skip: &dyn Fn(&Type, &Type) -> bool,
    ) -> Vec<Type> {
        let mut out = Vec::with_capacity(cl.len() + 1);
        let mut i = 0;
        while i < cl.len() {
            if skip(t, &cl[i]) {
                out.extend_from_slice(&cl[i..]);
                return out;
            }
            if self.precedes(t, &cl[i]) {
                out.push(t.clone());
                out.extend_from_slice(&cl[i..]);
                return out;
            }
            out.push(cl[i].clone());
            i += 1;
        }
        out.push(t.clone());
        out
    }

    pub(crate) fn union(&self, cl1: &[Type], cl2: &[Type]) -> Vec<Type> {
        self.union_with(cl1, cl2, &|a, b| self.tsym(a) == self.tsym(b))
    }

    pub(crate) fn union_with(
        &self,
        cl1: &[Type],
        cl2: &[Type],
        skip: &dyn Fn(&Type, &Type) -> bool,
    ) -> Vec<Type> {
        let mut out = Vec::with_capacity(cl1.len() + cl2.len());
        let (mut i, mut j) = (0, 0);
        while i < cl1.len() && j < cl2.len() {
            if skip(&cl1[i], &cl2[j]) {
                out.push(cl1[i].clone());
                i += 1;
                j += 1;
            } else if self.precedes(&cl2[j], &cl1[i]) {
                out.push(cl2[j].clone());
                j += 1;
            } else {
                out.push(cl1[i].clone());
                i += 1;
            }
        }
        out.extend_from_slice(&cl1[i..]);
        out.extend_from_slice(&cl2[j..]);
        out
    }

    pub(crate) fn intersect_closures(
        &self,
        cl1: &[Type],
        cl2: &[Type],
        cache: &mut MergeCache,
    ) -> Vec<Type> {
        let mut out = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < cl1.len() && j < cl2.len() {
            let (a, b) = (&cl1[i], &cl2[j]);
            if self.precedes(a, b) {
                i += 1;
                continue;
            }
            if self.precedes(b, a) {
                j += 1;
                continue;
            }
            if self.is_same_type(a, b) {
                out.push(a.clone());
            } else if self.tsym(a) == self.tsym(b)
                && matches!(a, Type::Class(_))
                && matches!(b, Type::Class(_))
            {
                if self.is_parameterized(a) && self.is_parameterized(b) {
                    out.push(self.merge(a, b, cache));
                } else if self.is_raw(a) || self.is_raw(b) {
                    out.push(self.erasure(a));
                }
            }
            i += 1;
            j += 1;
        }
        out
    }

    pub fn closure_min(&self, cl: &[Type]) -> Vec<Type> {
        let mut classes = Vec::new();
        let mut interfaces = Vec::new();
        let mut to_skip = vec![false; cl.len()];
        for (idx, current) in cl.iter().enumerate() {
            let mut keep = !to_skip[idx];
            if keep
                && matches!(
                    current,
                    Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_)
                )
            {
                for t in &cl[idx + 1..] {
                    if self.is_subtype_no_capture(t, current) {
                        keep = false;
                        break;
                    }
                }
            }
            if keep {
                if self.is_interface_type(current) {
                    interfaces.push(current.clone());
                } else {
                    classes.push(current.clone());
                }
                for (k, t) in cl.iter().enumerate().skip(idx + 1) {
                    if !to_skip[k] && self.is_subtype_no_capture(current, t) {
                        to_skip[k] = true;
                    }
                }
            }
        }
        classes.extend(interfaces);
        classes
    }
}
