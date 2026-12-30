use std::cell::RefCell;
use std::sync::Arc;

use merapi_model::{ClassId, PrimitiveType, Type, TypeVarId, Wildcard};

use crate::infer::{BoundKind, InferenceContext, VarKind};
use crate::types::Types;
use crate::warn::Warner;

pub(crate) type Ics<'a> = &'a [&'a InferenceContext];

thread_local! {
    static CONTAINS_CACHE: RefCell<Vec<(Type, Type)>> = const { RefCell::new(Vec::new()) };
}

fn is_super_bound(t: &Type) -> bool {
    matches!(t, Type::Wildcard(w) if !matches!(**w, Wildcard::Extends(_)))
}

fn is_extends_bound(t: &Type) -> bool {
    matches!(t, Type::Wildcard(w) if !matches!(**w, Wildcard::Super(_)))
}

fn is_super_wildcard(t: &Type) -> bool {
    matches!(t, Type::Wildcard(w) if matches!(**w, Wildcard::Super(_)))
}

fn is_type_var(t: &Type) -> bool {
    matches!(t, Type::TypeVar(_) | Type::Captured(_))
}

fn resolved_lower_bound(s: &Type) -> Option<&Type> {
    let mut cur = s;
    while let Type::Wildcard(w) = cur {
        match &**w {
            Wildcard::Super(b) => cur = b,
            Wildcard::Unbounded | Wildcard::Extends(_) => return None,
        }
    }
    while let Type::Captured(c) = cur {
        if c.is_fresh() {
            break;
        }
        cur = &c.lower;
    }
    Some(cur)
}

impl Types<'_> {
    pub(crate) fn undet<'a>(&self, t: &Type, ics: Ics<'a>) -> Option<&'a InferenceContext> {
        match t {
            Type::Infer(v) => ics.iter().copied().find(|ic| ic.owns(*v)),
            _ => None,
        }
    }

    fn add_bound_to(
        &self,
        ic: &InferenceContext,
        ics: Ics,
        t: &Type,
        kind: BoundKind,
        bound: &Type,
    ) {
        if let Type::Infer(v) = t {
            if ic.kind_of(*v) == Some(VarKind::Captured)
                && let Type::Infer(b) = bound
                && let Some(owner) = self.undet(bound, ics)
                && owner.kind_of(*b).is_some_and(|k| k != VarKind::Captured)
            {
                owner.add_bound(self, *b, kind.complement(), Type::Infer(*v));
            }
            ic.add_bound(self, *v, kind, bound.clone());
        }
    }

    pub fn is_subtype(&self, t: &Type, s: &Type) -> bool {
        self.is_subtype_in(t, s, true, &[])
    }

    pub fn is_checked(&self, t: &Type) -> bool {
        match t {
            Type::Class(_) | Type::TypeVar(_) => {
                !self.is_subtype(t, &Type::class(self.syms.runtime_exception))
                    && !self.is_subtype(t, &Type::class(self.syms.error))
            }
            _ => false,
        }
    }

    pub fn is_subtype_no_capture(&self, t: &Type, s: &Type) -> bool {
        self.is_subtype_in(t, s, false, &[])
    }

    pub(crate) fn is_subtype_in(&self, t: &Type, s: &Type, capture: bool, ics: Ics) -> bool {
        if t.exact_eq(s) || matches!(s, Type::Error) {
            return true;
        }
        if self.undet(s, ics).is_some() {
            return self.is_super_type_in(s, t, ics);
        }
        if let Type::Intersection(_) = s {
            if let Some(st) = self.supertype(s)
                && !self.is_subtype_in(t, &st, capture, ics)
            {
                return false;
            }
            for s2 in self.interfaces(s) {
                if !self.is_subtype_in(t, &s2, capture, ics) {
                    return false;
                }
            }
            return true;
        }
        if self.undet(t, ics).is_none()
            && !matches!(t, Type::Intersection(_))
            && let Some(lower) = resolved_lower_bound(s)
            && !lower.exact_eq(s)
            && !matches!(lower, Type::Null)
        {
            if capture && let Some(tt) = self.capture_opt(t) {
                return self.is_subtype_in(&tt, lower, false, ics);
            }
            return self.is_subtype_in(t, lower, false, ics);
        }
        if capture
            && matches!(t, Type::Class(_))
            && let Some(tt) = self.capture_opt(t)
        {
            let reads = |ics: Ics| self.ecj && ics.iter().all(|ic| !ic.free(s));
            self.is_subtype_visit(&tt, s, ics) || reads(ics) && self.is_subtype_visit(t, s, ics)
        } else {
            self.is_subtype_visit(t, s, ics)
        }
    }

    fn is_subtype_visit(&self, t: &Type, s: &Type, ics: Ics) -> bool {
        match t {
            Type::Primitive(p) => match s {
                Type::Primitive(q) => primitive_subtype(self, *p, *q),
                _ => false,
            },
            Type::Void => matches!(s, Type::Void),
            Type::TypeVar(_) => {
                let upper = self.upper_bound(t);
                self.is_subtype_in(&upper, s, false, ics)
            }
            Type::Captured(c) => self.is_subtype_in(c.upper(), s, false, ics),
            Type::Null => matches!(
                s,
                Type::Null
                    | Type::Class(_)
                    | Type::Array(_)
                    | Type::TypeVar(_)
                    | Type::Captured(_)
                    | Type::Intersection(_)
                    | Type::Infer(_)
                    | Type::Error
            ),
            Type::Wildcard(_) => false,
            Type::Intersection(i) if self.ecj && ics.iter().all(|ic| !ic.free(s)) => i
                .components
                .iter()
                .any(|c| self.is_subtype_in(c, s, false, ics)),
            Type::Class(_) | Type::Intersection(_) => self.is_subtype_class(t, s, ics),
            Type::Array(e) => match s {
                Type::Array(se) => {
                    if e.is_primitive() {
                        self.is_same_type_in(e, se, ics)
                    } else {
                        self.is_subtype_in(e, se, false, ics)
                    }
                }
                Type::Class(c) => {
                    c.class == self.syms.object
                        || c.class == self.syms.cloneable
                        || c.class == self.syms.serializable
                }
                Type::Error => true,
                _ => false,
            },
            Type::Infer(_) => match self.undet(t, ics) {
                Some(ic) => {
                    if t.exact_eq(s) || matches!(s, Type::Error) {
                        true
                    } else if matches!(s, Type::Null) {
                        false
                    } else {
                        self.add_bound_to(ic, ics, t, BoundKind::Upper, s);
                        true
                    }
                }
                None => {
                    let upper = self.upper_bound(t);
                    self.is_subtype_in(&upper, s, false, ics)
                }
            },
            Type::Error => true,
        }
    }

    fn is_subtype_class(&self, t: &Type, s: &Type, ics: Ics) -> bool {
        if let (Type::Class(tc), Type::Class(sc)) = (t, s)
            && sc.args.is_empty()
            && sc.outer.is_none()
        {
            if tc.args.is_empty() && tc.outer.is_none() {
                return self.is_subclass(tc.class, sc.class);
            }
            if sc.class == self.syms.object {
                return true;
            }
        }
        if let (Type::Class(tc), Type::Class(sc)) = (t, s)
            && tc.class == sc.class
            && sc.class != self.syms.object
        {
            return self.is_subtype_class_sup(t, s, t, ics);
        }
        let captured = match (t, s) {
            (Type::Class(_), Type::Class(_))
                if self.ecj
                    && !ics.is_empty()
                    && matches!(t, Type::Class(c) if c.args.iter().any(|a| matches!(a, Type::Wildcard(_)))) =>
            {
                Some(self.shared_capture(t))
            }
            _ => None,
        };
        let t = captured.as_ref().unwrap_or(t);
        let sup = match s {
            Type::Class(sc) => self.as_super(t, sc.class),
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => self.as_super_var(t, s),
            Type::Error => return true,
            _ => None,
        };
        let Some(sup) = sup else {
            return false;
        };
        self.is_subtype_class_sup(t, s, &sup, ics)
    }

    fn is_subtype_class_sup(&self, t: &Type, s: &Type, sup: &Type, ics: Ics) -> bool {
        let Type::Class(supc) = sup else {
            return self.is_subtype_in(sup, s, false, ics);
        };
        let Type::Class(sc) = s else {
            return false;
        };
        if supc.class != sc.class {
            return matches!(sup, Type::Error);
        }
        let wild_uppers = self.captured_wild_uppers(t, sup, s);
        if self.is_parameterized(s) && !self.contains_type_recursive(s, sup, &wild_uppers, ics) {
            return false;
        }
        match (&supc.outer, &sc.outer) {
            (Some(a), Some(b)) => self.is_subtype_in(a, b, false, ics),
            _ => true,
        }
    }

    fn shared_capture(&self, t: &Type) -> Type {
        let cacheable = !crate::types::contains_synthetic_var(t);
        let cached = if cacheable {
            self.wild_captures.get(self.model, t)
        } else {
            None
        };
        match cached {
            Some(cap) => cap,
            None => {
                let (cap, reads) = self.model.logged_reads(|| self.capture(t));
                let self_bounded = self.type_args(&cap).iter().any(|a| {
                    matches!(a, Type::Captured(cv) if crate::types::contains_synthetic_var(cv.upper()))
                });
                if cacheable && !self_bounded {
                    self.wild_captures.insert(t.clone(), cap.clone(), reads);
                }
                cap
            }
        }
    }

    fn captured_wild_uppers(&self, t: &Type, sup: &Type, s: &Type) -> Vec<Option<Type>> {
        let (sup_args, s_args) = (self.type_args(sup), self.type_args(s));
        let needed = sup_args
            .iter()
            .zip(s_args)
            .any(|(a, b)| is_super_bound(a) && !is_super_bound(b) && is_extends_bound(b));
        let wildcard_args =
            matches!(t, Type::Class(c) if c.args.iter().any(|a| matches!(a, Type::Wildcard(_))));
        if !needed || !wildcard_args {
            return Vec::new();
        }
        let Some(class) = sup.class_id() else {
            return Vec::new();
        };
        let cap = self.shared_capture(t);
        let Some(sup_cap) = self.as_super(&cap, class) else {
            return Vec::new();
        };
        sup_args
            .iter()
            .zip(self.type_args(&sup_cap))
            .map(|(a, c)| match (a, c) {
                (Type::Wildcard(w), Type::Captured(cv))
                    if is_super_bound(a) && !cv.is_fresh() && cv.wildcard == **w =>
                {
                    Some(cv.upper().clone())
                }
                _ => None,
            })
            .collect()
    }

    fn contains_type_recursive(
        &self,
        t: &Type,
        s: &Type,
        wild_uppers: &[Option<Type>],
        ics: Ics,
    ) -> bool {
        let present = CONTAINS_CACHE.with(|c| {
            c.borrow()
                .iter()
                .any(|(ct, cs)| ct.exact_eq(t) && cs.exact_eq(s))
        });
        if !present {
            CONTAINS_CACHE.with(|c| {
                c.borrow_mut().push((t.clone(), s.clone()));
            });
            let r = self.contains_class_args(t, s, wild_uppers, ics);
            CONTAINS_CACHE.with(|c| {
                let mut c = c.borrow_mut();
                if let Some(p) = c
                    .iter()
                    .rposition(|(ct, cs)| ct.exact_eq(t) && cs.exact_eq(s))
                {
                    c.remove(p);
                }
            });
            r
        } else {
            let rewritten = self.rewrite_supers(s);
            self.contains_class_args(t, &rewritten, &[], ics)
        }
    }

    fn contains_class_args(
        &self,
        t: &Type,
        s: &Type,
        wild_uppers: &[Option<Type>],
        ics: Ics,
    ) -> bool {
        let (ts, ss) = (self.type_args(t), self.type_args(s));
        let formals = match t {
            Type::Class(c) => self.own_type_params(c.class),
            _ => &[],
        };
        ts.len() == ss.len()
            && ts.iter().zip(ss).enumerate().all(|(i, (a, b))| {
                match wild_uppers.get(i).and_then(Option::as_ref) {
                    Some(upper) => self.contains_type_upper(a, b, upper, ics),
                    None => self.contains_type_formal(a, b, formals.get(i).copied(), ics),
                }
            })
    }

    fn contains_type_upper(&self, t: &Type, s: &Type, s_upper: &Type, ics: Ics) -> bool {
        if !is_extends_bound(t) || is_super_bound(t) || self.undet(s, ics).is_some() {
            return self.contains_type_in(t, s, ics);
        }
        self.is_subtype_in(s_upper, &self.wild_upper_bound(t), false, ics)
    }

    fn rewrite_supers(&self, t: &Type) -> Type {
        if !self.is_parameterized(t) {
            return t.clone();
        }
        let Type::Class(c) = t else {
            return t.clone();
        };
        let from = self.formals(c.class);
        let to = self.allparams(t);
        if from.is_empty() || from.len() != to.len() {
            return t.clone();
        }
        let mut changed = false;
        let mut rewrite = Vec::with_capacity(to.len());
        for orig in &to {
            let s = self.rewrite_supers(orig);
            if is_super_wildcard(&s) {
                rewrite.push(Type::Wildcard(Arc::new(Wildcard::Unbounded)));
                changed = true;
            } else if &s != orig {
                rewrite.push(Type::Wildcard(Arc::new(Wildcard::Extends(
                    self.wild_upper_bound(&s),
                ))));
                changed = true;
            } else {
                rewrite.push(s);
            }
        }
        if changed {
            self.subst(&self.declared_type(c.class), &from, &rewrite)
        } else {
            t.clone()
        }
    }

    pub fn is_subtype_unchecked(&self, t: &Type, s: &Type, warn: &mut Warner) -> bool {
        self.is_subtype_unchecked_in(t, s, warn, &[])
    }

    pub(crate) fn is_subtype_unchecked_in(
        &self,
        t: &Type,
        s: &Type,
        warn: &mut Warner,
        ics: Ics,
    ) -> bool {
        self.is_subtype_unchecked_internal(t, s, true, warn, ics)
    }

    fn is_subtype_unchecked_internal(
        &self,
        t: &Type,
        s: &Type,
        capture: bool,
        warn: &mut Warner,
        ics: Ics,
    ) -> bool {
        if let (Type::Array(te), Type::Array(se)) = (t, s) {
            if te.is_primitive() {
                return self.is_same_type_in(te, se, ics);
            }
            return self.is_subtype_unchecked_internal(te, se, false, warn, ics);
        }
        if self.is_subtype_in(t, s, capture, ics) {
            return true;
        }
        if is_type_var(t) || (matches!(t, Type::Infer(_)) && self.undet(t, ics).is_none()) {
            let upper = self.upper_bound(t);
            return self.is_subtype_unchecked_internal(&upper, s, false, warn, ics);
        }
        if let Type::Class(sc) = s
            && !self.is_raw(s)
            && let Some(t2) = self.as_super(t, sc.class)
            && self.is_raw(&t2)
        {
            if self.is_reifiable(s) {
                warn.silent_warn_unchecked();
            } else {
                warn.warn_unchecked();
            }
            return true;
        }
        false
    }

    pub(crate) fn is_super_type_in(&self, t: &Type, s: &Type, ics: Ics) -> bool {
        match t {
            Type::Error => true,
            Type::Infer(_) if self.undet(t, ics).is_some() => {
                if t.exact_eq(s) || matches!(s, Type::Error | Type::Null) {
                    return true;
                }
                if let Some(ic) = self.undet(t, ics) {
                    self.add_bound_to(ic, ics, t, BoundKind::Lower, s);
                }
                true
            }
            _ => self.is_subtype_in(s, t, true, ics),
        }
    }

    pub fn is_same_type(&self, t: &Type, s: &Type) -> bool {
        self.is_same_type_in(t, s, &[])
    }

    pub fn is_same_types(&self, ts: &[Type], ss: &[Type]) -> bool {
        ts.len() == ss.len() && ts.iter().zip(ss).all(|(a, b)| self.is_same_type(a, b))
    }

    pub(crate) fn is_same_type_in(&self, t: &Type, s: &Type, ics: Ics) -> bool {
        if t.exact_eq(s) || matches!(s, Type::Error) {
            return true;
        }
        if self.undet(s, ics).is_some() && self.undet(t, ics).is_none() {
            return self.is_same_type_in(s, t, ics);
        }
        match t {
            Type::Primitive(_) | Type::Void | Type::Null => false,
            Type::TypeVar(_) | Type::Captured(_) => {
                if is_type_var(s) || matches!(s, Type::Infer(_)) {
                    false
                } else if is_super_wildcard(s) {
                    let u = self.wild_upper_bound(s);
                    self.is_same_type_in(t, &u, ics)
                } else {
                    false
                }
            }
            Type::Wildcard(tw) => match s {
                Type::Wildcard(sw) => {
                    let same_kind = std::mem::discriminant(&**tw) == std::mem::discriminant(&**sw)
                        || (is_extends_bound(t) && is_extends_bound(s));
                    same_kind
                        && self.is_same_type_in(&wild_type(self, tw), &wild_type(self, sw), ics)
                }
                _ => false,
            },
            Type::Class(tc) => {
                if is_super_wildcard(s) {
                    let u = self.wild_upper_bound(s);
                    let l = self.wild_lower_bound(s);
                    return self.is_same_type_in(t, &u, ics) && self.is_same_type_in(t, &l, ics);
                }
                match s {
                    Type::Class(sc) => {
                        tc.class == sc.class
                            && self.same_outer(&tc.outer, &sc.outer, ics)
                            && self.contains_type_equivalent_list(
                                &tc.args,
                                &sc.args,
                                self.own_type_params(tc.class),
                                ics,
                            )
                    }
                    Type::Error => true,
                    _ => false,
                }
            }
            Type::Intersection(_) => {
                if is_super_wildcard(s) {
                    let u = self.wild_upper_bound(s);
                    let l = self.wild_lower_bound(s);
                    return self.is_same_type_in(t, &u, ics) && self.is_same_type_in(t, &l, ics);
                }
                match s {
                    Type::Intersection(_) => self.same_intersection(t, s, ics),
                    Type::Error => true,
                    _ => false,
                }
            }
            Type::Array(te) => match s {
                Type::Array(se) => self.is_same_type_in(te, se, ics),
                Type::Error => true,
                _ => false,
            },
            Type::Infer(_) => match self.undet(t, ics) {
                Some(ic) => {
                    if matches!(s, Type::Wildcard(_)) {
                        return false;
                    }
                    if matches!(s, Type::Error) {
                        return true;
                    }
                    self.add_bound_to(ic, ics, t, BoundKind::Eq, s);
                    true
                }
                None => {
                    if is_super_wildcard(s) {
                        let u = self.wild_upper_bound(s);
                        self.is_same_type_in(t, &u, ics)
                    } else {
                        false
                    }
                }
            },
            Type::Error => true,
        }
    }

    fn same_outer(&self, a: &Option<Type>, b: &Option<Type>, ics: Ics) -> bool {
        match (a, b) {
            (None, None) => true,
            (Some(x), Some(y)) => self.is_same_type_in(x, y, ics),
            (Some(x), None) | (None, Some(x)) => !self.is_parameterized(x),
        }
    }

    fn same_intersection(&self, t: &Type, s: &Type, ics: Ics) -> bool {
        match (self.supertype(t), self.supertype(s)) {
            (Some(a), Some(b)) => {
                if !self.is_same_type_in(&a, &b, ics) {
                    return false;
                }
            }
            (None, None) => {}
            _ => return false,
        }
        let mut tmap: Vec<(ClassId, Type)> = self
            .interfaces(t)
            .into_iter()
            .filter_map(|i| i.class_id().map(|c| (c, i)))
            .collect();
        for si in self.interfaces(s) {
            let Some(sid) = si.class_id() else {
                return false;
            };
            let Some(pos) = tmap.iter().position(|(c, _)| *c == sid) else {
                return false;
            };
            let (_, ti) = tmap.remove(pos);
            if !self.is_same_type_in(&ti, &si, ics) {
                return false;
            }
        }
        tmap.is_empty()
    }

    fn ecj_same_wildcards(&self, t: &Type, s: &Type, formal: Option<TypeVarId>) -> bool {
        let (Type::Wildcard(t), Type::Wildcard(s), Some(formal)) = (t, s, formal) else {
            return false;
        };
        match (&**t, &**s) {
            (Wildcard::Unbounded, Wildcard::Extends(bound))
            | (Wildcard::Extends(bound), Wildcard::Unbounded) => self
                .type_var_bounds(formal)
                .first()
                .is_some_and(|b| self.is_same_type(b, bound)),
            _ => false,
        }
    }

    fn contains_type_equivalent_list(
        &self,
        ts: &[Type],
        ss: &[Type],
        formals: &[TypeVarId],
        ics: Ics,
    ) -> bool {
        ts.len() == ss.len()
            && ts.iter().zip(ss).enumerate().all(|(i, (a, b))| {
                let formal = formals.get(i).copied();
                self.is_same_type_in(a, b, ics)
                    || self.ecj
                        && !crate::types::contains_infer(a)
                        && !crate::types::contains_infer(b)
                        && self.ecj_same_wildcards(a, b, formal)
                    || (!self.ecj
                        || crate::types::contains_infer(a)
                        || crate::types::contains_infer(b))
                        && (self.contains_type_formal(a, b, formal, ics)
                            && self.contains_type_formal(b, a, formal, ics))
            })
    }

    pub(crate) fn contains_type_equivalent(&self, t: &Type, s: &Type, ics: Ics) -> bool {
        self.is_same_type_in(t, s, ics)
            || (self.contains_type_in(t, s, ics) && self.contains_type_in(s, t, ics))
    }

    pub fn contains_type(&self, t: &Type, s: &Type) -> bool {
        self.contains_type_in(t, s, &[])
    }

    pub(crate) fn contains_type_in(&self, t: &Type, s: &Type, ics: Ics) -> bool {
        self.contains_type_formal(t, s, None, ics)
    }

    fn formal_wild_upper_bound(&self, s: &Type, formal: Option<TypeVarId>) -> Type {
        match (s, formal) {
            (Type::Wildcard(w), Some(f)) if !matches!(**w, Wildcard::Extends(_)) => {
                self.type_var_upper(f)
            }
            _ => self.wild_upper_bound(s),
        }
    }

    pub(crate) fn contains_type_formal(
        &self,
        t: &Type,
        s: &Type,
        formal: Option<TypeVarId>,
        ics: Ics,
    ) -> bool {
        match t {
            Type::Wildcard(tw) => {
                if self.undet(s, ics).is_some() {
                    return self.contained_by_in(s, t, ics);
                }
                if let Type::Wildcard(sw) = s
                    && tw == sw
                {
                    return true;
                }
                if let Type::Captured(c) = s
                    && c.wildcard == **tw
                {
                    return true;
                }
                (is_extends_bound(t)
                    || self.is_subtype_in(
                        &self.wild_lower_bound(t),
                        &self.wild_lower_bound(s),
                        false,
                        ics,
                    ))
                    && (is_super_bound(t)
                        || self.is_subtype_in(
                            &self.formal_wild_upper_bound(s, formal),
                            &self.wild_upper_bound(t),
                            false,
                            ics,
                        ))
            }
            Type::Infer(_) if self.undet(t, ics).is_some() => {
                if matches!(s, Type::Wildcard(_)) {
                    false
                } else {
                    self.is_same_type_in(t, s, ics)
                }
            }
            Type::Error => true,
            Type::Captured(c)
                if self.ecj
                    && !ics.is_empty()
                    && matches!(s, Type::Wildcard(w) if c.wildcard == **w) =>
            {
                true
            }
            _ => {
                if self.undet(s, ics).is_some() {
                    self.contained_by_in(s, t, ics)
                } else {
                    self.is_same_type_in(t, s, ics)
                }
            }
        }
    }

    pub(crate) fn contained_by_in(&self, t: &Type, s: &Type, ics: Ics) -> bool {
        if let Some(ic) = self.undet(t, ics) {
            if let Type::Wildcard(w) = s {
                match &**w {
                    Wildcard::Unbounded => {}
                    Wildcard::Extends(_) => {
                        let b = self.wild_upper_bound(s);
                        self.add_bound_to(ic, ics, t, BoundKind::Upper, &b);
                    }
                    Wildcard::Super(_) => {
                        let b = self.wild_lower_bound(s);
                        self.add_bound_to(ic, ics, t, BoundKind::Lower, &b);
                    }
                }
                return true;
            }
            return self.is_same_type_in(t, s, ics);
        }
        match t {
            Type::Error => true,
            _ => self.contains_type_in(s, t, ics),
        }
    }

    pub fn is_convertible(&self, t: &Type, s: &Type, warn: &mut Warner) -> bool {
        self.is_convertible_in(t, s, warn, &[])
    }

    pub(crate) fn is_convertible_in(
        &self,
        t: &Type,
        s: &Type,
        warn: &mut Warner,
        ics: Ics,
    ) -> bool {
        if matches!(t, Type::Error) {
            return true;
        }
        let tp = t.is_primitive();
        let sp = s.is_primitive();
        if tp == sp {
            return self.is_subtype_unchecked_in(t, s, warn, ics);
        }
        let tu = self.undet(t, ics).is_some();
        let su = self.undet(s, ics).is_some();
        if tu || su {
            return if tu {
                self.is_subtype_in(t, &self.boxed_type_or_type(s), true, ics)
            } else {
                self.is_subtype_in(&self.boxed_type_or_type(t), s, true, ics)
            };
        }
        if let Type::Primitive(p) = t {
            self.is_subtype_in(&self.boxed_type(*p), s, true, ics)
        } else {
            match self.unboxed_type(t) {
                Some(p) => self.is_subtype_in(&Type::Primitive(p), s, true, ics),
                None => false,
            }
        }
    }

    pub fn is_assignable(
        &self,
        t: &Type,
        s: &Type,
        constant: Option<i64>,
        warn: &mut Warner,
    ) -> bool {
        self.is_assignable_in(t, s, constant, warn, &[])
    }

    pub(crate) fn is_assignable_in(
        &self,
        t: &Type,
        s: &Type,
        constant: Option<i64>,
        warn: &mut Warner,
        ics: Ics,
    ) -> bool {
        if matches!(t, Type::Error) {
            return true;
        }
        if let (Type::Primitive(tp), Some(value)) = (t, constant)
            && self.is_primitive_subrange(*tp, PrimitiveType::Int)
        {
            match s {
                Type::Primitive(
                    sp @ (PrimitiveType::Byte
                    | PrimitiveType::Char
                    | PrimitiveType::Short
                    | PrimitiveType::Int),
                ) => {
                    if fits(*sp, value) {
                        return true;
                    }
                }
                Type::Class(_) => {
                    if let Some(
                        u @ (PrimitiveType::Byte | PrimitiveType::Char | PrimitiveType::Short),
                    ) = self.unboxed_type(s)
                    {
                        return self.is_assignable_in(t, &Type::Primitive(u), constant, warn, ics);
                    }
                }
                _ => {}
            }
        }
        self.is_convertible_in(t, s, warn, ics)
    }
}

fn wild_type(types: &Types, w: &Wildcard) -> Type {
    match w {
        Wildcard::Unbounded => types.object_type(),
        Wildcard::Extends(b) | Wildcard::Super(b) => b.clone(),
    }
}

fn primitive_subtype(types: &Types, t: PrimitiveType, s: PrimitiveType) -> bool {
    match t {
        PrimitiveType::Byte => s != PrimitiveType::Char && types.is_primitive_subrange(t, s),
        PrimitiveType::Char => s != PrimitiveType::Short && types.is_primitive_subrange(t, s),
        PrimitiveType::Boolean => s == PrimitiveType::Boolean,
        _ => types.is_primitive_subrange(t, s),
    }
}

pub(crate) fn fits(p: PrimitiveType, value: i64) -> bool {
    match p {
        PrimitiveType::Byte => (-128..=127).contains(&value),
        PrimitiveType::Char => (0..=0xFFFF).contains(&value),
        PrimitiveType::Short => (-32768..=32767).contains(&value),
        PrimitiveType::Int => (i32::MIN as i64..=i32::MAX as i64).contains(&value),
        _ => false,
    }
}
