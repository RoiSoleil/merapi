use std::cell::RefCell;

use merapi_diag::Diagnostic;
use merapi_model::{Flags, Model, Type};
use merapi_span::{Symbol, TextSize};
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::{Attr, ClassCx, LocalInfo, start};
use crate::enter::{Sources, node_span};
use crate::ir::*;
use crate::types::Types;

thread_local! {
    static EVALUATING: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
}

pub fn source_field_constant(
    model: &Model,
    sources: &Sources,
    index: usize,
    field: usize,
) -> Option<Const> {
    let class = &sources.classes()[index];
    let info = model.complete(class.id).ok()?;
    let header = sources.header(model, index)?;
    let cx = ClassCx {
        model,
        sources,
        syms: &sources.syms,
        types: Types::new(model, &sources.syms),
        index,
        class: class.id,
        info,
        header,
        file: sources.files[class.file].file,
        scope: sources.type_scope(model, index),
        ids: std::cell::Cell::new(0),
        uses_assert: std::cell::Cell::new(false),
        this_type: crate::generics::TypeOps::this_type(&Types::new(model, &sources.syms), class.id),
        class_suppress: crate::lint::suppressions(
            sources
                .decl(index)
                .as_ref()
                .and_then(crate::enter::decl_modifiers)
                .as_ref(),
        ),
    };
    field_constant(&cx, field)
}

pub fn field_constant(cx: &ClassCx<'_>, field: usize) -> Option<Const> {
    let finfo = cx.info.fields.get(field)?;
    if !finfo.flags.contains(Flags::FINAL)
        || !(finfo.ty.is_primitive() || cx.syms.is_string(&finfo.ty))
    {
        return None;
    }
    let cell = cx.sources.field_constant_cell(cx.index, field)?;
    if let Some(v) = cell.get() {
        return v.clone();
    }
    let key = (cx.index, field);
    if EVALUATING.with(|e| e.borrow().contains(&key)) {
        return None;
    }
    EVALUATING.with(|e| e.borrow_mut().push(key));
    let source = cx.header.fields[field];
    let init = cx
        .sources
        .body(cx.index)
        .and_then(|b| b.members().nth(source.member))
        .and_then(|m| match m {
            ast::Member::FieldDecl(f) => f.declarators().nth(source.declarator),
            _ => None,
        })
        .and_then(|d| d.initializer());
    let value = init.and_then(|init| {
        let mut attr = Attr::new(cx, finfo.flags.contains(Flags::STATIC));
        attr.constant_only = true;
        let e = attr.initializer(&init, &finfo.ty);
        e.constant
    });
    EVALUATING.with(|e| {
        let mut e = e.borrow_mut();
        if let Some(p) = e.iter().rposition(|k| *k == key) {
            e.remove(p);
        }
    });
    let _ = cell.set(value);
    cell.get().cloned().flatten()
}

fn method_owner_desc(cx: &ClassCx<'_>, name: &str, params: &[Type]) -> (&'static str, String) {
    if name == "<init>" {
        (
            "constructor",
            format!(
                "{}({})",
                cx.types.simple_name(cx.class),
                cx.types.display_list(params)
            ),
        )
    } else {
        (
            "method",
            format!("{}({})", name, cx.types.display_list(params)),
        )
    }
}

pub fn default_constructor(
    cx: &ClassCx<'_>,
    index: usize,
    pos: TextSize,
    decl: &SyntaxNode,
) -> (MethodUnit, Vec<Diagnostic>) {
    let minfo = &cx.info.methods[index];
    let mut attr = Attr::new(cx, false);
    attr.in_ctor = true;
    attr.ret = Some(Type::Void);
    let mut stmts = Vec::new();
    if let Some(sup) = cx.info.superclass_id() {
        let at = node_span(cx.file, pos, decl);
        attr.select_super = true;
        let call = attr.resolve_ctor_call(sup, Vec::new(), pos, at);
        attr.select_super = false;
        stmts.push(Stmt {
            kind: StmtKind::Expr(call),
            pos,
        });
    }
    let unit = MethodUnit {
        name: minfo.name,
        descriptor: minfo.descriptor,
        flags: minfo.flags,
        kind: MethodKind::Constructor {
            calls_this: false,
            generated: true,
        },
        ret: Type::Void,
        params: Vec::new(),
        locals: attr.locals,
        body: Some(Block { stmts, end: pos }),
        pos,
        throws: minfo.throws.to_vec(),
        signature: minfo
            .generic_signature
            .then(|| Symbol::intern(&cx.model.method_signature(minfo))),
    };
    (unit, attr.diags)
}

