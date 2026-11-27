use crate::cursor::{Cursor, Decode, FixedEntry, Seq, Table, be16};
use crate::error::{ErrorKind, Result};

#[derive(Clone, Copy, Debug)]
pub struct Annotation<'a> {
    pub type_index: u16,
    pub elements: Seq<'a, ElementPair<'a>>,
}

impl<'a> Decode<'a> for Annotation<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<Annotation<'a>> {
        c.enter()?;
        let type_index = c.u2()?;
        let elements = c.seq_u2()?;
        c.leave();
        Ok(Annotation {
            type_index,
            elements,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ElementPair<'a> {
    pub name_index: u16,
    pub value: ElementValue<'a>,
}

impl<'a> Decode<'a> for ElementPair<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<ElementPair<'a>> {
        Ok(ElementPair {
            name_index: c.u2()?,
            value: ElementValue::decode(c)?,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ElementValue<'a> {
    Const { tag: u8, index: u16 },
    Enum { type_name: u16, const_name: u16 },
    Class(u16),
    Annotation(Annotation<'a>),
    Array(Seq<'a, ElementValue<'a>>),
}

impl<'a> Decode<'a> for ElementValue<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<ElementValue<'a>> {
        let tag = c.u1()?;
        Ok(match tag {
            b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' | b's' => ElementValue::Const {
                tag,
                index: c.u2()?,
            },
            b'e' => ElementValue::Enum {
                type_name: c.u2()?,
                const_name: c.u2()?,
            },
            b'c' => ElementValue::Class(c.u2()?),
            b'@' => ElementValue::Annotation(Annotation::decode(c)?),
            b'[' => {
                c.enter()?;
                let values = c.seq_u2()?;
                c.leave();
                ElementValue::Array(values)
            }
            _ => return Err(c.error(ErrorKind::BadElementTag(tag))),
        })
    }
}

pub type Annotations<'a> = Seq<'a, Annotation<'a>>;

pub type ParameterAnnotations<'a> = Seq<'a, Annotations<'a>>;

impl<'a> Decode<'a> for Annotations<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<Annotations<'a>> {
        c.seq_u2()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalVarTargetEntry {
    pub start_pc: u16,
    pub length: u16,
    pub index: u16,
}

impl FixedEntry for LocalVarTargetEntry {
    const SIZE: usize = 6;
    fn read(b: &[u8]) -> Self {
        LocalVarTargetEntry {
            start_pc: be16(b, 0),
            length: be16(b, 2),
            index: be16(b, 4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypePathEntry {
    pub kind: u8,
    pub argument_index: u8,
}

impl FixedEntry for TypePathEntry {
    const SIZE: usize = 2;
    fn read(b: &[u8]) -> Self {
        TypePathEntry {
            kind: b[0],
            argument_index: b[1],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum TargetInfo<'a> {
    TypeParameter { index: u8 },
    Supertype { index: u16 },
    TypeParameterBound { type_parameter: u8, bound: u8 },
    Empty,
    FormalParameter { index: u8 },
    Throws { type_index: u16 },
    LocalVar(Table<'a, LocalVarTargetEntry>),
    Catch { exception_table_index: u16 },
    Offset(u16),
    TypeArgument { offset: u16, index: u8 },
}

#[derive(Clone, Copy, Debug)]
pub struct TypeAnnotation<'a> {
    pub target_type: u8,
    pub target_info: TargetInfo<'a>,
    pub target_path: Table<'a, TypePathEntry>,
    pub annotation: Annotation<'a>,
}

pub type TypeAnnotations<'a> = Seq<'a, TypeAnnotation<'a>>;

impl<'a> Decode<'a> for TypeAnnotation<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<TypeAnnotation<'a>> {
        let target_type = c.u1()?;
        let target_info = match target_type {
            0x00 | 0x01 => TargetInfo::TypeParameter { index: c.u1()? },
            0x10 => TargetInfo::Supertype { index: c.u2()? },
            0x11 | 0x12 => TargetInfo::TypeParameterBound {
                type_parameter: c.u1()?,
                bound: c.u1()?,
            },
            0x13..=0x15 => TargetInfo::Empty,
            0x16 => TargetInfo::FormalParameter { index: c.u1()? },
            0x17 => TargetInfo::Throws {
                type_index: c.u2()?,
            },
            0x40 | 0x41 => TargetInfo::LocalVar(c.table_u2()?),
            0x42 => TargetInfo::Catch {
                exception_table_index: c.u2()?,
            },
            0x43..=0x46 => TargetInfo::Offset(c.u2()?),
            0x47..=0x4B => TargetInfo::TypeArgument {
                offset: c.u2()?,
                index: c.u1()?,
            },
            _ => return Err(c.error(ErrorKind::BadTargetType(target_type))),
        };
        let n = c.u1()? as usize;
        let target_path = c.table(n)?;
        let annotation = Annotation::decode(c)?;
        Ok(TypeAnnotation {
            target_type,
            target_info,
            target_path,
            annotation,
        })
    }
}
