use std::path::PathBuf;

use merapi_classfile::{
    Annotation, Annotations, Attribute, Attributes, ClassFile, ConstantPool, ElementValue,
};

use crate::ids::{ClassId, ModuleId};
use crate::model::Model;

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

#[derive(Clone, Debug)]
pub(crate) struct AnnotationProxy {
    ty: String,
    pairs: Vec<(String, Vec<ValueProxy>)>,
}

impl AnnotationProxy {
    fn referenced(&self, out: &mut Vec<String>) {
        if !self.ty.is_empty() {
            out.push(self.ty.clone());
        }
        for (_, values) in &self.pairs {
            for v in values {
                match v {
                    ValueProxy::Enum(t, _) => out.push(t.clone()),
                    ValueProxy::Annotation(a) => a.referenced(out),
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
pub(crate) struct ClassfileNotes {
    future: Vec<(&'static str, u16)>,
    major: u16,
    minor: u16,
    annotations: Vec<AnnotationProxy>,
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

fn annotations(cp: &ConstantPool<'_>, list: &Annotations<'_>, out: &mut Vec<AnnotationProxy>) {
    for a in list.iter().flatten() {
        out.extend(annotation(cp, &a));
    }
}

fn scan(
    cp: &ConstantPool<'_>,
    attributes: &Attributes<'_>,
    class: bool,
    notes: &mut ClassfileNotes,
) {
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
            | Ok(Attribute::RuntimeInvisibleAnnotations(a)) => {
                annotations(cp, &a, &mut notes.annotations)
            }
            Ok(Attribute::RuntimeVisibleParameterAnnotations(p))
            | Ok(Attribute::RuntimeInvisibleParameterAnnotations(p)) => {
                for list in p.iter().flatten() {
                    annotations(cp, &list, &mut notes.annotations);
                }
            }
            Ok(Attribute::AnnotationDefault(v)) => {
                let mut values = Vec::new();
                value(cp, &v, &mut values);
                for v in values {
                    match v {
                        ValueProxy::Annotation(a) => notes.annotations.push(a),
                        ValueProxy::Enum(t, c) => notes.annotations.push(AnnotationProxy {
                            ty: String::new(),
                            pairs: vec![(String::new(), vec![ValueProxy::Enum(t, c)])],
                        }),
                    }
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn notes(bytes: &[u8]) -> Option<ClassfileNotes> {
    let cf = ClassFile::parse(bytes).ok()?;
    let cp = &cf.constant_pool;
    let mut notes = ClassfileNotes {
        major: cf.major_version,
        minor: cf.minor_version,
        ..ClassfileNotes::default()
    };
    scan(cp, &cf.attributes, true, &mut notes);
    for f in cf.fields.iter() {
        scan(cp, &f.attributes, false, &mut notes);
    }
    for m in cf.methods.iter() {
        scan(cp, &m.attributes, false, &mut notes);
    }
    (!notes.future.is_empty() || !notes.annotations.is_empty()).then_some(notes)
}

impl Model {
    pub(crate) fn record_classfile_notes(&self, class: ClassId, file: PathBuf, bytes: &[u8]) {
        if let Some(notes) = notes(bytes) {
            self.classfile_notes.lock().push((class, file, notes));
        }
    }

    pub fn classfile_findings(&self, drop_missing_annotations: bool) -> Vec<ClassfileFinding> {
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
                    for a in &n.annotations {
                        a.referenced(&mut names);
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
        for (_, file, notes) in &recorded {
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
        }
        for (_, file, notes) in &recorded {
            for a in &notes.annotations {
                let mut found = Vec::new();
                if a.ty.is_empty() {
                    for (_, values) in &a.pairs {
                        self.check_values(
                            file,
                            values,
                            drop_missing_annotations,
                            &mut failed,
                            &mut found,
                        );
                    }
                } else {
                    self.check_annotation(
                        file,
                        a,
                        drop_missing_annotations,
                        &mut failed,
                        &mut found,
                    );
                }
                out.extend(found);
            }
        }
        out
    }

    fn check_annotation(
        &self,
        file: &PathBuf,
        a: &AnnotationProxy,
        drop_missing: bool,
        failed: &mut Vec<String>,
        out: &mut Vec<ClassfileFinding>,
    ) {
        let id = self.enter_class(ModuleId::UNNAMED, &a.ty);
        let info = self.complete(id).ok();
        let mut reason = info.is_none() && !failed.contains(&a.ty);
        if reason {
            failed.push(a.ty.clone());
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
                    file: file.clone(),
                    annotation: a.ty.clone(),
                    element: element.clone(),
                    missing: std::mem::take(&mut reason).then(|| a.ty.replace('/', ".")),
                });
            }
            self.check_values(file, values, drop_missing, failed, &mut found);
        }
        if !(drop_missing && info.is_none()) {
            out.extend(found);
        }
    }

    fn check_values(
        &self,
        file: &PathBuf,
        values: &[ValueProxy],
        drop_missing: bool,
        failed: &mut Vec<String>,
        out: &mut Vec<ClassfileFinding>,
    ) {
        for v in values {
            match v {
                ValueProxy::Annotation(a) => {
                    self.check_annotation(file, a, drop_missing, failed, out)
                }
                ValueProxy::Enum(ty, name) => {
                    let id = self.enter_class(ModuleId::UNNAMED, ty);
                    let info = self.complete(id).ok();
                    let exists =
                        info.is_some_and(|i| i.fields.iter().any(|f| f.name.as_str() == name));
                    if !exists {
                        let reason = info.is_none() && !failed.contains(ty);
                        if reason {
                            failed.push(ty.clone());
                        }
                        out.push(ClassfileFinding::UnknownEnumConstant {
                            file: file.clone(),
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