pub fn method(
    cx: &ClassCx<'_>,
    index: usize,
    member: &ast::Member,
) -> (MethodUnit, Vec<Diagnostic>) {
    let minfo = &cx.info.methods[index];
    let is_static = minfo.flags.contains(Flags::STATIC);
    let is_ctor = minfo.is_constructor();
    let mut attr = Attr::new(cx, is_static);
    attr.ret = Some(minfo.ret.clone());
    for v in minfo.type_params.iter() {
        if let Some(info) = cx.model.type_var_info(*v) {
            attr.scope.vars.push((info.name, *v, false));
        }
    }
    attr.suppress |= crate::lint::suppressions(
        match member {
            ast::Member::MethodDecl(m) => m.modifiers(),
            ast::Member::ConstructorDecl(c) => c.modifiers(),
            _ => None,
        }
        .as_ref(),
    );
    if minfo.flags.contains(Flags::DEPRECATED) {
        attr.suppress |= crate::lint::DEPRECATION;
    }
    attr.in_ctor = is_ctor;
    attr.owner_desc = method_owner_desc(cx, minfo.name.as_str(), &minfo.params);
    match member {
        ast::Member::MethodDecl(m) => {
            attr.validate_type_params(m.type_parameters());
            if let Some(t) = m.return_type() {
                attr.validate_node(&t, true);
            }
            if let Some(list) = m.parameters() {
                for p in list.params() {
                    if let Some(t) = p.ty() {
                        attr.validate_node(&t, true);
                    }
                }
            }
            attr.check_varargs_decl(minfo, m.parameters(), m.modifiers());
        }
        ast::Member::ConstructorDecl(c) => {
            attr.validate_type_params(c.type_parameters());
            if let Some(list) = c.parameters() {
                for p in list.params() {
                    if let Some(t) = p.ty() {
                        attr.validate_node(&t, true);
                    }
                }
            }
            attr.check_varargs_decl(minfo, c.parameters(), c.modifiers());
        }
        _ => {}
    }
    let (params_node, body_node, name_pos) = match member {
        ast::Member::MethodDecl(m) => (
            m.parameters(),
            m.body(),
            m.name().map(|t| t.text_range().start()),
        ),
        ast::Member::ConstructorDecl(c) => (
            c.parameters(),
            c.body(),
            c.name().map(|t| t.text_range().start()),
        ),
        _ => (None, None, None),
    };
    let pos = name_pos.unwrap_or_else(|| start(member.syntax()));
    let mut params = Vec::new();
    if let Some(list) = params_node {
        for (i, p) in list.params().enumerate() {
            let ty = minfo.params.get(i).cloned().unwrap_or(Type::Error);
            let Some(tok) = p.name() else {
                continue;
            };
            let name = Symbol::intern(&ast::token_name(&tok));
            let at = node_span(cx.file, tok.text_range().start(), p.syntax());
            let is_final = p
                .modifiers()
                .is_some_and(|m| m.has(merapi_syntax::SyntaxKind::FINAL_KW));
            params.push(attr.declare_local(
                name,
                ty,
                tok.text_range().start(),
                Some(at),
                LocalInfo {
                    is_final,
                    constant: None,
                    has_init: false,
                    kind: VarKind::Param,
                },
            ));
        }
    }
    let mut kind = MethodKind::Method;
    let body = body_node.map(|b| {
        if !is_ctor {
            return attr.block(&b);
        }
        let mut stmts_iter = b.statements().peekable();
        let mut prologue = Vec::new();
        let mut calls_this = false;
        let explicit = match stmts_iter.peek() {
            Some(ast::Stmt::ExprStmt(es)) => match es.expr() {
                Some(ast::Expr::MethodCall(mc)) if mc.is_constructor_invocation() => {
                    Some((mc, es.clone()))
                }
                _ => None,
            },
            _ => None,
        };
        attr.scopes.push(Vec::new());
        match explicit {
            Some((mc, es)) => {
                stmts_iter.next();
                let (call, is_this) = attr.ctor_invocation(&mc);
                calls_this = is_this;
                prologue.push(Stmt {
                    kind: StmtKind::Expr(call),
                    pos: start(es.syntax()),
                });
            }
            None => {
                if let Some(sup) = cx.info.superclass_id() {
                    let body_pos = start(b.syntax());
                    let at = node_span(cx.file, body_pos, member.syntax());
                    attr.select_super = true;
                    let call = attr.resolve_ctor_call(sup, Vec::new(), body_pos, at);
                    attr.select_super = false;
                    prologue.push(Stmt {
                        kind: StmtKind::Expr(call),
                        pos: body_pos,
                    });
                }
            }
        }
        kind = MethodKind::Constructor {
            calls_this,
            generated: false,
        };
        let rest: Vec<ast::Stmt> = stmts_iter.collect();
        for s in rest {
            attr.stmt_into(&s, &mut prologue);
        }
        attr.scopes.pop();
        let end = b
            .syntax()
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == merapi_syntax::SyntaxKind::R_BRACE)
            .last()
            .map(|t| t.text_range().start())
            .unwrap_or_else(|| b.syntax().text_range().end());
        Block {
            stmts: prologue,
            end,
        }
    });
    if is_ctor && body.is_none() {
        kind = MethodKind::Constructor {
            calls_this: false,
            generated: false,
        };
    }
    let unit = MethodUnit {
        name: minfo.name,
        descriptor: minfo.descriptor,
        flags: minfo.flags,
        kind,
        ret: minfo.ret.clone(),
        params,
        locals: attr.locals,
        body,
        pos,
        throws: minfo.throws.to_vec(),
        signature: minfo
            .generic_signature
            .then(|| Symbol::intern(&cx.model.method_signature(minfo))),
    };
    (unit, attr.diags)
}
