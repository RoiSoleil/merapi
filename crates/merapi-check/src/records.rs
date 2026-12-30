use merapi_diag::Diagnostic;
use merapi_model::{Flags, PrimitiveType, Type};
use merapi_span::{Span, Symbol, TextSize};

use crate::attr::{Attr, ClassCx, LocalInfo};
use crate::enter::{CanonicalKind, MethodSource};
use crate::ir::*;
use crate::messages;
use merapi_syntax::ast::{self, AstNode};

pub fn component_fields(cx: &ClassCx<'_>) -> Vec<FieldUnit> {
    let Some(record) = &cx.header.record else {
        return Vec::new();
    };
    record
        .components
        .iter()
        .enumerate()
        .filter_map(|(i, (_, _, pos))| {
            let f = cx.info.fields.get(i)?;
            Some(FieldUnit {
                name: f.name,
                descriptor: f.descriptor,
                flags: f.flags,
                constant: None,
                ty: f.ty.clone(),
                has_init: false,
                pos: *pos,
                signature: f
                    .generic_signature
                    .then(|| Symbol::intern(&f.ty.signature(cx.model))),
            })
        })
        .collect()
}

fn field_ref(cx: &ClassCx<'_>, i: usize) -> MemberRef {
    let f = &cx.info.fields[i];
    MemberRef {
        owner: cx.class,
        name: f.name,
        descriptor: f.descriptor,
        owner_is_interface: false,
    }
}

impl Attr<'_, '_> {
    pub fn declare_components(&mut self, final_from: Option<&[bool]>) -> Vec<LocalId> {
        let Some(record) = &self.cx.header.record else {
            return Vec::new();
        };
        let components = record.components.clone();
        components
            .iter()
            .enumerate()
            .map(|(i, (name, ty, pos))| {
                self.declare_local(
                    *name,
                    ty.clone(),
                    *pos,
                    None,
                    LocalInfo {
                        is_final: final_from.and_then(|f| f.get(i).copied()).unwrap_or(false),
                        constant: None,
                        has_init: true,
                        kind: VarKind::Param,
                    },
                )
            })
            .collect()
    }

    pub(crate) fn warn_raw_components(&mut self) {
        let Some(ast::TypeDecl::RecordDecl(record)) = self.cx.sources.decl(self.cx.index) else {
            return;
        };
        if self.syms().ecj {
            return;
        }
        for component in record.header().iter().flat_map(|h| h.components()) {
            let Some(ty) = component.ty() else {
                continue;
            };
            let saved = self.suppress;
            self.suppress |= crate::lint::variable_suppressions(component.modifiers().as_ref());
            let mark = self.diags.len();
            self.validate_node(&ty, true);
            let found = self.diags.split_off(mark);
            let raw = |d: &Diagnostic| d.key == messages::RAW_CLASS_USE;
            self.diags.extend(found.into_iter().filter(raw));
            self.suppress = saved;
        }
    }

    pub fn component_assignments(&self, params: &[LocalId], pos: TextSize) -> Vec<Stmt> {
        params
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let field = field_ref(self.cx, i);
                let ty = self.locals[p.index()].ty.clone();
                Stmt {
                    kind: StmtKind::Expr(Expr::new(
                        ExprKind::Assign {
                            target: Box::new(Expr::new(
                                ExprKind::Field {
                                    receiver: Box::new(Expr::new(
                                        ExprKind::This,
                                        self.cx.this_type.clone(),
                                        pos,
                                    )),
                                    field,
                                    named: true,
                                    inline: None,
                                },
                                ty.clone(),
                                pos,
                            )),
                            value: Box::new(self.local_expr(p, pos)),
                        },
                        ty,
                        pos,
                    )),
                    pos,
                }
            })
            .collect()
    }
}

pub fn canonical_kind(cx: &ClassCx<'_>, index: usize) -> Option<CanonicalKind> {
    let (i, kind) = cx.header.record.as_ref()?.canonical?;
    (i == index).then_some(kind)
}

