use merapi_model::{ClassId, ClassSource, Flags, MethodId, ReadCache, Type, Wildcard};
use merapi_span::Symbol;

use crate::infer::{BoundKind, InferenceContext, VarKind};
use crate::methods::MethodType;
use crate::types::{Types, contains_any};
use crate::warn::Warner;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FunctionalError {
    NotAnInterface(ClassId),
    NoAbstracts(ClassId),
    IncompatibleAbstracts(ClassId),
    IncompatibleDescriptors(ClassId, Vec<MethodId>),
    NoSuitableInstance(Type),
}

#[derive(Clone, Debug)]
pub(crate) struct Descriptor {
    method: MethodId,
    merged_throws: Option<Vec<Type>>,
}

#[derive(Default)]
pub(crate) struct DescriptorCache {
    map: ReadCache<ClassId, Result<Descriptor, FunctionalError>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FunctionalInstError {
    WrongNumberArgs,
    NoSuitableInstance,
    IllFormed,
}

impl Types<'_> {
    pub fn instantiate_functional_interface(
        &self,
        target: &Type,
        params: &[Type],
    ) -> Result<Type, FunctionalInstError> {
        if self
            .capture_opt(target)
            .is_none_or(|captured| captured.exact_eq(target))
        {
            return Ok(target.clone());
        }
        let Type::Class(ct) = target else {
            return Ok(target.clone());
        };
        let class = ct.class;
        let tvars = self.own_type_params(class).to_vec();
        let formal = self.declared_type(class);
        let ic = InferenceContext::new(self);
        let ivars: Vec<_> = tvars.iter().map(|_| ic.fresh_var(self)).collect();
        let from: Vec<Type> = tvars.iter().map(|&v| Type::TypeVar(v)).collect();
        let to: Vec<Type> = ivars.iter().map(|&v| Type::Infer(v)).collect();
        for (i, &tv) in tvars.iter().enumerate() {
            let bounds = match self.ecj {
                true => vec![self.object_type()],
                false => self.subst_type_var_bounds(tv, &from, &to),
            };
            ic.add_var(
                self,
                ivars[i],
                Type::TypeVar(tv),
                bounds,
                None,
                VarKind::Normal,
                false,
            );
        }
        let Ok(desc) = self.find_descriptor_type(&formal) else {
            return Ok(target.clone());
        };
        if desc.params.len() != params.len() {
            return Err(FunctionalInstError::WrongNumberArgs);
        }
        let ics = [&ic];
        for (p, actual) in desc.params.iter().zip(params) {
            let p = self.subst(p, &from, &to);
            if !self.is_same_type_in(&p, actual, &ics) {
                return Err(FunctionalInstError::NoSuitableInstance);
            }
        }
        let mut args = Vec::with_capacity(ivars.len());
        for (i, &v) in ivars.iter().enumerate() {
            let inst = ic
                .bounds_of(v, BoundKind::Eq)
                .into_iter()
                .find(|b| !contains_any(b, &to))
                .unwrap_or_else(|| ct.args.get(i).cloned().unwrap_or(Type::Error));
            args.push(inst);
        }
        let owntype = Type::parameterized(class, args, ct.outer.clone());
        if !self.is_well_formed_class(&owntype) {
            return Err(match self.ecj {
                true => FunctionalInstError::IllFormed,
                false => FunctionalInstError::NoSuitableInstance,
            });
        }
        Ok(owntype)
    }

