use merapi_model::{ClassId, Flags, ModuleId, PrimitiveType, Type};
use merapi_span::{Span, Symbol, TextSize};
use merapi_syntax::ast::{self, AstNode};

use crate::attr::{Attr, ClassCx, LocalInfo, start};
use crate::enter::AnonInfo;
use crate::ir::*;
use crate::messages;
use crate::resolve::Resolved;

fn unused_member_name(cx: &ClassCx<'_>, name: &str) -> Symbol {
    let mut name = name.to_string();
    if let Ok(info) = cx.model.complete(cx.class) {
        while info
            .fields
            .iter()
            .map(|f| (f.name, f.flags))
            .chain(info.methods.iter().map(|m| (m.name, m.flags)))
            .any(|(n, flags)| n.as_str() == name && !flags.contains(Flags::SYNTHETIC))
        {
            name.push('$');
        }
    }
    Symbol::intern(&name)
}

pub fn values_field(cx: &ClassCx<'_>) -> MemberRef {
    let array = Type::array(Type::class(cx.class));
    MemberRef {
        owner: cx.class,
        name: unused_member_name(cx, "$VALUES"),
        descriptor: Symbol::intern(&array.descriptor(cx.model)),
        owner_is_interface: false,
    }
}

#[allow(clippy::too_many_arguments)]
fn method_unit(
    name: &str,
    descriptor: String,
    flags: u32,
    ret: Type,
    params: Vec<LocalId>,
    locals: Vec<LocalVar>,
    stmts: Vec<Stmt>,
    pos: TextSize,
) -> MethodUnit {
    MethodUnit {
        name: Symbol::intern(name),
        descriptor: Symbol::intern(&descriptor),
        flags: Flags(flags),
        kind: MethodKind::Method,
        ret,
        params,
        locals,
        body: Some(Block { stmts, end: pos }),
        pos,
        header_end: pos,
        body_pos: pos,
        throws: Vec::new(),
        signature: None,
        frame: 0,
        param_flags: Vec::new(),
        param_names: Vec::new(),
        param_annos: Vec::new(),
    }
}

pub fn values_method(cx: &ClassCx<'_>, pos: TextSize) -> MethodUnit {
    let model = cx.model;
    let array = Type::array(Type::class(cx.class));
    let desc = array.descriptor(model);
    let array_class = model.enter_class(ModuleId::UNNAMED, &desc);
    let field = values_field(cx);
    let get = Expr::new(
        ExprKind::StaticField {
            field,
            named: false,
            simple: false,
        },
        array.clone(),
        pos,
    );
    let object_has_clone = model
        .methods_named(cx.syms.object, "clone")
        .is_ok_and(|methods| !methods.is_empty());
    if !cx.syms.ecj && !object_has_clone {
        let int = Type::Primitive(PrimitiveType::Int);
        let result = LocalId(0);
        let local = Expr::new(ExprKind::Local(result), array.clone(), pos);
        let values = || {
            Expr::new(
                ExprKind::StaticField {
                    field,
                    named: false,
                    simple: false,
                },
                array.clone(),
                pos,
            )
        };
        let length = {
            let values = values();
            Expr::new(ExprKind::ArrayLength(Box::new(values)), int.clone(), pos)
        };
        let array_value = Expr::new(
            ExprKind::NewArray { dims: vec![length] },
            array.clone(),
            pos,
        );
        let assign = Expr::new(
            ExprKind::Assign {
                target: Box::new(local.clone()),
                value: Box::new(array_value),
            },
            array.clone(),
            pos,
        );
        let system = model
            .find("java/lang/System")
            .unwrap_or_else(|| model.enter_class(ModuleId::UNNAMED, "java/lang/System"));
        let zero = |pos| Expr::constant(Const::Int(0), int.clone(), pos);
        let length = {
            let values = values();
            Expr::new(ExprKind::ArrayLength(Box::new(values)), int.clone(), pos)
        };
        let copy = Expr::new(
            ExprKind::Invoke {
                kind: InvokeKind::Static,
                receiver: None,
                method: MemberRef {
                    owner: system,
                    name: Symbol::intern("arraycopy"),
                    descriptor: Symbol::intern("(Ljava/lang/Object;ILjava/lang/Object;II)V"),
                    owner_is_interface: false,
                },
                args: vec![values(), zero(pos), local.clone(), zero(pos), length],
                thrown: Box::new([]),
                param_types: Box::new([]),
            },
            Type::Void,
            pos,
        );
        let locals = vec![LocalVar {
            name: Symbol::intern("$result"),
            ty: array.clone(),
            pos,
            synthetic: true,
            is_final: true,
            constant: false,
            kind: VarKind::Local,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        }];
        return method_unit(
            "values",
            format!("(){desc}"),
            Flags::PUBLIC.0 | Flags::STATIC.0,
            array,
            Vec::new(),
            locals,
            vec![
                Stmt {
                    kind: StmtKind::Expr(assign),
                    pos,
                },
                Stmt {
                    kind: StmtKind::Expr(copy),
                    pos,
                },
                Stmt {
                    kind: StmtKind::Return(Some(local)),
                    pos,
                },
            ],
            pos,
        );
    }
    let clone = Expr::new(
        ExprKind::Invoke {
            kind: InvokeKind::Virtual,
            receiver: Some(Box::new(get)),
            method: MemberRef {
                owner: array_class,
                name: Symbol::intern("clone"),
                descriptor: Symbol::intern("()Ljava/lang/Object;"),
                owner_is_interface: false,
            },
            args: Vec::new(),
            thrown: Box::new([]),
            param_types: Box::new([]),
        },
        cx.syms.object_type(),
        pos,
    );
    let cast = Expr::new(ExprKind::CheckCast(Box::new(clone)), array.clone(), pos);
    method_unit(
        "values",
        format!("(){desc}"),
        Flags::PUBLIC.0 | Flags::STATIC.0,
        array,
        Vec::new(),
        Vec::new(),
        vec![Stmt {
            kind: StmtKind::Return(Some(cast)),
            pos,
        }],
        pos,
    )
}

