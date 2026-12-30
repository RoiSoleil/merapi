use std::cell::RefCell;
use std::rc::Rc;

use merapi_model::{ClassId, Flags, Model, Nesting, Type, TypeVarId, TypeVarOwner, Wildcard};
use merapi_span::{Symbol, TextSize};
use rustc_hash::FxHashMap;

use crate::annotate::{AValue, Compound, TypeTarget};
use crate::enter::Sources;
use crate::ir::ClassUnit;

pub const NONNULL: u8 = 1;
pub const NULLABLE: u8 = 2;
pub const MASK: u8 = 3;
pub const IMPLICIT: u8 = 32;
pub const NULLABLE_FIRST: u8 = 64;

pub const LOC_PARAMETER: u32 = 8;
pub const LOC_RETURN: u32 = 16;
pub const LOC_FIELD: u32 = 32;
pub const LOC_TYPE_ARGUMENT: u32 = 64;
pub const LOC_TYPE_PARAMETER: u32 = 128;
pub const LOC_TYPE_BOUND: u32 = 256;
pub const LOC_ARRAY_CONTENTS: u32 = 512;
pub const LOC_RECORD_COMPONENT: u32 = 1024;
pub const UNSPECIFIED: u32 = 2;
const TRUE_VALUE: u32 = LOC_PARAMETER | LOC_RETURN | LOC_FIELD | LOC_RECORD_COMPONENT;
const V2_DEFAULT: u32 = LOC_PARAMETER | LOC_RETURN | LOC_FIELD | LOC_TYPE_BOUND | LOC_TYPE_ARGUMENT;

#[derive(Clone, Debug, Default)]
pub struct NullOptions {
    pub nonnull: Vec<String>,
    pub nullable: Vec<String>,
    pub nonnull_by_default: Vec<String>,
    pub syntactic_fields: bool,
    pub external: std::sync::Arc<merapi_model::AnnotationFiles>,
    pub inherit: bool,
    pub pessimistic_free_type_variables: bool,
    pub missing_default_ignored: bool,
}

pub struct NullEnv<'a> {
    pub options: NullOptions,
    pub units: FxHashMap<ClassId, &'a ClassUnit>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NType {
    pub tag: u8,
    pub anno: Option<ClassId>,
    pub kind: NKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NKind {
    Prim(&'static str),
    Void,
    Class {
        class: ClassId,
        args: Vec<NType>,
        outer: Option<Box<NType>>,
    },
    Array(Box<NType>),
    Var(TypeVarId),
    Wildcard(u8, Option<Box<NType>>),
    Null,
    Other,
}

impl NType {
    pub fn plain(kind: NKind) -> NType {
        NType {
            tag: 0,
            anno: None,
            kind,
        }
    }

    pub fn other() -> NType {
        NType::plain(NKind::Other)
    }

    pub fn is_reference(&self) -> bool {
        !matches!(self.kind, NKind::Prim(_) | NKind::Void | NKind::Other)
    }

    pub fn accepts_default(&self) -> bool {
        matches!(self.kind, NKind::Class { .. } | NKind::Array(_))
    }

    pub fn has_null_annotations(&self) -> bool {
        if self.tag != 0 {
            return true;
        }
        match &self.kind {
            NKind::Class { args, outer, .. } => {
                args.iter().any(NType::has_null_annotations)
                    || outer.as_ref().is_some_and(|o| o.has_null_annotations())
            }
            NKind::Array(c) => c.has_null_annotations(),
            NKind::Wildcard(_, Some(b)) => b.has_null_annotations(),
            _ => false,
        }
    }

    pub fn dims(&self) -> usize {
        match &self.kind {
            NKind::Array(c) => 1 + c.dims(),
            _ => 0,
        }
    }

    pub fn with_tag(mut self, tag: u8) -> NType {
        self.tag = tag;
        self.anno = None;
        self
    }
}

#[derive(Clone)]
pub struct MethodNulls {
    pub params: Vec<NType>,
    pub ret: NType,
    pub varargs: bool,
    pub decl_tag: u8,
    pub param_decl_tags: Vec<u8>,
    pub owner: ClassId,
    pub type_params: Vec<TypeVarId>,
}

pub struct FieldNulls {
    pub ty: NType,
    pub decl_tag: u8,
    pub owner: ClassId,
}

pub struct Nulls<'a> {
    pub model: &'a Model,
    pub sources: &'a Sources,
    pub env: &'a NullEnv<'a>,
    pub mt: Option<&'a merapi_types::Types<'a>>,
    pub type_use: bool,
    pub nonnull_name: String,
    pub nullable_name: String,
    tags: RefCell<FxHashMap<ClassId, u8>>,
    methods: RefCell<MethodCache>,
    fields: RefCell<FieldCache>,
    class_defaults: RefCell<FxHashMap<ClassId, u32>>,
    var_defaults: RefCell<FxHashMap<TypeVarId, u8>>,
    external: RefCell<ExternalCache>,
    rendering: RefCell<Vec<(TypeVarId, u8)>>,
}

type MethodCache = FxHashMap<(ClassId, Symbol, Symbol), Option<Rc<MethodNulls>>>;
type FieldCache = FxHashMap<(ClassId, Symbol), Option<Rc<FieldNulls>>>;
type ExternalCache = FxHashMap<ClassId, Option<Rc<FxHashMap<String, String>>>>;

const TAG_NNBD: u8 = 4;

#[derive(Clone, Copy)]
enum Slot {
    Unset,
    Tag(u8, Option<ClassId>),
    Conflict,
}

type BoundAnnotation = (Vec<(u8, u8)>, u8, Option<ClassId>);

fn simple(name: &str) -> String {
    name.rsplit(['.', '/', '$'])
        .next()
        .unwrap_or(name)
        .to_string()
}

fn internal(name: &str) -> String {
    name.trim().replace('.', "/")
}

fn merge_null_tag(current: u8, next: u8) -> u8 {
    let a = current & MASK;
    let b = next & MASK;
    if a == MASK || b == MASK || (a != 0 && b != 0 && a != b) {
        0
    } else {
        a | b
    }
}

fn set_tag(nt: &mut NType, tag: u8, anno: Option<ClassId>) {
    let new = tag & MASK;
    if new == 0 || !nt.is_reference() {
        return;
    }
    if nt.tag & IMPLICIT != 0 || matches!(nt.kind, NKind::Var(_)) && nt.anno.is_none() {
        nt.tag &= !(MASK | IMPLICIT);
    }
    let existing = nt.tag & MASK;
    if existing == MASK || (existing != 0 && existing != new) {
        nt.tag &= !(MASK | IMPLICIT);
        return;
    }
    nt.tag |= new;
    if nt.anno.is_none() {
        nt.anno = anno;
    }
}

