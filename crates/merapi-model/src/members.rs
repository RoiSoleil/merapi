use merapi_span::Symbol;
use rustc_hash::FxHashSet;

use crate::error::Result;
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
        self.find_field_in(class, Symbol::intern(name), 0)
    }

    fn find_field_in(&self, class: ClassId, name: Symbol, depth: u32) -> Result<FieldLookup> {
        if depth > 256 {
            return Ok(FieldLookup::NotFound);
        }
        let info = self.complete(class)?;
        if let Some(index) = info
            .fields
            .iter()
            .position(|f| f.name == name && !f.flags.contains(Flags::SYNTHETIC))
        {
            return Ok(FieldLookup::Found(FieldId {
                class,
                index: index as u32,
            }));
        }
        let mut best = FieldLookup::NotFound;
        if let Some(sup) = info.superclass_id() {
            best = self.find_field_in(sup, name, depth + 1)?;
        }
        for iface in info.interfaces.iter().filter_map(|t| t.class_id()) {
            if matches!(best, FieldLookup::Ambiguous(..)) {
                break;
            }
            let found = self.find_field_in(iface, name, depth + 1)?;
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
        let mut out = Vec::new();
        for c in self.self_and_supertypes(class)? {
            let Ok(info) = self.complete(c) else {
                continue;
            };
            out.extend(
                info.methods
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| m.name == name)
                    .map(|(index, _)| MethodId {
                        class: c,
                        index: index as u32,
                    }),
            );
        }
        Ok(out)
    }

    pub fn superclass(&self, class: ClassId) -> Result<Option<ClassId>> {
        Ok(self.complete(class)?.superclass_id())
    }

    pub fn superclass_chain(&self, class: ClassId) -> Result<Vec<ClassId>> {
        let mut out = Vec::new();
        let mut current = self.superclass(class)?;
        while let Some(c) = current {
            if out.contains(&c) || c == class {
                break;
            }
            out.push(c);
            current = self.superclass(c)?;
        }
        Ok(out)
    }

    pub fn self_and_supertypes(&self, class: ClassId) -> Result<Vec<ClassId>> {
        self.complete(class)?;
        let mut out = vec![class];
        self.close_supertypes(&mut out, None);
        Ok(out)
    }

    fn close_supertypes(&self, out: &mut Vec<ClassId>, target: Option<ClassId>) -> bool {
        let mut seen: Option<FxHashSet<ClassId>> = None;
        let mut i = 0;
        while i < out.len() {
            if let Ok(info) = self.complete(out[i]) {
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
                            return true;
                        }
                        out.push(sup);
                        if seen.is_none() && out.len() > 32 {
                            seen = Some(out.iter().copied().collect());
                        }
                    }
                }
            }
            i += 1;
        }
        false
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
