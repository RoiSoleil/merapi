use merapi_model::{ClassId, Flags, ModuleId, PrimitiveType, Type};
use merapi_span::{Symbol, TextSize};

use crate::ir::*;
use crate::types::Types;

pub(crate) struct Case {
    pub impl_name: Symbol,
    pub kind: HandleKind,
    pub iface_class: String,
    pub sam_name: Symbol,
    pub sam_desc: Symbol,
    pub impl_class: String,
    pub impl_desc: Symbol,
    pub inst_desc: Symbol,
    pub func: Functional,
    pub handle: HandleKind,
    pub implementation: MemberRef,
    pub arg_types: Vec<Type>,
    pub indy_desc: Symbol,
}

fn java_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for u in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u as i32);
    }
    h
}

fn hash_map_order(calls: &[Symbol], compute_if_absent: bool) -> Vec<Symbol> {
    let bucket = |k: Symbol, cap: usize| {
        let h = java_hash(k.as_str()) as u32;
        ((h ^ (h >> 16)) as usize) & (cap - 1)
    };
    let mut cap = 16usize;
    let mut buckets: Vec<Vec<Symbol>> = vec![Vec::new(); cap];
    let mut size = 0usize;
    let resize = |buckets: &mut Vec<Vec<Symbol>>, cap: &mut usize| {
        *cap *= 2;
        let mut grown: Vec<Vec<Symbol>> = vec![Vec::new(); *cap];
        for list in buckets.iter() {
            for &k in list {
                grown[bucket(k, *cap)].push(k);
            }
        }
        *buckets = grown;
    };
    for &key in calls {
        if compute_if_absent && size > cap * 3 / 4 {
            resize(&mut buckets, &mut cap);
        }
        let b = bucket(key, cap);
        if buckets[b].contains(&key) {
            continue;
        }
        let existing = buckets[b].len();
        if compute_if_absent {
            buckets[b].insert(0, key);
        } else {
            buckets[b].push(key);
        }
        let treeify = if compute_if_absent {
            existing >= 7
        } else {
            existing >= 8
        };
        if treeify && cap < 64 {
            resize(&mut buckets, &mut cap);
        }
        size += 1;
        if !compute_if_absent && size > cap * 3 / 4 {
            resize(&mut buckets, &mut cap);
        }
    }
    buckets.into_iter().flatten().collect()
}

struct Builder<'t, 'a> {
    types: &'t Types<'a>,
    pos: TextSize,
    lambda_class: ClassId,
}

impl Builder<'_, '_> {
    fn class(&self, name: &str) -> ClassId {
        self.types.model.enter_class(ModuleId::UNNAMED, name)
    }

    fn string(&self) -> Type {
        Type::class(self.class("java/lang/String"))
    }

    fn getter(&self, param: LocalId, name: &str, ret: Type, desc: &str, args: Vec<Expr>) -> Expr {
        let pos = self.pos;
        Expr::new(
            ExprKind::Invoke {
                kind: InvokeKind::Virtual,
                receiver: Some(Box::new(Expr::new(
                    ExprKind::Local(param),
                    Type::class(self.lambda_class),
                    pos,
                ))),
                method: MemberRef {
                    owner: self.lambda_class,
                    name: Symbol::intern(name),
                    descriptor: Symbol::intern(desc),
                    owner_is_interface: false,
                },
                args,
                thrown: Box::new([]),
                param_types: Box::new([]),
            },
            ret,
            pos,
        )
    }

    fn equals(&self, param: LocalId, getter: &str, lit: &str) -> Expr {
        let pos = self.pos;
        let object = self.class("java/lang/Object");
        let recv = self.getter(
            param,
            getter,
            self.string(),
            "()Ljava/lang/String;",
            Vec::new(),
        );
        Expr::new(
            ExprKind::Invoke {
                kind: InvokeKind::Virtual,
                receiver: Some(Box::new(recv)),
                method: MemberRef {
                    owner: object,
                    name: Symbol::intern("equals"),
                    descriptor: Symbol::intern("(Ljava/lang/Object;)Z"),
                    owner_is_interface: false,
                },
                args: vec![Expr::constant(Const::string(lit), self.string(), pos)],
                thrown: Box::new([]),
                param_types: Box::new([Type::class(object)]),
            },
            Type::Primitive(PrimitiveType::Boolean),
            pos,
        )
    }

