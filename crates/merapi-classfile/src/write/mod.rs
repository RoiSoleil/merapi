mod class;
mod code;
mod convert;
mod model;
mod order;
mod pool;

use std::fmt;

pub use class::{ClassBuilder, FieldBuilder, JavacOrderWriter, MethodBuilder};
pub use code::{
    CodeAttr, CodeBuilder, Frame, FrameSpec, Handler, Insn, Label, LocalKind, LocalVar, VType,
};
pub use convert::{Mode, from_class};
pub use model::{
    Annotation, Attr, ElementValue, LocalVarTarget, ModuleAttr, ModuleExport, RecordComponent,
    TargetInfo, TypeAnnotation,
};
pub use order::ClassReference;
pub use pool::{ConstantPoolBuilder, PLAIN_TEXT, PoolEntry};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteError {
    PoolOverflow,
    ConstantTooLong,
    UnboundLabel(u32),
    CodeTooLarge,
    StackUnderflow,
    BadDescriptor,
    BadConstant(u16),
    BadInstruction,
    BadFrame,
    BadRange,
    DuplicateFrame(u32),
    CannotInsertFrame(u32),
    TooMany(&'static str),
    MisplacedAttribute(&'static str),
    Internal(&'static str),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::PoolOverflow => f.write_str("constant pool overflow"),
            WriteError::ConstantTooLong => {
                f.write_str("constant string too long (more than 65535 modified UTF-8 bytes)")
            }
            WriteError::UnboundLabel(l) => write!(f, "label {l} is not bound"),
            WriteError::CodeTooLarge => f.write_str("code too large"),
            WriteError::StackUnderflow => f.write_str("operand stack underflow"),
            WriteError::BadDescriptor => f.write_str("malformed method descriptor"),
            WriteError::BadConstant(i) => write!(f, "bad constant pool reference {i}"),
            WriteError::BadInstruction => f.write_str("malformed instruction"),
            WriteError::BadFrame => f.write_str("malformed stack map frame"),
            WriteError::BadRange => f.write_str("bad code range"),
            WriteError::Internal(what) => write!(f, "internal compiler error: {what}"),
            WriteError::DuplicateFrame(p) => write!(f, "two stack map frames at {p}"),
            WriteError::CannotInsertFrame(p) => {
                write!(
                    f,
                    "cannot compute the stack map frame for the branch at {p}"
                )
            }
            WriteError::TooMany(what) => write!(f, "too many {what}"),
            WriteError::MisplacedAttribute(a) => write!(f, "misplaced {a} attribute"),
        }
    }
}

impl std::error::Error for WriteError {}