pub fn implicit_canonical(
    cx: &ClassCx<'_>,
    index: usize,
    pos: TextSize,
    decl: &merapi_syntax::SyntaxNode,
) -> (MethodUnit, Vec<Diagnostic>) {
    let minfo = &cx.info.methods[index];
    let mut attr = Attr::new(cx, false);
    attr.in_ctor = true;
    attr.ret = Some(Type::Void);
    let params = attr.declare_components(None);
    let mut stmts = Vec::new();
    if let Some(sup) = cx.info.superclass_id() {
        let at = crate::enter::node_span(cx.file, pos, decl);
        attr.select_super = true;
        let call = attr.resolve_ctor_call(sup, Vec::new(), pos, at);
        attr.select_super = false;
        stmts.push(Stmt {
            kind: StmtKind::Expr(call),
            pos,
        });
    }
    attr.warn_raw_components();
    if let Some(header) = ast::RecordDecl::cast(decl.clone()).and_then(|r| r.header()) {
        attr.check_record_varargs(minfo, &header, None);
    }
    let assigns = attr.component_assignments(&params, pos);
    if cx.sources.options.value_classes() {
        stmts.splice(0..0, assigns);
    } else {
        stmts.extend(assigns);
    }
    let names = params.iter().map(|p| attr.locals[p.index()].name).collect();
    let unit = MethodUnit {
        name: minfo.name,
        descriptor: minfo.descriptor,
        flags: minfo.flags,
        kind: MethodKind::Constructor {
            calls_this: false,
            generated: true,
            implicit: false,
        },
        ret: Type::Void,
        params: params.clone(),
        locals: attr.locals,
        body: Some(Block { stmts, end: pos }),
        pos,
        header_end: pos,
        body_pos: pos,
        throws: Vec::new(),
        signature: minfo
            .generic_signature
            .then(|| Symbol::intern(&cx.model.method_signature(minfo))),
        frame: attr.frame,
        param_flags: vec![0; params.len()],
        param_names: names,
        param_annos: Vec::new(),
    };
    (unit, attr.diags)
}

fn object_methods_call(
    cx: &ClassCx<'_>,
    name: &str,
    args: Vec<Expr>,
    ret: Type,
    pos: TextSize,
) -> Expr {
    let model = cx.model;
    let this_desc = Type::class(cx.class).descriptor(model);
    let (desc, ret_desc) = match name {
        "toString" => (format!("({this_desc})"), "Ljava/lang/String;"),
        "hashCode" => (format!("({this_desc})"), "I"),
        _ => (format!("({this_desc}Ljava/lang/Object;)"), "Z"),
    };
    let components: Vec<Symbol> = cx
        .header
        .record
        .as_ref()
        .map(|r| r.components.iter().map(|(n, _, _)| *n).collect())
        .unwrap_or_default();
    let names: Vec<&str> = components.iter().map(|n| n.as_str()).collect();
    let mut static_args = vec![
        BootstrapArg::Class(cx.class),
        BootstrapArg::String(Symbol::intern(&names.join(";"))),
    ];
    for i in 0..components.len() {
        static_args.push(BootstrapArg::GetField(field_ref(cx, i)));
    }
    let bootstrap = MemberRef {
        owner: model
            .find("java/lang/runtime/ObjectMethods")
            .unwrap_or(cx.syms.object),
        name: Symbol::intern("bootstrap"),
        descriptor: Symbol::intern(
            "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/TypeDescriptor;Ljava/lang/Class;Ljava/lang/String;[Ljava/lang/invoke/MethodHandle;)Ljava/lang/Object;",
        ),
        owner_is_interface: false,
    };
    Expr::new(
        ExprKind::Bootstrap(Box::new(IndyCall {
            bootstrap,
            name: Symbol::intern(name),
            descriptor: Symbol::intern(&format!("{desc}{ret_desc}")),
            args,
            static_args,
        })),
        ret,
        pos,
    )
}