pub fn value_of_method(cx: &ClassCx<'_>, pos: TextSize) -> MethodUnit {
    let model = cx.model;
    let this_ty = Type::class(cx.class);
    let string = cx.syms.string_type();
    let locals = vec![LocalVar {
        name: Symbol::intern("name"),
        ty: string.clone(),
        pos,
        synthetic: false,
        is_final: false,
        constant: false,
        kind: VarKind::Param,
        annos: Vec::new(),
        decl_annos: Vec::new(),
    }];
    let enum_class = model.find("java/lang/Enum").unwrap_or(cx.syms.object);
    let call = Expr::new(
        ExprKind::Invoke {
            kind: InvokeKind::Static,
            receiver: None,
            method: MemberRef {
                owner: enum_class,
                name: Symbol::intern("valueOf"),
                descriptor: Symbol::intern("(Ljava/lang/Class;Ljava/lang/String;)Ljava/lang/Enum;"),
                owner_is_interface: false,
            },
            args: vec![
                Expr::new(
                    ExprKind::ClassLit(this_ty.clone()),
                    Type::class(cx.syms.class),
                    pos,
                ),
                Expr::new(ExprKind::Local(LocalId(0)), string, pos),
            ],
            thrown: Box::new([]),
            param_types: Box::new([]),
        },
        Type::class(enum_class),
        pos,
    );
    let cast = Expr::new(ExprKind::CheckCast(Box::new(call)), this_ty.clone(), pos);
    let mut m = method_unit(
        "valueOf",
        format!("(Ljava/lang/String;){}", this_ty.descriptor(model)),
        Flags::PUBLIC.0 | Flags::STATIC.0,
        this_ty,
        vec![LocalId(0)],
        locals,
        vec![Stmt {
            kind: StmtKind::Return(Some(cast)),
            pos,
        }],
        pos,
    );
    m.param_flags = vec![Flags::MANDATED.0 as u16];
    m
}

