use crate::cursor::{Cursor, Table};
use crate::error::{Error, ErrorKind, Result};
use crate::opcode::{Opcode, OperandFormat};

#[derive(Clone, Copy, Debug)]
pub struct TableSwitch<'a> {
    pub default: i32,
    pub low: i32,
    pub high: i32,
    pub offsets: Table<'a, i32>,
}

#[derive(Clone, Copy, Debug)]
pub struct LookupSwitch<'a> {
    pub default: i32,
    pub pairs: Table<'a, (i32, i32)>,
}

#[derive(Clone, Copy, Debug)]
pub enum Instruction<'a> {
    Simple(Opcode),
    Local {
        opcode: Opcode,
        index: u16,
        wide: bool,
    },
    Iinc {
        index: u16,
        delta: i16,
        wide: bool,
    },
    Bipush(i8),
    Sipush(i16),
    Constant {
        opcode: Opcode,
        index: u16,
    },
    InvokeInterface {
        index: u16,
        count: u8,
    },
    InvokeDynamic {
        index: u16,
    },
    MultiANewArray {
        index: u16,
        dimensions: u8,
    },
    NewArray(u8),
    Branch {
        opcode: Opcode,
        offset: i32,
    },
    TableSwitch(TableSwitch<'a>),
    LookupSwitch(LookupSwitch<'a>),
}

impl Instruction<'_> {
    pub fn opcode(&self) -> Opcode {
        match self {
            Instruction::Simple(op) => *op,
            Instruction::Local { opcode, .. }
            | Instruction::Constant { opcode, .. }
            | Instruction::Branch { opcode, .. } => *opcode,
            Instruction::Iinc { .. } => Opcode::Iinc,
            Instruction::Bipush(_) => Opcode::Bipush,
            Instruction::Sipush(_) => Opcode::Sipush,
            Instruction::InvokeInterface { .. } => Opcode::Invokeinterface,
            Instruction::InvokeDynamic { .. } => Opcode::Invokedynamic,
            Instruction::MultiANewArray { .. } => Opcode::Multianewarray,
            Instruction::NewArray(_) => Opcode::Newarray,
            Instruction::TableSwitch(_) => Opcode::Tableswitch,
            Instruction::LookupSwitch(_) => Opcode::Lookupswitch,
        }
    }

    pub fn targets(&self, at: u32) -> Vec<i64> {
        let base = at as i64;
        match self {
            Instruction::Branch { offset, .. } => vec![base + *offset as i64],
            Instruction::TableSwitch(t) => std::iter::once(t.default)
                .chain(t.offsets.iter())
                .map(|o| base + o as i64)
                .collect(),
            Instruction::LookupSwitch(l) => std::iter::once(l.default)
                .chain(l.pairs.iter().map(|p| p.1))
                .map(|o| base + o as i64)
                .collect(),
            _ => Vec::new(),
        }
    }
}

pub const NONZERO_PADDING_BYTES_IN_SWITCH_MAJOR_VERSION: u16 = 51;

#[derive(Clone)]
pub struct Instructions<'a> {
    cursor: Cursor<'a>,
    failed: bool,
    zero_padding: bool,
}