pub fn generated_method(cx: &ClassCx<'_>, index: usize, pos: TextSize) -> Option<MethodUnit> {
    let minfo = &cx.info.methods[index];
    let source = cx.header.methods[index];
    let this = || Expr::new(ExprKind::This, cx.this_type.clone(), pos);
    let mut locals = Vec::new();
    let mut params = Vec::new();
    let value = match source {
        MethodSource::RecordToString => {
            object_methods_call(cx, "toString", vec![this()], cx.syms.string_type(), pos)
        }
        MethodSource::RecordHashCode => object_methods_call(
            cx,
            "hashCode",
            vec![this()],
            Type::Primitive(PrimitiveType::Int),
            pos,
        ),
        MethodSource::RecordEquals => {
            locals.push(LocalVar {
                name: Symbol::intern("o"),
                ty: cx.syms.object_type(),
                pos,
                synthetic: false,
                is_final: false,
                constant: false,
                kind: VarKind::Param,
                annos: Vec::new(),
                decl_annos: Vec::new(),
            });
            params.push(LocalId(0));
            object_methods_call(
                cx,
                "equals",
                vec![
                    this(),
                    Expr::new(ExprKind::Local(LocalId(0)), cx.syms.object_type(), pos),
                ],
                Type::Primitive(PrimitiveType::Boolean),
                pos,
            )
        }
        MethodSource::RecordAccessor { component } => {
            let field = field_ref(cx, component);
            Expr::new(
                ExprKind::Field {
                    receiver: Box::new(this()),
                    field,
                    named: false,
                    inline: None,
                },
                minfo.ret.clone(),
                pos,
            )
        }
        _ => return None,
    };
    Some(MethodUnit {
        name: minfo.name,
        descriptor: minfo.descriptor,
        flags: minfo.flags,
        kind: MethodKind::RecordMember {
            accessor: matches!(source, MethodSource::RecordAccessor { .. }),
        },
        ret: minfo.ret.clone(),
        params,
        locals,
        body: Some(Block {
            stmts: vec![Stmt {
                kind: StmtKind::Return(Some(value)),
                pos,
            }],
            end: pos,
        }),
        pos,
        header_end: pos,
        body_pos: pos,
        throws: Vec::new(),
        signature: minfo
            .generic_signature
            .then(|| Symbol::intern(&cx.model.method_signature(minfo))),
        frame: 0,
        param_flags: Vec::new(),
        param_names: Vec::new(),
        param_annos: Vec::new(),
    })
}

pub fn is_generated(source: MethodSource) -> bool {
    matches!(
        source,
        MethodSource::RecordToString
            | MethodSource::RecordHashCode
            | MethodSource::RecordEquals
            | MethodSource::RecordAccessor { .. }
    )
}

pub fn compact_assignment_count(unit: &ClassUnit, m: &MethodUnit) -> usize {
    let compact = unit.flags.contains(Flags::RECORD)
        && matches!(
            m.kind,
            MethodKind::Constructor {
                generated: false,
                ..
            }
        )
        && !m.params.is_empty()
        && m.param_flags.len() == m.params.len()
        && m.param_flags.iter().all(|&f| f == Flags::MANDATED.0 as u16);
    if compact { m.params.len() } else { 0 }
}

pub fn param_flags_for(kind: CanonicalKind, locals: &[LocalVar], params: &[LocalId]) -> Vec<u16> {
    params
        .iter()
        .map(|p| match kind {
            CanonicalKind::Compact => Flags::MANDATED.0 as u16,
            _ => {
                if locals[p.index()].is_final {
                    Flags::FINAL.0 as u16
                } else {
                    0
                }
            }
        })
        .collect()
}

fn access_name(flags: Flags) -> &'static str {
    if flags.contains(Flags::PUBLIC) {
        "public"
    } else if flags.contains(Flags::PROTECTED) {
        "protected"
    } else if flags.contains(Flags::PRIVATE) {
        "private"
    } else {
        "package"
    }
}

fn access_rank(flags: Flags) -> u8 {
    if flags.contains(Flags::PUBLIC) {
        3
    } else if flags.contains(Flags::PROTECTED) {
        2
    } else if flags.contains(Flags::PRIVATE) {
        0
    } else {
        1
    }
}

