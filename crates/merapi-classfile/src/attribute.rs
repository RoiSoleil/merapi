use crate::annotation::{Annotations, ElementValue, ParameterAnnotations, TypeAnnotations};
use crate::class::{Attributes, RawAttribute};
use crate::constant::ConstantPool;
use crate::cursor::{Cursor, Decode, FixedEntry, Seq, Table, be16};
use crate::error::{Error, ErrorKind, Result};
use crate::insn::Instructions;
use crate::stackmap::StackMapFrame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExceptionHandler {
    pub start_pc: u16,
    pub end_pc: u16,
    pub handler_pc: u16,
    pub catch_type: u16,
}

impl FixedEntry for ExceptionHandler {
    const SIZE: usize = 8;
    fn read(b: &[u8]) -> Self {
        ExceptionHandler {
            start_pc: be16(b, 0),
            end_pc: be16(b, 2),
            handler_pc: be16(b, 4),
            catch_type: be16(b, 6),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InnerClass {
    pub inner_class: u16,
    pub outer_class: u16,
    pub inner_name: u16,
    pub access_flags: u16,
}

impl FixedEntry for InnerClass {
    const SIZE: usize = 8;
    fn read(b: &[u8]) -> Self {
        InnerClass {
            inner_class: be16(b, 0),
            outer_class: be16(b, 2),
            inner_name: be16(b, 4),
            access_flags: be16(b, 6),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineNumber {
    pub start_pc: u16,
    pub line_number: u16,
}

impl FixedEntry for LineNumber {
    const SIZE: usize = 4;
    fn read(b: &[u8]) -> Self {
        LineNumber {
            start_pc: be16(b, 0),
            line_number: be16(b, 2),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalVariable {
    pub start_pc: u16,
    pub length: u16,
    pub name: u16,
    pub descriptor: u16,
    pub index: u16,
}

impl FixedEntry for LocalVariable {
    const SIZE: usize = 10;
    fn read(b: &[u8]) -> Self {
        LocalVariable {
            start_pc: be16(b, 0),
            length: be16(b, 2),
            name: be16(b, 4),
            descriptor: be16(b, 6),
            index: be16(b, 8),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MethodParameter {
    pub name: u16,
    pub access_flags: u16,
}

impl FixedEntry for MethodParameter {
    const SIZE: usize = 4;
    fn read(b: &[u8]) -> Self {
        MethodParameter {
            name: be16(b, 0),
            access_flags: be16(b, 2),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModuleRequire {
    pub module: u16,
    pub flags: u16,
    pub version: u16,
}

impl FixedEntry for ModuleRequire {
    const SIZE: usize = 6;
    fn read(b: &[u8]) -> Self {
        ModuleRequire {
            module: be16(b, 0),
            flags: be16(b, 2),
            version: be16(b, 4),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModuleExport<'a> {
    pub package: u16,
    pub flags: u16,
    pub to: Table<'a, u16>,
}

impl<'a> Decode<'a> for ModuleExport<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<ModuleExport<'a>> {
        Ok(ModuleExport {
            package: c.u2()?,
            flags: c.u2()?,
            to: c.table_u2()?,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModuleProvide<'a> {
    pub service: u16,
    pub with: Table<'a, u16>,
}

impl<'a> Decode<'a> for ModuleProvide<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<ModuleProvide<'a>> {
        Ok(ModuleProvide {
            service: c.u2()?,
            with: c.table_u2()?,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Module<'a> {
    pub name: u16,
    pub flags: u16,
    pub version: u16,
    pub requires: Table<'a, ModuleRequire>,
    pub exports: Seq<'a, ModuleExport<'a>>,
    pub opens: Seq<'a, ModuleExport<'a>>,
    pub uses: Table<'a, u16>,
    pub provides: Seq<'a, ModuleProvide<'a>>,
}

#[derive(Clone, Copy, Debug)]
pub struct BootstrapMethod<'a> {
    pub method_ref: u16,
    pub arguments: Table<'a, u16>,
}

impl<'a> Decode<'a> for BootstrapMethod<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<BootstrapMethod<'a>> {
        Ok(BootstrapMethod {
            method_ref: c.u2()?,
            arguments: c.table_u2()?,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RecordComponent<'a> {
    pub name: u16,
    pub descriptor: u16,
    pub attributes: Attributes<'a>,
}

impl<'a> Decode<'a> for RecordComponent<'a> {
    fn decode(c: &mut Cursor<'a>) -> Result<RecordComponent<'a>> {
        Ok(RecordComponent {
            name: c.u2()?,
            descriptor: c.u2()?,
            attributes: Attributes::parse(c)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnclosingMethod {
    pub class: u16,
    pub method: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct Code<'a> {
    pub max_stack: u16,
    pub max_locals: u16,
    pub code: &'a [u8],
    pub code_offset: usize,
    pub major_version: u16,
    pub exception_table: Table<'a, ExceptionHandler>,
    pub attributes: Attributes<'a>,
}

impl<'a> Code<'a> {
    pub fn instructions(&self) -> Instructions<'a> {
        Instructions::new(self.code, self.code_offset, self.major_version)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Attribute<'a> {
    ConstantValue(u16),
    Code(Code<'a>),
    StackMapTable(Seq<'a, StackMapFrame<'a>>),
    Exceptions(Table<'a, u16>),
    InnerClasses(Table<'a, InnerClass>),
    EnclosingMethod(EnclosingMethod),
    Synthetic,
    Signature(u16),
    SourceFile(u16),
    SourceDebugExtension(&'a [u8]),
    LineNumberTable(Table<'a, LineNumber>),
    LocalVariableTable(Table<'a, LocalVariable>),
    LocalVariableTypeTable(Table<'a, LocalVariable>),
    Deprecated,
    RuntimeVisibleAnnotations(Annotations<'a>),
    RuntimeInvisibleAnnotations(Annotations<'a>),
    RuntimeVisibleParameterAnnotations(ParameterAnnotations<'a>),
    RuntimeInvisibleParameterAnnotations(ParameterAnnotations<'a>),
    RuntimeVisibleTypeAnnotations(TypeAnnotations<'a>),
    RuntimeInvisibleTypeAnnotations(TypeAnnotations<'a>),
    AnnotationDefault(ElementValue<'a>),
    BootstrapMethods(Seq<'a, BootstrapMethod<'a>>),
    MethodParameters(Table<'a, MethodParameter>),
    Module(Module<'a>),
    ModulePackages(Table<'a, u16>),
    ModuleMainClass(u16),
    NestHost(u16),
    NestMembers(Table<'a, u16>),
    Record(Seq<'a, RecordComponent<'a>>),
    PermittedSubclasses(Table<'a, u16>),
    LoadableDescriptors(Table<'a, u16>),
    Unknown { name_index: u16, data: &'a [u8] },
}

impl<'a> Attribute<'a> {
    pub fn decode(raw: &RawAttribute<'a>, cp: &ConstantPool<'a>) -> Result<Attribute<'a>> {
        let name = cp
            .utf8(raw.name_index)
            .map_err(|e| Error::new(e.kind, raw.offset))?;
        Self::decode_named(raw, cp, name.as_bytes())
    }

    pub fn decode_named(
        raw: &RawAttribute<'a>,
        cp: &ConstantPool<'a>,
        name: &[u8],
    ) -> Result<Attribute<'a>> {
        let mut c = Cursor::new(raw.data, raw.offset);
        let attr = match name {
            b"ConstantValue" => Attribute::ConstantValue(c.u2()?),
            b"Code" => {
                let max_stack = c.u2()?;
                let max_locals = c.u2()?;
                let len = c.u4()? as usize;
                let code_offset = c.offset();
                let code = c.bytes(len)?;
                let exception_table = c.table_u2()?;
                let attributes = Attributes::parse(&mut c)?;
                Attribute::Code(Code {
                    max_stack,
                    max_locals,
                    code,
                    code_offset,
                    major_version: cp.major_version(),
                    exception_table,
                    attributes,
                })
            }
            b"StackMapTable" => Attribute::StackMapTable(c.seq_u2()?),
            b"Exceptions" => Attribute::Exceptions(c.table_u2()?),
            b"InnerClasses" => Attribute::InnerClasses(c.table_u2()?),
            b"EnclosingMethod" => Attribute::EnclosingMethod(EnclosingMethod {
                class: c.u2()?,
                method: c.u2()?,
            }),
            b"Synthetic" => Attribute::Synthetic,
            b"Deprecated" => Attribute::Deprecated,
            b"Signature" => Attribute::Signature(c.u2()?),
            b"SourceFile" => Attribute::SourceFile(c.u2()?),
            b"SourceDebugExtension" => Attribute::SourceDebugExtension(c.bytes(c.remaining())?),
            b"LineNumberTable" => Attribute::LineNumberTable(c.table_u2()?),
            b"LocalVariableTable" => Attribute::LocalVariableTable(c.table_u2()?),
            b"LocalVariableTypeTable" => Attribute::LocalVariableTypeTable(c.table_u2()?),
            b"RuntimeVisibleAnnotations" => Attribute::RuntimeVisibleAnnotations(c.seq_u2()?),
            b"RuntimeInvisibleAnnotations" => Attribute::RuntimeInvisibleAnnotations(c.seq_u2()?),
            b"RuntimeVisibleParameterAnnotations" => {
                let n = c.u1()? as usize;
                Attribute::RuntimeVisibleParameterAnnotations(c.seq(n)?)
            }
            b"RuntimeInvisibleParameterAnnotations" => {
                let n = c.u1()? as usize;
                Attribute::RuntimeInvisibleParameterAnnotations(c.seq(n)?)
            }
            b"RuntimeVisibleTypeAnnotations" => {
                Attribute::RuntimeVisibleTypeAnnotations(c.seq_u2()?)
            }
            b"RuntimeInvisibleTypeAnnotations" => {
                Attribute::RuntimeInvisibleTypeAnnotations(c.seq_u2()?)
            }
            b"AnnotationDefault" => Attribute::AnnotationDefault(ElementValue::decode(&mut c)?),
            b"BootstrapMethods" => Attribute::BootstrapMethods(c.seq_u2()?),
            b"MethodParameters" => {
                let n = c.u1()? as usize;
                Attribute::MethodParameters(c.table(n)?)
            }
            b"Module" => Attribute::Module(Module {
                name: c.u2()?,
                flags: c.u2()?,
                version: c.u2()?,
                requires: c.table_u2()?,
                exports: c.seq_u2()?,
                opens: c.seq_u2()?,
                uses: c.table_u2()?,
                provides: c.seq_u2()?,
            }),
            b"ModulePackages" => Attribute::ModulePackages(c.table_u2()?),
            b"ModuleMainClass" => Attribute::ModuleMainClass(c.u2()?),
            b"NestHost" => Attribute::NestHost(c.u2()?),
            b"NestMembers" => Attribute::NestMembers(c.table_u2()?),
            b"Record" => Attribute::Record(c.seq_u2()?),
            b"PermittedSubclasses" => Attribute::PermittedSubclasses(c.table_u2()?),
            b"LoadableDescriptors" => Attribute::LoadableDescriptors(c.table_u2()?),
            _ => {
                return Ok(Attribute::Unknown {
                    name_index: raw.name_index,
                    data: raw.data,
                });
            }
        };
        if !c.is_empty() {
            return Err(c.error(ErrorKind::BadAttributeLength));
        }
        Ok(attr)
    }
}
