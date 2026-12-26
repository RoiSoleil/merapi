use std::path::PathBuf;
use std::sync::Arc;

use merapi_classfile::{
    Annotation, Annotations, Attribute, ClassFile, ConstantPool, ElementValue, MethodDescriptor,
    MethodSignature,
};

use crate::error::BadClassDetail;
use crate::flags::Flags;
use crate::ids::{ClassId, ModuleId};
use crate::model::{Model, Peeked};
use crate::symbols::Nesting;
use merapi_span::Symbol;
use rustc_hash::FxHashMap;

const VERSIONED: &[(&str, u16, bool, bool)] = &[
    ("EnclosingMethod", 49, true, false),
    ("Signature", 49, true, true),
    ("AnnotationDefault", 49, true, true),
    ("RuntimeInvisibleAnnotations", 49, true, true),
    ("RuntimeInvisibleParameterAnnotations", 49, true, true),
    ("RuntimeVisibleAnnotations", 49, true, true),
    ("RuntimeVisibleParameterAnnotations", 49, true, true),
    ("Annotation", 49, true, true),
    ("Bridge", 49, false, true),
    ("Enum", 49, true, true),
    ("Varargs", 49, true, true),
    ("RuntimeVisibleTypeAnnotations", 52, true, true),
    ("RuntimeInvisibleTypeAnnotations", 52, true, true),
    ("MethodParameters", 52, false, true),
    ("Module", 53, true, false),
    ("ModuleResolution", 53, true, false),
    ("Record", 58, true, false),
    ("PermittedSubclasses", 59, true, false),
];

const SYNTHETIC_OR_MANDATED: u16 = 0x1000 | 0x8000;

#[derive(Clone, Debug)]
pub(crate) struct AnnotationProxy {
    ty: String,
    pairs: Vec<(String, Vec<ValueProxy>)>,
    elements: bool,
    pending: u16,
}

impl AnnotationProxy {
    fn has_enum(&self) -> bool {
        self.pairs
            .iter()
            .flat_map(|(_, v)| v)
            .any(ValueProxy::has_enum)
    }
}

#[derive(Clone, Debug)]
enum ValueProxy {
    Enum(String, String),
    Annotation(AnnotationProxy),
}

