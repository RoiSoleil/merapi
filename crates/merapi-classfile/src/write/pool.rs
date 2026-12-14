use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use crate::constant::tag;
use crate::descriptor::descriptor_slots;
use crate::mutf8::{encode_mutf8, encode_mutf8_utf16};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PoolEntry {
    Utf8(Box<[u8]>),
    Integer(i32),
    Float(u32),
    Long(i64),
    Double(u64),
    Class(u16),
    String(u16),
    Fieldref(u16, u16),
    Methodref(u16, u16),
    InterfaceMethodref(u16, u16),
    NameAndType(u16, u16),
    MethodHandle(u8, u16),
    MethodType(u16),
    Dynamic(u16, u16),
    InvokeDynamic(u16, u16),
    Module(u16),
    Package(u16),
}

impl PoolEntry {
    pub fn tag(&self) -> u8 {
        match self {
            PoolEntry::Utf8(_) => tag::UTF8,
            PoolEntry::Integer(_) => tag::INTEGER,
            PoolEntry::Float(_) => tag::FLOAT,
            PoolEntry::Long(_) => tag::LONG,
            PoolEntry::Double(_) => tag::DOUBLE,
            PoolEntry::Class(_) => tag::CLASS,
            PoolEntry::String(_) => tag::STRING,
            PoolEntry::Fieldref(..) => tag::FIELDREF,
            PoolEntry::Methodref(..) => tag::METHODREF,
            PoolEntry::InterfaceMethodref(..) => tag::INTERFACE_METHODREF,
            PoolEntry::NameAndType(..) => tag::NAME_AND_TYPE,
            PoolEntry::MethodHandle(..) => tag::METHOD_HANDLE,
            PoolEntry::MethodType(_) => tag::METHOD_TYPE,
            PoolEntry::Dynamic(..) => tag::DYNAMIC,
            PoolEntry::InvokeDynamic(..) => tag::INVOKE_DYNAMIC,
            PoolEntry::Module(_) => tag::MODULE,
            PoolEntry::Package(_) => tag::PACKAGE,
        }
    }

