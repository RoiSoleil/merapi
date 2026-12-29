use std::cell::{Cell, RefCell};
use std::sync::Arc;

use merapi_model::{
    ClassId, ClassType, Flags, IntersectionType, PrimitiveType, Type, TypeVarId, Wildcard,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::types::{Tsym, Types, contains_type_ref};
use crate::warn::Warner;

const SEALED_ARRAY_CASTS_SINCE: u32 = 21;
const DISJOINT_PAIRS_SEEN_SINCE: u32 = 22;
const DISJOINT_CLASSES_SINCE: u32 = 24;

thread_local! {
    static MISSING_PERMITTED: Cell<Option<ClassId>> = const { Cell::new(None) };
    static DISJOINT_CACHE: RefCell<Vec<(Type, Type)>> = const { RefCell::new(Vec::new()) };
}

fn with_pair<R>(t: &Type, s: &Type, revisit: R, f: impl FnOnce() -> R) -> R {
    let pair = (t.clone(), s.clone());
    let fresh = DISJOINT_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.contains(&pair) {
            false
        } else {
            c.push(pair.clone());
            true
        }
    });
    if !fresh {
        return revisit;
    }
    let r = f();
    DISJOINT_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some(p) = c.iter().rposition(|x| *x == pair) {
            c.remove(p);
        }
    });
    r
}

fn is_numeric(p: PrimitiveType) -> bool {
    p != PrimitiveType::Boolean
}

fn is_var(t: &Type) -> bool {
    matches!(t, Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_))
}

fn is_super_bound(t: &Type) -> bool {
    matches!(t, Type::Wildcard(w) if !matches!(**w, Wildcard::Extends(_)))
}

fn is_extends_bound(t: &Type) -> bool {
    matches!(t, Type::Wildcard(w) if !matches!(**w, Wildcard::Super(_)))
}

fn unbounded() -> Type {
    Type::Wildcard(Arc::new(Wildcard::Unbounded))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Extends,
    Super,
    Unbound,
}

fn wildcard_kind(w: &Wildcard) -> Kind {
    match w {
        Wildcard::Unbounded => Kind::Unbound,
        Wildcard::Extends(_) => Kind::Extends,
        Wildcard::Super(_) => Kind::Super,
    }
}

struct Rewriter {
    high: bool,
    rewrite_type_vars: bool,
    arg_map: FxHashMap<Type, Type>,
    seen: FxHashSet<Type>,
}

