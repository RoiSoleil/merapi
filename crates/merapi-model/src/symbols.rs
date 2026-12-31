use std::sync::Arc;

use merapi_span::Symbol;

use crate::flags::Flags;
use crate::ids::{ClassId, ModuleId, PackageId, TypeVarId};
use crate::types::{Type, TypeVarInfo};

#[derive(Clone, Debug, PartialEq)]
pub enum ConstValue {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(Arc<str>),
    StringUtf16(Arc<[u16]>),
}

#[derive(Clone, Debug)]
pub struct FieldInfo {
    pub name: Symbol,
    pub descriptor: Symbol,
    pub flags: Flags,
    pub ty: Type,
    pub generic_signature: bool,
    pub constant: Option<ConstValue>,
    pub annotation_types: Box<[Symbol]>,
    pub missing_type_names: Box<[Symbol]>,
    pub missing_type_problem: bool,
    pub unresolved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParameterInfo {
    pub name: Option<Symbol>,
    pub flags: Flags,
}

#[derive(Clone, Debug)]
pub struct MethodInfo {
    pub name: Symbol,
    pub descriptor: Symbol,
    pub flags: Flags,
    pub type_params: Box<[TypeVarId]>,
    pub params: Box<[Type]>,
    pub ret: Type,
    pub throws: Box<[Type]>,
    pub parameters: Box<[ParameterInfo]>,
    pub generic_signature: bool,
    pub signature_throws: bool,
    pub identity_params: u64,
    pub annotation_types: Box<[Symbol]>,
    pub parameter_annotation_types: Box<[Box<[Symbol]>]>,
    pub receiver_annotation_types: Box<[Symbol]>,
}

impl MethodInfo {
    pub fn is_constructor(&self) -> bool {
        self.name.as_str() == "<init>"
    }

    pub fn is_static_init(&self) -> bool {
        self.name.as_str() == "<clinit>"
    }

    pub fn is_varargs(&self) -> bool {
        self.flags.contains(Flags::VARARGS)
    }
}

#[derive(Clone, Debug)]
pub struct RecordComponentInfo {
    pub name: Symbol,
    pub descriptor: Symbol,
    pub ty: Type,
    pub generic_signature: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nesting {
    TopLevel,
    Member { outer: ClassId },
    Local { enclosing: ClassId },
    Anonymous { enclosing: ClassId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnclosingMethodInfo {
    pub class: ClassId,
    pub method: Option<(Symbol, Symbol)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Retention {
    Source,
    Class,
    Runtime,
}

impl Retention {
    pub fn name(self) -> &'static str {
        match self {
            Retention::Source => "SOURCE",
            Retention::Class => "CLASS",
            Retention::Runtime => "RUNTIME",
        }
    }

    pub fn from_name(name: &str) -> Option<Retention> {
        Some(match name {
            "SOURCE" => Retention::Source,
            "CLASS" => Retention::Class,
            "RUNTIME" => Retention::Runtime,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnnotationMeta {
    pub retention: Option<Retention>,
    pub targets: Option<Box<[Symbol]>>,
    pub repeatable: Option<ClassId>,
    pub repeatable_present: bool,
    pub inherited: bool,
    pub documented: bool,
}

impl AnnotationMeta {
    pub fn retention(&self) -> Retention {
        self.retention.unwrap_or(Retention::Class)
    }
}

#[derive(Clone, Debug)]
pub struct ClassInfo {
    pub name: Symbol,
    pub module: ModuleId,
    pub package: PackageId,
    pub major_version: u16,
    pub minor_version: u16,
    pub flags: Flags,
    pub simple_name: Symbol,
    pub nesting: Nesting,
    pub superclass: Option<Type>,
    pub interfaces: Box<[Type]>,
    pub type_params: Box<[TypeVarId]>,
    pub type_vars: Box<[TypeVarInfo]>,
    pub generic_signature: bool,
    pub fields: Box<[FieldInfo]>,
    pub methods: Box<[MethodInfo]>,
    pub member_classes: Box<[ClassId]>,
    pub member_names: Box<[Option<Symbol>]>,
    pub enclosing_method: Option<EnclosingMethodInfo>,
    pub nest_host: Option<ClassId>,
    pub nest_members: Box<[ClassId]>,
    pub permitted_subclasses: Box<[ClassId]>,
    pub record_components: Box<[RecordComponentInfo]>,
    pub source_file: Option<Symbol>,
    pub annotation_meta: AnnotationMeta,
    pub annotation_types: Box<[Symbol]>,
    pub type_annos: Option<Box<TypeAnnos>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeAnnoEntry {
    pub target: u8,
    pub index: u8,
    pub sub: u8,
    pub path: Box<[(u8, u8)]>,
    pub ty: Symbol,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnnoSummary {
    pub ty: Symbol,
    pub value: Option<Box<[Symbol]>>,
}

pub type ParamAnnoSummaries = Box<[Box<[AnnoSummary]>]>;

#[derive(Clone, Debug, Default)]
pub struct TypeAnnos {
    pub class: Box<[TypeAnnoEntry]>,
    pub class_annos: Box<[AnnoSummary]>,
    pub fields: Box<[Box<[TypeAnnoEntry]>]>,
    pub field_annos: Box<[Box<[AnnoSummary]>]>,
    pub methods: Box<[Box<[TypeAnnoEntry]>]>,
    pub method_annos: Box<[Box<[AnnoSummary]>]>,
    pub param_annos: Box<[ParamAnnoSummaries]>,
    pub method_defaults: Box<[Option<Box<[Symbol]>>]>,
}

impl ClassInfo {
    pub fn is_interface(&self) -> bool {
        self.flags.contains(Flags::INTERFACE)
    }

    pub fn superclass_id(&self) -> Option<ClassId> {
        self.superclass.as_ref().and_then(Type::class_id)
    }

    pub fn supertype_ids(&self) -> impl Iterator<Item = ClassId> + '_ {
        self.superclass
            .iter()
            .chain(self.interfaces.iter())
            .filter_map(Type::class_id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequiresInfo {
    pub module: Symbol,
    pub flags: Flags,
    pub version: Option<Symbol>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportsInfo {
    pub package: Symbol,
    pub flags: Flags,
    pub to: Box<[Symbol]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvidesInfo {
    pub service: Symbol,
    pub with: Box<[Symbol]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleInfo {
    pub name: Symbol,
    pub flags: Flags,
    pub version: Option<Symbol>,
    pub requires: Box<[RequiresInfo]>,
    pub exports: Box<[ExportsInfo]>,
    pub opens: Box<[ExportsInfo]>,
    pub uses: Box<[Symbol]>,
    pub provides: Box<[ProvidesInfo]>,
    pub packages: Box<[Symbol]>,
    pub main_class: Option<Symbol>,
    pub resolution: u16,
    pub since: Option<Symbol>,
}

impl ModuleInfo {
    pub fn is_open(&self) -> bool {
        self.flags.contains(Flags(0x0020))
    }

    pub fn exports_to(&self, package: Symbol, module: Option<Symbol>) -> bool {
        self.exports.iter().any(|e| {
            e.package == package && (e.to.is_empty() || module.is_some_and(|m| e.to.contains(&m)))
        })
    }
}