    pub fn ecj_ill_formed_target(&self, target: &Type, params: Option<&[Type]>) -> bool {
        let wild = |t: &Type| match t {
            Type::Class(c) => c.args.iter().any(|a| matches!(a, Type::Wildcard(_))),
            _ => false,
        };
        if !wild(target)
            || crate::types::mentions(target, &mut |t| matches!(t, Type::Infer(_)))
            || self.find_descriptor_type(target).is_err()
        {
            return false;
        }
        let ground = match params.map(|p| self.instantiate_functional_interface(target, p)) {
            Some(Err(FunctionalInstError::IllFormed)) => return true,
            Some(Err(FunctionalInstError::WrongNumberArgs)) => return false,
            Some(Ok(t)) => t,
            _ => target.clone(),
        };
        let Type::Class(c) = &ground else {
            return false;
        };
        let own = self.own_type_params(c.class);
        if own.len() != c.args.len() {
            return false;
        }
        let formals: Vec<Type> = own.iter().map(|&v| Type::TypeVar(v)).collect();
        let mut types = Vec::with_capacity(own.len());
        for (i, a) in c.args.iter().enumerate() {
            let Type::Wildcard(w) = a else {
                types.push(a.clone());
                continue;
            };
            let bounds = self.type_var_bounds(own[i]);
            let others: Vec<Type> = formals
                .iter()
                .filter(|f| **f != formals[i])
                .cloned()
                .collect();
            if bounds.iter().any(|b| contains_any(b, &others)) {
                return true;
            }
            types.push(match &**w {
                Wildcard::Unbounded => bounds[0].clone(),
                Wildcard::Extends(b) => self.glb(&self.upper_bound(&formals[i]), b),
                Wildcard::Super(b) => b.clone(),
            });
        }
        !self.is_well_formed_class(&Type::parameterized(c.class, types, c.outer.clone()))
    }

    fn is_well_formed_class(&self, t: &Type) -> bool {
        let Type::Class(ct) = t else {
            return true;
        };
        let tvars = self.own_type_params(ct.class);
        if tvars.len() != ct.args.len() {
            return true;
        }
        let from: Vec<Type> = tvars.iter().map(|&v| Type::TypeVar(v)).collect();
        for (i, a) in ct.args.iter().enumerate() {
            if matches!(a, Type::Wildcard(_)) {
                continue;
            }
            for b in self.type_var_bounds(tvars[i]) {
                let b = self.subst(&b, &from, &ct.args);
                let mut w = Warner::new();
                if !self.is_subtype_unchecked(a, &b, &mut w) {
                    return false;
                }
            }
        }
        true
    }

    pub fn functional_bridges(&self, target: &Type, desc: &MethodType) -> Vec<MethodId> {
        let components: Vec<Type> = match target {
            Type::Intersection(i) => i.explicit_components().to_vec(),
            other => vec![other.clone()],
        };
        let Some(sam) = components
            .iter()
            .filter_map(|c| c.class_id())
            .find_map(|c| self.find_descriptor_symbol(c).ok())
        else {
            return Vec::new();
        };
        let Some(name) = self.model.method(sam).map(|i| i.name) else {
            return Vec::new();
        };
        let mut seen: Vec<MethodId> = Vec::new();
        let mut out: Vec<MethodId> = Vec::new();
        for c in components.iter().filter_map(|c| c.class_id()) {
            for m in self.closure_methods(c) {
                let Some(info) = self.model.method(m) else {
                    continue;
                };
                if info.name != name
                    || info.flags.contains(Flags::SYNTHETIC)
                    || info.is_constructor()
                    || info.is_static_init()
                    || seen.contains(&m)
                {
                    continue;
                }
                seen.push(m);
                let site = components
                    .iter()
                    .find(|t| t.class_id().is_some_and(|tc| self.is_subclass(tc, m.class)))
                    .cloned()
                    .unwrap_or_else(|| self.declared_type(m.class));
                let mt = self.method_type(&site, m);
                if info.flags.contains(Flags::STATIC) || !self.is_sub_signature(desc, &mt) {
                    continue;
                }
                let erased = self.erase_method_type(
                    &self
                        .declared_method_type(m)
                        .unwrap_or_else(|| (*mt).clone()),
                );
                let dup = out.iter().any(|&o| {
                    let oe = self.erase_method_type(
                        &self
                            .declared_method_type(o)
                            .unwrap_or_else(|| (*self.method_type(&site, o)).clone()),
                    );
                    self.is_same_method_type(&oe, &erased)
                        || (o.class != m.class
                            && self.is_subclass(o.class, m.class)
                            && self.bridged_in(o.class, name, info.descriptor))
                });
                if !dup {
                    out.push(m);
                }
            }
        }
        out
    }

    pub fn find_descriptor_symbol(&self, class: ClassId) -> Result<MethodId, FunctionalError> {
        self.descriptor(class).map(|d| d.method)
    }

    pub fn is_functional_interface(&self, class: ClassId) -> bool {
        self.descriptor(class).is_ok()
    }