pub fn private_values_method(
    cx: &ClassCx<'_>,
    constants: &[MemberRef],
    pos: TextSize,
) -> MethodUnit {
    let this_ty = Type::class(cx.class);
    let array = Type::array(this_ty.clone());
    let elements = constants
        .iter()
        .map(|f| {
            Expr::new(
                ExprKind::StaticField {
                    field: *f,
                    named: false,
                    simple: false,
                },
                this_ty.clone(),
                pos,
            )
        })
        .collect();
    let lit = Expr::new(ExprKind::ArrayLiteral { elements }, array.clone(), pos);
    method_unit(
        unused_member_name(cx, "$values").as_str(),
        format!("(){}", array.descriptor(cx.model)),
        Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::SYNTHETIC.0,
        array,
        Vec::new(),
        Vec::new(),
        vec![Stmt {
            kind: StmtKind::Return(Some(lit)),
            pos,
        }],
        pos,
    )
}

pub fn values_init(cx: &ClassCx<'_>, pos: TextSize) -> (Initializer, FieldUnit) {
    let field = values_field(cx);
    let array = Type::array(Type::class(cx.class));
    let call = Expr::new(
        ExprKind::Invoke {
            kind: InvokeKind::Static,
            receiver: None,
            method: MemberRef {
                owner: cx.class,
                name: unused_member_name(cx, "$values"),
                descriptor: Symbol::intern(&format!("(){}", array.descriptor(cx.model))),
                owner_is_interface: false,
            },
            args: Vec::new(),
            thrown: Box::new([]),
            param_types: Box::new([]),
        },
        array.clone(),
        pos,
    );
    (
        Initializer::Field {
            is_static: true,
            field,
            value: call,
            pos,
            start: pos,
            locals: Vec::new(),
            frame: 0,
        },
        FieldUnit {
            name: field.name,
            descriptor: field.descriptor,
            flags: Flags(Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::FINAL.0 | Flags::SYNTHETIC.0),
            constant: None,
            ty: array,
            has_init: true,
            pos,
            signature: None,
        },
    )
}

pub fn enum_param_flags(declared: &[LocalVar], params: &[LocalId]) -> Vec<u16> {
    let mut flags = vec![Flags::SYNTHETIC.0 as u16, Flags::SYNTHETIC.0 as u16];
    for p in params.iter().skip(2) {
        let f = if declared[p.index()].is_final {
            Flags::FINAL.0
        } else {
            0
        };
        flags.push(f as u16);
    }
    flags
}

pub fn declared_signature(descriptor: Symbol) -> Symbol {
    let d = descriptor.as_str();
    Symbol::intern(&d.replacen("(Ljava/lang/String;I", "(", 1))
}

impl Attr<'_, '_> {
    pub fn declare_enum_params(&mut self, pos: TextSize) -> (LocalId, LocalId) {
        let string = self.syms().string_type();
        let a = self.declare_local(
            Symbol::intern("$enum$name"),
            string,
            pos,
            None,
            LocalInfo {
                is_final: false,
                constant: None,
                has_init: true,
                kind: VarKind::Param,
            },
        );
        let b = self.declare_local(
            Symbol::intern("$enum$ordinal"),
            Type::Primitive(PrimitiveType::Int),
            pos,
            None,
            LocalInfo {
                is_final: false,
                constant: None,
                has_init: true,
                kind: VarKind::Param,
            },
        );
        self.locals[a.index()].synthetic = true;
        self.locals[b.index()].synthetic = true;
        self.enum_params = Some((a, b));
        (a, b)
    }

    pub fn enum_super_call(&mut self, pos: TextSize, at: Span) -> Expr {
        let Some((a, b)) = self.enum_params else {
            return Expr::error(pos);
        };
        let Some(e) = self.model().find("java/lang/Enum") else {
            return Expr::error(pos);
        };
        let args = vec![self.local_expr(a, pos), self.local_expr(b, pos)];
        self.select_super = true;
        let call = self.resolve_ctor_call(e, args, pos, at);
        self.select_super = false;
        call
    }

    pub fn prepend_enum_args(&self, call: &mut Expr, pos: TextSize) {
        let Some((a, b)) = self.enum_params else {
            return;
        };
        let name = self.local_expr(a, pos);
        let ordinal = self.local_expr(b, pos);
        prepend_args(call, name, ordinal);
    }