fn ecj_readable(cx: &ClassCx<'_>, ty: &Type) -> String {
    match ty {
        Type::Primitive(p) => p.keyword().to_string(),
        Type::Array(c) => format!("{}[]", ecj_readable(cx, c)),
        Type::Class(c) => {
            let mut out = match &c.outer {
                Some(o) => format!("{}.{}", ecj_readable(cx, o), cx.types.simple_name(c.class)),
                None => cx
                    .model
                    .class_name(c.class)
                    .as_str()
                    .replace(['/', '$'], "."),
            };
            if !c.args.is_empty() {
                let args: Vec<String> = c.args.iter().map(|a| ecj_readable(cx, a)).collect();
                out.push_str(&format!("<{}>", args.join(",")));
            }
            out
        }
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Unbounded => "?".to_string(),
            merapi_model::Wildcard::Extends(b) => format!("? extends {}", ecj_readable(cx, b)),
            merapi_model::Wildcard::Super(b) => format!("? super {}", ecj_readable(cx, b)),
        },
        _ => cx.types.display(ty),
    }
}

pub fn check_member(cx: &ClassCx<'_>, index: usize, member: &ast::Member) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let Some(record) = &cx.header.record else {
        return out;
    };
    let minfo = &cx.info.methods[index];
    let record_name = cx.types.simple_name(cx.class);
    let name_pos = match member {
        ast::Member::MethodDecl(m) => m.name(),
        ast::Member::ConstructorDecl(c) => c.name(),
        ast::Member::CompactConstructorDecl(c) => c.name(),
        _ => None,
    };
    let Some(tok) = name_pos else {
        return out;
    };
    let at = crate::enter::token_span(cx.file, &tok);
    if let Some(kind) = canonical_kind(cx, index) {
        let word = if kind == CanonicalKind::Compact {
            "compact"
        } else {
            "canonical"
        };
        if cx.sources.options.ecj.active
            && let ast::Member::ConstructorDecl(c) = member
        {
            let params: Vec<ast::Parameter> = c
                .parameters()
                .map(|l| l.params().collect())
                .unwrap_or_default();
            let component_varargs = match cx.sources.decl(cx.index) {
                Some(ast::TypeDecl::RecordDecl(d)) => d
                    .header()
                    .and_then(|h| h.components().last())
                    .is_some_and(|c| c.is_varargs()),
                _ => false,
            };
            let erasure_error = |out: &mut Vec<Diagnostic>, i: usize| {
                if let (Some(p), Some(ty)) = (params.get(i), minfo.params.get(i))
                    && let Some(node) = p.ty()
                {
                    let node = ast::AstNode::syntax(&node);
                    let mut range = node.text_range();
                    if let Some(lt) = node
                        .descendants_with_tokens()
                        .filter_map(|e| e.into_token())
                        .find(|t| t.kind() == merapi_syntax::SyntaxKind::LT)
                    {
                        range = merapi_span::TextRange::new(range.start(), lt.text_range().start());
                    }
                    if let Some(dots) = ast::AstNode::syntax(p)
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .find(|t| t.kind() == merapi_syntax::SyntaxKind::ELLIPSIS)
                    {
                        range = merapi_span::TextRange::new(range.start(), dots.text_range().end());
                    }
                    out.push(
                        Diagnostic::error(messages::ECJ_CANONICAL_CONSTRUCTOR_ERASURE)
                            .arg(ecj_readable(cx, ty))
                            .at(Span::new(cx.file, range)),
                    );
                }
            };
            if minfo.flags.contains(Flags::VARARGS) != component_varargs && !params.is_empty() {
                erasure_error(&mut out, params.len() - 1);
            }
            for (i, (p, (_, c, _))) in minfo.params.iter().zip(&record.components).enumerate() {
                if p != c {
                    erasure_error(&mut out, i);
                }
            }
        }
        if access_rank(minfo.flags) < access_rank(cx.info.flags) && cx.sources.options.ecj.active {
            let range = crate::check::ecj_member_header_range(member).unwrap_or(tok.text_range());
            out.push(
                Diagnostic::error(messages::ECJ_CANONICAL_CONSTRUCTOR_VISIBILITY_REDUCED)
                    .arg(record_name.clone())
                    .at(Span::new(cx.file, range)),
            );
        } else if access_rank(minfo.flags) < access_rank(cx.info.flags) {
            out.push(
                Diagnostic::error(messages::INVALID_CANONICAL_CONSTRUCTOR_IN_RECORD)
                    .arg(word)
                    .arg(record_name.clone())
                    .arg(format!(
                        "attempting to assign stronger access privileges; was {}",
                        access_name(cx.info.flags)
                    ))
                    .at(at),
            );
            return out;
        }
        if cx.sources.options.ecj.active
            && let ast::Member::ConstructorDecl(c) = member
            && let Some(throws) = c.throws_clause()
        {
            let range = merapi_span::TextRange::new(
                tok.text_range().start(),
                ast::AstNode::syntax(&throws).text_range().end(),
            );
            out.push(
                Diagnostic::error(messages::ECJ_CANONICAL_CONSTRUCTOR_THROWS)
                    .arg(record_name.clone())
                    .at(Span::new(cx.file, range)),
            );
        }
        let body = match member {
            ast::Member::ConstructorDecl(c) => c.body(),
            ast::Member::CompactConstructorDecl(c) => c.body(),
            _ => None,
        };
        let ctor_call = |s: ast::Stmt| match s {
            ast::Stmt::ExprStmt(es) => matches!(
                es.expr(),
                Some(ast::Expr::MethodCall(mc)) if mc.is_constructor_invocation()
            ),
            _ => false,
        };
        let calls_ctor = body.as_ref().is_some_and(|b| {
            if cx.sources.options.javac >= 22 {
                b.statements().any(ctor_call)
            } else {
                b.statements().next().is_some_and(ctor_call)
            }
        });
        if cx.sources.options.ecj.active {
            let key = if kind == CanonicalKind::Compact {
                messages::ECJ_COMPACT_CONSTRUCTOR_CALL
            } else {
                messages::ECJ_CANONICAL_CONSTRUCTOR_CALL
            };
            let calls = body.iter().flat_map(|b| {
                let all = cx.sources.options.javac >= 22;
                b.statements()
                    .enumerate()
                    .filter(move |(i, _)| all || *i == 0)
                    .map(|(_, s)| s)
            });
            for s in calls.filter(|s| ctor_call(s.clone())) {
                let range = ast::AstNode::syntax(&s).text_range();
                out.push(Diagnostic::error(key).at(Span::new(cx.file, range)));
            }
        } else if calls_ctor
            && (!cx.sources.options.value_classes() || kind == CanonicalKind::Compact)
        {
            out.push(
                Diagnostic::error(messages::INVALID_CANONICAL_CONSTRUCTOR_IN_RECORD)
                    .arg("canonical")
                    .arg(record_name.clone())
                    .arg("canonical constructor must not contain explicit constructor invocation")
                    .at(at),
            );
        }
        let ecj = cx.sources.options.ecj.active;
        if !minfo.type_params.is_empty() && !ecj {
            out.push(
                Diagnostic::error(messages::INVALID_CANONICAL_CONSTRUCTOR_IN_RECORD)
                    .arg("canonical")
                    .arg(record_name.clone())
                    .arg("canonical constructor must not declare type variables")
                    .at(at),
            );
        }
        if ecj
            && let ast::Member::ConstructorDecl(c) = member
            && c.type_parameters().is_some()
        {
            let range = crate::check::ecj_member_header_range(member).unwrap_or(tok.text_range());
            out.push(
                Diagnostic::error(messages::ECJ_CANONICAL_CONSTRUCTOR_GENERIC)
                    .arg(record_name.clone())
                    .at(Span::new(cx.file, range)),
            );
        }
        if !ecj && let ast::Member::ConstructorDecl(c) = member {
            let params = c.parameters();
            let params = params.iter().flat_map(|l| l.params());
            let varargs = matches!(cx.sources.decl(cx.index), Some(ast::TypeDecl::RecordDecl(d))
                if d.header().and_then(|h| h.components().last()).is_some_and(|c| c.is_varargs()));
            let count = record.components.len();
            for (i, (p, (_, component, _))) in params.zip(&record.components).enumerate() {
                let same = minfo.params.get(i).is_none_or(|t| {
                    crate::enter::is_erroneous_type(cx.model, t)
                        || crate::enter::is_erroneous_type(cx.model, component)
                        || crate::generics::TypeOps::is_same_type(&cx.types, t, component)
                });
                if same && p.is_varargs() == (varargs && i + 1 == count) {
                    continue;
                }
                let pos = p.name().map_or(tok.text_range(), |t| t.text_range());
                out.push(
                    Diagnostic::error(messages::INVALID_CANONICAL_CONSTRUCTOR_IN_RECORD)
                        .arg("canonical")
                        .arg(record_name.clone())
                        .arg("type and arity must match that of the corresponding record component")
                        .at(Span::new(cx.file, pos)),
                );
            }
        }
        if kind == CanonicalKind::Explicit
            && let ast::Member::ConstructorDecl(c) = member
        {
            let names: Vec<String> = c
                .parameters()
                .map(|l| {
                    l.params()
                        .filter_map(|p| p.name())
                        .map(|t| ast::token_name(&t).to_string())
                        .collect()
                })
                .unwrap_or_default();
            let mismatch = names
                .iter()
                .zip(&record.components)
                .any(|(n, (c, _, _))| n.as_str() != c.as_str());
            if ecj {
                let tokens = c.parameters().into_iter().flat_map(|l| {
                    let names: Vec<_> = l.params().filter_map(|p| p.name()).collect();
                    names
                });
                for (token, (component, _, _)) in tokens.zip(&record.components) {
                    let name = ast::token_name(&token);
                    if name != component.as_str() {
                        out.push(
                            Diagnostic::error(crate::ecj_messages::CANONICAL_PARAMETER_NAME)
                                .arg(name)
                                .arg(component.as_str())
                                .at(Span::new(at.file, token.text_range())),
                        );
                    }
                }
            } else if mismatch {
                out.push(
                    Diagnostic::error(messages::INVALID_CANONICAL_CONSTRUCTOR_IN_RECORD)
                        .arg(word)
                        .arg(record_name.clone())
                        .arg("invalid parameter names in canonical constructor")
                        .at(at),
                );
            }
        }
        let throws = match member {
            ast::Member::ConstructorDecl(c) => c.throws_clause(),
            ast::Member::CompactConstructorDecl(c) => c.throws_clause(),
            _ => None,
        };
        if !ecj && throws.is_some() {
            out.push(
                Diagnostic::error(messages::INVALID_CANONICAL_CONSTRUCTOR_IN_RECORD)
                    .arg(word)
                    .arg(record_name)
                    .arg(format!("throws clause not allowed for {word} constructor"))
                    .at(at),
            );
        }
        return out;
    }
    if let ast::Member::ConstructorDecl(c) = member {
        let this_call = |s: &ast::Stmt| match s {
            ast::Stmt::ExprStmt(es) => matches!(
                es.expr(),
                Some(ast::Expr::MethodCall(mc)) if mc.is_constructor_invocation()
                    && mc.name().is_some_and(|t| t.kind() == merapi_syntax::SyntaxKind::THIS_KW)
            ),
            _ => false,
        };
        let stmts: Vec<ast::Stmt> = c
            .body()
            .map(|b| b.statements().collect())
            .unwrap_or_default();
        let key = if cx.sources.options.javac >= 22 || cx.sources.options.ecj.active {
            (!stmts.iter().any(this_call))
                .then_some(messages::NON_CANONICAL_CONSTRUCTOR_INVOKE_ANOTHER_CONSTRUCTOR)
        } else {
            (!stmts.first().is_some_and(this_call))
                .then_some(messages::FIRST_STATEMENT_MUST_BE_CALL_TO_ANOTHER_CONSTRUCTOR)
        };
        if let Some(key) = key {
            let at = if cx.sources.options.ecj.active {
                let super_call = |s: &ast::Stmt| match s {
                    ast::Stmt::ExprStmt(es) => matches!(
                        es.expr(),
                        Some(ast::Expr::MethodCall(mc)) if mc.is_constructor_invocation()
                    ),
                    _ => false,
                };
                match stmts.iter().find(|s| super_call(s)) {
                    Some(s) => Span::new(cx.file, ast::AstNode::syntax(s).text_range()),
                    None => crate::check::ecj_member_header_range(member)
                        .map_or(at, |r| Span::new(cx.file, r)),
                }
            } else {
                at
            };
            out.push(
                Diagnostic::error(key)
                    .arg(cx.types.display(&Type::class(cx.class)))
                    .at(at),
            );
        }
        return out;
    }
    if cx.sources.options.ecj.active
        && let ast::Member::MethodDecl(m) = member
        && minfo.params.is_empty()
        && let Some((_, ty, _)) = record.components.iter().find(|(n, _, _)| *n == minfo.name)
    {
        let header = crate::check::ecj_member_header_range(member).unwrap_or(tok.text_range());
        let end = m.throws_clause().map_or(header.end(), |t| {
            ast::AstNode::syntax(&t).text_range().end()
        });
        let header = Span::new(
            cx.file,
            merapi_span::TextRange::new(tok.text_range().start(), end),
        );
        let unresolved = matches!(ty, Type::Error) || matches!(minfo.ret, Type::Error);
        if (minfo.ret != *ty || unresolved)
            && let Some(ret) = m.return_type()
        {
            let node = ast::AstNode::syntax(&ret);
            let mut range = node.text_range();
            if let Some(lt) = node
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == merapi_syntax::SyntaxKind::LT)
            {
                range = merapi_span::TextRange::new(range.start(), lt.text_range().start());
            }
            out.push(
                Diagnostic::error(messages::ECJ_ACCESSOR_RETURN_TYPE)
                    .arg(ecj_component_type_text(cx, member, minfo.name, ty))
                    .at(Span::new(cx.file, range)),
            );
        }
        if m.type_parameters().is_some() {
            out.push(Diagnostic::error(messages::ECJ_ACCESSOR_GENERIC).at(header));
        }
        if !minfo.flags.contains(Flags::PUBLIC) {
            out.push(Diagnostic::error(messages::ECJ_ACCESSOR_NOT_PUBLIC).at(header));
        }
        if minfo.flags.contains(Flags::STATIC) {
            out.push(Diagnostic::error(messages::ECJ_ACCESSOR_STATIC).at(header));
        }
        if m.throws_clause().is_some() {
            out.push(Diagnostic::error(messages::ECJ_ACCESSOR_THROWS).at(header));
        }
        return out;
    }
    if let ast::Member::MethodDecl(_) = member
        && minfo.params.is_empty()
        && let Some((_, ty, _)) = record.components.iter().find(|(n, _, _)| *n == minfo.name)
    {
        let detail = if !minfo.flags.contains(Flags::PUBLIC) {
            Some("accessor method must be public".to_string())
        } else if minfo.ret != *ty {
            Some(format!(
                "return type of accessor method {}() must match the type of record component {}",
                minfo.name, minfo.name
            ))
        } else if cx.sources.options.ecj.active {
            None
        } else if !minfo.throws.is_empty() {
            Some("throws clause not allowed for accessor method".to_string())
        } else if !minfo.type_params.is_empty() {
            Some("accessor method must not be generic".to_string())
        } else if minfo.flags.contains(Flags::STATIC) {
            Some("accessor method must not be static".to_string())
        } else {
            None
        };
        if let Some(detail) = detail {
            out.push(
                Diagnostic::error(messages::INVALID_ACCESSOR_METHOD_IN_RECORD)
                    .arg(record_name)
                    .arg(detail)
                    .at(at),
            );
        }
    }
    out
}

