use crate::attribute::{Attribute, Code};
use crate::constant::ConstantPool;
use crate::cursor::{Cursor, Table, be16, be32};
use crate::error::{Error, ErrorKind, Result};
use crate::mutf8::JavaStr;

#[derive(Clone, Debug)]
pub struct ClassFile<'a> {
    data: &'a [u8],
    pub minor_version: u16,
    pub major_version: u16,
    pub constant_pool: ConstantPool<'a>,
    pub access_flags: u16,
    pub this_class: u16,
    pub super_class: u16,
    pub interfaces: Table<'a, u16>,
    pub fields: Members<'a>,
    pub methods: Members<'a>,
    pub attributes: Attributes<'a>,
}

impl<'a> ClassFile<'a> {
    pub fn parse(data: &'a [u8]) -> Result<ClassFile<'a>> {
        let mut c = Cursor::new(data, 0);
        if c.u4()? != 0xCAFE_BABE {
            return Err(Error::new(ErrorKind::BadMagic, 0));
        }
        let minor_version = c.u2()?;
        let major_version = c.u2()?;
        let constant_pool = ConstantPool::parse(data, &mut c, major_version)?;
        let access_flags = c.u2()?;
        let this_class = c.u2()?;
        let super_class = c.u2()?;
        let interfaces = c.table_u2()?;
        let fields = Members::parse(data, &mut c)?;
        let methods = Members::parse(data, &mut c)?;
        let attributes = Attributes::parse(&mut c)?;
        c.finish()?;
        Ok(ClassFile {
            data,
            minor_version,
            major_version,
            constant_pool,
            access_flags,
            this_class,
            super_class,
            interfaces,
            fields,
            methods,
            attributes,
        })
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.data
    }

    pub fn name(&self) -> Result<JavaStr<'a>> {
        self.constant_pool.class_name(self.this_class)
    }

    pub fn super_name(&self) -> Result<Option<JavaStr<'a>>> {
        self.constant_pool.optional_class_name(self.super_class)
    }

    pub fn interface_names(&self) -> impl Iterator<Item = Result<JavaStr<'a>>> + '_ {
        self.interfaces
            .iter()
            .map(|i| self.constant_pool.class_name(i))
    }

    pub fn attribute(&self, name: &str) -> Option<RawAttribute<'a>> {
        self.attributes.find(&self.constant_pool, name)
    }
}

#[derive(Clone, Debug)]
pub struct Members<'a> {
    data: &'a [u8],
    offsets: Vec<u32>,
}

impl<'a> Members<'a> {
    fn parse(data: &'a [u8], c: &mut Cursor<'a>) -> Result<Members<'a>> {
        let count = c.u2()? as usize;
        let mut offsets = Vec::with_capacity(count);
        for _ in 0..count {
            offsets.push(c.offset() as u32);
            c.skip(6)?;
            Attributes::parse(c)?;
        }
        Ok(Members { data, offsets })
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }

    pub fn get(&self, i: usize) -> Option<Member<'a>> {
        let o = *self.offsets.get(i)? as usize;
        let d = self.data;
        let count = be16(d, o + 6);
        Some(Member {
            offset: o,
            access_flags: be16(d, o),
            name_index: be16(d, o + 2),
            descriptor_index: be16(d, o + 4),
            attributes: Attributes {
                data: &d[o + 8..],
                count,
                base: o + 8,
            },
        })
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = Member<'a>> + '_ {
        (0..self.offsets.len()).map(move |i| self.get(i).unwrap_or_else(|| unreachable!()))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Member<'a> {
    pub offset: usize,
    pub access_flags: u16,
    pub name_index: u16,
    pub descriptor_index: u16,
    pub attributes: Attributes<'a>,
}

impl<'a> Member<'a> {
    pub fn name(&self, cp: &ConstantPool<'a>) -> Result<JavaStr<'a>> {
        cp.utf8(self.name_index)
    }

    pub fn descriptor(&self, cp: &ConstantPool<'a>) -> Result<JavaStr<'a>> {
        cp.utf8(self.descriptor_index)
    }

    pub fn attribute(&self, cp: &ConstantPool<'a>, name: &str) -> Option<RawAttribute<'a>> {
        self.attributes.find(cp, name)
    }

    pub fn code(&self, cp: &ConstantPool<'a>) -> Result<Option<Code<'a>>> {
        match self.attribute(cp, "Code") {
            Some(a) => match a.decode(cp)? {
                Attribute::Code(code) => Ok(Some(code)),
                _ => Ok(None),
            },
            None => Ok(None),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Attributes<'a> {
    data: &'a [u8],
    count: u16,
    base: usize,
}

impl<'a> Attributes<'a> {
    pub(crate) fn parse(c: &mut Cursor<'a>) -> Result<Attributes<'a>> {
        let count = c.u2()?;
        let base = c.offset();
        let start = c.rest();
        let before = c.remaining();
        for _ in 0..count {
            c.skip(2)?;
            let len = c.u4()? as usize;
            c.skip(len)?;
        }
        let used = before - c.remaining();
        Ok(Attributes {
            data: &start[..used],
            count,
            base,
        })
    }

    pub fn empty() -> Attributes<'a> {
        Attributes {
            data: &[],
            count: 0,
            base: 0,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn iter(&self) -> AttributeIter<'a> {
        AttributeIter {
            data: self.data,
            pos: 0,
            left: self.count,
            base: self.base,
        }
    }

    pub fn find(&self, cp: &ConstantPool<'a>, name: &str) -> Option<RawAttribute<'a>> {
        self.iter().find(|a| {
            cp.utf8(a.name_index)
                .map(|n| n.as_bytes() == name.as_bytes())
                .unwrap_or(false)
        })
    }
}

impl<'a> IntoIterator for Attributes<'a> {
    type Item = RawAttribute<'a>;
    type IntoIter = AttributeIter<'a>;
    fn into_iter(self) -> AttributeIter<'a> {
        self.iter()
    }
}

pub struct AttributeIter<'a> {
    data: &'a [u8],
    pos: usize,
    left: u16,
    base: usize,
}

impl<'a> Iterator for AttributeIter<'a> {
    type Item = RawAttribute<'a>;

    fn next(&mut self) -> Option<RawAttribute<'a>> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        let d = self.data;
        let p = self.pos;
        let name_index = be16(d, p);
        let len = be32(d, p + 2) as usize;
        let start = p + 6;
        self.pos = start + len;
        Some(RawAttribute {
            name_index,
            data: &d[start..start + len],
            offset: self.base + start,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left as usize, Some(self.left as usize))
    }
}

impl ExactSizeIterator for AttributeIter<'_> {}

#[derive(Clone, Copy, Debug)]
pub struct RawAttribute<'a> {
    pub name_index: u16,
    pub data: &'a [u8],
    pub offset: usize,
}

impl<'a> RawAttribute<'a> {
    pub fn name(&self, cp: &ConstantPool<'a>) -> Result<JavaStr<'a>> {
        cp.utf8(self.name_index)
    }

    pub fn decode(&self, cp: &ConstantPool<'a>) -> Result<Attribute<'a>> {
        Attribute::decode(self, cp)
    }

    pub fn decode_named(&self, cp: &ConstantPool<'a>, name: &[u8]) -> Result<Attribute<'a>> {
        Attribute::decode_named(self, cp, name)
    }
}
