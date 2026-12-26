use std::hash::{Hash, Hasher};
use std::sync::Arc;

use merapi_model::{ClassType, IntersectionType, Type, Wildcard};
use rustc_hash::FxHashMap;

use crate::types::{Tsym, Types};

const CLOSURE_SCAN_BUDGET: u32 = 256;
const CLOSURE_EQ_DEPTH: u8 = 12;
const FP_SEED: u64 = 0x243f_6a88_85a3_08d3;
const FP_MUL: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Clone, Copy)]
struct ClosureProps {
    hash: u64,
    synthetic: bool,
}

impl ClosureProps {
    const SYNTHETIC: ClosureProps = ClosureProps {
        hash: 0,
        synthetic: true,
    };

    fn hash(hash: u64) -> ClosureProps {
        ClosureProps {
            hash,
            synthetic: false,
        }
    }
}

#[inline]
fn fp_mix(state: u64, value: u64) -> u64 {
    state
        .rotate_left(5)
        .wrapping_add(value)
        .wrapping_mul(FP_MUL)
}

#[inline]
fn fp_tag(tag: u64) -> u64 {
    fp_mix(FP_SEED, tag)
}

fn class_props<F>(c: &ClassType, mut child: F) -> Option<ClosureProps>
where
    F: FnMut(&Type) -> Option<ClosureProps>,
{
    let base = fp_mix(fp_tag(2), c.class.index() as u64);
    if c.args.is_empty() && c.outer.is_none() {
        return Some(ClosureProps::hash(fp_mix(base, 0)));
    }
    let mut fp = fp_mix(base, c.args.len() as u64 + 1);
    for arg in c.args.iter() {
        let props = child(arg)?;
        if props.synthetic {
            return Some(ClosureProps::SYNTHETIC);
        }
        fp = fp_mix(fp, props.hash);
    }
    match &c.outer {
        Some(outer) => {
            let props = child(outer)?;
            if props.synthetic {
                Some(ClosureProps::SYNTHETIC)
            } else {
                Some(ClosureProps::hash(fp_mix(fp_mix(fp, 1), props.hash)))
            }
        }
        None => Some(ClosureProps::hash(fp_mix(fp, 0))),
    }
}

fn wildcard_props<F>(w: &Wildcard, mut child: F) -> Option<ClosureProps>
where
    F: FnMut(&Type) -> Option<ClosureProps>,
{
    let fp = fp_tag(5);
    match w {
        Wildcard::Unbounded => Some(ClosureProps::hash(fp_mix(fp, 0))),
        Wildcard::Extends(bound) => {
            let props = child(bound)?;
            if props.synthetic {
                Some(ClosureProps::SYNTHETIC)
            } else {
                Some(ClosureProps::hash(fp_mix(fp_mix(fp, 1), props.hash)))
            }
        }
        Wildcard::Super(bound) => {
            let props = child(bound)?;
            if props.synthetic {
                Some(ClosureProps::SYNTHETIC)
            } else {
                Some(ClosureProps::hash(fp_mix(fp_mix(fp, 2), props.hash)))
            }
        }
    }
}

fn intersection_props<F>(i: &IntersectionType, mut child: F) -> Option<ClosureProps>
where
    F: FnMut(&Type) -> Option<ClosureProps>,
{
    let mut fp = fp_mix(fp_tag(9), i.all_interfaces as u64);
    fp = fp_mix(fp, i.components.len() as u64);
    for component in i.components.iter() {
        let props = child(component)?;
        if props.synthetic {
            return Some(ClosureProps::SYNTHETIC);
        }
        fp = fp_mix(fp, props.hash);
    }
    Some(ClosureProps::hash(fp))
}

fn props_fast(t: &Type, budget: &mut u32) -> Option<ClosureProps> {
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    match t {
        Type::Infer(_) | Type::Captured(_) => Some(ClosureProps::SYNTHETIC),
        Type::Primitive(p) => Some(ClosureProps::hash(fp_mix(fp_tag(1), *p as u64))),
        Type::Class(c) => class_props(c, |child| props_fast(child, budget)),
        Type::Array(e) => {
            let props = props_fast(e, budget)?;
            if props.synthetic {
                Some(ClosureProps::SYNTHETIC)
            } else {
                Some(ClosureProps::hash(fp_mix(fp_tag(3), props.hash)))
            }
        }
        Type::TypeVar(v) => Some(ClosureProps::hash(fp_mix(
            fp_tag(4),
            fp_mix(v.class.index() as u64, v.index as u64),
        ))),
        Type::Wildcard(w) => wildcard_props(w, |child| props_fast(child, budget)),
        Type::Null => Some(ClosureProps::hash(fp_tag(6))),
        Type::Void => Some(ClosureProps::hash(fp_tag(7))),
        Type::Error => Some(ClosureProps::hash(fp_tag(8))),
        Type::Intersection(i) => intersection_props(i, |child| props_fast(child, budget)),
    }
}

