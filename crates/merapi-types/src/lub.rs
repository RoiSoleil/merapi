use std::sync::Arc;

use merapi_model::{ClassId, ClassType, Type, Wildcard};
use rustc_hash::FxHashSet;

use crate::closure::MergeCache;
use crate::types::Types;

const UNKNOWN_BOUND: u8 = 0;
const ARRAY_BOUND: u8 = 1;
const CLASS_BOUND: u8 = 2;

thread_local! {
    static WALKED: std::cell::RefCell<Vec<ClassId>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cold]
#[inline(never)]
fn note_walked(class: ClassId) {
    WALKED.with(|walked| {
        let mut walked = walked.borrow_mut();
        if !walked.contains(&class) {
            walked.push(class);
        }
    });
}

pub fn take_walked() -> Vec<ClassId> {
    WALKED.with(|walked| match walked.try_borrow_mut() {
        Ok(mut walked) if !walked.is_empty() => std::mem::take(&mut *walked),
        _ => Vec::new(),
    })
}

impl Types<'_> {
    pub(crate) fn inferred_lub(&self, ts: &[Type]) -> Type {
        self.walk_hierarchies(ts);
        self.lub(ts)
    }

    pub(crate) fn walk_hierarchies(&self, ts: &[Type]) {
        for t in ts.iter().filter(|_| !self.ecj) {
            let mut t = t;
            while let Type::Array(elem) = t {
                t = elem;
            }
            if let Type::Class(c) = t
                && !self.model.hierarchy_known_complete(c.class)
            {
                note_walked(c.class);
            }
        }
    }

    pub fn lub(&self, ts: &[Type]) -> Type {
        if self.ecj {
            return self.ecj_lub(ts);
        }
        let mut cache = MergeCache::default();
        self.lub_helper(&mut cache, ts)
    }

    pub(crate) fn lub_helper(&self, cache: &mut MergeCache, ts: &[Type]) -> Type {
        let mut kinds = vec![UNKNOWN_BOUND; ts.len()];
        let mut boundkind = UNKNOWN_BOUND;
        for (i, t) in ts.iter().enumerate() {
            match t {
                Type::Class(_) | Type::Intersection(_) => {
                    kinds[i] = CLASS_BOUND;
                    boundkind |= CLASS_BOUND;
                }
                Type::Array(_) => {
                    kinds[i] = ARRAY_BOUND;
                    boundkind |= ARRAY_BOUND;
                }
                Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                    let mut u = self.upper_bound(t);
                    let mut guard = 0;
                    while matches!(u, Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_))
                        && guard < 64
                    {
                        u = self.upper_bound(&u);
                        guard += 1;
                    }
                    kinds[i] = if matches!(u, Type::Array(_)) {
                        ARRAY_BOUND
                    } else {
                        CLASS_BOUND
                    };
                    boundkind |= kinds[i];
                }
                _ => {
                    kinds[i] = UNKNOWN_BOUND;
                    if t.is_primitive() {
                        return Type::Error;
                    }
                }
            }
        }
        match boundkind {
            UNKNOWN_BOUND => Type::Null,
            ARRAY_BOUND => {
                let mut elements = Vec::with_capacity(ts.len());
                for t in ts {
                    let elem = self.elem_type_fun(t);
                    if elem.is_primitive() {
                        let first = &ts[0];
                        for other in &ts[1..] {
                            if !self.is_same_type(first, other) {
                                return self.array_super_type();
                            }
                        }
                        return first.clone();
                    }
                    elements.push(elem);
                }
                Type::array(self.lub_helper(cache, &elements))
            }
            CLASS_BOUND => {
                let Some(start) = ts.iter().position(|t| {
                    matches!(
                        t,
                        Type::Class(_)
                            | Type::Intersection(_)
                            | Type::TypeVar(_)
                            | Type::Captured(_)
                            | Type::Infer(_)
                    )
                }) else {
                    return Type::Error;
                };
                let mut cl = self.erased_supertypes(&ts[start]);
                for t in &ts[start + 1..] {
                    if matches!(
                        t,
                        Type::Class(_)
                            | Type::Intersection(_)
                            | Type::TypeVar(_)
                            | Type::Captured(_)
                            | Type::Infer(_)
                    ) {
                        let other = self.erased_supertypes(t);
                        cl = self.intersect_closures(&cl, &other, cache);
                    }
                }
                let mec = self.closure_min(&cl);
                let mut candidates = Vec::new();
                for erased in &mec {
                    let lci = match erased {
                        Type::Class(ec) => {
                            let first = self.as_super(&ts[start], ec.class);
                            let mut lci: Vec<Type> = first.into_iter().collect();
                            for t in &ts[start + 1..] {
                                let sup: Vec<Type> =
                                    self.as_super(t, ec.class).into_iter().collect();
                                lci = self.intersect_closures(&lci, &sup, cache);
                            }
                            lci
                        }
                        other => vec![other.clone()],
                    };
                    candidates.extend(lci);
                }
                self.compound_min(&candidates).unwrap_or(Type::Error)
            }
            _ => {
                let mut classes = vec![self.array_super_type()];
                for (i, t) in ts.iter().enumerate() {
                    if kinds[i] != ARRAY_BOUND {
                        classes.insert(0, t.clone());
                    }
                }
                self.lub_helper(cache, &classes)
            }
        }
    }

    fn elem_type_fun(&self, t: &Type) -> Type {
        match t {
            Type::Array(e) => (**e).clone(),
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                let u = self.upper_bound(t);
                self.elem_type_fun(&u)
            }
            _ => t.clone(),
        }
    }

    pub fn erased_supertypes(&self, t: &Type) -> Vec<Type> {
        self.closure(t)
            .iter()
            .map(|s| match s {
                Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => s.clone(),
                _ => self.erasure(s),
            })
            .collect()
    }

    pub fn common_super_class(&self, a: &Type, b: &Type) -> Type {
        if self.is_subtype(a, b) {
            b.clone()
        } else if self.is_subtype(b, a) {
            a.clone()
        } else {
            self.erased_super(a, b)
        }
    }

    fn erased_super(&self, a: &Type, b: &Type) -> Type {
        if let (Type::Array(x), Type::Array(y)) = (a, b) {
            return if !x.is_primitive() && !y.is_primitive() {
                Type::array(self.erased_super(x, y))
            } else if x == y {
                a.clone()
            } else {
                Type::class(self.syms.serializable)
            };
        }
        let supertypes = |t: &Type| match t {
            Type::Array(_) => vec![
                Type::class(self.syms.serializable),
                Type::class(self.syms.cloneable),
                self.object_type(),
            ],
            _ => self.erased_supertypes(t),
        };
        let common =
            self.intersect_closures(&supertypes(a), &supertypes(b), &mut MergeCache::default());
        self.closure_min(&common)
            .into_iter()
            .next()
            .unwrap_or_else(|| self.object_type())
    }

    fn compound_min(&self, cl: &[Type]) -> Option<Type> {
        if cl.is_empty() {
            return Some(self.object_type());
        }
        let compound = self.closure_min(cl);
        match compound.len() {
            0 => None,
            1 => compound.into_iter().next(),
            _ => Some(self.make_intersection(compound)),
        }
    }

    pub(crate) fn merge(&self, c1: &Type, c2: &Type, cache: &mut MergeCache) -> Type {
        let pair = (c1.clone(), c2.clone());
        if let Some(Some(cached)) = cache.get(&pair) {
            return cached.clone();
        }
        let (Type::Class(class1), Type::Class(class2)) = (c1, c2) else {
            return c1.clone();
        };
        let mut merged = Vec::with_capacity(class1.args.len());
        for (a1, a2) in class1.args.iter().zip(class2.args.iter()) {
            if self.contains_type(a1, a2) {
                merged.push(a1.clone());
            } else if self.contains_type(a2, a1) {
                merged.push(a2.clone());
            } else {
                let m = if cache.contains_key(&pair) {
                    Wildcard::Unbounded
                } else {
                    cache.insert(pair.clone(), None);
                    let l = self.lub_helper(
                        cache,
                        &[self.wild_upper_bound(a1), self.wild_upper_bound(a2)],
                    );
                    if matches!(cache.get(&pair), Some(None)) {
                        cache.remove(&pair);
                    }
                    Wildcard::Extends(l)
                };
                merged.push(Type::Wildcard(Arc::new(m)));
            }
        }
        let result = Type::Class(Arc::new(ClassType {
            class: class1.class,
            args: merged.into_boxed_slice(),
            outer: class1.outer.clone(),
            union: false,
        }));
        cache.insert(pair, Some(result.clone()));
        result
    }

    pub fn glb(&self, t: &Type, s: &Type) -> Type {
        let mut seen = FxHashSet::default();
        self.glb_pair(t, s, &mut seen)
    }

    pub fn glb_all(&self, ts: &[Type]) -> Type {
        let mut seen = FxHashSet::default();
        self.glb_list(ts, &mut seen)
    }

    fn glb_list(&self, ts: &[Type], seen: &mut FxHashSet<Type>) -> Type {
        let Some(first) = ts.first() else {
            return self.object_type();
        };
        let mut t1 = first.clone();
        for t2 in &ts[1..] {
            if matches!(t1, Type::Error) {
                return t1;
            }
            t1 = self.glb_pair(&t1, t2, seen);
        }
        t1
    }

    fn glb_pair(&self, t: &Type, s: &Type, seen: &mut FxHashSet<Type>) -> Type {
        if t.is_primitive() || s.is_primitive() {
            return Type::Error;
        }
        if self.is_subtype_no_capture(t, s) {
            return t.clone();
        }
        if self.is_subtype_no_capture(s, t) {
            return s.clone();
        }
        if self.ecj {
            let parts = |t: &Type| match t {
                Type::Intersection(i) => i.components.to_vec(),
                t => vec![t.clone()],
            };
            let (mut bounds, others) = (parts(t), parts(s));
            let related = |a: &Type, b: &Type| match (a, b) {
                (Type::Class(a), Type::Class(b)) => {
                    self.is_subclass(a.class, b.class) || self.is_subclass(b.class, a.class)
                }
                _ => false,
            };
            bounds.extend(others.iter().cloned());
            bounds.retain(|b| !self.is_object_type(b));
            bounds.sort_by_key(|b| self.is_interface_type(b));
            let added = |b: &&Type| !self.is_object_type(b);
            let mut first = parts(t).into_iter().filter(|b| !self.is_object_type(b));
            let array = |t: &Type| matches!(t, Type::Array(_));
            if bounds.iter().any(array) && !bounds.iter().all(array) {
                return Type::Error;
            }
            if first.any(|a| others.iter().filter(added).any(|b| related(&a, b))) {
                return self.make_intersection(bounds);
            }
        }
        let closure = self.union(&self.closure(t), &self.closure(s));
        self.glb_flattened(&closure, seen)
    }

    fn glb_flattened(&self, flat: &[Type], seen: &mut FxHashSet<Type>) -> Type {
        let bounds = self.closure_min(flat);
        match bounds.len() {
            0 => return self.object_type(),
            1 => return bounds.into_iter().next().unwrap_or(Type::Error),
            _ => {}
        }
        let mut class_count = 0;
        let mut cvars = Vec::new();
        let mut lowers = Vec::new();
        for bound in &bounds {
            if !self.is_interface_type(bound) {
                class_count += 1;
                let lower = self.cvar_lower_bound(bound);
                if &lower != bound && !matches!(lower, Type::Null) {
                    cvars.push(bound.clone());
                    lowers.push(lower);
                }
            }
        }
        if class_count > 1 {
            let mut progress = true;
            for cvar in &cvars {
                if !seen.insert(cvar.clone()) {
                    progress = false;
                }
            }
            if lowers.is_empty() || !progress {
                return Type::Error;
            }
            let mut new_bounds: Vec<Type> =
                bounds.into_iter().filter(|b| !cvars.contains(b)).collect();
            new_bounds.extend(lowers);
            return self.glb_list(&new_bounds, seen);
        }
        self.make_intersection(bounds)
    }
}
