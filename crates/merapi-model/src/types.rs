use std::fmt::{self, Write as _};
use std::hash::{Hash, Hasher};
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use merapi_span::Symbol;

use crate::ids::{ClassId, MethodId, TypeVarId};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PrimitiveType {
    Boolean,
    Byte,
    Char,
    Short,
    Int,
    Long,
    Float,
    Double,
}

impl PrimitiveType {
    pub fn from_descriptor(c: u8) -> Option<PrimitiveType> {
        Some(match c {
            b'Z' => PrimitiveType::Boolean,
            b'B' => PrimitiveType::Byte,
            b'C' => PrimitiveType::Char,
            b'S' => PrimitiveType::Short,
            b'I' => PrimitiveType::Int,
            b'J' => PrimitiveType::Long,
            b'F' => PrimitiveType::Float,
            b'D' => PrimitiveType::Double,
            _ => return None,
        })
    }

    pub fn descriptor(self) -> char {
        match self {
            PrimitiveType::Boolean => 'Z',
            PrimitiveType::Byte => 'B',
            PrimitiveType::Char => 'C',
            PrimitiveType::Short => 'S',
            PrimitiveType::Int => 'I',
            PrimitiveType::Long => 'J',
            PrimitiveType::Float => 'F',
            PrimitiveType::Double => 'D',
        }
    }

    pub fn keyword(self) -> &'static str {
        match self {
            PrimitiveType::Boolean => "boolean",
            PrimitiveType::Byte => "byte",
            PrimitiveType::Char => "char",
            PrimitiveType::Short => "short",
            PrimitiveType::Int => "int",
            PrimitiveType::Long => "long",
            PrimitiveType::Float => "float",
            PrimitiveType::Double => "double",
        }
    }
}

#[allow(clippy::derived_hash_with_manual_eq)]
#[derive(Clone, Eq, Hash, Debug)]
pub enum Type {
    Primitive(PrimitiveType),
    Class(Arc<ClassType>),
    Array(Arc<Type>),
    TypeVar(TypeVarId),
    Wildcard(Arc<Wildcard>),
    Null,
    Void,
    Error,
    Intersection(Arc<IntersectionType>),
    Captured(Arc<CapturedType>),
    Infer(InferVar),
}

impl PartialEq for Type {
    #[inline]
    fn eq(&self, other: &Type) -> bool {
        self.exact_eq(other)
    }
}

