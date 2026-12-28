use std::borrow::Cow;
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

    #[inline]
    pub fn is_wide(&self) -> bool {
        matches!(self, PoolEntry::Long(_) | PoolEntry::Double(_))
    }

    pub(crate) fn encoded_len(&self) -> usize {
        match self {
            PoolEntry::Utf8(b) => 3 + b.len(),
            PoolEntry::Integer(_) | PoolEntry::Float(_) => 5,
            PoolEntry::Long(_) | PoolEntry::Double(_) => 9,
            PoolEntry::Class(_)
            | PoolEntry::String(_)
            | PoolEntry::MethodType(_)
            | PoolEntry::Module(_)
            | PoolEntry::Package(_) => 3,
            PoolEntry::Fieldref(..)
            | PoolEntry::Methodref(..)
            | PoolEntry::InterfaceMethodref(..)
            | PoolEntry::NameAndType(..)
            | PoolEntry::Dynamic(..)
            | PoolEntry::InvokeDynamic(..) => 5,
            PoolEntry::MethodHandle(..) => 4,
        }
    }
}

#[inline]
fn has_zero(bytes: &[u8]) -> bool {
    let (chunks, tail) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let x = u64::from_ne_bytes(chunk);
        if x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080 != 0 {
            return true;
        }
    }
    tail.contains(&0)
}

#[inline]
fn mutf8(s: &str) -> Cow<'_, [u8]> {
    let bytes = s.as_bytes();
    if bytes.is_ascii() {
        if !has_zero(bytes) {
            return Cow::Borrowed(bytes);
        }
    } else if !bytes.iter().any(|&b| b == 0 || b >= 0xF0) {
        return Cow::Borrowed(bytes);
    }
    let mut b = Vec::with_capacity(bytes.len());
    encode_mutf8(s, &mut b);
    Cow::Owned(b)
}

fn mutf8_utf16_len(units: &[u16]) -> usize {
    units
        .iter()
        .map(|&u| {
            if u != 0 && u < 0x80 {
                1
            } else if u < 0x800 {
                2
            } else {
                3
            }
        })
        .sum()
}

pub const PLAIN_TEXT: u8 = 0xFF;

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

const UTF8_HASH_SEED: u64 = 0x0d45_69ee_47d3_c0f2;

#[inline]
fn hash_utf8(bytes: &[u8]) -> u64 {
    let mut h = FxHasher(UTF8_HASH_SEED);
    h.write(bytes);
    h.write_u64(bytes.len() as u64);
    h.finish()
}

#[inline]
fn hash_parts(tag: u8, a: u64, bytes: &[u8]) -> u64 {
    let mut h = FxHasher::default();
    h.write_u64(tag as u64);
    h.write_u64(a);
    h.write(bytes);
    h.write_u64(bytes.len() as u64);
    h.finish()
}

