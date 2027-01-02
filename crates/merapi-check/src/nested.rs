use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, Type};
use merapi_span::{Span, Symbol, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::{Attr, ClassCx, LocalInfo, OuterLevel, OuterLocal, start};
use crate::enter::{
    ANON_BYPASS, ANON_FORCE, AnonClaim, AnonInfo, NestKind, Sources, set_anon_mode,
};
use crate::ir::*;
use crate::messages;
use crate::resolve::{FieldProblemKind, Resolved};
use crate::types::Types;

pub struct AnonCtor {
    pub descriptor: Symbol,
    pub params: Vec<Type>,
    pub throws: Box<[Type]>,
}

impl Sources {
    pub fn anon_ctor(&self, model: &merapi_model::Model, index: usize) -> Option<AnonCtor> {
        let class = &self.classes()[index];
        let anon = class.anon_info()?;
        let mut params: Vec<Type> = Vec::new();
        if let Some(o) = anon.super_outer.clone() {
            params.push(o);
        }
        params.extend(anon.ctor_params.iter().cloned());
        let mut d = String::from("(");
        if class.has_outer_this
            && let Some(o) = self.instance_outer(index)
        {
            d.push_str(&format!("L{};", model.class_name(self.classes()[o].id)));
        }
        for p in &params {
            d.push_str(&p.erasure(model).descriptor(model));
        }
        d.push_str(")V");
        Some(AnonCtor {
            descriptor: Symbol::intern(&d),
            params,
            throws: anon.ctor_throws.clone().into_boxed_slice(),
        })
    }

    pub fn inside_local(&self, index: usize) -> bool {
        let mut current = self.classes()[index].outer;
        while let Some(o) = current {
            let c = &self.classes()[o];
            if matches!(c.kind, NestKind::Local | NestKind::Anonymous) {
                return true;
            }
            current = c.outer;
        }
        false
    }

    pub fn outermost(&self, index: usize) -> usize {
        let mut current = index;
        while let Some(o) = self.classes()[current].outer {
            current = o;
        }
        current
    }

    pub fn class_pos(&self, index: usize) -> TextSize {
        if let Some(decl) = self.decl(index) {
            return crate::enter::decl_keyword_pos(&decl);
        }
        match self.class_node(index) {
            Some(node) => node
                .parent()
                .and_then(merapi_syntax::ast::EnumConstant::cast)
                .and_then(|c| c.name())
                .map(|t| t.text_range().start())
                .unwrap_or_else(|| start(&node)),
            None => TextSize::from(0),
        }
    }

    pub(crate) fn class_start(&self, index: usize) -> TextSize {
        match self.decl(index) {
            Some(decl) => start(decl.syntax()),
            None => self.class_pos(index),
        }
    }

    fn has_generic_outer(&self, model: &merapi_model::Model, index: usize) -> bool {
        let outer = |i: usize| {
            self.instance_outer(i)
                .filter(|_| self.classes()[i].has_outer_this)
        };
        std::iter::successors(outer(index), |&o| outer(o)).any(|o| {
            model
                .complete(self.classes()[o].id)
                .is_ok_and(|info| !info.type_params.is_empty())
        })
    }

    pub fn nest_info(&self, model: &merapi_model::Model, index: usize) -> Nest {
        let class = &self.classes()[index];
        let outer = class.outer.map(|o| self.classes()[o].id);
        let host = (class.kind != NestKind::Top).then(|| self.classes()[self.outermost(index)].id);
        let local_classes: Vec<ClassId> = self
            .local_children(index)
            .into_iter()
            .rev()
            .map(|i| self.classes()[i].id)
            .collect();
        let mut nest_members = Vec::new();
        if class.kind == NestKind::Top {
            self.list_nested(index, &mut nest_members);
            nest_members.retain(|c| *c != class.id);
        }
        Nest {
            outer,
            instance_outer: self.instance_outer(index).map(|o| self.classes()[o].id),
            generic_outer: self.has_generic_outer(model, index),
            has_outer_this: class.has_outer_this,
            has_enclosing_type: class.kind != NestKind::Top && !class.static_ctx,
            outer_this: None,
            outer_this_used: false,
            local: matches!(class.kind, NestKind::Local | NestKind::Anonymous)
                || self.inside_local(index),
            local_name: match class.kind {
                NestKind::Anonymous => Some(Symbol::intern("")),
                _ if class.kind == NestKind::Local || self.inside_local(index) => {
                    Some(class.simple_name)
                }
                _ => None,
            },
            host,
            members: class
                .members
                .iter()
                .map(|&m| self.classes()[m].id)
                .collect(),
            nest_members,
            local_classes,
            enclosing_method: self
                .enclosing_method(model, index)
                .filter(|_| class.kind == NestKind::Anonymous || !self.owned_by_variable(index))
                .map(|e| (e.class, e.method)),
            captured: Vec::new(),
            permitted: self.permitted(model, index),
            lambda_proxies: Vec::new(),
            anon_init_thrown: Vec::new(),
            early_reads: Vec::new(),
            anon_ctor: class.kind == NestKind::Anonymous
                && class
                    .anon_info()
                    .is_some_and(|a| a.interfaces.is_empty() || a.diamond),
        }
    }

    fn owned_by_variable(&self, index: usize) -> bool {
        use merapi_syntax::SyntaxKind::*;
        let node = self.class_node(index);
        let mut owners = node.iter().flat_map(|n| n.ancestors().skip(1));
        let owner = owners.find(|n| {
            let code = matches!(
                n.kind(),
                LAMBDA_EXPR
                    | METHOD_DECL
                    | CONSTRUCTOR_DECL
                    | COMPACT_CONSTRUCTOR_DECL
                    | INITIALIZER
            );
            code || matches!(n.kind(), FIELD_DECL | ENUM_CONSTANT)
                || crate::enter::is_class_level(n)
        });
        owner.is_some_and(|n| matches!(n.kind(), FIELD_DECL | ENUM_CONSTANT))
    }

    fn local_children(&self, index: usize) -> Vec<usize> {
        if self.classes().is_empty() {
            return Vec::new();
        }
        let all = self.local_children.get_or_init(|| {
            let classes = self.classes();
            let mut out: Vec<Vec<usize>> = vec![Vec::new(); classes.len()];
            for (i, c) in classes.iter().enumerate() {
                if matches!(c.kind, NestKind::Local | NestKind::Anonymous)
                    && c.supported
                    && let Some(outer) = c.outer
                {
                    out[outer].push(i);
                }
            }
            for children in &mut out {
                children.sort_by_key(|&i| classes[i].lowered);
            }
            out
        });
        let mut children = all.get(index).cloned().unwrap_or_default();
        if children.len() > 1
            && !self.options.ecj.active
            && self.options.javac < crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE
        {
            let outer = self.classes()[index].node.range;
            children.sort_by_cached_key(|&i| {
                self.class_node(i)?
                    .ancestors()
                    .skip(1)
                    .take_while(|a| a.text_range() != outer)
                    .find(|a| a.kind() == LAMBDA_EXPR)
                    .map(|a| {
                        (
                            std::cmp::Reverse(a.text_range().end()),
                            a.text_range().start(),
                        )
                    })
            });
        }
        children
    }

    fn list_nested(&self, index: usize, out: &mut Vec<ClassId>) {
        let class = &self.classes()[index];
        if !class.supported {
            return;
        }
        if !out.contains(&class.id) {
            out.push(class.id);
        }
        for &m in class.members.iter().rev() {
            self.list_nested(m, out);
        }
        for l in self.local_children(index).into_iter().rev() {
            self.list_nested(l, out);
        }
    }
}

pub fn nest_info(cx: &ClassCx<'_>) -> Nest {
    cx.sources.nest_info(cx.model, cx.index)
}

pub fn recompute_instances(sources: &Sources, inner: usize, outers: &mut [OuterLevel<'_>]) {
    let mut chain = Vec::new();
    let mut current = inner;
    while sources.classes()[current].has_outer_this {
        let Some(o) = sources.instance_outer(current) else {
            break;
        };
        chain.push(o);
        current = o;
    }
    let mut blocked = Vec::new();
    let mut lexical = Some(inner);
    while let Some(c) = lexical {
        let class = &sources.classes()[c];
        if class.early
            && let Some(o) = class.outer
        {
            blocked.push(o);
        }
        lexical = class.outer;
    }
    for level in outers.iter_mut() {
        level.instance = chain.contains(&level.index);
        level.early = !level.instance && blocked.contains(&level.index);
    }
}

pub fn anon_constructor(
    cx: &ClassCx<'_>,
    index: usize,
    pos: TextSize,
) -> (MethodUnit, Vec<Diagnostic>) {
    let minfo = &cx.info.methods[index];
    let current = cx.sources.anon_ctor(cx.model, cx.index);
    let ctor_params: Vec<Type> = current
        .as_ref()
        .map(|c| c.params.clone())
        .unwrap_or_else(|| minfo.params.to_vec());
    let ctor_desc = current
        .as_ref()
        .map(|c| c.descriptor)
        .unwrap_or(minfo.descriptor);
    let ctor_throws: Box<[Type]> = current
        .as_ref()
        .map(|c| c.throws.clone())
        .unwrap_or_else(|| minfo.throws.clone());
    let anon = cx.sources.classes()[cx.index].anon_info();
    let enum_anon = minfo.flags.contains(Flags::PRIVATE);
    let super_params: Vec<(Symbol, bool)> = anon
        .as_ref()
        .and_then(|a| a.super_ctor)
        .and_then(|ctor| {
            let info = cx.model.complete(ctor.owner).ok()?;
            let m = info
                .methods
                .iter()
                .find(|m| m.name == ctor.name && m.descriptor == ctor.descriptor)?;
            if matches!(
                cx.model.source(ctor.owner),
                merapi_model::ClassSource::Source(_)
            ) {
                Some(
                    m.parameters
                        .iter()
                        .enumerate()
                        .map(|(j, p)| {
                            (
                                p.name.unwrap_or_else(|| Symbol::intern(&format!("arg{j}"))),
                                p.flags.contains(Flags::FINAL),
                            )
                        })
                        .collect(),
                )
            } else if cx.sources.options.save_parameter_names {
                Some(cx.model.class_file_parameter_names(ctor.owner, m))
            } else {
                Some(
                    (0..m.params.len())
                        .map(|j| (Symbol::intern(&format!("arg{j}")), false))
                        .collect(),
                )
            }
        })
        .unwrap_or_default();
    let skip = if enum_anon {
        2
    } else {
        usize::from(anon.as_ref().is_some_and(|a| a.super_outer.is_some()))
    };
    let mut attr = Attr::new(cx, false);
    attr.in_ctor = true;
    attr.ret = Some(Type::Void);
    let mut params = Vec::new();
    for (i, ty) in ctor_params.iter().enumerate() {
        let copied = i.checked_sub(skip).and_then(|j| super_params.get(j));
        let name = match (copied, enum_anon, i) {
            (Some((name, _)), _, _) => *name,
            (None, true, 0) => Symbol::intern("$enum$name"),
            (None, true, 1) => Symbol::intern("$enum$ordinal"),
            _ => Symbol::intern(&format!("x{i}")),
        };
        let is_final = copied.is_some_and(|p| p.1);
        let id = attr.declare_local(
            name,
            ty.clone(),
            pos,
            None,
            LocalInfo {
                is_final,
                constant: None,
                has_init: true,
                kind: VarKind::Param,
            },
        );
        if enum_anon
            && i < 2
            && let Some(l) = attr.locals.get_mut(id.index())
        {
            l.synthetic = true;
        }
        params.push(id);
    }
    let mut stmts = Vec::new();
    if let (Some(anon), Some(sup)) = (&anon, cx.info.superclass_id())
        && let Some(ctor) = anon.super_ctor
    {
        let skip = usize::from(anon.super_outer.is_some());
        let mut args: Vec<Expr> = params
            .iter()
            .skip(skip)
            .map(|&p| attr.local_expr(p, pos))
            .collect();
        let mut param_types: Vec<Type> = ctor_params.iter().skip(skip).cloned().collect();
        if anon.super_has_outer {
            let outer = if skip == 1 {
                Some(Expr::new(
                    ExprKind::NullCheck(Box::new(attr.local_expr(params[0], pos))),
                    ctor_params[0].clone(),
                    pos,
                ))
            } else {
                attr.outer_instance_of(sup, true, None, pos)
            };
            if let Some(o) = outer {
                param_types.insert(0, o.ty.clone());
                args.insert(0, o);
            }
        }
        stmts.push(Stmt {
            kind: StmtKind::Expr(Expr::new(
                ExprKind::Invoke {
                    kind: InvokeKind::Special,
                    receiver: Some(Box::new(Expr::new(
                        ExprKind::This,
                        cx.this_type.clone(),
                        pos,
                    ))),
                    method: ctor,
                    args,
                    thrown: ctor_throws.clone(),
                    param_types: param_types.into_boxed_slice(),
                },
                Type::Void,
                pos,
            )),
            pos,
        });
    }
    let param_flags = if enum_anon {
        let mut f = vec![Flags::SYNTHETIC.0 as u16, Flags::SYNTHETIC.0 as u16];
        f.extend(params.iter().skip(2).map(|p| {
            if attr.locals[p.index()].is_final {
                Flags::FINAL.0 as u16
            } else {
                0
            }
        }));
        f
    } else {
        Vec::new()
    };
    let varargs = cx.sources.classes()[cx.index]
        .anon_info()
        .is_some_and(|a| a.varargs);
    let flags = if varargs {
        Flags(minfo.flags.0 | Flags::VARARGS.0)
    } else {
        Flags(minfo.flags.0 & !Flags::VARARGS.0)
    };
    let unit = MethodUnit {
        name: minfo.name,
        descriptor: ctor_desc,
        flags,
        kind: MethodKind::Constructor {
            calls_this: false,
            generated: true,
            implicit: false,
        },
        ret: Type::Void,
        params,
        locals: attr.locals,
        body: Some(Block { stmts, end: pos }),
        pos,
        header_end: pos,
        body_pos: pos,
        throws: ctor_throws.to_vec(),
        signature: None,
        frame: attr.frame,
        param_flags,
        param_names: Vec::new(),
        param_annos: Vec::new(),
    };
    (unit, attr.diags)
}

fn in_explicit_lambda_argument(node: &SyntaxNode, source: u32) -> bool {
    node.ancestors().skip(1).any(|anc| {
        let Some(lambda) = ast::LambdaExpr::cast(anc.clone()) else {
            return false;
        };
        if crate::lambda::is_implicit(&lambda, source) {
            return false;
        }
        let mut arg = anc;
        while let Some(parent) = arg.parent() {
            match parent.kind() {
                PAREN_EXPR => arg = parent,
                ARG_LIST => return true,
                _ => return false,
            }
        }
        false
    })
}

fn anon_init_thrown(
    units: &mut [ClassUnit],
    index: usize,
    types: &Types<'_>,
    super_thrown: &[Type],
) {
    let (sites, thrown) = crate::exc::anon_init_thrown(&units[index], units, types, super_thrown);
    let unit = &mut units[index];
    for m in &mut unit.methods {
        if matches!(
            m.kind,
            MethodKind::Constructor {
                generated: true,
                ..
            }
        ) {
            m.throws.clone_from(&thrown);
        }
    }
    unit.nest.anon_init_thrown = sites;
}

pub fn walk_expr(e: &Expr, write: bool, f: &mut dyn FnMut(&Expr, bool)) {
    f(e, write);
    match &e.kind {
        ExprKind::Const
        | ExprKind::Null
        | ExprKind::Local(_)
        | ExprKind::This
        | ExprKind::StaticField { .. }
        | ExprKind::ClassLit(_)
        | ExprKind::AssertionsDisabled
        | ExprKind::OuterThis { .. }
        | ExprKind::Captured { .. }
        | ExprKind::Error => {}
        ExprKind::Field { receiver: a, .. }
        | ExprKind::ArrayLength(a)
        | ExprKind::Unary { operand: a, .. }
        | ExprKind::Not(a)
        | ExprKind::CheckCast(a)
        | ExprKind::Convert { expr: a, .. }
        | ExprKind::Box { expr: a, .. }
        | ExprKind::Unbox { expr: a, .. }
        | ExprKind::InstanceOf { expr: a, .. }
        | ExprKind::PatternTest { expr: a, .. }
        | ExprKind::NullCheck(a)
        | ExprKind::SelectorCheck(a)
        | ExprKind::Guarded(a) => walk_expr(a, false, f),
        ExprKind::Switch(sw) => {
            walk_expr(&sw.selector, false, f);
            for c in &sw.cases {
                for e in &c.label_exprs {
                    walk_expr(e, false, f);
                }
                if let Some(g) = &c.guard {
                    walk_expr(g, false, f);
                }
                walk_stmts(&c.stmts, f);
            }
        }
        ExprKind::Let { stmts, expr } => {
            walk_stmts(stmts, f);
            walk_expr(expr, false, f);
        }
        ExprKind::ArrayElement { array: a, index: b }
        | ExprKind::Binary { lhs: a, rhs: b, .. }
        | ExprKind::RefCompare { lhs: a, rhs: b, .. }
        | ExprKind::CondAnd(a, b)
        | ExprKind::CondOr(a, b)
        | ExprKind::Seq { first: a, then: b } => {
            walk_expr(a, false, f);
            walk_expr(b, false, f);
        }
        ExprKind::Invoke { receiver, args, .. } => {
            if let Some(r) = receiver {
                walk_expr(r, false, f);
            }
            for a in args {
                walk_expr(a, false, f);
            }
        }
        ExprKind::New { args, .. } => {
            for a in args {
                walk_expr(a, false, f);
            }
        }
        ExprKind::NewArray { dims: list }
        | ExprKind::ArrayLiteral { elements: list }
        | ExprKind::StringConcat(list) => {
            for a in list {
                walk_expr(a, false, f);
            }
        }
        ExprKind::Bootstrap(call) => {
            for a in &call.args {
                walk_expr(a, false, f);
            }
        }
        ExprKind::Conditional {
            cond,
            then,
            otherwise,
            ..
        } => {
            walk_expr(cond, false, f);
            walk_expr(then, false, f);
            walk_expr(otherwise, false, f);
        }
        ExprKind::Assign { target, value } | ExprKind::CompoundAssign { target, value, .. } => {
            walk_expr(target, true, f);
            walk_expr(value, false, f);
        }
        ExprKind::IncDec { target, .. } => walk_expr(target, true, f),
        ExprKind::Lambda(l) => walk_stmts(&l.body.stmts, f),
        ExprKind::MethodRef(m) => {
            if let Some(r) = &m.receiver {
                walk_expr(r, false, f);
            }
        }
        ExprKind::Indy(i) => {
            for a in &i.args {
                walk_expr(a, false, f);
            }
        }
    }
}

pub fn walk_stmts(stmts: &[Stmt], f: &mut dyn FnMut(&Expr, bool)) {
    for s in stmts {
        walk_stmt(s, f);
    }
}

pub fn walk_stmt(s: &Stmt, f: &mut dyn FnMut(&Expr, bool)) {
    match &s.kind {
        StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield { value: e, .. } => {
            walk_expr(e, false, f)
        }
        StmtKind::Local { init, .. } => {
            if let Some(e) = init {
                walk_expr(e, false, f);
            }
        }
        StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => walk_stmts(&b.stmts, f),
        StmtKind::If {
            cond,
            then,
            otherwise,
        } => {
            walk_expr(cond, false, f);
            walk_stmt(then, f);
            if let Some(o) = otherwise {
                walk_stmt(o, f);
            }
        }
        StmtKind::While { cond, body, .. } | StmtKind::DoWhile { cond, body, .. } => {
            walk_expr(cond, false, f);
            walk_stmt(body, f);
        }
        StmtKind::For {
            init,
            cond,
            update,
            body,
            ..
        } => {
            walk_stmts(init, f);
            if let Some(c) = cond {
                walk_expr(c, false, f);
            }
            walk_stmt(body, f);
            walk_stmts(update, f);
        }
        StmtKind::ForEachArray { array, body, .. } => {
            walk_expr(array, false, f);
            walk_stmt(body, f);
        }
        StmtKind::Labeled { body, .. } => walk_stmt(body, f),
        StmtKind::Return(e) => {
            if let Some(e) = e {
                walk_expr(e, false, f);
            }
        }
        StmtKind::Try(t) => {
            for r in &t.resources {
                walk_expr(&r.init, false, f);
            }
            walk_stmts(&t.body.stmts, f);
            for c in &t.catches {
                walk_stmts(&c.body.stmts, f);
            }
            if let Some(fin) = &t.finalizer {
                walk_stmts(&fin.stmts, f);
            }
        }
        StmtKind::Switch(sw) => {
            walk_expr(&sw.selector, false, f);
            for c in &sw.cases {
                for e in &c.label_exprs {
                    walk_expr(e, false, f);
                }
                if let Some(g) = &c.guard {
                    walk_expr(g, false, f);
                }
                walk_stmts(&c.stmts, f);
            }
        }
        StmtKind::Synchronized { lock, body, .. } => {
            walk_expr(lock, false, f);
            walk_stmts(&body.stmts, f);
        }
        StmtKind::Assert { cond, detail, .. } => {
            walk_expr(cond, false, f);
            if let Some(d) = detail {
                walk_expr(d, false, f);
            }
        }
        StmtKind::LocalClass { .. }
        | StmtKind::Break(_)
        | StmtKind::Continue(_)
        | StmtKind::Empty => {}
    }
}

pub fn walk_unit(unit: &ClassUnit, f: &mut dyn FnMut(&Expr, bool)) {
    for init in &unit.initializers {
        match init {
            Initializer::Field { value, .. } => walk_expr(value, false, f),
            Initializer::Block { body, .. } => walk_stmts(&body.stmts, f),
        }
    }
    for m in &unit.methods {
        if let Some(b) = &m.body {
            walk_stmts(&b.stmts, f);
        }
    }
}

pub fn capture_refs(units: &[ClassUnit], frame: u32) -> Vec<CaptureRef> {
    let mut refs: Vec<CaptureRef> = Vec::new();
    for u in units {
        let mut lambdas: Vec<(TextSize, TextSize)> = Vec::new();
        walk_unit(u, &mut |e, _| {
            if let ExprKind::Lambda(l) = &e.kind {
                lambdas.push((e.pos, l.body.end.max(e.pos)));
            }
        });
        walk_unit(u, &mut |e, write| {
            if let ExprKind::Captured {
                frame: f, local, ..
            } = &e.kind
                && *f == frame
                && e.constant.is_none()
            {
                refs.push(CaptureRef {
                    local: *local,
                    pos: e.pos,
                    write,
                    lambda: lambdas.iter().any(|(a, b)| *a <= e.pos && e.pos <= *b),
                });
            }
        });
    }
    refs.sort_by_key(|r| r.pos);
    refs
}

impl<'a> Attr<'a, '_> {
    pub fn visible_locals(&self) -> Vec<OuterLocal> {
        let mut out = Vec::new();
        for scope in &self.scopes {
            for &id in scope {
                let var = &self.locals[id.index()];
                let info = &self.info[id.index()];
                out.push(OuterLocal {
                    name: var.name,
                    pos: var.pos,
                    frame: self.frame,
                    local: id,
                    ty: var.ty.clone(),
                    constant: info.constant.clone(),
                    is_final: info.is_final,
                    resource: info.kind == crate::ir::VarKind::Resource,
                });
            }
        }
        out
    }

    fn nested_outers(&self, inner: usize) -> Vec<OuterLevel<'a>> {
        let mut level = self.cx.level(self.visible_locals());
        level.suppress |= self.suppress;
        level.static_code = self.is_static;
        level.block_locals = self.scopes.last().map_or(0, Vec::len);
        let mut outers = vec![level];
        outers.extend(self.cx.outers.iter().cloned());
        recompute_instances(self.cx.sources, inner, &mut outers);
        outers
    }

    pub fn attribute_nested_class(&mut self, index: usize) -> Vec<CaptureRef> {
        self.attribute_nested(index, None)
    }

    fn attribute_nested(&mut self, index: usize, anon_super: Option<&[Type]>) -> Vec<CaptureRef> {
        let outers = self.nested_outers(index);
        let cx = self.cx;
        let found = crate::find::mark();
        let attributed =
            crate::attr::attribute_with(cx.model, cx.types.mt, cx.sources, index, outers);
        if self.speculative || self.constant_only {
            crate::find::truncate(found);
        }
        let Some(mut a) = attributed else {
            return Vec::new();
        };
        if !self.constant_only {
            self.diags.extend(a.diagnostics);
        }
        if let Some(super_thrown) = anon_super {
            let id = cx.sources.classes()[index].id;
            if let Some(unit) = a.units.iter().position(|u| u.class == id) {
                anon_init_thrown(&mut a.units, unit, &cx.types, super_thrown);
            }
        }
        let refs = capture_refs(&a.units, self.frame);
        let mut nested = cx.nested.borrow_mut();
        if nested
            .iter()
            .any(|u| a.units.iter().any(|n| n.class == u.class))
        {
            crate::find::dedupe(found);
        }
        nested.retain(|u| !a.units.iter().any(|n| n.class == u.class));
        nested.extend(a.units);
        refs
    }

    pub(crate) fn captures_unused_this(&self, lambda: &SyntaxNode) -> bool {
        let options = &self.cx.sources.options;
        if self.is_static
            || self.in_prologue
            || options.ecj.active
            || options.javac >= crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE
        {
            return false;
        }
        lambda.descendants().any(|n| match n.kind() {
            NEW_EXPR => self.creates_enclosing_local(&n, lambda),
            ANNOTATION => self.annotation_reads_field(&n, lambda),
            _ => false,
        })
    }

    fn creates_enclosing_local(&self, node: &SyntaxNode, lambda: &SyntaxNode) -> bool {
        let Some(name) = ast::NewExpr::cast(node.clone())
            .and_then(|n| n.ty())
            .and_then(|t| t.name())
        else {
            return false;
        };
        let name = ast::token_name(&name);
        let sources = self.cx.sources;
        let mut in_lambda = false;
        let mut inside = true;
        for anc in node.ancestors().skip(1) {
            inside &= anc.text_range() != lambda.text_range();
            match anc.kind() {
                LAMBDA_EXPR => in_lambda = inside,
                METHOD_DECL | FIELD_DECL | INITIALIZER if in_lambda => {
                    if ast::has_modifier(&anc, STATIC_KW) {
                        return false;
                    }
                    in_lambda = false;
                }
                _ => {}
            }
            let Some(index) = sources.class_at(self.cx.scope.file_index, &anc) else {
                continue;
            };
            let class = &sources.classes()[index];
            if class.simple_name.as_str() != &*name {
                continue;
            }
            return (class.kind == NestKind::Local || sources.inside_local(index))
                && !(class.has_outer_this
                    && class.outer.is_some_and(|o| {
                        lambda
                            .text_range()
                            .contains_range(sources.classes()[o].node.range)
                    }));
        }
        false
    }

    fn annotation_reads_field(&self, node: &SyntaxNode, lambda: &SyntaxNode) -> bool {
        let in_class = node
            .ancestors()
            .take_while(|a| a.text_range() != lambda.text_range())
            .any(|a| a.kind() == CLASS_BODY);
        if in_class {
            return false;
        }
        let model = self.cx.model;
        let on_static = node
            .ancestors()
            .skip(1)
            .find(|a| a.kind() != MODIFIERS)
            .is_some_and(|a| {
                matches!(
                    a.kind(),
                    RECORD_DECL | ENUM_DECL | INTERFACE_DECL | ANNOTATION_TYPE_DECL
                )
            });
        let declared = |name: &str| {
            node.ancestors()
                .take_while(|a| a.text_range() != lambda.text_range())
                .flat_map(|a| std::iter::successors(a.prev_sibling(), |p| p.prev_sibling()))
                .filter(|s| s.kind() == LOCAL_VAR_DECL)
                .flat_map(|s| s.children())
                .filter_map(ast::VariableDeclarator::cast)
                .filter_map(|d| d.name())
                .any(|t| *ast::token_name(&t) == *name)
        };
        let classes = std::iter::once(self.cx.class).chain(self.cx.outers.iter().map(|o| o.class));
        node.descendants()
            .filter_map(ast::NameExpr::cast)
            .filter_map(|n| n.name())
            .any(|t| {
                let name = ast::token_name(&t);
                (on_static || self.lookup_local(Symbol::intern(&name)).is_none())
                    && !declared(&name)
                    && classes
                        .clone()
                        .find_map(|c| match self.lookup_field(c, &name, c) {
                            merapi_model::FieldLookup::Found(f) => Some(f),
                            _ => None,
                        })
                        .and_then(|f| model.field(f))
                        .is_some_and(|f| !f.flags.contains(Flags::STATIC))
            })
    }

    pub fn local_class_stmt(&mut self, node: &SyntaxNode) -> StmtKind {
        let Some(index) = self.cx.sources.class_at(self.cx.scope.file_index, node) else {
            return StmtKind::Empty;
        };
        if !self.cx.sources.classes()[index].supported {
            return StmtKind::Empty;
        }
        self.check_unique_local_class(node);
        self.check_local_class_modifiers(node);
        let refs = self.attribute_nested(index, None);
        StmtKind::LocalClass {
            class: self.cx.sources.classes()[index].id,
            refs,
            outer_this: self.cx.sources.classes()[index].has_outer_this
                && !self.cx.sources.classes()[index].early
                || !self.is_static
                    && !self.in_prologue
                    && self.cx.sources.is_enum(index)
                    && self
                        .cx
                        .sources
                        .enum_constants(index)
                        .iter()
                        .any(|c| !c.syntax().children().any(|n| n.kind() == CLASS_BODY)),
        }
    }

    fn check_unique_local_class(&mut self, node: &SyntaxNode) {
        let name_of = |n: &SyntaxNode| {
            ast::TypeDecl::cast(n.clone())
                .and_then(|d| crate::enter::decl_name(&d))
                .map(|t| ast::token_name(&t).to_string())
        };
        let Some(name) = name_of(node) else {
            return;
        };
        let begin = node.text_range().start();
        let mut previous = None;
        let mut current = node.clone();
        while let Some(parent) = current.parent() {
            if matches!(parent.kind(), CLASS_BODY | ENUM_BODY | COMPILATION_UNIT) {
                break;
            }
            previous = parent
                .children()
                .find(|c| {
                    c.text_range().end() <= begin
                        && crate::enter::class_decl_kind(c.kind())
                        && name_of(c).as_deref() == Some(name.as_str())
                })
                .map(|c| c.kind());
            if previous.is_some() {
                break;
            }
            current = parent;
        }
        let Some(previous) = previous else {
            return;
        };
        if self.syms().ecj
            && current
                .parent()
                .and_then(|body| crate::enter::method_declaring_var(&body, &name))
                .is_some()
        {
            return;
        }
        let pos = ast::TypeDecl::cast(node.clone())
            .map(|d| crate::enter::decl_keyword_pos(&d))
            .unwrap_or(begin);
        let at = match ast::TypeDecl::cast(node.clone())
            .and_then(|d| crate::enter::decl_name(&d))
            .filter(|_| self.cx.sources.options.ecj.active)
        {
            Some(t) => Span::new(self.cx.file, t.text_range()),
            None => self.span_at(pos, node),
        };
        let (kind, owner) = self.owner_desc();
        self.error(
            messages::DUPLICATE_NESTED_TYPE,
            at,
            &[
                crate::enter::type_kind_name(previous).to_string(),
                name,
                kind.to_string(),
                owner,
            ],
        );
    }

    pub fn this_unavailable(&mut self, early: bool, at: Span) {
        if early {
            self.error(
                messages::CANT_REF_BEFORE_CTOR_CALLED,
                at,
                &["this".to_string()],
            );
        } else {
            self.error(messages::NON_STATIC_THIS, at, &["this".to_string()]);
        }
    }

    pub fn outer_level_early(&self, class: ClassId) -> bool {
        !self.is_static
            && self
                .cx
                .outers
                .iter()
                .find(|l| l.class == class)
                .is_some_and(|l| l.early)
    }

    pub fn outer_level_this(&self, class: ClassId) -> Option<(Type, bool)> {
        self.cx
            .outers
            .iter()
            .find(|l| l.class == class)
            .map(|l| (l.this_type.clone(), l.instance && !self.is_static))
    }

    pub fn outer_instance_of(
        &mut self,
        class: ClassId,
        ctor_call: bool,
        at: Option<Span>,
        pos: TextSize,
    ) -> Option<Expr> {
        let mark = self.diags.len();
        let outer = self.outer_instance_of_class(class, ctor_call, at, pos);
        if outer.is_none() {
            self.encl_class_required_names(mark, class);
        }
        outer
    }

    pub(crate) fn local_class_from_static(
        &mut self,
        class: ClassId,
        node: &SyntaxNode,
        pos: TextSize,
    ) -> bool {
        let sources = self.cx.sources;
        let ecj = self.syms().ecj;
        if !ecj && sources.options.javac < 25 {
            return false;
        }
        let Some(i) = sources.class_index(class) else {
            return false;
        };
        if sources.classes()[i].kind != NestKind::Local {
            return false;
        }
        let Some(declared) = sources.class_node(i).filter(|n| n.kind() == CLASS_DECL) else {
            return false;
        };
        let mut from_static = false;
        for anc in node.ancestors().skip(1) {
            match anc.kind() {
                METHOD_DECL
                | CONSTRUCTOR_DECL
                | COMPACT_CONSTRUCTOR_DECL
                | INITIALIZER
                | FIELD_DECL => {
                    if anc.text_range().contains_range(declared.text_range()) {
                        break;
                    }
                    from_static |= match anc.kind() {
                        INITIALIZER => ast::Initializer::cast(anc).is_some_and(|i| i.is_static()),
                        _ => ast::has_modifier(&anc, merapi_syntax::SyntaxKind::STATIC_KW),
                    };
                }
                CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL
                    if !ecj && sources.options.javac >= 27 =>
                {
                    from_static |= crate::enter::declared_static(&anc);
                }
                _ => {}
            }
        }
        if from_static {
            let shown = match ecj {
                true => self.ecj_short_type(&Type::class(class)),
                false => self.types().class_symbol(class),
            };
            let at = self.span_at(pos, node);
            self.error(messages::LOCAL_CANT_BE_INST_STATIC, at, &[shown]);
        }
        from_static
    }

    fn encl_class_required_names(&mut self, mark: usize, member: ClassId) {
        if self.syms().ecj {
            return;
        }
        let shown = self.types().class_display(member);
        for d in &mut self.diags[mark..] {
            if d.key == messages::ENCL_CLASS_REQUIRED {
                d.args = vec![shown.clone()];
            }
        }
    }

    fn outer_instance_of_class(
        &mut self,
        class: ClassId,
        ctor_call: bool,
        at: Option<Span>,
        pos: TextSize,
    ) -> Option<Expr> {
        let sources = self.cx.sources;
        if let Some(i) = sources.class_index(class)
            && sources.classes()[i].early
        {
            return self.early_outer_instance(i, at, pos);
        }
        let o = sources.instance_outer_class(self.model(), class)?;
        let local = sources.class_index(class).is_some_and(|i| {
            matches!(
                sources.classes()[i].kind,
                NestKind::Local | NestKind::Anonymous
            )
        });
        if local
            && self.syms().ecj
            && let Some(e) = self.implicit_this_from(o, ctor_call || self.in_prologue, None, pos)
        {
            return Some(e);
        }
        if local
            && self.cx.sources.options.javac >= 27
            && let Some(span) = at
        {
            if let Some(e) = self.exact_this(o, None, pos) {
                return Some(e);
            }
            let early = if o == self.cx.class {
                !self.is_static && self.in_prologue
            } else {
                self.outer_level_early(o)
            };
            if !early {
                let shown = self.types().class_symbol(class);
                self.error(messages::LOCAL_CANT_BE_INST_STATIC, span, &[shown]);
                return None;
            }
        }
        if local || (ctor_call && class == self.cx.class) {
            return self.exact_this(o, at, pos);
        }
        self.implicit_this_from(o, ctor_call, at, pos)
    }

    fn exact_this(&mut self, target: ClassId, at: Option<Span>, pos: TextSize) -> Option<Expr> {
        if self.cx.class == target && !self.is_static {
            return Some(Expr::new(ExprKind::This, self.cx.this_type.clone(), pos));
        }
        let level = self.cx.outers.iter().find(|l| l.class == target);
        if let Some(l) = level
            && l.instance
            && !self.is_static
        {
            return Some(Expr::new(
                ExprKind::OuterThis { class: l.class },
                l.this_type.clone(),
                pos,
            ));
        }
        self.implicit_this(target, at, pos)
    }

    pub fn early_outer_instance(
        &mut self,
        index: usize,
        at: Option<Span>,
        pos: TextSize,
    ) -> Option<Expr> {
        let sources = self.cx.sources;
        let target = sources
            .instance_outer(index)
            .map(|o| sources.classes()[o].id)?;
        if sources.classes()[index]
            .outer
            .map(|o| sources.classes()[o].id)
            == Some(self.cx.class)
        {
            if !self.syms().ecj
                && sources.options.javac < LOCAL_CLASSES_IN_PROLOGUE_SINCE
                && sources.classes()[index].kind == NestKind::Local
                && let Some(at) = at
            {
                self.this_unavailable(true, at);
                return None;
            }
            let level = self.cx.outers.iter().find(|l| l.class == target);
            return match level {
                Some(l) if l.instance && !self.is_static => Some(Expr::new(
                    ExprKind::OuterThis { class: l.class },
                    l.this_type.clone(),
                    pos,
                )),
                Some(l) => {
                    let early = l.early && !self.is_static;
                    if let Some(at) = at {
                        self.this_unavailable(early, at);
                    }
                    None
                }
                None => {
                    if let Some(at) = at {
                        let shown = self.types().class_display(target);
                        self.error(messages::ENCL_CLASS_REQUIRED, at, &[shown]);
                    }
                    None
                }
            };
        }
        self.implicit_this(target, at, pos)
    }

    fn anon_super_outer_missing(
        &mut self,
        n: &ast::NewExpr,
        sup: ClassId,
        at: Span,
        pos: TextSize,
    ) -> bool {
        let mark = self.diags.len();
        let missing = self.anon_super_outer_missing_in(sup, at, pos);
        if missing {
            self.encl_class_required_names(mark, sup);
            let head = crate::unused::trimmed_range(n.syntax());
            let end = n.args().map_or(head.end(), |a| {
                crate::unused::trimmed_range(a.syntax()).end()
            });
            let key = crate::ecj_messages::MISSING_ENCLOSING_INSTANCE;
            let range = merapi_span::TextRange::new(head.start(), end);
            return !self.defer_missing_instance(mark, sup, range, key);
        }
        false
    }

    fn anon_super_outer_missing_in(&mut self, sup: ClassId, at: Span, pos: TextSize) -> bool {
        let sources = self.cx.sources;
        let local = sources
            .class_index(sup)
            .is_some_and(|i| sources.classes()[i].kind == NestKind::Local);
        if local && sources.options.javac >= 27 {
            return self.outer_instance_of(sup, false, Some(at), pos).is_none();
        }
        let Some(o) = sources.instance_outer_class(self.model(), sup) else {
            return false;
        };
        if local {
            return self.exact_this(o, Some(at), pos).is_none();
        }
        let sup_subtype = self.types().is_subclass(sup, o);
        if self.syms().ecj
            && self.in_prologue
            && !self.is_static
            && !sup_subtype
            && self.implicit_this_from(o, true, None, pos).is_some()
        {
            return false;
        }
        self.implicit_this(o, Some(at), pos).is_none()
    }

    pub fn implicit_this(
        &mut self,
        target: ClassId,
        at: Option<Span>,
        pos: TextSize,
    ) -> Option<Expr> {
        self.implicit_this_from(target, false, at, pos)
    }

    fn implicit_this_from(
        &mut self,
        target: ClassId,
        skip_this: bool,
        at: Option<Span>,
        pos: TextSize,
    ) -> Option<Expr> {
        let types = self.types();
        if !skip_this && types.is_subclass(self.cx.class, target) {
            if self.is_static {
                if let Some(at) = at {
                    self.error(messages::NON_STATIC_THIS, at, &["this".to_string()]);
                }
                return None;
            }
            if self.in_prologue {
                if let Some(at) = at {
                    if self.syms().ecj {
                        let shown = self.types().class_display(target);
                        self.error(
                            crate::ecj_messages::ENCLOSING_INSTANCE_IN_CTOR_CALL,
                            at,
                            &[shown],
                        );
                    } else {
                        self.this_unavailable(true, at);
                    }
                }
                return None;
            }
            return Some(Expr::new(ExprKind::This, self.cx.this_type.clone(), pos));
        }
        let mut blocked = None;
        for level in &self.cx.outers {
            if types.is_subclass(level.class, target) {
                if level.instance && !self.is_static {
                    return Some(Expr::new(
                        ExprKind::OuterThis { class: level.class },
                        level.this_type.clone(),
                        pos,
                    ));
                }
                blocked = blocked.or(Some(level.early && !self.is_static));
                if !(level.early && self.syms().ecj) {
                    break;
                }
            }
        }
        if let Some(at) = at {
            if blocked.is_some()
                && skip_this
                && !self.syms().ecj
                && self.cx.info.flags.contains(Flags::STATIC)
            {
                let shown = self.types().class_display(target);
                self.error(
                    messages::NO_ENCL_INSTANCE_IN_SCOPE,
                    Span::new(at.file, merapi_span::TextRange::empty(pos)),
                    &[shown],
                );
            } else if let Some(early) = blocked {
                self.this_unavailable(early, at);
            } else {
                let shown = self.types().class_display(target);
                self.error(messages::ENCL_CLASS_REQUIRED, at, &[shown]);
            }
        }
        None
    }

    fn declared_static(&self, index: usize) -> bool {
        self.cx
            .sources
            .class_node(index)
            .is_some_and(|n| crate::enter::declared_static(&n))
    }

    fn inside_local_record(&self, crossed: &[OuterLevel<'_>]) -> bool {
        std::iter::once(self.cx.index)
            .chain(crossed.iter().map(|l| l.index))
            .any(|i| {
                self.cx
                    .sources
                    .class_node(i)
                    .is_some_and(|n| n.kind() == merapi_syntax::SyntaxKind::RECORD_DECL)
            })
    }

    fn ecj_static_here(&self) -> bool {
        self.is_static
            || self.outside_class
            || self.cx.sources.class_node(self.cx.index).is_some_and(|n| {
                crate::enter::declared_static(&n)
                    || n.parent()
                        .is_some_and(|p| p.kind() == merapi_syntax::SyntaxKind::ENUM_CONSTANT)
            })
    }

    fn ecj_outer_local_site(&self, crossed: &[OuterLevel<'_>]) -> Option<Span> {
        if self.ecj_static_here() || self.inside_local_record(crossed) {
            return None;
        }
        let depth = crossed.iter().position(|l| l.static_code)?;
        let inner = depth
            .checked_sub(1)
            .map_or(self.cx.index, |d| crossed[d].index);
        let new = self.cx.sources.class_node(inner)?.parent()?;
        (new.kind() == merapi_syntax::SyntaxKind::NEW_EXPR)
            .then(|| self.span_at(crate::attr::start(&new), &new))
    }

    fn outer_local_static(&self, crossed: &[OuterLevel<'_>], local: &OuterLocal) -> bool {
        if self.cx.sources.options.ecj.active {
            return self.inside_local_record(crossed)
                || local.constant.is_none()
                    && (self.ecj_static_here() || crossed.iter().any(|l| l.static_code));
        }
        !self.outside_class && (self.is_static || self.declared_static(self.cx.index))
            || crossed
                .iter()
                .any(|l| l.static_code || self.declared_static(l.index))
    }

    pub fn outer_var(
        &mut self,
        name: &str,
        pos: TextSize,
        at: Span,
        kind: FieldProblemKind,
        inaccessible: &mut Option<(ClassId, merapi_model::FieldId)>,
        ambiguity: &mut Option<(merapi_model::FieldId, merapi_model::FieldId)>,
    ) -> Option<Resolved> {
        let sym = Symbol::intern(name);
        let model = self.model();
        let mut levels = self.cx.outers.clone();
        let ecj = self.cx.sources.options.ecj.active;
        if self.outside_class
            && !ecj
            && let Some((first, rest)) = levels.split_first_mut()
        {
            recompute_instances(self.cx.sources, first.index, rest);
            first.instance = true;
            for level in rest {
                level.instance &= !first.static_code;
            }
            let (found, _) = self.lookup_accessible_field(first.class, name, first.class);
            if matches!(found, merapi_model::FieldLookup::Found(_)) {
                let outer_blocks = first.locals.len().saturating_sub(first.block_locals);
                first.locals.drain(..outer_blocks);
            }
        }
        for (depth, level) in levels.iter().enumerate() {
            if let Some(l) = level.locals.iter().rev().find(|l| l.name == sym) {
                if self.outer_local_static(&levels[..depth], l) {
                    if self.cx.sources.options.ecj.active {
                        let at = self.ecj_outer_local_site(&levels[..depth]).unwrap_or(at);
                        self.error(
                            crate::ecj_messages::STATIC_REFERENCE_TO_OUTER_LOCAL,
                            at,
                            &[name.to_string()],
                        );
                        if self.inside_local_record(&levels[..depth]) {
                            return Some(Resolved::Error);
                        }
                    } else {
                        self.error(messages::NON_STATIC_VAR, at, &[name.to_string()]);
                    }
                }
                let mut e = Expr::new(
                    ExprKind::Captured {
                        frame: l.frame,
                        local: l.local,
                        name: l.name,
                    },
                    l.ty.clone(),
                    pos,
                );
                e.constant = l.constant.clone();
                self.cx.sources.record_use(
                    crate::unused::Used::Local(self.cx.file, l.pos),
                    self.cx.file,
                    pos,
                );
                return Some(Resolved::Value(e));
            }
            let (found, hidden) = self.lookup_accessible_field(level.class, name, level.class);
            if let Some(f) = hidden
                && inaccessible.is_none()
            {
                *inaccessible = Some((level.class, f));
            }
            if let merapi_model::FieldLookup::Ambiguous(a, b) = found {
                *ambiguity = Some((a, b));
                return None;
            }
            if let merapi_model::FieldLookup::Found(f) = found {
                let is_static = model
                    .field(f)
                    .is_some_and(|i| i.flags.contains(Flags::STATIC));
                if is_static {
                    let mut e =
                        self.field_expr(level.class, f, None, pos, at, at, kind, at, true, None);
                    crate::resolve::mark_simple(&mut e);
                    if !self.cx.sources.options.ecj.active
                        && let ExprKind::StaticField { field, .. } = &mut e.kind
                        && self.class_accessible_at_run_time(f.class)
                    {
                        field.owner = f.class;
                        field.owner_is_interface = self.types().is_interface(f.class);
                    }
                    return Some(Resolved::Value(e));
                }
                let problem_field = model.field(f).is_some_and(|i| i.missing_type_problem);
                if level.early && !self.is_static && !problem_field {
                    self.error(
                        messages::CANT_REF_BEFORE_CTOR_CALLED,
                        at,
                        &[name.to_string()],
                    );
                    return Some(Resolved::Error);
                }
                if (!level.instance || self.is_static || ecj && self.outside_class)
                    && !problem_field
                {
                    self.error(self.non_static_field(f.class), at, &[name.to_string()]);
                    return Some(Resolved::Error);
                }
                let receiver = Expr::new(
                    ExprKind::OuterThis { class: level.class },
                    level.this_type.clone(),
                    pos,
                );
                let mut e = self.field_expr(
                    level.class,
                    f,
                    Some(receiver),
                    pos,
                    at,
                    at,
                    kind,
                    at,
                    false,
                    None,
                );
                if e.constant.is_none()
                    && matches!(e.kind, ExprKind::Field { .. })
                    && let Some(ty) = self.model().field(f).map(|i| i.ty.clone())
                {
                    e.constant = self.field_constant(f, &ty);
                }
                return Some(Resolved::Value(e));
            }
        }
        None
    }

    pub fn insert_outer_arg(e: &mut Expr, outer: Expr) {
        match &mut e.kind {
            ExprKind::Invoke {
                args, param_types, ..
            }
            | ExprKind::New {
                args, param_types, ..
            } => {
                let mut pts = param_types.to_vec();
                pts.insert(0, outer.ty.clone());
                *param_types = pts.into_boxed_slice();
                args.insert(0, outer);
            }
            _ => {}
        }
    }

    fn poisoned_cast_var_diag(&self, n: &ast::NewExpr, q: &Expr) -> Option<Diagnostic> {
        let mut cur = n.outer()?;
        let name = loop {
            match cur {
                ast::Expr::ParenExpr(p) => cur = p.expr()?,
                ast::Expr::NameExpr(ne) => {
                    break ast::token_name(&ne.name()?).to_string();
                }
                _ => return None,
            }
        };
        let root = n.syntax().clone();
        let declared =
            crate::enter::scoped_var_declared(root.ancestors().skip(1), root.clone(), &name)?;
        let mut icur = declared.init?;
        let cast = loop {
            match icur {
                ast::Expr::ParenExpr(p) => icur = p.expr()?,
                ast::Expr::CastExpr(c) => break c,
                _ => return None,
            }
        };
        let operand = cast.expr()?;
        let prev_mode = set_anon_mode(ANON_BYPASS);
        let op_class = self.cx.sources.qualifier_class(
            self.model(),
            self.cx.index,
            &self.cx.scope,
            &operand,
            &root,
        );
        set_anon_mode(prev_mode);
        let op_class = op_class?;
        let start = operand.syntax().text_range().start();
        let at = Span::new(
            self.cx.file,
            merapi_span::TextRange::new(start, start + TextSize::from(1)),
        );
        Some(
            Diagnostic::error(messages::INCONVERTIBLE_CAST)
                .arg(self.display(&Type::class(op_class)))
                .arg(self.display(&q.ty))
                .at(at),
        )
    }

    fn constructor_warning(&self, mark: usize, at: Span) -> Option<usize> {
        if self.syms().ecj || self.speculative || self.diags.len() <= mark {
            return None;
        }
        let found = self.diags[mark..].iter().position(|d| {
            d.primary.as_ref().is_some_and(|label| label.span == at)
                && (d.key == messages::HAS_BEEN_DEPRECATED
                    || d.key == messages::HAS_BEEN_DEPRECATED_FOR_REMOVAL)
        });
        found.map(|i| mark + i)
    }

    fn warn_anonymous_constructor(&mut self, mark: usize, at: Span, body: &ast::ClassBody) {
        if let Some(i) = self.constructor_warning(mark, at) {
            let start = self.span_of(body.syntax());
            self.diags.push(self.diags[i].clone().at(start));
        }
    }

    pub(crate) fn show_diamond_constructor(&mut self, mark: usize, at: Span, class: ClassId) {
        let Some(i) = self.constructor_warning(mark, at) else {
            return;
        };
        let params = crate::generics::TypeOps::type_params(self.types(), class).to_vec();
        let params: Vec<Type> = params.into_iter().map(Type::TypeVar).collect();
        let shown = self.types().display_list(&params);
        let constructor = &mut self.diags[i].args[0];
        *constructor = match constructor.strip_prefix('<') {
            Some(rest) => format!("<{shown},{rest}"),
            None => format!("<{shown}>{constructor}"),
        };
    }

    pub fn anonymous_new(
        &mut self,
        n: &ast::NewExpr,
        body: &ast::ClassBody,
        qualifier: Option<Expr>,
        ctx: crate::infer::CallContext,
    ) -> Expr {
        let saved = self.missing_lookup.take();
        let outer = self.anon_created.take();
        let out = self.anonymous_new_inner(n, body, qualifier, ctx);
        let created = std::mem::replace(&mut self.anon_created, outer);
        if out.is_error() {
            let diamond = n
                .ty()
                .and_then(|t| t.type_arguments())
                .is_some_and(|a| a.is_diamond());
            self.recover_anonymous(body, created.as_ref(), diamond);
        }
        let explicit = n.syntax().children().find_map(ast::TypeArguments::cast);
        if explicit.is_some() {
            self.validate_type_arguments(explicit.as_ref());
        }
        if self.missing_lookup.is_some() {
            self.finish_missing_lookup(saved, None, false, None);
        } else {
            self.missing_lookup = saved;
        }
        out
    }

    pub(crate) fn recover_anonymous(
        &mut self,
        body: &ast::ClassBody,
        created: Option<&Type>,
        diamond: bool,
    ) {
        if self.syms().ecj || self.speculative || self.constant_only || crate::find::active() {
            return;
        }
        let file = self.cx.scope.file_index;
        let Some(index) = self.cx.sources.class_at(file, body.syntax()) else {
            return;
        };
        if self.cx.sources.classes()[index].anon_info().is_some() {
            return;
        }
        let object = self.syms().object_type();
        let created = created.filter(|t| matches!(t, Type::Class(_)));
        let interface = created
            .and_then(|t| self.model().complete(t.class_id()?).ok())
            .is_some_and(|i| i.is_interface());
        let sup = created.filter(|_| interface || !diamond);
        let (superclass, interfaces) = match sup {
            Some(t) if interface => (object, vec![t.clone()]),
            Some(t) => (t.clone(), Vec::new()),
            None => (object, Vec::new()),
        };
        let info = AnonInfo {
            superclass: Some(superclass),
            interfaces,
            ctor_params: Vec::new(),
            ctor_throws: Vec::new(),
            varargs: false,
            super_outer: None,
            super_ctor: Some(MemberRef {
                owner: self.syms().object,
                name: Symbol::intern("<init>"),
                descriptor: Symbol::intern("()V"),
                owner_is_interface: false,
            }),
            super_has_outer: false,
            diamond: diamond && !interface && created.is_some(),
        };
        if self.cx.sources.classes()[index].set_anon(info) {
            let _ = self.attribute_nested(index, None);
        }
    }

    fn written_supertype(&self, ct: &ast::ClassType) -> Span {
        match self.syms().ecj {
            true => self.span_of(ct.syntax()),
            false => self.span_at(crate::lints::type_name_pos(ct.syntax()), ct.syntax()),
        }
    }

    fn final_supertype(&mut self, class: ClassId, ct: &ast::ClassType) {
        let shown = self.types().class_symbol(class);
        let at = self.written_supertype(ct);
        self.error(messages::CANT_INHERIT_FINAL, at, &[shown, String::new()]);
    }

    fn ecj_anonymous_body_fields(&mut self, body: &ast::ClassBody) {
        for member in body.members() {
            if let ast::Member::FieldDecl(f) = member
                && let Some(ty) = f.ty()
            {
                let mut diags = Vec::new();
                let _ = self.scope.resolve_type(&ty, &mut diags);
                self.diags.extend(diags);
            }
        }
    }

    fn anonymous_new_inner(
        &mut self,
        n: &ast::NewExpr,
        body: &ast::ClassBody,
        qualifier: Option<Expr>,
        ctx: crate::infer::CallContext,
    ) -> Expr {
        let node = n.syntax();
        let pos = start(node);
        let Some(index) = self
            .cx
            .sources
            .class_at(self.cx.scope.file_index, body.syntax())
        else {
            if self.syms().ecj
                && let Some(ct) = n.ty()
            {
                let mut diags = Vec::new();
                let (created, _) = self.scope.resolve_generic_class(&ct, &mut diags);
                self.diags.extend(diags);
                if let Some(sup) = created.class_id()
                    && self
                        .model()
                        .complete(sup)
                        .is_ok_and(|i| !i.is_interface() && i.flags.contains(Flags::FINAL))
                {
                    let shown = crate::unused::Short(self.model()).short_type(&created);
                    let at = crate::sealed::type_ref_span(
                        self.cx.file,
                        &ast::Type::ClassType(ct.clone()),
                    );
                    self.error(
                        messages::ANONYMOUS_CLASS_CANNOT_SUBCLASS_FINAL_TYPE,
                        at,
                        &[shown],
                    );
                }
                self.ecj_anonymous_body_fields(body);
            }
            return Expr::error(pos);
        };
        let Some(ct) = n.ty() else {
            return Expr::error(pos);
        };
        let at = self.new_expr_span(node, qualifier.is_some());
        let anon_at = {
            let end = n
                .args()
                .map(|a| a.syntax().text_range().end())
                .unwrap_or_else(|| ct.syntax().text_range().end());
            Span::new(
                self.cx.file,
                merapi_span::TextRange::new(ct.syntax().text_range().start(), end),
            )
        };
        let claim = self.cx.sources.anon_claim(index);
        let mode = match &claim {
            Some(AnonClaim::Claimed(_)) => ANON_BYPASS,
            Some(AnonClaim::Poisoned) | Some(AnonClaim::PoisonedCast) => ANON_FORCE,
            None => 0,
        };
        let mut diags = Vec::new();
        let prev_mode = set_anon_mode(mode);
        let (created, diamond) = crate::enter::with_lenient_type_args(|| match &qualifier {
            Some(q) => {
                if matches!(claim, Some(AnonClaim::PoisonedCast))
                    && let ExprKind::CheckCast(inner) = &q.kind
                {
                    let at = Span::new(
                        self.cx.file,
                        merapi_span::TextRange::new(inner.pos, inner.pos + TextSize::from(1)),
                    );
                    let [found, req] = [self.display(&inner.ty), self.display(&q.ty)];
                    diags.push(
                        Diagnostic::error(messages::INCONVERTIBLE_CAST)
                            .arg(found)
                            .arg(req)
                            .at(at),
                    );
                    (Type::Error, false)
                } else if matches!(claim, Some(AnonClaim::PoisonedCast))
                    && let Some(diag) = self.poisoned_cast_var_diag(n, q)
                {
                    diags.push(diag);
                    (Type::Error, false)
                } else if matches!(
                    claim,
                    Some(AnonClaim::Poisoned) | Some(AnonClaim::PoisonedCast)
                ) && let Some(owner) = self.types().erasure(&q.ty).class_id()
                    && let Some(tok) = ct.name()
                {
                    let name = ast::token_name(&tok).to_string();
                    let location = self.types().location(owner);
                    diags.push(
                        Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                            .arg(name)
                            .arg(location)
                            .at(self.span_of(ct.syntax())),
                    );
                    (Type::Error, false)
                } else {
                    self.qualified_member_type(q, &ct, &mut diags)
                }
            }
            None if claim.is_none() => match self.cx.sources.anon_created(index) {
                Some(created)
                    if !crate::find::active()
                        && crate::enter::created_type_reusable(self.model(), &created.ty)
                        && created.diamond
                            == ct.type_arguments().is_some_and(|args| args.is_diamond()) =>
                {
                    (created.ty, created.diamond)
                }
                _ => self.scope.resolve_generic_class(&ct, &mut diags),
            },
            None => self.scope.resolve_generic_class(&ct, &mut diags),
        });
        set_anon_mode(prev_mode);
        self.diags.extend(diags);
        self.anon_created = Some(created.clone());
        let inaccessible = self.syms().ecj && self.inaccessible_member_class(&created).is_some();
        if inaccessible && ct.type_arguments().is_some() {
            let _ = self.call_args(n.args());
            return Expr::error(pos);
        }
        if !self.syms().ecj && self.cx.sources.options.javac >= 26 {
            self.created_type_annotations(&ct, true);
        } else {
            self.declared_type_annotations(&ast::Type::ClassType(ct.clone()));
        }
        let mut anon_path = self.inner_path(&Type::class(self.cx.class));
        anon_path.push((1u8, 0u8));
        let collected = self.collect_type_annos(node, &ast::Type::ClassType(ct.clone()), &created);
        let inner_only = collected
            .iter()
            .any(|(_, path, _)| !path.is_empty() && path.iter().all(|&(kind, _)| kind == 1));
        let inner_annos: Vec<_> = collected
            .into_iter()
            .filter(|(_, path, _)| {
                if inner_only {
                    !path.is_empty() && path.iter().all(|&(kind, _)| kind == 1)
                } else {
                    path.is_empty()
                }
            })
            .map(|(c, _, _)| (c, anon_path.clone(), 0x44, 0))
            .collect();
        let enclosing = qualifier.as_ref().and_then(|q| {
            let mt = self.types().mt?;
            Some(mt.capture(&q.ty))
        });
        if let Some(outer @ Type::Class(_)) = &enclosing
            && !self.syms().ecj
            && !self.denotable(outer)
            && let Some(q) = n.outer()
        {
            let at = self.span_at(crate::attr::pref(q.syntax()), q.syntax());
            let shown = self.display(outer);
            self.error(messages::ENCLOSING_CLASS_TYPE_NON_DENOTABLE, at, &[shown]);
        }
        let feature = crate::features::Feature::DiamondWithAnonymousClassCreation;
        let level = self.cx.sources.options.source;
        if diamond && !feature.allowed_in(level) {
            if self.syms().ecj {
                let _ = self.call_args(n.args());
                let at = self.ecj_type_ref_span(&ast::Type::ClassType(ct.clone()));
                self.error(messages::CANT_APPLY_DIAMOND_SOURCE, at, &[]);
                return Expr::error(pos);
            }
            self.diamond_source_error(&ct, &created, feature.fragment(level));
        }
        if !self.syms().ecj && self.new_wildcard_args(&ct, &created) {
            if let Type::Class(c) = &created
                && let Some(w) = c.args.iter().find(|a| matches!(a, Type::Wildcard(_)))
            {
                let at = self.span_at(start(ct.syntax()), ct.syntax());
                let shown = self.display(w);
                self.error(messages::TYPE_FOUND_REQ_EXACT, at, &[shown]);
            }
            let _ = self.call_args(n.args());
            return Expr::error(pos);
        }
        let non_generic = diamond && !self.check_diamond_generic(&ct, &created);
        let diamond = diamond && !non_generic;
        if diamond || (qualifier.is_some() && ct.type_arguments().is_some()) {
            self.diamond_inner_raw(&ct, &created, qualifier.as_ref().map(|q| &q.ty));
        }
        let explicit = node
            .children()
            .any(|c| ast::TypeArguments::can_cast(c.kind()));
        if diamond && explicit {
            self.diamond_explicit_params_error(&ct, &created);
            let _ = self.call_args(n.args());
            return Expr::error(pos);
        }
        if !diamond {
            self.validate_type(&ast::Type::ClassType(ct.clone()), &created, true);
        }
        let Some(sup) = created.class_id() else {
            if let Type::TypeVar(_) = created
                && !self.syms().ecj
            {
                self.type_found_req(&created, "class", ct.syntax());
            }
            let cargs = self.call_args(n.args());
            if let Type::TypeVar(_) = created
                && self.syms().ecj
                && !cargs.has_error()
            {
                let shown = self.display(&created);
                let at = Span::new(self.cx.file, crate::unused::trimmed_range(node));
                self.error(messages::TYPE_VARIABLE_AS_SUPERTYPE, at, &[shown]);
            }
            return Expr::error(pos);
        };
        let static_qualified = qualifier
            .as_ref()
            .is_some_and(|q| self.qualified_new_checks(n, &ct, q, sup));
        if self.syms().ecj && qualifier.is_none() {
            self.ecj_parameterized_allocation(&ct, &created);
        }
        let cargs = self.call_args(n.args());
        let args_failed = cargs.has_error();
        if args_failed && self.classifying && !self.syms().ecj {
            return match diamond {
                true => Expr::error(pos),
                false => self.creation_despite_errors(created, &cargs, None, pos),
            };
        }
        let Ok((targs, _targ_annos)) = self.ctor_type_args(node) else {
            return Expr::error(pos);
        };
        let model = self.model();
        let sup_info = match model.complete(sup) {
            Ok(i) => i,
            Err(_) => return Expr::error(pos),
        };
        let arg_types: Vec<Type> = match self.syms().ecj && sup_info.is_interface() {
            true => cargs.exprs.iter().map(|a| a.ty.clone()).collect(),
            false => Vec::new(),
        };
        if !self.speculative
            && !self.constant_only
            && !crate::find::active()
            && let Some((owners, completed)) = self.cx.sources.javac_missing_outer(model, sup)
        {
            let at = self.span_at(start(ct.syntax()), ct.syntax());
            self.diags
                .extend(crate::enter::missing_outer_access(&owners, completed, at));
        }
        self.ecj_missing_lookup(sup, node, true, false);
        if !self.syms().ecj && !self.speculative && !self.constant_only && !crate::find::active() {
            let missing = self.cx.sources.hierarchy_missing(model, sup);
            if !missing.is_empty() {
                let at = self.span_at(pos, node);
                if let Some(d) = crate::enter::missing_lookup_access(model, &missing, at) {
                    self.missing_lookup = Some((
                        self.diags.len(),
                        crate::attr::MissingLookup::New(Box::new(d)),
                    ));
                }
            }
        }
        if qualifier.is_some()
            && sup_info.is_interface()
            && !self.syms().ecj
            && !self.speculative
            && !self.constant_only
            && !crate::find::active()
            && !(model.is_erroneous(sup) && !matches!(claim, Some(AnonClaim::Claimed(_))))
            && let Some(q) = &qualifier
        {
            let qpos = match n.outer() {
                Some(o) if o.syntax().kind() == PAREN_EXPR => o.syntax().text_range().start(),
                _ => q.pos,
            };
            let at = Span::new(
                self.cx.file,
                merapi_span::TextRange::new(qpos, qpos + TextSize::from(1)),
            );
            self.diags
                .push(Diagnostic::error(messages::ANON_CLASS_IMPL_INTF_NO_QUAL).at(at));
        }
        let mut info = AnonInfo {
            superclass: None,
            interfaces: Vec::new(),
            ctor_params: Vec::new(),
            ctor_throws: Vec::new(),
            varargs: false,
            super_outer: None,
            super_ctor: None,
            super_has_outer: false,
            diamond,
        };
        let mut user_args = Vec::new();
        if self.syms().ecj
            && !sup_info.is_interface()
            && crate::enter::is_reserved_superclass(self.model(), sup)
        {
            let short = crate::unused::Short(self.model()).short_type(&created);
            let at = crate::sealed::type_ref_span(self.cx.file, &ast::Type::ClassType(ct.clone()));
            let anonymous = format!("new {short}(){{}}");
            self.error(messages::ECJ_CANNOT_EXTEND, at, &[short, anonymous]);
            return Expr::error(pos);
        }
        if self.syms().ecj && sup_info.flags.contains(Flags::ENUM) {
            let shown = crate::unused::Short(self.model()).short_type(&created);
            let at = crate::sealed::type_ref_span(self.cx.file, &ast::Type::ClassType(ct.clone()));
            self.error(messages::ENUM_CANT_BE_INSTANTIATED, at, &[shown]);
            return Expr::error(pos);
        }
        if !self.syms().ecj && sup_info.flags.contains(Flags::ENUM) {
            self.error(messages::ENUM_CANT_BE_INSTANTIATED, at, &[]);
            if !static_qualified && sup_info.flags.contains(Flags::FINAL) {
                let shown = self.display(&created);
                let at = self.written_supertype(&ct);
                self.error(messages::CANT_INHERIT_FINAL, at, &[shown, String::new()]);
            }
            let at = self.span_of(body.syntax());
            if sup_info.flags.contains(Flags::FINAL) || static_qualified {
                self.error(messages::ENUM_TYPES_NOT_EXTENSIBLE, at, &[]);
            } else {
                self.error(messages::ANONYMOUS_EXTENDS_SEALED, at, &[]);
            }
            return Expr::error(pos);
        }
        if sup_info.is_interface()
            && let Some(first) = n.args().and_then(|l| l.args().next())
        {
            if self.syms().ecj {
                if !args_failed {
                    let types: Vec<String> = arg_types.iter().map(|t| self.display(t)).collect();
                    let shown = ["Object".to_string(), types.join(", ")];
                    let at = Span::new(self.cx.file, crate::unused::trimmed_range(node));
                    self.error(messages::ECJ_INTERFACE_ARGUMENTS, at, &shown);
                }
            } else {
                self.drop_deferred_errors(n.args());
                let at = self.span_of(first.syntax());
                self.error(messages::ANON_CLASS_IMPL_INTF_NO_ARGS, at, &[]);
                if let Some(first) = node
                    .children()
                    .find_map(ast::TypeArguments::cast)
                    .and_then(|a| a.args().next())
                {
                    let at = self.span_of(first.syntax());
                    self.error(messages::ANON_CLASS_IMPL_INTF_NO_TYPEARGS, at, &[]);
                }
            }
            return Expr::error(pos);
        }
        if sup_info.is_interface()
            && !self.syms().ecj
            && let Some(first) = node
                .children()
                .find_map(ast::TypeArguments::cast)
                .and_then(|a| a.args().next())
        {
            let at = self.span_of(first.syntax());
            self.error(messages::ANON_CLASS_IMPL_INTF_NO_TYPEARGS, at, &[]);
            return Expr::error(pos);
        }
        let ctor_mark = self.diags.len();
        let final_base = !self.syms().ecj
            && !static_qualified
            && !sup_info.is_interface()
            && sup_info.flags.contains(Flags::FINAL);
        if diamond {
            if !sup_info.is_interface() && sup_info.flags.contains(Flags::FINAL) && self.syms().ecj
            {
                let shown = crate::unused::Short(self.model()).short_type(&created);
                self.error(
                    messages::ANONYMOUS_CLASS_CANNOT_SUBCLASS_FINAL_TYPE,
                    crate::sealed::type_ref_span(self.cx.file, &ast::Type::ClassType(ct.clone())),
                    &[shown],
                );
                self.ecj_anonymous_body_fields(body);
                return Expr::error(pos);
            }
            let site_ty = self.diamond_site(sup, qualifier.as_ref(), &ct);
            self.diamond_at = Some(self.diamond_span(&ct));
            let prev = std::mem::replace(&mut self.select_super, true);
            self.identity_new = self.identity_on().then(|| ct.syntax().clone());
            let (call, inferred) =
                self.resolve_ctor_call_typed(sup, &site_ty, cargs, ctx, true, None, pos, at);
            self.select_super = prev;
            self.find_new_probe(node, &inferred);
            if matches!(call.kind, ExprKind::Error) && !call.is_error() {
                return call;
            }
            if final_base {
                self.final_supertype(sup, &ct);
                return Expr::error(pos);
            }
            let ExprKind::Invoke {
                method,
                args,
                thrown,
                param_types,
                ..
            } = call.kind
            else {
                return Expr::error(pos);
            };
            self.warn_anonymous_constructor(ctor_mark, at, body);
            self.show_diamond_constructor(ctor_mark, at, sup);
            let mut allparams = Vec::new();
            let inferred_args = match &inferred {
                Type::Class(c) => c.args.to_vec(),
                _ => Vec::new(),
            };
            let mut cur = Some(&inferred);
            let mut first = true;
            while let Some(Type::Class(c)) = cur {
                allparams.splice(0..0, c.args.iter().cloned());
                cur = if first && enclosing.is_some() {
                    enclosing.as_ref()
                } else {
                    c.outer.as_ref()
                };
                first = false;
            }
            let invalid: Vec<Type> = allparams
                .into_iter()
                .filter(|t| !self.denotable(t))
                .collect();
            if !invalid.is_empty() {
                let shown = format!("{}<>", self.types().class_symbol(sup));
                let list = self.types().display_list(&invalid);
                let reason = if invalid.len() > 1 {
                    format!(
                        "type arguments {list} inferred for {shown} are not allowed in this context\n    inferred arguments are not expressible in the Signature attribute"
                    )
                } else {
                    format!(
                        "type argument {list} inferred for {shown} is not allowed in this context\n    inferred argument is not expressible in the Signature attribute"
                    )
                };
                let reason = self.numbered(&invalid, || {
                    format!("{reason}{}", self.where_clause(&invalid))
                });
                let at = self.diamond_span(&ct);
                self.error(messages::CANT_APPLY_DIAMOND_1, at, &[shown, reason]);
                return Expr::error(pos);
            }
            if self.speculative {
                return Expr::new(ExprKind::Error, inferred, pos);
            }
            if self.syms().ecj {
                let mut invisible = Vec::new();
                for t in inferred_args.iter() {
                    self.ecj_invisible_classes(t, &mut invisible);
                }
                for c in invisible {
                    let shown = self.model().class_name(c).as_str().replace('/', ".");
                    self.error(messages::ECJ_TYPE_NOT_VISIBLE, anon_at, &[shown]);
                }
            } else if let Some((c, owner, flags)) = inferred_args
                .iter()
                .find_map(|t| self.inaccessible_member_class(t))
            {
                let env_node = node
                    .parent()
                    .filter(|p| p.kind() == ARG_LIST)
                    .and_then(|p| p.parent())
                    .unwrap_or_else(|| node.clone());
                let at = self.span_at(crate::attr::pref(&env_node), &env_node);
                let key = Self::access_error_key(flags);
                let shown = [
                    self.types().class_symbol(c),
                    self.types().class_symbol(owner),
                ];
                self.error(key, at, &shown);
            }
            if sup_info.is_interface() {
                info.superclass = Some(self.syms().object_type());
                info.interfaces = vec![inferred.clone()];
                info.super_ctor = Some(MemberRef {
                    owner: self.syms().object,
                    name: Symbol::intern("<init>"),
                    descriptor: Symbol::intern("()V"),
                    owner_is_interface: false,
                });
            } else {
                info.superclass = Some(inferred.clone());
                info.ctor_params = self.generic_ctor_params(&inferred, sup, &method, &param_types);
                info.ctor_throws = thrown.to_vec();
                info.varargs = sup_info.methods.iter().any(|m| {
                    m.name == method.name
                        && m.descriptor == method.descriptor
                        && m.flags.contains(Flags::VARARGS)
                });
                if info.varargs {
                    self.warn_anonymous_varargs(&info.ctor_params, &param_types, at);
                }
                info.super_ctor = Some(method);
                info.super_has_outer = self.cx.sources.has_outer_instance(model, sup);
                let missing_span = if self.syms().ecj { anon_at } else { at };
                if info.super_has_outer
                    && qualifier.is_none()
                    && !inaccessible
                    && self.anon_super_outer_missing(n, sup, missing_span, pos)
                {
                    return Expr::error(pos);
                }
                if let Some(q) = &qualifier {
                    info.super_outer = Some(self.types().erasure(&q.ty));
                }
                user_args = args;
            }
        } else if sup_info.is_interface() {
            info.superclass = Some(self.syms().object_type());
            info.interfaces = vec![created.clone()];
            info.super_ctor = Some(MemberRef {
                owner: self.syms().object,
                name: Symbol::intern("<init>"),
                descriptor: Symbol::intern("()V"),
                owner_is_interface: false,
            });
        } else {
            if sup_info.flags.contains(Flags::FINAL) && self.syms().ecj {
                let shown = crate::unused::Short(self.model()).short_type(&created);
                self.error(
                    messages::ANONYMOUS_CLASS_CANNOT_SUBCLASS_FINAL_TYPE,
                    crate::sealed::type_ref_span(self.cx.file, &ast::Type::ClassType(ct.clone())),
                    &[shown],
                );
                self.ecj_anonymous_body_fields(body);
                return Expr::error(pos);
            }
            let ctx = crate::infer::CallContext {
                expected: None,
                poly: false,
                forced: None,
                plain: false,
            };
            let prev = std::mem::replace(&mut self.select_super, true);
            self.identity_new = self.identity_on().then(|| ct.syntax().clone());
            self.ecj_decl_ctor = Some((true, Some(anon_at), true));
            let prev_suppress = std::mem::replace(&mut self.suppress_ctor_errors, inaccessible);
            let (call, _) = self.resolve_ctor_call_typed(
                sup,
                &created,
                cargs,
                ctx,
                false,
                targs.as_deref(),
                pos,
                at,
            );
            self.suppress_ctor_errors = prev_suppress;
            self.select_super = prev;
            if final_base {
                self.final_supertype(sup, &ct);
                return Expr::error(pos);
            }
            let ExprKind::Invoke {
                method,
                args,
                thrown,
                param_types,
                ..
            } = call.kind
            else {
                return Expr::error(pos);
            };
            self.warn_anonymous_constructor(ctor_mark, at, body);
            info.superclass = Some(created.clone());
            info.ctor_params = self.generic_ctor_params(&created, sup, &method, &param_types);
            info.ctor_throws = thrown.to_vec();
            info.varargs = sup_info.methods.iter().any(|m| {
                m.name == method.name
                    && m.descriptor == method.descriptor
                    && m.flags.contains(Flags::VARARGS)
            });
            if info.varargs {
                self.warn_anonymous_varargs(&info.ctor_params, &param_types, at);
            }
            info.super_ctor = Some(method);
            info.super_has_outer = self.cx.sources.has_outer_instance(model, sup);
            let missing_span = if self.syms().ecj { anon_at } else { at };
            if info.super_has_outer
                && qualifier.is_none()
                && !inaccessible
                && self.anon_super_outer_missing(n, sup, missing_span, pos)
            {
                return Expr::error(pos);
            }
            if let Some(q) = &qualifier {
                info.super_outer = Some(self.types().erasure(&q.ty));
            }
            user_args = args;
        }
        let generic_ctor = info.super_ctor.as_ref().is_some_and(|c| {
            sup_info.methods.iter().any(|m| {
                m.name == c.name && m.descriptor == c.descriptor && !m.type_params.is_empty()
            })
        });
        let shown_type = info
            .interfaces
            .first()
            .or(info.superclass.as_ref())
            .cloned();
        if !self.syms().ecj && !crate::find::active() && !self.speculative && !self.constant_only {
            let types: Vec<Type> = info
                .super_outer
                .iter()
                .chain(&info.ctor_params)
                .chain(&info.ctor_throws)
                .filter(|t| crate::lints::is_reported_type(self.cx, t))
                .cloned()
                .collect();
            for t in &types {
                self.check_written_type(t, start(body.syntax()), body.syntax());
            }
        }
        if !crate::find::active() && !self.cx.sources.classes()[index].set_anon(info) {
            self.unsupported(
                node,
                "anonymous class with a supertype depending on overload resolution",
            );
            return Expr::error(pos);
        }
        if !self.syms().ecj && !self.speculative && !self.constant_only && !crate::find::active() {
            let at = match ct.name() {
                Some(tok) => {
                    let start = ct
                        .syntax()
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .filter(|t| {
                            t.kind() == merapi_syntax::SyntaxKind::DOT
                                && t.text_range().end() <= tok.text_range().start()
                        })
                        .last()
                        .map_or(tok.text_range().start(), |t| t.text_range().start());
                    merapi_span::Span::new(
                        self.cx.file,
                        merapi_span::TextRange::new(start, tok.text_range().end()),
                    )
                }
                None => self.span_of(ct.syntax()),
            };
            let problems = match &claim {
                Some(AnonClaim::Claimed(stored)) => stored.clone(),
                _ => model.supertype_problems(sup, self.cx.index),
            };
            let has_cycle = problems
                .iter()
                .any(|p| matches!(p, merapi_model::SupertypeProblem::Cycle(_)));
            let mut emitted_bad = false;
            if has_cycle {
                let deeper_bad = model
                    .first_bad_supertype_version(sup)
                    .filter(|bad| *bad != sup);
                if let Some(bad) = deeper_bad {
                    let at_new = merapi_span::Span::new(
                        self.cx.file,
                        merapi_span::TextRange::new(pos, pos + merapi_span::TextSize::from(1)),
                    );
                    if let Some(d) = crate::enter::bad_class_file_fresh(model, bad, at_new) {
                        self.diags.push(d);
                        emitted_bad = true;
                    }
                }
            }
            let speculative_site = problems
                .iter()
                .any(|p| matches!(p, merapi_model::SupertypeProblem::Bad(_)))
                && in_explicit_lambda_argument(node, self.lambda_var_source());
            if !emitted_bad {
                for problem in problems {
                    match problem {
                        merapi_model::SupertypeProblem::Cycle(_) if speculative_site => {}
                        merapi_model::SupertypeProblem::Cycle(c) => {
                            self.error(
                                messages::CYCLIC_INHERITANCE,
                                at,
                                &[self.display(&Type::class(c))],
                            );
                        }
                        merapi_model::SupertypeProblem::Bad(bad) => {
                            if let Some(d) = crate::enter::bad_class_file(model, bad, at) {
                                self.diags.push(d);
                            }
                        }
                    }
                }
            }
        }
        if generic_ctor && let Some(body) = n.body() {
            self.find_anon_ctor(body.syntax());
        }
        if static_qualified {
            if self.syms().ecj {
                self.unnecessary_enclosing_instance(n, shown_type.as_ref().unwrap_or(&created));
            } else if !sup_info.is_interface() {
                let at = self.span_of(body.syntax());
                let shown = self.types().class_symbol(sup);
                self.error(messages::ILLEGAL_QUALIFIER_NOT_INNER, at, &[shown]);
            }
            let _ = self.attribute_nested(index, None);
            return Expr::error(pos);
        }
        let Some(ctor) = self.cx.sources.anon_ctor(model, index) else {
            return Expr::error(pos);
        };
        let anon_id = self.cx.sources.classes()[index].id;
        let member = MemberRef {
            owner: anon_id,
            name: Symbol::intern("<init>"),
            descriptor: ctor.descriptor,
            owner_is_interface: false,
        };
        let mut args = Vec::new();
        let mut param_types: Vec<Type> = Vec::new();
        if let Some(q) = qualifier {
            let qty = q.ty.clone();
            param_types.push(qty.clone());
            let checked = match n.outer() {
                Some(o) => self.qualifier_needs_null_check(&o, &q),
                None => true,
            };
            args.push(if checked {
                Expr::new(ExprKind::NullCheck(Box::new(q)), qty, pos)
            } else {
                q
            });
        }
        param_types.extend(ctor.params.iter().skip(args.len()).cloned());
        args.extend(user_args);
        let thrown: Box<[Type]> = ctor.throws.clone();
        let refs = self.attribute_nested(index, Some(&thrown));
        let mut e = Expr::new(
            ExprKind::New {
                class: anon_id,
                ctor: member,
                args,
                thrown,
                param_types: param_types.into_boxed_slice(),
                refs,
            },
            Type::class(anon_id),
            pos,
        );
        if self.cx.sources.classes()[index].has_outer_this {
            let outer = if self.cx.sources.classes()[index].early {
                let at = self.span_of(node);
                self.early_outer_instance(index, Some(at), pos)
            } else {
                Some(Expr::new(ExprKind::This, self.cx.this_type.clone(), pos))
            };
            match outer {
                Some(o) => Self::insert_outer_arg(&mut e, o),
                None => return Expr::error(pos),
            }
        }
        if non_generic {
            return Expr::error(pos);
        }
        e.annos = inner_annos;
        e
    }

    fn denotable(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) => {
                c.args.iter().all(|a| self.denotable(a))
                    && c.outer.as_ref().is_none_or(|o| self.denotable(o))
            }
            Type::Array(c) => self.denotable(c),
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Unbounded => true,
                merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                    self.denotable(b)
                }
            },
            Type::Captured(_) | Type::Intersection(_) | Type::Infer(_) => false,
            _ => true,
        }
    }

    fn diamond_source_error(&mut self, ct: &ast::ClassType, created: &Type, fragment: String) {
        let Some(class) = created.class_id() else {
            return;
        };
        let generic = crate::generics::TypeOps::this_type(self.types(), class);
        let shown = self.display(&generic);
        let vars: Vec<Type> = match &generic {
            Type::Class(c) => c.args.to_vec(),
            _ => Vec::new(),
        };
        let reason = self.numbered(&vars, || format!("{fragment}{}", self.where_clause(&vars)));
        let at = self.diamond_span(ct);
        self.error(messages::CANT_APPLY_DIAMOND_SOURCE, at, &[shown, reason]);
    }

    pub fn diamond_explicit_params_error(&mut self, ct: &ast::ClassType, created: &Type) {
        let Some(class) = created.class_id() else {
            return;
        };
        let parent = ct.syntax().parent().filter(|_| self.syms().ecj);
        if let Some(given) = parent.and_then(|p| p.children().find_map(ast::TypeArguments::cast)) {
            let mut nodes = given.syntax().children();
            if let Some(first) = nodes.next() {
                let last = nodes.last().unwrap_or_else(|| first.clone());
                let start = crate::unused::trimmed_range(&first).start();
                let end = crate::unused::trimmed_range(&last).end();
                let at = Span::new(self.cx.file, merapi_span::TextRange::new(start, end));
                self.error(crate::ecj_messages::DIAMOND_WITH_TYPE_ARGUMENTS, at, &[]);
                return;
            }
        }
        let generic = crate::generics::TypeOps::this_type(self.types(), class);
        let shown = self.display(&generic);
        let vars: Vec<Type> = match &generic {
            Type::Class(c) => c.args.to_vec(),
            _ => Vec::new(),
        };
        let reason = self.numbered(&vars, || {
            format!(
                "cannot use '<>' with explicit type parameters for constructor{}",
                self.where_clause(&vars)
            )
        });
        let at = self.diamond_span(ct);
        self.error(messages::CANT_APPLY_DIAMOND_1, at, &[shown, reason]);
    }

    fn ecj_invisible_classes(&self, t: &Type, out: &mut Vec<ClassId>) {
        match t {
            Type::Array(e) => self.ecj_invisible_classes(e, out),
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                    self.ecj_invisible_classes(b, out)
                }
                merapi_model::Wildcard::Unbounded => {}
            },
            Type::Class(c) if c.args.is_empty() => {
                if !crate::generics::TypeOps::is_generic(self.types(), c.class)
                    && self.inaccessible_member_class(t).is_some()
                {
                    out.push(c.class);
                }
            }
            Type::Class(c) => {
                if let Some(o) = &c.outer {
                    self.ecj_invisible_classes(o, out);
                }
                for a in c.args.iter() {
                    self.ecj_invisible_classes(a, out);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn inaccessible_member_class(&self, t: &Type) -> Option<(ClassId, ClassId, Flags)> {
        let c = match t {
            Type::Array(e) => return self.inaccessible_member_class(e),
            Type::Class(c) => c.class,
            _ => return None,
        };
        let info = self.model().complete(c).ok()?;
        let merapi_model::Nesting::Member { outer } = info.nesting else {
            return None;
        };
        (!self.accessible(outer, info.flags, outer)).then_some((c, outer, info.flags))
    }

    pub fn new_wildcard_args(&mut self, ct: &ast::ClassType, created: &Type) -> bool {
        let Type::Class(c) = created else {
            return false;
        };
        let Some(w) = c.args.iter().find(|a| matches!(a, Type::Wildcard(_))) else {
            return false;
        };
        let pos = ct
            .type_arguments()
            .map_or_else(|| start(ct.syntax()), |a| start(a.syntax()));
        let at = self.span_at(pos, ct.syntax());
        let shown = self.display(w);
        self.error(messages::TYPE_FOUND_REQ_EXACT, at, &[shown]);
        true
    }

    pub fn diamond_inner_raw(
        &mut self,
        ct: &ast::ClassType,
        created: &Type,
        qualifier: Option<&Type>,
    ) {
        let Type::Class(c) = created else {
            return;
        };
        if !self.cx.sources.has_outer_instance(self.model(), c.class) {
            return;
        }
        let raw_generic = |this: &Self, t: &Type| match (this.types().mt, t) {
            (Some(mt), _) => mt.is_raw(t),
            (None, Type::Class(o)) => {
                o.args.is_empty()
                    && !crate::generics::TypeOps::type_params(this.types(), o.class).is_empty()
            }
            _ => false,
        };
        let member_outer =
            self.model()
                .complete(c.class)
                .ok()
                .and_then(|info| match info.nesting {
                    merapi_model::Nesting::Member { outer } => Some(outer),
                    _ => None,
                });
        let raw = match (qualifier, ct.qualifier()) {
            (Some(q), _) => match (member_outer, q.class_id()) {
                (Some(outer), Some(qc)) if qc != outer => {
                    let mut site = Some(q.clone());
                    let mut found = None;
                    while let Some(t) = site {
                        if let Some(s) = crate::generics::TypeOps::as_super(self.types(), &t, outer)
                        {
                            found = Some(s);
                            break;
                        }
                        site = match &t {
                            Type::Class(c) => c.outer.clone(),
                            _ => None,
                        };
                    }
                    match found {
                        Some(t) => raw_generic(self, &t),
                        None => raw_generic(self, &Type::class(outer)),
                    }
                }
                _ => raw_generic(self, q),
            },
            (None, Some(tq)) => {
                tq.type_arguments().is_none()
                    && self
                        .model()
                        .complete(c.class)
                        .is_ok_and(|info| match info.nesting {
                            merapi_model::Nesting::Member { outer } => {
                                !crate::generics::TypeOps::type_params(self.types(), outer)
                                    .is_empty()
                            }
                            _ => false,
                        })
            }
            _ => false,
        };
        if raw
            && let Some(args) = ct.type_arguments()
            && !(self.syms().ecj && args.args().next().is_none())
        {
            let pos = match (qualifier, ct.syntax().parent()) {
                (Some(_), Some(p)) => p
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == merapi_syntax::SyntaxKind::NEW_KW)
                    .map_or_else(|| start(args.syntax()), |t| t.text_range().start()),
                _ => start(args.syntax()),
            };
            let at = match ct.name().filter(|_| self.syms().ecj && qualifier.is_some()) {
                Some(name) => Span::new(self.cx.file, name.text_range()),
                None => self.span_at(pos, ct.syntax()),
            };
            let shown: Vec<String> = c.args.iter().map(|a| self.display(a)).collect();
            let member = format!(
                "{}<{}>",
                crate::unused::Short(self.model()).raw_short(c.class),
                shown.join(",")
            );
            self.error(
                messages::IMPROPERLY_FORMED_TYPE_INNER_RAW_PARAM,
                at,
                &[member],
            );
        }
    }

    fn explicit_outer(&self, ct: &ast::ClassType) -> Option<Type> {
        let q = ct.qualifier()?;
        let written = q
            .syntax()
            .descendants()
            .any(|n| ast::TypeArguments::can_cast(n.kind()));
        written.then(|| {
            let ty = ast::Type::ClassType(q);
            self.scope.resolve_type(&ty, &mut Vec::new())
        })
    }

    fn ecj_qualified_diamond(&mut self, ct: &ast::ClassType, class: ClassId) {
        if !self.cx.sources.has_outer_instance(self.model(), class) {
            return;
        }
        let Some(q) = ct.qualifier() else {
            return;
        };
        let site = match self.explicit_outer(ct) {
            Some(t) => t,
            None => self
                .scope
                .resolve_type(&ast::Type::ClassType(q), &mut Vec::new()),
        };
        let Type::Class(outer) = &site else {
            return;
        };
        let end = ct
            .name()
            .map_or(ct.syntax().text_range().end(), |n| n.text_range().end());
        let at = Span::new(
            self.cx.file,
            merapi_span::TextRange::new(start(ct.syntax()), end),
        );
        let name = crate::unused::Short(self.model()).raw_short(class);
        let raw = outer.args.is_empty()
            && !crate::generics::TypeOps::type_params(self.types(), outer.class).is_empty();
        if raw {
            let shown = format!("{name}<>");
            self.error(
                messages::IMPROPERLY_FORMED_TYPE_INNER_RAW_PARAM,
                at,
                &[shown],
            );
            return;
        }
        let shown = Type::Class(std::sync::Arc::new(merapi_model::ClassType {
            class,
            args: Box::default(),
            outer: Some(site.clone()),
            union: false,
        }));
        self.ecj_parameterized_allocation_of(ct, &shown, true);
    }

    fn generic_ctor_params(
        &self,
        site: &Type,
        sup: ClassId,
        ctor: &MemberRef,
        inferred: &[Type],
    ) -> Vec<Type> {
        let model = self.model();
        let raw = !self.syms().ecj && self.types().mt.is_some_and(|mt| mt.is_raw(site));
        let declared = model.complete(sup).ok().and_then(|info| {
            let found = info.methods.iter().find(|m| {
                m.name == ctor.name
                    && m.descriptor == ctor.descriptor
                    && (raw || !m.type_params.is_empty())
            })?;
            if raw {
                let erased = found.params.iter().map(|p| self.types().erasure(p));
                return Some(erased.collect());
            }
            let of = |p| crate::generics::TypeOps::member_type(self.types(), site, sup, p);
            Some(found.params.iter().map(of).collect())
        });
        declared.unwrap_or_else(|| inferred.to_vec())
    }

    pub fn check_diamond_generic(&mut self, ct: &ast::ClassType, created: &Type) -> bool {
        let Some(class) = created.class_id() else {
            return true;
        };
        if !crate::generics::TypeOps::type_params(self.types(), class).is_empty() {
            if self.syms().ecj && ct.qualifier().is_some() {
                self.ecj_qualified_diamond(ct, class);
            }
            return true;
        }
        if self.syms().ecj
            && let Some(name) = ct.name()
        {
            let shown = crate::unused::Short(self.model()).short_type(created);
            let at = Span::new(self.cx.file, name.text_range());
            self.error(
                messages::TYPE_DOESNT_TAKE_PARAMS,
                at,
                &[shown, String::new()],
            );
            return false;
        }
        let shown = match self.model().complete(class) {
            Ok(info)
                if !self.syms().ecj
                    && matches!(created, Type::Class(c) if c.outer.is_none())
                    && matches!(info.nesting, merapi_model::Nesting::Member { .. })
                    && !info.flags.intersects(Flags::STATIC | Flags::INTERFACE) =>
            {
                let merapi_model::Nesting::Member { outer } = info.nesting else {
                    unreachable!()
                };
                format!(
                    "{}.{}",
                    self.types()
                        .display(&crate::generics::TypeOps::this_type(self.types(), outer)),
                    self.types().simple_name(class)
                )
            }
            _ => self.display(created),
        };
        let reason = format!("cannot use '<>' with non-generic class {shown}");
        let at = self.diamond_span(ct);
        self.error(messages::CANT_APPLY_DIAMOND_1, at, &[shown, reason]);
        false
    }

    pub fn diamond_site(
        &self,
        class: ClassId,
        qualifier: Option<&Expr>,
        ct: &ast::ClassType,
    ) -> Type {
        let outer = match qualifier {
            Some(q) => {
                let qt = self.types().mt.map_or(q.ty.clone(), |mt| mt.capture(&q.ty));
                self.member_outer(&qt, class)
            }
            None => self
                .explicit_outer(ct)
                .and_then(|q| self.member_outer(&q, class))
                .or_else(|| self.scope.implicit_outer(class, ct.syntax(), false)),
        };
        match crate::generics::TypeOps::this_type(self.types(), class) {
            Type::Class(t) if outer.is_some() => {
                Type::Class(std::sync::Arc::new(merapi_model::ClassType {
                    class: t.class,
                    args: t.args.clone(),
                    outer,
                    union: false,
                }))
            }
            t => t,
        }
    }

    pub fn diamond_span(&self, ct: &ast::ClassType) -> Span {
        match ct
            .syntax()
            .children()
            .find(|c| ast::TypeArguments::can_cast(c.kind()))
        {
            Some(a) => self.span_at(start(&a), ct.syntax()),
            None => self.span_of(ct.syntax()),
        }
    }

    pub fn member_outer(&self, q: &Type, class: ClassId) -> Option<Type> {
        let declared = match self.model().complete(class).map(|i| i.nesting) {
            Ok(merapi_model::Nesting::Member { outer }) => Some(outer),
            _ => None,
        };
        let site = match declared {
            Some(o) if Some(o) != q.class_id() => {
                if self.syms().ecj
                    && matches!(q, Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_))
                {
                    q.clone()
                } else {
                    let upper = crate::generics::TypeOps::upper_bound(self.types(), q);
                    crate::generics::TypeOps::as_super(self.types(), &upper, o)
                        .unwrap_or_else(|| q.clone())
                }
            }
            _ => q.clone(),
        };
        Some(site)
            .filter(crate::enter::needs_signature)
            .filter(|_| self.cx.sources.has_outer_instance(self.model(), class))
    }

    fn enclosed_type_span(&self, ct: &ast::ClassType) -> Span {
        let args = ct.type_arguments().filter(|_| !self.syms().ecj);
        match args
            .and_then(|a| crate::enter::first_token(a.syntax(), merapi_syntax::SyntaxKind::LT))
        {
            Some(tok) => Span::new(self.cx.file, tok.text_range()),
            None => self.span_of(ct.syntax()),
        }
    }

    pub(crate) fn unnecessary_enclosing_instance(&mut self, n: &ast::NewExpr, created: &Type) {
        let Some(outer) = n.outer() else {
            return;
        };
        let shown = crate::unused::Short(self.model()).short_type(created);
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(outer.syntax()));
        self.error(messages::QUALIFIED_NEW_OF_STATIC_CLASS, at, &[shown]);
    }

    pub(crate) fn qualified_new_checks(
        &mut self,
        n: &ast::NewExpr,
        ct: &ast::ClassType,
        q: &Expr,
        class: ClassId,
    ) -> bool {
        let inner = self.cx.sources.has_outer_instance(self.model(), class);
        if self.syms().ecj {
            return !inner;
        }
        if let Type::Class(c) = &q.ty
            && !c.args.is_empty()
        {
            let at = self.enclosed_type_span(ct);
            let written = c.args.iter().filter(|t| !matches!(t, Type::Wildcard(_)));
            for argument in written {
                self.check_accessible_type(argument, Some(at), false);
            }
            if !inner {
                self.error(messages::CANT_SELECT_STATIC_CLASS_FROM_PARAM_TYPE, at, &[]);
            } else if ct.type_arguments().is_none()
                && !crate::generics::TypeOps::type_params(self.types(), class).is_empty()
            {
                self.error(messages::IMPROPERLY_FORMED_TYPE_PARAM_MISSING, at, &[]);
            }
        }
        let interface = self.model().complete(class).is_ok_and(|i| i.is_interface());
        if !inner && !(interface && n.body().is_some()) {
            let qpos = match n.outer() {
                Some(o) if o.syntax().kind() == PAREN_EXPR => o.syntax().text_range().start(),
                _ => q.pos,
            };
            let at = Span::new(
                self.cx.file,
                merapi_span::TextRange::new(qpos, qpos + TextSize::from(1)),
            );
            let shown = self.types().class_symbol(class);
            self.error(messages::QUALIFIED_NEW_OF_STATIC_CLASS, at, &[shown]);
        }
        !inner
    }

    pub fn qualified_member_type(
        &mut self,
        q: &Expr,
        ct: &ast::ClassType,
        diags: &mut Vec<Diagnostic>,
    ) -> (Type, bool) {
        let Some(tok) = ct.name() else {
            return (Type::Error, false);
        };
        let name = ast::token_name(&tok).to_string();
        let Some(owner) = self.types().erasure(&q.ty).class_id() else {
            if let Type::Array(_) = q.ty {
                let location = format!("class {}", self.display(&q.ty));
                let at = self.enclosed_type_span(ct);
                self.error(messages::CANT_RESOLVE_TYPE, at, &[name, location]);
            }
            return (Type::Error, false);
        };
        let found = self.unambiguous_member_type(owner, &name, |cx| {
            if cx.syms().ecj {
                let site = cx.types().display(&q.ty);
                (
                    format!("{site}.{name}"),
                    Span::new(cx.cx.file, tok.text_range()),
                )
            } else {
                (name.clone(), cx.span_of(ct.syntax()))
            }
        });
        let Ok(found) = found else {
            return (Type::Error, false);
        };
        let Some(class) = found else {
            let location = self.types().location(owner);
            let location = match (&q.ty, location.split_once(' ')) {
                (Type::Class(c), Some((kind, _))) if !c.args.is_empty() => {
                    format!("{kind} {}", self.display(&q.ty))
                }
                _ => location,
            };
            let name = match self.syms().ecj {
                true => format!("{}.{name}", self.display(&q.ty)),
                false => name,
            };
            self.error(
                messages::CANT_RESOLVE_TYPE,
                self.enclosed_type_span(ct),
                &[name, location],
            );
            return (Type::Error, false);
        };
        self.cx.sources.record_use(
            crate::unused::Used::Class(class),
            self.cx.file,
            tok.text_range().start(),
        );
        if let Some((c, owner, flags)) = self
            .inaccessible_member_class(&Type::class(class))
            .filter(|_| !self.site_class_accessible(class))
        {
            let at = Span::new(self.cx.file, tok.text_range());
            if self.syms().ecj {
                let shown = crate::unused::Short(self.model()).raw_short(c);
                self.error(messages::ECJ_TYPE_NOT_VISIBLE, at, &[shown]);
            } else {
                let shown = [
                    self.types().class_display(c),
                    self.types().class_symbol(owner),
                ];
                self.error(Self::access_error_key(flags), at, &shown);
                return (Type::Error, false);
            }
        }
        let outer = self.member_outer(&q.ty, class);
        match ct.type_arguments() {
            Some(a) if a.is_diamond() => {
                let outer = outer.or_else(|| {
                    self.cx
                        .sources
                        .has_outer_instance(self.model(), class)
                        .then(|| q.ty.clone())
                });
                match outer {
                    Some(o) => (Type::parameterized(class, Vec::new(), Some(o)), true),
                    None => (Type::class(class), true),
                }
            }
            Some(a) => match if self.cx.sources.options.ecj.active {
                self.scope.type_args_ecj_lenient(&a, diags)
            } else {
                self.scope.type_args(&a, diags)
            } {
                Some(args) => (Type::parameterized(class, args, outer), false),
                None => (Type::Error, false),
            },
            None => match outer {
                Some(o) => (Type::parameterized(class, Vec::new(), Some(o)), false),
                None => (Type::class(class), false),
            },
        }
    }
}

const LOCAL_CLASSES_IN_PROLOGUE_SINCE: u32 = 24;

impl Attr<'_, '_> {
    pub fn this_at(&self, node: &SyntaxNode) -> Span {
        match crate::attr::token_of(node, |k| k == DOT) {
            Some(dot) => self.span_at(dot.text_range().start(), node),
            None => self.span_of(node),
        }
    }
}