#[inline(never)]
fn structural_eq<T: Eq>(a: &T, b: &T) -> bool {
    a == b
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct IntersectionType {
    pub components: Box<[Type]>,
    pub all_interfaces: bool,
}

impl IntersectionType {
    pub fn explicit_components(&self) -> &[Type] {
        if self.all_interfaces && self.components.len() > 1 {
            &self.components[1..]
        } else {
            &self.components
        }
    }
}

static NEXT_CAPTURE_ID: AtomicU64 = AtomicU64::new(1);

pub struct CapturedType {
    id: u64,
    name: Option<Symbol>,
    pub wildcard: Wildcard,
    pub formal: Option<TypeVarId>,
    initial_upper: Type,
    upper: Arc<OnceLock<Type>>,
    pub lower: Type,
}

impl CapturedType {
    pub fn with_wildcard(&self, wildcard: Wildcard) -> Arc<CapturedType> {
        Arc::new(CapturedType {
            id: self.id,
            name: self.name,
            wildcard,
            formal: self.formal,
            initial_upper: self.initial_upper.clone(),
            upper: self.upper.clone(),
            lower: self.lower.clone(),
        })
    }

    pub fn with_bounds(
        &self,
        wildcard: Wildcard,
        initial_upper: Type,
        upper: Type,
        lower: Type,
    ) -> Arc<CapturedType> {
        let captured = CapturedType {
            id: self.id,
            name: self.name,
            wildcard,
            formal: self.formal,
            initial_upper,
            upper: Arc::new(OnceLock::new()),
            lower,
        };
        let _ = captured.upper.set(upper);
        Arc::new(captured)
    }

    pub fn new(
        wildcard: Wildcard,
        formal: Option<TypeVarId>,
        initial_upper: Type,
        lower: Type,
    ) -> Arc<CapturedType> {
        Arc::new(CapturedType {
            id: NEXT_CAPTURE_ID.fetch_add(1, Ordering::Relaxed),
            name: None,
            wildcard,
            formal,
            initial_upper,
            upper: Arc::new(OnceLock::new()),
            lower,
        })
    }

    pub fn fresh(
        name: Symbol,
        formal: Option<TypeVarId>,
        initial_upper: Type,
    ) -> Arc<CapturedType> {
        Arc::new(CapturedType {
            id: NEXT_CAPTURE_ID.fetch_add(1, Ordering::Relaxed),
            name: Some(name),
            wildcard: Wildcard::Unbounded,
            formal,
            initial_upper,
            upper: Arc::new(OnceLock::new()),
            lower: Type::Null,
        })
    }

    pub fn unnamed(upper: Type, lower: Type) -> Arc<CapturedType> {
        Arc::new(CapturedType {
            id: NEXT_CAPTURE_ID.fetch_add(1, Ordering::Relaxed),
            name: Some(Symbol::intern("")),
            wildcard: Wildcard::Unbounded,
            formal: None,
            initial_upper: upper,
            upper: Arc::new(OnceLock::new()),
            lower,
        })
    }

    pub fn is_unnamed(&self) -> bool {
        self.name.is_some_and(|n| n.as_str().is_empty())
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn name(&self) -> Option<Symbol> {
        self.name
    }

    pub fn is_fresh(&self) -> bool {
        self.name.is_some()
    }

    pub fn initial_upper(&self) -> &Type {
        &self.initial_upper
    }

    pub fn upper(&self) -> &Type {
        self.upper.get().unwrap_or(&self.initial_upper)
    }

    pub fn set_upper(&self, upper: Type) -> bool {
        self.upper.set(upper).is_ok()
    }
}

impl PartialEq for CapturedType {
    fn eq(&self, other: &CapturedType) -> bool {
        self.id == other.id
    }
}

impl Eq for CapturedType {}

impl Hash for CapturedType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl fmt::Debug for CapturedType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "capture#{} of {:?}", self.id, self.wildcard)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct InferVar(pub u32);

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ClassType {
    pub class: ClassId,
    pub args: Box<[Type]>,
    pub outer: Option<Type>,
    pub union: bool,
}

impl std::hash::Hash for ClassType {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.class.hash(state);
        self.args.hash(state);
        self.outer.hash(state);
    }
}

const CLASS_PAGE_SHIFT: usize = 10;
const CLASS_PAGE_SIZE: usize = 1 << CLASS_PAGE_SHIFT;
const CLASS_PAGE_MASK: usize = CLASS_PAGE_SIZE - 1;
const CLASS_PAGE_COUNT: usize = 4096;
const MAX_CACHED_CLASSES: usize = CLASS_PAGE_SIZE * CLASS_PAGE_COUNT;

struct ClassPage {
    slots: [OnceLock<Arc<ClassType>>; CLASS_PAGE_SIZE],
}

static CLASS_PAGES: [AtomicPtr<ClassPage>; CLASS_PAGE_COUNT] =
    [const { AtomicPtr::new(ptr::null_mut()) }; CLASS_PAGE_COUNT];