    pub fn find_descriptor_type(&self, site: &Type) -> Result<MethodType, FunctionalError> {
        let class = match site {
            Type::Class(c) => c.class,
            Type::Intersection(i) if i.all_interfaces && i.explicit_components().len() > 1 => {
                let mut origins = Vec::new();
                for c in i.explicit_components() {
                    let Some(id) = c.class_id() else {
                        return Err(FunctionalError::NotAnInterface(self.syms.object));
                    };
                    let flags = self.class_flags(id);
                    if !flags.contains(Flags::INTERFACE)
                        || flags.contains(Flags::ANNOTATION)
                        || flags.contains(Flags::SEALED)
                    {
                        return Err(FunctionalError::NotAnInterface(id));
                    }
                    origins.push(id);
                }
                if i.explicit_components()
                    .iter()
                    .any(|c| !self.well_formed_functional(&self.remove_wildcards(c)))
                {
                    return Err(FunctionalError::NoSuitableInstance(site.clone()));
                }
                let d = self.descriptor_over(origins[0], &origins, site)?;
                let mut mt = (*self.method_type(site, d.method)).clone();
                if let Some(throws) = d.merged_throws {
                    mt.throws = throws.into_boxed_slice();
                }
                return Ok(mt);
            }
            Type::Intersection(i) => {
                let mut found = None;
                for c in i.explicit_components() {
                    if let Some(id) = c.class_id()
                        && self.descriptor(id).is_ok()
                    {
                        found = Some(id);
                        break;
                    }
                }
                match found {
                    Some(id) => id,
                    None => return Err(FunctionalError::NotAnInterface(self.syms.object)),
                }
            }
            _ => return Err(FunctionalError::NotAnInterface(self.syms.object)),
        };
        let d = self.descriptor(class)?;
        let site = self.remove_wildcards(site);
        if !self.well_formed_functional(&site) {
            return Err(FunctionalError::NoSuitableInstance(site));
        }
        let mut mt = (*self.method_type(&site, d.method)).clone();
        let args = match &site {
            Type::Class(c) => &c.args[..],
            _ => &[],
        };
        if let Some(mut throws) = d.merged_throws.filter(|_| !self.ecj || args.is_empty()) {
            let vars: Vec<Type> = self
                .own_type_params(class)
                .iter()
                .map(|&v| Type::TypeVar(v))
                .collect();
            if vars.len() == args.len() {
                throws = self.subst_all(&throws, &vars, args);
            }
            mt.throws = throws.into_boxed_slice();
        }
        Ok(mt)
    }

    fn well_formed_functional(&self, site: &Type) -> bool {
        let Type::Class(c) = site else {
            return true;
        };
        if self.ecj
            || c.args.is_empty()
            || self
                .own_type_params(c.class)
                .iter()
                .all(|&v| self.is_object(&self.type_var_upper(v)))
            || crate::types::mentions(site, &mut |t| matches!(t, Type::Infer(_)))
        {
            return true;
        }
        self.first_incompatible_type_arg(site).is_none()
    }

    pub fn is_functional_as_raw(&self, site: &Type) -> bool {
        match site {
            Type::Class(c) if self.is_raw(site) => {
                self.descriptor_over(c.class, &[c.class], site).is_ok()
            }
            _ => true,
        }
    }

    pub fn remove_wildcards(&self, site: &Type) -> Type {
        let Type::Class(c) = site else {
            return site.clone();
        };
        if !c.args.iter().any(|a| matches!(a, Type::Wildcard(_))) {
            return site.clone();
        }
        let formals: Vec<Type> = self
            .own_type_params(c.class)
            .iter()
            .map(|&v| Type::TypeVar(v))
            .collect();
        if formals.len() != c.args.len() {
            return site.clone();
        }
        let mut targs = Vec::with_capacity(formals.len());
        for (formal, actual) in formals.iter().zip(c.args.iter()) {
            let bound = self.upper_bound(formal);
            match actual {
                Type::Wildcard(w) => {
                    let wtype = match &**w {
                        Wildcard::Unbounded => self.object_type(),
                        Wildcard::Extends(b) | Wildcard::Super(b) => b.clone(),
                    };
                    if contains_any(&bound, &formals) {
                        targs.push(wtype);
                    } else {
                        match &**w {
                            Wildcard::Unbounded => targs.push(bound),
                            Wildcard::Extends(_) => targs.push(self.glb(&bound, &wtype)),
                            Wildcard::Super(_) => targs.push(wtype),
                        }
                    }
                }
                _ => targs.push(actual.clone()),
            }
        }
        Type::parameterized(c.class, targs, c.outer.clone())
    }