    pub fn enum_constant(&mut self, c: &ast::EnumConstant, ordinal: usize) -> Expr {
        let before = self.arg_missing;
        let out = self.enum_constant_inner(c, ordinal);
        self.commit_arg_missing(before, c.syntax());
        out
    }

    fn enum_left_abstract(&self) -> bool {
        self.cx.sources.specialized_enum(self.cx.index)
            && crate::resolve::first_unimplemented(self.cx).is_some()
    }

    fn enum_constant_inner(&mut self, c: &ast::EnumConstant, ordinal: usize) -> Expr {
        let node = c.syntax();
        let pos = c
            .name()
            .map(|t| t.text_range().start())
            .unwrap_or_else(|| start(node));
        let name = c
            .name()
            .map(|t| ast::token_name(&t).to_string())
            .unwrap_or_default();
        let created = match self.syms().ecj {
            true => None,
            false => c
                .args()
                .map(|a| a.syntax().clone())
                .or_else(|| c.body().map(|b| b.syntax().clone())),
        };
        let at = match c.name().filter(|_| self.syms().ecj) {
            Some(name) => Span::new(self.cx.file, name.text_range()),
            None => self.span_at(created.map_or(pos, |n| start(&n)), node),
        };
        let class = self.cx.class;
        let this_ty = self.cx.this_type.clone();
        let cargs = self.call_args(c.args());
        if c.body().is_none() && !self.syms().ecj && self.enum_left_abstract() {
            let shown = self.types().class_symbol(class);
            self.error(messages::ABSTRACT_INSTANTIATION, at, &[shown]);
            return Expr::error(pos);
        }
        let ctx = crate::infer::CallContext {
            expected: None,
            poly: false,
            forced: None,
            plain: false,
        };
        let (call, _) =
            self.resolve_ctor_call_typed(class, &this_ty, cargs, ctx, false, None, pos, at);
        let ExprKind::Invoke {
            method,
            args,
            thrown,
            param_types,
            ..
        } = call.kind
        else {
            let index = c.body().filter(|_| !self.syms().ecj).and_then(|body| {
                let file = self.cx.scope.file_index;
                self.cx.sources.class_at(file, body.syntax())
            });
            if let Some(index) = index {
                let info = AnonInfo {
                    superclass: Some(this_ty),
                    interfaces: Vec::new(),
                    ctor_params: vec![
                        self.syms().string_type(),
                        Type::Primitive(PrimitiveType::Int),
                    ],
                    ctor_throws: Vec::new(),
                    varargs: false,
                    super_outer: None,
                    super_ctor: None,
                    super_has_outer: false,
                    diamond: false,
                };
                let _ = self.cx.sources.classes()[index].set_anon(info);
                let _ = self.attribute_nested_class(index);
            }
            return Expr::error(pos);
        };
        let string = self.syms().string_type();
        let int = Type::Primitive(PrimitiveType::Int);
        let name_expr = Expr::constant(Const::string(&name), string.clone(), pos);
        let ordinal_expr = Expr::constant(Const::Int(ordinal as i32), int.clone(), pos);
        let mut e = match c.body() {
            Some(body) => {
                let Some(index) = self
                    .cx
                    .sources
                    .class_at(self.cx.scope.file_index, body.syntax())
                else {
                    return Expr::error(pos);
                };
                let mut ctor_params = vec![string.clone(), int.clone()];
                ctor_params.extend(param_types.iter().cloned());
                let varargs = self
                    .model()
                    .complete(method.owner)
                    .ok()
                    .and_then(|info| {
                        info.methods
                            .iter()
                            .find(|m| m.name == method.name && m.descriptor == method.descriptor)
                            .map(|m| m.flags.contains(Flags::VARARGS))
                    })
                    .unwrap_or(false);
                if varargs {
                    self.warn_anonymous_varargs(&param_types, &param_types, at);
                }
                let info = AnonInfo {
                    superclass: Some(this_ty.clone()),
                    interfaces: Vec::new(),
                    ctor_params,
                    ctor_throws: thrown.to_vec(),
                    varargs,
                    super_outer: None,
                    super_ctor: Some(method),
                    super_has_outer: false,
                    diamond: false,
                };
                let _ = self.cx.sources.classes()[index].set_anon(info);
                let anon_id = self.cx.sources.classes()[index].id;
                let Ok(anon_info) = self.model().complete(anon_id) else {
                    return Expr::error(pos);
                };
                let Some(ctor) = anon_info.methods.iter().find(|m| m.is_constructor()) else {
                    return Expr::error(pos);
                };
                let member = MemberRef {
                    owner: anon_id,
                    name: ctor.name,
                    descriptor: ctor.descriptor,
                    owner_is_interface: false,
                };
                let pts = ctor.params.clone();
                let thrown = ctor.throws.clone();
                let _ = self.attribute_nested_class(index);
                Expr::new(
                    ExprKind::New {
                        class: anon_id,
                        ctor: member,
                        args,
                        thrown,
                        param_types: pts[2.min(pts.len())..].to_vec().into_boxed_slice(),
                        refs: Vec::new(),
                    },
                    this_ty.clone(),
                    pos,
                )
            }
            None => Expr::new(
                ExprKind::New {
                    class,
                    ctor: method,
                    args,
                    thrown,
                    param_types,
                    refs: Vec::new(),
                },
                this_ty.clone(),
                pos,
            ),
        };
        prepend_args(&mut e, name_expr, ordinal_expr);
        e
    }

