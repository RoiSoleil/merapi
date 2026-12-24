use std::sync::Arc;

use merapi_model::{
    ClassId, ClassInfo, ClassSource, EnclosingMethodInfo, Flags, Model, ModuleId, Nesting,
    PrimitiveType, Result, SourceCompleter, Type,
};
use merapi_span::{Symbol, TextSize};

use crate::enter::Sources;
use crate::ir::*;

#[derive(Default)]
pub struct SwitchMaps {
    pub class: Option<ClassId>,
    pub enums: Vec<(ClassId, Vec<Symbol>, TextSize)>,
}

struct MapCompleter {
    enclosing: ClassId,
    major_version: u16,
    source_file: Option<Symbol>,
}

impl SourceCompleter for MapCompleter {
    fn complete(&self, model: &Model, class: ClassId) -> Result<ClassInfo> {
        Ok(ClassInfo {
            name: model.class_name(class),
            module: ModuleId::UNNAMED,
            package: model.class_package(class),
            major_version: self.major_version,
            minor_version: 0,
            flags: Flags(Flags::STATIC.0 | Flags::SYNTHETIC.0 | Flags::SUPER.0),
            simple_name: Symbol::intern(""),
            nesting: Nesting::Anonymous {
                enclosing: self.enclosing,
            },
            superclass: Some(Type::class(model.object_class())),
            interfaces: Box::new([]),
            type_params: Box::new([]),
            type_vars: Box::new([]),
            generic_signature: false,
            fields: Box::new([]),
            methods: Box::new([]),
            member_classes: Box::new([]),
            member_names: Box::new([]),
            enclosing_method: Some(EnclosingMethodInfo {
                class: self.enclosing,
                method: None,
            }),
            nest_host: None,
            nest_members: Box::new([]),
            permitted_subclasses: Box::new([]),
            record_components: Box::new([]),
            source_file: self.source_file,
            annotation_types: Box::new([]),
            type_annos: None,
            annotation_meta: Default::default(),
        })
    }
}

pub fn map_field_name(model: &Model, e: ClassId) -> Symbol {
    let name = model.class_name(e).as_str().replace(['/', '$'], "$");
    Symbol::intern(&format!("$SwitchMap${name}"))
}

impl Sources {
    pub(crate) fn define_synthetic_class(&self, model: &Model, top: usize) -> ClassId {
        let top_class = &self.classes()[top];
        let base = model.class_name(top_class.id).to_string();
        let module = model.class_module(top_class.id);
        let mut i = self.anon_next.get(&top).copied().unwrap_or(1);
        loop {
            let name = format!("{base}${i}");
            i += 1;
            if model.is_defined(module, &name) {
                continue;
            }
            let completer = MapCompleter {
                enclosing: top_class.id,
                major_version: self.options.major_version,
                source_file: self.files[top_class.file]
                    .path
                    .file_name()
                    .map(|n| Symbol::intern(&n.to_string_lossy())),
            };
            if let Ok(id) =
                model.define_class(module, &name, ClassSource::Source(Arc::new(completer)))
            {
                return id;
            }
        }
    }

    pub fn switch_map_label(
        &self,
        model: &Model,
        top: usize,
        enum_class: ClassId,
        constant: Option<Symbol>,
        switch_pos: TextSize,
    ) -> Option<(MemberRef, i32)> {
        let mut maps = self.switch_maps.lock();
        let entry = maps.entry(top).or_default();
        let class = match entry.class {
            Some(c) => c,
            None => {
                let id = self.define_synthetic_class(model, top);
                entry.class = Some(id);
                id
            }
        };
        let slot = match entry.enums.iter().position(|(e, _, _)| *e == enum_class) {
            Some(i) => i,
            None => {
                entry.enums.push((enum_class, Vec::new(), switch_pos));
                entry.enums.len() - 1
            }
        };
        let names = &mut entry.enums[slot].1;
        let label = match constant {
            None => 0,
            Some(constant) => match names.iter().position(|n| *n == constant) {
                Some(i) => i + 1,
                None => {
                    names.push(constant);
                    names.len()
                }
            },
        };
        Some((
            MemberRef {
                owner: class,
                name: map_field_name(model, enum_class),
                descriptor: Symbol::intern("[I"),
                owner_is_interface: false,
            },
            label as i32,
        ))
    }

