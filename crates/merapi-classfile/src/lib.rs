mod annotation;
mod attribute;
mod class;
mod constant;
mod cursor;
mod descriptor;
mod error;
mod insn;
mod mutf8;
mod opcode;
mod signature;
mod stackmap;
pub mod write;

pub use annotation::{
    Annotation, Annotations, ElementPair, ElementValue, LocalVarTargetEntry, ParameterAnnotations,
    TargetInfo, TypeAnnotation, TypeAnnotations, TypePathEntry,
};
pub use attribute::{
    Attribute, BootstrapMethod, Code, EnclosingMethod, ExceptionHandler, InnerClass, LineNumber,
    LocalVariable, MethodParameter, Module, ModuleExport, ModuleProvide, ModuleRequire,
    RecordComponent,
};
pub use class::{AttributeIter, Attributes, ClassFile, Member, Members, RawAttribute};
pub use constant::{Constant, ConstantPool, MemberRef, tag};
pub use cursor::{Cursor, Decode, FixedEntry, Seq, SeqIter, Table};
pub use descriptor::{BaseType, ElementType, FieldType, MethodDescriptor, ReturnType};
pub use error::{Error, ErrorKind, Result};
pub use insn::{
    Instruction, Instructions, LookupSwitch, NONZERO_PADDING_BYTES_IN_SWITCH_MAJOR_VERSION,
    TableSwitch,
};
pub use mutf8::{JavaStr, Validation, encode_mutf8, encode_mutf8_utf16};
pub use opcode::{Opcode, OperandFormat};
pub use signature::{
    ClassSignature, ClassTypeSignature, JavaTypeSignature, MethodSignature, ReferenceTypeSignature,
    SimpleClassTypeSignature, ThrowsSignature, TypeArgument, TypeParameter,
};
pub use stackmap::{StackMapFrame, VerificationType};

pub mod access {
    pub const PUBLIC: u16 = 0x0001;
    pub const PRIVATE: u16 = 0x0002;
    pub const PROTECTED: u16 = 0x0004;
    pub const STATIC: u16 = 0x0008;
    pub const FINAL: u16 = 0x0010;
    pub const SUPER: u16 = 0x0020;
    pub const SYNCHRONIZED: u16 = 0x0020;
    pub const OPEN: u16 = 0x0020;
    pub const TRANSITIVE: u16 = 0x0020;
    pub const VOLATILE: u16 = 0x0040;
    pub const BRIDGE: u16 = 0x0040;
    pub const STATIC_PHASE: u16 = 0x0040;
    pub const TRANSIENT: u16 = 0x0080;
    pub const VARARGS: u16 = 0x0080;
    pub const NATIVE: u16 = 0x0100;
    pub const INTERFACE: u16 = 0x0200;
    pub const ABSTRACT: u16 = 0x0400;
    pub const STRICT: u16 = 0x0800;
    pub const SYNTHETIC: u16 = 0x1000;
    pub const ANNOTATION: u16 = 0x2000;
    pub const ENUM: u16 = 0x4000;
    pub const MANDATED: u16 = 0x8000;
    pub const MODULE: u16 = 0x8000;
}

pub mod version {
    pub const JAVA_1_1: u16 = 45;
    pub const JAVA_5: u16 = 49;
    pub const JAVA_6: u16 = 50;
    pub const JAVA_7: u16 = 51;
    pub const JAVA_8: u16 = 52;
    pub const JAVA_9: u16 = 53;
    pub const JAVA_11: u16 = 55;
    pub const JAVA_17: u16 = 61;
    pub const JAVA_21: u16 = 65;
    pub const JAVA_25: u16 = 69;
    pub const JAVA_26: u16 = 70;
    pub const JAVA_27: u16 = 71;
    pub const JAVA_28: u16 = 72;
    pub const PREVIEW_MINOR: u16 = 0xFFFF;
}

pub mod method_handle_kind {
    pub const GET_FIELD: u8 = 1;
    pub const GET_STATIC: u8 = 2;
    pub const PUT_FIELD: u8 = 3;
    pub const PUT_STATIC: u8 = 4;
    pub const INVOKE_VIRTUAL: u8 = 5;
    pub const INVOKE_STATIC: u8 = 6;
    pub const INVOKE_SPECIAL: u8 = 7;
    pub const NEW_INVOKE_SPECIAL: u8 = 8;
    pub const INVOKE_INTERFACE: u8 = 9;
}

pub mod array_type {
    pub const BOOLEAN: u8 = 4;
    pub const CHAR: u8 = 5;
    pub const FLOAT: u8 = 6;
    pub const DOUBLE: u8 = 7;
    pub const BYTE: u8 = 8;
    pub const SHORT: u8 = 9;
    pub const INT: u8 = 10;
    pub const LONG: u8 = 11;
}