    fn descriptor(&self, class: ClassId) -> Result<Descriptor, FunctionalError> {
        let descriptors = &self.descriptors.map;
        if let Some(descriptor) = descriptors.get(self.model, &class) {
            return descriptor;
        }
        let compute = || self.compute_descriptor(class);
        descriptors.get_or_compute(self.model, class, compute)
    }

    fn bridged_in(&self, class: ClassId, name: Symbol, descriptor: Symbol) -> bool {
        matches!(self.model.source(class), ClassSource::Source(_))
            || self.info(class).is_some_and(|i| {
                i.methods
                    .iter()
                    .any(|x| x.name == name && x.descriptor == descriptor)
            })
    }

    fn closure_methods(&self, class: ClassId) -> Vec<MethodId> {
        let mut out = Vec::new();
        let Ok(classes) = self.model.self_and_supertypes(class) else {
            return out;
        };
        for c in classes {
            let Some(info) = self.info(c) else {
                continue;
            };
            for (i, _) in info.methods.iter().enumerate() {
                out.push(MethodId {
                    class: c,
                    index: i as u32,
                });
            }
        }
        out
    }

    fn compute_descriptor(&self, origin: ClassId) -> Result<Descriptor, FunctionalError> {
        let flags = self.class_flags(origin);
        if !flags.contains(Flags::INTERFACE)
            || flags.contains(Flags::ANNOTATION)
            || flags.contains(Flags::SEALED)
        {
            return Err(FunctionalError::NotAnInterface(origin));
        }
        self.descriptor_over(origin, &[origin], &self.declared_type(origin))
    }

    fn descriptor_over(
        &self,
        origin: ClassId,
        origins: &[ClassId],
        origin_type: &Type,
    ) -> Result<Descriptor, FunctionalError> {
        let mut members = Vec::new();
        for &o in origins {
            for m in self.closure_methods(o) {
                if !members.contains(&m) {
                    members.push(m);
                }
            }
        }
        let origin_type = origin_type.clone();
        let mut abstracts: Vec<MethodId> = Vec::new();
        for &m in &members {
            if !self.descriptor_filter_in(origins, &origin_type, m, &members) {
                continue;
            }
            let mtype = self.method_type(&origin_type, m);
            match abstracts.first().copied() {
                None => abstracts.push(m),
                Some(first) => {
                    let same_name = self.model.method(m).map(|i| i.name)
                        == self.model.method(first).map(|i| i.name);
                    if same_name
                        && self.override_equivalent(&mtype, &self.method_type(&origin_type, first))
                    {
                        let subsumed = abstracts.iter().any(|&a| {
                            self.is_subclass(a.class, m.class)
                                && self.is_sub_signature(&self.method_type(&origin_type, a), &mtype)
                        });
                        if !subsumed {
                            abstracts.push(m);
                        }
                    } else {
                        return Err(FunctionalError::IncompatibleAbstracts(origin));
                    }
                }
            }
        }
        match abstracts.len() {
            0 => Err(FunctionalError::NoAbstracts(origin)),
            1 => Ok(Descriptor {
                method: abstracts[0],
                merged_throws: None,
            }),
            _ => self
                .merge_abstracts(&abstracts, &origin_type)
                .ok_or(FunctionalError::IncompatibleDescriptors(origin, abstracts)),
        }
    }