impl<'a> Nulls<'a> {
    pub fn new(
        model: &'a Model,
        sources: &'a Sources,
        env: &'a NullEnv<'a>,
        mt: Option<&'a merapi_types::Types<'a>>,
    ) -> Nulls<'a> {
        let nonnull_name = env
            .options
            .nonnull
            .first()
            .map(|s| simple(s))
            .unwrap_or_default();
        let nullable_name = env
            .options
            .nullable
            .first()
            .map(|s| simple(s))
            .unwrap_or_default();
        let mut n = Nulls {
            model,
            sources,
            env,
            mt,
            type_use: false,
            nonnull_name,
            nullable_name,
            tags: RefCell::default(),
            methods: RefCell::default(),
            fields: RefCell::default(),
            class_defaults: RefCell::default(),
            var_defaults: RefCell::default(),
            external: RefCell::default(),
            rendering: RefCell::default(),
        };
        n.type_use = n.uses_type_annotations();
        n
    }

    fn find_class(&self, name: &str) -> Option<ClassId> {
        let internal = internal(name);
        if let Some(c) = self.model.find(&internal) {
            return Some(c);
        }
        let mut parts: Vec<&str> = internal.split('/').collect();
        while parts.len() > 1 {
            let last = parts.pop()?;
            let candidate = format!("{}${}", parts.join("/"), last);
            if let Some(c) = self.model.find(&candidate) {
                return Some(c);
            }
            let _ = last;
        }
        None
    }

    fn uses_type_annotations(&self) -> bool {
        let type_use = |name: Option<&String>| -> Option<bool> {
            let c = self.find_class(name?)?;
            let info = self.model.complete(c).ok()?;
            Some(
                info.annotation_meta
                    .targets
                    .as_ref()
                    .is_some_and(|t| t.iter().any(|s| s.as_str() == "TYPE_USE")),
            )
        };
        let nullable = type_use(self.env.options.nullable.first());
        let nonnull = type_use(self.env.options.nonnull.first());
        match (nullable, nonnull) {
            (Some(a), Some(b)) => a && b,
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => false,
        }
    }

    pub fn anno_tag(&self, c: ClassId) -> u8 {
        if let Some(t) = self.tags.borrow().get(&c) {
            return *t;
        }
        let name = self.model.class_name(c).as_str().replace('$', "/");
        let matches = |list: &[String]| list.iter().any(|n| internal(n) == name);
        let tag = if matches(&self.env.options.nonnull) {
            NONNULL
        } else if matches(&self.env.options.nullable) {
            NULLABLE
        } else if matches(&self.env.options.nonnull_by_default) {
            TAG_NNBD
        } else {
            0
        };
        self.tags.borrow_mut().insert(c, tag);
        tag
    }

    fn desc_tag(&self, desc: &str) -> (u8, Option<ClassId>) {
        let name = desc
            .strip_prefix('L')
            .and_then(|d| d.strip_suffix(';'))
            .unwrap_or(desc);
        match self.model.find(name) {
            Some(c) => (self.anno_tag(c), Some(c)),
            None => {
                let dotted = name.replace(['/', '$'], "/");
                let matches = |list: &[String]| list.iter().any(|n| internal(n) == dotted);
                if matches(&self.env.options.nonnull) {
                    (NONNULL, None)
                } else if matches(&self.env.options.nullable) {
                    (NULLABLE, None)
                } else if matches(&self.env.options.nonnull_by_default) {
                    (TAG_NNBD, None)
                } else {
                    (0, None)
                }
            }
        }
    }

    fn type_args(&self, class: ClassId, args: &[Type]) -> Vec<NType> {
        let mut out: Vec<NType> = args.iter().map(|a| self.from_type(a)).collect();
        if self.type_use && out.iter().any(|a| matches!(a.kind, NKind::Wildcard(..))) {
            let params = self
                .model
                .complete(class)
                .map(|i| i.type_params.clone())
                .unwrap_or_default();
            for (a, p) in out.iter_mut().zip(params.iter()) {
                if matches!(a.kind, NKind::Wildcard(..)) {
                    let tag = self.var_default_tag(*p) & MASK;
                    if tag != 0 {
                        a.tag = tag | IMPLICIT;
                    }
                }
            }
        }
        out
    }

    pub fn from_type(&self, t: &Type) -> NType {
        let kind = match t {
            Type::Primitive(p) => NKind::Prim(p.keyword()),
            Type::Void => NKind::Void,
            Type::Class(ct) => NKind::Class {
                class: ct.class,
                args: self.type_args(ct.class, &ct.args),
                outer: ct
                    .outer
                    .as_ref()
                    .filter(|o| matches!(o, Type::Class(c) if !c.args.is_empty()))
                    .map(|o| Box::new(self.from_type(o))),
            },
            Type::Array(c) => NKind::Array(Box::new(self.from_type(c))),
            Type::TypeVar(v) => {
                let mut nt = NType::plain(NKind::Var(*v));
                nt.tag = self.var_default_tag(*v);
                return nt;
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => NKind::Wildcard(0, None),
                Wildcard::Extends(b) => NKind::Wildcard(1, Some(Box::new(self.from_type(b)))),
                Wildcard::Super(b) => NKind::Wildcard(2, Some(Box::new(self.from_type(b)))),
            },
            Type::Null => NKind::Null,
            Type::Captured(c) => match &c.wildcard {
                Wildcard::Unbounded => NKind::Wildcard(0, None),
                Wildcard::Extends(b) => NKind::Wildcard(1, Some(Box::new(self.from_type(b)))),
                Wildcard::Super(b) => NKind::Wildcard(2, Some(Box::new(self.from_type(b)))),
            },
            _ => NKind::Other,
        };
        NType::plain(kind)
    }

    pub fn inner_depth(&self, mut c: ClassId) -> usize {
        let mut depth = 0;
        while self.sources.has_outer_instance(self.model, c) {
            let Some(o) = self.sources.outer_class(self.model, c) else {
                break;
            };
            depth += 1;
            c = o;
            if depth > 64 {
                break;
            }
        }
        depth
    }

    pub fn place(&self, nt: &mut NType, path: &[(u8, u8)], tag: u8, anno: Option<ClassId>) {
        if tag & MASK == 0 {
            return;
        }
        if let NKind::Class { class, .. } = &nt.kind {
            let class = *class;
            let steps = path.iter().take_while(|p| p.0 == 1).count();
            let depth = self.inner_depth(class);
            if steps < depth {
                self.place_outer(nt, depth - steps, &path[steps..], tag, anno);
                return;
            }
            let rest = &path[steps.min(depth)..];
            match rest.first() {
                None => set_tag(nt, tag, anno),
                Some((3, i)) => {
                    if let NKind::Class { args, .. } = &mut nt.kind
                        && let Some(a) = args.get_mut(*i as usize)
                    {
                        self.place(a, &rest[1..], tag, anno);
                    }
                }
                _ => {}
            }
            return;
        }
        match path.first() {
            None => set_tag(nt, tag, anno),
            Some((0, _)) => {
                if let NKind::Array(c) = &mut nt.kind {
                    self.place(c, &path[1..], tag, anno);
                }
            }
            Some((2, _)) => {
                if let NKind::Wildcard(_, Some(b)) = &mut nt.kind {
                    self.place(b, &path[1..], tag, anno);
                }
            }
            _ => {}
        }
    }

    fn place_outer(
        &self,
        nt: &mut NType,
        up: usize,
        rest: &[(u8, u8)],
        tag: u8,
        anno: Option<ClassId>,
    ) {
        if up == 0 {
            match rest.first() {
                None => set_tag(nt, tag, anno),
                Some((3, i)) => {
                    if let NKind::Class { args, .. } = &mut nt.kind
                        && let Some(a) = args.get_mut(*i as usize)
                    {
                        self.place(a, &rest[1..], tag, anno);
                    }
                }
                _ => {}
            }
            return;
        }
        let NKind::Class { class, outer, .. } = &mut nt.kind else {
            return;
        };
        let Some(o) = self.sources.outer_class(self.model, *class) else {
            return;
        };
        let ob = outer.get_or_insert_with(|| {
            Box::new(NType::plain(NKind::Class {
                class: o,
                args: Vec::new(),
                outer: None,
            }))
        });
        self.place_outer(ob, up - 1, rest, tag, anno);
    }

    pub fn apply_nested_defaults(&self, nt: &mut NType, bits: u32) {
        if bits & (LOC_TYPE_ARGUMENT | LOC_ARRAY_CONTENTS | LOC_TYPE_BOUND) == 0
            || bits == UNSPECIFIED
        {
            return;
        }
        match &mut nt.kind {
            NKind::Class { args, outer, .. } => {
                for a in args.iter_mut() {
                    if bits & LOC_TYPE_ARGUMENT != 0 && a.accepts_default() && a.tag == 0 {
                        a.tag = NONNULL;
                    }
                    self.apply_nested_defaults(a, bits);
                }
                if let Some(o) = outer {
                    self.apply_nested_defaults(o, bits);
                }
            }
            NKind::Array(c) => {
                if bits & LOC_ARRAY_CONTENTS != 0 && c.accepts_default() && c.tag == 0 {
                    c.tag = NONNULL;
                }
                self.apply_nested_defaults(c, bits);
            }
            NKind::Wildcard(_, Some(b)) => {
                if bits & LOC_TYPE_BOUND != 0 && b.accepts_default() && b.tag == 0 {
                    b.tag = NONNULL;
                }
                self.apply_nested_defaults(b, bits);
            }
            _ => {}
        }
    }

    pub fn apply_defaults(&self, nt: &mut NType, bits: u32, location: u32) {
        if bits == UNSPECIFIED || bits == 0 {
            return;
        }
        self.apply_nested_defaults(nt, bits);
        if bits & location != 0 && nt.accepts_default() && nt.tag == 0 {
            nt.tag = NONNULL;
        }
    }

    fn default_from_compounds(&self, annos: &[Compound]) -> Option<u32> {
        let mut bits = None;
        for a in annos {
            if self.anno_tag(a.ty) != TAG_NNBD {
                continue;
            }
            let value = a
                .values
                .iter()
                .find(|(n, _)| n.as_str() == "value")
                .map(|(_, v)| v);
            let b = match value {
                Some(v) => avalue_bits(v),
                None => self.declared_default_bits(a.ty),
            };
            bits = Some(bits.unwrap_or(0) | b);
        }
        bits
    }

    fn default_from_summaries(&self, annos: &[merapi_model::AnnoSummary]) -> Option<u32> {
        let mut bits = None;
        for a in annos {
            let (tag, class) = self.desc_tag(a.ty.as_str());
            if tag != TAG_NNBD {
                continue;
            }
            let b = match &a.value {
                Some(names) if names.is_empty() => UNSPECIFIED,
                Some(names) => names.iter().fold(0, |b, n| b | location_bits(n.as_str())),
                None => class.map_or(TRUE_VALUE, |c| self.declared_default_bits(c)),
            };
            bits = Some(bits.unwrap_or(0) | b);
        }
        bits
    }

    fn declared_default_bits(&self, nnbd: ClassId) -> u32 {
        let Ok(info) = self.model.complete(nnbd) else {
            return TRUE_VALUE;
        };
        let index = info.methods.iter().position(|m| m.name.as_str() == "value");
        match index.map(|i| (i, &info.methods[i])) {
            Some((i, m)) if matches!(m.ret, Type::Array(_)) => {
                if let Some(t) = info.type_annos.as_ref()
                    && let Some(Some(names)) = t.method_defaults.get(i)
                {
                    return if names.is_empty() {
                        UNSPECIFIED
                    } else {
                        names.iter().fold(0, |b, n| b | location_bits(n.as_str()))
                    };
                }
                if let Some(u) = self.env.units.get(&nnbd)
                    && let Some(ma) = u
                        .annotations
                        .members
                        .iter()
                        .find(|ma| !ma.field && ma.name.as_str() == "value")
                    && let Some(d) = &ma.default
                {
                    return avalue_bits(d);
                }
                V2_DEFAULT
            }
            _ => TRUE_VALUE,
        }
    }

    fn external_annotation(&self, owner: ClassId, key: &str) -> Option<String> {
        if !self.env.options.external.configured() {
            return None;
        }
        if let Some(e) = self.external.borrow().get(&owner) {
            return e.as_ref().and_then(|m| m.get(key).cloned());
        }
        let name = self.model.class_name(owner);
        let index = self.sources.class_index(owner);
        let file = index.map(|i| self.sources.classes()[i].file);
        let text = match file.is_some_and(|f| f >= self.sources.options.explicit_files) {
            true => None,
            false => {
                let files = &self.env.options.external;
                files.read(name.as_str(), file.is_some())
            }
        };
        let parsed = text.and_then(|text| parse_external(&text, name.as_str()).map(Rc::new));
        let found = parsed.as_ref().and_then(|m| m.get(key).cloned());
        self.external.borrow_mut().insert(owner, parsed);
        found
    }

    fn var_declared_tag(&self, v: TypeVarId) -> u8 {
        self.var_annotation_tag(v, None)
    }

    fn var_annotation_tag(&self, v: TypeVarId, bound: Option<u8>) -> u8 {
        let mut tag = 0u8;
        let (class_target, method_target) = match bound {
            None => (0x00, 0x01),
            Some(_) => (0x11, 0x12),
        };
        let sub = bound.unwrap_or(0);
        match self.model.type_var_info(v).map(|i| i.owner) {
            Some(TypeVarOwner::Class(c)) => {
                let Ok(info) = self.model.complete(c) else {
                    return 0;
                };
                let Some(index) = info.type_params.iter().position(|p| *p == v) else {
                    return 0;
                };
                let target = match bound {
                    None => TypeTarget::ClassTypeParameter(index as u8),
                    Some(b) => TypeTarget::ClassTypeParameterBound(index as u8, b),
                };
                match self.env.units.get(&c) {
                    Some(u) => {
                        for tc in &u.annotations.class_types {
                            if tc.target == target && tc.path.is_empty() {
                                tag |= self.anno_tag(tc.anno.ty) & MASK;
                            }
                        }
                    }
                    None => {
                        for e in info.type_annos.iter().flat_map(|t| t.class.iter()) {
                            if e.target == class_target
                                && e.index as usize == index
                                && (bound.is_none() || e.sub == sub)
                                && e.path.is_empty()
                            {
                                tag |= self.desc_tag(e.ty.as_str()).0 & MASK;
                            }
                        }
                    }
                }
            }
            Some(TypeVarOwner::Method(m)) => {
                let Some(minfo) = self.model.method(m) else {
                    return 0;
                };
                let Some(index) = minfo.type_params.iter().position(|p| *p == v) else {
                    return 0;
                };
                let target = match bound {
                    None => TypeTarget::MethodTypeParameter(index as u8),
                    Some(b) => TypeTarget::MethodTypeParameterBound(index as u8, b),
                };
                match self.env.units.get(&m.class) {
                    Some(u) => {
                        for ma in u.annotations.members.iter().filter(|ma| {
                            !ma.field && ma.name == minfo.name && ma.descriptor == minfo.descriptor
                        }) {
                            for tc in &ma.types {
                                if tc.target == target && tc.path.is_empty() {
                                    tag |= self.anno_tag(tc.anno.ty) & MASK;
                                }
                            }
                        }
                    }
                    None => {
                        let info = self.model.complete(m.class).ok();
                        let entries = info
                            .as_ref()
                            .and_then(|i| i.type_annos.as_ref())
                            .and_then(|t| t.methods.get(m.index as usize));
                        for e in entries.iter().flat_map(|e| e.iter()) {
                            if e.target == method_target
                                && e.index as usize == index
                                && (bound.is_none() || e.sub == sub)
                                && e.path.is_empty()
                            {
                                tag |= self.desc_tag(e.ty.as_str()).0 & MASK;
                            }
                        }
                    }
                }
            }
            None => {}
        }
        if tag == MASK { 0 } else { tag }
    }

    fn var_bound_annotations(&self, v: TypeVarId, sub: u8) -> Vec<BoundAnnotation> {
        let mut out = Vec::new();
        match self.model.type_var_info(v).map(|i| i.owner) {
            Some(TypeVarOwner::Class(c)) => {
                let Ok(info) = self.model.complete(c) else {
                    return out;
                };
                let Some(index) = info.type_params.iter().position(|p| *p == v) else {
                    return out;
                };
                match self.env.units.get(&c) {
                    Some(u) => {
                        for tc in &u.annotations.class_types {
                            if tc.target == TypeTarget::ClassTypeParameterBound(index as u8, sub) {
                                let tag = self.anno_tag(tc.anno.ty) & MASK;
                                out.push((tc.path.clone(), tag, Some(tc.anno.ty)));
                            }
                        }
                    }
                    None => {
                        for e in info.type_annos.iter().flat_map(|t| t.class.iter()) {
                            if e.target == 0x11 && e.index as usize == index && e.sub == sub {
                                let (tag, anno) = self.desc_tag(e.ty.as_str());
                                out.push((e.path.to_vec(), tag & MASK, anno));
                            }
                        }
                    }
                }
            }
            Some(TypeVarOwner::Method(m)) => {
                let Some(minfo) = self.model.method(m) else {
                    return out;
                };
                let Some(index) = minfo.type_params.iter().position(|p| *p == v) else {
                    return out;
                };
                match self.env.units.get(&m.class) {
                    Some(u) => {
                        for ma in u.annotations.members.iter().filter(|ma| {
                            !ma.field && ma.name == minfo.name && ma.descriptor == minfo.descriptor
                        }) {
                            for tc in &ma.types {
                                if tc.target
                                    == TypeTarget::MethodTypeParameterBound(index as u8, sub)
                                {
                                    let tag = self.anno_tag(tc.anno.ty) & MASK;
                                    out.push((tc.path.clone(), tag, Some(tc.anno.ty)));
                                }
                            }
                        }
                    }
                    None => {
                        let info = self.model.complete(m.class).ok();
                        let entries = info
                            .as_ref()
                            .and_then(|i| i.type_annos.as_ref())
                            .and_then(|t| t.methods.get(m.index as usize));
                        for e in entries.iter().flat_map(|e| e.iter()) {
                            if e.target == 0x12 && e.index as usize == index && e.sub == sub {
                                let (tag, anno) = self.desc_tag(e.ty.as_str());
                                out.push((e.path.to_vec(), tag & MASK, anno));
                            }
                        }
                    }
                }
            }
            None => {}
        }
        out
    }

    fn var_owner_default(&self, v: TypeVarId) -> u32 {
        match self.model.type_var_info(v).map(|i| i.owner) {
            Some(TypeVarOwner::Class(c)) => self.class_default(c),
            Some(TypeVarOwner::Method(m)) => match self.model.method(m) {
                Some(info) => self.method_default(m.class, info.name, info.descriptor),
                None => 0,
            },
            None => 0,
        }
    }

    pub fn var_bounds(&self, v: TypeVarId) -> (Option<NType>, Vec<NType>) {
        let Some(info) = self.model.type_var_info(v) else {
            return (None, Vec::new());
        };
        let bits = self.var_owner_default(v);
        let object = self.model.object_class();
        let build = |t: &Type, sub: u8| -> NType {
            let mut nt = self.from_type(t);
            for (path, tag, anno) in self.var_bound_annotations(v, sub) {
                self.place(&mut nt, &path, tag, anno);
            }
            if bits != UNSPECIFIED {
                let is_object = matches!(&nt.kind, NKind::Class { class, .. } if *class == object);
                if bits & LOC_TYPE_BOUND != 0 && nt.accepts_default() && nt.tag == 0 && !is_object {
                    nt.tag = NONNULL;
                }
                self.apply_nested_defaults(&mut nt, bits);
            }
            nt
        };
        let class_bound = info.class_bound.as_ref().map(|b| build(b, 0));
        let interfaces = info
            .interface_bounds
            .iter()
            .enumerate()
            .map(|(j, b)| build(b, j as u8 + 1))
            .collect();
        (class_bound, interfaces)
    }

    fn var_binary(&self, v: TypeVarId) -> bool {
        let owner = match self.model.type_var_info(v).map(|i| i.owner) {
            Some(TypeVarOwner::Class(c)) => c,
            Some(TypeVarOwner::Method(m)) => m.class,
            None => return false,
        };
        !self.env.units.contains_key(&owner)
    }

    fn var_explicit_bound(&self, v: TypeVarId) -> bool {
        use merapi_syntax::ast::AstNode;
        let Some(info) = self.model.type_var_info(v) else {
            return false;
        };
        let params = match info.owner {
            TypeVarOwner::Class(c) => {
                let Some(index) = self.sources.class_index(c) else {
                    return false;
                };
                let Some(tps) = self.sources.decl_type_params(index) else {
                    return false;
                };
                tps.syntax().clone()
            }
            TypeVarOwner::Method(m) => {
                let (Some(minfo), Some(u)) = (self.model.method(m), self.env.units.get(&m.class))
                else {
                    return false;
                };
                let Some(pos) = u
                    .methods
                    .iter()
                    .find(|mu| mu.name == minfo.name && mu.descriptor == minfo.descriptor)
                    .map(|mu| mu.pos)
                else {
                    return false;
                };
                let Some(node) = self
                    .sources
                    .class_index(m.class)
                    .and_then(|i| self.sources.class_node(i))
                else {
                    return false;
                };
                let decl = node.descendants().find(|d| {
                    matches!(
                        d.kind(),
                        merapi_syntax::SyntaxKind::METHOD_DECL
                            | merapi_syntax::SyntaxKind::CONSTRUCTOR_DECL
                    ) && d
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .find(|t| t.kind() == merapi_syntax::SyntaxKind::IDENT)
                        .is_some_and(|t| t.text_range().start() == pos)
                });
                let Some(tps) = decl.and_then(|d| {
                    d.children()
                        .find(|c| c.kind() == merapi_syntax::SyntaxKind::TYPE_PARAMETERS)
                }) else {
                    return false;
                };
                tps
            }
        };
        params
            .children()
            .filter(|c| c.kind() == merapi_syntax::SyntaxKind::TYPE_PARAMETER)
            .find(|c| {
                c.children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == merapi_syntax::SyntaxKind::IDENT)
                    .is_some_and(|t| t.text() == info.name.as_str())
            })
            .is_some_and(|c| {
                c.children()
                    .any(|e| e.kind() == merapi_syntax::SyntaxKind::TYPE_BOUND)
            })
    }

    pub fn var_tag(&self, v: TypeVarId) -> u8 {
        self.var_default_tag(v)
    }

    pub fn is_object(&self, nt: &NType) -> bool {
        matches!(&nt.kind, NKind::Class { class, .. } if *class == self.model.object_class())
    }

    pub fn is_interface(&self, nt: &NType) -> bool {
        match &nt.kind {
            NKind::Class { class, .. } => self
                .model
                .complete(*class)
                .is_ok_and(|i| i.flags.contains(Flags::INTERFACE)),
            _ => false,
        }
    }

    fn var_bound_non_null(&self, v: TypeVarId, bits: u32) -> bool {
        let Some(info) = self.model.type_var_info(v) else {
            return false;
        };
        let object = self.model.object_class();
        let class_bound = info.class_bound.iter().map(|b| (0u8, b));
        let interface_bounds = info
            .interface_bounds
            .iter()
            .enumerate()
            .map(|(j, b)| (j as u8 + 1, b));
        for (sub, b) in class_bound.chain(interface_bounds) {
            let mut tag = self.var_annotation_tag(v, Some(sub));
            if tag == 0 {
                tag = match b {
                    Type::Class(ct) if ct.class == object => 0,
                    Type::Class(_) if bits & LOC_TYPE_BOUND != 0 => NONNULL,
                    Type::TypeVar(w) if *w != v => self.var_default_tag(*w) & MASK,
                    _ => 0,
                };
            }
            if tag == NONNULL {
                return true;
            }
        }
        false
    }

    fn var_default_tag(&self, v: TypeVarId) -> u8 {
        if !self.type_use {
            return 0;
        }
        if let Some(t) = self.var_defaults.borrow().get(&v) {
            return *t;
        }
        let bits = match self.model.type_var_info(v).map(|i| i.owner) {
            Some(TypeVarOwner::Class(c)) => self.class_default(c),
            Some(TypeVarOwner::Method(m)) => match self.model.method(m) {
                Some(info) => self.method_default(m.class, info.name, info.descriptor),
                None => 0,
            },
            None => 0,
        };
        self.var_defaults.borrow_mut().insert(v, 0);
        let declared = self.var_declared_tag(v);
        let tag = if declared != 0 {
            declared
        } else if bits & LOC_TYPE_PARAMETER != 0 {
            NONNULL
        } else if self.var_bound_non_null(v, bits) {
            NONNULL | IMPLICIT
        } else {
            0
        };
        self.var_defaults.borrow_mut().insert(v, tag);
        tag
    }

    pub fn class_default(&self, c: ClassId) -> u32 {
        if let Some(b) = self.class_defaults.borrow().get(&c) {
            return *b;
        }
        let own = self.class_default_own(c);
        let bits = match own {
            Some(b) => b,
            None => match self.enclosing_default(c) {
                Some(b) => b,
                None => self.package_default(c),
            },
        };
        self.class_defaults.borrow_mut().insert(c, bits);
        bits
    }

    pub(super) fn class_default_own(&self, c: ClassId) -> Option<u32> {
        match self.env.units.get(&c) {
            Some(u) => self.default_from_compounds(&u.annotations.class),
            None => self
                .model
                .complete(c)
                .ok()
                .and_then(|i| i.type_annos.as_ref())
                .and_then(|t| self.default_from_summaries(&t.class_annos)),
        }
    }

    pub(super) fn is_nnbd(&self, c: ClassId) -> bool {
        self.anno_tag(c) == TAG_NNBD
    }

    fn declaration_default(&self, c: ClassId, enclosing: ClassId) -> Option<u32> {
        use merapi_syntax::SyntaxKind::*;
        let index = self.sources.class_index(c)?;
        let node = self.sources.class_node(index)?;
        let unit = self.env.units.get(&enclosing)?;
        for a in node.ancestors().skip(1) {
            match a.kind() {
                LOCAL_VAR_DECL | FIELD_DECL => {
                    let range = a.text_range();
                    let name = a
                        .children()
                        .filter(|d| d.kind() == VARIABLE_DECLARATOR)
                        .find(|d| d.text_range().contains_range(node.text_range()))
                        .and_then(|d| {
                            d.children_with_tokens()
                                .filter_map(|e| e.into_token())
                                .find(|t| t.kind() == IDENT)
                        })?;
                    let sym = Symbol::intern(name.text());
                    let found = if a.kind() == FIELD_DECL {
                        self.field_default(enclosing, sym)
                    } else {
                        let inits = unit.initializers.iter().flat_map(|i| match i {
                            crate::ir::Initializer::Field { locals, .. }
                            | crate::ir::Initializer::Block { locals, .. } => locals.iter(),
                        });
                        unit.methods
                            .iter()
                            .flat_map(|m| m.locals.iter())
                            .chain(inits)
                            .find(|l| l.name == sym && range.contains(l.pos))
                            .and_then(|l| self.local_default(&l.decl_annos))
                    };
                    if found.is_some() {
                        return found;
                    }
                }
                METHOD_DECL | CONSTRUCTOR_DECL | CLASS_BODY | ENUM_BODY => return None,
                _ => {}
            }
        }
        None
    }

    fn enclosing_default(&self, c: ClassId) -> Option<u32> {
        let info = self.model.complete(c).ok()?;
        match info.nesting {
            Nesting::TopLevel => None,
            Nesting::Member { outer } => Some(self.class_default(outer)),
            Nesting::Local { enclosing } | Nesting::Anonymous { enclosing } => {
                if let Some(d) = self.declaration_default(c, enclosing) {
                    return Some(d);
                }
                if let Some(em) = info.enclosing_method
                    && let Some((name, desc)) = em.method
                    && let Some(m) = self.method_default_own(enclosing, name, desc)
                {
                    return Some(m);
                }
                Some(self.class_default(enclosing))
            }
        }
    }

    pub(super) fn package_default(&self, c: ClassId) -> u32 {
        let pkg = self.model.package_name(self.model.class_package(c));
        let name = if pkg.as_str().is_empty() {
            "package-info".to_string()
        } else {
            format!("{}/package-info", pkg.as_str())
        };
        let Some(p) = self.model.find(&name) else {
            return 0;
        };
        if p == c {
            return 0;
        }
        match self.env.units.get(&p) {
            Some(u) => self
                .default_from_compounds(&u.annotations.class)
                .unwrap_or(0),
            None => self
                .model
                .complete(p)
                .ok()
                .and_then(|i| i.type_annos.as_ref())
                .and_then(|t| self.default_from_summaries(&t.class_annos))
                .unwrap_or(0),
        }
    }

    pub(super) fn method_default_own(&self, c: ClassId, name: Symbol, desc: Symbol) -> Option<u32> {
        match self.env.units.get(&c) {
            Some(u) => {
                let ma = u
                    .annotations
                    .members
                    .iter()
                    .find(|m| !m.field && m.name == name && m.descriptor == desc)?;
                self.default_from_compounds(&ma.decl)
            }
            None => {
                let info = self.model.complete(c).ok()?;
                let idx = info
                    .methods
                    .iter()
                    .position(|m| m.name == name && m.descriptor == desc)?;
                let t = info.type_annos.as_ref()?;
                self.default_from_summaries(t.method_annos.get(idx)?)
            }
        }
    }

    pub(super) fn param_default_own(
        &self,
        c: ClassId,
        name: Symbol,
        desc: Symbol,
        i: usize,
    ) -> Option<u32> {
        match self.env.units.get(&c) {
            Some(u) => {
                let ma = u
                    .annotations
                    .members
                    .iter()
                    .find(|m| !m.field && m.name == name && m.descriptor == desc)?;
                self.default_from_compounds(ma.params.get(i)?)
            }
            None => {
                let info = self.model.complete(c).ok()?;
                let idx = info
                    .methods
                    .iter()
                    .position(|m| m.name == name && m.descriptor == desc)?;
                let t = info.type_annos.as_ref()?;
                self.default_from_summaries(t.param_annos.get(idx)?.get(i)?)
            }
        }
    }

    pub fn param_default(&self, c: ClassId, name: Symbol, desc: Symbol, i: usize) -> u32 {
        self.param_default_own(c, name, desc, i)
            .unwrap_or_else(|| self.method_default(c, name, desc))
    }

    pub fn method_default(&self, c: ClassId, name: Symbol, desc: Symbol) -> u32 {
        self.method_default_own(c, name, desc)
            .unwrap_or_else(|| self.class_default(c))
    }

    pub fn var_reaches(&self, from: TypeVarId, to: TypeVarId) -> bool {
        let mut seen = Vec::new();
        let mut stack = vec![from];
        while let Some(v) = stack.pop() {
            if v == to {
                return true;
            }
            if seen.contains(&v) {
                continue;
            }
            seen.push(v);
            if let Some(info) = self.model.type_var_info(v) {
                for b in info.class_bound.iter().chain(info.interface_bounds.iter()) {
                    if let Type::TypeVar(w) = b {
                        stack.push(*w);
                    }
                }
            }
        }
        false
    }

    fn type_roots(&self, t: &Type, out: &mut Vec<ClassId>) {
        match t {
            Type::Class(ct) => out.push(ct.class),
            Type::TypeVar(v) => {
                if let Some(info) = self.model.type_var_info(*v) {
                    for b in info.class_bound.iter().chain(info.interface_bounds.iter()) {
                        self.type_roots(b, out);
                    }
                }
            }
            Type::Intersection(i) => {
                for c in i.components.iter() {
                    self.type_roots(c, out);
                }
            }
            _ => {}
        }
    }

    fn is_subclass(&self, sub: ClassId, sup: ClassId) -> bool {
        let mut seen = Vec::new();
        let mut stack = vec![sub];
        while let Some(c) = stack.pop() {
            if c == sup {
                return true;
            }
            if seen.contains(&c) {
                continue;
            }
            seen.push(c);
            if let Ok(info) = self.model.complete(c) {
                for t in info.superclass.iter().chain(info.interfaces.iter()) {
                    if let Type::Class(ct) = t {
                        stack.push(ct.class);
                    }
                }
            }
        }
        false
    }

    pub fn merged_method(
        &self,
        receiver: &Type,
        name: Symbol,
        desc: Symbol,
        current: &Rc<MethodNulls>,
    ) -> Rc<MethodNulls> {
        if !self.type_use {
            return current.clone();
        }
        let mut roots = Vec::new();
        self.type_roots(receiver, &mut roots);
        let Some(params_end) = desc.as_str().find(')') else {
            return current.clone();
        };
        let params_part = &desc.as_str()[..=params_end];
        let mut found: Vec<(ClassId, Symbol)> = Vec::new();
        let mut seen = Vec::new();
        let mut stack = roots;
        stack.reverse();
        while let Some(c) = stack.pop() {
            if seen.contains(&c) {
                continue;
            }
            seen.push(c);
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            if let Some(m) = info
                .methods
                .iter()
                .find(|m| m.name == name && m.descriptor.as_str().starts_with(params_part))
            {
                if !m.flags.contains(Flags::ABSTRACT) {
                    return current.clone();
                }
                found.push((c, m.descriptor));
                continue;
            }
            for t in info.superclass.iter().chain(info.interfaces.iter()).rev() {
                if let Type::Class(ct) = t {
                    stack.push(ct.class);
                }
            }
        }
        let maximal: Vec<(ClassId, Symbol)> = found
            .iter()
            .filter(|(a, _)| {
                !found
                    .iter()
                    .any(|(b, _)| b != a && self.is_subclass(*b, *a))
            })
            .cloned()
            .collect();
        if maximal.len() < 2 {
            return current.clone();
        }
        let mut merged = (**current).clone();
        for (c, d) in maximal {
            let Some(other) = self.method(c, name, d) else {
                continue;
            };
            let (a, b) = (merged.ret.tag & MASK, other.ret.tag & MASK);
            if a != b && (b & NONNULL != 0 || a & NULLABLE != 0) {
                merged.ret.tag = (merged.ret.tag & !MASK) | b;
                merged.ret.anno = other.ret.anno;
            }
            for (p, q) in merged.params.iter_mut().zip(other.params.iter()) {
                let (a, b) = (p.tag & MASK, q.tag & MASK);
                if a != b && (b == NULLABLE || a == NONNULL) {
                    p.tag = (p.tag & !MASK) | b;
                    p.anno = q.anno;
                }
            }
        }
        Rc::new(merged)
    }

    pub fn method(&self, c: ClassId, name: Symbol, desc: Symbol) -> Option<Rc<MethodNulls>> {
        let key = (c, name, desc);
        if let Some(m) = self.methods.borrow().get(&key) {
            return m.clone();
        }
        let m = self.compute_method(c, name, desc).map(Rc::new);
        self.methods.borrow_mut().insert(key, m.clone());
        m
    }

    fn inherited_constructor(
        &self,
        sup: ClassId,
        name: Symbol,
        desc: Symbol,
    ) -> Option<Rc<MethodNulls>> {
        let own = param_descriptors(desc.as_str());
        let ids = self.model.methods_named(sup, name.as_str()).ok()?;
        let mut best: Option<(usize, Symbol)> = None;
        for id in ids {
            if id.class != sup {
                continue;
            }
            let Some(m) = self.model.method(id) else {
                continue;
            };
            let inner = param_descriptors(m.descriptor.as_str());
            if own.ends_with(&inner) && best.is_none_or(|(l, _)| inner.len() > l) {
                best = Some((inner.len(), m.descriptor));
            }
        }
        self.method(sup, name, best?.1)
    }

    fn find_declaring_method(
        &self,
        c: ClassId,
        name: Symbol,
        desc: Symbol,
    ) -> Option<(ClassId, usize)> {
        let ids = self.model.methods_named(c, name.as_str()).ok()?;
        for id in ids {
            if let Some(m) = self.model.method(id)
                && m.descriptor == desc
            {
                return Some((id.class, id.index as usize));
            }
        }
        None
    }

    fn compute_method(&self, c: ClassId, name: Symbol, desc: Symbol) -> Option<MethodNulls> {
        self.compute_method_with(c, name, desc, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn inherit_slots(
        &self,
        owner: ClassId,
        index: usize,
        type_params: &[TypeVarId],
        (ret, decl_tag): (&NType, u8),
        (params, param_decl_tags): (&[NType], &[u8]),
        bits: u32,
        param_bits: &[u32],
    ) -> Vec<Slot> {
        let mut slots = vec![Slot::Unset; params.len() + 1];
        let id = merapi_model::MethodId {
            class: owner,
            index: index as u32,
        };
        let supers = super::nulloverride::overridden(self, owner, id);
        if supers.is_empty() {
            return slots;
        }
        let tag_of = |nt: &NType, decl: u8| -> u8 {
            if self.type_use {
                self.top_nullness(nt)
            } else {
                decl & MASK
            }
        };
        let mut ret_state = tag_of(ret, decl_tag);
        let mut states: Vec<u8> = params
            .iter()
            .enumerate()
            .map(|(i, p)| tag_of(p, param_decl_tags.get(i).copied().unwrap_or(0)))
            .collect();
        let record = |slot: &mut Slot, tag: u8, anno: Option<ClassId>| {
            *slot = match *slot {
                Slot::Unset => Slot::Tag(tag, anno),
                Slot::Tag(t, _) if t != tag => Slot::Conflict,
                other => other,
            };
        };
        for (sup, si) in supers.into_iter().rev() {
            let Some((_, inh, inh_ret, inh_params)) =
                super::nulloverride::inherited_view(self, owner, type_params, sup, si)
            else {
                continue;
            };
            if ret.is_reference() && ret_state == 0 {
                let t = tag_of(&inh_ret, inh.decl_tag);
                if t != 0 {
                    record(&mut slots[0], t, inh_ret.anno);
                } else if bits != UNSPECIFIED
                    && bits & LOC_RETURN != 0
                    && (!self.type_use || ret.accepts_default())
                {
                    ret_state = NONNULL;
                }
            }
            for (i, p) in params.iter().enumerate() {
                if !p.is_reference() || states[i] != 0 {
                    continue;
                }
                let Some(ip) = inh_params.get(i) else {
                    continue;
                };
                let t = tag_of(ip, inh.param_decl_tags.get(i).copied().unwrap_or(0));
                if t != 0 {
                    record(&mut slots[i + 1], t, ip.anno);
                    continue;
                }
                let pb = param_bits.get(i).copied().unwrap_or(0);
                if pb != UNSPECIFIED
                    && pb & LOC_PARAMETER != 0
                    && (!self.type_use || p.accepts_default())
                {
                    states[i] = NONNULL;
                }
            }
        }
        slots
    }

    pub fn top_nullness(&self, nt: &NType) -> u8 {
        let tag = nt.tag & MASK;
        if tag != 0 {
            return tag;
        }
        match nt.kind {
            NKind::Var(v) if self.type_use => self.var_tag(v) & NONNULL,
            _ => 0,
        }
    }

    pub fn method_explicit(&self, c: ClassId, name: Symbol, desc: Symbol) -> Option<MethodNulls> {
        self.compute_method_with(c, name, desc, false)
    }

    fn compute_method_with(
        &self,
        c: ClassId,
        name: Symbol,
        desc: Symbol,
        defaults: bool,
    ) -> Option<MethodNulls> {
        let (owner, index) = self.find_declaring_method(c, name, desc)?;
        let info = self.model.complete(owner).ok()?;
        let m = info.methods.get(index)?;
        if m.is_constructor()
            && matches!(info.nesting, Nesting::Anonymous { .. })
            && let Some(Type::Class(sup)) = &info.superclass
            && let Some(inherited) = self.inherited_constructor(sup.class, name, desc)
        {
            let extra = m.params.len().saturating_sub(inherited.params.len());
            let mut params: Vec<NType> = m.params[..extra]
                .iter()
                .map(|p| self.from_type(p))
                .collect();
            params.extend(inherited.params.iter().cloned());
            let mut param_decl_tags = vec![0u8; extra];
            param_decl_tags.extend(inherited.param_decl_tags.iter().copied());
            return Some(MethodNulls {
                params,
                ret: self.from_type(&m.ret),
                varargs: inherited.varargs,
                decl_tag: 0,
                param_decl_tags,
                owner,
                type_params: Vec::new(),
            });
        }
        let mut params: Vec<NType> = m.params.iter().map(|p| self.from_type(p)).collect();
        let mut ret = self.from_type(&m.ret);
        let mut decl_tag = 0u8;
        let mut param_decl_tags = vec![0u8; params.len()];
        match self.env.units.get(&owner) {
            Some(u) => {
                if let Some(ma) = u
                    .annotations
                    .members
                    .iter()
                    .find(|ma| !ma.field && ma.name == name && ma.descriptor == desc)
                {
                    for tc in &ma.types {
                        let tag = self.anno_tag(tc.anno.ty);
                        match tc.target {
                            TypeTarget::Return => {
                                self.place(&mut ret, &tc.path, tag, Some(tc.anno.ty))
                            }
                            TypeTarget::Parameter(i) => {
                                if let Some(p) = params.get_mut(i as usize) {
                                    self.place(p, &tc.path, tag, Some(tc.anno.ty));
                                }
                            }
                            _ => {}
                        }
                    }
                    for a in &ma.decl {
                        decl_tag = merge_null_tag(decl_tag, self.anno_tag(a.ty));
                    }
                    for (i, ps) in ma.params.iter().enumerate() {
                        if let Some(t) = param_decl_tags.get_mut(i) {
                            for a in ps {
                                *t = merge_null_tag(*t, self.anno_tag(a.ty));
                            }
                        }
                    }
                }
            }
            None => {
                if let Some(t) = info.type_annos.as_ref()
                    && let Some(entries) = t.methods.get(index)
                {
                    for e in entries.iter() {
                        let (tag, anno) = self.desc_tag(e.ty.as_str());
                        match e.target {
                            0x14 => self.place(&mut ret, &e.path, tag, anno),
                            0x16 => {
                                if let Some(p) = params.get_mut(e.index as usize) {
                                    self.place(p, &e.path, tag, anno);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                for a in m.annotation_types.iter() {
                    decl_tag = merge_null_tag(decl_tag, self.desc_tag(a.as_str()).0);
                }
                for (i, ps) in m.parameter_annotation_types.iter().enumerate() {
                    if let Some(t) = param_decl_tags.get_mut(i) {
                        for a in ps.iter() {
                            *t = merge_null_tag(*t, self.desc_tag(a.as_str()).0);
                        }
                    }
                }
            }
        }
        let mut has_external = false;
        if self.env.options.external.configured() {
            let raw = if m.generic_signature || self.env.units.contains_key(&owner) {
                self.model.method_signature(m)
            } else {
                m.descriptor.as_str().to_string()
            };
            if let Some(sig) = self.external_annotation(owner, &format!("{}{raw}", name.as_str())) {
                has_external = true;
                external_method(&sig, &mut params, &mut ret);
                if !self.type_use {
                    decl_tag |= ret.tag & MASK;
                    for (t, p) in param_decl_tags.iter_mut().zip(params.iter()) {
                        *t |= p.tag & MASK;
                    }
                }
            }
        }
        if !has_external
            && !self.env.units.contains_key(&owner)
            && self.model.class_name(owner).as_str() == "java/util/Objects"
            && name.as_str() == "requireNonNull"
            && matches!(
                desc.as_str(),
                "(Ljava/lang/Object;)Ljava/lang/Object;"
                    | "(Ljava/lang/Object;Ljava/lang/String;)Ljava/lang/Object;"
            )
        {
            ret.tag = NONNULL;
            for p in params.iter_mut() {
                p.tag = NULLABLE;
            }
            if !self.type_use {
                decl_tag = NONNULL;
                for t in param_decl_tags.iter_mut() {
                    *t = NULLABLE;
                }
            }
            return Some(MethodNulls {
                params,
                ret,
                varargs: false,
                decl_tag,
                param_decl_tags,
                owner,
                type_params: m.type_params.to_vec(),
            });
        }
        if info.flags.contains(Flags::ENUM)
            && ((name.as_str() == "valueOf"
                && m.params.len() == 1
                && desc.as_str().starts_with("(Ljava/lang/String;)"))
                || (name.as_str() == "values"
                    && m.params.is_empty()
                    && desc.as_str().starts_with("()[")))
        {
            if self.type_use {
                ret.tag = NONNULL;
                if let NKind::Array(c) = &mut ret.kind {
                    c.tag = NONNULL;
                }
            } else {
                ret.tag |= NONNULL;
                decl_tag = NONNULL;
            }
            return Some(MethodNulls {
                params,
                ret,
                varargs: false,
                decl_tag,
                param_decl_tags,
                owner,
                type_params: Vec::new(),
            });
        }
        let binary = !self.env.units.contains_key(&owner);
        if self.type_use && binary {
            if ret.is_reference() && ret.tag & MASK == 0 {
                ret.tag = decl_tag;
            }
            for (p, t) in params.iter_mut().zip(&param_decl_tags) {
                if p.is_reference() && p.tag & MASK == 0 {
                    p.tag = *t;
                }
            }
        } else if !self.type_use {
            if ret.is_reference() {
                ret.tag |= decl_tag;
            }
            for (p, t) in params.iter_mut().zip(&param_decl_tags) {
                if p.is_reference() {
                    p.tag |= *t;
                }
            }
        }
        let compact = m.is_constructor()
            && self.env.units.contains_key(&owner)
            && !m.parameters.is_empty()
            && m.parameters
                .iter()
                .all(|p| p.flags.contains(Flags::MANDATED));
        if compact {
            for (i, p) in params.iter_mut().enumerate() {
                if let Some(pname) = m.parameters.get(i).and_then(|pi| pi.name)
                    && let Some(f) = self.compute_field_at(owner, pname, LOC_RECORD_COMPONENT)
                {
                    *p = f.ty;
                    param_decl_tags[i] = f.decl_tag;
                }
            }
        }
        let bits = if compact || !defaults {
            0
        } else {
            self.method_default(owner, name, desc)
        };
        let param_bits: Vec<u32> = (0..params.len())
            .map(|i| {
                if compact || !defaults {
                    bits
                } else {
                    self.param_default_own(owner, name, desc, i).unwrap_or(bits)
                }
            })
            .collect();
        let mut suppressed = vec![false; params.len() + 1];
        if defaults
            && !compact
            && self.env.options.inherit
            && !m.is_constructor()
            && !m.flags.contains(Flags::STATIC)
            && owner != self.model.object_class()
        {
            let slots = self.inherit_slots(
                owner,
                index,
                &m.type_params,
                (&ret, decl_tag),
                (&params, &param_decl_tags),
                bits,
                &param_bits,
            );
            for (k, slot) in slots.into_iter().enumerate() {
                match slot {
                    Slot::Unset => {}
                    Slot::Conflict => suppressed[k] = true,
                    Slot::Tag(tag, anno) => {
                        let (nt, dt) = if k == 0 {
                            (&mut ret, &mut decl_tag)
                        } else {
                            (&mut params[k - 1], &mut param_decl_tags[k - 1])
                        };
                        if self.type_use {
                            nt.tag = tag;
                            nt.anno = anno;
                        } else {
                            *dt = tag;
                            nt.tag |= tag;
                        }
                    }
                }
            }
        }
        if !m.is_constructor() {
            if suppressed[0] {
                self.apply_nested_defaults(&mut ret, bits);
            } else {
                self.apply_defaults(&mut ret, bits, LOC_RETURN);
            }
        }
        for (i, (p, pb)) in params.iter_mut().zip(&param_bits).enumerate() {
            if suppressed[i + 1] {
                if *pb != UNSPECIFIED && *pb != 0 {
                    self.apply_nested_defaults(p, *pb);
                }
            } else {
                self.apply_defaults(p, *pb, LOC_PARAMETER);
            }
        }
        if !self.type_use {
            if bits != UNSPECIFIED
                && bits & LOC_RETURN != 0
                && decl_tag == 0
                && !suppressed[0]
                && ret.is_reference()
                && !m.is_constructor()
            {
                decl_tag = NONNULL;
            }
            for (i, ((p, t), pb)) in params
                .iter()
                .zip(param_decl_tags.iter_mut())
                .zip(&param_bits)
                .enumerate()
            {
                if *pb != UNSPECIFIED
                    && pb & LOC_PARAMETER != 0
                    && *t == 0
                    && !suppressed[i + 1]
                    && p.is_reference()
                {
                    *t = NONNULL;
                }
            }
        }
        Some(MethodNulls {
            params,
            ret,
            varargs: m.is_varargs(),
            decl_tag,
            param_decl_tags,
            owner,
            type_params: m.type_params.to_vec(),
        })
    }

    pub fn field(&self, c: ClassId, name: Symbol) -> Option<Rc<FieldNulls>> {
        let key = (c, name);
        if let Some(f) = self.fields.borrow().get(&key) {
            return f.clone();
        }
        let f = self.compute_field(c, name).map(Rc::new);
        self.fields.borrow_mut().insert(key, f.clone());
        f
    }

    fn compute_field(&self, c: ClassId, name: Symbol) -> Option<FieldNulls> {
        self.compute_field_at(c, name, LOC_FIELD)
    }

    pub(super) fn field_explicit(
        &self,
        c: ClassId,
        name: Symbol,
        location: u32,
    ) -> Option<FieldNulls> {
        self.compute_field_with(c, name, location, false)
    }

    fn compute_field_at(&self, c: ClassId, name: Symbol, location: u32) -> Option<FieldNulls> {
        self.compute_field_with(c, name, location, true)
    }

    fn compute_field_with(
        &self,
        c: ClassId,
        name: Symbol,
        location: u32,
        defaults: bool,
    ) -> Option<FieldNulls> {
        let id = match self.model.find_field(c, name.as_str()).ok()? {
            merapi_model::FieldLookup::Found(id) => id,
            _ => return None,
        };
        let owner = id.class;
        let info = self.model.complete(owner).ok()?;
        let f = info.fields.get(id.index as usize)?;
        let mut ty = self.from_type(&f.ty);
        let mut decl_tag = 0u8;
        match self.env.units.get(&owner) {
            Some(u) => {
                if let Some(ma) = u
                    .annotations
                    .members
                    .iter()
                    .find(|ma| ma.field && ma.name == name)
                {
                    for tc in &ma.types {
                        if tc.target == TypeTarget::Field {
                            let tag = self.anno_tag(tc.anno.ty);
                            self.place(&mut ty, &tc.path, tag, Some(tc.anno.ty));
                        }
                    }
                    for a in &ma.decl {
                        decl_tag = merge_null_tag(decl_tag, self.anno_tag(a.ty));
                    }
                }
            }
            None => {
                if let Some(t) = info.type_annos.as_ref()
                    && let Some(entries) = t.fields.get(id.index as usize)
                {
                    for e in entries.iter() {
                        if e.target == 0x13 {
                            let (tag, anno) = self.desc_tag(e.ty.as_str());
                            self.place(&mut ty, &e.path, tag, anno);
                        }
                    }
                }
                for a in f.annotation_types.iter() {
                    decl_tag = merge_null_tag(decl_tag, self.desc_tag(a.as_str()).0);
                }
            }
        }
        if self.env.options.external.configured() {
            let raw = if f.generic_signature || self.env.units.contains_key(&owner) {
                f.ty.signature(self.model)
            } else {
                f.descriptor.as_str().to_string()
            };
            if let Some(sig) = self.external_annotation(owner, &format!("{}:{raw}", name.as_str()))
            {
                let b = sig.as_bytes();
                let mut i = 0;
                external_type(b, &mut i, Some(&mut ty));
                if !self.type_use {
                    decl_tag |= ty.tag & MASK;
                }
            }
        }
        if !self.type_use && ty.is_reference() {
            ty.tag |= decl_tag;
        }
        let bits = self
            .field_default(owner, name)
            .unwrap_or_else(|| self.class_default(owner));
        if f.flags.contains(Flags::ENUM) {
            ty.tag = NONNULL;
            decl_tag = NONNULL;
        } else if defaults {
            self.apply_defaults(&mut ty, bits, location);
            if !self.type_use
                && bits != UNSPECIFIED
                && bits & location != 0
                && decl_tag == 0
                && ty.accepts_default()
            {
                decl_tag = NONNULL;
            }
        }
        Some(FieldNulls {
            ty,
            decl_tag,
            owner,
        })
    }

    pub fn uninitialized_fields(&self, unit: &ClassUnit) -> Vec<Option<bool>> {
        unit.fields
            .iter()
            .map(|f| {
                if f.flags.contains(Flags::FINAL) || f.has_init {
                    return None;
                }
                let fnl = self.field(unit.class, f.name)?;
                let nonnull = fnl.ty.is_reference()
                    && (fnl.ty.tag & MASK == NONNULL || fnl.decl_tag & MASK == NONNULL);
                let free = !nonnull
                    && !f.flags.contains(Flags::STATIC)
                    && self.type_use
                    && self.env.options.pessimistic_free_type_variables
                    && matches!(fnl.ty.kind, NKind::Var(_))
                    && fnl.ty.tag & MASK == 0;
                if !nonnull && !free {
                    return None;
                }
                if !f.flags.contains(Flags::STATIC) && self.value_provided(unit, f.name) {
                    return None;
                }
                Some(nonnull)
            })
            .collect()
    }

    fn value_provided(&self, unit: &ClassUnit, name: Symbol) -> bool {
        let Some(ma) = unit
            .annotations
            .members
            .iter()
            .find(|ma| ma.field && ma.name == name)
        else {
            return false;
        };
        let flag = |a: &Compound, key: &str, expected: bool| {
            if a.values.is_empty() {
                return Some(true);
            }
            a.values
                .iter()
                .find(|(n, _)| n.as_str() == key)
                .map(|(_, v)| match v {
                    AValue::Const { tag: b'Z', value } => value.as_int() == Some(expected as i32),
                    _ => false,
                })
        };
        for a in &ma.decl {
            let provided = match self.model.class_name(a.ty).as_str() {
                "javax/inject/Inject" | "jakarta/inject/Inject" => Some(true),
                "com/google/inject/Inject" => flag(a, "optional", false),
                "org/springframework/beans/factory/annotation/Autowired" => {
                    flag(a, "required", true)
                }
                _ => None,
            };
            if let Some(p) = provided {
                return p;
            }
        }
        false
    }

    pub fn local_default(&self, decl_annos: &[Compound]) -> Option<u32> {
        if decl_annos.is_empty() {
            return None;
        }
        self.default_from_compounds(decl_annos)
    }

    pub fn field_default(&self, owner: ClassId, name: Symbol) -> Option<u32> {
        match self.env.units.get(&owner) {
            Some(u) => {
                let ma = u
                    .annotations
                    .members
                    .iter()
                    .find(|ma| ma.field && ma.name == name)?;
                self.default_from_compounds(&ma.decl)
            }
            None => {
                let info = self.model.complete(owner).ok()?;
                let index = info.fields.iter().position(|f| f.name == name)?;
                let summaries = info.type_annos.as_ref()?.field_annos.get(index)?;
                self.default_from_summaries(summaries)
            }
        }
    }

    pub fn local_type(
        &self,
        ty: &Type,
        annos: &[crate::annotate::PathAnno],
        decl_annos: &[Compound],
        bits: u32,
    ) -> NType {
        let bits = self.local_default(decl_annos).unwrap_or(bits);
        let mut nt = self.local_explicit_type(ty, annos, decl_annos);
        self.apply_nested_defaults(&mut nt, bits);
        nt
    }

    pub fn local_explicit_type(
        &self,
        ty: &Type,
        annos: &[crate::annotate::PathAnno],
        decl_annos: &[Compound],
    ) -> NType {
        let mut nt = self.from_type(ty);
        if self.type_use {
            for (c, path, _) in annos {
                let tag = self.anno_tag(c.ty);
                self.place(&mut nt, path, tag, Some(c.ty));
            }
        } else if nt.is_reference() {
            for c in decl_annos {
                let tag = self.anno_tag(c.ty);
                if tag & MASK == 0 {
                    continue;
                }
                set_tag(&mut nt, tag, Some(c.ty));
            }
        }
        nt
    }

    pub fn subst(&self, nt: &NType, map: &[(TypeVarId, NType)]) -> NType {
        match &nt.kind {
            NKind::Var(v) => match map.iter().find(|(k, _)| k == v) {
                Some((_, r)) => {
                    let mut r = r.clone();
                    if nt.tag != 0 && nt.tag & IMPLICIT == 0 {
                        let declared = self.var_tag(*v);
                        let declared = if declared & IMPLICIT != 0 {
                            0
                        } else {
                            declared & MASK
                        };
                        let used = nt.tag & MASK;
                        if self.type_use
                            && used & !declared == 0
                            && r.tag & IMPLICIT == 0
                            && r.tag & MASK != 0
                            && r.tag & MASK != used
                        {
                            r.tag |= used;
                            if used == NULLABLE {
                                r.tag |= NULLABLE_FIRST;
                            }
                        } else {
                            r.tag = nt.tag;
                            r.anno = nt.anno;
                        }
                    }
                    r
                }
                None => nt.clone(),
            },
            NKind::Class { class, args, outer } => NType {
                tag: nt.tag,
                anno: nt.anno,
                kind: NKind::Class {
                    class: *class,
                    args: args.iter().map(|a| self.subst(a, map)).collect(),
                    outer: outer.as_ref().map(|o| Box::new(self.subst(o, map))),
                },
            },
            NKind::Array(c) => NType {
                tag: nt.tag,
                anno: nt.anno,
                kind: NKind::Array(Box::new(self.subst(c, map))),
            },
            NKind::Wildcard(k, b) => NType {
                tag: nt.tag,
                anno: nt.anno,
                kind: NKind::Wildcard(*k, b.as_ref().map(|b| Box::new(self.subst(b, map)))),
            },
            _ => nt.clone(),
        }
    }

    pub fn misses_external_file(&self, c: ClassId) -> bool {
        let files = &self.env.options.external;
        files.configured() && (files.covers_directories() || !self.model.in_directory(c))
    }

    fn binary_annotated(&self, c: ClassId) -> bool {
        self.external_annotation(c, "");
        if self.external.borrow().get(&c).is_some_and(Option::is_some) {
            return true;
        }
        if self.class_default(c) != 0 {
            return true;
        }
        let Ok(info) = self.model.complete(c) else {
            return false;
        };
        let Some(t) = info.type_annos.as_ref() else {
            return false;
        };
        let null = |e: &merapi_model::TypeAnnoEntry| self.desc_tag(e.ty.as_str()).0 & MASK != 0;
        t.class.iter().any(null)
            || t.methods.iter().any(|m| m.iter().any(null))
            || t.fields.iter().any(|f| f.iter().any(null))
    }

    pub fn legacy_receiver(
        &self,
        owner: ClassId,
        name: Symbol,
        desc: Symbol,
        mn: &MethodNulls,
        map: &[(TypeVarId, NType)],
        receiver_tag: u8,
    ) -> Option<(String, String, bool)> {
        if self.env.units.contains_key(&owner) || mn.ret.tag & MASK != 0 {
            return None;
        }
        let info = self.model.complete(owner).ok()?;
        let m = info
            .methods
            .iter()
            .find(|m| m.name == name && m.descriptor == desc)?;
        let Type::TypeVar(v) = &m.ret else {
            return None;
        };
        if !info.type_params.contains(v) || self.binary_annotated(owner) {
            return None;
        }
        let params = self.class_params(owner);
        let args: Vec<NType> = params
            .iter()
            .map(|p| {
                map.iter()
                    .find(|(k, _)| k == p)
                    .map(|(_, t)| t.clone())
                    .unwrap_or_else(|| NType::plain(NKind::Var(*p)))
            })
            .collect();
        let mut declaring = NType::plain(NKind::Class {
            class: owner,
            args,
            outer: None,
        });
        declaring.tag = receiver_tag & MASK;
        let declaring = self.render(&declaring, true);
        let names: Vec<String> = params
            .iter()
            .filter_map(|p| self.model.type_var_info(*p).map(|i| i.name.to_string()))
            .collect();
        let original = if names.is_empty() {
            self.short_class_name(owner)
        } else {
            format!("{}<{}>", self.short_class_name(owner), names.join(","))
        };
        Some((declaring, original, self.misses_external_file(owner)))
    }

    pub fn boxed(&self, keyword: &str) -> Option<NType> {
        use merapi_model::PrimitiveType as P;
        let p = [
            P::Boolean,
            P::Byte,
            P::Char,
            P::Short,
            P::Int,
            P::Long,
            P::Float,
            P::Double,
        ]
        .into_iter()
        .find(|p| p.keyword() == keyword)?;
        let class = self.mt?.boxed_class(p);
        Some(NType::plain(NKind::Class {
            class,
            args: Vec::new(),
            outer: None,
        }))
    }

    pub fn non_wildcard_args(&self, owner: ClassId, args: &[NType]) -> Option<Vec<NType>> {
        let params = self.class_params(owner);
        if params.len() != args.len() {
            return None;
        }
        let mut types = Vec::with_capacity(args.len());
        for (p, a) in params.iter().zip(args.iter()) {
            let NKind::Wildcard(k, b) = &a.kind else {
                types.push(a.clone());
                continue;
            };
            let (cb, ifs) = self.var_bounds(*p);
            if !ifs.is_empty() || cb.as_ref().is_some_and(|c| !self.is_object(c)) {
                return None;
            }
            let mut t = match (k, b) {
                (1 | 2, Some(b)) => (**b).clone(),
                _ => cb.unwrap_or_else(|| {
                    NType::plain(NKind::Class {
                        class: self.model.object_class(),
                        args: Vec::new(),
                        outer: None,
                    })
                }),
            };
            if t.tag & MASK == 0 && a.tag & MASK != 0 {
                t.tag = a.tag;
                t.anno = a.anno;
            }
            types.push(t);
        }
        Some(types)
    }

    fn collect_contracts(
        &self,
        c: ClassId,
        name: Symbol,
        seen: &mut rustc_hash::FxHashSet<ClassId>,
        out: &mut Vec<(ClassId, Symbol, bool)>,
    ) {
        let Ok(info) = self.model.complete(c) else {
            return;
        };
        for i in info.interfaces.iter() {
            if let Some(ic) = i.class_id()
                && seen.insert(ic)
            {
                self.collect_contracts(ic, name, seen, out);
            }
        }
        for m in info.methods.iter() {
            if m.name == name && !m.flags.intersects(Flags::STATIC | Flags::PRIVATE) {
                out.push((c, m.descriptor, m.flags.contains(Flags::ABSTRACT)));
            }
        }
    }

    pub fn sam_contract_params(
        &self,
        target: &NType,
        iface: ClassId,
        name: Symbol,
    ) -> Vec<(ClassId, Symbol, Option<Vec<NType>>)> {
        let mut contracts = Vec::new();
        let mut seen = rustc_hash::FxHashSet::default();
        self.collect_contracts(iface, name, &mut seen, &mut contracts);
        let mut found: Vec<(ClassId, Symbol, bool, Option<Vec<NType>>)> = contracts
            .into_iter()
            .map(|(c, d, abs)| {
                let params = self
                    .method(c, name, d)
                    .and_then(|mn| self.substituted_contract(Some(target), &mn, true))
                    .map(|(_, p)| p);
                (c, d, abs, params)
            })
            .collect();
        let len = found.len();
        let mut keep = vec![true; len];
        for i in 0..len {
            for j in i + 1..len {
                let (a, b) = (&found[i], &found[j]);
                if a.0 != b.0
                    && self.is_subclass(b.0, a.0)
                    && let (Some(x), Some(y)) = (&a.3, &b.3)
                    && x.len() == y.len()
                    && x.iter().zip(y).all(|(p, q)| same_shape(p, q))
                {
                    keep[i] = false;
                    break;
                }
            }
        }
        let mut k = keep.into_iter();
        found.retain(|_| k.next().unwrap_or(false));
        found
            .into_iter()
            .filter(|f| f.2)
            .map(|(c, d, _, p)| (c, d, p))
            .collect()
    }

    pub fn sam_types(
        &self,
        target: Option<&NType>,
        iface: ClassId,
        name: Symbol,
        desc: Symbol,
    ) -> Option<(NType, Vec<NType>)> {
        self.sam_types_with(target, iface, name, desc, false)
    }

    pub fn sam_types_with(
        &self,
        target: Option<&NType>,
        iface: ClassId,
        name: Symbol,
        desc: Symbol,
        open: bool,
    ) -> Option<(NType, Vec<NType>)> {
        let mut contracts = Vec::new();
        let mut seen = rustc_hash::FxHashSet::default();
        self.collect_contracts(iface, name, &mut seen, &mut contracts);
        if contracts.len() < 2 {
            let mn = self.method(iface, name, desc)?;
            return self.substituted_contract(target, &mn, open);
        }
        let mut types: Vec<Option<(NType, Vec<NType>, ClassId)>> = Vec::new();
        for (c, d, _) in &contracts {
            let t = self
                .method(*c, name, *d)
                .and_then(|mn| self.substituted_contract(target, &mn, open))
                .map(|(r, p)| (r, p, *c));
            types.push(Some(t?));
        }
        let len = types.len();
        for i in 0..len {
            for j in i + 1..len {
                let (Some(a), Some(b)) = (&types[i], &types[j]) else {
                    continue;
                };
                if a.2 != b.2
                    && self.is_subclass(b.2, a.2)
                    && a.1.len() == b.1.len()
                    && a.1.iter().zip(&b.1).all(|(x, y)| same_shape(x, y))
                {
                    types[i] = None;
                    break;
                }
            }
        }
        let methods: Vec<(NType, Vec<NType>)> = types
            .into_iter()
            .zip(&contracts)
            .filter(|(_, (_, _, abs))| *abs)
            .filter_map(|(t, _)| t.map(|(r, p, _)| (r, p)))
            .collect();
        if methods.len() == 1 {
            return methods.into_iter().next();
        }
        'next: for i in (0..methods.len()).rev() {
            let (mut ret, mut params) = methods[i].clone();
            for (j, (oret, oparams)) in methods.iter().enumerate() {
                if i == j {
                    continue;
                }
                if params.len() != oparams.len()
                    || !params.iter().zip(oparams).all(|(x, y)| same_shape(x, y))
                {
                    continue 'next;
                }
                ret = merge_null_annotations(&ret, oret, true, &|b1, b2| {
                    b1 != b2 && (b2 & NONNULL != 0 || b1 & NULLABLE != 0)
                });
                params = params
                    .iter()
                    .zip(oparams)
                    .map(|(p, o)| {
                        merge_null_annotations(p, o, true, &|b1, b2| {
                            b1 != b2 && (b2 == NULLABLE || b1 == NONNULL)
                        })
                    })
                    .collect();
            }
            return Some((ret, params));
        }
        None
    }

    fn substituted_contract(
        &self,
        target: Option<&NType>,
        mn: &MethodNulls,
        open: bool,
    ) -> Option<(NType, Vec<NType>)> {
        let needs = has_var(&mn.ret) || mn.params.iter().any(has_var);
        if !needs {
            return Some((mn.ret.clone(), mn.params.clone()));
        }
        let sup = self.as_super(target?, mn.owner)?;
        let NKind::Class { args, .. } = &sup.kind else {
            return None;
        };
        let args = self.non_wildcard_args(mn.owner, args)?;
        let vars = self.class_params(mn.owner);
        let map: Vec<_> = vars.iter().copied().zip(args).collect();
        let ret = self.subst(&mn.ret, &map);
        let params: Vec<NType> = mn.params.iter().map(|p| self.subst(p, &map)).collect();
        let unresolved = |t: &NType| {
            if open {
                has_var_in(t, &vars)
            } else {
                has_var(t)
            }
        };
        if unresolved(&ret) || params.iter().any(unresolved) {
            return None;
        }
        Some((ret, params))
    }

    pub fn as_super(&self, nt: &NType, target: ClassId) -> Option<NType> {
        let mut seen = rustc_hash::FxHashSet::default();
        self.as_super_in(nt, target, &mut seen)
    }

    fn outer_map(&self, outer: Option<&NType>, map: &mut Vec<(TypeVarId, NType)>) -> bool {
        let Some(NType {
            kind: NKind::Class { class, args, outer },
            ..
        }) = outer
        else {
            return false;
        };
        let params = self.class_params(*class);
        if params.len() != args.len() {
            return true;
        }
        map.extend(params.into_iter().zip(args.iter().cloned()));
        self.outer_map(outer.as_deref(), map)
    }

    fn as_super_in(
        &self,
        nt: &NType,
        target: ClassId,
        seen: &mut rustc_hash::FxHashSet<ClassId>,
    ) -> Option<NType> {
        let NKind::Class { class, args, outer } = &nt.kind else {
            return None;
        };
        if *class == target {
            return Some(nt.clone());
        }
        if !seen.insert(*class) {
            return None;
        }
        let info = self.model.complete(*class).ok()?;
        let mut raw = args.len() != info.type_params.len();
        let mut map: Vec<(TypeVarId, NType)> = if raw {
            Vec::new()
        } else {
            info.type_params
                .iter()
                .copied()
                .zip(args.iter().cloned())
                .collect()
        };
        let raw_outer = match outer {
            Some(_) => self.outer_map(outer.as_deref(), &mut map),
            None => {
                matches!(info.nesting, merapi_model::Nesting::Member { .. })
                    && self
                        .sources
                        .outer_class(self.model, *class)
                        .is_some_and(|o| !self.class_params(o).is_empty())
            }
        };
        if raw_outer && self.sources.has_outer_instance(self.model, *class) {
            raw = true;
        }
        for st in self.supertypes(*class) {
            let mut sup = self.subst(&st, &map);
            if raw && let NKind::Class { args, .. } = &mut sup.kind {
                args.clear();
            }
            if let Some(r) = self.as_super_in(&sup, target, seen) {
                return Some(r);
            }
        }
        None
    }

    pub fn supertypes(&self, c: ClassId) -> Vec<NType> {
        let Ok(info) = self.model.complete(c) else {
            return Vec::new();
        };
        let supers = info.superclass.iter().map(|t| (u16::MAX, t)).chain(
            info.interfaces
                .iter()
                .enumerate()
                .map(|(i, t)| (i as u16, t)),
        );
        let unit = self.env.units.get(&c);
        let bits = if self.type_use {
            self.class_default(c)
        } else {
            0
        };
        let mut out = Vec::new();
        for (index, t) in supers {
            let mut nt = self.from_type(t);
            if !self.type_use {
                out.push(nt);
                continue;
            }
            match unit {
                Some(u) => {
                    for tc in &u.annotations.class_types {
                        if tc.target == TypeTarget::Supertype(index) {
                            let tag = self.anno_tag(tc.anno.ty) & MASK;
                            self.place(&mut nt, &tc.path, tag, Some(tc.anno.ty));
                        }
                    }
                }
                None => {
                    for e in info.type_annos.iter().flat_map(|t| t.class.iter()) {
                        if e.target == 0x10 && (u16::from(e.sub) << 8 | u16::from(e.index)) == index
                        {
                            let (tag, anno) = self.desc_tag(e.ty.as_str());
                            self.place(&mut nt, &e.path, tag & MASK, anno);
                        }
                    }
                }
            }
            if bits != 0 && bits != UNSPECIFIED {
                self.apply_nested_defaults(&mut nt, bits);
            }
            out.push(nt);
        }
        out
    }

    pub fn class_params(&self, c: ClassId) -> Vec<TypeVarId> {
        self.model
            .complete(c)
            .map(|i| i.type_params.to_vec())
            .unwrap_or_default()
    }

    fn anno_name(&self, nt: &NType) -> String {
        let mut out = String::new();
        if nt.tag & MASK == 0 || nt.tag & IMPLICIT != 0 {
            return out;
        }
        if self.type_use && nt.tag & MASK == MASK {
            let (first, second) = if nt.tag & NULLABLE_FIRST != 0 {
                (&self.nullable_name, &self.nonnull_name)
            } else {
                (&self.nonnull_name, &self.nullable_name)
            };
            return format!("@{first} @{second} ");
        }
        if self.type_use
            && let Some(a) = nt.anno
        {
            out.push('@');
            out.push_str(&self.short_class_name(a));
            out.push(' ');
            return out;
        }
        if nt.tag & NONNULL != 0 {
            out.push('@');
            out.push_str(&self.nonnull_name);
            out.push(' ');
        }
        if nt.tag & NULLABLE != 0 {
            out.push('@');
            out.push_str(&self.nullable_name);
            out.push(' ');
        }
        out
    }

    pub fn short_class_name(&self, c: ClassId) -> String {
        let Ok(info) = self.model.complete(c) else {
            return simple(self.model.class_name(c).as_str());
        };
        match info.nesting {
            Nesting::Member { outer } => {
                format!(
                    "{}.{}",
                    self.short_class_name(outer),
                    info.simple_name.as_str()
                )
            }
            _ => info.simple_name.as_str().to_string(),
        }
    }

    pub fn render(&self, nt: &NType, short: bool) -> String {
        if !self.type_use {
            let plain = self.render_plain(nt, short);
            return format!("{}{}", self.anno_name(nt), plain);
        }
        self.render_annotated(nt, short)
    }

    fn render_annotated(&self, nt: &NType, short: bool) -> String {
        match &nt.kind {
            NKind::Prim(p) => p.to_string(),
            NKind::Void => "void".into(),
            NKind::Null => "null".into(),
            NKind::Other => String::new(),
            NKind::Class { class, args, outer } => {
                let mut s = String::new();
                let info = self.model.complete(*class).ok();
                let member_outer = info.and_then(|i| match i.nesting {
                    Nesting::Member { outer } => Some(outer),
                    _ => None,
                });
                match (member_outer, outer) {
                    (_, Some(o)) => {
                        s.push_str(&self.render_annotated(o, short));
                        s.push('.');
                    }
                    (Some(o), None) => {
                        s.push_str(&self.render_annotated(
                            &NType::plain(NKind::Class {
                                class: o,
                                args: Vec::new(),
                                outer: None,
                            }),
                            short,
                        ));
                        s.push('.');
                    }
                    (None, None) => {
                        if !short {
                            let name = self.model.class_name(*class);
                            if let Some((pkg, _)) = name.as_str().rsplit_once('/') {
                                s.push_str(&pkg.replace('/', "."));
                                s.push('.');
                            }
                        }
                    }
                }
                s.push_str(&self.anno_name(nt));
                match info {
                    Some(i) => s.push_str(i.simple_name.as_str()),
                    None => s.push_str(&simple(self.model.class_name(*class).as_str())),
                }
                if !args.is_empty() {
                    s.push('<');
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            s.push(',');
                        }
                        s.push_str(&self.render_annotated(a, short));
                    }
                    s.push('>');
                }
                s
            }
            NKind::Array(_) => {
                let mut dims = Vec::new();
                let mut cur = nt;
                while let NKind::Array(c) = &cur.kind {
                    dims.push(cur);
                    cur = c;
                }
                let any = cur.tag != 0 || dims.iter().any(|d| d.tag != 0);
                let leaf = self.render_annotated(cur, short);
                if !any && !cur.has_null_annotations() {
                    return format!("{leaf}{}", "[]".repeat(dims.len()));
                }
                if !any {
                    return format!("{leaf}{}", "[]".repeat(dims.len()));
                }
                let brackets: Vec<String> = dims
                    .iter()
                    .map(|d| format!("{}[]", self.anno_name(d).replace(' ', "")))
                    .collect();
                format!("{leaf} {}", brackets.join(" "))
            }
            NKind::Var(v) => {
                let mut s = self.anno_name(nt);
                let Some(info) = self.model.type_var_info(*v) else {
                    return s;
                };
                s.push_str(info.name.as_str());
                let key = (*v, nt.tag & MASK);
                if self.rendering.borrow().contains(&key) {
                    return s;
                }
                self.rendering.borrow_mut().push(key);
                let (class_bound, interfaces) = self.var_bounds(*v);
                let class_bound = class_bound.filter(|b| {
                    !self.is_object(b)
                        || b.tag & MASK != 0
                        || self.var_binary(*v)
                        || self.var_explicit_bound(*v)
                });
                if let Some(b) = &class_bound {
                    s.push_str(" extends ");
                    s.push_str(&self.render_annotated(b, short));
                }
                for (k, i) in interfaces.iter().enumerate() {
                    s.push_str(if k == 0 && class_bound.is_none() {
                        " extends "
                    } else {
                        " & "
                    });
                    s.push_str(&self.render_annotated(i, short));
                }
                self.rendering.borrow_mut().pop();
                s
            }
            NKind::Wildcard(k, b) => {
                let mut s = self.anno_name(nt);
                s.push('?');
                match (k, b) {
                    (1, Some(b)) => {
                        s.push_str(" extends ");
                        s.push_str(&self.render_annotated(b, short));
                    }
                    (2, Some(b)) => {
                        s.push_str(" super ");
                        s.push_str(&self.render_annotated(b, short));
                    }
                    _ => {}
                }
                s
            }
        }
    }

    pub fn render_var_substituted(
        &self,
        v: TypeVarId,
        map: &[(TypeVarId, NType)],
        short: bool,
    ) -> String {
        let Some(info) = self.model.type_var_info(v) else {
            return String::new();
        };
        let mut s = info.name.as_str().to_string();
        let key = (v, self.var_tag(v) & MASK);
        if self.rendering.borrow().contains(&key) {
            return s;
        }
        self.rendering.borrow_mut().push(key);
        let (class_bound, interfaces) = self.var_bounds(v);
        let class_bound = class_bound.filter(|b| {
            !self.is_object(b)
                || b.tag & MASK != 0
                || self.var_binary(v)
                || self.var_explicit_bound(v)
        });
        if let Some(b) = &class_bound {
            s.push_str(" extends ");
            s.push_str(&self.render_annotated(&self.subst(b, map), short));
        }
        for (k, i) in interfaces.iter().enumerate() {
            s.push_str(if k == 0 && class_bound.is_none() {
                " extends "
            } else {
                " & "
            });
            s.push_str(&self.render_annotated(&self.subst(i, map), short));
        }
        self.rendering.borrow_mut().pop();
        s
    }

    pub fn render_plain(&self, nt: &NType, short: bool) -> String {
        let mut stripped = nt.clone();
        strip_tags(&mut stripped);
        let saved = self.type_use;
        let s = self.render_annotated_plain(&stripped, short);
        let _ = saved;
        s
    }

    fn render_annotated_plain(&self, nt: &NType, short: bool) -> String {
        match &nt.kind {
            NKind::Var(v) => self
                .model
                .type_var_info(*v)
                .map(|i| i.name.to_string())
                .unwrap_or_default(),
            NKind::Array(c) => format!("{}[]", self.render_annotated_plain(c, short)),
            NKind::Class { class, args, outer } => {
                let mut s = String::new();
                if let Some(o) = outer {
                    s.push_str(&self.render_annotated_plain(o, short));
                    s.push('.');
                    s.push_str(
                        self.model
                            .complete(*class)
                            .map(|i| i.simple_name.to_string())
                            .unwrap_or_default()
                            .as_str(),
                    );
                } else if short {
                    s.push_str(&self.short_class_name(*class));
                } else {
                    s.push_str(
                        &self
                            .model
                            .class_name(*class)
                            .as_str()
                            .replace(['/', '$'], "."),
                    );
                }
                if !args.is_empty() {
                    s.push('<');
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            s.push(',');
                        }
                        s.push_str(&self.render_annotated_plain(a, short));
                    }
                    s.push('>');
                }
                s
            }
            NKind::Wildcard(k, b) => match (k, b) {
                (1, Some(b)) => format!("? extends {}", self.render_annotated_plain(b, short)),
                (2, Some(b)) => format!("? super {}", self.render_annotated_plain(b, short)),
                _ => "?".into(),
            },
            _ => self.render_annotated(nt, short),
        }
    }

    fn source_name(&self, t: &NType) -> String {
        match &t.kind {
            NKind::Class { class, .. } => match self.model.complete(*class) {
                Ok(info) => info.simple_name.to_string(),
                Err(_) => simple(self.model.class_name(*class).as_str()),
            },
            NKind::Array(component) => format!("{}[]", self.source_name(component)),
            NKind::Wildcard(..) => self.render_plain(t, true),
            _ => self.render_plain(t, false),
        }
    }

    pub fn method_readable(
        &self,
        c: ClassId,
        name: Symbol,
        params: &[NType],
        ctor: bool,
    ) -> String {
        let n = if ctor {
            self.model
                .complete(c)
                .map(|i| i.simple_name.to_string())
                .unwrap_or_default()
        } else {
            name.to_string()
        };
        let ps: Vec<String> = params.iter().map(|p| self.source_name(p)).collect();
        format!("{n}({})", ps.join(", "))
    }
}

fn param_descriptors(desc: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = desc.as_bytes();
    let mut i = 1;
    while i < b.len() && b[i] != b')' {
        let start = i;
        while b[i] == b'[' {
            i += 1;
        }
        if b[i] == b'L' {
            while b[i] != b';' {
                i += 1;
            }
        }
        i += 1;
        out.push(&desc[start..i]);
    }
    out
}

fn strip_tags(nt: &mut NType) {
    nt.tag = 0;
    nt.anno = None;
    match &mut nt.kind {
        NKind::Class { args, outer, .. } => {
            for a in args {
                strip_tags(a);
            }
            if let Some(o) = outer {
                strip_tags(o);
            }
        }
        NKind::Array(c) => strip_tags(c),
        NKind::Wildcard(_, Some(b)) => strip_tags(b),
        _ => {}
    }
}

fn location_bits(name: &str) -> u32 {
    match name {
        "FIELD" => LOC_FIELD,
        "PARAMETER" => LOC_PARAMETER,
        "TYPE_BOUND" => LOC_TYPE_BOUND,
        "RETURN_TYPE" => LOC_RETURN,
        "TYPE_ARGUMENT" => LOC_TYPE_ARGUMENT,
        "TYPE_PARAMETER" => LOC_TYPE_PARAMETER,
        "ARRAY_CONTENTS" => LOC_ARRAY_CONTENTS,
        "RECORD_COMPONENT" => LOC_RECORD_COMPONENT,
        "true" => TRUE_VALUE,
        "false" => UNSPECIFIED,
        _ => 0,
    }
}

fn avalue_bits(v: &AValue) -> u32 {
    match v {
        AValue::Array(vs) if vs.is_empty() => UNSPECIFIED,
        AValue::Array(vs) => vs.iter().fold(0, |b, v| b | avalue_bits(v)),
        AValue::Enum { name, .. } => location_bits(name.as_str()),
        AValue::Const { tag: b'Z', value } => match value {
            crate::ir::Const::Int(0) => UNSPECIFIED,
            _ => TRUE_VALUE,
        },
        _ => 0,
    }
}

pub fn status_from_tag(tag: u8) -> u32 {
    use super::info::{NON_NULL, POTENTIALLY_NULL, POTENTIALLY_UNKNOWN, UNKNOWN};
    if tag & NONNULL != 0 {
        NON_NULL
    } else if tag & NULLABLE != 0 {
        POTENTIALLY_NULL | POTENTIALLY_UNKNOWN
    } else {
        UNKNOWN
    }
}

pub type Key = TextSize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Ok,
    LegacyWarning,
    Unchecked,
    UncheckedToUnannotated,
    Mismatch,
}