static CLASS_PAGE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Wildcard {
    Unbounded,
    Extends(Type),
    Super(Type),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TypeVarOwner {
    Class(ClassId),
    Method(MethodId),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TypeVarInfo {
    pub name: Symbol,
    pub owner: TypeVarOwner,
    pub class_bound: Option<Type>,
    pub interface_bounds: Box<[Type]>,
    pub requires_identity: bool,
    pub bound_diagnosed: bool,
    pub no_first_bound: bool,
    pub missing_first_bound: Option<Symbol>,
}

impl TypeVarInfo {
    pub fn bounds(&self) -> impl Iterator<Item = &Type> {
        self.class_bound.iter().chain(self.interface_bounds.iter())
    }
}

pub trait TypeContext {
    fn class_name(&self, class: ClassId) -> Symbol;
    fn type_var(&self, var: TypeVarId) -> Option<&TypeVarInfo>;
    fn object_class(&self) -> ClassId;

    fn generic_local(&self, _ty: &ClassType) -> Option<Option<ClassId>> {
        None
    }
}

impl Type {
    pub fn class(class: ClassId) -> Type {
        let index = class.index();
        if index < MAX_CACHED_CLASSES {
            let page_index = index >> CLASS_PAGE_SHIFT;
            let page = CLASS_PAGES[page_index].load(Ordering::Acquire);
            if !page.is_null() {
                let slot = unsafe { &(*page).slots[index & CLASS_PAGE_MASK] };
                if let Some(class_type) = slot.get() {
                    return Type::Class(class_type.clone());
                }
            }
            return Self::cached_class(class, index, page_index);
        }
        Type::Class(Arc::new(ClassType {
            class,
            args: Box::new([]),
            outer: None,
            union: false,
        }))
    }

    #[cold]
    #[inline(never)]
    fn cached_class(class: ClassId, index: usize, page_index: usize) -> Type {
        let page = {
            let _guard = CLASS_PAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let page = CLASS_PAGES[page_index].load(Ordering::Acquire);
            if !page.is_null() {
                page
            } else {
                let page = Box::into_raw(Box::new(ClassPage {
                    slots: std::array::from_fn(|_| OnceLock::new()),
                }));
                CLASS_PAGES[page_index].store(page, Ordering::Release);
                page
            }
        };
        let slot = unsafe { &(*page).slots[index & CLASS_PAGE_MASK] };
        let class_type = slot.get_or_init(|| {
            Arc::new(ClassType {
                class,
                args: Box::new([]),
                outer: None,
                union: false,
            })
        });
        Type::Class(class_type.clone())
    }

    pub fn parameterized(class: ClassId, args: Vec<Type>, outer: Option<Type>) -> Type {
        if args.is_empty() && outer.is_none() {
            return Type::class(class);
        }
        Type::Class(Arc::new(ClassType {
            class,
            args: args.into_boxed_slice(),
            outer,
            union: false,
        }))
    }

    pub fn union(class: ClassId) -> Type {
        Type::Class(Arc::new(ClassType {
            class,
            args: Box::new([]),
            outer: None,
            union: true,
        }))
    }

    pub fn array(component: Type) -> Type {
        Type::Array(Arc::new(component))
    }

    pub fn class_id(&self) -> Option<ClassId> {
        match self {
            Type::Class(c) => Some(c.class),
            _ => None,
        }
    }

    pub fn as_class(&self) -> Option<&ClassType> {
        match self {
            Type::Class(c) => Some(c),
            _ => None,
        }
    }

    #[inline]
    pub fn exact_eq(&self, other: &Type) -> bool {
        if std::mem::discriminant(self) != std::mem::discriminant(other) {
            return false;
        }
        match (self, other) {
            (Type::Primitive(a), Type::Primitive(b)) => a == b,
            (Type::Class(a), Type::Class(b)) => Arc::ptr_eq(a, b) || structural_eq(&**a, &**b),
            (Type::Array(a), Type::Array(b)) => Arc::ptr_eq(a, b) || **a == **b,
            (Type::TypeVar(a), Type::TypeVar(b)) => a == b,
            (Type::Wildcard(a), Type::Wildcard(b)) => Arc::ptr_eq(a, b) || **a == **b,
            (Type::Null, Type::Null) | (Type::Void, Type::Void) | (Type::Error, Type::Error) => {
                true
            }
            (Type::Intersection(a), Type::Intersection(b)) => {
                Arc::ptr_eq(a, b) || structural_eq(&**a, &**b)
            }
            (Type::Captured(a), Type::Captured(b)) => Arc::ptr_eq(a, b) || **a == **b,
            (Type::Infer(a), Type::Infer(b)) => a == b,
            _ => false,
        }
    }

    pub fn is_primitive(&self) -> bool {
        matches!(self, Type::Primitive(_))
    }

    pub fn is_reference(&self) -> bool {
        matches!(
            self,
            Type::Class(_)
                | Type::Array(_)
                | Type::TypeVar(_)
                | Type::Null
                | Type::Intersection(_)
                | Type::Captured(_)
                | Type::Infer(_)
        )
    }

    pub fn intersection(components: Vec<Type>, all_interfaces: bool) -> Type {
        Type::Intersection(Arc::new(IntersectionType {
            components: components.into_boxed_slice(),
            all_interfaces,
        }))
    }

    pub fn is_parameterized(&self) -> bool {
        match self {
            Type::Class(c) => {
                !c.args.is_empty() || c.outer.as_ref().is_some_and(Type::is_parameterized)
            }
            _ => false,
        }
    }

    pub fn erasure(&self, cx: &dyn TypeContext) -> Type {
        match self {
            Type::Primitive(_) | Type::Null | Type::Void | Type::Error => self.clone(),
            Type::Class(c) if c.args.is_empty() && c.outer.is_none() && !c.union => self.clone(),
            Type::Array(e) if type_erasure_identity(e) => self.clone(),
            _ => self.erasure_with(cx, &mut Vec::new()),
        }
    }

    fn erasure_with(&self, cx: &dyn TypeContext, visiting: &mut Vec<TypeVarId>) -> Type {
        self.erasure_opt(cx, visiting)
            .unwrap_or_else(|| self.clone())
    }

    fn erasure_opt(&self, cx: &dyn TypeContext, visiting: &mut Vec<TypeVarId>) -> Option<Type> {
        match self {
            Type::Class(c) => {
                if c.args.is_empty() && c.outer.is_none() && !c.union {
                    None
                } else {
                    Some(Type::class(c.class))
                }
            }
            Type::Array(component) => {
                if matches!(**component, Type::Primitive(_)) {
                    None
                } else {
                    component.erasure_opt(cx, visiting).map(Type::array)
                }
            }
            Type::TypeVar(var) => {
                if visiting.contains(var) {
                    return Some(Type::class(cx.object_class()));
                }
                match cx.type_var(*var).and_then(|v| v.bounds().next()) {
                    Some(bound) if type_erasure_identity(bound) => Some(bound.clone()),
                    Some(bound) => {
                        visiting.push(*var);
                        let erased = bound.erasure_opt(cx, visiting);
                        visiting.pop();
                        Some(erased.unwrap_or_else(|| bound.clone()))
                    }
                    None => Some(Type::class(cx.object_class())),
                }
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(bound) => {
                    let erased = bound.erasure_opt(cx, visiting);
                    Some(erased.unwrap_or_else(|| bound.clone()))
                }
                Wildcard::Unbounded | Wildcard::Super(_) => Some(Type::class(cx.object_class())),
            },
            Type::Intersection(i) => match i.explicit_components().first() {
                Some(first) => {
                    let erased = first.erasure_opt(cx, visiting);
                    Some(erased.unwrap_or_else(|| first.clone()))
                }
                None => Some(Type::class(cx.object_class())),
            },
            Type::Captured(c) => {
                let upper = c.upper();
                let erased = upper.erasure_opt(cx, visiting);
                Some(erased.unwrap_or_else(|| upper.clone()))
            }
            Type::Infer(_) => Some(Type::class(cx.object_class())),
            Type::Primitive(_) | Type::Null | Type::Void | Type::Error => None,
        }
    }

    pub fn descriptor(&self, cx: &dyn TypeContext) -> String {
        let mut out = String::with_capacity(32);
        self.write_descriptor(cx, &mut out);
        out
    }

    pub fn write_descriptor(&self, cx: &dyn TypeContext, out: &mut String) {
        self.write_descriptor_with(cx, out, &mut Vec::new());
    }

    fn write_descriptor_with(
        &self,
        cx: &dyn TypeContext,
        out: &mut String,
        visiting: &mut Vec<TypeVarId>,
    ) {
        match self {
            Type::Primitive(p) => out.push(p.descriptor()),
            Type::Void => out.push('V'),
            Type::Class(c) => {
                out.push('L');
                out.push_str(cx.class_name(c.class).as_str());
                out.push(';');
            }
            Type::Array(component) => {
                out.push('[');
                component.write_descriptor_with(cx, out, visiting);
            }
            Type::TypeVar(var) => {
                if visiting.contains(var) {
                    write_object_descriptor(cx, out);
                    return;
                }
                match cx.type_var(*var).and_then(|v| v.bounds().next()) {
                    Some(bound) if type_erasure_identity(bound) => {
                        bound.write_descriptor_with(cx, out, visiting);
                    }
                    Some(bound) => {
                        visiting.push(*var);
                        bound.write_descriptor_with(cx, out, visiting);
                        visiting.pop();
                    }
                    None => write_object_descriptor(cx, out),
                }
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(bound) => bound.write_descriptor_with(cx, out, visiting),
                Wildcard::Unbounded | Wildcard::Super(_) => write_object_descriptor(cx, out),
            },
            Type::Intersection(i) => match i.explicit_components().first() {
                Some(first) => first.write_descriptor_with(cx, out, visiting),
                None => write_object_descriptor(cx, out),
            },
            Type::Captured(c) => c.upper().write_descriptor_with(cx, out, visiting),
            Type::Infer(_) | Type::Null | Type::Error => write_object_descriptor(cx, out),
        }
    }

    pub fn signature(&self, cx: &dyn TypeContext) -> String {
        let mut out = String::with_capacity(64);
        self.write_signature(cx, &mut out);
        out
    }

    pub fn write_signature(&self, cx: &dyn TypeContext, out: &mut String) {
        match self {
            Type::Class(c) => {
                out.push('L');
                write_class_body(c, cx, out);
                out.push(';');
            }
            Type::Array(component) => {
                out.push('[');
                component.write_signature(cx, out);
            }
            Type::TypeVar(var) => {
                out.push('T');
                match cx.type_var(*var) {
                    Some(v) => out.push_str(v.name.as_str()),
                    None => out.push('?'),
                }
                out.push(';');
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => out.push('*'),
                Wildcard::Extends(bound) => {
                    out.push('+');
                    bound.write_signature(cx, out);
                }
                Wildcard::Super(bound) => {
                    out.push('-');
                    bound.write_signature(cx, out);
                }
            },
            _ => self.write_descriptor(cx, out),
        }
    }

    pub fn display(&self, cx: &dyn TypeContext) -> String {
        let mut out = String::with_capacity(32);
        self.write_display(cx, &mut out);
        out
    }

    fn write_display(&self, cx: &dyn TypeContext, out: &mut String) {
        match self {
            Type::Primitive(p) => out.push_str(p.keyword()),
            Type::Void => out.push_str("void"),
            Type::Null => out.push_str("<nulltype>"),
            Type::Error => out.push_str("<any>"),
            Type::Class(c) => {
                match &c.outer {
                    Some(outer) => {
                        outer.write_display(cx, out);
                        out.push('.');
                        out.push_str(simple_suffix(cx, c.class, outer));
                    }
                    None => {
                        out.extend(cx.class_name(c.class).as_str().chars().map(|ch| match ch {
                            '/' | '$' => '.',
                            ch => ch,
                        }))
                    }
                }
                if !c.args.is_empty() {
                    out.push('<');
                    for (i, arg) in c.args.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        arg.write_display(cx, out);
                    }
                    out.push('>');
                }
            }
            Type::Array(component) => {
                component.write_display(cx, out);
                out.push_str("[]");
            }
            Type::TypeVar(var) => match cx.type_var(*var) {
                Some(v) => out.push_str(v.name.as_str()),
                None => out.push('?'),
            },
            Type::Wildcard(w) => w.write_display(cx, out),
            Type::Intersection(i) => {
                for (n, c) in i.components.iter().enumerate() {
                    if n > 0 {
                        out.push('&');
                    }
                    c.write_display(cx, out);
                }
            }
            Type::Captured(c) if c.name.is_some() => {
                out.push_str(c.name.map(|n| n.as_str()).unwrap_or("?"));
            }
            Type::Captured(c) => {
                out.push_str("capture#");
                let _ = write!(out, "{}", c.id);
                out.push_str(" of ");
                c.wildcard.write_display(cx, out);
            }
            Type::Infer(v) => {
                out.push_str("ivar#");
                let _ = write!(out, "{}", v.0);
            }
        }
    }
}

impl Wildcard {
    fn write_display(&self, cx: &dyn TypeContext, out: &mut String) {
        match self {
            Wildcard::Unbounded => out.push('?'),
            Wildcard::Extends(bound) => {
                out.push_str("? extends ");
                bound.write_display(cx, out);
            }
            Wildcard::Super(bound) => {
                out.push_str("? super ");
                bound.write_display(cx, out);
            }
        }
    }
}

fn simple_suffix(cx: &dyn TypeContext, class: ClassId, outer: &Type) -> &'static str {
    let name = cx.class_name(class).as_str();
    let prefix = outer
        .class_id()
        .map(|o| cx.class_name(o).as_str().len() + 1)
        .unwrap_or(0);
    name.get(prefix..).unwrap_or(name)
}