pub fn safe_varargs_components(
    cx: &ClassCx<'_>,
    decl: &merapi_syntax::SyntaxNode,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let Some(header) = ast::RecordDecl::cast(decl.clone()).and_then(|r| r.header()) else {
        return out;
    };
    for (i, comp) in header.components().enumerate() {
        let generated = cx
            .header
            .methods
            .contains(&MethodSource::RecordAccessor { component: i });
        if !generated {
            continue;
        }
        let safe = comp.modifiers().and_then(|m| {
            m.annotations().find(|a| {
                let mut attr = Attr::new(cx, false);
                attr.resolve_annotation_type(a)
                    .is_some_and(|c| cx.model.class_name(c).as_str() == "java/lang/SafeVarargs")
            })
        });
        if let Some(annotation) = safe
            && let Some(name) = comp.name()
        {
            if !cx.sources.options.ecj.active {
                let pos = crate::attr::start(ast::AstNode::syntax(&annotation));
                let reason = format!("Accessor {}() is not a varargs method.", name.text());
                out.push(
                    Diagnostic::error(messages::VARARGS_INVALID_TRUSTME_ANNO)
                        .arg("SafeVarargs")
                        .arg(reason)
                        .at(Span::new(cx.file, merapi_span::TextRange::empty(pos))),
                );
                continue;
            }
            out.push(
                Diagnostic::error(messages::ECJ_SAFE_VARARGS_RECORD_COMPONENT)
                    .arg(name.text().to_string())
                    .at(Span::new(cx.file, name.text_range())),
            );
        }
    }
    out
}

