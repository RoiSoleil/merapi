use std::ops::{Deref, DerefMut};

use crate::write::model::Put;
use crate::write::pool::{ConstantPoolBuilder, PoolEntry};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefKind {
    Plain,
    Descriptor,
    Marker,
}

pub(crate) struct Rec {
    buf: Vec<u8>,
    order: Option<JavacOrder>,
}

impl Rec {
    #[inline]
    pub(crate) fn new(capacity: usize, order: Option<JavacOrder>) -> Rec {
        Rec {
            buf: Vec::with_capacity(capacity),
            order,
        }
    }

    #[inline]
    pub(crate) fn cp(&mut self, pool: &ConstantPoolBuilder, index: u16, kind: RefKind) {
        let index = match &mut self.order {
            Some(order) => order.put(pool, index, kind),
            None => index,
        };
        self.buf.u2(index);
    }

    #[inline]
    pub(crate) fn touch(&mut self, pool: &ConstantPoolBuilder, index: u16, kind: RefKind) {
        if let Some(order) = &mut self.order {
            order.put(pool, index, kind);
        }
    }

    #[inline]
    pub(crate) fn order(&self) -> Option<&JavacOrder> {
        self.order.as_ref()
    }

    #[inline]
    pub(crate) fn into_parts(self) -> (Vec<u8>, Option<JavacOrder>) {
        (self.buf, self.order)
    }
}

impl Deref for Rec {
    type Target = Vec<u8>;

    fn deref(&self) -> &Vec<u8> {
        &self.buf
    }
}

impl DerefMut for Rec {
    fn deref_mut(&mut self) -> &mut Vec<u8> {
        &mut self.buf
    }
}

impl Put for Rec {
    #[inline]
    fn u1(&mut self, v: u8) {
        self.buf.u1(v);
    }

    #[inline]
    fn u2(&mut self, v: u16) {
        self.buf.u2(v);
    }

    #[inline]
    fn u4(&mut self, v: u32) {
        self.buf.u4(v);
    }

    #[inline]
    fn len_u2(&mut self, n: usize, what: &'static str) -> Result<(), crate::write::WriteError> {
        self.buf.len_u2(n, what)
    }