fn type_erasure_identity(t: &Type) -> bool {
    match t {
        Type::Primitive(_) | Type::Null | Type::Void | Type::Error => true,
        Type::Class(c) => c.args.is_empty() && c.outer.is_none() && !c.union,
        Type::Array(e) => type_erasure_identity(e),
        _ => false,
    }
}

fn write_object_descriptor(cx: &dyn TypeContext, out: &mut String) {
    out.push('L');
    out.push_str(cx.class_name(cx.object_class()).as_str());
    out.push(';');
}

pub(crate) fn any_params(t: &Type) -> bool {
    matches!(t, Type::Class(c) if !c.args.is_empty() || c.outer.as_ref().is_some_and(any_params))
}

fn write_class_body(c: &ClassType, cx: &dyn TypeContext, out: &mut String) {
    let local = cx.generic_local(c);
    if let Some(Some(member_of)) = local {
        let outer_type = match &c.outer {
            Some(outer) => outer.clone(),
            None => Type::class(member_of),
        };
        if let Type::Class(outer) = &outer_type {
            write_class_body(outer, cx, out);
        }
        out.push('.');
        out.push_str(simple_suffix(cx, c.class, &outer_type));
        return write_type_args(c, cx, out);
    }
    match &c.outer {
        _ if local.is_some() => out.push_str(cx.class_name(c.class).as_str()),
        Some(outer_type @ Type::Class(outer)) if any_params(outer_type) => {
            write_class_body(outer, cx, out);
            out.push('.');
            out.push_str(simple_suffix(cx, c.class, outer_type));
        }
        _ => out.push_str(cx.class_name(c.class).as_str()),
    }
    write_type_args(c, cx, out);
}