    fn throw_invalid(&self) -> Stmt {
        let pos = self.pos;
        let iae = self.class("java/lang/IllegalArgumentException");
        let new = Expr::new(
            ExprKind::New {
                class: iae,
                ctor: MemberRef {
                    owner: iae,
                    name: Symbol::intern("<init>"),
                    descriptor: Symbol::intern("(Ljava/lang/String;)V"),
                    owner_is_interface: false,
                },
                args: vec![Expr::constant(
                    Const::string("Invalid lambda deserialization"),
                    self.string(),
                    pos,
                )],
                thrown: Box::new([]),
                param_types: Box::new([self.string()]),
                refs: Vec::new(),
            },
            Type::class(iae),
            pos,
        );
        Stmt {
            kind: StmtKind::Throw(new),
            pos,
        }
    }

    fn captured_arg(&self, param: LocalId, i: usize, ty: &Type) -> Expr {
        let pos = self.pos;
        let object = Type::class(self.class("java/lang/Object"));
        let arg = self.getter(
            param,
            "getCapturedArg",
            object,
            "(I)Ljava/lang/Object;",
            vec![Expr::constant(
                Const::Int(i as i32),
                Type::Primitive(PrimitiveType::Int),
                pos,
            )],
        );
        match ty {
            Type::Primitive(p) => {
                let boxed = self.types.syms.boxed(*p);
                let cast = Expr::new(ExprKind::CheckCast(Box::new(arg)), boxed, pos);
                Expr::new(
                    ExprKind::Unbox {
                        expr: Box::new(cast),
                        prim: *p,
                    },
                    ty.clone(),
                    pos,
                )
            }
            Type::Class(c) if c.class == self.class("java/lang/Object") => arg,
            _ => Expr::new(ExprKind::CheckCast(Box::new(arg)), ty.clone(), pos),
        }
    }

    fn param(&self) -> LocalVar {
        LocalVar {
            name: Symbol::intern("lambda"),
            ty: Type::class(self.lambda_class),
            pos: self.pos,
            synthetic: false,
            is_final: true,
            constant: false,
            kind: VarKind::Param,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        }
    }

    fn case_method(&self, name: Symbol, cases: &[&Case]) -> MethodUnit {
        let mut stmts = self.case_tests(cases, true);
        stmts.push(self.throw_invalid());
        self.method(name, vec![self.param()], stmts)
    }

    fn case_tests(&self, cases: &[&Case], instantiated: bool) -> Vec<Stmt> {
        let pos = self.pos;
        let param = LocalId(0);
        let mut stmts = Vec::new();
        for c in cases {
            let kind = Expr::new(
                ExprKind::Binary {
                    op: BinaryOp::Eq,
                    operand: PrimitiveType::Int,
                    lhs: Box::new(self.getter(
                        param,
                        "getImplMethodKind",
                        Type::Primitive(PrimitiveType::Int),
                        "()I",
                        Vec::new(),
                    )),
                    rhs: Box::new(Expr::constant(
                        Const::Int(c.kind.code() as i32),
                        Type::Primitive(PrimitiveType::Int),
                        pos,
                    )),
                },
                Type::Primitive(PrimitiveType::Boolean),
                pos,
            );
            let tests = [
                ("getFunctionalInterfaceClass", c.iface_class.as_str()),
                ("getFunctionalInterfaceMethodName", c.sam_name.as_str()),
                ("getFunctionalInterfaceMethodSignature", c.sam_desc.as_str()),
                ("getImplClass", c.impl_class.as_str()),
                ("getImplMethodSignature", c.impl_desc.as_str()),
                ("getInstantiatedMethodType", c.inst_desc.as_str()),
            ];
            let checked = if instantiated {
                tests.len()
            } else {
                tests.len() - 1
            };
            let mut cond = kind;
            for (getter, lit) in tests.into_iter().take(checked) {
                cond = Expr::new(
                    ExprKind::CondAnd(Box::new(cond), Box::new(self.equals(param, getter, lit))),
                    Type::Primitive(PrimitiveType::Boolean),
                    pos,
                );
            }
            let args: Vec<Expr> = c
                .arg_types
                .iter()
                .enumerate()
                .map(|(i, t)| self.captured_arg(param, i, t))
                .collect();
            let indy = Expr::new(
                ExprKind::Indy(Box::new(Indy {
                    func: c.func.clone(),
                    handle: c.handle,
                    implementation: c.implementation,
                    args,
                    descriptor: c.indy_desc,
                })),
                Type::class(c.func.iface),
                pos,
            );
            stmts.push(Stmt {
                kind: StmtKind::If {
                    cond,
                    then: Box::new(Stmt {
                        kind: StmtKind::Return(Some(indy)),
                        pos,
                    }),
                    otherwise: None,
                },
                pos,
            });
        }
        stmts
    }

