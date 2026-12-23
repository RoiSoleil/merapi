use std::sync::Arc;

use merapi_span::Symbol;
use rustc_hash::FxHashSet;

use crate::error::{ErrorKind, Result};
use crate::flags::Flags;
use crate::ids::{ClassId, FieldId, MethodId};
use crate::model::Model;
use crate::symbols::{ClassInfo, MethodInfo};
use crate::types::write_type_parameters;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldLookup {
    Found(FieldId),
    Ambiguous(FieldId, FieldId),
    NotFound,
}

impl FieldLookup {
    pub fn found(self) -> Option<FieldId> {
        match self {
            FieldLookup::Found(f) => Some(f),
            _ => None,
        }
    }
}

impl Model {
    pub fn declared_field(&self, class: ClassId, name: &str) -> Result<Option<FieldId>> {
        let name = Symbol::intern(name);
        let info = self.complete(class)?;
        Ok(info
            .fields
            .iter()
            .position(|f| f.name == name && !f.flags.contains(Flags::SYNTHETIC))
            .map(|index| FieldId {
                class,
                index: index as u32,
            }))
    }

    pub fn find_field(&self, class: ClassId, name: &str) -> Result<FieldLookup> {
        self.find_field_in(class, class, Symbol::intern(name), 0)
    }

    fn find_field_in(
        &self,
        site: ClassId,
        class: ClassId,
        name: Symbol,
        depth: u32,
    ) -> Result<FieldLookup> {
        if depth > 256 {
            return Ok(FieldLookup::NotFound);
        }
        let info = self.complete(class)?;
        if let Some(index) = info
            .fields
            .iter()
            .position(|f| f.name == name && !f.flags.contains(Flags::SYNTHETIC))
        {
            let flags = info.fields[index].flags;
            let inherited = class == site
                || flags.intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
                || !flags.contains(Flags::PRIVATE)
                    && self.class_package(class) == self.class_package(site);
            if !inherited {
                return Ok(FieldLookup::NotFound);
            }
            return Ok(FieldLookup::Found(FieldId {
                class,
                index: index as u32,
            }));
        }
        let mut best = FieldLookup::NotFound;
        if let Some(sup) = info.superclass_id() {
            best = self.find_field_in(site, sup, name, depth + 1)?;
        }
        for iface in info.interfaces.iter().filter_map(|t| t.class_id()) {
            if matches!(best, FieldLookup::Ambiguous(..)) {
                break;
            }
            let found = self.find_field_in(site, iface, name, depth + 1)?;
            best = match (best, found) {
                (FieldLookup::Found(a), FieldLookup::Found(b)) if a.class != b.class => {
                    FieldLookup::Ambiguous(a, b)
                }
                (FieldLookup::Found(a), FieldLookup::Ambiguous(b, c)) => {
                    FieldLookup::Ambiguous(a, if b.class != a.class { b } else { c })
                }
                (FieldLookup::NotFound, other) => other,
                (current, _) => current,
            };
        }
        Ok(best)
    }

    pub fn declared_methods(&self, class: ClassId, name: &str) -> Result<Vec<MethodId>> {
        let name = Symbol::intern(name);
        let info = self.complete(class)?;
        Ok(info
            .methods
            .iter()
            .enumerate()
            .filter(|(_, m)| m.name == name)
            .map(|(index, _)| MethodId {
                class,
                index: index as u32,
            })
            .collect())
    }

