use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    UnexpectedEof,
    BadMagic,
    BadConstantTag(u8),
    BadConstantIndex(u16),
    WrongConstantType { index: u16, expected: &'static str },
    BadUtf8,
    BadAttributeLength,
    TrailingBytes,
    BadOpcode(u8),
    BadInstruction,
    BadDescriptor,
    BadSignature,
    BadFrameType(u8),
    BadVerificationType(u8),
    BadElementTag(u8),
    BadTargetType(u8),
    TooDeep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    pub kind: ErrorKind,
    pub offset: usize,
}

impl Error {
    pub fn new(kind: ErrorKind, offset: usize) -> Error {
        Error { kind, offset }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorKind::UnexpectedEof => f.write_str("unexpected end of data"),
            ErrorKind::BadMagic => f.write_str("bad magic number"),
            ErrorKind::BadConstantTag(t) => write!(f, "bad constant pool tag {t}"),
            ErrorKind::BadConstantIndex(i) => write!(f, "bad constant pool index {i}"),
            ErrorKind::WrongConstantType { index, expected } => {
                write!(f, "constant pool entry {index} is not a {expected}")
            }
            ErrorKind::BadUtf8 => f.write_str("malformed modified UTF-8"),
            ErrorKind::BadAttributeLength => f.write_str("bad attribute length"),
            ErrorKind::TrailingBytes => f.write_str("trailing bytes"),
            ErrorKind::BadOpcode(o) => write!(f, "bad opcode {o}"),
            ErrorKind::BadInstruction => f.write_str("malformed instruction"),
            ErrorKind::BadDescriptor => f.write_str("malformed descriptor"),
            ErrorKind::BadSignature => f.write_str("malformed signature"),
            ErrorKind::BadFrameType(t) => write!(f, "bad stack map frame type {t}"),
            ErrorKind::BadVerificationType(t) => write!(f, "bad verification type {t}"),
            ErrorKind::BadElementTag(t) => write!(f, "bad element value tag {t}"),
            ErrorKind::BadTargetType(t) => write!(f, "bad type annotation target {t}"),
            ErrorKind::TooDeep => f.write_str("nesting too deep"),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at offset {}", self.kind, self.offset)
    }
}

impl std::error::Error for Error {}