fn props_memo(t: &Type, memo: &mut FxHashMap<usize, ClosureProps>) -> ClosureProps {
    match t {
        Type::Infer(_) | Type::Captured(_) => ClosureProps::SYNTHETIC,
        Type::Primitive(p) => ClosureProps::hash(fp_mix(fp_tag(1), *p as u64)),
        Type::Class(c) => {
            let key = Arc::as_ptr(c) as usize;
            if let Some(&props) = memo.get(&key) {
                return props;
            }
            let props = class_props(c, |child| Some(props_memo(child, memo)))
                .unwrap_or_else(|| unreachable!());
            memo.insert(key, props);
            props
        }
        Type::Array(e) => {
            let key = Arc::as_ptr(e) as usize;
            if let Some(&props) = memo.get(&key) {
                return props;
            }
            let child = props_memo(e, memo);
            let props = if child.synthetic {
                ClosureProps::SYNTHETIC
            } else {
                ClosureProps::hash(fp_mix(fp_tag(3), child.hash))
            };
            memo.insert(key, props);
            props
        }
        Type::TypeVar(v) => ClosureProps::hash(fp_mix(
            fp_tag(4),
            fp_mix(v.class.index() as u64, v.index as u64),
        )),
        Type::Wildcard(w) => {
            let key = Arc::as_ptr(w) as usize;
            if let Some(&props) = memo.get(&key) {
                return props;
            }
            let props = wildcard_props(w, |child| Some(props_memo(child, memo)))
                .unwrap_or_else(|| unreachable!());
            memo.insert(key, props);
            props
        }
        Type::Null => ClosureProps::hash(fp_tag(6)),
        Type::Void => ClosureProps::hash(fp_tag(7)),
        Type::Error => ClosureProps::hash(fp_tag(8)),
        Type::Intersection(i) => {
            let key = Arc::as_ptr(i) as usize;
            if let Some(&props) = memo.get(&key) {
                return props;
            }
            let props = intersection_props(i, |child| Some(props_memo(child, memo)))
                .unwrap_or_else(|| unreachable!());
            memo.insert(key, props);
            props
        }
    }
}

fn closure_props(t: &Type) -> ClosureProps {
    let mut budget = CLOSURE_SCAN_BUDGET;
    if let Some(props) = props_fast(t, &mut budget) {
        return props;
    }
    let mut memo = FxHashMap::default();
    props_memo(t, &mut memo)
}

#[derive(Clone)]
pub(crate) struct ClosureKey {
    hash: u64,
    ty: Type,
}

impl ClosureKey {
    fn new(ty: &Type, hash: u64) -> ClosureKey {
        ClosureKey {
            hash,
            ty: ty.clone(),
        }
    }
}

impl Hash for ClosureKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash);
    }
}

impl PartialEq for ClosureKey {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash && closure_type_eq(&self.ty, &other.ty)
    }
}

impl Eq for ClosureKey {}

fn closure_type_eq_fast(a: &Type, b: &Type, depth: u8) -> Option<bool> {
    match (a, b) {
        (Type::Primitive(x), Type::Primitive(y)) => Some(x == y),
        (Type::TypeVar(x), Type::TypeVar(y)) => Some(x == y),
        (Type::Null, Type::Null) | (Type::Void, Type::Void) | (Type::Error, Type::Error) => {
            Some(true)
        }
        (Type::Captured(x), Type::Captured(y)) => Some(x.id() == y.id()),
        (Type::Infer(x), Type::Infer(y)) => Some(x == y),
        (Type::Class(x), Type::Class(y)) => {
            if Arc::ptr_eq(x, y) {
                return Some(true);
            }
            if x.class != y.class || x.args.len() != y.args.len() {
                return Some(false);
            }
            if x.args.is_empty() && x.outer.is_none() && y.outer.is_none() {
                return Some(true);
            }
            if depth == CLOSURE_EQ_DEPTH {
                return None;
            }
            let next = depth + 1;
            for (p, q) in x.args.iter().zip(y.args.iter()) {
                if !closure_type_eq_fast(p, q, next)? {
                    return Some(false);
                }
            }
            match (&x.outer, &y.outer) {
                (None, None) => Some(true),
                (Some(p), Some(q)) => closure_type_eq_fast(p, q, next),
                _ => Some(false),
            }
        }
        (Type::Array(x), Type::Array(y)) => {
            if Arc::ptr_eq(x, y) {
                Some(true)
            } else if depth == CLOSURE_EQ_DEPTH {
                None
            } else {
                closure_type_eq_fast(x, y, depth + 1)
            }
        }
        (Type::Wildcard(x), Type::Wildcard(y)) => {
            if Arc::ptr_eq(x, y) {
                return Some(true);
            }
            match (&**x, &**y) {
                (Wildcard::Unbounded, Wildcard::Unbounded) => Some(true),
                (Wildcard::Extends(p), Wildcard::Extends(q))
                | (Wildcard::Super(p), Wildcard::Super(q)) => {
                    if depth == CLOSURE_EQ_DEPTH {
                        None
                    } else {
                        closure_type_eq_fast(p, q, depth + 1)
                    }
                }
                _ => Some(false),
            }
        }
        (Type::Intersection(x), Type::Intersection(y)) => {
            if Arc::ptr_eq(x, y) {
                return Some(true);
            }
            if x.all_interfaces != y.all_interfaces || x.components.len() != y.components.len() {
                return Some(false);
            }
            if depth == CLOSURE_EQ_DEPTH {
                return None;
            }
            let next = depth + 1;
            for (p, q) in x.components.iter().zip(y.components.iter()) {
                if !closure_type_eq_fast(p, q, next)? {
                    return Some(false);
                }
            }
            Some(true)
        }
        _ => Some(false),
    }
}