    pub fn methods_named(&self, class: ClassId, name: &str) -> Result<Vec<MethodId>> {
        let name = Symbol::intern(name);
        let cached = self.methods_named_cache.read().get(&(class, name)).cloned();
        if let Some(found) = cached {
            if self.completion_reads_tracked() {
                self.self_and_supertypes_tracked(class)?;
            }
            return Ok(found.iter().copied().collect());
        }
        let (supers, mut complete_ok) = self.self_and_supertypes_tracked(class)?;
        let mut out = Vec::new();
        for c in supers {
            match self.complete(c) {
                Ok(info) => out.extend(
                    info.methods
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.name == name)
                        .map(|(index, _)| MethodId {
                            class: c,
                            index: index as u32,
                        }),
                ),
                Err(e) if matches!(e.kind, ErrorKind::Busy | ErrorKind::Cycle) => {
                    complete_ok = false;
                }
                Err(_) => {}
            }
        }
        if complete_ok {
            self.methods_named_cache
                .write()
                .insert((class, name), Arc::from(out.as_slice()));
        }
        Ok(out)
    }

    pub fn superclass(&self, class: ClassId) -> Result<Option<ClassId>> {
        Ok(self.complete(class)?.superclass_id())
    }

    pub fn superclass_chain(&self, class: ClassId) -> Result<Vec<ClassId>> {
        let cached = self.superclass_chains.read().get(&class).cloned();
        if let Some(found) = cached {
            if self.completion_reads_tracked() {
                self.complete(class)?;
                for &c in found.iter() {
                    self.complete(c)?;
                }
            }
            return Ok(found.iter().copied().collect());
        }
        let mut out = Vec::new();
        let mut current = self.superclass(class)?;
        while let Some(c) = current {
            if out.contains(&c) || c == class {
                break;
            }
            out.push(c);
            current = self.superclass(c)?;
        }
        self.superclass_chains
            .write()
            .insert(class, Arc::from(out.as_slice()));
        Ok(out)
    }

    pub fn self_and_supertypes(&self, class: ClassId) -> Result<Vec<ClassId>> {
        Ok(self.self_and_supertypes_tracked(class)?.0)
    }

    fn self_and_supertypes_tracked(&self, class: ClassId) -> Result<(Vec<ClassId>, bool)> {
        let cached = self.supertype_closures.read().get(&class).cloned();
        if let Some(found) = cached {
            if self.completion_reads_tracked() {
                for &c in found.iter() {
                    let _ = self.complete(c);
                }
            }
            return Ok((found.iter().copied().collect(), true));
        }
        self.complete(class)?;
        let mut out = vec![class];
        let (_, complete_ok) = self.close_supertypes_tracked(&mut out, None);
        if complete_ok {
            self.supertype_closures
                .write()
                .insert(class, Arc::from(out.as_slice()));
        }
        Ok((out, complete_ok))
    }

    fn close_supertypes(&self, out: &mut Vec<ClassId>, target: Option<ClassId>) -> bool {
        self.close_supertypes_tracked(out, target).0
    }

    fn close_supertypes_tracked(
        &self,
        out: &mut Vec<ClassId>,
        target: Option<ClassId>,
    ) -> (bool, bool) {
        let mut seen: Option<FxHashSet<ClassId>> = None;
        let mut complete_ok = true;
        let mut i = 0;
        while i < out.len() {
            match self.complete(out[i]) {
                Ok(info) => {
                    let supers = info
                        .superclass_id()
                        .into_iter()
                        .chain(info.interfaces.iter().filter_map(|t| t.class_id()));
                    for sup in supers {
                        let fresh = match &mut seen {
                            Some(seen) => seen.insert(sup),
                            None => !out.contains(&sup),
                        };
                        if fresh {
                            if Some(sup) == target {
                                return (true, complete_ok);
                            }
                            out.push(sup);
                            if seen.is_none() && out.len() > 32 {
                                seen = Some(out.iter().copied().collect());
                            }
                        }
                    }
                }
                Err(e) if matches!(e.kind, ErrorKind::Busy | ErrorKind::Cycle) => {
                    complete_ok = false;
                }
                Err(_) => {}
            }
            i += 1;
        }
        (false, complete_ok)
    }

    pub fn is_subclass(&self, class: ClassId, base: ClassId) -> Result<bool> {
        if class == base {
            return Ok(true);
        }
        let base_is_interface = self.complete(base)?.is_interface();
        if base_is_interface {
            self.complete(class)?;
            let mut out = Vec::with_capacity(16);
            out.push(class);
            return Ok(self.close_supertypes(&mut out, Some(base)));
        }
        Ok(self.superclass_chain(class)?.contains(&base))
    }

    pub fn class_signature(&self, info: &ClassInfo) -> String {
        let mut out = String::new();
        write_type_parameters(&info.type_params, self, &mut out);
        match &info.superclass {
            Some(sup) => sup.write_signature(self, &mut out),
            None if info.name.as_str() != "java/lang/Object" => {
                out.push('L');
                out.push_str(self.class_name(self.object_class()).as_str());
                out.push(';');
            }
            None => {}
        }
        for iface in info.interfaces.iter() {
            iface.write_signature(self, &mut out);
        }
        out
    }

    pub fn method_signature(&self, method: &MethodInfo) -> String {
        let mut out = String::new();
        write_type_parameters(&method.type_params, self, &mut out);
        out.push('(');
        for p in method.params.iter() {
            p.write_signature(self, &mut out);
        }
        out.push(')');
        method.ret.write_signature(self, &mut out);
        if method.signature_throws {
            for t in method.throws.iter() {
                out.push('^');
                t.write_signature(self, &mut out);
            }
        }
        out
    }
}
