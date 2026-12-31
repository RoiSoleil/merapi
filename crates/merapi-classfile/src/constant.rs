use std::borrow::Cow;

use crate::cursor::{Cursor, be16, be32};
use crate::error::{Error, ErrorKind, Result};
use crate::mutf8::JavaStr;

pub mod tag {
    pub const UTF8: u8 = 1;
    pub const INTEGER: u8 = 3;
    pub const FLOAT: u8 = 4;
    pub const LONG: u8 = 5;
    pub const DOUBLE: u8 = 6;
    pub const CLASS: u8 = 7;
    pub const STRING: u8 = 8;
    pub const FIELDREF: u8 = 9;
    pub const METHODREF: u8 = 10;
    pub const INTERFACE_METHODREF: u8 = 11;
    pub const NAME_AND_TYPE: u8 = 12;
    pub const METHOD_HANDLE: u8 = 15;
    pub const METHOD_TYPE: u8 = 16;
    pub const DYNAMIC: u8 = 17;
    pub const INVOKE_DYNAMIC: u8 = 18;
    pub const MODULE: u8 = 19;
    pub const PACKAGE: u8 = 20;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Constant<'a> {
    Utf8(JavaStr<'a>),
    Integer(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    Class {
        name: u16,
    },
    String {
        string: u16,
    },
    Fieldref {
        class: u16,
        name_and_type: u16,
    },
    Methodref {
        class: u16,
        name_and_type: u16,
    },
    InterfaceMethodref {
        class: u16,
        name_and_type: u16,
    },
    NameAndType {
        name: u16,
        descriptor: u16,
    },
    MethodHandle {
        kind: u8,
        reference: u16,
    },
    MethodType {
        descriptor: u16,
    },
    Dynamic {
        bootstrap_method: u16,
        name_and_type: u16,
    },
    InvokeDynamic {
        bootstrap_method: u16,
        name_and_type: u16,
    },
    Module {
        name: u16,
    },
    Package {
        name: u16,
    },
}

impl Constant<'_> {
    pub fn tag(&self) -> u8 {
        match self {
            Constant::Utf8(_) => tag::UTF8,
            Constant::Integer(_) => tag::INTEGER,
            Constant::Float(_) => tag::FLOAT,
            Constant::Long(_) => tag::LONG,
            Constant::Double(_) => tag::DOUBLE,
            Constant::Class { .. } => tag::CLASS,
            Constant::String { .. } => tag::STRING,
            Constant::Fieldref { .. } => tag::FIELDREF,
            Constant::Methodref { .. } => tag::METHODREF,
            Constant::InterfaceMethodref { .. } => tag::INTERFACE_METHODREF,
            Constant::NameAndType { .. } => tag::NAME_AND_TYPE,
            Constant::MethodHandle { .. } => tag::METHOD_HANDLE,
            Constant::MethodType { .. } => tag::METHOD_TYPE,
            Constant::Dynamic { .. } => tag::DYNAMIC,
            Constant::InvokeDynamic { .. } => tag::INVOKE_DYNAMIC,
            Constant::Module { .. } => tag::MODULE,
            Constant::Package { .. } => tag::PACKAGE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemberRef<'a> {
    pub tag: u8,
    pub class: JavaStr<'a>,
    pub name: JavaStr<'a>,
    pub descriptor: JavaStr<'a>,
}

#[derive(Clone, Debug)]
pub struct ConstantPool<'a> {
    data: &'a [u8],
    offsets: Vec<u32>,
    end: usize,
    major_version: u16,
}

impl<'a> ConstantPool<'a> {
    pub(crate) fn parse(
        data: &'a [u8],
        c: &mut Cursor<'a>,
        major_version: u16,
    ) -> Result<ConstantPool<'a>> {
        let count = c.u2()? as usize;
        let mut offsets = vec![0u32; count.max(1)];
        let mut i = 1;
        while i < count {
            let at = c.offset();
            offsets[i] = at as u32;
            let t = c.u1()?;
            let len = match t {
                tag::UTF8 => c.u2()? as usize,
                tag::INTEGER | tag::FLOAT => 4,
                tag::LONG | tag::DOUBLE => 8,
                tag::CLASS | tag::STRING | tag::METHOD_TYPE | tag::MODULE | tag::PACKAGE => 2,
                tag::FIELDREF
                | tag::METHODREF
                | tag::INTERFACE_METHODREF
                | tag::NAME_AND_TYPE
                | tag::DYNAMIC
                | tag::INVOKE_DYNAMIC => 4,
                tag::METHOD_HANDLE => 3,
                _ => return Err(Error::new(ErrorKind::BadConstantTag(t), at)),
            };
            c.skip(len)?;
            if t == tag::LONG || t == tag::DOUBLE {
                if i + 1 >= count {
                    return Err(Error::new(ErrorKind::BadConstantIndex(i as u16), at));
                }
                i += 2;
            } else {
                i += 1;
            }
        }
        Ok(ConstantPool {
            data,
            offsets,
            end: c.offset(),
            major_version,
        })
    }

    pub fn major_version(&self) -> u16 {
        self.major_version
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.offsets.len() <= 1
    }

    pub fn end_offset(&self) -> usize {
        self.end
    }

    #[inline]
    fn offset(&self, index: u16) -> Result<usize> {
        match self.offsets.get(index as usize) {
            Some(&o) if o != 0 => Ok(o as usize),
            _ => Err(Error::new(ErrorKind::BadConstantIndex(index), 0)),
        }
    }

    #[inline]
    pub fn tag(&self, index: u16) -> Option<u8> {
        self.offset(index).ok().map(|o| self.data[o])
    }

    pub fn get(&self, index: u16) -> Result<Constant<'a>> {
        let o = self.offset(index)?;
        let d = self.data;
        let t = d[o];
        let p = o + 1;
        Ok(match t {
            tag::UTF8 => {
                let n = be16(d, p) as usize;
                Constant::Utf8(JavaStr::from_bytes(&d[p + 2..p + 2 + n]))
            }
            tag::INTEGER => Constant::Integer(be32(d, p) as i32),
            tag::FLOAT => Constant::Float(f32::from_bits(be32(d, p))),
            tag::LONG => Constant::Long(((be32(d, p) as u64) << 32 | be32(d, p + 4) as u64) as i64),
            tag::DOUBLE => Constant::Double(f64::from_bits(
                (be32(d, p) as u64) << 32 | be32(d, p + 4) as u64,
            )),
            tag::CLASS => Constant::Class { name: be16(d, p) },
            tag::STRING => Constant::String { string: be16(d, p) },
            tag::FIELDREF => Constant::Fieldref {
                class: be16(d, p),
                name_and_type: be16(d, p + 2),
            },
            tag::METHODREF => Constant::Methodref {
                class: be16(d, p),
                name_and_type: be16(d, p + 2),
            },
            tag::INTERFACE_METHODREF => Constant::InterfaceMethodref {
                class: be16(d, p),
                name_and_type: be16(d, p + 2),
            },
            tag::NAME_AND_TYPE => Constant::NameAndType {
                name: be16(d, p),
                descriptor: be16(d, p + 2),
            },
            tag::METHOD_HANDLE => Constant::MethodHandle {
                kind: d[p],
                reference: be16(d, p + 1),
            },
            tag::METHOD_TYPE => Constant::MethodType {
                descriptor: be16(d, p),
            },
            tag::DYNAMIC => Constant::Dynamic {
                bootstrap_method: be16(d, p),
                name_and_type: be16(d, p + 2),
            },
            tag::INVOKE_DYNAMIC => Constant::InvokeDynamic {
                bootstrap_method: be16(d, p),
                name_and_type: be16(d, p + 2),
            },
            tag::MODULE => Constant::Module { name: be16(d, p) },
            _ => Constant::Package { name: be16(d, p) },
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = (u16, Constant<'a>)> + '_ {
        (1..self.offsets.len()).filter_map(move |i| {
            let i = i as u16;
            self.get(i).ok().map(|c| (i, c))
        })
    }

    fn wrong(index: u16, expected: &'static str) -> Error {
        Error::new(ErrorKind::WrongConstantType { index, expected }, 0)
    }

    pub fn utf8_offset(&self, index: u16) -> Option<usize> {
        let at = self.offset(index).ok()?;
        (self.data.get(at) == Some(&tag::UTF8)).then_some(at + 3)
    }

    pub fn entry_data(&self, index: u16) -> Option<&'a [u8]> {
        let o = self.offset(index).ok()?;
        Some(&self.data[o + 1..])
    }

    pub fn entry_tag_offset(&self, index: u16) -> Option<usize> {
        self.offset(index).ok()
    }

    pub fn invalid_utf8_offset(&self) -> Option<usize> {
        for i in 1..self.offsets.len() {
            let at = self.offsets[i] as usize;
            if at == 0 || self.data[at] != tag::UTF8 {
                continue;
            }
            let len = be16(self.data, at + 1) as usize;
            let bytes = &self.data[at + 3..at + 3 + len];
            if let Some(relative) = JavaStr::from_bytes(bytes).invalid_utf8_offset() {
                return Some(at + 3 + relative);
            }
        }
        None
    }

    pub fn utf8(&self, index: u16) -> Result<JavaStr<'a>> {
        match self.get(index)? {
            Constant::Utf8(s) => Ok(s),
            _ => Err(Self::wrong(index, "Utf8")),
        }
    }

    pub fn str(&self, index: u16) -> Result<Cow<'a, str>> {
        self.utf8(index)?
            .to_str()
            .ok_or(Error::new(ErrorKind::BadUtf8, 0))
    }

    pub fn class_name(&self, index: u16) -> Result<JavaStr<'a>> {
        match self.get(index)? {
            Constant::Class { name } => self.utf8(name),
            _ => Err(Self::wrong(index, "Class")),
        }
    }

