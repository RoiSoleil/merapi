use crate::cursor::{Cursor, Decode, Seq};
use crate::error::{ErrorKind, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VerificationType {
    Top,
    Integer,
    Float,
    Double,
    Long,
    Null,
    UninitializedThis,
    Object(u16),
    Uninitialized(u16),
}

impl VerificationType {
    pub fn is_category2(&self) -> bool {
        matches!(self, VerificationType::Long | VerificationType::Double)
    }
}

impl<'a> Decode<'a> for VerificationType {
    fn decode(c: &mut Cursor<'a>) -> Result<VerificationType> {
        let t = c.u1()?;
        Ok(match t {
            0 => VerificationType::Top,
            1 => VerificationType::Integer,
            2 => VerificationType::Float,
            3 => VerificationType::Double,
            4 => VerificationType::Long,
            5 => VerificationType::Null,
            6 => VerificationType::UninitializedThis,
            7 => VerificationType::Object(c.u2()?),
            8 => VerificationType::Uninitialized(c.u2()?),
            _ => return Err(c.error(ErrorKind::BadVerificationType(t))),
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum StackMapFrame<'a> {
    Same {
        offset_delta: u16,
    },
    SameExtended {
        offset_delta: u16,
    },
    SameLocals1StackItem {
        offset_delta: u16,
        stack: VerificationType,
    },
    SameLocals1StackItemExtended {
        offset_delta: u16,
        stack: VerificationType,
    },
    Chop {
        offset_delta: u16,
        k: u8,
    },
    Append {
        offset_delta: u16,
        locals: Seq<'a, VerificationType>,
    },
    Full {
        offset_delta: u16,
        locals: Seq<'a, VerificationType>,
        stack: Seq<'a, VerificationType>,
    },
}

impl StackMapFrame<'_> {
    pub fn offset_delta(&self) -> u16 {
        match self {
            StackMapFrame::Same { offset_delta }
            | StackMapFrame::SameExtended { offset_delta }
            | StackMapFrame::SameLocals1StackItem { offset_delta, .. }
            | StackMapFrame::SameLocals1StackItemExtended { offset_delta, .. }
            | StackMapFrame::Chop { offset_delta, .. }
            | StackMapFrame::Append { offset_delta, .. }
            | StackMapFrame::Full { offset_delta, .. } => *offset_delta,
        }
    }
}

impl<'a> Decode<'a> for StackMapFrame<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<StackMapFrame<'a>> {
        let t = c.u1()?;
        Ok(match t {
            0..=63 => StackMapFrame::Same {
                offset_delta: t as u16,
            },
            64..=127 => StackMapFrame::SameLocals1StackItem {
                offset_delta: (t - 64) as u16,
                stack: VerificationType::decode(c)?,
            },
            247 => StackMapFrame::SameLocals1StackItemExtended {
                offset_delta: c.u2()?,
                stack: VerificationType::decode(c)?,
            },
            248..=250 => StackMapFrame::Chop {
                offset_delta: c.u2()?,
                k: 251 - t,
            },
            251 => StackMapFrame::SameExtended {
                offset_delta: c.u2()?,
            },
            252..=254 => {
                let offset_delta = c.u2()?;
                StackMapFrame::Append {
                    offset_delta,
                    locals: c.seq((t - 251) as usize)?,
                }
            }
            255 => {
                let offset_delta = c.u2()?;
                let locals = c.seq_u2()?;
                let stack = c.seq_u2()?;
                StackMapFrame::Full {
                    offset_delta,
                    locals,
                    stack,
                }
            }
            _ => return Err(c.error(ErrorKind::BadFrameType(t))),
        })
    }
}