impl ValueProxy {
    fn has_enum(&self) -> bool {
        match self {
            ValueProxy::Enum(..) => true,
            ValueProxy::Annotation(a) => a.has_enum(),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct ParamAnnotations {
    init: bool,
    descriptor: usize,
    signature_index: Option<u16>,
    signature: Option<usize>,
    method_parameters: Option<Vec<u16>>,
    count: Option<usize>,
    mismatches: usize,
}

impl ParamAnnotations {
    fn may_mismatch(&self, member_inner: bool) -> bool {
        let adjusted = usize::from(self.init && member_inner);
        let descriptor = self.descriptor.saturating_sub(adjusted);
        let count = self.signature.unwrap_or(descriptor);
        self.mismatches > 0 || self.count.is_some_and(|len| len != count)
    }
}

#[derive(Clone, Debug)]
struct InnerEntry {
    member: String,
    is_static: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ClassfileNotes {
    future: Vec<(&'static str, u16)>,
    major: u16,
    minor: u16,
    access: u16,
    full: bool,
    annotations: Vec<(Option<usize>, Vec<AnnotationProxy>)>,
    params: Vec<ParamAnnotations>,
    inner: Vec<InnerEntry>,
}

#[derive(Clone, Copy, Debug)]
pub struct ClassfileLintOptions {
    pub javac: u32,
    pub lint: bool,
    pub save_parameter_names: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClassfileFinding {
    FutureAttr {
        file: PathBuf,
        name: &'static str,
        major: u16,
        class_major: u16,
        class_minor: u16,
    },
    AnnotationMethodNotFound {
        file: PathBuf,
        annotation: String,
        element: String,
        missing: Option<String>,
    },
    UnknownEnumConstant {
        file: PathBuf,
        current: PathBuf,
        enum_type: String,
        name: String,
        missing: Option<String>,
    },
    InconsistentInnerClasses {
        file: PathBuf,
        member: String,
        display: String,
    },
    ParamAnnotationsMismatch {
        file: PathBuf,
    },
    ParamAnnotationsDropped {
        file: PathBuf,
    },
}

fn descriptor_class(desc: &str) -> Option<String> {
    desc.strip_prefix('L')
        .and_then(|d| d.strip_suffix(';'))
        .map(str::to_string)
}

fn value(cp: &ConstantPool<'_>, v: &ElementValue<'_>, out: &mut Vec<ValueProxy>) {
    match v {
        ElementValue::Enum {
            type_name,
            const_name,
        } => {
            if let (Ok(t), Ok(c)) = (cp.utf8(*type_name), cp.utf8(*const_name))
                && let Some(t) = descriptor_class(&t.to_str_lossy())
            {
                out.push(ValueProxy::Enum(t, c.to_str_lossy().to_string()));
            }
        }
        ElementValue::Annotation(a) => {
            if let Some(a) = annotation(cp, a) {
                out.push(ValueProxy::Annotation(a));
            }
        }
        ElementValue::Array(values) => {
            for v in values.iter().flatten() {
                value(cp, &v, out);
            }
        }
        _ => {}
    }
}

fn annotation(cp: &ConstantPool<'_>, a: &Annotation<'_>) -> Option<AnnotationProxy> {
    let ty = descriptor_class(&cp.utf8(a.type_index).ok()?.to_str_lossy())?;
    let mut pairs = Vec::new();
    for pair in a.elements.iter().flatten() {
        let name = cp.utf8(pair.name_index).ok()?.to_str_lossy().to_string();
        let mut values = Vec::new();
        value(cp, &pair.value, &mut values);
        pairs.push((name, values));
    }
    Some(AnnotationProxy {
        ty,
        elements: !pairs.is_empty(),
        pairs,
        pending: 0,
    })
}

fn raw_has_enum(a: &Annotation<'_>) -> bool {
    a.elements
        .iter()
        .flatten()
        .any(|pair| value_has_enum(&pair.value))
}

fn value_has_enum(v: &ElementValue<'_>) -> bool {
    match v {
        ElementValue::Enum { .. } => true,
        ElementValue::Annotation(a) => raw_has_enum(a),
        ElementValue::Array(values) => values.iter().flatten().any(|v| value_has_enum(&v)),
        _ => false,
    }
}

fn annotations(
    cp: &ConstantPool<'_>,
    list: &Annotations<'_>,
    full: bool,
    out: &mut Vec<AnnotationProxy>,
) {
    for a in list.iter().flatten() {
        if full || raw_has_enum(&a) {
            if let Some(a) = annotation(cp, &a) {
                out.push(a);
            }
        } else if !a.elements.is_empty() {
            out.push(AnnotationProxy {
                ty: String::new(),
                pairs: Vec::new(),
                elements: true,
                pending: a.type_index,
            });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Class,
    Field,
    Method,
}

fn versioned(
    cp: &ConstantPool<'_>,
    attr: &Attribute<'_>,
) -> Option<&'static (&'static str, u16, bool, bool)> {
    let name: &[u8] = match attr {
        Attribute::EnclosingMethod(_) => b"EnclosingMethod",
        Attribute::Signature(_) => b"Signature",
        Attribute::AnnotationDefault(_) => b"AnnotationDefault",
        Attribute::RuntimeInvisibleAnnotations(_) => b"RuntimeInvisibleAnnotations",
        Attribute::RuntimeVisibleAnnotations(_) => b"RuntimeVisibleAnnotations",
        Attribute::RuntimeInvisibleParameterAnnotations(_) => {
            b"RuntimeInvisibleParameterAnnotations"
        }
        Attribute::RuntimeVisibleParameterAnnotations(_) => b"RuntimeVisibleParameterAnnotations",
        Attribute::RuntimeVisibleTypeAnnotations(_) => b"RuntimeVisibleTypeAnnotations",
        Attribute::RuntimeInvisibleTypeAnnotations(_) => b"RuntimeInvisibleTypeAnnotations",
        Attribute::MethodParameters(_) => b"MethodParameters",
        Attribute::Module(_) => b"Module",
        Attribute::Record(_) => b"Record",
        Attribute::PermittedSubclasses(_) => b"PermittedSubclasses",
        Attribute::Unknown { name_index, .. } => cp.utf8(*name_index).ok()?.as_bytes(),
        _ => return None,
    };
    VERSIONED.iter().find(|(n, ..)| n.as_bytes() == name)
}

pub(crate) struct Collector {
    notes: ClassfileNotes,
    method: ParamAnnotations,
    parameters: Vec<Vec<AnnotationProxy>>,
    strict: Option<Strict>,
    pub(crate) error: Option<BadClassDetail>,
}

struct Strict {
    this_name: String,
    member_inner: bool,
    class_signature: Option<String>,
    field: Symbol,
    name: Symbol,
    descriptor: Symbol,
    access: u16,
    is_member: bool,
    members: Vec<Member>,
    outer_signatures: Vec<(String, String)>,
    unresolved: bool,
}

impl Strict {
    fn this_display(&self, raw: bool) -> String {
        let own = self
            .members
            .iter()
            .find(|m| m.inner == self.this_name && !m.outer_failed);
        match own {
            Some(_) if raw => Printer {
                raw,
                vars: Vec::new(),
                members: &self.members,
            }
            .class_name(&self.this_name),
            Some(m) => m.name.clone(),
            None if raw => self.this_name.replace('/', "."),
            None => self
                .this_name
                .rsplit('/')
                .next()
                .unwrap_or(&self.this_name)
                .to_string(),
        }
    }
}

struct Member {
    inner: String,
    outer: String,
    name: String,
    is_static: bool,
    failed: bool,
    outer_failed: bool,
}

struct Printer<'a> {
    raw: bool,
    vars: Vec<String>,
    members: &'a [Member],
}

struct TypeParam {
    name: String,
    bounds: Vec<String>,
    used: Vec<String>,
}

type TypeParams = Vec<TypeParam>;

impl Printer<'_> {
    fn member(&self, internal: &str) -> Option<&Member> {
        self.members
            .iter()
            .find(|m| m.inner == internal && !m.outer_failed)
    }

    fn class_name(&self, internal: &str) -> String {
        match self.member(internal) {
            Some(m) if self.raw => format!("{}.{}", self.class_name(&m.outer), m.name),
            Some(m) if m.is_static || m.failed => m.name.clone(),
            Some(m) => format!("{}.{}", self.class_name(&m.outer), m.name),
            None if self.raw => internal.replace('/', "."),
            None => internal.rsplit('/').next().unwrap_or(internal).to_string(),
        }
    }

    fn ty(&mut self, s: &[u8], at: &mut usize) -> Option<String> {
        let c = *s.get(*at)?;
        *at += 1;
        let base = match c {
            b'B' => "byte",
            b'C' => "char",
            b'D' => "double",
            b'F' => "float",
            b'I' => "int",
            b'J' => "long",
            b'S' => "short",
            b'Z' => "boolean",
            b'V' => "void",
            b'[' => return Some(format!("{}[]", self.ty(s, at)?)),
            b'T' => {
                let end = *at + s[*at..].iter().position(|&b| b == b';')?;
                let name = std::str::from_utf8(&s[*at..end]).ok()?.to_string();
                *at = end + 1;
                if !self.vars.contains(&name) {
                    self.vars.push(name.clone());
                }
                return Some(name);
            }
            b'L' => return self.class(s, at),
            _ => return None,
        };
        Some(base.to_string())
    }

    fn class(&mut self, s: &[u8], at: &mut usize) -> Option<String> {
        let mut out = String::new();
        let mut flat = String::new();
        let mut internal = String::new();
        let mut first = true;
        loop {
            let end = *at
                + s[*at..]
                    .iter()
                    .position(|&b| matches!(b, b'<' | b';' | b'.'))?;
            let name = std::str::from_utf8(&s[*at..end]).ok()?;
            *at = end;
            if first {
                internal = name.to_string();
                flat = self.class_name(name);
                out.clone_from(&flat);
            } else {
                internal.push('$');
                internal.push_str(name);
                match self.member(&internal) {
                    Some(m) if self.raw || !(m.is_static || m.failed) => {
                        out = format!("{out}.{name}");
                        flat = self.class_name(&internal);
                    }
                    Some(_) => {
                        flat = self.class_name(&internal);
                        out.clone_from(&flat);
                    }
                    None => {
                        flat.push('$');
                        flat.push_str(name);
                        out.clone_from(&flat);
                    }
                }
            }
            first = false;
            if s.get(*at) == Some(&b'<') {
                *at += 1;
                let mut args = Vec::new();
                while s.get(*at) != Some(&b'>') {
                    let arg = match *s.get(*at)? {
                        b'*' => {
                            *at += 1;
                            "?".to_string()
                        }
                        b'+' => {
                            *at += 1;
                            format!("? extends {}", self.ty(s, at)?)
                        }
                        b'-' => {
                            *at += 1;
                            format!("? super {}", self.ty(s, at)?)
                        }
                        _ => self.ty(s, at)?,
                    };
                    args.push(arg);
                }
                *at += 1;
                out.push('<');
                out.push_str(&args.join(","));
                out.push('>');
            }
            match *s.get(*at)? {
                b';' => {
                    *at += 1;
                    return Some(out);
                }
                b'.' => *at += 1,
                _ => return None,
            }
        }
    }

    fn type_params(&mut self, s: &[u8], at: &mut usize) -> Option<TypeParams> {
        let mut out = Vec::new();
        if s.get(*at) != Some(&b'<') {
            return Some(out);
        }
        *at += 1;
        while s.get(*at) != Some(&b'>') {
            let end = *at + s[*at..].iter().position(|&b| b == b':')?;
            let name = std::str::from_utf8(&s[*at..end]).ok()?.to_string();
            *at = end + 1;
            let mut bounds = Vec::new();
            let outer = std::mem::take(&mut self.vars);
            if s.get(*at) != Some(&b':') {
                bounds.push(self.ty(s, at)?);
            }
            while s.get(*at) == Some(&b':') {
                *at += 1;
                bounds.push(self.ty(s, at)?);
            }
            let used = std::mem::replace(&mut self.vars, outer);
            out.push(TypeParam { name, bounds, used });
        }
        *at += 1;
        Some(out)
    }

    fn method(&mut self, sig: &str) -> Option<(TypeParams, Vec<String>)> {
        let s = sig.as_bytes();
        let mut at = 0;
        let tparams = self.type_params(s, &mut at)?;
        if s.get(at) != Some(&b'(') {
            return None;
        }
        at += 1;
        let mut out = Vec::new();
        while s.get(at) != Some(&b')') {
            out.push(self.ty(s, &mut at)?);
        }
        Some((tparams, out))
    }
}

impl Collector {
    pub(crate) fn new(major: u16, minor: u16, access: u16, full: bool) -> Collector {
        Collector {
            notes: ClassfileNotes {
                major,
                minor,
                access,
                full,
                ..ClassfileNotes::default()
            },
            method: ParamAnnotations::default(),
            parameters: Vec::new(),
            strict: None,
            error: None,
        }
    }

    pub(crate) fn reject_param_annotations(&mut self, this_name: &str) {
        self.strict = Some(Strict {
            this_name: this_name.to_string(),
            member_inner: false,
            class_signature: None,
            field: Symbol::intern(""),
            name: Symbol::intern(""),
            descriptor: Symbol::intern(""),
            access: 0,
            is_member: false,
            members: Vec::new(),
            outer_signatures: Vec::new(),
            unresolved: false,
        });
    }

    pub(crate) fn begin_method(&mut self, name: Symbol, descriptor: Symbol, access: u16) {
        if let Some(strict) = &mut self.strict {
            strict.name = name;
            strict.descriptor = descriptor;
            strict.access = access;
        }
    }

    fn method_display(&self, cp: &ConstantPool<'_>, raw: bool) -> (String, String, bool) {
        let Some(strict) = &self.strict else {
            return (String::new(), String::new(), false);
        };
        let name = if strict.name.as_str() == "<init>" {
            strict.this_display(raw)
        } else {
            strict.name.as_str().to_string()
        };
        let members: &[Member] = if strict.is_member {
            &strict.members
        } else {
            &[]
        };
        let mut printer = Printer {
            raw,
            vars: Vec::new(),
            members,
        };
        let signature = self
            .method
            .signature_index
            .and_then(|i| cp.utf8(i).ok())
            .map(|t| t.to_str_lossy().to_string());
        let (tparams, mut params) = match &signature {
            Some(sig) => printer.method(sig).unwrap_or_default(),
            None => {
                let (tparams, mut params) = printer
                    .method(strict.descriptor.as_str())
                    .unwrap_or_default();
                if strict.name.as_str() == "<init>" && strict.member_inner && !params.is_empty() {
                    params.remove(0);
                }
                (tparams, params)
            }
        };
        if strict.access & 0x0080 != 0
            && let Some(last) = params.last_mut()
            && let Some(element) = last.strip_suffix("[]")
        {
            *last = format!("{element}...");
        }
        let prefix = if tparams.is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = tparams.iter().map(|p| p.name.as_str()).collect();
            format!("<{}>", names.join(","))
        };
        let shown = format!("{prefix}{name}({})", params.join(","));
        if raw {
            return (shown, String::new(), false);
        }
        let mut seeds: Vec<String> = tparams.iter().map(|p| p.name.clone()).collect();
        for v in &printer.vars {
            if !seeds.contains(v) {
                seeds.push(v.clone());
            }
        }
        let mut scopes: Vec<(String, TypeParams)> = vec![(format!("method {shown}"), tparams)];
        let this_kind = format!("class {}", strict.this_display(false));
        let mut sigs: Vec<(String, &str)> = Vec::new();
        if let Some(sig) = &strict.class_signature {
            sigs.push((this_kind, sig));
        }
        for (outer, sig) in &strict.outer_signatures {
            sigs.push((format!("class {}", printer.class_name(outer)), sig));
        }
        for (owner, sig) in sigs {
            let mut at = 0;
            let params = printer
                .type_params(sig.as_bytes(), &mut at)
                .unwrap_or_default();
            scopes.push((owner, params));
        }
        let find = |v: &str| {
            scopes
                .iter()
                .find_map(|(owner, ps)| ps.iter().find(|p| p.name == v).map(|p| (owner, p)))
        };
        let mut order: Vec<String> = Vec::new();
        let mut stack: Vec<String> = seeds.into_iter().rev().collect();
        let mut unresolved = false;
        while let Some(v) = stack.pop() {
            if order.contains(&v) {
                continue;
            }
            let Some((_, p)) = find(&v) else {
                unresolved = true;
                continue;
            };
            order.push(v);
            for u in p.used.iter().rev() {
                stack.push(u.clone());
            }
        }
        let mut lines = Vec::new();
        for v in &order {
            let Some((owner, p)) = find(v) else {
                continue;
            };
            let bounds = if p.bounds.is_empty() {
                "Object".to_string()
            } else {
                p.bounds.join(",")
            };
            lines.push(format!("\n    {v} extends {bounds} declared in {owner}"));
        }
        if order.is_empty() {
            return (shown, String::new(), unresolved);
        }
        let head = if order.len() == 1 {
            format!("\n  where {} is a type-variable:", order[0])
        } else {
            format!("\n  where {} are type-variables:", order.join(","))
        };
        (shown, head + &lines.concat(), unresolved)
    }

    pub(crate) fn enclosing_classes(&self) -> Vec<String> {
        let Some(strict) = &self.strict else {
            return Vec::new();
        };
        if !strict.unresolved {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut current = strict.this_name.as_str();
        while let Some(m) = strict
            .members
            .iter()
            .find(|m| m.inner == current && !m.is_static)
        {
            out.push(m.outer.clone());
            current = &m.outer;
        }
        out
    }

    pub(crate) fn rerender(&mut self, cp: &ConstantPool<'_>, signatures: Vec<(String, String)>) {
        if let Some(strict) = &mut self.strict {
            strict.outer_signatures = signatures;
            strict.unresolved = false;
        }
        self.bad_param_annotations(cp);
    }

    pub(crate) fn begin_field(&mut self, name: Symbol) {
        if let Some(strict) = &mut self.strict {
            strict.field = name;
        }
    }

    fn bad_param_annotations_at(&mut self, cp: &ConstantPool<'_>, place: Place) {
        let Some(strict) = &self.strict else {
            return;
        };
        let (text, raw) = match place {
            Place::Method => return self.bad_param_annotations(cp),
            Place::Field => (
                strict.field.as_str().to_string(),
                strict.field.as_str().to_string(),
            ),
            Place::Class => (strict.this_display(false), strict.this_display(true)),
        };
        self.error = Some(BadClassDetail {
            text: format!("bad RuntimeInvisibleParameterAnnotations attribute: {text}"),
            raw: format!("(compiler.misc.bad.runtime.invisible.param.annotations: {raw})"),
            where_clause: String::new(),
        });
    }

    fn bad_param_annotations(&mut self, cp: &ConstantPool<'_>) {
        let (text, where_clause, unresolved) = self.method_display(cp, false);
        let (raw, _, _) = self.method_display(cp, true);
        if let Some(strict) = &mut self.strict {
            strict.unresolved = unresolved;
        }
        self.error = Some(BadClassDetail {
            text: format!("bad RuntimeInvisibleParameterAnnotations attribute: {text}"),
            raw: format!("(compiler.misc.bad.runtime.invisible.param.annotations: {raw})"),
            where_clause,
        });
    }

    pub(crate) fn attribute(&mut self, cp: &ConstantPool<'_>, attr: &Attribute<'_>, place: Place) {
        let notes = &mut self.notes;
        if notes.major < 59
            && let Some(&(known, major, on_class, on_member)) = versioned(cp, attr)
            && (if place == Place::Class {
                on_class
            } else {
                on_member
            })
            && notes.major < major
        {
            if notes.full {
                notes.future.push((known, major));
            }
            return;
        }
        match attr {
            Attribute::RuntimeVisibleAnnotations(a) | Attribute::RuntimeInvisibleAnnotations(a) => {
                let mut list = Vec::new();
                annotations(cp, a, notes.full, &mut list);
                if !list.is_empty() {
                    notes.annotations.push((None, list));
                }
            }
            Attribute::RuntimeVisibleParameterAnnotations(p)
            | Attribute::RuntimeInvisibleParameterAnnotations(p) => {
                let m = &mut self.method;
                match m.count {
                    None => m.count = Some(p.len()),
                    Some(n) if n != p.len() && self.strict.is_some() => {
                        self.bad_param_annotations_at(cp, place);
                        return;
                    }
                    Some(n) if n != p.len() => {
                        m.count = None;
                        m.mismatches += 1;
                        self.parameters.clear();
                        return;
                    }
                    Some(_) => {}
                }
                if self.parameters.len() < p.len() {
                    self.parameters.resize_with(p.len(), Vec::new);
                }
                for (list, out) in p.iter().zip(self.parameters.iter_mut()) {
                    if let Ok(list) = list {
                        annotations(cp, &list, notes.full, out);
                    }
                }
            }
            Attribute::Signature(index) if place == Place::Method => {
                self.method.signature_index = Some(*index);
            }
            Attribute::Signature(index) if place == Place::Class => {
                if let Some(strict) = &mut self.strict {
                    strict.class_signature =
                        cp.utf8(*index).ok().map(|t| t.to_str_lossy().to_string());
                }
            }
            Attribute::MethodParameters(table) if place == Place::Method => {
                self.method.method_parameters =
                    Some(table.iter().map(|p| p.access_flags).collect());
            }
            Attribute::AnnotationDefault(v) => {
                if !notes.full && !value_has_enum(v) {
                    return;
                }
                let mut values = Vec::new();
                value(cp, v, &mut values);
                if notes.full || values.iter().any(ValueProxy::has_enum) {
                    notes.annotations.push((
                        None,
                        vec![AnnotationProxy {
                            ty: String::new(),
                            pairs: vec![(String::new(), values)],
                            elements: true,
                            pending: 0,
                        }],
                    ));
                }
            }
            Attribute::Record(components) if place == Place::Class => {
                for component in components.iter().flatten() {
                    for raw in component.attributes.iter() {
                        if let Ok(attr) = raw.decode(cp) {
                            self.attribute(cp, &attr, Place::Field);
                        }
                    }
                }
            }
            Attribute::InnerClasses(table)
                if place == Place::Class && self.strict.is_some() && !notes.full =>
            {
                self.own_inner_entry(cp, table);
            }
            Attribute::InnerClasses(table) if place == Place::Class && notes.full => {
                self.own_inner_entry(cp, table);
                let notes = &mut self.notes;
                for entry in table.iter() {
                    let Ok(Some(outer)) = cp.optional_class_name(entry.outer_class) else {
                        continue;
                    };
                    let name = match entry.inner_name {
                        0 => "1".to_string(),
                        index => match cp.utf8(index) {
                            Ok(name) if !name.as_bytes().is_empty() => {
                                name.to_str_lossy().to_string()
                            }
                            Ok(_) => "1".to_string(),
                            Err(_) => continue,
                        },
                    };
                    notes.inner.push(InnerEntry {
                        member: format!("{}${name}", outer.to_str_lossy()),
                        is_static: entry.access_flags & 0x0008 != 0,
                    });
                }
            }
            _ => {}
        }
    }

    fn own_inner_entry(
        &mut self,
        cp: &ConstantPool<'_>,
        table: &merapi_classfile::Table<'_, merapi_classfile::InnerClass>,
    ) {
        let Some(strict) = &mut self.strict else {
            return;
        };
        for entry in table.iter() {
            let Ok(Some(outer)) = cp.optional_class_name(entry.outer_class) else {
                continue;
            };
            if let Ok(inner) = cp.class_name(entry.inner_class)
                && inner.as_bytes() == strict.this_name.as_bytes()
            {
                strict.member_inner = entry.access_flags & (0x0008 | 0x0200) == 0;
                strict.is_member = true;
            }
            let name = match entry.inner_name {
                0 => "1".to_string(),
                index => match cp.utf8(index) {
                    Ok(name) if !name.as_bytes().is_empty() => name.to_str_lossy().to_string(),
                    Ok(_) => "1".to_string(),
                    Err(_) => continue,
                },
            };
            let outer = outer.to_str_lossy().to_string();
            strict.members.push(Member {
                inner: format!("{outer}${name}"),
                outer,
                name,
                is_static: entry.access_flags & 0x0008 != 0,
                failed: false,
                outer_failed: false,
            });
        }
    }

    pub(crate) fn mark_failed(&mut self, failed: impl Fn(&str) -> bool) {
        if let Some(strict) = &mut self.strict
            && strict.is_member
        {
            for m in &mut strict.members {
                m.failed = m.inner != strict.this_name && failed(&m.inner);
                m.outer_failed = m.outer != strict.this_name && failed(&m.outer);
            }
        }
    }

    pub(crate) fn end_method(&mut self, cp: &ConstantPool<'_>, name: &[u8], descriptor: &str) {
        if let Some(strict) = &self.strict
            && let Some(len) = self.method.count
        {
            let signature = self
                .method
                .signature_index
                .and_then(|i| cp.utf8(i).ok())
                .and_then(|t| {
                    MethodSignature::parse(&t.to_str_lossy())
                        .ok()
                        .map(|s| s.parameters.len())
                });
            let adjusted = usize::from(name == b"<init>" && strict.member_inner);
            let count = signature.unwrap_or_else(|| {
                MethodDescriptor::parse(descriptor)
                    .map_or(0, |d| d.parameters.len())
                    .saturating_sub(adjusted)
            });
            if len < count {
                let flat = strict.this_name.replace('/', ".");
                self.error = Some(BadClassDetail {
                    text: format!("class file is invalid for class {flat}"),
                    raw: format!("(compiler.misc.bad.class.file: {flat})"),
                    where_clause: String::new(),
                });
                return;
            }
            if len > count {
                self.bad_param_annotations(cp);
                return;
            }
        }
        let mut params = std::mem::take(&mut self.method);
        let parameters = std::mem::take(&mut self.parameters);
        if params.count.is_none() && params.mismatches == 0 {
            return;
        }
        if !self.notes.full && !parameters.iter().flatten().any(AnnotationProxy::has_enum) {
            return;
        }
        let group = Some(self.notes.params.len());
        for list in parameters.into_iter().filter(|l| !l.is_empty()) {
            self.notes.annotations.push((group, list));
        }
        params.init = name == b"<init>";
        params.descriptor = MethodDescriptor::parse(descriptor).map_or(0, |d| d.parameters.len());
        if let Some(text) = params.signature_index.and_then(|i| cp.utf8(i).ok())
            && let Ok(sig) = MethodSignature::parse(&text.to_str_lossy())
        {
            params.signature = Some(sig.parameters.len());
        }
        self.notes.params.push(params);
    }

    pub(crate) fn finish(mut self, cp: &ConstantPool<'_>) -> Option<ClassfileNotes> {
        let notes = &mut self.notes;
        if self.method.mismatches > 0 {
            notes.params.push(ParamAnnotations {
                count: None,
                ..self.method
            });
        }
        let keep = if notes.full {
            !notes.future.is_empty()
                || !notes.annotations.is_empty()
                || !notes.params.is_empty()
                || !notes.inner.is_empty()
        } else {
            notes
                .annotations
                .iter()
                .flat_map(|(_, list)| list)
                .any(AnnotationProxy::has_enum)
        };
        if !keep {
            return None;
        }
        for a in self.notes.annotations.iter_mut().flat_map(|(_, list)| list) {
            if a.pending != 0 {
                if let Ok(ty) = cp.utf8(a.pending)
                    && let Some(ty) = descriptor_class(&ty.to_str_lossy())
                {
                    a.ty = ty;
                } else {
                    a.elements = false;
                }
                a.pending = 0;
            }
        }
        Some(self.notes)
    }
}

impl Model {
    pub(crate) fn record_classfile_notes(
        &self,
        class: ClassId,
        file: PathBuf,
        notes: ClassfileNotes,
        member_inner: bool,
    ) {
        let found = self.search_notes(class, &notes, member_inner);
        if !found.clean && self.shows_classfile_lint() {
            self.track_completion_reads();
        }
        let inert = found.clean && !found.open;
        if !inert {
            self.mark_noted(class);
            self.cited_enums.lock().push(CitedEnums {
                class,
                clean: found.clean,
                undeclared: found.undeclared,
                touched: found.touched,
            });
        }
        self.classfile_notes
            .lock()
            .push((class, file, notes, inert));
    }

    pub fn ambiguous_enum_reads(&self) -> bool {
        if !self.shows_classfile_lint() {
            return false;
        }
        let cited = self.cited_enums.lock();
        let read = |class: ClassId| self.first_read(class);
        cited.iter().filter(|c| c.undeclared).any(|undeclared| {
            let mut clean = cited.iter().filter(|c| c.clean);
            clean.any(|c| {
                read(c.class) > read(undeclared.class)
                    && c.touched.iter().any(|t| undeclared.touched.contains(t))
            })
        })
    }

    fn search_notes(&self, class: ClassId, notes: &ClassfileNotes, member_inner: bool) -> Found {
        let _peek = crate::reads::Peek::start();
        let mut known = self.cited_classes.lock();
        let mut search = Search {
            known: &mut known,
            walked: Vec::new(),
            sources: Vec::new(),
            open: false,
            undeclared: false,
            touched: Vec::new(),
        };
        let clean = self.clean_notes(notes, member_inner, &mut search);
        let Search {
            walked,
            sources,
            open,
            undeclared,
            touched,
            ..
        } = search;
        if clean && !open {
            for class in walked {
                if let Some(Cited::Read(shape)) = known.get_mut(&class) {
                    shape.settled = true;
                }
            }
        }
        drop(known);
        if !sources.is_empty() {
            self.cite_sources(class, sources);
        }
        Found {
            clean,
            open,
            undeclared,
            touched,
        }
    }

    fn clean_notes(
        &self,
        notes: &ClassfileNotes,
        member_inner: bool,
        search: &mut Search<'_>,
    ) -> bool {
        let mut clean = true;
        if notes.full {
            let drops = !self.rejects_param_annotations()
                && notes.params.iter().any(|p| p.may_mismatch(member_inner));
            let inner = || {
                let class = |entry: &InnerEntry| self.enter_class(ModuleId::UNNAMED, &entry.member);
                let defined = |id| matches!(self.peek_source(id).0, Peeked::Source);
                notes.inner.iter().map(class).any(defined)
            };
            clean = !drops && notes.future.is_empty() && !inner();
        }
        for a in notes.annotations.iter().flat_map(|(_, list)| list) {
            if a.ty.is_empty() {
                for (_, values) in &a.pairs {
                    clean &= self.clean_values(values, notes.full, search);
                }
            } else {
                clean &= self.clean_annotation(a, notes.full, search);
            }
        }
        clean
    }

    fn clean_annotation(&self, a: &AnnotationProxy, full: bool, search: &mut Search<'_>) -> bool {
        if !a.elements && a.pairs.is_empty() {
            return true;
        }
        let id = self.enter_class(ModuleId::UNNAMED, &a.ty);
        search.touch(id);
        self.search_source(id, search);
        let mut clean = match self.cited(id, search) {
            Cited::Missing => !full || self.ignores_missing_annotations(),
            Cited::Unreadable | Cited::Source => false,
            Cited::Read(shape) => {
                !full
                    || a.pairs
                        .iter()
                        .all(|(name, _)| shape.elements.iter().any(|e| **e == **name))
            }
        };
        clean &= self.clean_class(id, search);
        for (_, values) in &a.pairs {
            clean &= self.clean_values(values, full, search);
        }
        clean
    }

    fn clean_values(&self, values: &[ValueProxy], full: bool, search: &mut Search<'_>) -> bool {
        let mut clean = true;
        for value in values {
            clean &= match value {
                ValueProxy::Annotation(a) => self.clean_annotation(a, full, search),
                ValueProxy::Enum(ty, name) => {
                    let id = self.enter_class(ModuleId::UNNAMED, ty);
                    self.search_source(id, search);
                    let declared = match self.cited(id, search) {
                        Cited::Read(shape) => shape.fields.iter().any(|f| **f == **name),
                        _ => false,
                    };
                    search.touch(id);
                    search.undeclared |= !declared;
                    self.search_element(ty, search);
                    self.clean_class(id, search) && declared
                }
            };
        }
        clean
    }

    fn search_element(&self, name: &str, search: &mut Search<'_>) {
        const COMPLETE: [&str; 3] = [
            "java/lang/String",
            "java/lang/Class",
            "java/lang/annotation/RetentionPolicy",
        ];
        if COMPLETE.contains(&name) {
            return;
        }
        let id = self.enter_class(ModuleId::UNNAMED, name);
        let targets = name == "java/lang/annotation/ElementType";
        let complete = match self.cited(id, search) {
            Cited::Read(shape) if targets => {
                shape.fields.iter().any(|f| &**f == "RECORD_COMPONENT")
            }
            Cited::Read(shape) => shape.annotation && !shape.enumerates,
            _ => false,
        };
        search.open |= !complete;
    }

    fn clean_class(&self, class: ClassId, search: &mut Search<'_>) -> bool {
        let Cited::Read(shape) = self.cited(class, search) else {
            return true;
        };
        let (settled, notes, results) = (shape.settled, shape.notes.clone(), shape.results.clone());
        if settled || search.walked.contains(&class) {
            return true;
        }
        search.walked.push(class);
        let mut clean = self.clean_enclosing(class, search);
        for result in results.iter() {
            self.search_element(result, search);
        }
        if let Some(notes) = notes {
            clean &= self.clean_notes(&notes, false, search);
        }
        clean
    }

    fn clean_enclosing(&self, class: ClassId, search: &mut Search<'_>) -> bool {
        let name = self.class_name(class).as_str();
        let short = name.rfind('/').map_or(0, |i| i + 1);
        let module = self.class_module(class);
        let mut clean = true;
        for (cut, _) in name[short..].match_indices('$').filter(|(cut, _)| *cut > 0) {
            let outer = self.enter_class(module, &name[..short + cut]);
            clean &= match self.cited(outer, search) {
                Cited::Missing => true,
                Cited::Unreadable | Cited::Source => false,
                Cited::Read(_) => self.clean_class(outer, search),
            };
        }
        clean
    }

    fn search_source(&self, class: ClassId, search: &mut Search<'_>) {
        if matches!(self.cited(class, search), Cited::Source) && !search.sources.contains(&class) {
            search.sources.push(class);
        }
    }

    fn cited<'a>(&self, class: ClassId, search: &'a mut Search<'_>) -> &'a Cited {
        search
            .known
            .entry(class)
            .or_insert_with(|| self.read_cited(class))
    }

    fn read_cited(&self, class: ClassId) -> Cited {
        let (source, pending) = self.peek_source(class);
        match source {
            Peeked::Missing if pending.is_some() => return Cited::Source,
            Peeked::Missing => return Cited::Missing,
            _ => {}
        }
        let bytes = self.cited_bytes(class, source);
        let shape = bytes.and_then(|(bytes, notes)| self.cited_shape(class, &bytes, notes));
        shape.map_or(Cited::Unreadable, Cited::Read)
    }

    fn cited_shape(&self, class: ClassId, bytes: &[u8], noted: bool) -> Option<CitedShape> {
        let cf = ClassFile::parse(bytes).ok()?;
        let cp = &cf.constant_pool;
        let name = self.class_name(class);
        let readable = cf.name().is_ok_and(|this| this == name.as_str());
        if !readable || noted && !self.plain_class_version(cf.major_version, cf.minor_version) {
            return None;
        }
        let mut shape = CitedShape {
            annotation: cf.access_flags & 0x2000 != 0,
            ..CitedShape::default()
        };
        let mut results: Vec<Box<str>> = Vec::new();
        let (full, reject) = (
            self.classfile_lint_given(),
            self.rejects_param_annotations(),
        );
        let mut notes = Collector::new(cf.major_version, cf.minor_version, cf.access_flags, full);
        if reject {
            notes.reject_param_annotations(name.as_str());
        }
        if noted {
            for raw in cf.attributes.iter() {
                notes.attribute(cp, &raw.decode(cp).ok()?, Place::Class);
            }
        }
        for field in cf.fields.iter() {
            shape
                .fields
                .push(field.name(cp).ok()?.to_str_lossy().into());
            if noted {
                for raw in field.attributes.iter() {
                    notes.attribute(cp, &raw.decode(cp).ok()?, Place::Field);
                }
            }
        }
        for method in cf.methods.iter() {
            let name = method.name(cp).ok()?.to_str_lossy();
            let descriptor = method.descriptor(cp).ok()?.to_str_lossy();
            if let Some(result) = descriptor.strip_prefix("()") {
                shape.elements.push(name.as_ref().into());
                if shape.annotation
                    && let Some(result) = descriptor_class(result.trim_start_matches('['))
                {
                    results.push(result.into());
                }
            }
            if noted {
                let interned = (Symbol::intern(&name), Symbol::intern(&descriptor));
                notes.begin_method(interned.0, interned.1, method.access_flags);
                for raw in method.attributes.iter() {
                    notes.attribute(cp, &raw.decode(cp).ok()?, Place::Method);
                }
                notes.end_method(cp, name.as_bytes(), &descriptor);
            }
        }
        if notes.error.is_some() {
            return None;
        }
        let simple = ["java/lang/String", "java/lang/Class"];
        shape.enumerates = !results.iter().all(|r| simple.contains(&&**r));
        shape.results = results.into();
        shape.notes = notes.finish(cp).map(Arc::new);
        Some(shape)
    }

    fn directly_or_indirectly_local(&self, class: ClassId) -> bool {
        let Ok(info) = self.complete(class) else {
            return false;
        };
        match info.nesting {
            Nesting::TopLevel => false,
            Nesting::Member { outer } => self.directly_or_indirectly_local(outer),
            Nesting::Local { enclosing } | Nesting::Anonymous { enclosing } => {
                info.enclosing_method.is_some_and(|m| m.method.is_some())
                    || self.directly_or_indirectly_local(enclosing)
            }
        }
    }

    fn keeps_param_annotations(
        &self,
        class: ClassId,
        access: u16,
        p: &ParamAnnotations,
        save_parameter_names: bool,
    ) -> bool {
        let Some(len) = p.count else {
            return false;
        };
        let Ok(owner) = self.complete(class) else {
            return true;
        };
        let no_outer = Flags::INTERFACE | Flags::ENUM | Flags::RECORD;
        let member_inner = matches!(owner.nesting, Nesting::Member { .. })
            && !owner.flags.intersects(Flags::STATIC | no_outer);
        let local = matches!(
            owner.nesting,
            Nesting::Local { .. } | Nesting::Anonymous { .. }
        );
        let adjusted = p.init && member_inner;
        let force_local = p.init
            && local
            && owner.enclosing_method.is_some_and(|m| m.method.is_none())
            && access & 0x0008 == 0
            && !owner.flags.intersects(no_outer);
        let same_type = p.signature.is_none() && !adjusted;
        let count = p
            .signature
            .unwrap_or(p.descriptor.saturating_sub(usize::from(adjusted)));
        if count == len {
            return true;
        }
        if save_parameter_names && let Some(flags) = &p.method_parameters {
            let real = flags
                .iter()
                .filter(|f| *f & SYNTHETIC_OR_MANDATED == 0)
                .count();
            if real == len && flags.len() == p.descriptor {
                return same_type;
            }
            return real == count && p.descriptor == len && flags.len() == p.descriptor;
        }
        if !p.init {
            return false;
        }
        if owner.flags.contains(Flags::ENUM) {
            count == len + 2 && same_type
        } else if force_local || self.directly_or_indirectly_local(class) {
            count > len && same_type
        } else {
            false
        }
    }

    fn class_display(&self, class: ClassId) -> String {
        let Ok(info) = self.complete(class) else {
            return self.class_name(class).as_str().replace(['/', '$'], ".");
        };
        match info.nesting {
            Nesting::Member { outer }
                if !info.flags.intersects(Flags::STATIC | Flags::INTERFACE) =>
            {
                format!("{}.{}", self.class_display(outer), info.simple_name)
            }
            _ => info.simple_name.to_string(),
        }
    }

    fn read_findings(
        &self,
        record: &Record,
        options: ClassfileLintOptions,
        key: u64,
        out: &mut Vec<(u64, ClassfileFinding)>,
    ) -> Vec<bool> {
        let (class, file, notes, _) = record;
        let mut found = Vec::new();
        let mut warned: Vec<&'static str> = Vec::new();
        for &(name, major) in &notes.future {
            if !warned.contains(&name) {
                warned.push(name);
                found.push(ClassfileFinding::FutureAttr {
                    file: file.clone(),
                    name,
                    major,
                    class_major: notes.major,
                    class_minor: notes.minor,
                });
            }
        }
        if options.javac >= 26 {
            let module = self.class_module(*class);
            for entry in &notes.inner {
                if !self.is_defined(module, &entry.member) {
                    continue;
                }
                let member = self.enter_class(module, &entry.member);
                let Ok(info) = self.complete(member) else {
                    continue;
                };
                if info.flags.contains(Flags::STATIC) != entry.is_static {
                    found.push(ClassfileFinding::InconsistentInnerClasses {
                        file: file.clone(),
                        member: entry.member.clone(),
                        display: self.class_display(member),
                    });
                }
            }
        }
        let mut keeps = Vec::with_capacity(notes.params.len());
        for p in &notes.params {
            if options.javac < 24 {
                keeps.push(true);
                continue;
            }
            for _ in 0..p.mismatches {
                found.push(ClassfileFinding::ParamAnnotationsMismatch { file: file.clone() });
            }
            let keep =
                self.keeps_param_annotations(*class, notes.access, p, options.save_parameter_names);
            if p.count.is_some() && !keep {
                found.push(ClassfileFinding::ParamAnnotationsDropped { file: file.clone() });
            }
            keeps.push(keep);
        }
        if options.lint {
            out.extend(found.into_iter().map(|f| (key, f)));
        }
        keeps
    }

    fn take_records(&self, walk: &mut Walk, out: &mut Vec<(u64, ClassfileFinding)>) {
        let mut notes = self.classfile_notes.lock();
        let read = notes.extract_if(.., |record| record.3 || !self.only_probed(record.0));
        let mut records: Vec<(u64, Record)> = read.map(|r| (self.first_read(r.0), r)).collect();
        drop(notes);
        records.sort_by(|a, b| {
            let position =
                |(key, record): &(u64, Record)| (!record.3, if record.3 { 0 } else { *key });
            (position(a), &a.1.1, a.1.0).cmp(&(position(b), &b.1.1, b.1.0))
        });
        for (key, record) in records {
            let key = if key == u64::MAX { walk.key } else { key };
            let keeps = self.read_findings(&record, walk.options, key, out);
            walk.queue.push_back((record, keeps, key));
        }
    }

    pub fn classfile_findings(
        &self,
        options: ClassfileLintOptions,
        state: &mut ClassfileWalkState,
    ) -> Vec<(u64, ClassfileFinding)> {
        let mut walk = Walk {
            options,
            failed: std::mem::take(&mut state.failed),
            read: std::mem::take(&mut state.read),
            current: PathBuf::new(),
            queue: std::collections::VecDeque::new(),
            key: u64::MAX,
        };
        let mut out = Vec::new();
        self.take_records(&mut walk, &mut out);
        while let Some(((_, file, notes, _), keeps, key)) = walk.queue.pop_front() {
            walk.key = if key >> 32 == 0 { 0xffff_ffff } else { key };
            for (group, list) in &notes.annotations {
                if group.is_some_and(|g| !keeps.get(g).copied().unwrap_or(true)) {
                    continue;
                }
                walk.current = file.clone();
                for a in list {
                    let mut check = Check {
                        file: &file,
                        full: notes.full,
                        walk: &mut walk,
                        out: &mut out,
                    };
                    if a.ty.is_empty() {
                        for (_, values) in &a.pairs {
                            self.check_values(&mut check, values);
                        }
                    } else {
                        self.check_annotation(&mut check, a);
                    }
                }
            }
        }
        state.failed = walk.failed;
        state.read = walk.read;
        out.sort_by_key(|(key, _)| *key);
        out
    }

    fn touch(&self, walk: &mut Walk, out: &mut Vec<(u64, ClassfileFinding)>, name: &str) {
        let id = self.enter_class(ModuleId::UNNAMED, name);
        if self.is_completed(id) || !walk.read.insert(name.to_string()) {
            return;
        }
        let _ = self.complete(id);
        self.take_records(walk, out);
        if let Some(path) = self.class_file_path(id) {
            walk.current = path;
        }
    }

    fn check_annotation(&self, check: &mut Check<'_>, a: &AnnotationProxy) {
        if a.elements {
            self.touch(check.walk, check.out, &a.ty);
        }
        if !check.full {
            for (_, values) in &a.pairs {
                self.check_values(check, values);
            }
            return;
        }
        if a.pairs.is_empty() {
            return;
        }
        let id = self.enter_class(ModuleId::UNNAMED, &a.ty);
        let info = self.complete(id).ok();
        let mut reason = info.is_none() && !check.walk.failed.contains(&a.ty);
        if reason {
            check.walk.failed.push(a.ty.clone());
        }
        let mut found = Vec::new();
        for (element, values) in &a.pairs {
            let exists = info.is_some_and(|i| {
                i.methods
                    .iter()
                    .any(|m| m.name.as_str() == element && m.params.is_empty())
            });
            if !exists {
                found.push((
                    check.walk.key,
                    ClassfileFinding::AnnotationMethodNotFound {
                        file: check.file.clone(),
                        annotation: a.ty.clone(),
                        element: element.clone(),
                        missing: std::mem::take(&mut reason).then(|| a.ty.replace('/', ".")),
                    },
                ));
            }
            let mut nested = Check {
                file: check.file,
                full: check.full,
                walk: &mut *check.walk,
                out: &mut found,
            };
            self.check_values(&mut nested, values);
        }
        if check.walk.options.javac >= 27 && info.is_none() {
            found.retain(|(_, f)| {
                !matches!(
                    f,
                    ClassfileFinding::AnnotationMethodNotFound { .. }
                        | ClassfileFinding::UnknownEnumConstant { .. }
                )
            });
        }
        check.out.extend(found);
    }

    fn check_values(&self, check: &mut Check<'_>, values: &[ValueProxy]) {
        for v in values {
            match v {
                ValueProxy::Annotation(a) => self.check_annotation(check, a),
                ValueProxy::Enum(ty, name) => {
                    self.touch(check.walk, check.out, ty);
                    let id = self.enter_class(ModuleId::UNNAMED, ty);
                    let info = self.complete(id).ok();
                    let exists =
                        info.is_some_and(|i| i.fields.iter().any(|f| f.name.as_str() == name));
                    if !exists {
                        let reason = info.is_none() && !check.walk.failed.contains(ty);
                        if reason {
                            check.walk.failed.push(ty.clone());
                        }
                        check.out.push((
                            check.walk.key,
                            ClassfileFinding::UnknownEnumConstant {
                                file: check.file.clone(),
                                current: check.walk.current.clone(),
                                enum_type: ty.clone(),
                                name: name.clone(),
                                missing: reason.then(|| ty.replace('/', ".")),
                            },
                        ));
                    }
                }
            }
        }
    }
}

pub(crate) type Record = (ClassId, PathBuf, ClassfileNotes, bool);

pub(crate) type CitedClasses = FxHashMap<ClassId, Cited>;

struct Search<'a> {
    known: &'a mut CitedClasses,
    walked: Vec<ClassId>,
    sources: Vec<ClassId>,
    open: bool,
    undeclared: bool,
    touched: Vec<ClassId>,
}

impl Search<'_> {
    fn touch(&mut self, class: ClassId) {
        if !self.touched.contains(&class) {
            self.touched.push(class);
        }
    }
}

struct Found {
    clean: bool,
    open: bool,
    undeclared: bool,
    touched: Vec<ClassId>,
}

pub(crate) struct CitedEnums {
    class: ClassId,
    clean: bool,
    undeclared: bool,
    touched: Vec<ClassId>,
}

pub(crate) enum Cited {
    Missing,
    Source,
    Unreadable,
    Read(CitedShape),
}

#[derive(Default)]
pub(crate) struct CitedShape {
    annotation: bool,
    enumerates: bool,
    fields: Vec<Box<str>>,
    elements: Vec<Box<str>>,
    results: Arc<[Box<str>]>,
    notes: Option<Arc<ClassfileNotes>>,
    settled: bool,
}

#[derive(Default)]
pub struct ClassfileWalkState {
    failed: Vec<String>,
    read: std::collections::HashSet<String>,
}

struct Walk {
    options: ClassfileLintOptions,
    failed: Vec<String>,
    read: std::collections::HashSet<String>,
    current: PathBuf,
    queue: std::collections::VecDeque<(Record, Vec<bool>, u64)>,
    key: u64,
}

struct Check<'a> {
    file: &'a PathBuf,
    full: bool,
    walk: &'a mut Walk,
    out: &'a mut Vec<(u64, ClassfileFinding)>,
}
