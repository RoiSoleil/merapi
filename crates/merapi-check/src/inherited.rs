use merapi_classfile::{
    Annotation, Annotations, Attribute, Constant, ConstantPool, ElementValue, TargetInfo,
};
use merapi_model::{ClassId, Model, Type};
use merapi_span::Symbol;

use crate::annotate::{AValue, Compound, MemberAnnotations, TypeCompound, TypeTarget};
use crate::ir::{Const, MemberRef};

const INTERNAL: &str = "+Annotation";

struct Reader<'a> {
    model: &'a Model,
    owner: ClassId,
    pool: &'a ConstantPool<'a>,
}

impl Reader<'_> {
    fn text(&self, index: u16) -> Option<String> {
        let text = self.pool.utf8(index).ok()?;
        Some(text.to_str_lossy().into_owned())
    }

    fn ty(&self, index: u16) -> Option<Type> {
        let descriptor = format!("(){}", self.text(index)?);
        Some(crate::lower::descriptor_types(self.model, Some(self.owner), &descriptor).1)
    }

    fn value(&self, value: &ElementValue<'_>) -> Option<AValue> {
        Some(match value {
            ElementValue::Const { tag: b's', index } => {
                let text = self.pool.utf8(*index).ok()?.to_utf16()?;
                AValue::Const {
                    tag: b's',
                    value: Const::String(text.into()),
                }
            }
            ElementValue::Const { tag, index } => AValue::Const {
                tag: *tag,
                value: match self.pool.get(*index).ok()? {
                    Constant::Integer(v) => Const::Int(v),
                    Constant::Long(v) => Const::Long(v),
                    Constant::Float(v) => Const::Float(v),
                    Constant::Double(v) => Const::Double(v),
                    _ => return None,
                },
            },
            ElementValue::Enum {
                type_name,
                const_name,
            } => AValue::Enum {
                ty: self.ty(*type_name)?.class_id()?,
                name: Symbol::intern(&self.text(*const_name)?),
            },
            ElementValue::Class(index) => AValue::Class(self.ty(*index)?),
            ElementValue::Annotation(a) => AValue::Annotation(self.compound(a)?),
            ElementValue::Array(values) => AValue::Array(
                values
                    .iter()
                    .map(|v| self.value(&v.ok()?))
                    .collect::<Option<_>>()?,
            ),
        })
    }

    fn compound(&self, annotation: &Annotation<'_>) -> Option<Compound> {
        let ty = self.ty(annotation.type_index)?.class_id()?;
        let values = annotation.elements.iter().map(|pair| {
            let pair = pair.ok()?;
            let name = Symbol::intern(&self.text(pair.name_index)?);
            Some((name, self.value(&pair.value)?))
        });
        Some(Compound {
            ty,
            values: values.collect::<Option<_>>()?,
        })
    }

    fn declared(&self, list: &Annotations<'_>, out: &mut Vec<Compound>) {
        for annotation in list.iter().filter_map(Result::ok) {
            let internal = self
                .text(annotation.type_index)
                .is_none_or(|name| name.trim_end_matches(';').ends_with(INTERNAL));
            if !internal {
                out.extend(self.compound(&annotation));
            }
        }
    }
}

fn target(kind: u8, info: &TargetInfo<'_>) -> Option<TypeTarget> {
    Some(match (kind, info) {
        (0x01, TargetInfo::TypeParameter { index }) => TypeTarget::MethodTypeParameter(*index),
        (
            0x12,
            TargetInfo::TypeParameterBound {
                type_parameter,
                bound,
            },
        ) => TypeTarget::MethodTypeParameterBound(*type_parameter, *bound),
        (0x14, _) => TypeTarget::Return,
        (0x15, _) => TypeTarget::Receiver,
        (0x16, TargetInfo::FormalParameter { index }) => TypeTarget::Parameter(*index),
        (0x17, TargetInfo::Throws { type_index }) => TypeTarget::Throws(*type_index),
        _ => return None,
    })
}

pub(crate) fn compiled_annotations(
    model: &Model,
    class: ClassId,
    methods: &[MemberRef],
) -> Vec<MemberAnnotations> {
    let mut out = Vec::new();
    let Some(bytes) = model.class_file_bytes(class) else {
        return out;
    };
    let Ok(file) = merapi_classfile::ClassFile::parse(&bytes) else {
        return out;
    };
    let pool = &file.constant_pool;
    let reader = Reader {
        model,
        owner: class,
        pool,
    };
    for method in file.methods.iter() {
        let same = |index: u16, text: Symbol| {
            pool.utf8(index)
                .is_ok_and(|t| t.to_str_lossy() == text.as_str())
        };
        let Some(wanted) = methods.iter().find(|m| {
            same(method.name_index, m.name) && same(method.descriptor_index, m.descriptor)
        }) else {
            continue;
        };
        let mut found = MemberAnnotations {
            name: wanted.name,
            descriptor: wanted.descriptor,
            ..MemberAnnotations::default()
        };
        let count = crate::lower::descriptor_types(model, Some(class), wanted.descriptor.as_str())
            .0
            .len();
        let mut mismatch = false;
        for raw in method.attributes.iter() {
            match raw.decode(pool) {
                Ok(
                    Attribute::RuntimeVisibleAnnotations(list)
                    | Attribute::RuntimeInvisibleAnnotations(list),
                ) => reader.declared(&list, &mut found.decl),
                Ok(
                    Attribute::RuntimeVisibleParameterAnnotations(lists)
                    | Attribute::RuntimeInvisibleParameterAnnotations(lists),
                ) => {
                    mismatch |= lists.len() != count;
                    found.params.resize(count, Vec::new());
                    for (list, out) in lists.iter().zip(&mut found.params) {
                        if let Ok(list) = list {
                            reader.declared(&list, out);
                        }
                    }
                }
                Ok(
                    Attribute::RuntimeVisibleTypeAnnotations(list)
                    | Attribute::RuntimeInvisibleTypeAnnotations(list),
                ) => {
                    for a in list.iter().filter_map(Result::ok) {
                        if let Some(target) = target(a.target_type, &a.target_info)
                            && let Some(anno) = reader.compound(&a.annotation)
                        {
                            let path = a.target_path.iter();
                            found.types.push(TypeCompound {
                                anno,
                                target,
                                path: path.map(|p| (p.kind, p.argument_index)).collect(),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        if mismatch {
            found.params.clear();
        }
        out.push(found);
    }
    out
}