    pub fn switch_map_unit(&self, model: &Model, top: usize) -> Option<ClassUnit> {
        let maps = self.switch_maps.lock();
        let entry = maps.get(&top)?;
        let class = entry.class?;
        let top_class = &self.classes()[top];
        let int = Type::Primitive(PrimitiveType::Int);
        let int_array = Type::array(int.clone());
        let nsfe = model.find("java/lang/NoSuchFieldError")?;
        let mut fields = Vec::new();
        let mut locals = Vec::new();
        let mut stmts = Vec::new();
        let mut ids = 0u32;
        for (e, _, pos) in &entry.enums {
            let name = map_field_name(model, *e);
            fields.push(FieldUnit {
                name,
                descriptor: Symbol::intern("[I"),
                flags: Flags(Flags::STATIC.0 | Flags::FINAL.0 | Flags::SYNTHETIC.0),
                constant: None,
                ty: int_array.clone(),
                has_init: true,
                pos: *pos,
                signature: None,
            });
        }
        let mut end_pos = TextSize::from(0);
        for (e, constants, switch_pos) in entry.enums.iter().rev() {
            let pos = *switch_pos;
            end_pos = pos;
            let field = MemberRef {
                owner: class,
                name: map_field_name(model, *e),
                descriptor: Symbol::intern("[I"),
                owner_is_interface: false,
            };
            let enum_ty = Type::class(*e);
            let enum_desc = enum_ty.descriptor(model);
            let map = || {
                Expr::new(
                    ExprKind::StaticField {
                        field,
                        named: false,
                        simple: false,
                    },
                    int_array.clone(),
                    pos,
                )
            };
            let values = Expr::new(
                ExprKind::Invoke {
                    kind: InvokeKind::Static,
                    receiver: None,
                    method: MemberRef {
                        owner: *e,
                        name: Symbol::intern("values"),
                        descriptor: Symbol::intern(&format!("()[{enum_desc}")),
                        owner_is_interface: false,
                    },
                    args: Vec::new(),
                    thrown: Box::new([]),
                    param_types: Box::new([]),
                },
                Type::array(enum_ty.clone()),
                pos,
            );
            let length = Expr::new(ExprKind::ArrayLength(Box::new(values)), int.clone(), pos);
            let array = Expr::new(
                ExprKind::NewArray { dims: vec![length] },
                int_array.clone(),
                pos,
            );
            stmts.push(Stmt {
                kind: StmtKind::Expr(Expr::new(
                    ExprKind::Assign {
                        target: Box::new(map()),
                        value: Box::new(array),
                    },
                    int_array.clone(),
                    pos,
                )),
                pos,
            });
            for (i, c) in constants.iter().enumerate() {
                let constant = Expr::new(
                    ExprKind::StaticField {
                        field: MemberRef {
                            owner: *e,
                            name: *c,
                            descriptor: Symbol::intern(&enum_desc),
                            owner_is_interface: false,
                        },
                        named: false,
                        simple: false,
                    },
                    enum_ty.clone(),
                    pos,
                );
                let ordinal = Expr::new(
                    ExprKind::Invoke {
                        kind: InvokeKind::Virtual,
                        receiver: Some(Box::new(constant)),
                        method: MemberRef {
                            owner: *e,
                            name: Symbol::intern("ordinal"),
                            descriptor: Symbol::intern("()I"),
                            owner_is_interface: false,
                        },
                        args: Vec::new(),
                        thrown: Box::new([]),
                        param_types: Box::new([]),
                    },
                    int.clone(),
                    pos,
                );
                let store = Expr::new(
                    ExprKind::Assign {
                        target: Box::new(Expr::new(
                            ExprKind::ArrayElement {
                                array: Box::new(map()),
                                index: Box::new(ordinal),
                            },
                            int.clone(),
                            pos,
                        )),
                        value: Box::new(Expr::constant(Const::Int(i as i32 + 1), int.clone(), pos)),
                    },
                    int.clone(),
                    pos,
                );
                let param = LocalId(locals.len() as u32);
                locals.push(LocalVar {
                    name: Symbol::intern("e"),
                    ty: Type::class(nsfe),
                    pos,
                    synthetic: false,
                    is_final: false,
                    constant: false,
                    kind: VarKind::CatchParam,
                    annos: Vec::new(),
                    decl_annos: Vec::new(),
                });
                ids += 1;
                stmts.push(Stmt {
                    kind: StmtKind::Try(Box::new(TryStmt {
                        id: ids,
                        resources: Vec::new(),
                        body: Block {
                            stmts: vec![Stmt {
                                kind: StmtKind::Expr(store),
                                pos,
                            }],
                            end: pos,
                        },
                        catches: vec![Catch {
                            param,
                            types: vec![(Type::class(nsfe), pos)],
                            annos: vec![Vec::new()],
                            body: Block::default(),
                            pos,
                        }],
                        finalizer: None,
                        end: pos,
                    })),
                    pos,
                });
            }
        }
        let nest = Nest {
            outer: Some(top_class.id),
            host: Some(top_class.id),
            enclosing_method: Some((top_class.id, None)),
            ..Nest::default()
        };
        Some(ClassUnit {
            class,
            name: model.class_name(class),
            flags: Flags(Flags::STATIC.0 | Flags::SYNTHETIC.0 | Flags::SUPER.0),
            superclass: Some(model.object_class()),
            interfaces: Vec::new(),
            fields,
            methods: Vec::new(),
            initializers: vec![Initializer::Block {
                is_static: true,
                locals,
                body: Block {
                    stmts,
                    end: end_pos,
                },
                pos: end_pos,
                frame: 0,
            }],
            constant_inits: Vec::new(),
            pruned_refs: true,
            label_refs: Vec::new(),
            label_classes: Vec::new(),
            lower_accesses: Vec::new(),
            init_order: vec![InitEntry {
                is_static: true,
                pos: end_pos,
                block: Some(0),
            }],
            uses_assert: false,
            assertions: None,
            preview: false,
            decl_pos: TextSize::from(0),
            start_pos: TextSize::from(0),
            file: self.files[top_class.file].file,
            source_file: self.files[top_class.file]
                .path
                .file_name()
                .map(|n| Symbol::intern(&n.to_string_lossy()))
                .unwrap_or_else(|| Symbol::intern("Unknown.java")),
            signature: None,
            nest,
            annotations: Default::default(),
            module: None,
            final_assigns: Vec::new(),
        })
    }
}