fn ecj_component_type_text(
    cx: &ClassCx<'_>,
    member: &ast::Member,
    name: Symbol,
    ty: &Type,
) -> String {
    if !matches!(ty, Type::Error) {
        return crate::unused::Short(cx.model).short_type(ty);
    }
    member
        .syntax()
        .ancestors()
        .find_map(ast::RecordDecl::cast)
        .and_then(|r| r.header())
        .and_then(|h| {
            h.components().find(|c| {
                c.name()
                    .is_some_and(|n| ast::token_name(&n) == name.as_str())
            })
        })
        .and_then(|c| c.ty())
        .map(|t| {
            let tokens: Vec<_> = t
                .syntax()
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .filter(|tok| {
                    !tok.parent_ancestors()
                        .any(|a| a.kind() == merapi_syntax::SyntaxKind::ANNOTATION)
                })
                .collect();
            let text: String = tokens.iter().map(|tok| tok.text().to_string()).collect();
            let segments: Vec<String> = tokens
                .iter()
                .take_while(|tok| {
                    !matches!(
                        tok.kind(),
                        merapi_syntax::SyntaxKind::LT | merapi_syntax::SyntaxKind::L_BRACK
                    )
                })
                .filter(|tok| tok.kind() == merapi_syntax::SyntaxKind::IDENT)
                .map(|tok| tok.text().to_string())
                .collect();
            let simple_found = segments.first().is_some_and(|first| {
                matches!(
                    cx.scope.lookup_type(first, t.syntax()),
                    crate::enter::Lookup::Found(_) | crate::enter::Lookup::TypeVar(..)
                )
            });
            let package_len = if simple_found {
                Some(0)
            } else {
                (1..=segments.len()).find_map(|i| {
                    cx.sources
                        .find(cx.model, cx.scope.file_index, &segments[..i].join("/"))
                        .map(|_| i - 1)
                })
            };
            let base_found = package_len.is_some();
            let mut depth = 0u32;
            let mut out = String::new();
            for ch in text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
            {
                match ch {
                    '<' if !base_found => depth += 1,
                    '>' if !base_found => depth = depth.saturating_sub(1),
                    _ if depth > 0 => {}
                    c => out.push(c),
                }
            }
            for sep in [",", "<", ">", "[", "]"] {
                out = out
                    .replace(&format!(" {sep}"), sep)
                    .replace(&format!("{sep} "), sep);
            }
            match package_len {
                Some(n) if n > 0 => {
                    let package = format!("{}.", segments[..n].join("."));
                    out.strip_prefix(&package)
                        .map(str::to_string)
                        .unwrap_or(out)
                }
                _ => out,
            }
        })
        .unwrap_or_default()
}

pub const OBJECT_NO_ARG_METHODS: [&str; 8] = [
    "clone",
    "finalize",
    "getClass",
    "hashCode",
    "notify",
    "notifyAll",
    "toString",
    "wait",
];

pub fn illegal_component_names(
    cx: &ClassCx<'_>,
    decl: &merapi_syntax::SyntaxNode,
) -> Vec<Diagnostic> {
    let Some(header) = ast::RecordDecl::cast(decl.clone()).and_then(|r| r.header()) else {
        return Vec::new();
    };
    let record = cx.types.simple_name(cx.class);
    header
        .components()
        .filter_map(|c| c.name())
        .filter(|n| OBJECT_NO_ARG_METHODS.contains(&&*ast::token_name(n)))
        .map(|n| {
            Diagnostic::error(messages::ILLEGAL_RECORD_COMPONENT_NAME)
                .arg(ast::token_name(&n).to_string())
                .arg(record.clone())
                .at(Span::new(cx.file, n.text_range()))
        })
        .collect()
}