impl Types<'_> {
    pub fn is_castable(&self, t: &Type, s: &Type, warn: &mut Warner) -> bool {
        if t == s {
            return true;
        }
        if t.is_primitive() != s.is_primitive() {
            let t = self.skip_type_vars(t);
            return self.is_convertible(&t, s, warn)
                || match s {
                    Type::Primitive(p) => self.is_subtype(&self.boxed_type(*p), &t),
                    _ => false,
                };
        }
        let result = self.castable_visit(t, s, warn);
        if result
            && let (Type::Class(tc), Type::Class(sc)) = (t, s)
            && (self.class_flags(tc.class).contains(Flags::SEALED)
                || self.class_flags(sc.class).contains(Flags::SEALED))
        {
            if self.ecj {
                let mut seen = FxHashSet::default();
                return !self.are_disjoint_types(t, s, &mut seen);
            }
            return self.sealed_overlap(tc.class, sc.class).unwrap_or(false);
        }
        result
    }

    fn sealed_overlap(&self, t: ClassId, s: ClassId) -> Result<bool, ClassId> {
        let mut seen = FxHashSet::default();
        let disjoint = match self.javac < DISJOINT_CLASSES_SINCE {
            true => self.were_disjoint_classes(t, s, &mut seen),
            false => self.are_disjoint_classes(t, s, &mut seen),
        };
        disjoint.map(|disjoint| !disjoint).inspect_err(|&missing| {
            MISSING_PERMITTED.set(Some(missing));
        })
    }

    pub fn missing_permitted(&self, t: &Type, s: &Type) -> Option<ClassId> {
        MISSING_PERMITTED.set(None);
        self.is_castable(t, s, &mut Warner::new());
        MISSING_PERMITTED.take()
    }

    pub fn skip_type_vars(&self, t: &Type) -> Type {
        let mut cur = t.clone();
        let mut guard = 0;
        while is_var(&cur) && guard < 64 {
            cur = self.upper_bound(&cur);
            guard += 1;
        }
        cur
    }

    fn castable_visit(&self, t: &Type, s: &Type, warn: &mut Warner) -> bool {
        match t {
            Type::Error => true,
            Type::Primitive(p) => match s {
                Type::Error => true,
                Type::Primitive(q) => {
                    if is_numeric(*p) {
                        is_numeric(*q)
                    } else {
                        *q == PrimitiveType::Boolean
                    }
                }
                _ => false,
            },
            Type::Void => matches!(s, Type::Error),
            Type::Null => matches!(s, Type::Error) || self.is_subtype(t, s),
            Type::Wildcard(_) => {
                let u = self.wild_upper_bound(t);
                self.is_castable(&u, s, warn)
            }
            Type::Class(_) | Type::Intersection(_) => self.castable_class(t, s, warn),
            Type::Array(te) => match s {
                Type::Error | Type::Null => true,
                Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                    let mut nw = Warner::new();
                    if self.is_castable(s, t, &mut nw) {
                        warn.warn_unchecked();
                        true
                    } else {
                        false
                    }
                }
                Type::Class(_) | Type::Intersection(_) => self.is_subtype(t, s),
                Type::Array(se) => {
                    if te.is_primitive() || se.is_primitive() {
                        te == se
                    } else if self.javac < SEALED_ARRAY_CASTS_SINCE {
                        self.castable_visit(te, se, warn)
                    } else {
                        self.is_castable(te, se, warn)
                    }
                }
                _ => false,
            },
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => match s {
                Type::Error | Type::Null => true,
                Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                    if self.is_subtype(t, s) {
                        return true;
                    }
                    let mut nw = Warner::new();
                    if self.castable_bounds(t, s, &mut nw) {
                        warn.warn_unchecked();
                        true
                    } else {
                        false
                    }
                }
                _ => self.castable_bounds(t, s, warn),
            },
        }
    }

    fn ecj_components(&self, t: &Type) -> Vec<Type> {
        let mut components = self.direct_supertypes(t);
        let special = Flags::INTERFACE | Flags::ENUM;
        let is_class = |t: &Type| {
            let class = t.class_id();
            class.is_some_and(|c| !self.class_flags(c).intersects(special))
        };
        if components.first().is_some_and(|c| !is_class(c)) {
            components.sort_by_cached_key(|t| {
                let name = t.class_id().map(|c| self.model.class_name(c));
                let name = name.map(|n| n.as_str().replace(['/', '$'], "."));
                (!is_class(t), name)
            });
        }
        components
    }

    fn castable_bounds(&self, t: &Type, s: &Type, warn: &mut Warner) -> bool {
        let bound = self.upper_bound(t);
        match bound {
            Type::Intersection(_) if self.ecj => {
                let mut bounds = self.direct_supertypes(&bound).into_iter();
                bounds.all(|b| self.is_castable(&b, s, warn))
            }
            _ => self.is_castable(&bound, s, warn),
        }
    }

    fn castable_class(&self, t: &Type, s: &Type, warn: &mut Warner) -> bool {
        match s {
            Type::Error | Type::Null => return true,
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                let mut nw = Warner::new();
                return if self.is_castable(t, &self.upper_bound(s), &mut nw) {
                    warn.warn_unchecked();
                    true
                } else {
                    false
                };
            }
            _ => {}
        }
        let t_compound = matches!(t, Type::Intersection(_));
        let s_compound = matches!(s, Type::Intersection(_));
        if self.ecj && t_compound && !s_compound {
            for component in self.ecj_components(t) {
                let mut own = Warner::new();
                if self.is_castable(&component, s, &mut own) {
                    warn.merge(&own);
                    return true;
                }
            }
            return false;
        }
        if t_compound || s_compound {
            return if !t_compound || self.ecj {
                self.castable_compound(s, t, true, warn)
            } else {
                self.castable_compound(t, s, false, warn)
            };
        }
        if matches!(s, Type::Class(_) | Type::Array(_)) {
            let et = self.erasure(t);
            let es = self.erasure(s);
            let upcast = self.is_subtype(&et, &es);
            if upcast || self.is_subtype(&es, &et) {
                if !upcast && matches!(s, Type::Array(_)) {
                    if !self.is_reifiable(s) {
                        warn.warn_unchecked();
                    }
                    return true;
                } else if self.is_raw(s) {
                    return true;
                } else if self.is_raw(t) {
                    if !self.is_unbounded(s) {
                        warn.warn_unchecked();
                    }
                    return true;
                }
                let (a, b) = if upcast { (t, s) } else { (s, t) };
                let mut found = self.cast_subs(a, b, false);
                if found.is_none() {
                    found = self.cast_subs(a, b, true);
                }
                if let Some((a_high, a_low, high_sub, low_sub)) = found {
                    let ah = self.allparams(&a_high);
                    let al = self.allparams(&a_low);
                    let hs = self.allparams(&high_sub);
                    let ls = self.allparams(&low_sub);
                    if !self.disjoint_types(&ah, &hs)
                        && !self.disjoint_types(&ah, &ls)
                        && !self.disjoint_types(&al, &hs)
                        && !self.disjoint_types(&al, &ls)
                    {
                        let give = if upcast {
                            self.give_warning(a, b)
                        } else {
                            self.give_warning(b, a)
                        };
                        if give {
                            warn.warn_unchecked();
                        }
                        return true;
                    }
                }
                return if self.is_reifiable(s) {
                    let mut nw = Warner::new();
                    self.is_subtype_unchecked(a, b, &mut nw)
                } else {
                    self.is_subtype_unchecked(a, b, warn)
                };
            }
            if let (Type::Class(tc), Type::Class(sc)) = (t, s) {
                if self.is_interface(sc.class) {
                    return if !self.is_final(tc.class) {
                        self.side_cast(t, s, warn)
                    } else {
                        self.side_cast_final(t, s, warn)
                    };
                } else if self.is_interface(tc.class) {
                    return if !self.is_final(sc.class) {
                        self.side_cast(t, s, warn)
                    } else {
                        self.side_cast_final(t, s, warn)
                    };
                }
                return false;
            }
        }
        false
    }

    fn cast_subs(
        &self,
        a: &Type,
        b: &Type,
        rewrite_tvars: bool,
    ) -> Option<(Type, Type, Type, Type)> {
        let a_high = self.rewrite_quantifiers(a, true, rewrite_tvars);
        let a_low = self.rewrite_quantifiers(a, false, rewrite_tvars);
        let b_high = self.rewrite_quantifiers(b, true, rewrite_tvars);
        let b_low = self.rewrite_quantifiers(b, false, rewrite_tvars);
        let low_sym = a_low.class_id()?;
        let high_sym = a_high.class_id()?;
        let low_sub = self.as_sub(&b_low, low_sym)?;
        let high_sub = self.as_sub(&b_high, high_sym)?;
        Some((a_high, a_low, high_sub, low_sub))
    }

    fn castable_compound(&self, ct: &Type, s: &Type, reverse: bool, warn: &mut Warner) -> bool {
        let mut w = Warner::new();
        for c in self.direct_supertypes(ct) {
            w.clear();
            let ok = if reverse {
                self.is_castable(s, &c, &mut w)
            } else {
                self.is_castable(&c, s, &mut w)
            };
            if !ok {
                return false;
            }
        }
        if w.has_unchecked() {
            warn.warn_unchecked();
        }
        true
    }

    fn are_disjoint_classes(
        &self,
        ts: ClassId,
        ss: ClassId,
        seen: &mut FxHashSet<(ClassId, ClassId)>,
    ) -> Result<bool, ClassId> {
        if !seen.insert((ts, ss)) {
            return Ok(false);
        }
        let ti = self.is_interface(ts);
        let si = self.is_interface(ss);
        let sub = |a: ClassId, b: ClassId| self.is_subclass(a, b);
        if ti != si {
            let (isym, csym) = if ti { (ts, ss) } else { (ss, ts) };
            if !sub(csym, isym) {
                let cflags = self.class_flags(csym);
                if cflags.contains(Flags::FINAL) {
                    return Ok(true);
                } else if cflags.contains(Flags::SEALED) {
                    return self
                        .all_disjoint(csym, cflags, |p| self.are_disjoint_classes(isym, p, seen));
                } else if self.class_flags(isym).contains(Flags::SEALED) {
                    return self.all_disjoint(isym, Flags(0), |p| {
                        self.are_disjoint_classes(csym, p, seen)
                    });
                }
            }
        } else if !ti {
            return Ok(!sub(ss, ts) && !sub(ts, ss));
        } else if !sub(ts, ss) && !sub(ss, ts) {
            if self.class_flags(ts).contains(Flags::SEALED) {
                return self.all_disjoint(ts, Flags(0), |p| self.are_disjoint_classes(ss, p, seen));
            } else if self.class_flags(ss).contains(Flags::SEALED) {
                return self.all_disjoint(ss, Flags(0), |p| self.are_disjoint_classes(ts, p, seen));
            }
        }
        Ok(false)
    }

    fn were_disjoint_classes(
        &self,
        ts: ClassId,
        ss: ClassId,
        seen: &mut FxHashSet<(ClassId, ClassId)>,
    ) -> Result<bool, ClassId> {
        if !seen.insert((ts, ss)) {
            return Ok(false);
        }
        let disjoint = self.were_disjoint_unseen(ts, ss, seen);
        if self.javac < DISJOINT_PAIRS_SEEN_SINCE {
            seen.remove(&(ts, ss));
        }
        disjoint
    }

    fn were_disjoint_unseen(
        &self,
        ts: ClassId,
        ss: ClassId,
        seen: &mut FxHashSet<(ClassId, ClassId)>,
    ) -> Result<bool, ClassId> {
        let ti = self.is_interface(ts);
        let si = self.is_interface(ss);
        if self.is_subclass(ts, ss) || ti == si && self.is_subclass(ss, ts) {
            return Ok(false);
        }
        if ti && !si {
            return self.were_disjoint_classes(ss, ts, seen);
        }
        let tflags = self.class_flags(ts);
        if !ti && tflags.contains(Flags::FINAL) {
            return Ok(true);
        }
        let (sealed, flags, other) = match tflags.contains(Flags::SEALED) {
            true => (ts, tflags, ss),
            false => (ss, self.class_flags(ss), ts),
        };
        if !flags.contains(Flags::SEALED) {
            return Ok(false);
        }
        self.all_disjoint(sealed, flags, |p| {
            self.were_disjoint_classes(p, other, seen)
        })
    }

    fn all_disjoint(
        &self,
        sealed: ClassId,
        flags: Flags,
        mut disjoint: impl FnMut(ClassId) -> Result<bool, ClassId>,
    ) -> Result<bool, ClassId> {
        for p in self.permitted(sealed) {
            if self.model.is_missing(p) {
                return Err(p);
            }
            if !flags.contains(Flags::ENUM) && !disjoint(p)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn are_disjoint_types(&self, ts: &Type, ss: &Type, seen: &mut FxHashSet<(Type, Type)>) -> bool {
        if !seen.insert((ts.clone(), ss.clone())) {
            return false;
        }
        let (Some(tc), Some(sc)) = (ts.class_id(), ss.class_id()) else {
            return false;
        };
        let ti = self.is_interface(tc);
        let si = self.is_interface(sc);
        let sub = |a: ClassId, b: ClassId| self.is_subclass(a, b);
        if ti != si {
            let (isym, csym) = if ti { (ts, ss) } else { (ss, ts) };
            let (ic, cc) = if ti { (tc, sc) } else { (sc, tc) };
            if !sub(cc, ic) {
                let cflags = self.class_flags(cc);
                if cflags.contains(Flags::FINAL) {
                    return true;
                } else if cflags.contains(Flags::SEALED) {
                    return self
                        .permitted_types(csym)
                        .iter()
                        .all(|p| self.are_disjoint_types(isym, p, seen));
                } else if self.class_flags(ic).contains(Flags::SEALED) {
                    return self
                        .permitted_types(isym)
                        .iter()
                        .all(|p| self.are_disjoint_types(csym, p, seen));
                }
            }
        } else if !ti {
            return !sub(sc, tc) && !sub(tc, sc);
        } else if !sub(tc, sc) && !sub(sc, tc) {
            if self.class_flags(tc).contains(Flags::SEALED) {
                return self
                    .permitted_types(ts)
                    .iter()
                    .all(|p| self.are_disjoint_types(ss, p, seen));
            } else if self.class_flags(sc).contains(Flags::SEALED) {
                return self
                    .permitted_types(ss)
                    .iter()
                    .all(|p| self.are_disjoint_types(ts, p, seen));
            }
        }
        false
    }

    fn is_type_variable(t: &Type) -> bool {
        matches!(t, Type::TypeVar(_) | Type::Captured(_))
    }

    fn type_var_first_bound(&self, var: TypeVarId) -> Option<Type> {
        let info = self.model.type_var_info(var)?;
        if info.no_first_bound || info.missing_first_bound.is_some() {
            return None;
        }
        if let Some(bound) = &info.class_bound {
            if *bound == self.object_type() && info.interface_bounds.is_empty() {
                return None;
            }
            return Some(bound.clone());
        }
        if let Some(bound) = info.interface_bounds.first() {
            return Some(bound.clone());
        }
        Some(self.object_type())
    }

    fn type_var_upper_bound(&self, var: TypeVarId) -> Type {
        let Some(info) = self.model.type_var_info(var) else {
            return self.object_type();
        };
        if let Some(bound) = &info.class_bound {
            return bound.clone();
        }
        if let Some(bound) = info.interface_bounds.first() {
            return bound.clone();
        }
        self.object_type()
    }

    fn convert_eliminating_type_variables(
        &self,
        t: &Type,
        generic: Option<ClassId>,
        eliminated: &mut Vec<TypeVarId>,
    ) -> Type {
        match t {
            Type::Array(e) => {
                let inner = self.convert_eliminating_type_variables(e, generic, eliminated);
                if inner == **e {
                    t.clone()
                } else {
                    Type::Array(Arc::new(inner))
                }
            }
            Type::Class(c) => {
                let outer = c
                    .outer
                    .as_ref()
                    .map(|o| self.convert_eliminating_type_variables(o, generic, eliminated));
                let mut changed = outer != c.outer;
                let mut args = Vec::with_capacity(c.args.len());
                for arg in c.args.iter() {
                    let converted =
                        self.convert_eliminating_type_variables(arg, Some(c.class), eliminated);
                    if converted != *arg {
                        changed = true;
                    }
                    args.push(converted);
                }
                if !changed {
                    t.clone()
                } else {
                    Type::Class(Arc::new(ClassType {
                        class: c.class,
                        args: args.into_boxed_slice(),
                        outer,
                        union: false,
                    }))
                }
            }
            Type::TypeVar(var) => {
                let Some(generic) = generic else {
                    return t.clone();
                };
                if eliminated.contains(var) {
                    return unbounded();
                }
                let upper = self.type_var_upper_bound(*var);
                eliminated.push(*var);
                let substituted =
                    self.convert_eliminating_type_variables(&upper, Some(generic), eliminated);
                eliminated.pop();
                Type::Wildcard(Arc::new(Wildcard::Extends(substituted)))
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => t.clone(),
                Wildcard::Extends(b) => {
                    let converted = self.convert_eliminating_type_variables(b, generic, eliminated);
                    if converted == *b {
                        t.clone()
                    } else {
                        Type::Wildcard(Arc::new(Wildcard::Extends(converted)))
                    }
                }
                Wildcard::Super(b) => {
                    let converted = self.convert_eliminating_type_variables(b, generic, eliminated);
                    if converted == *b {
                        t.clone()
                    } else {
                        Type::Wildcard(Arc::new(Wildcard::Super(converted)))
                    }
                }
            },
            Type::Intersection(i) => {
                let mut changed = false;
                let components: Vec<Type> = i
                    .components
                    .iter()
                    .map(|c| {
                        let converted =
                            self.convert_eliminating_type_variables(c, generic, eliminated);
                        if converted != *c {
                            changed = true;
                        }
                        converted
                    })
                    .collect();
                if !changed {
                    t.clone()
                } else {
                    Type::Intersection(Arc::new(IntersectionType {
                        components: components.into_boxed_slice(),
                        all_interfaces: i.all_interfaces,
                    }))
                }
            }
            _ => t.clone(),
        }
    }

    fn argument_bounds(
        &self,
        arg: &Type,
        generic: ClassId,
        _rank: usize,
    ) -> Option<(Option<Type>, Option<Type>, bool)> {
        match arg {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => None,
                Wildcard::Extends(b) => Some((Some(b.clone()), None, false)),
                Wildcard::Super(b) => Some((None, Some(b.clone()), false)),
            },
            Type::Captured(c) => match &c.wildcard {
                Wildcard::Unbounded => None,
                Wildcard::Extends(b) => Some((Some(b.clone()), None, false)),
                Wildcard::Super(b) => Some((None, Some(b.clone()), false)),
            },
            Type::TypeVar(v) => {
                let upper = self.type_var_first_bound(*v)?;
                if matches!(upper, Type::Error) {
                    return None;
                }
                let mut eliminated = vec![*v];
                let converted =
                    self.convert_eliminating_type_variables(&upper, Some(generic), &mut eliminated);
                if matches!(converted, Type::Error) {
                    return None;
                }
                Some((Some(converted), None, true))
            }
            Type::Infer(_) => None,
            _ => Some((None, None, false)),
        }
    }

    fn type_final_for_distinct(&self, t: &Type) -> bool {
        match t {
            Type::Array(_) => true,
            Type::Class(_) => t.class_id().is_some_and(|c| self.is_final(c)),
            Type::TypeVar(v) => self
                .model
                .type_var_info(*v)
                .and_then(|i| i.class_bound.as_ref())
                .and_then(Type::class_id)
                .is_some_and(|c| self.is_final(c)),
            Type::Captured(c) => c.upper().class_id().is_some_and(|c| self.is_final(c)),
            _ => false,
        }
    }

    fn provable_distinct_sub_type(&self, this: &Type, other: &Type) -> bool {
        let other_interface = self.is_interface_type(other);
        let this_interface = self.is_interface_type(this);
        if other_interface {
            if this_interface {
                return false;
            }
            if self.type_final_for_distinct(this) {
                return !self.is_subtype(this, other);
            }
            return false;
        }
        if this_interface {
            if self.type_final_for_distinct(other) {
                return !self.is_subtype(this, other);
            }
            return false;
        }
        if !Self::is_type_variable(this) && !Self::is_type_variable(other) {
            return !self.is_subtype(this, other);
        }
        false
    }

    fn compatible_with(&self, lower: &Type, upper: &Type, upper_from_type_var: bool) -> bool {
        self.is_subtype(lower, upper)
            || (upper_from_type_var
                && lower.class_id() == Some(self.model().object_class())
                && self.is_interface_type(upper))
    }

    fn param_distinct(&self, a: &Type, b: &Type, generic: ClassId, rank: usize) -> bool {
        if self.is_same_type(a, b) {
            return false;
        }
        let Some((upper1, lower1, upper1_from_type_var)) = self.argument_bounds(a, generic, rank)
        else {
            return false;
        };
        let Some((upper2, lower2, upper2_from_type_var)) = self.argument_bounds(b, generic, rank)
        else {
            return false;
        };
        if let Some(lower1) = lower1 {
            if lower2.is_some() {
                return false;
            }
            if let Some(upper2) = upper2 {
                if Self::is_type_variable(&lower1) || Self::is_type_variable(&upper2) {
                    return false;
                }
                return !self.compatible_with(&lower1, &upper2, upper2_from_type_var);
            }
            if Self::is_type_variable(&lower1) || Self::is_type_variable(b) {
                return false;
            }
            return !self.compatible_with(&lower1, b, false);
        }
        if let Some(upper1) = upper1 {
            if let Some(lower2) = lower2 {
                return !self.compatible_with(&lower2, &upper1, upper1_from_type_var);
            }
            if let Some(upper2) = upper2 {
                return self.provable_distinct_sub_type(&upper1, &upper2)
                    && self.provable_distinct_sub_type(&upper2, &upper1);
            }
            return self.provable_distinct_sub_type(b, &upper1);
        }
        if let Some(lower2) = lower2 {
            if Self::is_type_variable(&lower2) || Self::is_type_variable(a) {
                return false;
            }
            return !self.compatible_with(&lower2, a, false);
        }
        if let Some(upper2) = upper2 {
            return self.provable_distinct_sub_type(a, &upper2);
        }
        true
    }

    pub fn distinct_enclosing(&self, a: &Type, b: &Type) -> Option<bool> {
        let (Type::Class(x), Type::Class(y)) = (a, b) else {
            return None;
        };
        if x.args.is_empty() || !Self::has_direct_wildcard(b) {
            return None;
        }
        Some(x.class != y.class || !self.is_equivalent_to(a, b))
    }

    fn has_direct_wildcard(t: &Type) -> bool {
        match t {
            Type::Class(c) => c
                .args
                .iter()
                .any(|a| matches!(a, Type::Wildcard(_) | Type::Intersection(_))),
            _ => false,
        }
    }

    fn is_equivalent_to(&self, a: &Type, b: &Type) -> bool {
        if a == b {
            return true;
        }
        let (Type::Class(ac), Type::Class(bc)) = (a, b) else {
            return false;
        };
        if ac.class != bc.class {
            return false;
        }
        if !self.class_flags(ac.class).contains(Flags::STATIC) {
            match (&ac.outer, &bc.outer) {
                (Some(ao), Some(bo)) => {
                    if Self::has_direct_wildcard(bo) {
                        if !self.is_equivalent_to(ao, bo) {
                            return false;
                        }
                    } else if !self.is_same_type(ao, bo) {
                        return false;
                    }
                }
                (Some(_), None) => return false,
                _ => {}
            }
        }
        ac.args.len() == bc.args.len()
            && ac
                .args
                .iter()
                .zip(bc.args.iter())
                .all(|(x, y)| self.is_type_argument_contained_by(x, y))
    }

    fn bound_compatible_with(&self, t: &Type, upper: &Type) -> bool {
        if upper.class_id() == Some(self.model().object_class()) {
            return true;
        }
        self.is_subtype(t, upper)
    }

    fn is_type_argument_contained_by(&self, t: &Type, s: &Type) -> bool {
        if t == s {
            return true;
        }
        if s.class_id() == Some(self.model().object_class())
            && matches!(t, Type::Wildcard(w) if matches!(&**w, Wildcard::Super(b) if b.class_id() == Some(self.model().object_class())))
        {
            return true;
        }
        if let Type::Wildcard(w) = s {
            let mut lower_bound = Some(t);
            let mut upper_bound = Some(t);
            match t {
                Type::Wildcard(tw) => match &**tw {
                    Wildcard::Extends(b) => {
                        upper_bound = Some(b);
                        lower_bound = None;
                    }
                    Wildcard::Super(b) => {
                        lower_bound = Some(b);
                    }
                    Wildcard::Unbounded => {
                        lower_bound = None;
                    }
                },
                Type::Captured(c) if !matches!(c.lower, Type::Null) => {
                    lower_bound = Some(&c.lower);
                }
                _ => {}
            }
            return match &**w {
                Wildcard::Unbounded => true,
                Wildcard::Extends(bound) => {
                    if bound == t {
                        return true;
                    }
                    upper_bound.is_some_and(|upper| self.bound_compatible_with(upper, bound))
                }
                Wildcard::Super(bound) => {
                    if bound == t {
                        return true;
                    }
                    lower_bound.is_some_and(|lower| self.bound_compatible_with(bound, lower))
                }
            };
        }
        if let Type::Class(sc) = s {
            let Type::Class(tc) = t else {
                return false;
            };
            if tc.class != sc.class {
                return false;
            }
            if !self.class_flags(tc.class).contains(Flags::STATIC) {
                match (&tc.outer, &sc.outer) {
                    (Some(ao), Some(bo)) => {
                        if Self::has_direct_wildcard(bo) {
                            if !self.is_type_argument_contained_by(ao, bo) {
                                return false;
                            }
                        } else if !self.is_same_type(ao, bo) {
                            return false;
                        }
                    }
                    (Some(_), None) => return false,
                    _ => {}
                }
            }
            if tc.args.len() != sc.args.len() {
                return false;
            }
            let formals = self.own_type_params(tc.class);
            for (i, (x, y)) in tc.args.iter().zip(sc.args.iter()).enumerate() {
                if x == y {
                    continue;
                }
                let kind = |t: &Type| match t {
                    Type::Class(_) => 0u8,
                    Type::Wildcard(_) | Type::Intersection(_) => 1,
                    _ => 2,
                };
                if kind(x) != kind(y) {
                    return false;
                }
                match kind(x) {
                    0 => {
                        if !self.is_type_argument_contained_by(x, y) {
                            return false;
                        }
                    }
                    1 => {
                        let formal_upper = formals
                            .get(i)
                            .and_then(|v| self.type_var_first_bound(*v))
                            .unwrap_or_else(|| self.object_type());
                        let (Type::Wildcard(wx), Type::Wildcard(wy)) = (x, y) else {
                            return false;
                        };
                        let matched = match (&**wx, &**wy) {
                            (Wildcard::Extends(bx), Wildcard::Unbounded) => *bx == formal_upper,
                            (Wildcard::Unbounded, Wildcard::Extends(by)) => *by == formal_upper,
                            _ => false,
                        };
                        if !matched {
                            return false;
                        }
                    }
                    _ => return false,
                }
            }
            return true;
        }
        false
    }

    fn provided_type_distinct(&self, a: &Type, b: &Type) -> bool {
        let (Type::Class(ac), Type::Class(bc)) = (a, b) else {
            return false;
        };
        if ac.class != bc.class {
            return true;
        }
        if !self.class_flags(ac.class).contains(Flags::STATIC) {
            match (&ac.outer, &bc.outer) {
                (Some(ao), Some(bo)) => {
                    if Self::has_direct_wildcard(bo) {
                        if !self.is_equivalent_to(ao, bo) {
                            return true;
                        }
                    } else if self.provided_type_distinct(ao, bo) {
                        return true;
                    }
                }
                (Some(_), None) => return true,
                _ => {}
            }
        }
        if ac.args.len() != bc.args.len() {
            if ac.args.is_empty() || bc.args.is_empty() {
                return false;
            }
            return true;
        }
        ac.args
            .iter()
            .zip(bc.args.iter())
            .enumerate()
            .any(|(i, (x, y))| self.param_distinct(x, y, ac.class, i))
    }

    fn permitted_types(&self, sealed: &Type) -> Vec<Type> {
        let Some(class) = sealed.class_id() else {
            return Vec::new();
        };
        let parameterized = self.is_parameterized(sealed);
        let mut out = Vec::new();
        for p in self.permitted(class) {
            let pty = self.declared_type(p);
            let Some(sup) = self.as_super(&pty, class) else {
                continue;
            };
            if self.provided_type_distinct(&sup, sealed) {
                continue;
            }
            if !parameterized {
                out.push(Type::class(p));
                continue;
            }
            let mut map: Vec<(Type, Type)> = Vec::new();
            let mut current = Some(sealed.clone());
            let mut sooper = Some(sup);
            while let Some(cur) = current {
                let Some(sop) = sooper else {
                    break;
                };
                if let (Type::Class(cc), Type::Class(sc)) = (&cur, &sop)
                    && cc.args.len() == sc.args.len()
                {
                    for (t, arg) in sc.args.iter().zip(cc.args.iter()) {
                        if Self::is_type_variable(t) {
                            if let Some(slot) = map.iter_mut().find(|(k, _)| k == t) {
                                slot.1 = arg.clone();
                            } else {
                                map.push((t.clone(), arg.clone()));
                            }
                        }
                    }
                }
                current = match &cur {
                    Type::Class(c) => c.outer.clone(),
                    _ => None,
                };
                sooper = match &sop {
                    Type::Class(c) => c.outer.clone(),
                    _ => None,
                };
            }
            let mut vars = Vec::new();
            collect_type_vars(&pty, &mut vars);
            let mut from = Vec::new();
            let mut to = Vec::new();
            for v in vars {
                from.push(v.clone());
                if let Some((_, arg)) = map.iter().find(|(k, _)| k == &v) {
                    to.push(arg.clone());
                } else {
                    to.push(Type::Wildcard(Arc::new(Wildcard::Unbounded)));
                }
            }
            let sub = if from.is_empty() {
                pty
            } else {
                self.subst(&pty, &from, &to)
            };
            out.push(sub);
        }
        out
    }

    fn permitted(&self, class: ClassId) -> Vec<ClassId> {
        self.info(class)
            .map(|i| i.permitted_subclasses.to_vec())
            .unwrap_or_default()
    }

    pub fn disjoint_types(&self, ts: &[Type], ss: &[Type]) -> bool {
        ts.iter().zip(ss).any(|(t, s)| self.disjoint_type(t, s))
    }

    pub fn disjoint_type(&self, t: &Type, s: &Type) -> bool {
        match t {
            Type::Wildcard(tw) => {
                let tk = wildcard_kind(tw);
                if tk == Kind::Unbound {
                    return false;
                }
                let tbound = match &**tw {
                    Wildcard::Extends(b) | Wildcard::Super(b) => b.clone(),
                    Wildcard::Unbounded => self.object_type(),
                };
                let Type::Wildcard(sw) = s else {
                    return if tk == Kind::Extends {
                        self.not_soft_subtype_recursive(s, &tbound)
                    } else {
                        self.not_soft_subtype_recursive(&tbound, s)
                    };
                };
                let sk = wildcard_kind(sw);
                if sk == Kind::Unbound {
                    return false;
                }
                match (tk, sk) {
                    (Kind::Extends, Kind::Extends) => {
                        !self.is_castable_recursive(&tbound, &self.wild_upper_bound(s))
                    }
                    (Kind::Extends, Kind::Super) => {
                        self.not_soft_subtype_recursive(&self.wild_lower_bound(s), &tbound)
                    }
                    (Kind::Super, Kind::Extends) => {
                        self.not_soft_subtype_recursive(&tbound, &self.wild_upper_bound(s))
                    }
                    _ => false,
                }
            }
            _ => {
                if matches!(s, Type::Wildcard(_)) {
                    self.disjoint_type(s, t)
                } else {
                    self.not_soft_subtype_recursive(t, s) || self.not_soft_subtype_recursive(s, t)
                }
            }
        }
    }

    fn is_castable_recursive(&self, t: &Type, s: &Type) -> bool {
        with_pair(t, s, true, || {
            let mut w = Warner::new();
            self.is_castable(t, s, &mut w)
        })
    }

    fn not_soft_subtype_recursive(&self, t: &Type, s: &Type) -> bool {
        with_pair(t, s, false, || self.not_soft_subtype(t, s))
    }

    pub fn not_soft_subtype(&self, t: &Type, s: &Type) -> bool {
        if t == s {
            return false;
        }
        if let Type::TypeVar(_) | Type::Captured(_) = t {
            let mut w = Warner::new();
            return !self.is_castable(&self.upper_bound(t), &self.relax_bound(s), &mut w);
        }
        let s = if matches!(s, Type::Wildcard(_)) {
            s.clone()
        } else {
            self.cvar_upper_bound(s)
        };
        !self.is_subtype(t, &self.relax_bound(&s))
    }

    fn relax_bound(&self, t: &Type) -> Type {
        if matches!(t, Type::TypeVar(_) | Type::Captured(_)) {
            let skipped = self.skip_type_vars(t);
            self.rewrite_quantifiers(&skipped, true, true)
        } else {
            t.clone()
        }
    }

    pub(crate) fn rewrite_quantifiers(
        &self,
        t: &Type,
        high: bool,
        rewrite_type_vars: bool,
    ) -> Type {
        let mut r = Rewriter {
            high,
            rewrite_type_vars,
            arg_map: FxHashMap::default(),
            seen: FxHashSet::default(),
        };
        self.rewrite_visit(&mut r, t)
    }

    fn rewrite_visit(&self, r: &mut Rewriter, t: &Type) -> Type {
        match t {
            Type::Class(c) => {
                let params = self.allparams(t);
                if params.is_empty() {
                    return t.clone();
                }
                let mut changed = false;
                let mut rewritten = Vec::with_capacity(params.len());
                for arg in &params {
                    let bound = match r.arg_map.get(arg) {
                        Some(b) => b.clone(),
                        None => {
                            let b = self.rewrite_visit(r, arg);
                            r.arg_map.insert(arg.clone(), b.clone());
                            b
                        }
                    };
                    if &bound != arg {
                        changed = true;
                    }
                    rewritten.push(bound);
                }
                if changed {
                    let formals = self.formals(c.class);
                    self.subst(&self.declared_type(c.class), &formals, &rewritten)
                } else {
                    t.clone()
                }
            }
            Type::Captured(cap) => {
                let w_bound = match &cap.wildcard {
                    Wildcard::Unbounded => self.object_type(),
                    Wildcard::Extends(b) | Wildcard::Super(b) => b.clone(),
                };
                let bound = if contains_type_ref(&w_bound, t) {
                    self.erasure(&w_bound)
                } else {
                    self.rewrite_visit(r, &w_bound)
                };
                let visited = self.rewrite_visit(r, &bound);
                self.rewrite_as_wildcard(r, visited, wildcard_kind(&cap.wildcard))
            }
            Type::TypeVar(_) => {
                if r.seen.insert(t.clone()) {
                    if r.rewrite_type_vars {
                        let upper = self.upper_bound(t);
                        let bound = if contains_type_ref(&upper, t) {
                            self.erasure(&upper)
                        } else {
                            self.rewrite_visit(r, &upper)
                        };
                        self.rewrite_as_wildcard(r, bound, Kind::Extends)
                    } else {
                        t.clone()
                    }
                } else if r.rewrite_type_vars {
                    self.make_extends_wildcard(self.object_type())
                } else {
                    t.clone()
                }
            }
            Type::Wildcard(w) => {
                let ty = match &**w {
                    Wildcard::Unbounded => self.object_type(),
                    Wildcard::Extends(b) | Wildcard::Super(b) => b.clone(),
                };
                let bound2 = self.rewrite_visit(r, &ty);
                if bound2 == ty {
                    t.clone()
                } else {
                    self.rewrite_as_wildcard(r, bound2, wildcard_kind(w))
                }
            }
            _ => t.clone(),
        }
    }

    fn rewrite_as_wildcard(&self, r: &Rewriter, bound: Type, kind: Kind) -> Type {
        match kind {
            Kind::Extends => {
                if r.high {
                    self.make_extends_wildcard(self.b_bound(r.high, bound))
                } else {
                    self.make_extends_wildcard(self.object_type())
                }
            }
            Kind::Super => {
                if r.high {
                    self.make_super_wildcard(Type::Null)
                } else {
                    self.make_super_wildcard(self.b_bound(r.high, bound))
                }
            }
            Kind::Unbound => self.make_extends_wildcard(self.object_type()),
        }
    }

    fn b_bound(&self, high: bool, mut t: Type) -> Type {
        while let Type::Wildcard(w) = &t {
            t = match (&**w, high) {
                (Wildcard::Extends(b), true) => b.clone(),
                (Wildcard::Super(b), false) => b.clone(),
                (_, true) => self.object_type(),
                (_, false) => Type::Null,
            };
        }
        t
    }

    fn make_extends_wildcard(&self, bound: Type) -> Type {
        if self.is_object(&bound) {
            unbounded()
        } else {
            Type::Wildcard(Arc::new(Wildcard::Extends(bound)))
        }
    }

    fn make_super_wildcard(&self, bound: Type) -> Type {
        if matches!(bound, Type::Null) {
            unbounded()
        } else {
            Type::Wildcard(Arc::new(Wildcard::Super(bound)))
        }
    }

    pub fn as_sub(&self, t: &Type, sym: ClassId) -> Option<Type> {
        match t {
            Type::Class(c) => {
                if c.class == sym {
                    return Some(t.clone());
                }
                let declared = self.declared_type(sym);
                let base = self.as_super(&declared, c.class)?;
                let (from, to) = self.adapt(&base, t)?;
                let res = self.subst(&declared, &from, &to);
                if !self.is_subtype(&res, t) {
                    return None;
                }
                let open: Vec<Type> = self
                    .formals(sym)
                    .iter()
                    .filter(|l| contains_type_ref(&res, l) && !contains_type_ref(t, l))
                    .cloned()
                    .collect();
                if open.is_empty() {
                    Some(res)
                } else if self.is_raw(t) {
                    Some(self.erasure(&res))
                } else {
                    let qs: Vec<Type> = open.iter().map(|_| unbounded()).collect();
                    Some(self.subst(&res, &open, &qs))
                }
            }
            Type::Error => Some(t.clone()),
            _ => None,
        }
    }

    pub(crate) fn adapt(&self, source: &Type, target: &Type) -> Option<(Vec<Type>, Vec<Type>)> {
        let mut from: Vec<Type> = Vec::new();
        let mut mapping: FxHashMap<Tsym, Type> = FxHashMap::default();
        let mut cache: Vec<(Type, Type)> = Vec::new();
        self.adapt_visit(source, target, &mut from, &mut mapping, &mut cache)?;
        let to = from
            .iter()
            .map(|f| mapping.get(&self.tsym(f)).cloned().unwrap_or(Type::Error))
            .collect();
        Some((from, to))
    }

    fn adapt_visit(
        &self,
        source: &Type,
        target: &Type,
        from: &mut Vec<Type>,
        mapping: &mut FxHashMap<Tsym, Type>,
        cache: &mut Vec<(Type, Type)>,
    ) -> Option<()> {
        match source {
            Type::Class(_) => {
                if matches!(target, Type::Class(_)) {
                    let s = self.allparams(source);
                    let t = self.allparams(target);
                    if s.len() == t.len() {
                        for (a, b) in s.iter().zip(&t) {
                            self.adapt_recursive(a, b, from, mapping, cache)?;
                        }
                    }
                }
                Some(())
            }
            Type::Array(se) => {
                if let Type::Array(te) = target {
                    self.adapt_recursive(se, te, from, mapping, cache)?;
                }
                Some(())
            }
            Type::Wildcard(_) => {
                if is_extends_bound(source) {
                    let a = self.wild_upper_bound(source);
                    let b = self.wild_upper_bound(target);
                    self.adapt_recursive(&a, &b, from, mapping, cache)
                } else {
                    let a = self.wild_lower_bound(source);
                    let b = self.wild_lower_bound(target);
                    self.adapt_recursive(&a, &b, from, mapping, cache)
                }
            }
            Type::TypeVar(_) | Type::Captured(_) => {
                let key = self.tsym(source);
                let val = match mapping.get(&key) {
                    Some(val) => {
                        if is_super_bound(val) && is_super_bound(target) {
                            if self.is_subtype(
                                &self.wild_lower_bound(val),
                                &self.wild_lower_bound(target),
                            ) {
                                target.clone()
                            } else {
                                val.clone()
                            }
                        } else if is_extends_bound(val) && is_extends_bound(target) {
                            if self.is_subtype(
                                &self.wild_upper_bound(val),
                                &self.wild_upper_bound(target),
                            ) {
                                val.clone()
                            } else {
                                target.clone()
                            }
                        } else if !self.is_same_type(val, target) {
                            return None;
                        } else {
                            val.clone()
                        }
                    }
                    None => {
                        from.push(source.clone());
                        target.clone()
                    }
                };
                mapping.insert(key, val);
                Some(())
            }
            _ => Some(()),
        }
    }

    fn adapt_recursive(
        &self,
        source: &Type,
        target: &Type,
        from: &mut Vec<Type>,
        mapping: &mut FxHashMap<Tsym, Type>,
        cache: &mut Vec<(Type, Type)>,
    ) -> Option<()> {
        let pair = (source.clone(), target.clone());
        if cache.contains(&pair) {
            return Some(());
        }
        cache.push(pair);
        let r = self.adapt_visit(source, target, from, mapping, cache);
        cache.pop();
        r
    }

    fn give_warning(&self, from: &Type, to: &Type) -> bool {
        let bounds = if matches!(to, Type::Intersection(_)) {
            self.direct_supertypes(to)
        } else {
            vec![to.clone()]
        };
        for b in &bounds {
            let sub_from = b.class_id().and_then(|c| self.as_sub(from, c));
            if self.is_parameterized(b)
                && !(self.is_unbounded(b)
                    || self.is_subtype(from, b)
                    || sub_from
                        .as_ref()
                        .is_some_and(|sf| self.contains_sub_params(b, sf)))
            {
                return true;
            }
        }
        false
    }

    fn contains_sub_params(&self, t: &Type, sub: &Type) -> bool {
        let Some(formals) = sub.class_id().map(|c| self.formals(c)) else {
            return false;
        };
        let (ts, ss) = (self.allparams(t), self.allparams(sub));
        ts.len() == ss.len()
            && ts.iter().zip(&ss).enumerate().all(|(i, (a, b))| {
                let formal = match formals.get(i) {
                    Some(Type::TypeVar(v)) if !self.ecj => Some(*v),
                    _ => None,
                };
                self.contains_type_formal(a, b, formal, &[])
            })
    }

    pub fn is_unbounded(&self, t: &Type) -> bool {
        let Type::Class(c) = t else {
            return true;
        };
        let formals = self.formals(c.class);
        let args = self.allparams(t);
        for (f, a) in formals.iter().zip(&args) {
            let ok = match a {
                Type::Wildcard(w) => match &**w {
                    Wildcard::Unbounded => true,
                    Wildcard::Extends(b) => match f {
                        Type::TypeVar(v) => self.is_subtype_no_capture(&self.type_var_upper(*v), b),
                        _ => false,
                    },
                    Wildcard::Super(_) => false,
                },
                _ => false,
            };
            if !ok {
                return false;
            }
        }
        true
    }

    fn side_cast(&self, from: &Type, to: &Type, warn: &mut Warner) -> bool {
        let (from, to, reverse) = match to.class_id() {
            Some(c) if !self.is_interface(c) => (to, from, true),
            _ => (from, to, false),
        };
        let common = self.supertype_closure(to, &self.erasure(from));
        let mut give = common.is_empty();
        for cs in &common {
            let Some(csym) = cs.class_id() else {
                continue;
            };
            let Some(t1) = self.as_super(from, csym) else {
                continue;
            };
            let t2 = cs;
            if self.disjoint_types(self.type_args(&t1), self.type_args(t2)) {
                return false;
            }
            give = give
                || if reverse {
                    self.give_warning(t2, &t1)
                } else {
                    self.give_warning(&t1, t2)
                };
        }
        if give && !self.is_reifiable(if reverse { from } else { to }) {
            warn.warn_unchecked();
        }
        true
    }

    fn side_cast_final(&self, from: &Type, to: &Type, warn: &mut Warner) -> bool {
        let target = to;
        let (from, to, reverse) = match to.class_id() {
            Some(c) if !self.is_interface(c) => (to, from, true),
            _ => (from, to, false),
        };
        let Some(tsym) = to.class_id() else {
            return false;
        };
        let Some(t1) = self.as_super(from, tsym) else {
            return false;
        };
        let t2 = to;
        if self.disjoint_types(self.type_args(&t1), self.type_args(t2)) {
            return false;
        }
        if !self.is_reifiable(target)
            && (if reverse {
                self.give_warning(t2, &t1)
            } else {
                self.give_warning(&t1, t2)
            })
        {
            warn.warn_unchecked();
        }
        true
    }

    fn supertype_closure(&self, t: &Type, s: &Type) -> Vec<Type> {
        let mut cl: Vec<Type> = Vec::new();
        for l in self.interfaces(t) {
            if self.is_subtype(s, &self.erasure(&l)) {
                cl = self.insert(&cl, &l);
            } else {
                let sub = self.supertype_closure(&l, s);
                cl = self.union(&cl, &sub);
            }
        }
        cl
    }

    pub fn is_unchecked_cast(&self, t: &Type, s: &Type) -> Option<bool> {
        let mut w = Warner::new();
        self.is_castable(t, s, &mut w)
            .then_some(w.has_non_silent_unchecked())
    }
}

fn collect_type_vars(t: &Type, out: &mut Vec<Type>) {
    match t {
        Type::TypeVar(_) | Type::Captured(_) => {
            if !out.contains(t) {
                out.push(t.clone());
            }
        }
        Type::Class(c) => {
            if let Some(outer) = &c.outer {
                collect_type_vars(outer, out);
            }
            for arg in &c.args {
                collect_type_vars(arg, out);
            }
        }
        Type::Array(e) => collect_type_vars(e, out),
        Type::Wildcard(w) => match &**w {
            Wildcard::Extends(b) | Wildcard::Super(b) => collect_type_vars(b, out),
            Wildcard::Unbounded => {}
        },
        Type::Intersection(i) => {
            for c in &i.components {
                collect_type_vars(c, out);
            }
        }
        _ => {}
    }
}