    pub fn enum_instantiation_error(&mut self, class: ClassId, at: Span, ty: &Type) -> bool {
        let is_enum = self
            .model()
            .complete(class)
            .is_ok_and(|i| i.flags.contains(Flags::ENUM));
        if is_enum {
            if self.syms().ecj {
                let shown = crate::unused::Short(self.model()).short_type(ty);
                self.error(messages::ENUM_CANT_BE_INSTANTIATED, at, &[shown]);
            } else {
                self.error(messages::ENUM_CANT_BE_INSTANTIATED, at, &[]);
            }
        }
        is_enum
    }
}

pub fn prepend_args(call: &mut Expr, name: Expr, ordinal: Expr) {
    if let ExprKind::Invoke {
        args, param_types, ..
    }
    | ExprKind::New {
        args, param_types, ..
    } = &mut call.kind
    {
        let mut pts = vec![name.ty.clone(), ordinal.ty.clone()];
        pts.extend(param_types.iter().cloned());
        *param_types = pts.into_boxed_slice();
        args.insert(0, ordinal);
        args.insert(0, name);
    }
}

const COMPILE_TIME_ENUM_MAPPING_SINCE: u32 = 21;

impl Attr<'_, '_> {
    pub fn enum_class_of(&self, ty: &Type) -> Option<ClassId> {
        if matches!(
            ty,
            Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_)
        ) {
            return None;
        }
        let c = self.types().erasure(ty).class_id()?;
        let info = self.model().complete(c).ok()?;
        if !info.flags.contains(Flags::ENUM) {
            return None;
        }
        if matches!(info.nesting, merapi_model::Nesting::Anonymous { .. }) {
            return info.superclass_id();
        }
        Some(c)
    }

    pub fn local_enum(&self, enum_class: ClassId) -> bool {
        let sources = self.cx.sources;
        if sources.options.javac < COMPILE_TIME_ENUM_MAPPING_SINCE {
            return false;
        }
        sources
            .class_index(enum_class)
            .is_some_and(|i| sources.outermost(i) == sources.outermost(self.cx.index))
            && !sources.enum_constant_body(self.cx.index)
    }

    pub(crate) fn enum_constant_names(&self, enum_class: ClassId) -> Vec<Symbol> {
        match self.cx.sources.class_index(enum_class) {
            Some(i) => self
                .cx
                .sources
                .enum_constants(i)
                .iter()
                .filter_map(|c| c.name())
                .map(|t| Symbol::intern(&ast::token_name(&t)))
                .collect(),
            None => self
                .model()
                .complete(enum_class)
                .map(|info| {
                    info.fields
                        .iter()
                        .filter(|f| f.flags.contains(Flags::ENUM))
                        .map(|f| f.name)
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    pub fn enum_map_field(
        &mut self,
        enum_class: ClassId,
        switch_pos: TextSize,
    ) -> Option<MemberRef> {
        let top = self.cx.sources.outermost(self.cx.index);
        self.cx
            .sources
            .switch_map_label(self.model(), top, enum_class, None, switch_pos)
            .map(|(f, _)| f)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enum_case_label(
        &mut self,
        e: &ast::Expr,
        enum_class: ClassId,
        enum_map: &mut Option<MemberRef>,
        seen: &mut Vec<Const>,
        case_pos: TextSize,
        case_node: &merapi_syntax::SyntaxNode,
        switch_pos: TextSize,
    ) -> Option<Const> {
        if !matches!(e, ast::Expr::NameExpr(_))
            && !crate::features::Feature::PatternSwitch.allowed_in(self.cx.sources.options.source)
        {
            let at = self.span_of(e.syntax());
            self.error(messages::ENUM_LABEL_MUST_BE_UNQUALIFIED_ENUM, at, &[]);
            return None;
        }
        let label = self.ecj_enum_label(e);
        let name = match &label {
            ast::Expr::NameExpr(n) => n.name().map(|t| ast::token_name(&t).to_string()),
            ast::Expr::FieldAccess(f) => {
                let mark = self.diags.len();
                let ok = f.receiver().is_some_and(|r| {
                    matches!(self.qualifier(&r, true, false), Resolved::Type(c) if c == enum_class)
                });
                if !ok && !self.syms().ecj {
                    self.diags.truncate(mark);
                }
                if ok {
                    f.name().map(|t| ast::token_name(&t).to_string())
                } else {
                    None
                }
            }
            _ => None,
        };
        let names = self.enum_constant_names(enum_class);
        let sym = if let Some(name) = name.filter(|n| names.iter().any(|c| c.as_str() == n)) {
            self.ecj_check_parentheses(e);
            Symbol::intern(&name)
        } else {
            if self.ecj_unknown_enum_label(e, enum_class) {
                return None;
            }
            if !crate::features::Feature::PatternSwitch.allowed_in(self.cx.sources.options.source) {
                let at = self.span_of(e.syntax());
                self.error(messages::ENUM_LABEL_MUST_BE_UNQUALIFIED_ENUM, at, &[]);
                return None;
            }
            let (class, sym) = self.other_enum_label(e, enum_class)?;
            if class != enum_class {
                return None;
            }
            sym
        };
        let value = if self.local_enum(enum_class) {
            names.iter().position(|c| *c == sym).unwrap_or(0) as i32
        } else {
            let top = self.cx.sources.outermost(self.cx.index);
            let (field, label) = self.cx.sources.switch_map_label(
                self.model(),
                top,
                enum_class,
                Some(sym),
                switch_pos,
            )?;
            *enum_map = Some(field);
            label
        };
        let c = Const::Int(value);
        let _ = (case_pos, case_node);
        if seen.contains(&c) {
            let at = self.span_at(crate::attr::start(e.syntax()), e.syntax());
            self.error(messages::DUPLICATE_CASE_LABEL, at, &[]);
            return None;
        }
        seen.push(c.clone());
        Some(c)
    }

    pub fn enum_selector(
        &self,
        selector: Expr,
        enum_class: ClassId,
        map: Option<MemberRef>,
        at: TextSize,
    ) -> Expr {
        let pos = match self.syms().ecj {
            true => selector.pos,
            false => at,
        };
        let int = Type::Primitive(PrimitiveType::Int);
        let owner = self
            .types()
            .erasure(&selector.ty)
            .class_id()
            .unwrap_or(enum_class);
        let ordinal = Expr::new(
            ExprKind::Invoke {
                kind: InvokeKind::Virtual,
                receiver: Some(Box::new(selector)),
                method: MemberRef {
                    owner,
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
        match map {
            Some(field) => Expr::new(
                ExprKind::ArrayElement {
                    array: Box::new(Expr::new(
                        ExprKind::StaticField {
                            field,
                            named: false,
                            simple: false,
                        },
                        Type::array(int.clone()),
                        pos,
                    )),
                    index: Box::new(ordinal),
                },
                int,
                pos,
            ),
            None => ordinal,
        }
    }
}