    fn method(&self, name: Symbol, locals: Vec<LocalVar>, stmts: Vec<Stmt>) -> MethodUnit {
        MethodUnit {
            name,
            descriptor: Symbol::intern("(Ljava/lang/invoke/SerializedLambda;)Ljava/lang/Object;"),
            flags: Flags(Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::SYNTHETIC.0),
            kind: MethodKind::Method,
            ret: Type::class(self.class("java/lang/Object")),
            params: vec![LocalId(0)],
            locals,
            body: Some(Block {
                stmts,
                end: self.pos,
            }),
            pos: self.pos,
            header_end: self.pos,
            body_pos: self.pos,
            throws: Vec::new(),
            signature: None,
            frame: 0,
            param_flags: Vec::new(),
            param_names: Vec::new(),
            param_annos: Vec::new(),
        }
    }
}

fn case_method_name(impl_name: Symbol) -> Symbol {
    if impl_name.as_str() == "<init>" {
        Symbol::intern("$deserializeLambda$init")
    } else {
        Symbol::intern(&format!("$deserializeLambda$${}", impl_name.as_str()))
    }
}

const NAME_HELPERS_SINCE: u32 = 27;

pub(crate) fn deserialize_methods(
    types: &Types<'_>,
    unit: &ClassUnit,
    cases: Vec<Case>,
    javac: u32,
) -> Vec<MethodUnit> {
    let helpers = javac >= NAME_HELPERS_SINCE;
    let builder = Builder {
        types,
        pos: unit.start_pos,
        lambda_class: types
            .model
            .enter_class(ModuleId::UNNAMED, "java/lang/invoke/SerializedLambda"),
    };
    let calls: Vec<Symbol> = cases.iter().map(|c| c.impl_name).collect();
    let order = hash_map_order(&calls, helpers);
    let mut out = Vec::new();
    let mut switch_cases = Vec::new();
    let pos = unit.start_pos;
    let target = TargetId(u32::MAX);
    for key in order {
        let group: Vec<&Case> = cases.iter().filter(|c| c.impl_name == key).collect();
        if !helpers {
            let mut stmts = builder.case_tests(&group, types.syms.ecj);
            stmts.push(Stmt {
                kind: StmtKind::Break(target),
                pos,
            });
            switch_cases.push(crate::ir::Case {
                labels: vec![(Const::string(key.as_str()), pos)],
                is_default: false,
                rule: false,
                stmts,
                pos,
                end: pos,
                pats: Vec::new(),
                guard: None,
                completes: false,
                label_uses: Vec::new(),
                label_exprs: Vec::new(),
                label_refs: Vec::new(),
            });
            continue;
        }
        let name = case_method_name(key);
        out.push(builder.case_method(name, &group));
        let call = Expr::new(
            ExprKind::Invoke {
                kind: InvokeKind::Static,
                receiver: None,
                method: MemberRef {
                    owner: unit.class,
                    name,
                    descriptor: Symbol::intern(
                        "(Ljava/lang/invoke/SerializedLambda;)Ljava/lang/Object;",
                    ),
                    owner_is_interface: unit.flags.contains(Flags::INTERFACE),
                },
                args: vec![Expr::new(
                    ExprKind::Local(LocalId(0)),
                    Type::class(builder.lambda_class),
                    pos,
                )],
                thrown: Box::new([]),
                param_types: Box::new([Type::class(builder.lambda_class)]),
            },
            Type::class(builder.class("java/lang/Object")),
            pos,
        );
        switch_cases.push(crate::ir::Case {
            labels: vec![(Const::string(key.as_str()), pos)],
            is_default: false,
            rule: false,
            stmts: vec![Stmt {
                kind: StmtKind::Return(Some(call)),
                pos,
            }],
            pos,
            end: pos,
            pats: Vec::new(),
            guard: None,
            completes: false,
            label_uses: Vec::new(),
            label_exprs: Vec::new(),
            label_refs: Vec::new(),
        });
    }
    let string = builder.string();
    let mut locals = vec![builder.param()];
    for name in ["s$", "tmp$"] {
        locals.push(LocalVar {
            name: Symbol::intern(name),
            ty: if name == "s$" {
                string.clone()
            } else {
                Type::Primitive(PrimitiveType::Int)
            },
            pos,
            synthetic: true,
            is_final: false,
            constant: false,
            kind: VarKind::Local,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        });
    }
    let selector = builder.getter(
        LocalId(0),
        "getImplMethodName",
        string,
        "()Ljava/lang/String;",
        Vec::new(),
    );
    let switch = Stmt {
        kind: StmtKind::Switch(Box::new(SwitchStmt {
            target,
            selector,
            kind: SwitchKind::String,
            cases: switch_cases,
            temps: Some([LocalId(1), LocalId(2)]),
            end: pos,
            pos,
            info: crate::ir::SwitchInfo::default(),
            missing: Vec::new(),
        })),
        pos,
    };
    let stmts = vec![switch, builder.throw_invalid()];
    out.push(builder.method(Symbol::intern("$deserializeLambda$"), locals, stmts));
    out
}