    pub fn optional_class_name(&self, index: u16) -> Result<Option<JavaStr<'a>>> {
        if index == 0 {
            Ok(None)
        } else {
            self.class_name(index).map(Some)
        }
    }

    pub fn name_and_type(&self, index: u16) -> Result<(JavaStr<'a>, JavaStr<'a>)> {
        match self.get(index)? {
            Constant::NameAndType { name, descriptor } => {
                Ok((self.utf8(name)?, self.utf8(descriptor)?))
            }
            _ => Err(Self::wrong(index, "NameAndType")),
        }
    }

    pub fn member_ref(&self, index: u16) -> Result<MemberRef<'a>> {
        let c = self.get(index)?;
        let (class, nat) = match c {
            Constant::Fieldref {
                class,
                name_and_type,
            }
            | Constant::Methodref {
                class,
                name_and_type,
            }
            | Constant::InterfaceMethodref {
                class,
                name_and_type,
            } => (class, name_and_type),
            _ => return Err(Self::wrong(index, "member reference")),
        };
        let (name, descriptor) = self.name_and_type(nat)?;
        Ok(MemberRef {
            tag: c.tag(),
            class: self.class_name(class)?,
            name,
            descriptor,
        })
    }

    pub fn module_name(&self, index: u16) -> Result<JavaStr<'a>> {
        match self.get(index)? {
            Constant::Module { name } => self.utf8(name),
            _ => Err(Self::wrong(index, "Module")),
        }
    }

    pub fn package_name(&self, index: u16) -> Result<JavaStr<'a>> {
        match self.get(index)? {
            Constant::Package { name } => self.utf8(name),
            _ => Err(Self::wrong(index, "Package")),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::class::ClassFile;
    use crate::error::ErrorKind;

    fn class_with_pool(count: u16, entries: &[u8]) -> Vec<u8> {
        let mut b = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 52];
        b.extend_from_slice(&count.to_be_bytes());
        b.extend_from_slice(entries);
        b.extend_from_slice(&[0; 14]);
        b
    }

    #[test]
    fn wide_constant_in_the_last_slot_is_rejected() {
        let long = [5, 0, 0, 0, 0, 0, 0, 0, 1];
        let err = ClassFile::parse(&class_with_pool(2, &long)).unwrap_err();
        assert_eq!(err.kind, ErrorKind::BadConstantIndex(1));
        let double = [6, 0, 0, 0, 0, 0, 0, 0, 1];
        let err = ClassFile::parse(&class_with_pool(2, &double)).unwrap_err();
        assert_eq!(err.kind, ErrorKind::BadConstantIndex(1));
        let bytes = class_with_pool(3, &long);
        let cf = ClassFile::parse(&bytes).unwrap();
        assert_eq!(cf.constant_pool.get(1).unwrap(), super::Constant::Long(1));
    }
}
