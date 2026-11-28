use merapi_model::{ClassId, Flags, MethodId, Type, Wildcard};
use parking_lot::RwLock;
use rustc_hash::FxHashMap;

use crate::methods::MethodType;
use crate::types::{Types, contains_any};
use crate::warn::Warner;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FunctionalError {
    NotAnInterface(ClassId),
    NoAbstracts(ClassId),
    IncompatibleAbstracts(ClassId),
    IncompatibleDescriptors(ClassId, Vec<MethodId>),
}

#[derive(Clone, Debug)]
pub(crate) struct Descriptor {
    method: MethodId,
    merged_throws: Option<Vec<Type>>,
}

#[derive(Default)]
pub(crate) struct DescriptorCache {
    map: RwLock<FxHashMap<ClassId, Result<Descriptor, FunctionalError>>>,
}

impl Types<'_> {
    pub fn find_descriptor_symbol(&self, class: ClassId) -> Result<MethodId, FunctionalError> {
        self.descriptor(class).map(|d| d.method)
    }

    pub fn is_functional_interface(&self, class: ClassId) -> bool {
        self.descriptor(class).is_ok()
    }

    pub fn find_descriptor_type(&self, site: &Type) -> Result<MethodType, FunctionalError> {
        let class = match site {
            Type::Class(c) => c.class,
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
        let mut mt = self.method_type(&site, d.method);
        if let Some(throws) = d.merged_throws {
            mt.throws = throws.into_boxed_slice();
        }
        Ok(mt)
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
        if let Some(d) = self.descriptors.map.read().get(&class) {
            return d.clone();
        }
        let d = self.compute_descriptor(class);
        self.descriptors.map.write().insert(class, d.clone());
        d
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
        let origin_type = self.declared_type(origin);
        let members = self.closure_methods(origin);
        let mut abstracts: Vec<MethodId> = Vec::new();
        for &m in &members {
            if !self.descriptor_filter(origin, m, &members) {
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

    fn descriptor_filter(&self, origin: ClassId, m: MethodId, members: &[MethodId]) -> bool {
        let Some(info) = self.model.method(m) else {
            return false;
        };
        if !info.flags.contains(Flags::ABSTRACT) || info.flags.contains(Flags::DEFAULT) {
            return false;
        }
        if info.is_constructor() || info.is_static_init() {
            return false;
        }
        if self.overrides_object_method(origin, m) {
            return false;
        }
        let origin_type = self.declared_type(origin);
        let mt = self.method_type(&origin_type, m);
        let mut candidates: Vec<MethodId> = Vec::new();
        for &s in members {
            let Some(si) = self.model.method(s) else {
                continue;
            };
            let inherited = s.class == origin
                || !(si.flags.contains(Flags::STATIC) || si.flags.contains(Flags::PRIVATE));
            if si.name == info.name
                && !si.flags.contains(Flags::SYNTHETIC)
                && inherited
                && self.override_equivalent(&self.method_type(&origin_type, s), &mt)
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
        let Some(info) = self.model.method(m) else {
            return false;
        };
        let Ok(object_methods) = self
            .model
            .declared_methods(self.syms.object, info.name.as_str())
        else {
            return false;
        };
        object_methods.into_iter().any(|om| {
            self.method_flags(om).contains(Flags::PUBLIC) && self.overrides(m, om, origin, true)
        })
    }

    fn merge_abstracts(&self, ambiguous: &[MethodId], site: &Type) -> Option<Descriptor> {
        let mut should_erase = false;
        for &s in ambiguous {
            if !self.method_flags(s).contains(Flags::ABSTRACT) {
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
                        let mut w = Warner::new();
                        let r2 = self.subst(&mt2.ret, &mt2.tvar_types(), &mt.tvar_types());
                        self.covariant_return_type(&mt.ret, &r2, &mut w)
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