    fn descriptor_filter_in(
        &self,
        origins: &[ClassId],
        origin_type: &Type,
        m: MethodId,
        members: &[MethodId],
    ) -> bool {
        let Some(info) = self.model.method(m) else {
            return false;
        };
        if !info.flags.contains(Flags::ABSTRACT) || info.flags.contains(Flags::DEFAULT) {
            return false;
        }
        if info.flags.contains(Flags::SYNTHETIC)
            && !info.flags.contains(Flags::BRIDGE)
            && !info.name.as_str().starts_with("lambda$")
        {
            return false;
        }
        if info.is_constructor() || info.is_static_init() {
            return false;
        }
        if self.overrides_object_method(origins[0], m) {
            return false;
        }
        let mt = self.method_type(origin_type, m);
        let mut candidates: Vec<MethodId> = Vec::new();
        for &s in members {
            let Some(si) = self.model.method(s) else {
                continue;
            };
            let inherited = origins.contains(&s.class)
                || !(si.flags.contains(Flags::STATIC) || si.flags.contains(Flags::PRIVATE));
            if si.name == info.name
                && !si.flags.contains(Flags::SYNTHETIC)
                && inherited
                && self.override_equivalent(&self.method_type(origin_type, s), &mt)
                && !candidates.contains(&s)
            {
                candidates.insert(0, s);
            }
        }
        let head = candidates.iter().copied().find(|&m1| {
            !candidates
                .iter()
                .any(|&m2| m1 != m2 && m2.class != m1.class && self.is_subclass(m2.class, m1.class))
        });
        match head {
            Some(h) => !self.method_flags(h).contains(Flags::DEFAULT),
            None => false,
        }
    }

    pub fn overrides_object_method(&self, origin: ClassId, m: MethodId) -> bool {
        self.overridden_object_method(origin, m).is_some()
    }

    pub fn overridden_object_method(&self, origin: ClassId, m: MethodId) -> Option<MethodId> {
        let info = self.model.method(m)?;
        let object_methods = self
            .model
            .declared_methods(self.syms.object, info.name.as_str())
            .ok()?;
        object_methods.into_iter().find(|&om| {
            self.method_flags(om).contains(Flags::PUBLIC) && self.overrides(m, om, origin, true)
        })
    }

    pub fn merged_abstract(&self, ambiguous: &[MethodId], site: &Type) -> Option<MethodId> {
        if self.ecj {
            return self.ecj_merged_abstract(ambiguous, site);
        }
        self.merged_inherited(ambiguous, site).map(|(m, _)| m)
    }