#[inline]
fn hash_entry(e: &PoolEntry) -> u64 {
    let pair = |a: u16, b: u16| ((a as u64) << 16) | b as u64;
    let a = match e {
        PoolEntry::Utf8(b) => return hash_utf8(b),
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
    #[inline]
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

    #[inline]
    fn insert_slot(slots: &mut [u16], hash: u64, index: u16) {
        let mask = slots.len() - 1;
        let mut i = hash as usize & mask;
        while slots[i] != 0 {
            i = (i + 1) & mask;
        }
        slots[i] = index;
    }

    #[inline]
    fn insert(&mut self, entries: &[Option<PoolEntry>], hash: u64, index: u16) {
        if (self.len + 1) * 2 > self.slots.len() {
            self.grow(entries);
        }
        Self::insert_slot(&mut self.slots, hash, index);
        self.len += 1;
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self, entries: &[Option<PoolEntry>]) {
        let size = (self.slots.len() * 4).max(64);
        let mut slots = vec![0u16; size];
        for &s in self.slots.iter().filter(|&&s| s != 0) {
            if let Some(Some(e)) = entries.get(s as usize) {
                Self::insert_slot(&mut slots, hash_entry(e), s);
            }
        }
        self.slots = slots;
    }
}

#[derive(Clone, Debug)]
pub struct ConstantPoolBuilder {
    entries: Vec<Option<PoolEntry>>,
    index: Index,
    bootstrap: Vec<(u16, Vec<u16>)>,
    bootstrap_heads: HashMap<u64, u32, FxBuild>,
    bootstrap_next: Vec<u32>,
    pub bootstrap_arguments_first: bool,
    names: Vec<(&'static str, u16)>,
    member_slots: Vec<Option<(u16, u8)>>,
    desc_slots: Vec<Option<(u16, u8)>>,
    overflow: bool,
    too_long: Option<Box<[u8]>>,
    separate: bool,
    class_strings: bool,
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
            bootstrap_heads: HashMap::default(),
            bootstrap_next: Vec::new(),
            bootstrap_arguments_first: true,
            names: Vec::new(),
            member_slots: Vec::new(),
            desc_slots: Vec::new(),
            overflow: false,
            too_long: None,
            separate: false,
            class_strings: false,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.len() <= 1
    }

    #[inline]
    pub fn overflowed(&self) -> bool {
        self.overflow
    }

    #[inline]
    pub fn has_too_long_utf8(&self) -> bool {
        self.too_long.is_some()
    }

    pub fn is_method(&self, index: u16) -> bool {
        matches!(
            self.get(index),
            Some(PoolEntry::Methodref(..) | PoolEntry::InterfaceMethodref(..))
        )
    }

    #[inline]
    pub fn too_long_utf8(&self) -> Option<&[u8]> {
        self.too_long.as_deref()
    }

    #[inline]
    pub fn get(&self, index: u16) -> Option<&PoolEntry> {
        self.entries.get(index as usize)?.as_ref()
    }

    fn push(&mut self, entry: PoolEntry) -> u16 {
        if let PoolEntry::Utf8(b) = &entry
            && b.len() > 0xFFFF
        {
            self.too_long.get_or_insert_with(|| b[..].into());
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

    #[inline]
    fn push_new(&mut self, entry: PoolEntry, hash: u64) -> u16 {
        if let PoolEntry::Utf8(b) = &entry
            && b.len() > 0xFFFF
        {
            self.too_long.get_or_insert_with(|| b[..].into());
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

    #[inline]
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

    pub fn separate_names(&mut self) {
        self.separate = true;
    }

    pub fn class_strings(&mut self, on: bool) {
        self.class_strings = on;
    }

    #[inline]
    fn plain<'b>(&self, text: Cow<'b, [u8]>) -> Cow<'b, [u8]> {
        match self.separate {
            true => Self::marked(text),
            false => text,
        }
    }

    #[cold]
    fn marked(text: Cow<'_, [u8]>) -> Cow<'_, [u8]> {
        if text.len() >= 0xFFFF || !text.contains(&b'$') {
            return text;
        }
        let mut marked = Vec::with_capacity(text.len() + 1);
        marked.push(PLAIN_TEXT);
        marked.extend_from_slice(&text);
        Cow::Owned(marked)
    }

    #[inline]
    fn plain_string<'b>(&self, text: Cow<'b, [u8]>) -> Cow<'b, [u8]> {
        match self.class_strings && !text.starts_with(b"lambda$") {
            true => text,
            false => self.plain(text),
        }
    }

    #[inline]
    pub fn utf8(&mut self, s: &str) -> u16 {
        match self.plain(mutf8(s)) {
            Cow::Borrowed(bytes) => self.utf8_bytes(bytes),
            Cow::Owned(bytes) => self.utf8_vec(bytes),
        }
    }

    #[inline]
    pub fn descriptor(&mut self, s: &str) -> u16 {
        match mutf8(s) {
            Cow::Borrowed(bytes) => self.utf8_bytes(bytes),
            Cow::Owned(bytes) => self.utf8_vec(bytes),
        }
    }

    #[inline]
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

    #[inline]
    pub fn utf8_bytes(&mut self, mutf8: &[u8]) -> u16 {
        let hash = hash_utf8(mutf8);
        match self.find_utf8_hashed(mutf8, hash) {
            Some(i) => i,
            None => self.push_new(PoolEntry::Utf8(mutf8.into()), hash),
        }
    }

    fn utf8_vec(&mut self, mutf8: Vec<u8>) -> u16 {
        let hash = hash_utf8(&mutf8);
        if let Some(i) = self.find_utf8_hashed(&mutf8, hash) {
            return i;
        }
        self.push_new(PoolEntry::Utf8(mutf8.into_boxed_slice()), hash)
    }

    fn find_utf8(&self, mutf8: &[u8]) -> Option<u16> {
        self.find_utf8_hashed(mutf8, hash_utf8(mutf8))
    }

    #[inline]
    fn find_utf8_hashed(&self, mutf8: &[u8], hash: u64) -> Option<u16> {
        self.index.find(
            &self.entries,
            hash,
            |e| matches!(e, PoolEntry::Utf8(b) if **b == *mutf8),
        )
    }

    #[inline]
    fn find_entry(&self, entry: &PoolEntry) -> Option<u16> {
        self.index
            .find(&self.entries, hash_entry(entry), |e| e == entry)
    }

    #[inline]
    fn lookup_utf8(&self, mutf8: &[u8]) -> Result<u16, u64> {
        let hash = hash_utf8(mutf8);
        self.find_utf8_hashed(mutf8, hash).ok_or(hash)
    }

    #[inline]
    fn utf8_found(&mut self, mutf8: &[u8], found: Result<u16, u64>) -> u16 {
        match found {
            Ok(i) => i,
            Err(hash) => match self.find_utf8_hashed(mutf8, hash) {
                Some(i) => i,
                None => self.push_new(PoolEntry::Utf8(mutf8.into()), hash),
            },
        }
    }

    fn find_nat(&self, name: &[u8], descriptor: &[u8]) -> Option<u16> {
        let n = self.find_utf8(name)?;
        let d = self.find_utf8(descriptor)?;
        self.find_entry(&PoolEntry::NameAndType(n, d))
    }

    #[inline]
    fn reserve(&mut self) -> u16 {
        if self.entries.len() + 1 > 0xFFFF {
            self.overflow = true;
            return 0;
        }
        let index = self.entries.len() as u16;
        self.entries.push(None);
        index
    }

    fn fill(&mut self, index: u16, entry: PoolEntry) -> u16 {
        let hash = hash_entry(&entry);
        self.fill_hashed(index, entry, hash)
    }

    #[inline]
    fn fill_hashed(&mut self, index: u16, entry: PoolEntry, hash: u64) -> u16 {
        if index == 0 {
            return 0;
        }
        self.entries[index as usize] = Some(entry);
        self.index.insert(&self.entries, hash, index);
        index
    }

    #[inline]
    fn named(&mut self, name: &[u8], make: fn(u16) -> PoolEntry) -> u16 {
        let utf8 = self.lookup_utf8(name);
        if let Ok(n) = utf8 {
            let entry = make(n);
            let hash = hash_entry(&entry);
            if let Some(i) = self.index.find(&self.entries, hash, |e| *e == entry) {
                return i;
            }
            let index = self.reserve();
            return self.fill_hashed(index, entry, hash);
        }
        let index = self.reserve();
        let Err(hash) = utf8 else { unreachable!() };
        let n = self.push_new(PoolEntry::Utf8(name.into()), hash);
        self.fill(index, make(n))
    }

    fn named_vec(&mut self, name: Vec<u8>, make: fn(u16) -> PoolEntry) -> u16 {
        let hash = hash_utf8(&name);
        if let Some(n) = self.find_utf8_hashed(&name, hash) {
            let entry = make(n);
            let hash = hash_entry(&entry);
            if let Some(i) = self.index.find(&self.entries, hash, |e| *e == entry) {
                return i;
            }
            let index = self.reserve();
            return self.fill_hashed(index, entry, hash);
        }
        let index = self.reserve();
        let n = self.push_new(PoolEntry::Utf8(name.into_boxed_slice()), hash);
        self.fill(index, make(n))
    }

    fn fill_nat(&mut self, index: u16, name: &[u8], descriptor: &[u8]) -> u16 {
        let n = self.utf8_bytes(name);
        let d = self.utf8_bytes(descriptor);
        self.fill(index, PoolEntry::NameAndType(n, d))
    }

    #[inline]
    fn member(
        &mut self,
        make: fn(u16, u16) -> PoolEntry,
        owner: &[u8],
        name: &[u8],
        descriptor: &[u8],
    ) -> u16 {
        self.member_entry(make, owner, name, descriptor, false)
    }

    fn member_entry(
        &mut self,
        make: fn(u16, u16) -> PoolEntry,
        owner: &[u8],
        name: &[u8],
        descriptor: &[u8],
        unique: bool,
    ) -> u16 {
        let owner_utf8 = self.lookup_utf8(owner);
        let name_utf8 = self.lookup_utf8(name);
        let descriptor_utf8 = self.lookup_utf8(descriptor);
        let class = owner_utf8
            .ok()
            .and_then(|n| self.find_entry(&PoolEntry::Class(n)));
        let nat = match (name_utf8, descriptor_utf8) {
            (Ok(n), Ok(d)) => self.find_entry(&PoolEntry::NameAndType(n, d)),
            _ => None,
        };
        if !unique
            && let (Some(c), Some(nt)) = (class, nat)
            && let Some(i) = self.find_entry(&make(c, nt))
        {
            return i;
        }
        let index = self.reserve();
        let class = class.ok_or_else(|| self.reserve());
        let nat = nat.ok_or_else(|| self.reserve());
        let owner_added = owner_utf8.is_err();
        let c = class.unwrap_or_else(|reserved| {
            let n = match owner_utf8 {
                Ok(n) => n,
                Err(hash) => self.push_new(PoolEntry::Utf8(owner.into()), hash),
            };
            self.fill(reserved, PoolEntry::Class(n))
        });
        let nt = nat.unwrap_or_else(|reserved| {
            let n = match name_utf8 {
                Ok(n) => n,
                Err(hash) if owner_added && owner == name => self.utf8_found(name, Err(hash)),
                Err(hash) => self.push_new(PoolEntry::Utf8(name.into()), hash),
            };
            let d = match descriptor_utf8 {
                Ok(d) => d,
                Err(hash)
                    if (owner_added && owner == descriptor)
                        || (name_utf8.is_err() && name == descriptor) =>
                {
                    self.utf8_found(descriptor, Err(hash))
                }
                Err(hash) => self.push_new(PoolEntry::Utf8(descriptor.into()), hash),
            };
            self.fill(reserved, PoolEntry::NameAndType(n, d))
        });
        self.fill(index, make(c, nt))
    }

    fn with_nat(
        &mut self,
        make: fn(u16, u16) -> PoolEntry,
        bootstrap_method: u16,
        name: &[u8],
        descriptor: &[u8],
    ) -> u16 {
        let nat = self.find_nat(name, descriptor);
        if let Some(nt) = nat
            && let Some(i) = self.find_entry(&make(bootstrap_method, nt))
        {
            return i;
        }
        let index = self.reserve();
        let nt = match nat {
            Some(nt) => nt,
            None => {
                let reserved = self.reserve();
                self.fill_nat(reserved, name, descriptor)
            }
        };
        self.fill(index, make(bootstrap_method, nt))
    }

    #[inline]
    pub fn integer(&mut self, v: i32) -> u16 {
        self.add(PoolEntry::Integer(v))
    }

    #[inline]
    pub fn float(&mut self, v: f32) -> u16 {
        self.add(PoolEntry::Float(if v.is_nan() {
            0x7fc0_0000
        } else {
            v.to_bits()
        }))
    }

    #[inline]
    pub fn long(&mut self, v: i64) -> u16 {
        self.add(PoolEntry::Long(v))
    }

    #[inline]
    pub fn double(&mut self, v: f64) -> u16 {
        self.add(PoolEntry::Double(if v.is_nan() {
            0x7ff8_0000_0000_0000
        } else {
            v.to_bits()
        }))
    }

    #[inline]
    pub fn class(&mut self, internal_name: &str) -> u16 {
        self.named(&mutf8(internal_name), PoolEntry::Class)
    }

    #[inline]
    pub fn class_bytes(&mut self, internal_name: &[u8]) -> u16 {
        self.named(internal_name, PoolEntry::Class)
    }

    #[inline]
    pub fn string(&mut self, s: &str) -> u16 {
        let text = self.plain_string(mutf8(s));
        self.named(&text, PoolEntry::String)
    }

    #[inline]
    pub fn string_utf16(&mut self, units: &[u16]) -> u16 {
        let mut b = Vec::with_capacity(mutf8_utf16_len(units));
        encode_mutf8_utf16(units, &mut b);
        let b = self.plain_string(Cow::Owned(b)).into_owned();
        self.named_vec(b, PoolEntry::String)
    }

    #[inline]
    pub fn utf8_utf16(&mut self, units: &[u16]) -> u16 {
        let mut b = Vec::with_capacity(mutf8_utf16_len(units));
        encode_mutf8_utf16(units, &mut b);
        let b = self.plain(Cow::Owned(b)).into_owned();
        self.utf8_vec(b)
    }

    #[inline]
    pub fn name_and_type(&mut self, name: &str, descriptor: &str) -> u16 {
        let (n, d) = (self.plain(mutf8(name)), mutf8(descriptor));
        if let Some(i) = self.find_nat(&n, &d) {
            return i;
        }
        let index = self.reserve();
        self.fill_nat(index, &n, &d)
    }

    #[inline]
    pub fn field_ref(&mut self, owner: &str, name: &str, descriptor: &str) -> u16 {
        let name = self.plain(mutf8(name));
        self.member(
            PoolEntry::Fieldref,
            &mutf8(owner),
            &name,
            &mutf8(descriptor),
        )
    }

    #[inline]
    pub fn method_ref(&mut self, owner: &str, name: &str, descriptor: &str) -> u16 {
        let name = self.plain(mutf8(name));
        self.member(
            PoolEntry::Methodref,
            &mutf8(owner),
            &name,
            &mutf8(descriptor),
        )
    }

    #[inline]
    pub fn interface_method_ref(&mut self, owner: &str, name: &str, descriptor: &str) -> u16 {
        let name = self.plain(mutf8(name));
        self.member(
            PoolEntry::InterfaceMethodref,
            &mutf8(owner),
            &name,
            &mutf8(descriptor),
        )
    }

    #[inline]
    pub fn unique_interface_method_ref(
        &mut self,
        owner: &str,
        name: &str,
        descriptor: &str,
    ) -> u16 {
        let name = self.plain(mutf8(name));
        self.member_entry(
            PoolEntry::InterfaceMethodref,
            &mutf8(owner),
            &name,
            &mutf8(descriptor),
            true,
        )
    }

    #[inline]
    pub fn method_handle(&mut self, kind: u8, reference: u16) -> u16 {
        self.add(PoolEntry::MethodHandle(kind, reference))
    }

    #[inline]
    pub fn method_type(&mut self, descriptor: &str) -> u16 {
        self.named(&mutf8(descriptor), PoolEntry::MethodType)
    }

    #[inline]
    pub fn dynamic(&mut self, bootstrap_method: u16, name: &str, descriptor: &str) -> u16 {
        let name = self.plain(mutf8(name));
        self.with_nat(
            PoolEntry::Dynamic,
            bootstrap_method,
            &name,
            &mutf8(descriptor),
        )
    }

    #[inline]
    pub fn invoke_dynamic(&mut self, bootstrap_method: u16, name: &str, descriptor: &str) -> u16 {
        let name = self.plain(mutf8(name));
        self.with_nat(
            PoolEntry::InvokeDynamic,
            bootstrap_method,
            &name,
            &mutf8(descriptor),
        )
    }

    #[inline]
    pub fn module(&mut self, name: &str) -> u16 {
        self.named(&mutf8(name), PoolEntry::Module)
    }

    #[inline]
    pub fn package(&mut self, name: &str) -> u16 {
        self.named(&mutf8(name), PoolEntry::Package)
    }

    fn bootstrap_lookup(&self, method_handle: u16, arguments: &[u16]) -> (u64, Option<u32>) {
        let mut h = FxHasher(method_handle as u64);
        h.write_u64(arguments.len() as u64);
        for &a in arguments {
            h.write_u16(a);
        }
        let hash = h.finish();
        let mut current = self.bootstrap_heads.get(&hash).copied();
        while let Some(i) = current {
            let (handle, args) = &self.bootstrap[i as usize];
            if *handle == method_handle && args.as_slice() == arguments {
                return (hash, Some(i));
            }
            let next = self.bootstrap_next[i as usize];
            current = (next != u32::MAX).then_some(next);
        }
        (hash, None)
    }

    fn bootstrap_push(
        &mut self,
        method_handle: u16,
        arguments: Vec<u16>,
        hash: u64,
        linked: bool,
    ) -> u16 {
        let i = self.bootstrap.len() as u16;
        self.bootstrap.push((method_handle, arguments));
        if linked {
            let head = self.bootstrap_heads.get(&hash).copied().unwrap_or(u32::MAX);
            self.bootstrap_next.push(head);
            self.bootstrap_heads.insert(hash, i as u32);
        } else {
            self.bootstrap_next.push(u32::MAX);
        }
        i
    }

    pub fn bootstrap_method(&mut self, method_handle: u16, arguments: &[u16]) -> u16 {
        let (hash, found) = self.bootstrap_lookup(method_handle, arguments);
        if let Some(i) = found {
            return i as u16;
        }
        if self.bootstrap.len() >= 0xFFFF {
            self.overflow = true;
            return 0;
        }
        self.bootstrap_push(method_handle, arguments.to_vec(), hash, true)
    }

    pub fn push_bootstrap(&mut self, method_handle: u16, arguments: Vec<u16>) -> u16 {
        if self.bootstrap.len() >= 0xFFFF {
            self.overflow = true;
            return 0;
        }
        let (hash, found) = self.bootstrap_lookup(method_handle, &arguments);
        self.bootstrap_push(method_handle, arguments, hash, found.is_none())
    }

    pub fn bootstrap_methods(&self) -> &[(u16, Vec<u16>)] {
        &self.bootstrap
    }

    #[inline]
    pub fn utf8_at(&self, index: u16) -> Option<&[u8]> {
        match self.get(index)? {
            PoolEntry::Utf8(b) => Some(b),
            _ => None,
        }
    }

    #[inline]
    pub fn class_name_at(&self, index: u16) -> Option<&[u8]> {
        match self.get(index)? {
            PoolEntry::Class(n) => self.utf8_at(*n),
            _ => None,
        }
    }

    #[inline]
    pub fn name_and_type_at(&self, index: u16) -> Option<(&[u8], &[u8])> {
        match self.get(index)? {
            PoolEntry::NameAndType(n, d) => Some((self.utf8_at(*n)?, self.utf8_at(*d)?)),
            _ => None,
        }
    }

    #[inline]
    pub(crate) fn member_slots(&mut self, index: u16) -> Option<(u16, u8)> {
        if (index as usize) >= self.entries.len() {
            return None;
        }
        if let Some(cell) = self.member_slots.get(index as usize)
            && let Some(slots) = *cell
        {
            return Some(slots);
        }
        self.member_slots_slow(index)
    }

    fn member_slots_slow(&mut self, index: u16) -> Option<(u16, u8)> {
        let i = index as usize;
        let (_, _, descriptor) = self.member_at(index)?;
        let desc_index = match self.get(index) {
            Some(
                PoolEntry::Fieldref(_, nt)
                | PoolEntry::Methodref(_, nt)
                | PoolEntry::InterfaceMethodref(_, nt)
                | PoolEntry::Dynamic(_, nt)
                | PoolEntry::InvokeDynamic(_, nt),
            ) => match self.get(*nt) {
                Some(PoolEntry::NameAndType(_, d)) => Some(*d),
                _ => None,
            },
            _ => None,
        };
        let cached = desc_index.and_then(|d| self.desc_slots.get(d as usize).copied().flatten());
        let slots = match cached {
            Some(slots) => slots,
            None => {
                let slots = descriptor_slots(descriptor)?;
                if let Some(d) = desc_index {
                    let d = d as usize;
                    if self.desc_slots.len() <= d {
                        self.desc_slots.resize(d + 1, None);
                    }
                    self.desc_slots[d] = Some(slots);
                }
                slots
            }
        };
        if self.member_slots.len() <= i {
            self.member_slots.resize(i + 1, None);
        }
        self.member_slots[i] = Some(slots);
        Some(slots)
    }

    #[inline]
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

    pub(crate) fn encoded_len(&self) -> usize {
        self.entries
            .iter()
            .flatten()
            .map(PoolEntry::encoded_len)
            .sum()
    }

    pub fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.entries.len() as u16).to_be_bytes());
        for e in self.entries.iter().flatten() {
            crate::write::order::write_entry(out, e, |x| x);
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