impl<'a> Instructions<'a> {
    pub fn new(code: &'a [u8], base: usize, major_version: u16) -> Instructions<'a> {
        Instructions {
            cursor: Cursor::new(code, base),
            failed: false,
            zero_padding: major_version >= NONZERO_PADDING_BYTES_IN_SWITCH_MAJOR_VERSION,
        }
    }

    fn decode(&mut self) -> Result<(u32, Instruction<'a>)> {
        let zero_padding = self.zero_padding;
        let c = &mut self.cursor;
        let at = c.pos() as u32;
        let start = c.offset();
        let b = c.u1()?;
        let op = Opcode::from_u8(b).ok_or(Error::new(ErrorKind::BadOpcode(b), start))?;
        let bad = || Error::new(ErrorKind::BadInstruction, start);
        let insn = match op.format() {
            OperandFormat::None => Instruction::Simple(op),
            OperandFormat::Local => Instruction::Local {
                opcode: op,
                index: c.u1()? as u16,
                wide: false,
            },
            OperandFormat::Iinc => Instruction::Iinc {
                index: c.u1()? as u16,
                delta: c.i1()? as i16,
                wide: false,
            },
            OperandFormat::Byte => Instruction::Bipush(c.i1()?),
            OperandFormat::Short => Instruction::Sipush(c.i2()?),
            OperandFormat::ConstantU1 => Instruction::Constant {
                opcode: op,
                index: c.u1()? as u16,
            },
            OperandFormat::ConstantU2 => Instruction::Constant {
                opcode: op,
                index: c.u2()?,
            },
            OperandFormat::Branch2 => Instruction::Branch {
                opcode: op,
                offset: c.i2()? as i32,
            },
            OperandFormat::Branch4 => Instruction::Branch {
                opcode: op,
                offset: c.i4()?,
            },
            OperandFormat::InvokeInterface => {
                let index = c.u2()?;
                let count = c.u1()?;
                if c.u1()? != 0 {
                    return Err(bad());
                }
                Instruction::InvokeInterface { index, count }
            }
            OperandFormat::InvokeDynamic => {
                let index = c.u2()?;
                if c.u2()? != 0 {
                    return Err(bad());
                }
                Instruction::InvokeDynamic { index }
            }
            OperandFormat::MultiANewArray => Instruction::MultiANewArray {
                index: c.u2()?,
                dimensions: c.u1()?,
            },
            OperandFormat::NewArray => Instruction::NewArray(c.u1()?),
            OperandFormat::TableSwitch => {
                let pad = (4 - (at as usize + 1) % 4) % 4;
                if c.bytes(pad)?.iter().any(|&b| b != 0) && zero_padding {
                    return Err(bad());
                }
                let default = c.i4()?;
                let low = c.i4()?;
                let high = c.i4()?;
                if high < low {
                    return Err(bad());
                }
                let n = (high as i64 - low as i64 + 1) as usize;
                if n > c.remaining() / 4 {
                    return Err(c.error(ErrorKind::UnexpectedEof));
                }
                Instruction::TableSwitch(TableSwitch {
                    default,
                    low,
                    high,
                    offsets: c.table(n)?,
                })
            }
            OperandFormat::LookupSwitch => {
                let pad = (4 - (at as usize + 1) % 4) % 4;
                if c.bytes(pad)?.iter().any(|&b| b != 0) && zero_padding {
                    return Err(bad());
                }
                let default = c.i4()?;
                let n = c.i4()?;
                if n < 0 || n as usize > c.remaining() / 8 {
                    return Err(bad());
                }
                let pairs: Table<'a, (i32, i32)> = c.table(n as usize)?;
                let mut last = None;
                for (k, _) in pairs.iter() {
                    if last.is_some_and(|l| k <= l) {
                        return Err(bad());
                    }
                    last = Some(k);
                }
                Instruction::LookupSwitch(LookupSwitch { default, pairs })
            }
            OperandFormat::Wide => {
                let b2 = c.u1()?;
                let op2 = Opcode::from_u8(b2).ok_or_else(bad)?;
                match op2.format() {
                    OperandFormat::Local => Instruction::Local {
                        opcode: op2,
                        index: c.u2()?,
                        wide: true,
                    },
                    OperandFormat::Iinc => Instruction::Iinc {
                        index: c.u2()?,
                        delta: c.i2()?,
                        wide: true,
                    },
                    _ => return Err(bad()),
                }
            }
        };
        Ok((at, insn))
    }
}

impl<'a> Iterator for Instructions<'a> {
    type Item = Result<(u32, Instruction<'a>)>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.cursor.is_empty() {
            return None;
        }
        let r = self.decode();
        if r.is_err() {
            self.failed = true;
        }
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn switch_with_padding(pad: u8) -> Vec<u8> {
        let mut code = vec![0xaa, pad, 0, 0];
        for v in [5i32, 0, 0, 5] {
            code.extend_from_slice(&v.to_be_bytes());
        }
        code.push(0xb1);
        code
    }

    #[test]
    fn nonzero_switch_padding_is_only_accepted_before_version_51() {
        let code = switch_with_padding(7);
        let old: Vec<_> = Instructions::new(&code, 0, 50).collect();
        assert!(old.iter().all(|r| r.is_ok()));
        assert_eq!(old.len(), 2);
        let new: Vec<_> = Instructions::new(&code, 0, 51).collect();
        assert!(new[0].is_err());
        let clean = switch_with_padding(0);
        assert!(Instructions::new(&clean, 0, 69).all(|r| r.is_ok()));
    }
}