impl Severity {
    pub fn is_any_mismatch(self) -> bool {
        self > Severity::LegacyWarning
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Compatible,
    Exact,
    BoundCheck,
    BoundSuperCheck,
    OverrideReturn,
    Override,
}

impl Mode {
    fn required_nullable_matches_all(self) -> bool {
        matches!(self, Mode::Compatible | Mode::Override)
    }

    fn to_detail(self) -> Mode {
        match self {
            Mode::OverrideReturn | Mode::Override => Mode::Override,
            _ => Mode::Exact,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Matching {
    pub severity: Severity,
    pub at_detail: bool,
    pub null_status: i32,
    pub super_hint: Option<NType>,
    pub warn: bool,
}

impl Matching {
    fn new(severity: Severity, null_status: i32) -> Matching {
        Matching {
            severity,
            at_detail: false,
            null_status,
            super_hint: None,
            warn: false,
        }
    }

    pub fn ok() -> Matching {
        Matching::new(Severity::Ok, super::info::UNKNOWN as i32)
    }

    pub fn ok_non_null() -> Matching {
        Matching::new(Severity::Ok, super::info::NON_NULL as i32)
    }

    pub fn is_any_mismatch(&self) -> bool {
        self.severity.is_any_mismatch()
    }

    pub fn is_unchecked(&self) -> bool {
        matches!(
            self.severity,
            Severity::Unchecked | Severity::UncheckedToUnannotated
        )
    }

    pub fn is_annotated_to_unannotated(&self) -> bool {
        self.severity == Severity::UncheckedToUnannotated
    }

    pub fn is_definite_mismatch(&self) -> bool {
        self.severity == Severity::Mismatch
    }

    pub fn is_potentially_null_mismatch(&self) -> bool {
        !self.is_definite_mismatch()
            && self.null_status != -1
            && (self.null_status as u32) & super::info::POTENTIALLY_NULL != 0
    }
}

fn valid_bits(tag: u8) -> u8 {
    let t = tag & MASK;
    if t == MASK { 0 } else { t }
}

fn wildcard_tag(t: &NType) -> u8 {
    let declared = wildcard_declared_tag(t);
    if declared != 0 {
        declared
    } else {
        t.tag & MASK
    }
}

fn wildcard_declared_tag(t: &NType) -> u8 {
    let own = t.tag & MASK;
    if own != 0 && t.tag & IMPLICIT == 0 {
        return own;
    }
    match &t.kind {
        NKind::Wildcard(k, Some(b)) => {
            let bt = b.tag & MASK;
            match k {
                2 if bt & NULLABLE != 0 => NULLABLE,
                1 if bt & NONNULL != 0 => NONNULL,
                _ => 0,
            }
        }
        _ => 0,
    }
}

fn required_bits(t: &NType, mode: Mode, top: bool) -> u8 {
    let tag = wildcard_tag(t);
    if tag != 0 {
        return valid_bits(tag);
    }
    match &t.kind {
        NKind::Wildcard(k, b) if top => {
            if *k == 2 && b.as_ref().is_some_and(|b| b.tag & MASK == NULLABLE) {
                return NULLABLE;
            }
            match mode {
                Mode::BoundCheck
                | Mode::BoundSuperCheck
                | Mode::Override
                | Mode::OverrideReturn => 0,
                _ => NONNULL,
            }
        }
        NKind::Wildcard(k, b) => {
            let bt = b.as_ref().map_or(0, |b| b.tag & MASK);
            match k {
                2 if bt == NULLABLE => return NULLABLE,
                1 if bt == NONNULL => return NONNULL,
                _ => {}
            }
            MASK
        }
        NKind::Var(_) => match mode {
            Mode::BoundCheck | Mode::BoundSuperCheck | Mode::Override | Mode::OverrideReturn => 0,
            _ => NONNULL,
        },
        _ => 0,
    }
}

fn provided_bits(t: &NType, cx: Option<&Nulls<'_>>) -> u8 {
    let tag = wildcard_tag(t);
    if tag != 0 {
        return valid_bits(tag);
    }
    match &t.kind {
        NKind::Wildcard(..) => MASK,
        NKind::Var(v) => {
            if let Some(n) = cx {
                let (class_bound, interfaces) = n.var_bounds(*v);
                if let Some(b) = class_bound.or_else(|| interfaces.first().cloned()) {
                    let bits = b.tag & MASK;
                    if bits == NONNULL {
                        return NONNULL;
                    }
                    if bits != 0 {
                        return MASK;
                    }
                }
            }
            0
        }
        _ => 0,
    }
}

fn severity_of(
    required: u8,
    provided: u8,
    status: i32,
    mode: Mode,
    required_type: &NType,
) -> Severity {
    use super::info::{NON_NULL, NULL};
    if required == provided {
        return Severity::Ok;
    }
    let is_var = matches!(required_type.kind, NKind::Var(_));
    if required == 0 {
        return match mode {
            Mode::Exact => {
                if provided == NONNULL && !is_var {
                    Severity::UncheckedToUnannotated
                } else {
                    Severity::Ok
                }
            }
            Mode::Compatible | Mode::BoundCheck | Mode::BoundSuperCheck => Severity::Ok,
            Mode::OverrideReturn => {
                if provided == NONNULL || !is_var {
                    Severity::Ok
                } else {
                    Severity::Unchecked
                }
            }
            Mode::Override => Severity::Unchecked,
        };
    }
    if required == MASK {
        if mode == Mode::Exact
            && provided == NONNULL
            && let NKind::Wildcard(2, b) = &required_type.kind
        {
            if b.as_ref().is_some_and(|b| b.tag & MASK != 0) {
                return Severity::Ok;
            }
            return Severity::UncheckedToUnannotated;
        }
        return Severity::Ok;
    }
    if required == NONNULL {
        let fall = |provided: u8| {
            if provided == 0 {
                Severity::Unchecked
            } else {
                Severity::Mismatch
            }
        };
        return match mode {
            Mode::Compatible => {
                if status == NULL as i32 {
                    Severity::Mismatch
                } else if status == NON_NULL as i32 {
                    Severity::Ok
                } else {
                    fall(provided)
                }
            }
            Mode::BoundSuperCheck => {
                if status == NON_NULL as i32 {
                    Severity::Ok
                } else {
                    fall(provided)
                }
            }
            _ => fall(provided),
        };
    }
    if required == NULLABLE {
        return match mode {
            Mode::Compatible | Mode::OverrideReturn | Mode::BoundSuperCheck => Severity::Ok,
            Mode::BoundCheck | Mode::Exact => {
                if provided == 0 {
                    Severity::Unchecked
                } else {
                    Severity::Mismatch
                }
            }
            Mode::Override => Severity::Mismatch,
        };
    }
    Severity::Ok
}

pub fn mentions_other(nt: &NType) -> bool {
    match &nt.kind {
        NKind::Other => true,
        NKind::Class { args, outer, .. } => {
            args.iter().any(mentions_other) || outer.as_deref().is_some_and(mentions_other)
        }
        NKind::Array(c) => mentions_other(c),
        NKind::Wildcard(_, b) => b.as_deref().is_some_and(mentions_other),
        _ => false,
    }
}

pub fn mentions_any_var(nt: &NType) -> bool {
    has_var(nt)
}

fn has_var_in(nt: &NType, vars: &[TypeVarId]) -> bool {
    match &nt.kind {
        NKind::Var(v) => vars.contains(v),
        NKind::Class { args, outer, .. } => {
            args.iter().any(|a| has_var_in(a, vars))
                || outer.as_deref().is_some_and(|o| has_var_in(o, vars))
        }
        NKind::Array(c) => has_var_in(c, vars),
        NKind::Wildcard(_, b) => b.as_deref().is_some_and(|b| has_var_in(b, vars)),
        _ => false,
    }
}

fn has_var(nt: &NType) -> bool {
    match &nt.kind {
        NKind::Var(_) => true,
        NKind::Class { args, outer, .. } => {
            args.iter().any(has_var) || outer.as_deref().is_some_and(has_var)
        }
        NKind::Array(c) => has_var(c),
        NKind::Wildcard(_, b) => b.as_deref().is_some_and(has_var),
        _ => false,
    }
}

fn same_shape(a: &NType, b: &NType) -> bool {
    match (&a.kind, &b.kind) {
        (
            NKind::Class {
                class: c1,
                args: a1,
                outer: o1,
            },
            NKind::Class {
                class: c2,
                args: a2,
                outer: o2,
            },
        ) => {
            c1 == c2
                && a1.len() == a2.len()
                && a1.iter().zip(a2).all(|(x, y)| same_shape(x, y))
                && match (o1, o2) {
                    (Some(x), Some(y)) => same_shape(x, y),
                    (None, None) => true,
                    _ => false,
                }
        }
        (NKind::Array(x), NKind::Array(y)) => same_shape(x, y),
        (NKind::Wildcard(k1, b1), NKind::Wildcard(k2, b2)) => {
            k1 == k2
                && match (b1, b2) {
                    (Some(x), Some(y)) => same_shape(x, y),
                    (None, None) => true,
                    _ => false,
                }
        }
        (x, y) => x == y,
    }
}

fn merge_null_annotations(
    t: &NType,
    o: &NType,
    top: bool,
    replace: &dyn Fn(u8, u8) -> bool,
) -> NType {
    if t == o || !t.has_null_annotations() && !o.has_null_annotations() {
        return t.clone();
    }
    let mut main = t.clone();
    let (tb, ob) = (t.tag & MASK, o.tag & MASK);
    if top {
        if replace(tb, ob) {
            main.tag = o.tag;
            main.anno = o.anno;
        }
    } else if ob != 0 {
        if tb == 0 || tb == ob {
            main.tag = o.tag;
            main.anno = o.anno;
        } else {
            main.tag = MASK | if ob == NULLABLE { NULLABLE_FIRST } else { 0 };
            main.anno = None;
        }
    }
    if let (
        NKind::Class { args, .. },
        NKind::Class {
            args: oargs,
            class: oc,
            ..
        },
    ) = (&t.kind, &o.kind)
        && !args.is_empty()
        && args.len() == oargs.len()
        && let NKind::Class { class, outer, .. } = &main.kind
        && class == oc
    {
        main.kind = NKind::Class {
            class: *class,
            args: args
                .iter()
                .zip(oargs)
                .map(|(a, b)| merge_null_annotations(a, b, false, replace))
                .collect(),
            outer: outer.clone(),
        };
    }
    main
}

fn same_types(required: &NType, provided: &NType) -> bool {
    if required == provided {
        return true;
    }
    if matches!(required.kind, NKind::Array(_))
        || matches!(&required.kind, NKind::Class { args, .. } if !args.is_empty())
    {
        return false;
    }
    let base_eq = match (&required.kind, &provided.kind) {
        (NKind::Class { class: a, .. }, NKind::Class { class: b, args, .. }) => {
            a == b && args.is_empty()
        }
        (NKind::Var(a), NKind::Var(b)) => a == b,
        (NKind::Prim(a), NKind::Prim(b)) => a == b,
        _ => false,
    };
    base_eq && required.tag & MASK == provided.tag & MASK
}

pub fn analyse(
    required: &NType,
    provided: &NType,
    status: i32,
    mode: Mode,
    local_flow: bool,
    cx: Option<&Nulls<'_>>,
    zero_dims: &[bool],
) -> Matching {
    analyse_at(
        required, provided, status, mode, local_flow, cx, zero_dims, true,
    )
}

#[allow(clippy::too_many_arguments)]
fn analyse_at(
    required: &NType,
    provided: &NType,
    status: i32,
    mode: Mode,
    local_flow: bool,
    cx: Option<&Nulls<'_>>,
    zero_dims: &[bool],
    top: bool,
) -> Matching {
    use super::info::NULL;
    if matches!(required.kind, NKind::Other) || matches!(provided.kind, NKind::Other) {
        return Matching::ok();
    }
    if let NKind::Wildcard(_, Some(b)) = &required.kind
        && matches!(b.kind, NKind::Other)
    {
        return Matching::ok();
    }
    let mut status = status;
    let captured_same =
        top && match (&required.kind, &provided.kind) {
            (NKind::Wildcard(2, Some(lb)), _) => same_types(lb, provided),
            (_, NKind::Wildcard(1, Some(ub))) => same_types(required, ub),
            _ => false,
        } && required.tag & MASK == provided.tag & MASK;
    if captured_same || same_types(required, provided) {
        if required.tag & NONNULL != 0 && required.tag & NULLABLE == 0 {
            let mut m = Matching::ok_non_null();
            m.warn = true;
            return m;
        }
        return Matching::ok();
    }
    let mut severity = Severity::Ok;
    let mut ok = Matching::ok();
    let mut at_detail = false;
    let mut super_hint: Option<NType> = None;
    if let NKind::Array(_) = &required.kind {
        let req_dims = dim_tags(required);
        if req_dims.iter().any(|t| *t != 0) {
            let dims = required.dims();
            if dims == provided.dims() {
                let prov_dims = dim_tags(provided);
                let mut current = status;
                for (i, &req) in req_dims.iter().enumerate().take(dims + 1) {
                    let rb = valid_bits(req);
                    let pb = valid_bits(prov_dims.get(i).copied().unwrap_or(0));
                    if i == 0
                        && rb == NULLABLE
                        && status != -1
                        && mode.required_nullable_matches_all()
                    {
                        if status == NULL as i32 {
                            break;
                        }
                    } else {
                        if i > 0 {
                            current = -1;
                        }
                        let s = severity_of(
                            rb,
                            pb,
                            current,
                            if i == 0 { mode } else { mode.to_detail() },
                            required,
                        );
                        if i > 0
                            && s == Severity::Unchecked
                            && pb == 0
                            && rb != 0
                            && zero_dims.get(i - 1).copied().unwrap_or(false)
                        {
                            status = -1;
                            break;
                        }
                        severity = severity.max(s);
                        if severity == Severity::Mismatch {
                            if status == NULL as i32 {
                                return Matching {
                                    severity,
                                    at_detail: true,
                                    null_status: status,
                                    super_hint: None,
                                    warn: false,
                                };
                            }
                            return Matching::new(Severity::Mismatch, super::info::UNKNOWN as i32);
                        }
                    }
                    if severity == Severity::Ok {
                        status = -1;
                    }
                }
            } else if matches!(provided.kind, NKind::Null) && dims > 0 && req_dims[0] == NONNULL {
                return Matching::new(Severity::Mismatch, super::info::UNKNOWN as i32);
            }
        }
    } else if required.has_null_annotations()
        || provided.has_null_annotations()
        || matches!(required.kind, NKind::Var(_))
        || top && matches!(required.kind, NKind::Wildcard(..))
    {
        let rb = required_bits(required, mode, top);
        if !(rb == NULLABLE && status != -1 && mode.required_nullable_matches_all()) {
            let pb = provided_bits(provided, cx);
            let mut s = severity_of(rb, pb, status, mode, required);
            if s.is_any_mismatch()
                && rb != 0
                && matches!(required.kind, NKind::Wildcard(..))
                && wildcard_declared_tag(required) == 0
                && required.tag & MASK != 0
            {
                s = Severity::Ok;
            }
            severity = severity.max(s);
            if severity == Severity::Unchecked
                && required.tag & MASK == 0
                && let (NKind::Var(r), NKind::Var(p)) = (&required.kind, &provided.kind)
                && cx.map_or(p == r, |n| n.var_reaches(*p, *r))
            {
                severity = Severity::Ok;
            }
            if !severity.is_any_mismatch() && pb == NONNULL {
                ok = Matching::ok_non_null();
                ok.warn = local_flow || rb == NONNULL;
            }
        }
        if severity != Severity::Mismatch
            && status != NULL as i32
            && let (
                NKind::Class {
                    class: rc,
                    outer: ro,
                    ..
                },
                NKind::Class {
                    class: pc,
                    outer: po,
                    ..
                },
            ) = (&required.kind, &provided.kind)
        {
            let parameterized =
                matches!(&required.kind, NKind::Class { args, .. } if !args.is_empty());
            let projected = if rc == pc || !parameterized {
                None
            } else {
                cx.and_then(|n| n.as_super(provided, *rc))
            };
            let lifted = if rc == pc || !parameterized || projected.is_some() {
                None
            } else {
                cx.and_then(|n| n.as_super(required, *pc))
            };
            if projected.is_some() {
                super_hint = projected.clone();
            }
            let req_check = lifted.as_ref().unwrap_or(required);
            let prov_check = projected.as_ref().unwrap_or(provided);
            if let (
                NKind::Class {
                    class: rc2,
                    args: ra,
                    ..
                },
                NKind::Class {
                    class: pc2,
                    args: pa,
                    ..
                },
            ) = (&req_check.kind, &prov_check.kind)
                && rc2 == pc2
                && !ra.is_empty()
                && ra.len() == pa.len()
            {
                for (r, p) in ra.iter().zip(pa) {
                    let m = analyse_at(r, p, -1, mode.to_detail(), true, cx, &[], false);
                    severity = severity.max(m.severity);
                    if severity == Severity::Mismatch {
                        return Matching {
                            severity,
                            at_detail: true,
                            null_status: status,
                            super_hint,
                            warn: false,
                        };
                    } else if severity != Severity::Ok {
                        at_detail = true;
                    }
                }
            }
            if let (Some(r), Some(p)) = (ro, po) {
                let m = analyse_at(r, p, -1, mode, true, cx, &[], false);
                severity = severity.max(m.severity);
            }
        }
    }
    if !severity.is_any_mismatch() {
        return ok;
    }
    Matching {
        severity,
        at_detail,
        null_status: status,
        super_hint,
        warn: false,
    }
}

fn dim_tags(t: &NType) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cur = t;
    while let NKind::Array(c) = &cur.kind {
        out.push(cur.tag & MASK);
        cur = c;
    }
    out.push(cur.tag & MASK);
    out
}

fn parse_external(text: &str, class: &str) -> Option<FxHashMap<String, String>> {
    let tail = |l: &str| -> String { l.split_whitespace().next().unwrap_or("").to_string() };
    let lines: Vec<&str> = text.lines().collect();
    if tail(lines.first()?.strip_prefix("class ")?) != class {
        return None;
    }
    let mut map = FxHashMap::default();
    let mut i = 1;
    while i < lines.len() && lines[i].starts_with(" <") {
        i += 1;
    }
    while i < lines.len() {
        let selector = lines[i].trim();
        i += 1;
        if selector.is_empty() {
            continue;
        }
        let Some(raw) = lines.get(i).filter(|l| l.starts_with(' ')) else {
            continue;
        };
        i += 1;
        let Some(annotated) = lines.get(i).filter(|l| l.starts_with(' ')) else {
            continue;
        };
        i += 1;
        if selector.starts_with("super ") {
            continue;
        }
        let raw = tail(&raw[1..]);
        let annotated = tail(&annotated[1..]);
        if raw.contains('(') {
            map.insert(format!("{selector}{raw}"), annotated);
        } else {
            map.insert(format!("{selector}:{raw}"), annotated);
        }
    }
    Some(map)
}

fn external_mark(s: &[u8], i: &mut usize) -> Option<u8> {
    let tag = match s.get(*i) {
        Some(b'0') => NULLABLE,
        Some(b'1') => NONNULL,
        _ => return None,
    };
    *i += 1;
    Some(tag)
}

fn external_set(nt: &mut Option<&mut NType>, tag: Option<u8>) {
    if let (Some(n), Some(t)) = (nt.as_deref_mut(), tag) {
        n.tag = (n.tag & !MASK) | t;
        n.anno = None;
    }
}

fn external_type(s: &[u8], i: &mut usize, mut nt: Option<&mut NType>) {
    let Some(&c) = s.get(*i) else {
        return;
    };
    *i += 1;
    match c {
        b'L' => {
            let tag = external_mark(s, i);
            external_set(&mut nt, tag);
            let mut args = match nt {
                Some(NType {
                    kind: NKind::Class { args, .. },
                    ..
                }) => Some(args),
                _ => None,
            };
            while let Some(&b) = s.get(*i) {
                *i += 1;
                match b {
                    b';' => return,
                    b'<' => {
                        let mut k = 0;
                        while let Some(&b) = s.get(*i) {
                            if b == b'>' {
                                *i += 1;
                                break;
                            }
                            let target = args.as_deref_mut().and_then(|a| a.get_mut(k));
                            external_arg(s, i, target);
                            k += 1;
                        }
                    }
                    b'.' => {
                        let _ = external_mark(s, i);
                    }
                    _ => {}
                }
            }
        }
        b'T' => {
            let tag = external_mark(s, i);
            external_set(&mut nt, tag);
            while let Some(&b) = s.get(*i) {
                *i += 1;
                if b == b';' {
                    break;
                }
            }
        }
        b'[' => {
            let tag = external_mark(s, i);
            external_set(&mut nt, tag);
            let component = match nt {
                Some(NType {
                    kind: NKind::Array(c),
                    ..
                }) => Some(&mut **c),
                _ => None,
            };
            external_type(s, i, component);
        }
        _ => {}
    }
}

fn external_arg(s: &[u8], i: &mut usize, mut nt: Option<&mut NType>) {
    match s.get(*i) {
        Some(b'*') => {
            *i += 1;
            let tag = external_mark(s, i);
            external_set(&mut nt, tag);
        }
        Some(b'+' | b'-') => {
            *i += 1;
            let tag = external_mark(s, i);
            external_set(&mut nt, tag);
            let bound = match nt {
                Some(NType {
                    kind: NKind::Wildcard(_, Some(b)),
                    ..
                }) => Some(&mut **b),
                _ => None,
            };
            external_type(s, i, bound);
        }
        _ => external_type(s, i, nt),
    }
}

fn external_method(sig: &str, params: &mut [NType], ret: &mut NType) {
    let s = sig.as_bytes();
    let mut i = 0;
    if s.first() == Some(&b'<') {
        let mut depth = 0;
        while let Some(&b) = s.get(i) {
            i += 1;
            match b {
                b'<' => depth += 1,
                b'>' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    if s.get(i) != Some(&b'(') {
        return;
    }
    i += 1;
    let mut k = 0;
    while s.get(i).is_some_and(|b| *b != b')') {
        external_type(s, &mut i, params.get_mut(k));
        k += 1;
    }
    i += 1;
    external_type(s, &mut i, Some(ret));
}
