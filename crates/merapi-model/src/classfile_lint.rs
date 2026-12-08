use std::path::PathBuf;

use merapi_classfile::{
    Annotation, Annotations, Attribute, Attributes, ClassFile, ConstantPool, ElementValue,
    MethodDescriptor, MethodSignature,
};

use crate::flags::Flags;
use crate::ids::{ClassId, ModuleId};
use crate::model::Model;
use crate::symbols::Nesting;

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
}

impl AnnotationProxy {
    fn has_enum(&self) -> bool {
        self.pairs.iter().flat_map(|(_, v)| v).any(|v| match v {
            ValueProxy::Enum(..) => true,
            ValueProxy::Annotation(a) => a.has_enum(),
        })
    }

    fn referenced(&self, full: bool, out: &mut Vec<String>) {
        if full && !self.ty.is_empty() {
            out.push(self.ty.clone());
        }
        for (_, values) in &self.pairs {
            for v in values {
                match v {
                    ValueProxy::Enum(t, _) => out.push(t.clone()),
                    ValueProxy::Annotation(a) => a.referenced(full, out),
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
enum ValueProxy {
    Enum(String, String),
    Annotation(AnnotationProxy),
}

#[derive(Clone, Debug, Default)]
struct ParamAnnotations {
    init: bool,
    descriptor: usize,
    signature: Option<usize>,
    method_parameters: Option<Vec<u16>>,
    count: Option<usize>,
    mismatches: usize,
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
    full: bool,
    annotations: Vec<(Option<usize>, AnnotationProxy)>,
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
    Some(AnnotationProxy { ty, pairs })
}

fn keep(notes: &mut ClassfileNotes, group: Option<usize>, a: AnnotationProxy) {
    if notes.full || a.has_enum() {
        notes.annotations.push((group, a));
    }
}

fn annotations(
    cp: &ConstantPool<'_>,
    list: &Annotations<'_>,
    group: Option<usize>,
    notes: &mut ClassfileNotes,
) {
    for a in list.iter().flatten() {
        if let Some(a) = annotation(cp, &a) {
            keep(notes, group, a);
        }
    }
}

fn inner_entries(cp: &ConstantPool<'_>, attributes: &Attributes<'_>, notes: &mut ClassfileNotes) {
    for raw in attributes.iter() {
        let Ok(Attribute::InnerClasses(table)) = raw.decode(cp) else {
            continue;
        };
        for entry in table.iter() {
            if entry.inner_name == 0 {
                continue;
            }
            let (Ok(Some(outer)), Ok(name)) = (
                cp.optional_class_name(entry.outer_class),
                cp.utf8(entry.inner_name),
            ) else {
                continue;
            };
            notes.inner.push(InnerEntry {
                member: format!("{}${}", outer.to_str_lossy(), name.to_str_lossy()),
                is_static: entry.access_flags & 0x0008 != 0,
            });
        }
    }
}

fn scan(
    cp: &ConstantPool<'_>,
    attributes: &Attributes<'_>,
    class: bool,
    mut method: Option<&mut ParamAnnotations>,
    notes: &mut ClassfileNotes,
) {
    let group = notes.params.len();
    for raw in attributes.iter() {
        let Ok(name) = raw.name(cp) else {
            continue;
        };
        let name = name.to_str_lossy();
        if let Some(&(known, major, on_class, on_member)) =
            VERSIONED.iter().find(|(n, ..)| *n == name)
            && (if class { on_class } else { on_member })
            && notes.major < major
        {
            notes.future.push((known, major));
            continue;
        }
        match raw.decode(cp) {
            Ok(Attribute::RuntimeVisibleAnnotations(a))
            | Ok(Attribute::RuntimeInvisibleAnnotations(a)) => annotations(cp, &a, None, notes),
            Ok(Attribute::RuntimeVisibleParameterAnnotations(p))
            | Ok(Attribute::RuntimeInvisibleParameterAnnotations(p)) => {
                if let Some(m) = method.as_deref_mut() {
                    match m.count {
                        None => m.count = Some(p.len()),
                        Some(n) if n != p.len() => {
                            m.count = None;
                            m.mismatches += 1;
                        }
                        Some(_) => {}
                    }
                }
                for list in p.iter().flatten() {
                    annotations(cp, &list, Some(group), notes);
                }
            }
            Ok(Attribute::Signature(index)) => {
                if let Some(m) = method.as_deref_mut()
                    && let Ok(text) = cp.utf8(index)
                    && let Ok(sig) = MethodSignature::parse(&text.to_str_lossy())
                {
                    m.signature = Some(sig.parameters.len());
                }
            }
            Ok(Attribute::MethodParameters(table)) => {
                if let Some(m) = method.as_deref_mut() {
                    m.method_parameters = Some(table.iter().map(|p| p.access_flags).collect());
                }
            }
            Ok(Attribute::AnnotationDefault(v)) => {
                let mut values = Vec::new();
                value(cp, &v, &mut values);
                for v in values {
                    let a = match v {
                        ValueProxy::Annotation(a) => a,
                        ValueProxy::Enum(t, c) => AnnotationProxy {
                            ty: String::new(),
                            pairs: vec![(String::new(), vec![ValueProxy::Enum(t, c)])],
                        },
                    };
                    keep(notes, None, a);
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn notes(bytes: &[u8], full: bool) -> Option<ClassfileNotes> {
    let cf = ClassFile::parse(bytes).ok()?;
    let cp = &cf.constant_pool;
    let mut notes = ClassfileNotes {
        major: cf.major_version,
        minor: cf.minor_version,
        full,
        ..ClassfileNotes::default()
    };
    scan(cp, &cf.attributes, true, None, &mut notes);
    if full {
        inner_entries(cp, &cf.attributes, &mut notes);
    }
    for f in cf.fields.iter() {
        scan(cp, &f.attributes, false, None, &mut notes);
    }
    for m in cf.methods.iter() {
        let (Ok(name), Ok(desc)) = (m.name(cp), m.descriptor(cp)) else {
            continue;
        };
        let desc = desc.to_str_lossy();
        let mut params = ParamAnnotations {
            init: name.to_str_lossy() == "<init>",
            descriptor: MethodDescriptor::parse(&desc).map_or(0, |d| d.parameters.len()),
            ..ParamAnnotations::default()
        };
        scan(cp, &m.attributes, false, Some(&mut params), &mut notes);
        if params.count.is_some() || params.mismatches > 0 {
            notes.params.push(params);
        }
    }
    (!notes.future.is_empty()
        || !notes.annotations.is_empty()
        || !notes.params.is_empty()
        || !notes.inner.is_empty())
    .then_some(notes)
}

impl Model {
    pub(crate) fn record_classfile_notes(
        &self,
        class: ClassId,
        file: PathBuf,
        bytes: &[u8],
        full: bool,
    ) {
        if let Some(mut notes) = notes(bytes, full) {
            let module = self.class_module(class);
            notes.inner.retain(|e| self.is_defined(module, &e.member));
            self.classfile_notes.lock().push((class, file, notes));
        }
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

    pub fn classfile_findings(&self, options: ClassfileLintOptions) -> Vec<ClassfileFinding> {
        let drop_missing = options.javac >= 27;
        let mut failed: Vec<String> = Vec::new();
        let mut loaded = 0;
        loop {
            let pending: Vec<String> = {
                let notes = self.classfile_notes.lock();
                if notes.len() == loaded {
                    break;
                }
                let mut names = Vec::new();
                for (_, _, n) in &notes[loaded..] {
                    for (_, a) in &n.annotations {
                        a.referenced(n.full, &mut names);
                    }
                }
                loaded = notes.len();
                names
            };
            for name in pending {
                let _ = self.complete(self.enter_class(ModuleId::UNNAMED, &name));
            }
        }
        let mut recorded = std::mem::take(&mut *self.classfile_notes.lock());
        recorded.sort_by(|a, b| (&a.1, a.0).cmp(&(&b.1, b.0)));
        let mut out = Vec::new();
        let mut warned: Vec<&'static str> = Vec::new();
        let mut kept: Vec<Vec<bool>> = Vec::with_capacity(recorded.len());
        for (class, file, notes) in &recorded {
            for &(name, major) in &notes.future {
                if !warned.contains(&name) {
                    warned.push(name);
                    out.push(ClassfileFinding::FutureAttr {
                        file: file.clone(),
                        name,
                        major,
                        class_major: notes.major,
                        class_minor: notes.minor,
                    });
                }
            }
            if options.javac >= 26 {
                for entry in &notes.inner {
                    let member = self.enter_class(self.class_module(*class), &entry.member);
                    let Ok(info) = self.complete(member) else {
                        continue;
                    };
                    if info.flags.contains(Flags::STATIC) != entry.is_static {
                        out.push(ClassfileFinding::InconsistentInnerClasses {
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
                    out.push(ClassfileFinding::ParamAnnotationsMismatch { file: file.clone() });
                }
                let keep = self.keeps_param_annotations(*class, p, options.save_parameter_names);
                if p.count.is_some() && !keep {
                    out.push(ClassfileFinding::ParamAnnotationsDropped { file: file.clone() });
                }
                keeps.push(keep);
            }
            kept.push(keeps);
        }
        if !options.lint {
            out.clear();
        }
        for ((_, file, notes), keeps) in recorded.iter().zip(&kept) {
            for (group, a) in &notes.annotations {
                if group.is_some_and(|g| !keeps.get(g).copied().unwrap_or(true)) {
                    continue;
                }
                let mut found = Vec::new();
                let mut check = Check {
                    file,
                    full: notes.full,
                    drop_missing,
                    failed: &mut failed,
                    out: &mut found,
                };
                if a.ty.is_empty() {
                    for (_, values) in &a.pairs {
                        self.check_values(&mut check, values);
                    }
                } else {
                    self.check_annotation(&mut check, a);
                }
                out.extend(found);
            }
        }
        out
    }

    fn check_annotation(&self, check: &mut Check<'_>, a: &AnnotationProxy) {
        if !check.full {
            for (_, values) in &a.pairs {
                self.check_values(check, values);
            }
            return;
        }
        let id = self.enter_class(ModuleId::UNNAMED, &a.ty);
        let info = self.complete(id).ok();
        let mut reason = info.is_none() && !check.failed.contains(&a.ty);
        if reason {
            check.failed.push(a.ty.clone());
        }
        let mut found = Vec::new();
        for (element, values) in &a.pairs {
            let exists = info.is_some_and(|i| {
                i.methods
                    .iter()
                    .any(|m| m.name.as_str() == element && m.params.is_empty())
            });
            if !exists {
                found.push(ClassfileFinding::AnnotationMethodNotFound {
                    file: check.file.clone(),
                    annotation: a.ty.clone(),
                    element: element.clone(),
                    missing: std::mem::take(&mut reason).then(|| a.ty.replace('/', ".")),
                });
            }
            let mut nested = Check {
                file: check.file,
                full: check.full,
                drop_missing: check.drop_missing,
                failed: &mut *check.failed,
                out: &mut found,
            };
            self.check_values(&mut nested, values);
        }
        if !(check.drop_missing && info.is_none()) {
            check.out.extend(found);
        }
    }

    fn check_values(&self, check: &mut Check<'_>, values: &[ValueProxy]) {
        for v in values {
            match v {
                ValueProxy::Annotation(a) => self.check_annotation(check, a),
                ValueProxy::Enum(ty, name) => {
                    let id = self.enter_class(ModuleId::UNNAMED, ty);
                    let info = self.complete(id).ok();
                    let exists =
                        info.is_some_and(|i| i.fields.iter().any(|f| f.name.as_str() == name));
                    if !exists {
                        let reason = info.is_none() && !check.failed.contains(ty);
                        if reason {
                            check.failed.push(ty.clone());
                        }
                        check.out.push(ClassfileFinding::UnknownEnumConstant {
                            file: check.file.clone(),
                            enum_type: ty.clone(),
                            name: name.clone(),
                            missing: reason.then(|| ty.replace('/', ".")),
                        });
                    }
                }
            }
        }
    }
}

struct Check<'a> {
    file: &'a PathBuf,
    full: bool,
    drop_missing: bool,
    failed: &'a mut Vec<String>,
    out: &'a mut Vec<ClassfileFinding>,
}
