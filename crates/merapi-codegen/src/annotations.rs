use merapi_check::annotate::{AValue, Compound, MemberAnnotations, TypeCompound, TypeTarget};
use merapi_check::ir::Const;
use merapi_classfile::write::{
    Annotation, Attr, CodeAttr, ConstantPoolBuilder, ElementValue, Label, TargetInfo,
    TypeAnnotation,
};
use merapi_model::{ClassId, Model, Retention, Type};

pub type CodeAnno = (Compound, Vec<(u8, u8)>, u8, TargetInfo<Label>);
pub type LocalAnno = (
    Compound,
    Vec<(u8, u8)>,
    u8,
    Label,
    Label,
    u16,
    (u32, u32, u32, u32),
    u32,
);

pub(crate) struct Emitter<'m> {
    model: &'m Model,
    buf: String,
}

impl<'m> Emitter<'m> {
    pub fn new(model: &'m Model) -> Emitter<'m> {
        Emitter {
            model,
            buf: String::new(),
        }
    }

    fn retention(&self, c: ClassId) -> Retention {
        self.model
            .complete(c)
            .map(|i| i.annotation_meta.retention())
            .unwrap_or(Retention::Class)
    }

    fn class_descriptor_index(&mut self, pool: &mut ConstantPoolBuilder, c: ClassId) -> u16 {
        let name = self.model.class_name(c);
        self.buf.clear();
        self.buf.push('L');
        self.buf.push_str(name.as_str());
        self.buf.push(';');
        pool.descriptor(&self.buf)
    }

    fn type_descriptor_index(&mut self, pool: &mut ConstantPoolBuilder, t: &Type) -> u16 {
        match t {
            Type::Void => pool.utf8("V"),
            other => {
                let model = self.model;
                let erased = other.erasure(model);
                self.buf.clear();
                erased.write_descriptor(model, &mut self.buf);
                pool.descriptor(&self.buf)
            }
        }
    }

    fn value(&mut self, pool: &mut ConstantPoolBuilder, v: &AValue) -> ElementValue {
        match v {
            AValue::Const { tag, value } => {
                let index = match (tag, value) {
                    (b's', Const::String(s)) => pool.utf8_utf16(s),
                    (_, Const::Int(i)) => pool.integer(*i),
                    (_, Const::Long(l)) => pool.long(*l),
                    (_, Const::Float(f)) => pool.float(*f),
                    (_, Const::Double(d)) => pool.double(*d),
                    (_, Const::String(s)) => pool.utf8_utf16(s),
                };
                ElementValue::Const { tag: *tag, index }
            }
            AValue::Enum { ty, name } => {
                let type_name = self.class_descriptor_index(pool, *ty);
                ElementValue::Enum {
                    type_name,
                    const_name: pool.utf8(name.as_str()),
                }
            }
            AValue::Class(t) => ElementValue::Class(self.type_descriptor_index(pool, t)),
            AValue::Annotation(c) => ElementValue::Annotation(self.compound(pool, c)),
            AValue::Array(values) => {
                ElementValue::Array(values.iter().map(|v| self.value(pool, v)).collect())
            }
        }
    }

    fn compound(&mut self, pool: &mut ConstantPoolBuilder, c: &Compound) -> Annotation {
        let type_index = self.class_descriptor_index(pool, c.ty);
        let elements = c
            .values
            .iter()
            .map(|(n, v)| (pool.utf8(n.as_str()), self.value(pool, v)))
            .collect();
        Annotation {
            type_index,
            elements,
        }
    }

    pub fn declaration(&mut self, pool: &mut ConstantPoolBuilder, list: &[Compound]) -> Vec<Attr> {
        let mut visible = Vec::new();
        let mut invisible = Vec::new();
        for c in list {
            match self.retention(c.ty) {
                Retention::Source => {}
                Retention::Class => invisible.push(self.compound(pool, c)),
                Retention::Runtime => visible.push(self.compound(pool, c)),
            }
        }
        let mut out = Vec::new();
        if !visible.is_empty() {
            out.push(Attr::RuntimeVisibleAnnotations(visible));
        }
        if !invisible.is_empty() {
            out.push(Attr::RuntimeInvisibleAnnotations(invisible));
        }
        out
    }

    pub fn types(&mut self, pool: &mut ConstantPoolBuilder, list: &[TypeCompound]) -> Vec<Attr> {
        let mut visible = Vec::new();
        let mut invisible = Vec::new();
        for t in list {
            let retention = self.retention(t.anno.ty);
            if retention == Retention::Source {
                continue;
            }
            let target_info = match t.target {
                TypeTarget::Parameter(i) => TargetInfo::FormalParameter { index: i },
                TypeTarget::ClassTypeParameter(i) | TypeTarget::MethodTypeParameter(i) => {
                    TargetInfo::TypeParameter { index: i }
                }
                TypeTarget::Supertype(i) => TargetInfo::Supertype { index: i },
                TypeTarget::ClassTypeParameterBound(p, b)
                | TypeTarget::MethodTypeParameterBound(p, b) => TargetInfo::TypeParameterBound {
                    type_parameter: p,
                    bound: b,
                },
                TypeTarget::Throws(i) => TargetInfo::Throws { type_index: i },
                TypeTarget::Field | TypeTarget::Return | TypeTarget::Receiver => TargetInfo::Empty,
            };
            let annotation = TypeAnnotation {
                target_type: t.target.code(),
                target_info,
                target_path: t.path.clone(),
                annotation: self.compound(pool, &t.anno),
            };
            if retention == Retention::Runtime {
                visible.push(annotation);
            } else {
                invisible.push(annotation);
            }
        }
        let mut out = Vec::new();
        if !visible.is_empty() {
            out.push(Attr::RuntimeVisibleTypeAnnotations(visible));
        }
        if !invisible.is_empty() {
            out.push(Attr::RuntimeInvisibleTypeAnnotations(invisible));
        }
        out
    }

    pub fn code_annotations(
        &mut self,
        pool: &mut ConstantPoolBuilder,
        entries: &[CodeAnno],
    ) -> Vec<CodeAttr> {
        let mut visible = Vec::new();
        let mut invisible = Vec::new();
        for (anno, path, target_type, target_info) in entries {
            let retention = self.retention(anno.ty);
            if retention == Retention::Source {
                continue;
            }
            let annotation = TypeAnnotation {
                target_type: *target_type,
                target_info: target_info.clone(),
                target_path: path.clone(),
                annotation: self.compound(pool, anno),
            };
            if retention == Retention::Runtime {
                visible.push(annotation);
            } else {
                invisible.push(annotation);
            }
        }
        let mut out = Vec::new();
        if !visible.is_empty() {
            out.push(CodeAttr::RuntimeVisibleTypeAnnotations(visible));
        }
        if !invisible.is_empty() {
            out.push(CodeAttr::RuntimeInvisibleTypeAnnotations(invisible));
        }
        out
    }

    pub fn parameters(
        &mut self,
        pool: &mut ConstantPoolBuilder,
        params: &[Vec<Compound>],
    ) -> Vec<Attr> {
        let has = |r: Retention| params.iter().flatten().any(|c| self.retention(c.ty) == r);
        let (any_visible, any_invisible) = (has(Retention::Runtime), has(Retention::Class));
        let mut out = Vec::new();
        for (wanted, present) in [
            (Retention::Runtime, any_visible),
            (Retention::Class, any_invisible),
        ] {
            if !present {
                continue;
            }
            let mut lists: Vec<Vec<Annotation>> = Vec::new();
            for p in params {
                let mut list = Vec::new();
                for c in p {
                    if self.retention(c.ty) == wanted {
                        list.push(self.compound(pool, c));
                    }
                }
                lists.push(list);
            }
            out.push(if wanted == Retention::Runtime {
                Attr::RuntimeVisibleParameterAnnotations(lists)
            } else {
                Attr::RuntimeInvisibleParameterAnnotations(lists)
            });
        }
        out
    }

    pub fn member(&mut self, pool: &mut ConstantPoolBuilder, m: &MemberAnnotations) -> Vec<Attr> {
        let mut out = Vec::new();
        if let Some(d) = &m.default {
            out.push(Attr::AnnotationDefault(self.value(pool, d)));
        }
        out.extend(self.declaration(pool, &m.decl));
        out.extend(self.types(pool, &m.types));
        if !m.params.is_empty() {
            out.extend(self.parameters(pool, &m.params));
        }
        out
    }
}
