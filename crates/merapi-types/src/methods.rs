use std::sync::Arc;

use merapi_model::{ClassId, Flags, MethodId, Type, TypeVarId, TypeVarInfo, TypeVarOwner};

use crate::types::{Types, exact_slice_eq};
use crate::warn::Warner;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MethodType {
    pub tvars: Box<[TypeVarId]>,
    pub bounds: Option<Box<[Type]>>,
    pub params: Box<[Type]>,
    pub ret: Type,
    pub throws: Box<[Type]>,
}

impl MethodType {
    pub fn new(params: Vec<Type>, ret: Type, throws: Vec<Type>) -> MethodType {
        MethodType {
            tvars: Box::new([]),
            bounds: None,
            params: params.into_boxed_slice(),
            ret,
            throws: throws.into_boxed_slice(),
        }
    }

    pub fn is_generic(&self) -> bool {
        !self.tvars.is_empty()
    }

    pub fn tvar_types(&self) -> Vec<Type> {
        self.tvars.iter().map(|&v| Type::TypeVar(v)).collect()
    }
}

fn cacheable_site(site: &Type) -> bool {
    let Type::Class(c) = site else {
        return false;
    };
    if c.args.is_empty() && c.outer.is_none() {
        return true;
    }
    !crate::types::mentions(site, &mut |t| {
        matches!(
            t,
            Type::Infer(_) | Type::Captured(_) | Type::Intersection(_)
        )
    })
}

fn method_mentions(mt: &MethodType, targets: &[Type]) -> bool {
    mt.params
        .iter()
        .any(|p| crate::types::contains_any(p, targets))
        || crate::types::contains_any(&mt.ret, targets)
        || mt
            .throws
            .iter()
            .any(|t| crate::types::contains_any(t, targets))
}