fn closure_type_eq_memo(a: &Type, b: &Type, memo: &mut FxHashMap<(usize, usize), bool>) -> bool {
    match (a, b) {
        (Type::Primitive(x), Type::Primitive(y)) => x == y,
        (Type::Class(x), Type::Class(y)) => {
            if Arc::ptr_eq(x, y) {
                return true;
            }
            let key = (Arc::as_ptr(x) as usize, Arc::as_ptr(y) as usize);
            if let Some(&result) = memo.get(&key) {
                return result;
            }
            let mut result = x.class == y.class && x.args.len() == y.args.len();
            if result {
                for (p, q) in x.args.iter().zip(y.args.iter()) {
                    if !closure_type_eq_memo(p, q, memo) {
                        result = false;
                        break;
                    }
                }
            }
            if result {
                result = match (&x.outer, &y.outer) {
                    (None, None) => true,
                    (Some(p), Some(q)) => closure_type_eq_memo(p, q, memo),
                    _ => false,
                };
            }
            memo.insert(key, result);
            result
        }
        (Type::Array(x), Type::Array(y)) => {
            if Arc::ptr_eq(x, y) {
                return true;
            }
            let key = (Arc::as_ptr(x) as usize, Arc::as_ptr(y) as usize);
            if let Some(&result) = memo.get(&key) {
                return result;
            }
            let result = closure_type_eq_memo(x, y, memo);
            memo.insert(key, result);
            result
        }
        (Type::TypeVar(x), Type::TypeVar(y)) => x == y,
        (Type::Wildcard(x), Type::Wildcard(y)) => {
            if Arc::ptr_eq(x, y) {
                return true;
            }
            let key = (Arc::as_ptr(x) as usize, Arc::as_ptr(y) as usize);
            if let Some(&result) = memo.get(&key) {
                return result;
            }
            let result = match (&**x, &**y) {
                (Wildcard::Unbounded, Wildcard::Unbounded) => true,
                (Wildcard::Extends(p), Wildcard::Extends(q))
                | (Wildcard::Super(p), Wildcard::Super(q)) => closure_type_eq_memo(p, q, memo),
                _ => false,
            };
            memo.insert(key, result);
            result
        }
        (Type::Null, Type::Null) | (Type::Void, Type::Void) | (Type::Error, Type::Error) => true,
        (Type::Intersection(x), Type::Intersection(y)) => {
            if Arc::ptr_eq(x, y) {
                return true;
            }
            let key = (Arc::as_ptr(x) as usize, Arc::as_ptr(y) as usize);
            if let Some(&result) = memo.get(&key) {
                return result;
            }
            let mut result =
                x.all_interfaces == y.all_interfaces && x.components.len() == y.components.len();
            if result {
                for (p, q) in x.components.iter().zip(y.components.iter()) {
                    if !closure_type_eq_memo(p, q, memo) {
                        result = false;
                        break;
                    }
                }
            }
            memo.insert(key, result);
            result
        }
        (Type::Captured(x), Type::Captured(y)) => x.id() == y.id(),
        (Type::Infer(x), Type::Infer(y)) => x == y,
        _ => false,
    }
}

fn closure_type_eq(a: &Type, b: &Type) -> bool {
    if let Some(result) = closure_type_eq_fast(a, b, 0) {
        return result;
    }
    let mut memo = FxHashMap::default();
    closure_type_eq_memo(a, b, &mut memo)
}

pub(crate) type MergeCache = FxHashMap<(Type, Type), Option<Type>>;

impl Types<'_> {
    pub fn rank(&self, t: &Type) -> u32 {
        match t {
            Type::Class(c) => {
                if let Some(rank) = self.rank_cache.get(self.model, &c.class) {
                    return rank;
                }
                let compute = || self.compute_rank(t);
                self.rank_cache.get_or_compute(self.model, c.class, compute)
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
        if sa == Tsym::NoSymbol {
            return false;
        }
        if sb == Tsym::NoSymbol {
            return matches!(a, Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_));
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
        let props = closure_props(t);
        if props.synthetic {
            return self.closure_compute(t);
        }
        let key = ClosureKey::new(t, props.hash);
        if let Some(closure) = self.closure_cache.get(self.model, &key) {
            return closure;
        }
        let compute = || self.closure_compute(t);
        self.closure_cache.get_or_compute(self.model, key, compute)
    }

    fn closure_compute(&self, t: &Type) -> Arc<[Type]> {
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
        cl.into()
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