fn write_type_args(c: &ClassType, cx: &dyn TypeContext, out: &mut String) {
    if !c.args.is_empty() {
        out.push('<');
        for arg in c.args.iter() {
            arg.write_signature(cx, out);
        }
        out.push('>');
    }
}

pub fn write_type_parameters(vars: &[TypeVarId], cx: &dyn TypeContext, out: &mut String) {
    if vars.is_empty() {
        return;
    }
    out.push('<');
    for &var in vars {
        let Some(info) = cx.type_var(var) else {
            continue;
        };
        out.push_str(info.name.as_str());
        out.push(':');
        if let Some(missing) = &info.missing_first_bound {
            out.push('L');
            out.push_str(missing.as_str());
            out.push(';');
        } else if let Some(bound) = &info.class_bound
            && !(info.no_first_bound && !info.interface_bounds.is_empty())
        {
            bound.write_signature(cx, out);
        }
        for bound in info.interface_bounds.iter() {
            out.push(':');
            bound.write_signature(cx, out);
        }
    }
    out.push('>');
}

pub fn method_descriptor(params: &[Type], ret: &Type, cx: &dyn TypeContext) -> String {
    let mut out = String::with_capacity(64);
    out.push('(');
    for p in params {
        p.write_descriptor(cx, &mut out);
    }
    out.push(')');
    ret.write_descriptor(cx, &mut out);
    out
}

