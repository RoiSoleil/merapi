use crate::attribute::{InnerClass, MethodParameter, ModuleRequire};
use crate::write::WriteError;
use crate::write::code::CodeBuilder;
use crate::write::order::{Rec, RefKind};
use crate::write::pool::ConstantPoolBuilder;

pub(crate) trait Put {
    fn u1(&mut self, v: u8);
    fn u2(&mut self, v: u16);
    fn u4(&mut self, v: u32);
    fn len_u2(&mut self, n: usize, what: &'static str) -> Result<(), WriteError>;
    fn len_u1(&mut self, n: usize, what: &'static str) -> Result<(), WriteError>;
}

impl Put for Vec<u8> {
    #[inline]
    fn u1(&mut self, v: u8) {
        self.push(v);
    }

    #[inline]
    fn u2(&mut self, v: u16) {
        self.extend_from_slice(&v.to_be_bytes());
    }

    #[inline]
    fn u4(&mut self, v: u32) {
        self.extend_from_slice(&v.to_be_bytes());
    }

    fn len_u2(&mut self, n: usize, what: &'static str) -> Result<(), WriteError> {
        if n > 0xFFFF {
            return Err(WriteError::TooMany(what));
        }
        self.u2(n as u16);
        Ok(())
    }

    fn len_u1(&mut self, n: usize, what: &'static str) -> Result<(), WriteError> {
        if n > 0xFF {
            return Err(WriteError::TooMany(what));
        }
        self.u1(n as u8);
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Annotation {
    pub type_index: u16,
    pub elements: Vec<(u16, ElementValue)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ElementValue {
    Const { tag: u8, index: u16 },
    Enum { type_name: u16, const_name: u16 },
    Class(u16),
    Annotation(Annotation),
    Array(Vec<ElementValue>),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LocalVarTarget<P> {
    pub start: P,
    pub end: P,
    pub index: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TargetInfo<P> {
    TypeParameter { index: u8 },
    Supertype { index: u16 },
    TypeParameterBound { type_parameter: u8, bound: u8 },
    Empty,
    FormalParameter { index: u8 },
    Throws { type_index: u16 },
    LocalVar(Vec<LocalVarTarget<P>>),
    Catch { start: P, catch_type: u16 },
    CatchIndex { index: u16 },
    Offset(P),
    TypeArgument { offset: P, index: u8 },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TypeAnnotation<P> {
    pub target_type: u8,
    pub target_info: TargetInfo<P>,
    pub target_path: Vec<(u8, u8)>,
    pub annotation: Annotation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleExport {
    pub package: u16,
    pub flags: u16,
    pub to: Vec<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleAttr {
    pub name: u16,
    pub flags: u16,
    pub version: u16,
    pub requires: Vec<ModuleRequire>,
    pub exports: Vec<ModuleExport>,
    pub opens: Vec<ModuleExport>,
    pub uses: Vec<u16>,
    pub provides: Vec<(u16, Vec<u16>)>,
}

#[derive(Clone, Debug)]
pub struct RecordComponent {
    pub name: u16,
    pub descriptor: u16,
    pub attributes: Vec<Attr>,
}

#[derive(Clone, Debug)]
pub enum Attr {
    ConstantValue(u16),
    Code(Box<CodeBuilder>),
    Exceptions(Vec<u16>),
    InnerClasses(Vec<InnerClass>),
    EnclosingMethod { class: u16, method: u16 },
    Synthetic,
    Deprecated,
    Signature(u16),
    SourceFile(u16),
    SourceDebugExtension(Vec<u8>),
    RuntimeVisibleAnnotations(Vec<Annotation>),
    RuntimeInvisibleAnnotations(Vec<Annotation>),
    RuntimeVisibleParameterAnnotations(Vec<Vec<Annotation>>),
    RuntimeInvisibleParameterAnnotations(Vec<Vec<Annotation>>),
    RuntimeVisibleTypeAnnotations(Vec<TypeAnnotation<u32>>),
    RuntimeInvisibleTypeAnnotations(Vec<TypeAnnotation<u32>>),
    AnnotationDefault(ElementValue),
    BootstrapMethods,
    MethodParameters(Vec<MethodParameter>),
    Module(Box<ModuleAttr>),
    ModulePackages(Vec<u16>),
    ModuleMainClass(u16),
    NestHost(u16),
    NestMembers(Vec<u16>),
    Record(Vec<RecordComponent>),
    PermittedSubclasses(Vec<u16>),
    LoadableDescriptors(Vec<u16>),
    Raw { name: u16, data: Vec<u8> },
}

impl Attr {
    pub fn name(&self) -> &'static str {
        match self {
            Attr::ConstantValue(_) => "ConstantValue",
            Attr::Code(_) => "Code",
            Attr::Exceptions(_) => "Exceptions",
            Attr::InnerClasses(_) => "InnerClasses",
            Attr::EnclosingMethod { .. } => "EnclosingMethod",
            Attr::Synthetic => "Synthetic",
            Attr::Deprecated => "Deprecated",
            Attr::Signature(_) => "Signature",
            Attr::SourceFile(_) => "SourceFile",
            Attr::SourceDebugExtension(_) => "SourceDebugExtension",
            Attr::RuntimeVisibleAnnotations(_) => "RuntimeVisibleAnnotations",
            Attr::RuntimeInvisibleAnnotations(_) => "RuntimeInvisibleAnnotations",
            Attr::RuntimeVisibleParameterAnnotations(_) => "RuntimeVisibleParameterAnnotations",
            Attr::RuntimeInvisibleParameterAnnotations(_) => "RuntimeInvisibleParameterAnnotations",
            Attr::RuntimeVisibleTypeAnnotations(_) => "RuntimeVisibleTypeAnnotations",
            Attr::RuntimeInvisibleTypeAnnotations(_) => "RuntimeInvisibleTypeAnnotations",
            Attr::AnnotationDefault(_) => "AnnotationDefault",
            Attr::BootstrapMethods => "BootstrapMethods",
            Attr::MethodParameters(_) => "MethodParameters",
            Attr::Module(_) => "Module",
            Attr::ModulePackages(_) => "ModulePackages",
            Attr::ModuleMainClass(_) => "ModuleMainClass",
            Attr::NestHost(_) => "NestHost",
            Attr::NestMembers(_) => "NestMembers",
            Attr::Record(_) => "Record",
            Attr::PermittedSubclasses(_) => "PermittedSubclasses",
            Attr::LoadableDescriptors(_) => "LoadableDescriptors",
            Attr::Raw { .. } => "",
        }
    }
}

pub(crate) fn put_u2_list(
    out: &mut Rec,
    pool: &ConstantPoolBuilder,
    v: &[u16],
    what: &'static str,
    kind: RefKind,
) -> Result<(), WriteError> {
    out.len_u2(v.len(), what)?;
    for &x in v {
        out.cp(pool, x, kind);
    }
    Ok(())
}

pub(crate) fn put_annotation(
    out: &mut Rec,
    pool: &ConstantPoolBuilder,
    a: &Annotation,
) -> Result<(), WriteError> {
    out.cp(pool, a.type_index, RefKind::Descriptor);
    out.len_u2(a.elements.len(), "annotation elements")?;
    for (name, value) in &a.elements {
        out.cp(pool, *name, RefKind::Plain);
        put_element_value(out, pool, value)?;
    }
    Ok(())
}

pub(crate) fn put_element_value(
    out: &mut Rec,
    pool: &ConstantPoolBuilder,
    v: &ElementValue,
) -> Result<(), WriteError> {
    match v {
        ElementValue::Const { tag, index } => {
            out.u1(*tag);
            out.cp(pool, *index, RefKind::Plain);
        }
        ElementValue::Enum {
            type_name,
            const_name,
        } => {
            out.u1(b'e');
            out.cp(pool, *type_name, RefKind::Descriptor);
            out.cp(pool, *const_name, RefKind::Plain);
        }
        ElementValue::Class(i) => {
            out.u1(b'c');
            out.cp(pool, *i, RefKind::Descriptor);
        }
        ElementValue::Annotation(a) => {
            out.u1(b'@');
            put_annotation(out, pool, a)?;
        }
        ElementValue::Array(values) => {
            out.u1(b'[');
            out.len_u2(values.len(), "array element values")?;
            for v in values {
                put_element_value(out, pool, v)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn put_annotations(
    out: &mut Rec,
    pool: &ConstantPoolBuilder,
    list: &[Annotation],
) -> Result<(), WriteError> {
    out.len_u2(list.len(), "annotations")?;
    for a in list {
        put_annotation(out, pool, a)?;
    }
    Ok(())
}

pub(crate) type CatchResolver<'a, P> = &'a dyn Fn(&P, u16) -> Result<Option<u16>, WriteError>;

pub(crate) fn put_type_annotations<P>(
    out: &mut Rec,
    pool: &ConstantPoolBuilder,
    list: &[TypeAnnotation<P>],
    pos: &dyn Fn(&P) -> Result<u32, WriteError>,
    catch_index: CatchResolver<'_, P>,
) -> Result<(), WriteError> {
    enum Prepared<'a, P> {
        Ranges(&'a TypeAnnotation<P>, Vec<(u32, u32, u16)>),
        Catch(&'a TypeAnnotation<P>, u16),
        Plain(&'a TypeAnnotation<P>),
    }
    let mut prepared: Vec<Prepared<'_, P>> = Vec::new();
    for a in list {
        match &a.target_info {
            TargetInfo::LocalVar(entries) => {
                let mut ranges = Vec::new();
                for e in entries {
                    let start = pos(&e.start)?;
                    let end = pos(&e.end)?;
                    if end > start {
                        ranges.push((start, end, e.index));
                    }
                }
                if !ranges.is_empty() {
                    prepared.push(Prepared::Ranges(a, ranges));
                }
            }
            TargetInfo::Catch { start, catch_type } => {
                if let Some(index) = catch_index(start, *catch_type)? {
                    prepared.push(Prepared::Catch(a, index));
                }
            }
            _ => prepared.push(Prepared::Plain(a)),
        }
    }
    out.len_u2(prepared.len(), "type annotations")?;
    for item in prepared {
        let (a, ranges) = match &item {
            Prepared::Ranges(a, ranges) => (*a, Some(ranges.clone())),
            Prepared::Catch(a, _) => (*a, None),
            Prepared::Plain(a) => (*a, None),
        };
        let catch_index_value = match &item {
            Prepared::Catch(_, index) => Some(*index),
            _ => None,
        };
        out.u1(a.target_type);
        match &a.target_info {
            TargetInfo::TypeParameter { index } | TargetInfo::FormalParameter { index } => {
                out.u1(*index)
            }
            TargetInfo::Supertype { index } => out.u2(*index),
            TargetInfo::TypeParameterBound {
                type_parameter,
                bound,
            } => {
                out.u1(*type_parameter);
                out.u1(*bound);
            }
            TargetInfo::Empty => {}
            TargetInfo::Throws { type_index } => out.u2(*type_index),
            TargetInfo::LocalVar(_) => {
                let ranges = ranges.expect("localvar ranges prepared");
                out.len_u2(ranges.len(), "localvar targets")?;
                for (start, end, index) in ranges {
                    if start > 0xFFFF || end - start > 0xFFFF {
                        return Err(WriteError::BadRange);
                    }
                    out.u2(start as u16);
                    out.u2((end - start) as u16);
                    out.u2(index);
                }
            }
            TargetInfo::Catch { .. } => {
                out.u2(catch_index_value.expect("catch resolved in prepared"))
            }
            TargetInfo::CatchIndex { index } => out.u2(*index),
            TargetInfo::Offset(p) => out.u2(to_u16(pos(p)?)?),
            TargetInfo::TypeArgument { offset, index } => {
                out.u2(to_u16(pos(offset)?)?);
                out.u1(*index);
            }
        }
        out.len_u1(a.target_path.len(), "type path entries")?;
        for (k, i) in &a.target_path {
            out.u1(*k);
            out.u1(*i);
        }
        put_annotation(out, pool, &a.annotation)?;
    }
    Ok(())
}

pub(crate) fn to_u16(v: u32) -> Result<u16, WriteError> {
    u16::try_from(v).map_err(|_| WriteError::BadRange)
}

pub(crate) fn put_module(
    out: &mut Rec,
    pool: &ConstantPoolBuilder,
    m: &ModuleAttr,
) -> Result<(), WriteError> {
    out.cp(pool, m.name, RefKind::Plain);
    out.u2(m.flags);
    out.cp(pool, m.version, RefKind::Plain);
    out.len_u2(m.requires.len(), "requires")?;
    for r in &m.requires {
        out.cp(pool, r.module, RefKind::Plain);
        out.u2(r.flags);
        out.cp(pool, r.version, RefKind::Plain);
    }
    for list in [&m.exports, &m.opens] {
        out.len_u2(list.len(), "exports")?;
        for e in list {
            out.cp(pool, e.package, RefKind::Plain);
            out.u2(e.flags);
            put_u2_list(out, pool, &e.to, "exports targets", RefKind::Plain)?;
        }
    }
    put_u2_list(out, pool, &m.uses, "uses", RefKind::Plain)?;
    out.len_u2(m.provides.len(), "provides")?;
    for (service, with) in &m.provides {
        out.cp(pool, *service, RefKind::Plain);
        put_u2_list(out, pool, with, "provides implementations", RefKind::Plain)?;
    }
    Ok(())
}
