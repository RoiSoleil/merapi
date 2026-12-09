use merapi_check::annotate::{AValue, Compound, MemberAnnotations, TypeCompound, TypeTarget};
use merapi_check::ir::Const;
use merapi_classfile::write::{
    Annotation, Attr, CodeAttr, ConstantPoolBuilder, ElementValue, Label, LocalVarTarget,
    TargetInfo, TypeAnnotation,
};
use merapi_model::{ClassId, Model, Retention, Type};

pub(crate) struct Emitter<'m> {
    pub model: &'m Model,
    pub descriptors: Vec<String>,
}

impl Emitter<'_> {
    fn retention(&self, c: ClassId) -> Retention {
        self.model
            .complete(c)
            .map(|i| i.annotation_meta.retention())
            .unwrap_or(Retention::Class)
    }

    fn class_descriptor(&mut self, c: ClassId) -> String {
        let d = format!("L{};", self.model.class_name(c));
        self.descriptors.push(d.clone());
        d
    }

    fn type_descriptor(&mut self, t: &Type) -> String {
        let d = match t {
            Type::Void => "V".to_string(),
            other => other.erasure(self.model).descriptor(self.model),
        };
        self.descriptors.push(d.clone());
        d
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
                let d = self.class_descriptor(*ty);
                ElementValue::Enum {
                    type_name: pool.utf8(&d),
                    const_name: pool.utf8(name.as_str()),
                }
            }
            AValue::Class(t) => {
                let d = self.type_descriptor(t);
                ElementValue::Class(pool.utf8(&d))
            }
            AValue::Annotation(c) => ElementValue::Annotation(self.compound(pool, c)),
            AValue::Array(values) => {
                ElementValue::Array(values.iter().map(|v| self.value(pool, v)).collect())
            }
        }
    }

    fn compound(&mut self, pool: &mut ConstantPoolBuilder, c: &Compound) -> Annotation {
        let d = self.class_descriptor(c.ty);
        let type_index = pool.utf8(&d);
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

    pub fn code_local_annotations(
        &mut self,
        pool: &mut ConstantPoolBuilder,
        entries: &[(Compound, Vec<(u8, u8)>, Label, Label, u16)],
    ) -> Vec<CodeAttr> {
        let grouped: Vec<(Compound, Vec<(u8, u8)>, Vec<LocalVarTarget<Label>>)> = entries
            .iter()
            .map(|(anno, path, start, end, index)| {
                (
                    anno.clone(),
                    path.clone(),
                    vec![LocalVarTarget {
                        start: *start,
                        end: *end,
                        index: *index,
                    }],
                )
            })
            .collect();
        let mut visible = Vec::new();
        let mut invisible = Vec::new();
        for (anno, path, ranges) in grouped {
            let retention = self.retention(anno.ty);
            if retention == Retention::Source {
                continue;
            }
            let annotation = TypeAnnotation {
                target_type: 0x40,
                target_info: TargetInfo::LocalVar(ranges),
                target_path: path,
                annotation: self.compound(pool, &anno),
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