impl Types<'_> {
    pub fn return_mentions_own_type_params(&self, m: MethodId) -> bool {
        let Some(info) = self.model.method(m) else {
            return true;
        };
        let tvars = &info.type_params;
        !tvars.is_empty()
            && crate::types::mentions(
                &info.ret,
                &mut |t| matches!(t, Type::TypeVar(v) if tvars.contains(v)),
            )
    }

    pub fn declared_method_type(&self, m: MethodId) -> Option<MethodType> {
        self.declared_cached(m).map(|arc| (*arc).clone())
    }

    fn declared_cached(&self, m: MethodId) -> Option<Arc<MethodType>> {
        let key = crate::types::method_key(m);
        let cached = self.declared_cache.read().get(&key).cloned();
        if let Some(found) = cached {
            if self.model.completion_reads_tracked() {
                let _ = self.model.complete(m.class);
            }
            return Some(found);
        }
        let info = self.model.method(m)?;
        let arc = Arc::new(MethodType {
            tvars: info.type_params.clone(),
            bounds: None,
            params: info.params.clone(),
            ret: info.ret.clone(),
            throws: info.throws.clone(),
        });
        self.declared_cache.write().insert(key, arc.clone());
        Some(arc)
    }

    pub fn method_flags(&self, m: MethodId) -> Flags {
        self.model.method(m).map(|i| i.flags).unwrap_or_default()
    }

    pub fn tvar_upper_in(&self, mt: &MethodType, i: usize) -> Type {
        match &mt.bounds {
            Some(b) => b[i].clone(),
            None => self.type_var_upper(mt.tvars[i]),
        }
    }

    fn with_tvar_upper_in<R>(&self, mt: &MethodType, i: usize, f: impl FnOnce(&Type) -> R) -> R {
        match &mt.bounds {
            Some(b) => f(&b[i]),
            None => self.with_type_var_upper(mt.tvars[i], f),
        }
    }

    pub fn tvar_bounds_in(&self, mt: &MethodType, i: usize) -> Vec<Type> {
        match &mt.bounds {
            Some(b) => match &b[i] {
                Type::Intersection(it) => it.explicit_components().to_vec(),
                other => vec![other.clone()],
            },
            None => self.type_var_bounds(mt.tvars[i]),
        }
    }

    fn declared_method_type_arc(&self, m: MethodId) -> Arc<MethodType> {
        self.declared_cached(m)
            .unwrap_or_else(|| Arc::new(MethodType::new(Vec::new(), Type::Error, Vec::new())))
    }

    pub fn method_type(&self, site: &Type, m: MethodId) -> Arc<MethodType> {
        if matches!(
            site,
            Type::Error | Type::Primitive(_) | Type::Null | Type::Void
        ) {
            return self.declared_method_type_arc(m);
        }
        let tracked = self.model.completion_reads_tracked();
        let plain_class = match site {
            Type::Class(c) if c.args.is_empty() && c.outer.is_none() => Some(c.class),
            _ => None,
        };
        let method_key = crate::types::method_key(m);
        let plain_key = plain_class.map(|class| (crate::types::pair_key(class, m.class), m.index));
        if !tracked {
            let cached = match (plain_class, plain_key) {
                (Some(_), Some(key)) => self.method_type_plain_cache.read().get(&key).cloned(),
                (None, _) if matches!(site, Type::Class(_)) => self
                    .method_type_cache
                    .read()
                    .get(site)
                    .and_then(|methods| methods.get(&method_key))
                    .cloned(),
                _ => None,
            };
            if let Some(found) = cached {
                return found;
            }
        }
        let failures = merapi_model::transient_failures();
        let Some(mt) = self.declared_cached(m) else {
            return Arc::new(MethodType::new(Vec::new(), Type::Error, Vec::new()));
        };
        let result = if self.method_flags(m).contains(Flags::STATIC) {
            mt
        } else {
            match self.member_subst(site, m.class) {
                MemberSubst::None => mt,
                MemberSubst::Erase => Arc::new(self.erase_method_type(&mt)),
                MemberSubst::Subst(from, to) => {
                    if mt.tvars.is_empty() && !method_mentions(&mt, &from) {
                        mt
                    } else {
                        Arc::new(self.subst_method_type(&mt, &from, &to))
                    }
                }
            }
        };
        if !self.model.completion_reads_tracked() && merapi_model::transient_failures() == failures
        {
            if let Some(key) = plain_key {
                self.method_type_plain_cache
                    .write()
                    .insert(key, result.clone());
            } else if matches!(site, Type::Class(_)) && cacheable_site(site) {
                self.method_type_cache
                    .write()
                    .entry(site.clone())
                    .or_default()
                    .insert(method_key, result.clone());
            }
        }
        result
    }

    pub(crate) fn member_subst(&self, site: &Type, owner: ClassId) -> MemberSubst {
        match site {
            Type::Wildcard(_) => self.member_subst(&self.wild_upper_bound(site), owner),
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                self.member_subst(&self.upper_bound(site), owner)
            }
            Type::Class(_) | Type::Intersection(_) => {
                let formals = self.formals(owner);
                if formals.is_empty() {
                    return MemberSubst::None;
                }
                if let Type::Class(c) = site
                    && c.outer.is_none()
                    && owner != self.syms.object
                {
                    if c.class == owner {
                        if c.args.is_empty() {
                            return MemberSubst::Erase;
                        }
                        if exact_slice_eq(formals.as_ref(), &c.args) {
                            return MemberSubst::None;
                        }
                        return MemberSubst::Subst(formals, c.args.to_vec());
                    }
                    let Some(generic) = self.class_as_super(c.class, owner) else {
                        return MemberSubst::None;
                    };
                    let params = self.instantiated_member_params(site, c.class, &generic);
                    if params.is_empty() {
                        return MemberSubst::Erase;
                    }
                    if exact_slice_eq(formals.as_ref(), &params) {
                        return MemberSubst::None;
                    }
                    return MemberSubst::Subst(formals, params);
                }
                let Some(base) = self.as_outer_super(site, owner) else {
                    return MemberSubst::None;
                };
                let base = if matches!(site, Type::Intersection(_)) {
                    match self.capture_opt(&base) {
                        Some(captured) => captured,
                        None => base,
                    }
                } else {
                    base
                };
                let params = self.allparams(&base);
                if params.is_empty() {
                    MemberSubst::Erase
                } else if exact_slice_eq(formals.as_ref(), &params) {
                    MemberSubst::None
                } else {
                    MemberSubst::Subst(formals, params)
                }
            }
            _ => MemberSubst::None,
        }
    }

    fn erasure_subst(&self, mt: &MethodType) -> (Vec<Type>, Vec<Type>) {
        let head = |b: &Type| match b {
            Type::Intersection(it) => it
                .explicit_components()
                .first()
                .cloned()
                .unwrap_or_else(|| b.clone()),
            other => other.clone(),
        };
        match &mt.bounds {
            Some(bounds) if !mt.tvars.is_empty() => {
                let to = (0..bounds.len())
                    .map(|i| {
                        let mut b = head(&bounds[i]);
                        for _ in 0..=bounds.len() {
                            let Type::TypeVar(v) = &b else {
                                break;
                            };
                            match mt.tvars.iter().position(|t| t == v) {
                                Some(j) => b = head(&bounds[j]),
                                None => break,
                            }
                        }
                        match &b {
                            Type::TypeVar(v) if mt.tvars.contains(v) => self.object_type(),
                            _ => self.erasure(&b),
                        }
                    })
                    .collect::<Vec<_>>();
                (mt.tvar_types(), to)
            }
            _ => (Vec::new(), Vec::new()),
        }
    }

    fn erase_from(&self, t: &Type, from: &[Type], to: &[Type]) -> Type {
        if from.is_empty() {
            self.erasure(t)
        } else {
            self.erasure(&self.subst(t, from, to))
        }
    }

    pub fn erase_method_type(&self, mt: &MethodType) -> MethodType {
        let (from, to) = self.erasure_subst(mt);
        let erase = |t: &Type| self.erase_from(t, &from, &to);
        MethodType {
            tvars: Box::new([]),
            bounds: None,
            params: mt.params.iter().map(erase).collect(),
            ret: erase(&mt.ret),
            throws: mt.throws.iter().map(erase).collect(),
        }
    }

    fn erased_method_params(&self, mt: &MethodType) -> Vec<Type> {
        let (from, to) = self.erasure_subst(mt);
        mt.params
            .iter()
            .map(|p| self.erase_from(p, &from, &to))
            .collect()
    }

    fn contains_equiv(&self, t: &Type, s: &Type) -> bool {
        if t.exact_eq(s) {
            return true;
        }
        if matches!(t, Type::Wildcard(_)) {
            return self.contains_type_equivalent(t, s, &[]) || self.is_same_type(t, s);
        }
        self.is_same_type(t, s)
    }

    fn params_override_same(&self, a: &[Type], b: &[Type]) -> bool {
        exact_slice_eq(a, b)
            || (a.len() == b.len() && a.iter().zip(b).all(|(x, y)| self.contains_equiv(x, y)))
    }

    fn erasure_identity(t: &Type) -> bool {
        match t {
            Type::Primitive(_) | Type::Null | Type::Void | Type::Error => true,
            Type::Class(c) => c.args.is_empty() && c.outer.is_none() && !c.union,
            Type::Array(e) => Self::erasure_identity(e),
            _ => false,
        }
    }

    fn strict_erasure_identity(t: &Type) -> bool {
        match t {
            Type::Primitive(_) | Type::Null | Type::Void => true,
            Type::Class(c) => c.args.is_empty() && c.outer.is_none() && !c.union,
            Type::Array(e) => Self::strict_erasure_identity(e),
            _ => false,
        }
    }

    fn params_override_sub_signature(&self, a: &[Type], b: &[Type]) -> bool {
        if exact_slice_eq(a, b) {
            return true;
        }
        if a.len() != b.len() {
            return false;
        }
        if a.iter().chain(b).all(Self::strict_erasure_identity) {
            return false;
        }
        let mut fail = None;
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            if !self.contains_equiv(x, y) {
                fail = Some(i);
                break;
            }
        }
        let Some(fail) = fail else {
            return true;
        };
        for i in 0..a.len() {
            let (x, y) = (&a[i], &b[i]);
            let y_id = Self::erasure_identity(y);
            let ok = if i < fail {
                y_id || self.contains_equiv(x, &self.erasure(y))
            } else if i == fail {
                !y_id && self.contains_equiv(x, &self.erasure(y))
            } else if y_id {
                self.contains_equiv(x, y)
            } else {
                self.contains_equiv(x, &self.erasure(y))
            };
            if !ok {
                return false;
            }
        }
        true
    }

    fn params_override_equivalent(&self, a: &[Type], b: &[Type]) -> bool {
        if exact_slice_eq(a, b) {
            return true;
        }
        if a.len() != b.len() {
            return false;
        }
        if a.iter().chain(b).all(Self::strict_erasure_identity) {
            return false;
        }
        let mut fail = None;
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            if !self.contains_equiv(x, y) {
                fail = Some(i);
                break;
            }
        }
        let Some(fail) = fail else {
            return true;
        };
        let mut second = true;
        let mut first = true;
        for i in 0..a.len() {
            let (x, y) = (&a[i], &b[i]);
            let x_id = Self::erasure_identity(x);
            let y_id = Self::erasure_identity(y);
            if i < fail {
                if second && !y_id && !self.contains_equiv(x, &self.erasure(y)) {
                    second = false;
                }
                if first && !x_id && !self.contains_equiv(&self.erasure(x), y) {
                    first = false;
                }
            } else if i == fail {
                if second && (y_id || !self.contains_equiv(x, &self.erasure(y))) {
                    second = false;
                }
                if first && (x_id || !self.contains_equiv(&self.erasure(x), y)) {
                    first = false;
                }
            } else if second || first {
                let need_xy = (second && y_id) || (first && x_id);
                let xy = need_xy.then(|| self.contains_equiv(x, y));
                if second {
                    let ok = if y_id {
                        xy.unwrap()
                    } else {
                        self.contains_equiv(x, &self.erasure(y))
                    };
                    if !ok {
                        second = false;
                    }
                }
                if first {
                    let ok = if x_id {
                        xy.unwrap()
                    } else {
                        self.contains_equiv(&self.erasure(x), y)
                    };
                    if !ok {
                        first = false;
                    }
                }
            }
            if !second && !first {
                return false;
            }
        }
        second || first
    }

    pub fn subst_method_type(&self, mt: &MethodType, from: &[Type], to: &[Type]) -> MethodType {
        if mt.tvars.is_empty() {
            return MethodType {
                tvars: mt.tvars.clone(),
                bounds: None,
                params: mt.params.iter().map(|p| self.subst(p, from, to)).collect(),
                ret: self.subst(&mt.ret, from, to),
                throws: mt.throws.iter().map(|t| self.subst(t, from, to)).collect(),
            };
        }
        let (from, to) = crate::subst::align(from, to);
        let old_types: Vec<Type> = mt.tvars.iter().map(|&v| Type::TypeVar(v)).collect();
        let alpha = to.iter().any(|t| crate::types::contains_any(t, &old_types));
        let current_bounds: Vec<Type> = (0..mt.tvars.len())
            .map(|i| self.tvar_upper_in(mt, i))
            .collect();
        if !alpha {
            let new_bounds: Vec<Type> = current_bounds
                .iter()
                .map(|b| self.subst(b, from, to))
                .collect();
            if exact_slice_eq(&new_bounds, &current_bounds) {
                return MethodType {
                    tvars: mt.tvars.clone(),
                    bounds: mt.bounds.clone(),
                    params: mt.params.iter().map(|p| self.subst(p, from, to)).collect(),
                    ret: self.subst(&mt.ret, from, to),
                    throws: mt.throws.iter().map(|t| self.subst(t, from, to)).collect(),
                };
            }
        }
        let fresh: Vec<TypeVarId> = mt
            .tvars
            .iter()
            .map(|&v| self.model.reserve_synthetic_type_var(v.class))
            .collect();
        let fresh_types: Vec<Type> = fresh.iter().map(|&v| Type::TypeVar(v)).collect();
        let rename = |t: &Type| {
            let t = self.subst(t, &old_types, &fresh_types);
            self.subst(&t, from, to)
        };
        let new_bounds: Vec<Type> = current_bounds.iter().map(&rename).collect();
        for (i, &old) in mt.tvars.iter().enumerate() {
            let info = self
                .model
                .type_var_info(old)
                .cloned()
                .unwrap_or_else(|| TypeVarInfo {
                    name: merapi_span::Symbol::intern("T"),
                    owner: TypeVarOwner::Class(old.class),
                    class_bound: Some(self.object_type()),
                    interface_bounds: Box::new([]),
                    requires_identity: false,
                    bound_diagnosed: false,
                    no_first_bound: false,
                    missing_first_bound: None,
                });
            let class_bound = info.class_bound.as_ref().map(rename);
            let interface_bounds = info
                .interface_bounds
                .iter()
                .map(&rename)
                .collect::<Vec<_>>()
                .into_boxed_slice();
            self.model.define_synthetic_type_var(
                fresh[i],
                TypeVarInfo {
                    name: info.name,
                    owner: info.owner,
                    class_bound,
                    interface_bounds,
                    requires_identity: info.requires_identity,
                    bound_diagnosed: info.bound_diagnosed,
                    no_first_bound: info.no_first_bound,
                    missing_first_bound: info.missing_first_bound,
                },
            );
        }
        MethodType {
            tvars: fresh.into_boxed_slice(),
            bounds: Some(new_bounds.into_boxed_slice()),
            params: mt.params.iter().map(&rename).collect(),
            ret: rename(&mt.ret),
            throws: mt.throws.iter().map(&rename).collect(),
        }
    }

    pub fn has_same_bounds(&self, t: &MethodType, s: &MethodType) -> bool {
        if t.tvars.len() != s.tvars.len() {
            return false;
        }
        (0..t.tvars.len()).all(|i| {
            let same = self.with_tvar_upper_in(t, i, |t_bound| {
                self.with_tvar_upper_in(s, i, |s_bound| {
                    match self.subst_tvar_opt(s_bound, &s.tvars, &t.tvars) {
                        Some(substituted) => self.is_same_type(t_bound, &substituted),
                        None => self.is_same_type(t_bound, s_bound),
                    }
                })
            });
            same || (!self.ecj
                && (self.erroneous_bound(t.tvars[i]) || self.erroneous_bound(s.tvars[i])))
        })
    }

    fn erroneous_bound(&self, var: TypeVarId) -> bool {
        self.model
            .type_var_info(var)
            .is_some_and(|info| info.bound_diagnosed)
    }

    pub fn has_same_args(&self, t: &MethodType, s: &MethodType, strict: bool) -> bool {
        match (t.is_generic(), s.is_generic()) {
            (true, true) => {
                if !self.has_same_bounds(t, s) || t.params.len() != s.params.len() {
                    return false;
                }
                t.params.iter().zip(s.params.iter()).all(|(a, b)| {
                    match self.subst_tvar_opt(b, &s.tvars, &t.tvars) {
                        Some(substituted) => self.contains_equiv(a, &substituted),
                        None => self.contains_equiv(a, b),
                    }
                })
            }
            (true, false) => {
                !strict
                    && t.params.len() == s.params.len()
                    && t.params
                        .iter()
                        .zip(s.params.iter())
                        .all(|(a, b)| self.contains_equiv(a, b))
            }
            (false, true) => false,
            (false, false) => {
                t.params.len() == s.params.len()
                    && t.params
                        .iter()
                        .zip(s.params.iter())
                        .all(|(a, b)| self.contains_equiv(a, b))
            }
        }
    }

    pub fn is_sub_signature(&self, t: &MethodType, s: &MethodType) -> bool {
        if !self.model.completion_reads_tracked() {
            return match (t.is_generic(), s.is_generic()) {
                (false, false) => self.params_override_sub_signature(&t.params, &s.params),
                (false, true) => {
                    let erased = self.erased_method_params(s);
                    self.params_override_same(&t.params, &erased)
                }
                (true, false) => false,
                (true, true) => self.has_same_args(t, s, true),
            };
        }
        self.has_same_args(t, s, true) || self.has_same_args(t, &self.erase_method_type(s), true)
    }

    pub fn override_equivalent(&self, t: &MethodType, s: &MethodType) -> bool {
        if !self.model.completion_reads_tracked() {
            return match (t.is_generic(), s.is_generic()) {
                (false, false) => self.params_override_equivalent(&t.params, &s.params),
                (false, true) => {
                    let erased = self.erased_method_params(s);
                    self.params_override_same(&t.params, &erased)
                }
                (true, false) => {
                    let erased = self.erased_method_params(t);
                    self.params_override_same(&erased, &s.params)
                }
                (true, true) => self.has_same_args(t, s, true),
            };
        }
        self.has_same_args(t, s, true)
            || self.has_same_args(t, &self.erase_method_type(s), true)
            || self.has_same_args(&self.erase_method_type(t), s, true)
    }

    pub fn is_same_method_type(&self, t: &MethodType, s: &MethodType) -> bool {
        if t.is_generic() || s.is_generic() {
            if !self.has_same_bounds(t, s) || t.params.len() != s.params.len() {
                return false;
            }
            if !t.params.iter().zip(s.params.iter()).all(|(a, b)| {
                match self.subst_tvar_opt(b, &s.tvars, &t.tvars) {
                    Some(substituted) => self.contains_equiv(a, &substituted),
                    None => self.contains_equiv(a, b),
                }
            }) {
                return false;
            }
            return match self.subst_tvar_opt(&s.ret, &s.tvars, &t.tvars) {
                Some(substituted) => self.is_same_type(&t.ret, &substituted),
                None => self.is_same_type(&t.ret, &s.ret),
            };
        }
        self.has_same_args(t, s, true) && self.is_same_type(&t.ret, &s.ret)
    }

    pub fn result_subtype(&self, t: &MethodType, s: &MethodType, warn: &mut Warner) -> bool {
        let sres = self.subst_tvars(&s.ret, &s.tvars, &t.tvars);
        self.covariant_return_type(&t.ret, &sres, warn)
    }

    pub fn return_type_substitutable(&self, r1: &MethodType, r2: &MethodType) -> bool {
        let mut w = Warner::new();
        if self.has_same_args(r1, r2, true) {
            self.result_subtype(r1, r2, &mut w)
        } else {
            self.covariant_return_type(&r1.ret, &self.erasure(&r2.ret), &mut w)
        }
    }

    pub fn return_type_substitutable_with(
        &self,
        r1: &MethodType,
        r2: &MethodType,
        r2res: &Type,
        warn: &mut Warner,
    ) -> bool {
        self.return_type_substitutable_with_policy(r1, r2, r2res, warn, false)
    }

    pub fn return_type_substitutable_with_ecj(
        &self,
        r1: &MethodType,
        r2: &MethodType,
        r2res: &Type,
        warn: &mut Warner,
    ) -> bool {
        self.return_type_substitutable_with_policy(r1, r2, r2res, warn, true)
    }

    fn return_type_substitutable_with_policy(
        &self,
        r1: &MethodType,
        r2: &MethodType,
        r2res: &Type,
        warn: &mut Warner,
        require_raw_fallback: bool,
    ) -> bool {
        if self.is_same_type(&r1.ret, r2res) {
            return true;
        }
        if r1.ret.is_primitive() || r2res.is_primitive() {
            return false;
        }
        if self.has_same_args(r1, r2, true) {
            return self.covariant_return_type(&r1.ret, r2res, warn);
        }
        if self.is_subtype_unchecked(&r1.ret, r2res, warn) {
            return true;
        }
        if !self.is_subtype(&r1.ret, &self.erasure(r2res)) {
            return false;
        }
        if require_raw_fallback && !r1.is_generic() && r2.is_generic() {
            return true;
        }
        if require_raw_fallback && !self.is_raw(&r1.ret) {
            return false;
        }
        warn.warn_unchecked();
        true
    }

    pub fn covariant_return_type(&self, t: &Type, s: &Type, warn: &mut Warner) -> bool {
        self.is_same_type(t, s)
            || (!t.is_primitive() && !s.is_primitive() && self.is_subtype_unchecked(t, s, warn))
    }

    fn overridable_in_flags(&self, flags: Flags, owner: ClassId, origin: ClassId) -> bool {
        if flags.contains(Flags::PRIVATE) {
            return false;
        }
        if flags.contains(Flags::PUBLIC) {
            return !self.is_interface(owner) || !flags.contains(Flags::STATIC);
        }
        if flags.contains(Flags::PROTECTED) {
            return !self.is_interface(origin);
        }
        self.model.class_package(origin) == self.model.class_package(owner)
            && !self.is_interface(origin)
    }

    pub fn is_overridable_in(&self, m: MethodId, origin: ClassId) -> bool {
        let flags = self.model.method(m).map(|i| i.flags).unwrap_or_default();
        self.overridable_in_flags(flags, m.class, origin)
    }

    fn inherited_in_flags(&self, flags: Flags, owner: ClassId, class: ClassId) -> bool {
        if flags.contains(Flags::PUBLIC) {
            return !self.is_interface(owner) || class == owner || !flags.contains(Flags::STATIC);
        }
        if flags.contains(Flags::PRIVATE) {
            return owner == class;
        }
        if flags.contains(Flags::PROTECTED) {
            return !self.is_interface(class);
        }
        let package = self.model.class_package(owner);
        let mut sup = Some(class);
        let mut depth = 0;
        while let Some(c) = sup
            && c != owner
            && depth < 256
        {
            if self.model.class_package(c) != package {
                return false;
            }
            sup = self.model.complete(c).ok().and_then(|i| i.superclass_id());
            depth += 1;
        }
        !self.is_interface(class)
    }

    fn return_type_substitutable_plain(
        &self,
        t_params: &[Type],
        t_ret: &Type,
        s_params: &[Type],
        s_ret: &Type,
    ) -> bool {
        let mut w = Warner::new();
        if self.params_override_same(t_params, s_params) {
            self.covariant_return_type(t_ret, s_ret, &mut w)
        } else {
            self.covariant_return_type(t_ret, &self.erasure(s_ret), &mut w)
        }
    }

    fn result_subtype_plain(&self, t_ret: &Type, s_ret: &Type) -> bool {
        let mut w = Warner::new();
        self.covariant_return_type(t_ret, s_ret, &mut w)
    }

    fn method_type_at_declared(
        &self,
        site_class: ClassId,
        m: MethodId,
        is_static: bool,
    ) -> Arc<MethodType> {
        if site_class == m.class || is_static || !self.is_generic(m.class) {
            self.declared_method_type_arc(m)
        } else {
            let site = self.declared_type(site_class);
            self.method_type(&site, m)
        }
    }

    pub fn overrides(
        &self,
        m: MethodId,
        other: MethodId,
        origin: ClassId,
        check_result: bool,
    ) -> bool {
        if m == other {
            return true;
        }
        let Some(info) = self.model.method(m) else {
            return false;
        };
        if info.is_constructor() {
            return false;
        }
        let other_info = self.model.method(other);
        if let Some(other_info) = other_info
            && other_info.params.len() != info.params.len()
        {
            return false;
        }
        let other_flags = other_info.map(|i| i.flags).unwrap_or_default();
        let no_owner_formals = !self.model.completion_reads_tracked()
            && !self.is_generic(m.class)
            && !self.is_generic(other.class);
        if no_owner_formals
            && let Some(other_info) = other_info
            && info.type_params.is_empty()
            && other_info.type_params.is_empty()
        {
            let sub = self.params_override_sub_signature(&info.params, &other_info.params);
            if self.overridable_in_flags(other_flags, other.class, m.class)
                && self.is_subclass(m.class, other.class)
                && sub
                && (!check_result
                    || self.return_type_substitutable_plain(
                        &info.params,
                        &info.ret,
                        &other_info.params,
                        &other_info.ret,
                    ))
            {
                return true;
            }
            let flags = info.flags;
            if flags.contains(Flags::ABSTRACT)
                || (!other_flags.contains(Flags::ABSTRACT) && !other_flags.contains(Flags::DEFAULT))
                || !self.overridable_in_flags(other_flags, other.class, origin)
                || !self.is_member_of(m, origin)
            {
                return false;
            }
            return sub && (!check_result || self.result_subtype_plain(&info.ret, &other_info.ret));
        }
        let mut owner_types: Option<(Arc<MethodType>, Arc<MethodType>, bool)> = None;
        if self.overridable_in_flags(other_flags, other.class, m.class)
            && self.is_subclass(m.class, other.class)
        {
            let (mt, ot) = if no_owner_formals {
                (
                    self.declared_method_type_arc(m),
                    self.declared_method_type_arc(other),
                )
            } else {
                (
                    self.method_type_at_declared(m.class, m, info.flags.contains(Flags::STATIC)),
                    self.method_type_at_declared(
                        m.class,
                        other,
                        other_flags.contains(Flags::STATIC),
                    ),
                )
            };
            let sub = self.is_sub_signature(&mt, &ot);
            if sub && (!check_result || self.return_type_substitutable(&mt, &ot)) {
                return true;
            }
            owner_types = Some((mt, ot, sub));
        }
        let flags = info.flags;
        if flags.contains(Flags::ABSTRACT)
            || (!other_flags.contains(Flags::ABSTRACT) && !other_flags.contains(Flags::DEFAULT))
            || !self.overridable_in_flags(other_flags, other.class, origin)
            || !self.is_member_of(m, origin)
        {
            return false;
        }
        if (origin == m.class || no_owner_formals)
            && !self.model.completion_reads_tracked()
            && let Some((mt, ot, sub)) = owner_types
        {
            return sub && (!check_result || self.result_subtype(&mt, &ot, &mut Warner::new()));
        }
        let (mt, ot) = if no_owner_formals {
            (
                self.declared_method_type_arc(m),
                self.declared_method_type_arc(other),
            )
        } else {
            (
                self.method_type_at_declared(origin, m, info.flags.contains(Flags::STATIC)),
                self.method_type_at_declared(origin, other, other_flags.contains(Flags::STATIC)),
            )
        };
        self.is_sub_signature(&mt, &ot)
            && (!check_result || self.result_subtype(&mt, &ot, &mut Warner::new()))
    }

    pub fn overrides_in_any_origin(
        &self,
        m: MethodId,
        other: MethodId,
        check_result: bool,
    ) -> Option<bool> {
        if m == other {
            return Some(true);
        }
        let Some(info) = self.model.method(m) else {
            return Some(false);
        };
        if info.is_constructor() {
            return Some(false);
        }
        let other_info = self.model.method(other)?;
        if other_info.params.len() != info.params.len() {
            return Some(false);
        }
        let flags = info.flags;
        let other_flags = other_info.flags;
        if self.overridable_in_flags(other_flags, other.class, m.class)
            && self.is_subclass(m.class, other.class)
        {
            let mt = self.method_type_at_declared(m.class, m, flags.contains(Flags::STATIC));
            let ot =
                self.method_type_at_declared(m.class, other, other_flags.contains(Flags::STATIC));
            let sub = self.is_sub_signature(&mt, &ot);
            if sub && (!check_result || self.return_type_substitutable(&mt, &ot)) {
                return Some(true);
            }
            if !sub && !self.is_generic(m.class) && !self.is_generic(other.class) {
                return Some(false);
            }
        }
        if flags.contains(Flags::ABSTRACT)
            || !other_flags.intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
        {
            return Some(false);
        }
        None
    }

    pub fn is_member_of(&self, m: MethodId, class: ClassId) -> bool {
        m.class == class || (self.is_subclass(class, m.class) && self.is_inherited_in(m, class))
    }

    pub fn is_inherited_in(&self, m: MethodId, class: ClassId) -> bool {
        let flags = self.model.method(m).map(|i| i.flags).unwrap_or_default();
        self.inherited_in_flags(flags, m.class, class)
    }

    pub fn display_method_type(&self, mt: &MethodType) -> String {
        let mut out = String::new();
        if mt.is_generic() {
            out.push('<');
            out.push_str(&self.display_list(&mt.tvar_types()));
            out.push('>');
        }
        out.push('(');
        out.push_str(&self.display_list(&mt.params));
        out.push(')');
        out.push_str(&self.display(&mt.ret));
        out
    }
}

pub(crate) enum MemberSubst {
    None,
    Erase,
    Subst(Arc<[Type]>, Vec<Type>),
}