pub fn display_list(types: &[Type], cx: &dyn TypeContext) -> String {
    let mut out = String::with_capacity(types.len().saturating_mul(16));
    for (i, t) in types.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        t.write_display(cx, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use merapi_span::Symbol;

    use super::{Type, TypeContext, TypeVarInfo, TypeVarOwner};
    use crate::ids::{ClassId, TypeVarId};

    struct Cyclic(Vec<TypeVarInfo>);

    impl TypeContext for Cyclic {
        fn class_name(&self, _: ClassId) -> Symbol {
            Symbol::intern("java/lang/Object")
        }

        fn type_var(&self, var: TypeVarId) -> Option<&TypeVarInfo> {
            self.0.get(var.index as usize)
        }

        fn object_class(&self) -> ClassId {
            ClassId(0)
        }
    }

    #[test]
    fn cyclic_bounds_erase_to_object() {
        let class = ClassId(1);
        let var = |index| TypeVarId { class, index };
        let info = |name: &str, bound: u32| TypeVarInfo {
            name: Symbol::intern(name),
            owner: TypeVarOwner::Class(class),
            class_bound: Some(Type::TypeVar(var(bound))),
            interface_bounds: Box::new([]),
            requires_identity: false,
            bound_diagnosed: false,
            no_first_bound: false,
            missing_first_bound: None,
        };
        let cx = Cyclic(vec![info("T", 1), info("U", 0)]);
        assert_eq!(Type::TypeVar(var(0)).erasure(&cx), Type::class(ClassId(0)));
        assert_eq!(
            Type::array(Type::TypeVar(var(1))).descriptor(&cx),
            "[Ljava/lang/Object;"
        );
    }

    #[test]
    fn cached_class_equals_empty_parameterized() {
        let class = ClassId::from_index(4_000_001);
        assert_eq!(
            Type::class(class),
            Type::parameterized(class, Vec::new(), None)
        );
    }

    #[test]
    fn class_cache_is_thread_safe() {
        let class = ClassId::from_index(4_000_000);
        let expected = Type::parameterized(class, Vec::new(), None);
        let results: Vec<bool> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| (0..1000).all(|_| Type::class(class) == expected)))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(results.into_iter().all(|ok| ok));
    }
}