    pub fn is_wide(&self) -> bool {
        matches!(self, PoolEntry::Long(_) | PoolEntry::Double(_))
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct FxHasher(u64);

impl Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, remainder) = bytes.as_chunks::<8>();
        for &chunk in chunks {
            self.write_u64(u64::from_le_bytes(chunk));
        }
        for &b in remainder {
            self.write_u64(b as u64);
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.write_u64(i as u64);
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.write_u64(i as u64);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.write_u64(i as u64);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

pub(crate) type FxBuild = BuildHasherDefault<FxHasher>;

fn hash_parts(tag: u8, a: u64, bytes: &[u8]) -> u64 {
    let mut h = FxHasher::default();
    h.write_u64(tag as u64);
    h.write_u64(a);
    h.write(bytes);
    h.write_u64(bytes.len() as u64);
    h.finish()
}

fn hash_entry(e: &PoolEntry) -> u64 {
    let pair = |a: u16, b: u16| ((a as u64) << 16) | b as u64;
    let a = match e {
        PoolEntry::Utf8(b) => return hash_parts(e.tag(), 0, b),
        PoolEntry::Integer(v) => *v as u32 as u64,
        PoolEntry::Float(v) => *v as u64,
        PoolEntry::Long(v) => *v as u64,
        PoolEntry::Double(v) => *v,
        PoolEntry::Class(a)
        | PoolEntry::String(a)
        | PoolEntry::MethodType(a)
        | PoolEntry::Module(a)
        | PoolEntry::Package(a) => *a as u64,
        PoolEntry::Fieldref(a, b)
        | PoolEntry::Methodref(a, b)
        | PoolEntry::InterfaceMethodref(a, b)
        | PoolEntry::NameAndType(a, b)
        | PoolEntry::Dynamic(a, b)
        | PoolEntry::InvokeDynamic(a, b) => pair(*a, *b),
        PoolEntry::MethodHandle(k, r) => pair(*k as u16, *r),
    };
    hash_parts(e.tag(), a, &[])
}

#[derive(Clone, Debug, Default)]
struct Index {
    slots: Vec<u16>,
    len: usize,
}

impl Index {
    fn find(
        &self,
        entries: &[Option<PoolEntry>],
        hash: u64,
        eq: impl Fn(&PoolEntry) -> bool,
    ) -> Option<u16> {
        if self.slots.is_empty() {
            return None;
        }
        let mask = self.slots.len() - 1;
        let mut i = hash as usize & mask;
        loop {
            let s = self.slots[i];
            if s == 0 {
                return None;
            }
            if let Some(Some(e)) = entries.get(s as usize)
                && eq(e)
            {
                return Some(s);
            }
            i = (i + 1) & mask;
        }
    }

    fn insert_slot(slots: &mut [u16], hash: u64, index: u16) {
        let mask = slots.len() - 1;
        let mut i = hash as usize & mask;
        while slots[i] != 0 {
            i = (i + 1) & mask;
        }
        slots[i] = index;
    }

    fn insert(&mut self, entries: &[Option<PoolEntry>], hash: u64, index: u16) {
        if (self.len + 1) * 2 > self.slots.len() {
            let size = (self.slots.len() * 2).max(64);
            let mut slots = vec![0u16; size];
            for &s in self.slots.iter().filter(|&&s| s != 0) {
                if let Some(Some(e)) = entries.get(s as usize) {
                    Self::insert_slot(&mut slots, hash_entry(e), s);
                }
            }
            self.slots = slots;
        }
        Self::insert_slot(&mut self.slots, hash, index);
        self.len += 1;
    }
}

#[derive(Clone, Debug)]
pub struct ConstantPoolBuilder {
    entries: Vec<Option<PoolEntry>>,
    index: Index,
    bootstrap: Vec<(u16, Vec<u16>)>,
    bootstrap_map: HashMap<(u16, Vec<u16>), u16, FxBuild>,
    names: Vec<(&'static str, u16)>,
    member_slots: Vec<Option<(u16, u8)>>,
    overflow: bool,
    too_long: bool,
}

impl Default for ConstantPoolBuilder {
    fn default() -> ConstantPoolBuilder {
        ConstantPoolBuilder::new()
    }
}

impl ConstantPoolBuilder {
    pub fn new() -> ConstantPoolBuilder {
        ConstantPoolBuilder::with_capacity(64)
    }

    pub fn with_capacity(n: usize) -> ConstantPoolBuilder {
        let mut entries = Vec::with_capacity(n);
        entries.push(None);
        ConstantPoolBuilder {
            entries,
            index: Index {
                slots: vec![0; (n * 2).next_power_of_two().max(64)],
                len: 0,
            },
            bootstrap: Vec::new(),
            bootstrap_map: HashMap::default(),
            names: Vec::new(),
            member_slots: Vec::new(),
            overflow: false,
            too_long: false,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.len() <= 1
    }

    pub fn overflowed(&self) -> bool {
        self.overflow
    }

    pub fn has_too_long_utf8(&self) -> bool {
        self.too_long
    }

    pub fn get(&self, index: u16) -> Option<&PoolEntry> {
        self.entries.get(index as usize)?.as_ref()
    }

    fn push(&mut self, entry: PoolEntry) -> u16 {
        if let PoolEntry::Utf8(b) = &entry
            && b.len() > 0xFFFF
        {
            self.too_long = true;
            return 0;
        }
        let size = if entry.is_wide() { 2 } else { 1 };
        if self.entries.len() + size > 0xFFFF {
            self.overflow = true;
            return 0;
        }
        let index = self.entries.len() as u16;
        let hash = hash_entry(&entry);
        let known = self
            .index
            .find(&self.entries, hash, |e| *e == entry)
            .is_some();
        self.entries.push(Some(entry));
        if size == 2 {
            self.entries.push(None);
        }
        if !known {
            self.index.insert(&self.entries, hash, index);
        }
        index
    }

    fn push_new(&mut self, entry: PoolEntry, hash: u64) -> u16 {
        if let PoolEntry::Utf8(b) = &entry
            && b.len() > 0xFFFF
        {
            self.too_long = true;
            return 0;
        }
        let size = if entry.is_wide() { 2 } else { 1 };
        if self.entries.len() + size > 0xFFFF {
            self.overflow = true;
            return 0;
        }
        let index = self.entries.len() as u16;
        self.entries.push(Some(entry));
        if size == 2 {
            self.entries.push(None);
        }
        self.index.insert(&self.entries, hash, index);
        index
    }

    pub fn add(&mut self, entry: PoolEntry) -> u16 {
        let hash = hash_entry(&entry);
        if let Some(i) = self.index.find(&self.entries, hash, |e| *e == entry) {
            return i;
        }
        self.push_new(entry, hash)
    }

    pub fn push_unshared(&mut self, entry: PoolEntry) -> u16 {
        self.push(entry)
    }

    pub(crate) fn push_unusable(&mut self) {
        if self.entries.len() < 0xFFFF {
            self.entries.push(None);
        } else {
            self.overflow = true;
        }
    }

    pub fn utf8(&mut self, s: &str) -> u16 {
        let bytes = s.as_bytes();
        if bytes.is_ascii() {
            if !bytes.contains(&0) {
                return self.utf8_bytes(bytes);
            }
        } else if !bytes.iter().any(|&b| b == 0 || b >= 0xF0) {
            return self.utf8_bytes(bytes);
        }
        let mut b = Vec::with_capacity(bytes.len());
        encode_mutf8(s, &mut b);
        self.utf8_bytes(&b)
    }

    pub fn utf8_static(&mut self, s: &'static str) -> u16 {
        if let Some(&(_, i)) = self.names.iter().find(|(n, _)| *n == s) {
            return i;
        }
        let i = self.utf8(s);
        if i != 0 {
            self.names.push((s, i));
        }
        i
    }

    pub fn utf8_bytes(&mut self, mutf8: &[u8]) -> u16 {
        let hash = hash_parts(crate::constant::tag::UTF8, 0, mutf8);
        let found = self.index.find(
            &self.entries,
            hash,
            |e| matches!(e, PoolEntry::Utf8(b) if **b == *mutf8),
        );
        match found {
            Some(i) => i,
            None => self.push_new(PoolEntry::Utf8(mutf8.into()), hash),
        }
    }

    pub fn integer(&mut self, v: i32) -> u16 {
        self.add(PoolEntry::Integer(v))
    }

    pub fn float(&mut self, v: f32) -> u16 {
        self.add(PoolEntry::Float(v.to_bits()))
    }

    pub fn long(&mut self, v: i64) -> u16 {
        self.add(PoolEntry::Long(v))
    }

    pub fn double(&mut self, v: f64) -> u16 {
        self.add(PoolEntry::Double(v.to_bits()))
    }

    pub fn class(&mut self, internal_name: &str) -> u16 {
        let n = self.utf8(internal_name);
        self.add(PoolEntry::Class(n))
    }

    pub fn class_bytes(&mut self, internal_name: &[u8]) -> u16 {
        let n = self.utf8_bytes(internal_name);
        self.add(PoolEntry::Class(n))
    }

    pub fn string(&mut self, s: &str) -> u16 {
        let n = self.utf8(s);
        self.add(PoolEntry::String(n))
    }

    pub fn string_utf16(&mut self, units: &[u16]) -> u16 {
        let mut b = Vec::with_capacity(units.len());
        encode_mutf8_utf16(units, &mut b);
        let n = self.utf8_bytes(&b);
        self.add(PoolEntry::String(n))
    }

    pub fn utf8_utf16(&mut self, units: &[u16]) -> u16 {
        let mut b = Vec::with_capacity(units.len());
        encode_mutf8_utf16(units, &mut b);
        self.utf8_bytes(&b)
    }

    pub fn name_and_type(&mut self, name: &str, descriptor: &str) -> u16 {
        let n = self.utf8(name);
        let d = self.utf8(descriptor);
        self.add(PoolEntry::NameAndType(n, d))
    }

    pub fn field_ref(&mut self, owner: &str, name: &str, descriptor: &str) -> u16 {
        let c = self.class(owner);
        let nt = self.name_and_type(name, descriptor);
        self.add(PoolEntry::Fieldref(c, nt))
    }

    pub fn method_ref(&mut self, owner: &str, name: &str, descriptor: &str) -> u16 {
        let c = self.class(owner);
        let nt = self.name_and_type(name, descriptor);
        self.add(PoolEntry::Methodref(c, nt))
    }

    pub fn interface_method_ref(&mut self, owner: &str, name: &str, descriptor: &str) -> u16 {
        let c = self.class(owner);
        let nt = self.name_and_type(name, descriptor);
        self.add(PoolEntry::InterfaceMethodref(c, nt))
    }

    pub fn method_handle(&mut self, kind: u8, reference: u16) -> u16 {
        self.add(PoolEntry::MethodHandle(kind, reference))
    }

    pub fn method_type(&mut self, descriptor: &str) -> u16 {
        let d = self.utf8(descriptor);
        self.add(PoolEntry::MethodType(d))
    }

    pub fn dynamic(&mut self, bootstrap_method: u16, name: &str, descriptor: &str) -> u16 {
        let nt = self.name_and_type(name, descriptor);
        self.add(PoolEntry::Dynamic(bootstrap_method, nt))
    }

    pub fn invoke_dynamic(&mut self, bootstrap_method: u16, name: &str, descriptor: &str) -> u16 {
        let nt = self.name_and_type(name, descriptor);
        self.add(PoolEntry::InvokeDynamic(bootstrap_method, nt))
    }

    pub fn module(&mut self, name: &str) -> u16 {
        let n = self.utf8(name);
        self.add(PoolEntry::Module(n))
    }

    pub fn package(&mut self, name: &str) -> u16 {
        let n = self.utf8(name);
        self.add(PoolEntry::Package(n))
    }

    pub fn bootstrap_method(&mut self, method_handle: u16, arguments: &[u16]) -> u16 {
        let key = (method_handle, arguments.to_vec());
        if let Some(&i) = self.bootstrap_map.get(&key) {
            return i;
        }
        self.push_bootstrap(method_handle, arguments.to_vec())
    }

    pub(crate) fn push_bootstrap(&mut self, method_handle: u16, arguments: Vec<u16>) -> u16 {
        if self.bootstrap.len() >= 0xFFFF {
            self.overflow = true;
            return 0;
        }
        let i = self.bootstrap.len() as u16;
        self.bootstrap_map
            .entry((method_handle, arguments.clone()))
            .or_insert(i);
        self.bootstrap.push((method_handle, arguments));
        i
    }

    pub fn bootstrap_methods(&self) -> &[(u16, Vec<u16>)] {
        &self.bootstrap
    }

    pub fn utf8_at(&self, index: u16) -> Option<&[u8]> {
        match self.get(index)? {
            PoolEntry::Utf8(b) => Some(b),
            _ => None,
        }
    }

    pub fn class_name_at(&self, index: u16) -> Option<&[u8]> {
        match self.get(index)? {
            PoolEntry::Class(n) => self.utf8_at(*n),
            _ => None,
        }
    }

    pub fn name_and_type_at(&self, index: u16) -> Option<(&[u8], &[u8])> {
        match self.get(index)? {
            PoolEntry::NameAndType(n, d) => Some((self.utf8_at(*n)?, self.utf8_at(*d)?)),
            _ => None,
        }
    }

    pub(crate) fn member_slots(&mut self, index: u16) -> Option<(u16, u8)> {
        if (index as usize) >= self.entries.len() {
            return None;
        }
        let i = index as usize;
        if let Some(cell) = self.member_slots.get(i)
            && let Some(slots) = *cell
        {
            return Some(slots);
        }
        let slots = self
            .member_at(index)
            .and_then(|(_, _, d)| descriptor_slots(d))?;
        if self.member_slots.len() <= i {
            self.member_slots.resize(i + 1, None);
        }
        self.member_slots[i] = Some(slots);
        Some(slots)
    }

    pub fn member_at(&self, index: u16) -> Option<(&[u8], &[u8], &[u8])> {
        match self.get(index)? {
            PoolEntry::Fieldref(c, nt)
            | PoolEntry::Methodref(c, nt)
            | PoolEntry::InterfaceMethodref(c, nt) => {
                let (n, d) = self.name_and_type_at(*nt)?;
                Some((self.class_name_at(*c)?, n, d))
            }
            PoolEntry::Dynamic(_, nt) | PoolEntry::InvokeDynamic(_, nt) => {
                let (n, d) = self.name_and_type_at(*nt)?;
                Some((&[], n, d))
            }
            _ => None,
        }
    }

    pub fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.entries.len() as u16).to_be_bytes());
        for e in self.entries.iter().flatten() {
            out.push(e.tag());
            match e {
                PoolEntry::Utf8(b) => {
                    out.extend_from_slice(&(b.len() as u16).to_be_bytes());
                    out.extend_from_slice(b);
                }
                PoolEntry::Integer(v) => out.extend_from_slice(&v.to_be_bytes()),
                PoolEntry::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
                PoolEntry::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
                PoolEntry::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
                PoolEntry::Class(a)
                | PoolEntry::String(a)
                | PoolEntry::MethodType(a)
                | PoolEntry::Module(a)
                | PoolEntry::Package(a) => out.extend_from_slice(&a.to_be_bytes()),
                PoolEntry::Fieldref(a, b)
                | PoolEntry::Methodref(a, b)
                | PoolEntry::InterfaceMethodref(a, b)
                | PoolEntry::NameAndType(a, b)
                | PoolEntry::Dynamic(a, b)
                | PoolEntry::InvokeDynamic(a, b) => {
                    out.extend_from_slice(&a.to_be_bytes());
                    out.extend_from_slice(&b.to_be_bytes());
                }
                PoolEntry::MethodHandle(k, r) => {
                    out.push(*k);
                    out.extend_from_slice(&r.to_be_bytes());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_keeps_the_index_zero_placeholder() {
        let mut p = ConstantPoolBuilder::default();
        assert_eq!(p.utf8("a"), 1);
        assert_eq!(p.len(), 2);
        assert_eq!(p.utf8("a"), 1);
    }

    #[test]
    fn utf8_longer_than_65535_bytes_is_rejected() {
        let mut p = ConstantPoolBuilder::new();
        let max = "x".repeat(0xFFFF);
        assert_eq!(p.utf8(&max), 1);
        assert!(!p.has_too_long_utf8());
        assert_eq!(p.utf8(&"x".repeat(0x10000)), 0);
        assert!(p.has_too_long_utf8());
        let mut q = ConstantPoolBuilder::new();
        q.string(&"\0".repeat(40_000));
        assert!(q.has_too_long_utf8());
    }

    #[test]
    fn member_slots_caches_only_resolved_members() {
        let mut p = ConstantPoolBuilder::new();
        let class = p.class("C");
        assert_eq!(p.utf8("m"), 3);
        assert_eq!(p.utf8("()V"), 4);
        let nt = (p.len() + 1) as u16;
        let member = p.add(PoolEntry::Methodref(class, nt));
        assert_eq!(member, 5);
        assert_eq!(p.member_slots(member), None);
        assert_eq!(p.name_and_type("m", "()V"), nt);
        assert_eq!(p.member_slots(member), Some((0, 0)));
    }
}