    #[inline]
    fn len_u1(&mut self, n: usize, what: &'static str) -> Result<(), crate::write::WriteError> {
        self.buf.len_u1(n, what)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassReference {
    Name(u16),
    Descriptor(u16),
    MemberTypes,
}

pub(crate) struct JavacOrder {
    generated: u16,
    map: Vec<u16>,
    order: Vec<u16>,
    next: u32,
    queue: Vec<u16>,
    encoded: usize,
    pub(crate) references: Vec<ClassReference>,
}

impl JavacOrder {
    pub(crate) fn new(pool: &ConstantPoolBuilder, generated: u16) -> JavacOrder {
        let generated = generated.max(1);
        let mut references = Vec::with_capacity(pool.len());
        let mut encoded = 0;
        for i in 1..generated {
            if let Some(e) = pool.get(i) {
                encoded += e.encoded_len();
                match e {
                    PoolEntry::Class(n) => references.push(ClassReference::Name(*n)),
                    PoolEntry::NameAndType(_, d) | PoolEntry::MethodType(d) => {
                        references.push(ClassReference::Descriptor(*d))
                    }
                    _ => {}
                }
            }
        }
        JavacOrder {
            generated,
            map: vec![0; pool.len()],
            order: Vec::with_capacity(pool.len().saturating_sub(generated as usize) + 16),
            next: generated as u32,
            queue: Vec::with_capacity(16),
            encoded,
            references,
        }
    }

    fn known(&self, old: u16) -> Option<u16> {
        if old < self.generated {
            return Some(old);
        }
        match self.map.get(old as usize) {
            Some(&n) if n != 0 => Some(n),
            _ => None,
        }
    }

    fn assign(&mut self, pool: &ConstantPoolBuilder, old: u16) {
        if self.map.len() <= old as usize {
            self.map.resize(pool.len().max(old as usize + 1), 0);
        }
        let wide = match pool.get(old) {
            Some(e) => {
                self.encoded += e.encoded_len();
                e.is_wide()
            }
            None => false,
        };
        self.map[old as usize] = self.next.min(0xFFFF) as u16;
        self.next += if wide { 2 } else { 1 };
        self.order.push(old);
        self.queue.push(old);
    }

    fn child(&mut self, pool: &ConstantPoolBuilder, old: u16) {
        if old != 0 && self.known(old).is_none() {
            self.assign(pool, old);
        }
    }

    #[inline]
    fn put(&mut self, pool: &ConstantPoolBuilder, old: u16, kind: RefKind) -> u16 {
        match kind {
            RefKind::Marker => {
                self.references.push(ClassReference::MemberTypes);
                return old;
            }
            RefKind::Descriptor => self.references.push(ClassReference::Descriptor(old)),
            RefKind::Plain => {}
        }
        if old < self.generated {
            return old;
        }
        match self.map.get(old as usize) {
            Some(&n) if n != 0 => n,
            _ => self.touch(pool, old),
        }
    }

    fn touch(&mut self, pool: &ConstantPoolBuilder, old: u16) -> u16 {
        self.assign(pool, old);
        let new = self.map[old as usize];
        let mut pos = 0;
        while pos < self.queue.len() {
            let o = self.queue[pos];
            pos += 1;
            match pool.get(o) {
                Some(PoolEntry::Class(n)) => {
                    let n = *n;
                    self.child(pool, n);
                    self.references.push(ClassReference::Name(n));
                }
                Some(PoolEntry::String(n))
                | Some(PoolEntry::Module(n))
                | Some(PoolEntry::Package(n)) => {
                    let n = *n;
                    self.child(pool, n);
                }
                Some(PoolEntry::MethodType(d)) => {
                    let d = *d;
                    self.references.push(ClassReference::Descriptor(d));
                    self.child(pool, d);
                }
                Some(PoolEntry::NameAndType(n, d)) => {
                    let (n, d) = (*n, *d);
                    self.child(pool, n);
                    self.references.push(ClassReference::Descriptor(d));
                    self.child(pool, d);
                }
                Some(PoolEntry::Fieldref(c, nt))
                | Some(PoolEntry::Methodref(c, nt))
                | Some(PoolEntry::InterfaceMethodref(c, nt)) => {
                    let (c, nt) = (*c, *nt);
                    self.child(pool, c);
                    self.child(pool, nt);
                }
                Some(PoolEntry::MethodHandle(_, r)) => {
                    let r = *r;
                    self.child(pool, r);
                }
                Some(PoolEntry::Dynamic(_, nt)) | Some(PoolEntry::InvokeDynamic(_, nt)) => {
                    let nt = *nt;
                    self.child(pool, nt);
                }
                _ => {}
            }
        }
        self.queue.clear();
        new
    }

    pub(crate) fn overflowed(&self) -> bool {
        self.next > 0xFFFF
    }

    pub(crate) fn encoded_pool_len(&self) -> usize {
        self.encoded
    }

    pub(crate) fn write_pool(&self, pool: &ConstantPoolBuilder, out: &mut Vec<u8>) {
        out.u2(self.next as u16);
        for i in 1..self.generated {
            if let Some(e) = pool.get(i) {
                write_entry(out, e, |x| x);
            }
        }
        let map = |x: u16| self.known(x).unwrap_or(0);
        for &old in &self.order {
            if let Some(e) = pool.get(old) {
                write_entry(out, e, map);
            }
        }
    }
}

#[inline]
pub(crate) fn write_entry(out: &mut Vec<u8>, e: &PoolEntry, map: impl Fn(u16) -> u16) {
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
        | PoolEntry::Package(a) => out.extend_from_slice(&map(*a).to_be_bytes()),
        PoolEntry::Fieldref(a, b)
        | PoolEntry::Methodref(a, b)
        | PoolEntry::InterfaceMethodref(a, b)
        | PoolEntry::NameAndType(a, b) => {
            out.extend_from_slice(&map(*a).to_be_bytes());
            out.extend_from_slice(&map(*b).to_be_bytes());
        }
        PoolEntry::Dynamic(a, b) | PoolEntry::InvokeDynamic(a, b) => {
            out.extend_from_slice(&a.to_be_bytes());
            out.extend_from_slice(&map(*b).to_be_bytes());
        }
        PoolEntry::MethodHandle(k, r) => {
            out.push(*k);
            out.extend_from_slice(&map(*r).to_be_bytes());
        }
    }
}