    pub fn merged_inherited(
        &self,
        ambiguous: &[MethodId],
        site: &Type,
    ) -> Option<(MethodId, Option<Vec<Type>>)> {
        let erased = |m: &MethodId| {
            let declared = self.declared_method_type(*m)?;
            Some(self.erasure_all(&declared.params))
        };
        let first = erased(ambiguous.first()?)?;
        let same = ambiguous.iter().all(|m| {
            erased(m).is_some_and(|other| {
                other.len() == first.len()
                    && other
                        .iter()
                        .zip(&first)
                        .all(|(a, b)| self.is_same_type(a, b))
            })
        });
        let kinds = Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0);
        self.merge_methods(ambiguous, site, kinds)
            .filter(|_| same)
            .map(|d| (d.method, d.merged_throws))
    }

    pub fn ecj_same_inherited_params(&self, site: &Type, m1: MethodId, m2: MethodId) -> bool {
        let base = match (site, self.erasure(site).class_id()) {
            (Type::Captured(_), _) | (_, None) => site.clone(),
            (_, Some(c)) => self.declared_type(c),
        };
        let params = |m: MethodId| {
            if self.as_super(&base, m.class).is_some() {
                return Some(self.erasure_all(&self.method_type(&base, m).params));
            }
            Some(self.erasure_all(&self.declared_method_type(m)?.params))
        };
        match (params(m1), params(m2)) {
            (Some(a), Some(b)) => {
                a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| self.is_same_type(x, y))
            }
            _ => true,
        }
    }

    fn ecj_merged_abstract(&self, ambiguous: &[MethodId], site: &Type) -> Option<MethodId> {
        let mut order = ambiguous.to_vec();
        if order.len() > 1 {
            order.swap(0, 1);
        }
        let same = |m| self.ecj_same_inherited_params(site, order[0], m);
        if order
            .iter()
            .any(|&m| !self.method_flags(m).contains(Flags::ABSTRACT) || !same(m))
        {
            return None;
        }
        let bound = match site {
            Type::TypeVar(_) | Type::Intersection(_) => self.erasure(site).class_id(),
            _ => None,
        };
        let returns: Vec<(Type, bool, Type)> = order
            .iter()
            .map(|&m| {
                let t = self.method_type(site, m);
                let own = match bound {
                    Some(c) if self.is_subclass(c, m.class) => {
                        Some(self.method_type(&self.declared_type(c), m).ret.clone())
                    }
                    Some(_) => self.declared_method_type(m).map(|d| d.ret.clone()),
                    None => None,
                };
                let own = own.unwrap_or_else(|| t.ret.clone());
                (t.ret.clone(), t.is_generic(), own)
            })
            .collect();
        let fits = |(a, own, seen): &(Type, bool, Type),
                    (b, generic, other): &(Type, bool, Type)| {
            if *own && !generic {
                return false;
            }
            if self.is_same_type(seen, other) {
                return true;
            }
            if a.is_primitive() || b.is_primitive() {
                return false;
            }
            if *generic {
                return self.is_subtype(&self.erasure(seen), &self.erasure(other));
            }
            self.is_subtype_unchecked(a, b, &mut Warner::new())
        };
        let first = returns.iter().enumerate().position(|(i, current)| {
            let mut others = returns.iter().enumerate().filter(|(j, _)| *j != i);
            others.all(|(_, other)| fits(current, other))
        })?;
        Some(order[first])
    }

    fn merge_abstracts(&self, ambiguous: &[MethodId], site: &Type) -> Option<Descriptor> {
        self.merge_methods(ambiguous, site, Flags::ABSTRACT)
    }

    fn merge_methods(
        &self,
        ambiguous: &[MethodId],
        site: &Type,
        kinds: Flags,
    ) -> Option<Descriptor> {
        let mut should_erase = false;
        for &s in ambiguous {
            if !self.method_flags(s).intersects(kinds) {
                return None;
            }
            if self
                .declared_method_type(s)
                .is_some_and(|mt| mt.is_generic())
            {
                should_erase = true;
            }
        }
        for rts in [false, true] {
            'outer: for &s in ambiguous {
                let mt = self.method_type(site, s);
                let mut all_thrown = mt.throws.to_vec();
                for &s2 in ambiguous {
                    if s == s2 {
                        continue;
                    }
                    let mt2 = self.method_type(site, s2);
                    let ret_ok = if rts {
                        self.return_type_substitutable(&mt, &mt2)
                    } else {
                        let r2 = self.subst(&mt2.ret, &mt2.tvar_types(), &mt.tvar_types());
                        self.is_same_type(&mt.ret, &r2)
                            || !mt.ret.is_primitive()
                                && !r2.is_primitive()
                                && self.is_subtype(&mt.ret, &r2)
                    };
                    if !self.is_sub_signature(&mt, &mt2) || !ret_ok {
                        continue 'outer;
                    }
                    let mut thrown2 = mt2.throws.to_vec();
                    if !mt.is_generic() && should_erase {
                        thrown2 = self.erasure_all(&thrown2);
                    } else if mt.is_generic() {
                        thrown2 = self.subst_all(&thrown2, &mt2.tvar_types(), &mt.tvar_types());
                    }
                    all_thrown = self.intersect_thrown(&all_thrown, &thrown2);
                }
                let merged_throws = if all_thrown == mt.throws.to_vec() {
                    None
                } else {
                    Some(all_thrown)
                };
                return Some(Descriptor {
                    method: s,
                    merged_throws,
                });
            }
        }
        None
    }

    pub fn intersect_thrown(&self, ts1: &[Type], ts2: &[Type]) -> Vec<Type> {
        let subset = |t: &Type, ts: &[Type]| ts.iter().any(|s| self.is_subtype(t, s));
        let incl = |t: &Type, ts: Vec<Type>| -> Vec<Type> {
            if ts.iter().any(|s| self.is_subtype(t, s)) {
                ts
            } else {
                let mut out = vec![t.clone()];
                out.extend(ts.into_iter().filter(|s| !self.is_subtype(s, t)));
                out
            }
        };
        let mut ts = Vec::new();
        for t in ts1 {
            if subset(t, ts2) {
                ts = incl(t, ts);
            }
        }
        for t in ts2 {
            if subset(t, ts1) {
                ts = incl(t, ts);
            }
        }
        ts
    }
}
