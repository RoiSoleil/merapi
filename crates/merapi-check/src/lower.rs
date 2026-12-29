use merapi_model::{ClassId, Flags, Model, PrimitiveType, Type};
use merapi_span::{Symbol, TextSize};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::ir::*;

const ASSIGN_CODE: u32 = 2;
use crate::nested::walk_unit;

#[derive(Clone)]
struct Free {
    frame: u32,
    local: LocalId,
    name: Symbol,
    ty: Type,
}

struct Nest {
    index: FxHashMap<ClassId, usize>,
    outer: Vec<Option<usize>>,
    frame_owner: FxHashMap<u32, usize>,
    free: Vec<Option<Vec<Free>>>,
    visiting: FxHashSet<usize>,
    legacy: Vec<Option<(TextSize, Free)>>,
    through_outer: Option<Vec<Option<usize>>>,
}

impl Nest {
    fn within(&self, mut a: usize, c: usize) -> bool {
        loop {
            if a == c {
                return true;
            }
            match self.outer[a] {
                Some(o) => a = o,
                None => return false,
            }
        }
    }

    fn held_by_outer(&self, c: usize, frame: u32) -> bool {
        let Some(instance_outer) = &self.through_outer else {
            return false;
        };
        let (Some(outer), Some(owner)) = (instance_outer[c], self.frame_owner.get(&frame)) else {
            return false;
        };
        outer != *owner && self.within(outer, *owner)
    }

    fn free_vars(&mut self, units: &[ClassUnit], c: usize) -> Vec<Free> {
        if let Some(f) = &self.free[c] {
            return f.clone();
        }
        if !self.visiting.insert(c) {
            return Vec::new();
        }
        let mut found: Vec<(TextSize, usize, Free)> = Vec::new();
        let mut news: Vec<(TextSize, usize)> = Vec::new();
        let mut seq = 0usize;
        for (u, unit) in units.iter().enumerate() {
            if !self.within(u, c) {
                continue;
            }
            walk_unit(unit, &mut |e, _| match &e.kind {
                ExprKind::Captured { frame, local, name } if e.constant.is_none() => {
                    let inside = self
                        .frame_owner
                        .get(frame)
                        .is_some_and(|&o| self.within(o, c));
                    if !inside && !self.held_by_outer(c, *frame) {
                        seq += 1;
                        found.push((
                            e.pos,
                            seq,
                            Free {
                                frame: *frame,
                                local: *local,
                                name: *name,
                                ty: e.ty.clone(),
                            },
                        ));
                    }
                }
                ExprKind::New { class, .. } => {
                    if let Some(&d) = self.index.get(class) {
                        seq += 1;
                        news.push((e.pos, d));
                    }
                }
                ExprKind::Invoke { method, .. } if method.name.as_str() == "<init>" => {
                    if let Some(&d) = self.index.get(&method.owner) {
                        seq += 1;
                        news.push((e.pos, d));
                    }
                }
                _ => {}
            });
        }
        if let Some((pos, f)) = self.legacy[c].clone() {
            seq += 1;
            found.push((pos, seq, f));
        }
        for (pos, d) in news {
            if d == c || self.within(d, c) {
                continue;
            }
            for f in self.free_vars(units, d).into_iter().rev() {
                seq += 1;
                found.push((pos, seq, f));
            }
        }
        found.sort_by_key(|(pos, seq, _)| (*pos, *seq));
        let mut out: Vec<Free> = Vec::new();
        for (_, _, f) in found {
            if !out.iter().any(|o| o.frame == f.frame && o.local == f.local) {
                out.push(f);
            }
        }
        self.visiting.remove(&c);
        self.free[c] = Some(out.clone());
        out
    }
}

struct Ctx<'c> {
    class: usize,
    frame: u32,
    outer_param: Option<LocalId>,
    captured_params: &'c [(u32, LocalId, LocalId)],
    locals: &'c [LocalVar],
    units: &'c [ClassUnit],
}

impl Ctx<'_> {
    fn declared_type(&self, frame: u32, local: LocalId) -> Option<Type> {
        let mut locals = self.units.iter().flat_map(|u| {
            let methods = u.methods.iter().map(|m| (m.frame, &m.locals));
            methods.chain(u.initializers.iter().map(|i| match i {
                Initializer::Field { frame, locals, .. }
                | Initializer::Block { frame, locals, .. } => (*frame, locals),
            }))
        });
        let (_, locals) = locals.find(|(f, _)| *f == frame)?;
        Some(locals.get(local.index())?.ty.clone())
    }
}

struct Access {
    owner: usize,
    name: Symbol,
    pos: TextSize,
    code: u32,
    descriptor: Symbol,
    target: MemberRef,
    params: Vec<Type>,
    ret: Type,
    kind: AccessKind,
    static_field: bool,
}

#[derive(Clone, Copy)]
enum AccessKind {
    Method,
    Read,
    Assign,
    Compound(BinaryOp, Operand, bool),
    IncDec(bool, bool, PrimitiveType),
}

pub fn descriptor_types(model: &Model, owner: Option<ClassId>, desc: &str) -> (Vec<Type>, Type) {
    fn one(model: &Model, owner: Option<ClassId>, s: &str) -> (Type, usize) {
        let bytes = s.as_bytes();
        let mut dims = 0;
        while bytes.get(dims) == Some(&b'[') {
            dims += 1;
        }
        let (mut ty, len) = match bytes.get(dims) {
            Some(b'L') => {
                let end = s[dims..].find(';').map_or(s.len(), |e| e + dims);
                let name = &s[dims + 1..end];
                let class = match owner {
                    Some(owner) => model.enter_class_in(Some(owner), name),
                    None => model.find_in_any_module(name).unwrap_or_else(|| {
                        model.enter_class(merapi_model::ModuleId::UNNAMED, name)
                    }),
                };
                (Type::class(class), end + 1)
            }
            Some(b'V') => (Type::Void, dims + 1),
            Some(&c) => (
                merapi_model::PrimitiveType::from_descriptor(c)
                    .map_or(Type::Error, Type::Primitive),
                dims + 1,
            ),
            None => (Type::Error, dims),
        };
        for _ in 0..dims {
            ty = Type::array(ty);
        }
        (ty, len)
    }
    let mut params = Vec::new();
    let mut i = 1;
    while i < desc.len() && desc.as_bytes()[i] != b')' {
        let (t, len) = one(model, owner, &desc[i..]);
        if len == 0 {
            break;
        }
        params.push(t);
        i += len;
    }
    let ret = one(model, owner, desc.get(i + 1..).unwrap_or("V")).0;
    (params, ret)
}

pub(crate) fn string_value_of(model: &Model, v: Expr) -> Expr {
    let Type::Primitive(p) = v.ty else {
        return v;
    };
    let widened = match p {
        PrimitiveType::Byte | PrimitiveType::Short => PrimitiveType::Int,
        other => other,
    };
    let string = model
        .find("java/lang/String")
        .unwrap_or_else(|| model.object_class());
    let pos = v.pos;
    let descriptor = format!("({})Ljava/lang/String;", widened.descriptor());
    Expr::new(
        ExprKind::Invoke {
            kind: InvokeKind::Static,
            receiver: None,
            method: MemberRef {
                owner: string,
                name: Symbol::intern("valueOf"),
                descriptor: Symbol::intern(&descriptor),
                owner_is_interface: false,
            },
            args: vec![v],
            thrown: Box::new([]),
            param_types: vec![Type::Primitive(widened)].into_boxed_slice(),
        },
        Type::class(string),
        pos,
    )
}

fn unboxed_prim(model: &Model, ty: &Type) -> Option<PrimitiveType> {
    let id = ty.class_id()?;
    let name = model.class_name(id);
    [
        PrimitiveType::Boolean,
        PrimitiveType::Byte,
        PrimitiveType::Char,
        PrimitiveType::Short,
        PrimitiveType::Int,
        PrimitiveType::Long,
        PrimitiveType::Float,
        PrimitiveType::Double,
    ]
    .into_iter()
    .find(|p| crate::types::box_name(*p) == name.as_str())
}

struct Alias {
    frame: u32,
    local: LocalId,
    name: Symbol,
    ty: Type,
    proxy: Expr,
}

struct Rewriter<'a> {
    in_lambda: u32,
    in_constructor_call: bool,
    lambda_locals: (u32, u32),
    lambda_extras: Vec<Vec<LocalId>>,
    alias_base: u32,
    aliases: Vec<Alias>,
    accesses: Vec<Access>,
    moved_updates: Vec<TextSize>,
    access_count: Vec<u32>,
    lvalue: bool,
    model: &'a Model,
    index: FxHashMap<ClassId, usize>,
    outer: Vec<Option<usize>>,
    classes: Vec<ClassId>,
    outer_this: Vec<Option<MemberRef>>,
    used: Vec<bool>,
    captured: Vec<Vec<CapturedVar>>,
    ctor_extra: Vec<Vec<Type>>,
    pruned: FxHashSet<ClassId>,
    prune_dead: bool,
    reads_target_first: bool,
    guard_dead_classes: bool,
    lambdas_before_lower: bool,
    prologue: bool,
}

fn prologue_len(stmts: &[Stmt]) -> usize {
    let calls_constructor = |s: &Stmt| {
        matches!(&s.kind, StmtKind::Expr(e) if matches!(
            &e.kind,
            ExprKind::Invoke { kind: InvokeKind::Special, method, .. }
                if method.name.as_str() == "<init>"
        ))
    };
    stmts
        .iter()
        .position(calls_constructor)
        .map_or(0, |i| i + 1)
}

fn erase(model: &Model, t: &Type) -> Type {
    t.erasure(model)
}

fn patch_descriptor(desc: Symbol, extra: &[Type], model: &Model) -> Symbol {
    if extra.is_empty() {
        return desc;
    }
    let d = desc.as_str();
    let close = d.rfind(')').unwrap_or(d.len());
    let mut out = String::from(&d[..close]);
    for t in extra {
        out.push_str(&t.erasure(model).descriptor(model));
    }
    out.push_str(&d[close..]);
    Symbol::intern(&out)
}

impl<'a> Rewriter<'a> {
    fn is_subclass(&self, a: ClassId, b: ClassId) -> bool {
        a == b
    }

    fn lambdas_after_lower(&self) -> bool {
        self.prune_dead && !self.lambdas_before_lower
    }

    fn class_type(&self, c: usize) -> Type {
        Type::class(self.classes[c])
    }

    fn class_defs(&self) -> ClassDefScan<'a> {
        ClassDefScan {
            model: self.model,
            scan_lambdas: !self.lambdas_before_lower,
        }
    }
}

pub(crate) struct ClassDefScan<'a> {
    pub model: &'a Model,
    pub scan_lambdas: bool,
}

impl ClassDefScan<'_> {
    pub fn class_def_in_expr(&self, e: &Expr) -> bool {
        self.any_expr(e, &mut |_| true)
    }

    pub fn class_def_in_stmt(&self, s: &Stmt) -> bool {
        self.any_stmt(s, &mut |_| true)
    }

    pub fn class_defs_in_stmt(&self, s: &Stmt, out: &mut Vec<ClassId>) {
        self.any_stmt(s, &mut |c| {
            out.push(c);
            false
        });
    }

    pub fn class_defs_in(&self, e: &Expr, out: &mut Vec<ClassId>) {
        self.any_expr(e, &mut |c| {
            out.push(c);
            false
        });
    }

    fn any_expr(&self, e: &Expr, visit: &mut dyn FnMut(ClassId) -> bool) -> bool {
        match &e.kind {
            ExprKind::New { class, args, .. } => {
                (self
                    .model
                    .complete(*class)
                    .is_ok_and(|i| matches!(i.nesting, merapi_model::Nesting::Anonymous { .. }))
                    && visit(*class))
                    || args.iter().any(|arg| self.any_expr(arg, visit))
            }
            ExprKind::Lambda(l) => {
                self.scan_lambdas && l.body.stmts.iter().any(|s| self.any_stmt(s, visit))
            }
            ExprKind::Let { stmts, expr } => {
                stmts.iter().any(|s| self.any_stmt(s, visit)) || self.any_expr(expr, visit)
            }
            ExprKind::Switch(sw) => {
                self.any_expr(&sw.selector, visit)
                    || sw.cases.iter().any(|c| {
                        c.guard.as_ref().is_some_and(|g| self.any_expr(g, visit))
                            || c.stmts.iter().any(|s| self.any_stmt(s, visit))
                    })
            }
            _ => {
                let mut found = false;
                e.for_each_child(&mut |c| found = found || self.any_expr(c, visit));
                found
            }
        }
    }

    fn any_stmt(&self, s: &Stmt, visit: &mut dyn FnMut(ClassId) -> bool) -> bool {
        if let StmtKind::LocalClass { class, .. } = s.kind {
            return visit(class);
        }
        s.any_part(&mut |part| match part {
            crate::walk::Part::Expr(e) => self.any_expr(e, visit),
            crate::walk::Part::Stmt(s) => self.any_stmt(s, visit),
        })
    }
}

fn contains_lambda(e: &Expr) -> bool {
    let mut found = matches!(e.kind, ExprKind::Lambda(_));
    e.for_each_child(&mut |child| found = found || contains_lambda(child));
    found
}

const OUTER_FRAME: u32 = u32::MAX;

impl Rewriter<'_> {
    fn outer_this(&mut self, ctx: &Ctx<'_>, target: ClassId, pos: TextSize) -> Expr {
        let mut cur = ctx.class;
        if self.is_subclass(self.classes[cur], target) {
            return Expr::new(ExprKind::This, self.class_type(cur), pos);
        }
        let Some(first_outer) = self.outer[cur] else {
            return Expr::new(ExprKind::This, self.class_type(cur), pos);
        };
        let mut outer_param = ctx.outer_param;
        if self.lambdas_before_lower && self.in_lambda > 0 {
            if outer_param.is_some() && self.in_constructor_call {
                return self.outer_alias(ctx, target, pos);
            }
            outer_param = None;
        }
        let mut base = match (outer_param, &self.outer_this[cur]) {
            (Some(p), _) => Expr::new(ExprKind::Local(p), self.class_type(first_outer), pos),
            (None, Some(field)) => {
                self.used[cur] = true;
                Expr::new(
                    ExprKind::Field {
                        receiver: Box::new(Expr::new(ExprKind::This, self.class_type(cur), pos)),
                        field: *field,
                        named: false,
                        inline: None,
                    },
                    self.class_type(first_outer),
                    pos,
                )
            }
            (None, None) => return Expr::new(ExprKind::This, self.class_type(cur), pos),
        };
        cur = first_outer;
        while !self.is_subclass(self.classes[cur], target) {
            let (Some(next), Some(field)) = (self.outer[cur], self.outer_this[cur]) else {
                break;
            };
            self.used[cur] = true;
            base = Expr::new(
                ExprKind::Field {
                    receiver: Box::new(base),
                    field,
                    named: false,
                    inline: None,
                },
                self.class_type(next),
                pos,
            );
            cur = next;
        }
        base
    }

    fn captured(
        &mut self,
        ctx: &Ctx<'_>,
        frame: u32,
        local: LocalId,
        ty: &Type,
        pos: TextSize,
    ) -> Expr {
        if frame == ctx.frame {
            return Expr::new(ExprKind::Local(local), ty.clone(), pos);
        }
        if let Some((_, _, p)) = ctx
            .captured_params
            .iter()
            .find(|(f, l, _)| *f == frame && *l == local)
        {
            return Expr::new(ExprKind::Local(*p), ty.clone(), pos);
        }
        match self.captured[ctx.class]
            .iter()
            .find(|c| c.frame == frame && c.local == local)
        {
            Some(c) => Expr::new(
                ExprKind::Field {
                    receiver: Box::new(Expr::new(ExprKind::This, self.class_type(ctx.class), pos)),
                    field: c.field,
                    named: false,
                    inline: None,
                },
                ty.clone(),
                pos,
            ),
            None => self.captured_by_outer(ctx, frame, local, ty, pos),
        }
    }

    fn captured_by_outer(
        &mut self,
        ctx: &Ctx<'_>,
        frame: u32,
        local: LocalId,
        ty: &Type,
        pos: TextSize,
    ) -> Expr {
        let mut cur = self.outer[ctx.class];
        while let Some(o) = cur {
            if let Some(field) = self.captured[o]
                .iter()
                .find(|c| c.frame == frame && c.local == local)
                .map(|c| c.field)
            {
                let receiver = self.outer_this(ctx, self.classes[o], pos);
                return Expr::new(
                    ExprKind::Field {
                        receiver: Box::new(receiver),
                        field,
                        named: false,
                        inline: None,
                    },
                    ty.clone(),
                    pos,
                );
            }
            cur = self.outer[o];
        }
        Expr::new(ExprKind::Local(local), ty.clone(), pos)
    }

    fn outer_alias(&mut self, ctx: &Ctx<'_>, target: ClassId, pos: TextSize) -> Expr {
        let local = LocalId(target.index() as u32);
        let found = self
            .aliases
            .iter()
            .position(|a| a.frame == OUTER_FRAME && a.local == local);
        let k = found.unwrap_or_else(|| {
            let saved = std::mem::replace(&mut self.in_lambda, 0);
            let proxy = self.outer_this(ctx, target, pos);
            self.in_lambda = saved;
            let name = self.model.class_name(target).as_str().replace('/', "$");
            self.aliases.push(Alias {
                frame: OUTER_FRAME,
                local,
                name: Symbol::intern(&format!("{name}$this")),
                ty: Type::class(target),
                proxy,
            });
            self.aliases.len() - 1
        });
        let id = LocalId(self.alias_base + k as u32);
        Expr::new(ExprKind::Local(id), Type::class(target), pos)
    }

    fn lambda_alias(
        &mut self,
        ctx: &Ctx<'_>,
        frame: u32,
        local: LocalId,
        name: Symbol,
        ty: &Type,
        pos: TextSize,
    ) -> Expr {
        let found = self
            .aliases
            .iter()
            .position(|a| a.frame == frame && a.local == local);
        let k = found.unwrap_or_else(|| {
            let saved = std::mem::replace(&mut self.in_lambda, 0);
            let proxy = self.captured(ctx, frame, local, ty, pos);
            self.in_lambda = saved;
            let declared = self
                .lambdas_before_lower
                .then(|| ctx.declared_type(frame, local))
                .flatten();
            self.aliases.push(Alias {
                frame,
                local,
                name,
                ty: declared.unwrap_or_else(|| ty.clone()),
                proxy,
            });
            self.aliases.len() - 1
        });
        let id = LocalId(self.alias_base + k as u32);
        Expr::new(ExprKind::Local(id), ty.clone(), pos)
    }

    fn captured_args(&mut self, ctx: &Ctx<'_>, class: ClassId, pos: TextSize) -> Vec<Expr> {
        let Some(&d) = self.index.get(&class) else {
            return Vec::new();
        };
        let vars = self.captured[d].clone();
        let mut enclosing = Some(ctx.class);
        while enclosing.is_some_and(|c| c != d) {
            enclosing = enclosing.and_then(|c| self.outer[c]);
        }
        let direct = self.lambdas_before_lower && enclosing.is_some();
        vars.iter()
            .map(|v| {
                if self.in_lambda > 0 && v.frame != ctx.frame && !direct {
                    self.lambda_alias(ctx, v.frame, v.local, v.var, &v.ty, pos)
                } else {
                    self.captured(ctx, v.frame, v.local, &v.ty, pos)
                }
            })
            .collect()
    }

    fn declaring_owner(&self, target: &MemberRef, method: bool) -> ClassId {
        crate::access::declared(self.model, target, method).map_or(target.owner, |(c, _)| c)
    }

    #[inline(never)]
    fn prepare_update(&self, ctx: &Ctx<'_>, e: &mut Expr) {
        if matches!(e.kind, ExprKind::CompoundAssign { .. }) {
            self.mark_dependent(ctx, e);
        }
        if let ExprKind::CompoundAssign {
            operand: Operand::Prim(_),
            target,
            ..
        }
        | ExprKind::IncDec {
            target,
            prefix: true,
            ..
        } = &mut e.kind
            && !target.ty.is_primitive()
            && self.qualified_super_target(target).is_some()
        {
            target.ty = e.ty.clone();
        }
    }

    fn mark_dependent(&self, ctx: &Ctx<'_>, e: &mut Expr) {
        if let ExprKind::CompoundAssign {
            value, dependent, ..
        } = &mut e.kind
            && self.reads_target_first
        {
            *dependent = value.constant.is_none() && !matches!(value.kind, ExprKind::Local(_));
        } else if let ExprKind::CompoundAssign {
            target,
            value,
            dependent,
            ..
        } = &mut e.kind
            && value.constant.is_none()
            && !matches!(value.kind, ExprKind::Local(_) | ExprKind::Field { .. })
            && let Some(field) = self.written_field(target)
        {
            *dependent = self.writes(ctx, value, field);
        }
        if let ExprKind::CompoundAssign {
            op,
            operand,
            target,
            value,
            dependent: true,
        } = &mut e.kind
            && (target.ty.is_primitive() || *operand == Operand::String)
            && self.qualified_super_target(target).is_some()
        {
            let nothing = || Expr::new(ExprKind::Null, Type::Null, e.pos);
            let target = moved_to_start(target);
            let value = std::mem::replace(&mut **value, nothing());
            let read = Expr {
                ty: e.ty.clone(),
                ..target.clone()
            };
            let sum = crate::access::combined(*op, *operand, read, value, e.ty.clone(), e.pos);
            e.kind = ExprKind::Assign {
                target: Box::new(target),
                value: Box::new(sum),
            };
        }
    }

    fn written_field(&self, target: &Expr) -> Option<(ClassId, Symbol)> {
        match &target.kind {
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
                Some((self.declaring_owner(field, false), field.name))
            }
            ExprKind::Seq { then, .. } => self.written_field(then),
            _ => None,
        }
    }

    fn writes(&self, ctx: &Ctx<'_>, e: &Expr, field: (ClassId, Symbol)) -> bool {
        let stmts = |list: &[Stmt]| list.iter().any(|s| self.stmt_writes(ctx, s, field));
        if e.symbol_operand().and_then(|x| self.written_field(x)) == Some(field) {
            return true;
        }
        match &e.kind {
            ExprKind::CompoundAssign { target, .. } | ExprKind::IncDec { target, .. }
                if self.written_field(target) == Some(field) =>
            {
                true
            }
            ExprKind::New { class, args, .. } => {
                args.iter().any(|a| self.writes(ctx, a, field))
                    || self
                        .model
                        .complete(*class)
                        .is_ok_and(|i| matches!(i.nesting, merapi_model::Nesting::Anonymous { .. }))
                        && self.class_writes(ctx, *class, field)
            }
            ExprKind::Lambda(l) => !self.lambdas_before_lower && stmts(&l.body.stmts),
            ExprKind::Let { stmts: list, expr } => stmts(list) || self.writes(ctx, expr, field),
            ExprKind::Switch(sw) => {
                self.writes(ctx, &sw.selector, field)
                    || sw.cases.iter().any(|c| {
                        c.guard.as_ref().is_some_and(|g| self.writes(ctx, g, field))
                            || stmts(&c.stmts)
                    })
            }
            _ => {
                let mut found = false;
                e.for_each_child(&mut |c| found = found || self.writes(ctx, c, field));
                found
            }
        }
    }

    fn stmt_writes(&self, ctx: &Ctx<'_>, s: &Stmt, field: (ClassId, Symbol)) -> bool {
        if let StmtKind::LocalClass { class, .. } = s.kind {
            return self.class_writes(ctx, class, field);
        }
        s.any_part(&mut |part| match part {
            crate::walk::Part::Expr(e) => self.writes(ctx, e, field),
            crate::walk::Part::Stmt(s) => self.stmt_writes(ctx, s, field),
        })
    }

    fn class_writes(&self, ctx: &Ctx<'_>, class: ClassId, field: (ClassId, Symbol)) -> bool {
        let Some(&unit) = self.index.get(&class) else {
            return false;
        };
        let stmts = |list: &[Stmt]| list.iter().any(|s| self.stmt_writes(ctx, s, field));
        let unit = &ctx.units[unit];
        unit.initializers.iter().any(|init| match init {
            Initializer::Field { value, .. } => self.writes(ctx, value, field),
            Initializer::Block { body, .. } => stmts(&body.stmts),
        }) || unit
            .methods
            .iter()
            .filter_map(|m| m.body.as_ref())
            .any(|b| stmts(&b.stmts))
            || ctx.units.iter().any(|u| {
                u.nest.outer == Some(class)
                    && self
                        .model
                        .complete(u.class)
                        .is_ok_and(|i| matches!(i.nesting, merapi_model::Nesting::Member { .. }))
                    && self.class_writes(ctx, u.class, field)
            })
    }

    fn qualified_super_field(&self, e: &Expr) -> Option<(ClassId, usize, MemberRef)> {
        let ExprKind::Field {
            receiver,
            field,
            inline,
            ..
        } = &e.kind
        else {
            return None;
        };
        let ExprKind::OuterThis { class } = receiver.kind else {
            return None;
        };
        if receiver.ty.class_id() == Some(class) {
            return None;
        }
        let owner = *self.index.get(&class)?;
        if inline.is_some()
            || self.model.complete(field.owner).is_ok_and(|i| {
                i.fields
                    .iter()
                    .any(|f| f.name == field.name && f.constant.is_some())
            })
        {
            return None;
        }
        Some((class, owner, *field))
    }

    fn qualified_super_static_field(&self, e: &Expr) -> Option<(ClassId, usize, MemberRef)> {
        let ExprKind::Seq { first, then } = &e.kind else {
            return None;
        };
        let ExprKind::OuterThis { class } = first.kind else {
            return None;
        };
        if first.ty.class_id() == Some(class) {
            return None;
        }
        let ExprKind::StaticField { field, .. } = &then.kind else {
            return None;
        };
        if then.constant.is_some() {
            return None;
        }
        let owner = *self.index.get(&class)?;
        Some((class, owner, *field))
    }

    fn qualified_super_static_method(&self, e: &Expr) -> Option<(ClassId, usize, MemberRef)> {
        let ExprKind::Seq { first, then } = &e.kind else {
            return None;
        };
        let ExprKind::OuterThis { class } = first.kind else {
            return None;
        };
        if first.ty.class_id() == Some(class) {
            return None;
        }
        let ExprKind::Invoke {
            kind: InvokeKind::Static,
            receiver: None,
            method,
            ..
        } = &then.kind
        else {
            return None;
        };
        if method.owner == class {
            return None;
        }
        let owner = *self.index.get(&class)?;
        Some((class, owner, *method))
    }

    fn qualified_super_target(&self, target: &Expr) -> Option<(ClassId, usize, MemberRef, bool)> {
        if let Some((class, owner, target)) = self.qualified_super_field(target) {
            return Some((class, owner, target, false));
        }
        self.qualified_super_static_field(target)
            .map(|(class, owner, target)| (class, owner, target, true))
    }

    fn temporary(&mut self, ctx: &Ctx<'_>, ty: Type, pos: TextSize) -> LocalId {
        let tmp = LocalId(self.alias_base + self.aliases.len() as u32);
        self.aliases.push(Alias {
            frame: ctx.frame,
            local: LocalId(u32::MAX),
            name: Symbol::intern("tmp"),
            ty: ty.clone(),
            proxy: Expr::new(ExprKind::Local(tmp), ty, pos),
        });
        for extra in &mut self.lambda_extras {
            extra.push(tmp);
        }
        tmp
    }

    fn is_final_local(&self, ctx: &Ctx<'_>, e: &Expr) -> bool {
        let captured_param = self.lambdas_before_lower && self.in_lambda > 0;
        match &e.kind {
            ExprKind::Local(id) => {
                let (first, last) = self.lambda_locals;
                id.0 >= self.alias_base
                    || ctx.locals[id.index()].is_final
                    || captured_param && !(first..last).contains(&id.0)
            }
            ExprKind::Captured { frame, local, .. } => {
                captured_param
                    || ctx.units.iter().any(|u| {
                        u.methods
                            .iter()
                            .map(|m| (m.frame, &m.locals))
                            .chain(u.initializers.iter().map(|i| match i {
                                Initializer::Field { frame, locals, .. }
                                | Initializer::Block { frame, locals, .. } => (*frame, locals),
                            }))
                            .any(|(f, locals)| {
                                f == *frame && locals.get(local.index()).is_some_and(|v| v.is_final)
                            })
                    })
            }
            _ => false,
        }
    }

    fn abstract_rvalue(
        &mut self,
        ctx: &Ctx<'_>,
        e: &mut Expr,
        pos: TextSize,
        stmts: &mut Vec<Stmt>,
    ) {
        let literal = match &e.kind {
            ExprKind::Convert { expr, .. } => expr,
            _ => &*e,
        };
        if matches!(literal.kind, ExprKind::Const)
            || matches!(e.kind, ExprKind::This | ExprKind::OuterThis { .. })
            || self.is_final_local(ctx, e)
        {
            return;
        }
        let ty = e.ty.clone();
        let tmp = self.temporary(ctx, ty.clone(), pos);
        let value = std::mem::replace(e, Expr::new(ExprKind::Local(tmp), ty, pos));
        stmts.push(Stmt {
            kind: StmtKind::Local {
                local: tmp,
                init: Some(value),
            },
            pos,
        });
    }

    fn lower_dependent_update(&mut self, ctx: &Ctx<'_>, e: &mut Expr) -> bool {
        let ExprKind::CompoundAssign {
            target,
            operand,
            dependent: true,
            ..
        } = &e.kind
        else {
            return false;
        };
        if self.reads_target_first
            || !target.ty.is_primitive() && *operand != Operand::String
            || !matches!(target.kind, ExprKind::Field { .. })
        {
            return false;
        }
        let ExprKind::CompoundAssign {
            op,
            operand,
            mut target,
            value,
            ..
        } = std::mem::replace(&mut e.kind, ExprKind::Null)
        else {
            unreachable!();
        };
        let pos = target.start();
        let operator = e.pos;
        self.moved_updates
            .extend((0..3).map(|order| operator + TextSize::from(order)));
        let mut stmts = Vec::new();
        if let ExprKind::Field { receiver, .. } = &mut target.kind {
            self.abstract_rvalue(ctx, receiver, pos, &mut stmts);
        }
        target.pos = operator;
        target.set_start(pos);
        let mut read = (*target).clone();
        read.pos = operator + TextSize::from(1);
        read.set_start(pos);
        let ty = e.ty.clone();
        if erase(self.model, &read.ty) != erase(self.model, &ty) {
            read = Expr::new(ExprKind::CheckCast(Box::new(read)), ty.clone(), pos);
        }
        let sum = crate::access::combined(op, operand, read, *value, ty.clone(), e.pos);
        let assign = ExprKind::Assign {
            target,
            value: Box::new(sum),
        };
        if stmts.is_empty() {
            e.kind = assign;
        } else {
            let mut assign = Expr::new(assign, ty, operator);
            assign.set_start(pos);
            e.kind = ExprKind::Let {
                stmts,
                expr: Box::new(assign),
            };
            e.pos = pos;
        }
        e.set_start(pos);
        self.expr(ctx, e);
        true
    }

    #[cold]
    #[inline(never)]
    fn lower_boxed_update(&mut self, ctx: &Ctx<'_>, e: &mut Expr) -> bool {
        let abstracted = self.abstract_boxed_update(ctx, e);
        if abstracted {
            self.expr(ctx, e);
        }
        abstracted
    }

    fn abstract_boxed_update(&mut self, ctx: &Ctx<'_>, e: &mut Expr) -> bool {
        let (ExprKind::CompoundAssign { target, .. } | ExprKind::IncDec { target, .. }) = &e.kind
        else {
            return false;
        };
        if matches!(
            e.kind,
            ExprKind::CompoundAssign {
                operand: Operand::String,
                ..
            }
        ) || target.ty.is_primitive()
            || self.qualified_super_target(target).is_some()
        {
            return false;
        }
        let Some(field_prim) = unboxed_prim(self.model, &e.ty) else {
            return false;
        };
        let cast = erase(self.model, &target.ty) != erase(self.model, &e.ty);
        let pos = if cast && matches!(e.kind, ExprKind::IncDec { .. }) && !target.is_parenthesized()
        {
            target.pos
        } else {
            target.start()
        };
        let operator = e.pos;
        self.moved_updates
            .extend((0..3).map(|order| operator + TextSize::from(order)));
        let boxed = e.ty.clone();
        let int = Type::Primitive(PrimitiveType::Int);
        let (mut target, op, promoted, value, postfix) =
            match std::mem::replace(&mut e.kind, ExprKind::Null) {
                ExprKind::CompoundAssign {
                    op,
                    operand: Operand::Prim(p),
                    target,
                    value,
                    ..
                } => (*target, op, p, *value, false),
                ExprKind::IncDec {
                    target,
                    increment,
                    prefix,
                    operand,
                } => {
                    let promoted = crate::types::binary_promote(operand, PrimitiveType::Int);
                    let one = crate::attr::convert_prim(
                        Expr::constant(Const::Int(1), int, pos),
                        PrimitiveType::Int,
                        promoted,
                    );
                    let op = if increment {
                        BinaryOp::Add
                    } else {
                        BinaryOp::Sub
                    };
                    (*target, op, promoted, one, !prefix)
                }
                _ => unreachable!(),
            };
        let mut stmts = Vec::new();
        match &mut target.kind {
            ExprKind::Field { receiver, .. }
            | ExprKind::Seq {
                first: receiver, ..
            } => self.abstract_rvalue(ctx, receiver, pos, &mut stmts),
            ExprKind::ArrayElement { array, index } => {
                self.abstract_rvalue(ctx, array, pos, &mut stmts);
                self.abstract_rvalue(ctx, index, pos, &mut stmts);
            }
            _ => {}
        }
        let selected = match &target.kind {
            ExprKind::StaticField { .. } => target.pos,
            _ => pos,
        };
        let at = |mut target: Expr, order: u32| {
            let at = operator + TextSize::from(order);
            match &mut target.kind {
                ExprKind::Field { .. } | ExprKind::StaticField { .. } => target.pos = at,
                ExprKind::Seq { then, .. } => {
                    then.pos = at;
                    then.set_start(pos);
                    target.pos = pos;
                }
                _ => target.pos = pos,
            }
            target.set_start(selected);
            target
        };
        let first = u32::from(postfix);
        let old_read = at(target.clone(), 0);
        let mut read = at(target.clone(), first + 1);
        let target = at(target, first);
        if cast {
            read = Expr::new(ExprKind::CheckCast(Box::new(read)), boxed.clone(), pos);
        }
        let old = postfix.then(|| {
            let tmp = self.temporary(ctx, boxed.clone(), pos);
            stmts.push(Stmt {
                kind: StmtKind::Local {
                    local: tmp,
                    init: Some(if cast {
                        Expr::new(ExprKind::CheckCast(Box::new(old_read)), boxed.clone(), pos)
                    } else {
                        old_read
                    }),
                },
                pos,
            });
            tmp
        });
        let mut result = self.boxed_assign(
            boxed.clone(),
            target,
            read,
            op,
            promoted,
            field_prim,
            value,
            pos,
        );
        result.pos = operator + TextSize::from(first);
        if let Some(tmp) = old {
            stmts.push(Stmt {
                kind: StmtKind::Expr(result),
                pos,
            });
            result = Expr::new(ExprKind::Local(tmp), boxed, pos);
        }
        e.pos = if stmts.is_empty() { result.pos } else { pos };
        e.kind = if stmts.is_empty() {
            result.kind
        } else {
            ExprKind::Let {
                stmts,
                expr: Box::new(result),
            }
        };
        e.set_start(pos);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn boxed_qualified_assign(
        &self,
        boxed_ty: Type,
        target: Expr,
        op: BinaryOp,
        promoted: PrimitiveType,
        field_prim: PrimitiveType,
        value: Expr,
        pos: TextSize,
    ) -> Expr {
        let read = target.clone();
        self.boxed_assign(boxed_ty, target, read, op, promoted, field_prim, value, pos)
    }

    #[allow(clippy::too_many_arguments)]
    fn boxed_assign(
        &self,
        boxed_ty: Type,
        target: Expr,
        read: Expr,
        op: BinaryOp,
        promoted: PrimitiveType,
        field_prim: PrimitiveType,
        value: Expr,
        pos: TextSize,
    ) -> Expr {
        let unboxed = Expr::new(
            ExprKind::Unbox {
                expr: Box::new(read),
                prim: field_prim,
            },
            Type::Primitive(field_prim),
            pos,
        );
        let lhs = crate::attr::convert_prim(unboxed, field_prim, promoted);
        let binary = Expr::new(
            ExprKind::Binary {
                op,
                operand: promoted,
                lhs: Box::new(lhs),
                rhs: Box::new(value),
            },
            Type::Primitive(promoted),
            pos,
        );
        let narrowed = crate::attr::convert_prim(binary, promoted, field_prim);
        let boxed = Expr::new(
            ExprKind::Box {
                expr: Box::new(narrowed),
                prim: field_prim,
            },
            boxed_ty.clone(),
            pos,
        );
        Expr::new(
            ExprKind::Assign {
                target: Box::new(target),
                value: Box::new(boxed),
            },
            boxed_ty,
            pos,
        )
    }

    fn is_super_receiver(&self, ctx: &Ctx<'_>, r: &Expr) -> bool {
        match &r.kind {
            ExprKind::This => r.ty != self.class_type(ctx.class),
            ExprKind::OuterThis { class } => r.ty.class_id() != Some(*class),
            _ => false,
        }
    }

    fn fold_super_constant(&mut self, ctx: &Ctx<'_>, e: &mut Expr) {
        let static_constant = matches!(&e.kind, ExprKind::Seq { first, then }
            if matches!(&then.kind, ExprKind::StaticField { .. })
                && then.constant.is_some()
                && self.is_super_receiver(ctx, first));
        let instance_constant = matches!(&e.kind, ExprKind::Field { receiver, inline: Some(_), .. }
            if matches!(receiver.kind, ExprKind::OuterThis { class } if receiver.ty.class_id() != Some(class)));
        if !static_constant && !instance_constant {
            return;
        }
        let ty = e.ty.clone();
        let pos = e.pos;
        let annos = std::mem::take(&mut e.annos);
        let literal = e.literal;
        let old = std::mem::replace(&mut e.kind, ExprKind::Null);
        let mut out = match old {
            ExprKind::Seq { first, then } => {
                let mut first = *first;
                let constant = then.constant.expect("static super constant");
                let qualifier = match &first.kind {
                    ExprKind::OuterThis { class } => Some(*class),
                    _ => None,
                };
                if let Some(class) = qualifier {
                    if self.in_lambda > 0 {
                        let mut mark = first.clone();
                        let saved = std::mem::replace(&mut self.in_lambda, 0);
                        self.expr(ctx, &mut mark);
                        self.in_lambda = saved;
                        first = Expr::new(ExprKind::Const, Type::class(class), first.pos);
                    } else {
                        self.expr(ctx, &mut first);
                        first.ty = Type::class(class);
                    }
                    let ExprKind::StaticField { field, .. } = then.kind else {
                        unreachable!();
                    };
                    let mut out = Expr::new(
                        ExprKind::Field {
                            receiver: Box::new(first),
                            field,
                            named: false,
                            inline: Some(Box::new(constant.clone())),
                        },
                        ty,
                        pos,
                    );
                    out.constant = Some(constant);
                    out
                } else {
                    Expr::constant(constant, ty, pos)
                }
            }
            ExprKind::Field {
                mut receiver,
                field,
                named,
                inline,
                ..
            } => {
                let constant = *inline.expect("instance super constant");
                let qualifier = match &receiver.kind {
                    ExprKind::OuterThis { class } => Some(*class),
                    _ => None,
                };
                if let Some(class) = qualifier {
                    if self.in_lambda > 0 {
                        let mut mark = receiver.clone();
                        let saved = std::mem::replace(&mut self.in_lambda, 0);
                        self.expr(ctx, &mut mark);
                        self.in_lambda = saved;
                        *receiver = Expr::new(ExprKind::Const, Type::class(class), receiver.pos);
                    } else {
                        self.expr(ctx, &mut receiver);
                        receiver.ty = Type::class(class);
                    }
                } else {
                    self.expr(ctx, &mut receiver);
                }
                let mut out = Expr::new(
                    ExprKind::Field {
                        receiver,
                        field,
                        named,
                        inline: Some(Box::new(constant.clone())),
                    },
                    ty,
                    pos,
                );
                out.constant = Some(constant);
                out
            }
            _ => unreachable!(),
        };
        out.annos = annos;
        out.literal = literal;
        *e = out;
    }

    #[allow(clippy::too_many_arguments)]
    fn qualified_super_access(
        &mut self,
        ctx: &Ctx<'_>,
        e: &mut Expr,
        class: ClassId,
        owner: usize,
        target: MemberRef,
        kind: AccessKind,
        code: u32,
        pos: TextSize,
        mut receiver: Expr,
        value: Option<Expr>,
        static_field: bool,
    ) {
        let target = if static_field {
            MemberRef {
                owner: self.declaring_owner(&target, false),
                ..target
            }
        } else {
            target
        };
        let n = self.access_count[owner];
        self.access_count[owner] += 1;
        let name = Symbol::intern(&format!("access${n}{}{}", code / 10, code % 10));
        let slot = self.accesses.len();
        self.accesses.push(Access {
            owner,
            name,
            pos,
            code,
            descriptor: Symbol::intern(""),
            target,
            params: Vec::new(),
            ret: e.ty.clone(),
            kind,
            static_field,
        });
        let stored = |model: &Model| {
            descriptor_types(
                model,
                Some(target.owner),
                &format!("(){}", target.descriptor),
            )
            .1
        };
        let class_ty = Type::class(class);
        let mut params = Vec::new();
        let mut value_args = Vec::new();
        if !static_field {
            receiver.ty = class_ty.clone();
        }
        self.expr(ctx, &mut receiver);
        if let Some(mut v) = value {
            self.expr(ctx, &mut v);
            let ty = match kind {
                AccessKind::Compound(op, operand, long) => {
                    if long && let ExprKind::Convert { expr, .. } = v.kind {
                        v = *expr;
                    }
                    match crate::access::compound_param(op, operand, long) {
                        Type::Error => Type::class(self.model.object_class()),
                        t => t,
                    }
                }
                _ if e.ty.is_primitive() => e.ty.clone(),
                _ => stored(self.model),
            };
            if matches!(kind, AccessKind::Compound(_, Operand::String, _)) {
                v = string_value_of(self.model, v);
            } else if let (Type::Class(_), Type::Primitive(prim)) = (&ty, &v.ty) {
                let prim = *prim;
                let boxed = self
                    .model
                    .find(crate::types::box_name(prim))
                    .unwrap_or_else(|| self.model.object_class());
                let pos = v.pos;
                v = Expr::new(
                    ExprKind::Box {
                        expr: Box::new(v),
                        prim,
                    },
                    Type::class(boxed),
                    pos,
                );
            }
            params.push(ty);
            value_args.push(v);
        }
        let mut descriptor = String::from("(");
        if !static_field {
            descriptor.push_str(&format!("L{};", self.model.class_name(class)));
        }
        for p in &params {
            descriptor.push_str(p.erasure(self.model).descriptor(self.model).as_str());
        }
        descriptor.push(')');
        descriptor.push_str(target.descriptor.as_str());
        let descriptor = Symbol::intern(&descriptor);
        let ret = match kind {
            AccessKind::Compound(..) if !e.ty.is_primitive() => stored(self.model),
            _ => e.ty.clone(),
        };
        self.accesses[slot] = Access {
            owner,
            name,
            pos,
            code,
            descriptor,
            target,
            params: params.clone(),
            ret,
            kind,
            static_field,
        };
        let mut param_types = Vec::new();
        if !static_field {
            param_types.push(class_ty);
        }
        param_types.extend(params);
        let mut args = value_args;
        let seq_receiver = if static_field {
            Some(receiver)
        } else {
            args.insert(0, receiver);
            None
        };
        let call = Expr::new(
            ExprKind::Invoke {
                kind: InvokeKind::Static,
                receiver: None,
                method: MemberRef {
                    owner: class,
                    name,
                    descriptor,
                    owner_is_interface: false,
                },
                args,
                thrown: Box::new([]),
                param_types: param_types.into_boxed_slice(),
            },
            e.ty.clone(),
            pos,
        );
        if let Some(first) = seq_receiver {
            e.kind = ExprKind::Seq {
                first: Box::new(first),
                then: Box::new(call),
            };
        } else {
            e.kind = call.kind;
        }
        if !matches!(kind, AccessKind::Method) && !e.ty.is_primitive() {
            let stored = stored(self.model);
            if stored != e.ty.erasure(self.model) {
                let view = std::mem::replace(&mut e.ty, stored);
                if matches!(kind, AccessKind::Read | AccessKind::IncDec(..)) {
                    let pos = e.pos;
                    let call = std::mem::replace(e, Expr::new(ExprKind::Null, Type::Null, pos));
                    *e = Expr::new(ExprKind::CheckCast(Box::new(call)), view, pos);
                }
            }
        }
    }

    fn dead_lambda_expr(&mut self, ctx: &Ctx<'_>, e: &mut Expr) {
        match e.kind {
            ExprKind::Lambda(_) => self.expr(
                &Ctx {
                    outer_param: None,
                    ..*ctx
                },
                e,
            ),
            ExprKind::Captured { .. } if self.in_lambda > 0 => self.expr(ctx, e),
            _ => e.for_each_child_mut(&mut |child| self.dead_lambda_expr(ctx, child)),
        }
    }

    fn logical(
        &mut self,
        ctx: &Ctx<'_>,
        lhs: &mut Expr,
        rhs: &mut Expr,
        short: bool,
        constant: &mut Option<Const>,
    ) -> Option<Expr> {
        self.expr(ctx, lhs);
        let null_value = self.null_exp_value(lhs);
        let value = lhs
            .constant
            .as_ref()
            .and_then(Const::as_bool)
            .or(null_value);
        self.branch_expr(ctx, rhs, value == Some(short), false);
        let value = value.filter(|_| self.prune_dead)?;
        let this_field = names_this(lhs);
        let plain = value != short && null_value.is_none() && !this_field;
        let dead_lambda = self.lambdas_before_lower
            && value == short
            && null_value.is_none()
            && contains_lambda(rhs);
        let kept_reference =
            value != short && null_value.is_none() && !this_field && names_constant(lhs);
        if !kept_reference
            && (plain || !dead_lambda && !(self.lambdas_before_lower && self.in_lambda > 0))
        {
            let live = if value == short { lhs } else { rhs };
            return Some(std::mem::replace(
                live,
                Expr::new(ExprKind::Null, Type::Null, live.pos),
            ));
        }
        if let Some(v) = null_value {
            lhs.constant = Some(Const::Int(v as i32));
        }
        *constant = if value == short {
            lhs.constant.clone()
        } else {
            rhs.constant.clone()
        };
        None
    }

    fn null_exp_value(&self, e: &Expr) -> Option<bool> {
        if !self.prune_dead || e.constant.is_some() {
            return None;
        }
        match &e.kind {
            ExprKind::RefCompare { equal, lhs, rhs } => crate::ir::ref_exp_value(*equal, lhs, rhs),
            _ => None,
        }
    }

    fn branch_cond(&self, cond: &mut Expr, has_class: impl Fn(bool) -> bool) -> Option<bool> {
        if let Some(value) = self.null_exp_value(cond)
            && !(self.guard_dead_classes && has_class(!value))
        {
            cond.constant = Some(Const::Int(value as i32));
        }
        cond.constant.as_ref().and_then(Const::as_bool)
    }

    fn branch_expr(
        &mut self,
        ctx: &Ctx<'_>,
        e: &mut Expr,
        dead: bool,
        guard_classes: bool,
    ) -> bool {
        if !self.prune_dead
            || !dead
            || (guard_classes && self.guard_dead_classes && self.class_defs().class_def_in_expr(e))
        {
            self.expr(ctx, e);
            false
        } else {
            if !guard_classes || !self.guard_dead_classes {
                self.class_defs().any_expr(e, &mut |class| {
                    self.pruned.insert(class);
                    false
                });
            }
            if self.lambdas_before_lower {
                self.dead_lambda_expr(ctx, e);
            }
            true
        }
    }

    fn branch_stmt(&mut self, ctx: &Ctx<'_>, s: &mut Stmt, dead: bool) {
        if !self.prune_dead
            || !dead
            || (self.guard_dead_classes && self.class_defs().class_def_in_stmt(s))
        {
            self.stmt(ctx, s);
        } else {
            if !self.guard_dead_classes {
                self.class_defs().any_stmt(s, &mut |class| {
                    self.pruned.insert(class);
                    false
                });
            }
            if self.lambdas_before_lower {
                crate::walk::stmt_exprs_mut(s, &mut |e| self.dead_lambda_expr(ctx, e));
            }
        }
    }

    fn expr(&mut self, ctx: &Ctx<'_>, e: &mut Expr) {
        let lvalue = std::mem::take(&mut self.lvalue);
        if !lvalue {
            self.fold_super_constant(ctx, e);
        }
        if !lvalue
            && e.constant.is_none()
            && let Some((class, owner, target)) = self.qualified_super_field(e)
        {
            let pos = e.pos;
            let r = match std::mem::replace(&mut e.kind, ExprKind::Null) {
                ExprKind::Field { receiver, .. } => *receiver,
                _ => unreachable!(),
            };
            self.qualified_super_access(
                ctx,
                e,
                class,
                owner,
                target,
                AccessKind::Read,
                1,
                pos,
                r,
                None,
                false,
            );
            return;
        }
        if !lvalue
            && e.constant.is_none()
            && let Some((class, owner, target)) = self.qualified_super_static_field(e)
        {
            let pos = e.pos;
            let ExprKind::Seq { first, .. } = std::mem::replace(&mut e.kind, ExprKind::Null) else {
                unreachable!();
            };
            self.qualified_super_access(
                ctx,
                e,
                class,
                owner,
                target,
                AccessKind::Read,
                1,
                pos,
                *first,
                None,
                true,
            );
            return;
        }
        if !lvalue && let Some((class, owner, target)) = self.qualified_super_static_method(e) {
            let pos = e.pos;
            let ExprKind::Seq { first, then } = std::mem::replace(&mut e.kind, ExprKind::Null)
            else {
                unreachable!();
            };
            let mut then = then;
            let mut annos = std::mem::take(&mut then.annos);
            let ExprKind::Invoke {
                kind: InvokeKind::Static,
                receiver: None,
                method: _,
                mut args,
                thrown,
                param_types,
            } = then.kind
            else {
                unreachable!();
            };
            let target = MemberRef {
                owner: self.declaring_owner(&target, true),
                ..target
            };
            let n = self.access_count[owner];
            self.access_count[owner] += 1;
            let name = Symbol::intern(&format!("access${n}01"));
            let (params, ret) =
                descriptor_types(self.model, Some(target.owner), target.descriptor.as_str());
            self.accesses.push(Access {
                owner,
                name,
                pos,
                code: 1,
                descriptor: target.descriptor,
                target,
                params,
                ret,
                kind: AccessKind::Method,
                static_field: true,
            });
            let mut receiver = *first;
            self.expr(ctx, &mut receiver);
            for a in args.iter_mut() {
                self.expr(ctx, a);
            }
            let ty = e.ty.clone();
            let mut call = Expr::new(
                ExprKind::Invoke {
                    kind: InvokeKind::Static,
                    receiver: None,
                    method: MemberRef {
                        owner: class,
                        name,
                        descriptor: target.descriptor,
                        owner_is_interface: false,
                    },
                    args,
                    thrown,
                    param_types,
                },
                ty.clone(),
                pos,
            );
            annos.extend(std::mem::take(&mut e.annos));
            call.annos = annos;
            e.kind = ExprKind::Seq {
                first: Box::new(receiver),
                then: Box::new(call),
            };
            e.ty = ty;
            return;
        }
        if matches!(
            e.kind,
            ExprKind::CompoundAssign { .. } | ExprKind::IncDec { .. }
        ) {
            self.prepare_update(ctx, e);
            if self.lower_dependent_update(ctx, e) {
                return;
            }
            if !e.ty.is_primitive() && self.lower_boxed_update(ctx, e) {
                return;
            }
        }
        let boxed_write = match &e.kind {
            ExprKind::CompoundAssign {
                op,
                operand: Operand::Prim(p),
                target,
                value,
                ..
            } if !target.ty.is_primitive() && self.qualified_super_target(target).is_some() => {
                unboxed_prim(self.model, &target.ty).map(|field_prim| {
                    let target = moved_to_start(target);
                    self.boxed_qualified_assign(
                        target.ty.clone(),
                        target.clone(),
                        *op,
                        *p,
                        field_prim,
                        (**value).clone(),
                        target.pos,
                    )
                })
            }
            ExprKind::IncDec {
                target,
                increment,
                prefix: true,
                operand,
            } if !target.ty.is_primitive() && self.qualified_super_target(target).is_some() => {
                unboxed_prim(self.model, &target.ty).map(|field_prim| {
                    let promoted = crate::types::binary_promote(*operand, PrimitiveType::Int);
                    let one = crate::attr::convert_prim(
                        Expr::constant(Const::Int(1), Type::Primitive(PrimitiveType::Int), e.pos),
                        PrimitiveType::Int,
                        promoted,
                    );
                    let op = if *increment {
                        BinaryOp::Add
                    } else {
                        BinaryOp::Sub
                    };
                    let target = moved_to_start(target);
                    self.boxed_qualified_assign(
                        target.ty.clone(),
                        target.clone(),
                        op,
                        promoted,
                        field_prim,
                        one,
                        target.pos,
                    )
                })
            }
            _ => None,
        };
        if let Some(assign) = boxed_write {
            *e = assign;
            self.expr(ctx, e);
            return;
        }
        if !lvalue {
            let boxed_postfix = match &e.kind {
                ExprKind::IncDec {
                    target,
                    increment,
                    prefix: false,
                    operand,
                } if matches!(target.ty, Type::Class(_))
                    && self.qualified_super_target(target).is_some() =>
                {
                    Some((*increment, *operand, (**target).clone()))
                }
                _ => None,
            };
            if let Some((increment, operand, target)) = boxed_postfix {
                let target = moved_to_start(&target);
                let pos = target.pos;
                let boxed_ty = Type::class(
                    self.model
                        .find(crate::types::box_name(operand))
                        .unwrap_or_else(|| self.model.object_class()),
                );
                let assign_ty = target.ty.clone();
                let mut binary_read = target.clone();
                binary_read.ty = boxed_ty.clone();
                let mut assign_target = target.clone();
                assign_target.ty = boxed_ty.clone();
                let mut init_read = target;
                init_read.ty = boxed_ty.clone();
                let tmp = LocalId(self.alias_base + self.aliases.len() as u32);
                self.aliases.push(Alias {
                    frame: ctx.frame,
                    local: LocalId(u32::MAX),
                    name: Symbol::intern("tmp"),
                    ty: boxed_ty.clone(),
                    proxy: Expr::new(ExprKind::Local(tmp), boxed_ty.clone(), pos),
                });
                if self.in_lambda > 0 {
                    for extra in &mut self.lambda_extras {
                        extra.push(tmp);
                    }
                }
                let promoted = crate::types::binary_promote(operand, PrimitiveType::Int);
                let one = crate::attr::convert_prim(
                    Expr::constant(Const::Int(1), Type::Primitive(PrimitiveType::Int), pos),
                    PrimitiveType::Int,
                    promoted,
                );
                let unboxed = Expr::new(
                    ExprKind::Unbox {
                        expr: Box::new(binary_read),
                        prim: operand,
                    },
                    Type::Primitive(operand),
                    pos,
                );
                let lhs = crate::attr::convert_prim(unboxed, operand, promoted);
                let binary = Expr::new(
                    ExprKind::Binary {
                        op: if increment {
                            BinaryOp::Add
                        } else {
                            BinaryOp::Sub
                        },
                        operand: promoted,
                        lhs: Box::new(lhs),
                        rhs: Box::new(one),
                    },
                    Type::Primitive(promoted),
                    pos,
                );
                let narrowed = crate::attr::convert_prim(binary, promoted, operand);
                let value = Expr::new(
                    ExprKind::Box {
                        expr: Box::new(narrowed),
                        prim: operand,
                    },
                    boxed_ty.clone(),
                    pos,
                );
                let assign = Expr::new(
                    ExprKind::Assign {
                        target: Box::new(assign_target),
                        value: Box::new(value),
                    },
                    assign_ty,
                    pos,
                );
                *e = Expr::new(
                    ExprKind::Let {
                        stmts: vec![Stmt {
                            kind: StmtKind::Local {
                                local: tmp,
                                init: Some(init_read),
                            },
                            pos,
                        }],
                        expr: Box::new(Expr::new(
                            ExprKind::Seq {
                                first: Box::new(assign),
                                then: Box::new(Expr::new(
                                    ExprKind::Local(tmp),
                                    boxed_ty.clone(),
                                    pos,
                                )),
                            },
                            boxed_ty.clone(),
                            pos,
                        )),
                    },
                    boxed_ty,
                    pos,
                );
                self.expr(ctx, e);
                return;
            }
        }
        let write = match &e.kind {
            ExprKind::Assign { target, .. } => self
                .qualified_super_target(target)
                .map(|t| (t, AccessKind::Assign, ASSIGN_CODE + 1)),
            ExprKind::CompoundAssign {
                op,
                operand,
                target,
                value,
                ..
            } => self.qualified_super_target(target).map(|t| {
                let long = crate::access::long_count(*op, value);
                let code = crate::access::compound_code(*op, *operand, long) + 1;
                (t, AccessKind::Compound(*op, *operand, long), code)
            }),
            ExprKind::IncDec {
                target,
                increment,
                prefix,
                operand,
            } => self.qualified_super_target(target).map(|t| {
                let code = match (*prefix, *increment) {
                    (true, true) => 4,
                    (true, false) => 6,
                    (false, true) => 8,
                    (false, false) => 10,
                };
                (
                    t,
                    AccessKind::IncDec(*increment, *prefix, *operand),
                    code + 1,
                )
            }),
            _ => None,
        };
        if let Some(((class, owner, target, static_field), kind, code)) = write {
            let (target_expr, value) = match std::mem::replace(&mut e.kind, ExprKind::Null) {
                ExprKind::Assign { target, value }
                | ExprKind::CompoundAssign { target, value, .. } => (*target, Some(*value)),
                ExprKind::IncDec { target, .. } => (*target, None),
                _ => unreachable!(),
            };
            let pos = target_expr.pos;
            let r = match target_expr.kind {
                ExprKind::Field { receiver, .. } => *receiver,
                ExprKind::Seq { first, .. } => *first,
                _ => unreachable!(),
            };
            self.qualified_super_access(
                ctx,
                e,
                class,
                owner,
                target,
                kind,
                code,
                pos,
                r,
                value,
                static_field,
            );
            e.pos = pos;
            return;
        }
        if let ExprKind::Invoke {
            kind: InvokeKind::Special,
            receiver: Some(r),
            method,
            ..
        } = &e.kind
            && method.name.as_str() != "<init>"
            && let ExprKind::OuterThis { class } = r.kind
            && method.owner != class
            && let Some(&owner) = self.index.get(&class)
        {
            let pos = e.pos;
            let target = *method;
            let name = {
                let n = self.access_count[owner];
                self.access_count[owner] += 1;
                let name = Symbol::intern(&format!("access${n}01"));
                let (params, ret) =
                    descriptor_types(self.model, Some(target.owner), target.descriptor.as_str());
                let d = target.descriptor.as_str();
                let descriptor =
                    Symbol::intern(&format!("(L{};{}", self.model.class_name(class), &d[1..]));
                self.accesses.push(Access {
                    owner,
                    name,
                    pos,
                    code: 1,
                    descriptor,
                    target,
                    params,
                    ret,
                    kind: AccessKind::Method,
                    static_field: false,
                });
                name
            };
            let descriptor = self
                .accesses
                .iter()
                .find(|a| a.name == name && a.owner == owner)
                .map(|a| a.descriptor)
                .unwrap_or(target.descriptor);
            if let ExprKind::Invoke {
                kind,
                receiver,
                method,
                args,
                param_types,
                ..
            } = &mut e.kind
            {
                let recv = receiver.take().map(|b| *b);
                if let Some(mut r) = recv {
                    self.expr(ctx, &mut r);
                    let mut pts = vec![r.ty.clone()];
                    pts.extend(param_types.iter().cloned());
                    *param_types = pts.into_boxed_slice();
                    args.insert(0, r);
                }
                for a in args.iter_mut().skip(1) {
                    self.expr(ctx, a);
                }
                *kind = InvokeKind::Static;
                *method = MemberRef {
                    owner: class,
                    name,
                    descriptor,
                    owner_is_interface: false,
                };
            }
            return;
        }
        if e.constant.is_some()
            && let ExprKind::Field { receiver, .. } = &mut e.kind
            && matches!(receiver.kind, ExprKind::OuterThis { .. })
        {
            if self.prologue && self.in_lambda > 0 && !self.lambdas_after_lower() {
                self.expr(ctx, receiver);
            }
            return;
        }
        match &mut e.kind {
            ExprKind::OuterThis { class } => {
                let class = *class;
                let mut r = self.outer_this(ctx, class, e.pos);
                r.ty = e.ty.clone();
                r.set_start(e.start());
                *e = r;
                return;
            }
            ExprKind::Captured { frame, local, name } => {
                if e.constant.is_some() {
                    return;
                }
                let (frame, local, name) = (*frame, *local, *name);
                if self.in_lambda > 0 && frame != ctx.frame {
                    *e = self.lambda_alias(ctx, frame, local, name, &e.ty, e.pos);
                    return;
                }
                let constant = e.constant.take();
                let mut r = self.captured(ctx, frame, local, &e.ty, e.pos);
                r.constant = constant;
                r.set_start(e.start());
                *e = r;
                return;
            }
            _ => {}
        }
        match &mut e.kind {
            ExprKind::Field { receiver: a, .. }
            | ExprKind::ArrayLength(a)
            | ExprKind::Unary { operand: a, .. }
            | ExprKind::Not(a)
            | ExprKind::Convert { expr: a, .. }
            | ExprKind::Box { expr: a, .. }
            | ExprKind::InstanceOf { expr: a, .. }
            | ExprKind::NullCheck(a)
            | ExprKind::SelectorCheck(a) => self.expr(ctx, a),
            ExprKind::Unbox { expr: a, .. } => {
                let boxed = a.ty.clone();
                self.expr(ctx, a);
                if matches!(a.ty, Type::Null) && !matches!(boxed, Type::Null) {
                    let pos = a.pos;
                    let null = std::mem::replace(&mut **a, Expr::error(pos));
                    **a = Expr::new(ExprKind::CheckCast(Box::new(null)), boxed, pos);
                }
            }
            ExprKind::CheckCast(a) => {
                let update = e.literal && crate::access::updates_in_place(a);
                let null = matches!(a.ty, Type::Null);
                let inserted = e.pos == a.pos;
                self.expr(ctx, a);
                if update {
                    if inserted {
                        e.pos = a.pos;
                    }
                    e.literal = crate::access::widens(self.model, &a.ty, &e.ty);
                }
                if !null
                    && matches!(a.ty, Type::Null)
                    && e.ty.class_id() != Some(self.model.object_class())
                {
                    e.literal = false;
                }
            }
            ExprKind::CondAnd(a, b) => {
                if let Some(result) = self.logical(ctx, a, b, false, &mut e.constant) {
                    *e = result;
                }
            }
            ExprKind::CondOr(a, b) => {
                if let Some(result) = self.logical(ctx, a, b, true, &mut e.constant) {
                    *e = result;
                }
            }
            ExprKind::RefCompare { lhs, rhs, .. } => {
                self.expr(ctx, lhs);
                self.expr(ctx, rhs);
            }
            ExprKind::ArrayElement { array: a, index: b }
            | ExprKind::Binary { lhs: a, rhs: b, .. }
            | ExprKind::Seq { first: a, then: b } => {
                self.expr(ctx, a);
                self.expr(ctx, b);
            }
            ExprKind::Assign {
                target: a,
                value: b,
            }
            | ExprKind::CompoundAssign {
                target: a,
                value: b,
                ..
            } => {
                self.lvalue = true;
                self.expr(ctx, a);
                self.expr(ctx, b);
            }
            ExprKind::IncDec { target, .. } => {
                self.lvalue = true;
                self.expr(ctx, target)
            }
            ExprKind::Invoke {
                receiver,
                args,
                method,
                param_types,
                ..
            } => {
                let constructor_call = method.name.as_str() == "<init>";
                let enclosing = self.in_constructor_call;
                self.in_constructor_call |= constructor_call;
                if let Some(r) = receiver {
                    self.expr(ctx, r);
                }
                for a in args.iter_mut() {
                    self.expr(ctx, a);
                }
                self.in_constructor_call = enclosing;
                if constructor_call {
                    let extra = self.captured_args(ctx, method.owner, e.pos);
                    if !extra.is_empty() {
                        let types: Vec<Type> = extra.iter().map(|x| x.ty.clone()).collect();
                        method.descriptor = patch_descriptor(method.descriptor, &types, self.model);
                        let mut pts = param_types.to_vec();
                        pts.extend(types);
                        *param_types = pts.into_boxed_slice();
                        args.extend(extra);
                    }
                }
            }
            ExprKind::New {
                class,
                ctor,
                args,
                param_types,
                ..
            } => {
                for a in args.iter_mut() {
                    self.expr(ctx, a);
                }
                let extra = self.captured_args(ctx, *class, e.pos);
                if !extra.is_empty() {
                    let types: Vec<Type> = extra.iter().map(|x| x.ty.clone()).collect();
                    ctor.descriptor = patch_descriptor(ctor.descriptor, &types, self.model);
                    let mut pts = param_types.to_vec();
                    pts.extend(types);
                    *param_types = pts.into_boxed_slice();
                    args.extend(extra);
                }
            }
            ExprKind::NewArray { dims: list }
            | ExprKind::ArrayLiteral { elements: list }
            | ExprKind::StringConcat(list) => {
                for a in list.iter_mut() {
                    self.expr(ctx, a);
                }
            }
            ExprKind::Bootstrap(call) => {
                for a in call.args.iter_mut() {
                    self.expr(ctx, a);
                }
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                self.expr(ctx, cond);
                let branched = self.branch_cond(cond, |side| {
                    let dropped: &Expr = if side { then } else { otherwise };
                    self.class_defs().class_def_in_expr(dropped)
                });
                if let Some(value) = branched
                    && e.constant.is_none()
                {
                    let kept = if value { &mut *then } else { &mut *otherwise };
                    if kept.constant.is_some() {
                        kept.forget_literal();
                    }
                }
                let skip_then = self.branch_expr(ctx, then, branched == Some(false), true);
                let skip_else = self.branch_expr(ctx, otherwise, branched == Some(true), true);
                let foldable = match &e.ty {
                    Type::Primitive(_) => true,
                    Type::Class(c) => self.model.class_name(c.class).as_str() == "java/lang/String",
                    _ => false,
                };
                if skip_then && matches!(otherwise.ty, Type::Null)
                    || skip_else && matches!(then.ty, Type::Null)
                {
                    e.ty = Type::Null;
                } else if let Some(kept) = match (skip_then, skip_else) {
                    (true, _) => Some(&mut *otherwise),
                    (_, true) => Some(&mut *then),
                    _ => None,
                } && matches!(e.ty, Type::Array(_))
                    && kept.ty != e.ty
                {
                    let pos = kept.pos;
                    let value = std::mem::replace(&mut **kept, Expr::error(pos));
                    **kept = Expr::new(ExprKind::CheckCast(Box::new(value)), e.ty.clone(), pos);
                } else if (skip_then || skip_else) && foldable {
                    e.constant = coerced_constant(if skip_then { otherwise } else { then });
                }
            }
            ExprKind::Lambda(l) => {
                self.in_lambda += 1;
                self.lambda_extras.push(Vec::new());
                let enclosing = std::mem::replace(&mut self.lambda_locals, l.locals);
                self.stmts(ctx, &mut l.body.stmts);
                self.lambda_locals = enclosing;
                if let Some(extra) = self.lambda_extras.pop()
                    && !extra.is_empty()
                {
                    l.extra.extend(extra);
                }
                self.in_lambda -= 1;
            }
            ExprKind::MethodRef(m) => {
                if let Some(r) = &mut m.receiver {
                    self.expr(ctx, r);
                }
            }
            ExprKind::Indy(i) => {
                for a in i.args.iter_mut() {
                    self.expr(ctx, a);
                }
            }
            ExprKind::Switch(sw) => self.switch(ctx, sw),
            ExprKind::Let { stmts, expr } => {
                self.stmts(ctx, stmts);
                self.expr(ctx, expr);
            }
            ExprKind::PatternTest { expr, .. } => self.expr(ctx, expr),
            _ => {}
        }
    }

    fn switch(&mut self, ctx: &Ctx<'_>, sw: &mut SwitchStmt) {
        self.expr(ctx, &mut sw.selector);
        for c in sw.cases.iter_mut() {
            for e in c.label_exprs.iter_mut() {
                self.expr(ctx, e);
            }
            if !self.lambdas_before_lower {
                c.label_exprs.clear();
            }
            if let Some(g) = &mut c.guard {
                self.expr(ctx, g);
            }
            self.stmts(ctx, &mut c.stmts);
        }
    }

    fn stmts(&mut self, ctx: &Ctx<'_>, stmts: &mut [Stmt]) {
        for s in stmts {
            self.stmt(ctx, s);
        }
    }

    fn stmt(&mut self, ctx: &Ctx<'_>, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Expr(e) | StmtKind::Throw(e) => self.expr(ctx, e),
            StmtKind::Local { init, .. } => {
                if let Some(e) = init {
                    self.expr(ctx, e);
                }
            }
            StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => {
                self.stmts(ctx, &mut b.stmts)
            }
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.expr(ctx, cond);
                let branched = self.branch_cond(cond, |side| {
                    let dropped: Option<&Stmt> = match side {
                        true => Some(then),
                        false => otherwise.as_deref(),
                    };
                    dropped.is_some_and(|d| self.class_defs().class_def_in_stmt(d))
                });
                self.branch_stmt(ctx, then, branched == Some(false));
                if let Some(o) = otherwise {
                    self.branch_stmt(ctx, o, branched == Some(true));
                }
            }
            StmtKind::While { cond, body, .. } => {
                self.expr(ctx, cond);
                self.stmt(ctx, body);
            }
            StmtKind::DoWhile { cond, body, .. } => {
                self.stmt(ctx, body);
                self.expr(ctx, cond);
            }
            StmtKind::For {
                init,
                cond,
                update,
                body,
                ..
            } => {
                self.stmts(ctx, init);
                if let Some(c) = cond {
                    self.expr(ctx, c);
                }
                self.stmt(ctx, body);
                self.stmts(ctx, update);
            }
            StmtKind::ForEachArray { array, body, .. } => {
                self.expr(ctx, array);
                self.stmt(ctx, body);
            }
            StmtKind::Labeled { body, .. } => self.stmt(ctx, body),
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    self.expr(ctx, e);
                }
            }
            StmtKind::Try(t) => {
                for r in t.resources.iter_mut() {
                    self.expr(ctx, &mut r.init);
                }
                self.stmts(ctx, &mut t.body.stmts);
                for c in t.catches.iter_mut() {
                    self.stmts(ctx, &mut c.body.stmts);
                }
                if let Some(f) = &mut t.finalizer {
                    self.stmts(ctx, &mut f.stmts);
                }
            }
            StmtKind::Switch(sw) => self.switch(ctx, sw),
            StmtKind::Yield { value, .. } => self.expr(ctx, value),
            StmtKind::Synchronized { lock, body, .. } => {
                self.expr(ctx, lock);
                self.stmts(ctx, &mut body.stmts);
            }
            StmtKind::Assert { cond, detail, .. } => {
                self.expr(ctx, cond);
                if self.prune_dead && lowered_bool(cond) == Some(true) {
                    cond.constant = Some(Const::Int(1));
                }
                if let Some(d) = detail {
                    self.expr(ctx, d);
                }
            }
            StmtKind::LocalClass { .. }
            | StmtKind::Break(_)
            | StmtKind::Continue(_)
            | StmtKind::Empty => {}
        }
    }
}

type CtorParams = Vec<(usize, Option<LocalId>, Vec<(u32, LocalId, LocalId)>)>;

fn names_this(e: &Expr) -> bool {
    let mut found = matches!(e.kind, ExprKind::This);
    e.for_each_child(&mut |c| found |= names_this(c));
    found
}

fn names_constant(e: &Expr) -> bool {
    if matches!(
        e.kind,
        ExprKind::StaticField { .. } | ExprKind::Field { .. }
    ) && e.constant.is_some()
    {
        return true;
    }
    let mut found = false;
    e.for_each_child(&mut |c| found |= names_constant(c));
    found
}

fn coerced_constant(e: &Expr) -> Option<Const> {
    match (&e.constant, &e.kind) {
        (Some(value), _) => Some(value.clone()),
        (None, ExprKind::Convert { expr, to, .. }) if e.literal => {
            crate::constfold::convert(expr.constant.as_ref()?, *to)
        }
        _ => None,
    }
}

pub fn is_super_call(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Expr(e) => matches!(&e.kind,
            ExprKind::Invoke { kind: InvokeKind::Special, method, .. }
                if method.name.as_str() == "<init>"),
        StmtKind::Block(b) => b.stmts.last().is_some_and(is_super_call),
        _ => false,
    }
}

fn outer_this_name(
    units: &[ClassUnit],
    instance_outer: &[Option<usize>],
    lexical_outer: &[Option<usize>],
    c: usize,
) -> Symbol {
    let mut level = 0;
    let mut cur = instance_outer[c];
    while let Some(o) = cur {
        if !units[o].nest.has_enclosing_type {
            break;
        }
        level += 1;
        cur = lexical_outer[o];
    }
    let mut name = format!("this${level}");
    while units[c].fields.iter().any(|f| f.name.as_str() == name) {
        name.push('$');
    }
    Symbol::intern(&name)
}

fn has_outer_instance(
    units: &[ClassUnit],
    index: &FxHashMap<ClassId, usize>,
    class: ClassId,
) -> bool {
    index
        .get(&class)
        .is_some_and(|&d| units[d].nest.has_outer_this)
}

fn legacy_trigger(
    model: &Model,
    units: &[ClassUnit],
    index: &FxHashMap<ClassId, usize>,
    outer: &[Option<usize>],
    c: usize,
) -> Option<TextSize> {
    let within = |mut a: usize| loop {
        if a == c {
            return true;
        }
        match outer[a] {
            Some(o) => a = o,
            None => return false,
        }
    };
    let enclosing = |owner: ClassId| {
        let mut cur = Some(c);
        while let Some(i) = cur {
            if units[i].class == owner {
                return true;
            }
            cur = outer[i];
        }
        false
    };
    let mut first: Option<TextSize> = None;
    let sup_outer = model
        .complete(units[c].class)
        .ok()
        .and_then(|info| info.superclass.as_ref().and_then(|t| t.class_id()))
        .is_some_and(|s| has_outer_instance(units, index, s));
    if sup_outer {
        first = Some(units[c].decl_pos);
    }
    for (u, unit) in units.iter().enumerate() {
        if !within(u) {
            continue;
        }
        walk_unit(unit, &mut |e, _| {
            let hit = match &e.kind {
                ExprKind::Local(_)
                | ExprKind::Captured { .. }
                | ExprKind::This
                | ExprKind::OuterThis { .. } => true,
                ExprKind::StaticField { named, .. } => *named,
                ExprKind::Invoke {
                    receiver: None,
                    method,
                    ..
                } => enclosing(method.owner),
                ExprKind::New { class, .. } => has_outer_instance(units, index, *class),
                _ => false,
            };
            if hit && first.is_none_or(|p| e.pos < p) {
                first = Some(e.pos);
            }
        });
    }
    first
}

enum Legacy {
    Capture(TextSize, Free),
    Outer,
}

fn legacy_outer_this(
    model: &Model,
    units: &[ClassUnit],
    index: &FxHashMap<ClassId, usize>,
    outer: &[Option<usize>],
    instance_outer: &[Option<usize>],
    c: usize,
) -> Option<Legacy> {
    let anonymous = model
        .complete(units[c].class)
        .is_ok_and(|info| matches!(info.nesting, merapi_model::Nesting::Anonymous { .. }));
    if !units[c].nest.local || !anonymous {
        return None;
    }
    let k = outer[c]?;
    let target = instance_outer[k]?;
    if !units[k].nest.has_outer_this {
        return None;
    }
    let at = units[c].decl_pos;
    let ctor = units[k].methods.iter().find(|m| {
        matches!(m.kind, MethodKind::Constructor { .. })
            && m.body.as_ref().is_some_and(|b| m.pos <= at && at <= b.end)
    })?;
    let mut in_lambda = false;
    crate::nested::walk_stmts(&ctor.body.as_ref()?.stmts, &mut |e, _| {
        if let ExprKind::Lambda(l) = &e.kind
            && e.pos <= at
            && at <= l.body.end
        {
            in_lambda = true;
        }
    });
    if in_lambda {
        return None;
    }
    let pos = legacy_trigger(model, units, index, outer, c)?;
    if units[c].nest.has_outer_this && instance_outer[c] == Some(target) {
        return Some(Legacy::Outer);
    }
    Some(Legacy::Capture(
        pos,
        Free {
            frame: ctor.frame,
            local: LocalId(ctor.locals.len() as u32),
            name: outer_this_name(units, instance_outer, outer, k),
            ty: Type::class(units[target].class),
        },
    ))
}

fn serializable(model: &Model, class: ClassId) -> bool {
    model
        .find("java/io/Serializable")
        .is_some_and(|s| model.is_subclass(class, s).unwrap_or(false))
}

fn moved_to_start(target: &Expr) -> Expr {
    let mut target = target.clone();
    let start = target.start();
    target.pos = start;
    target.set_start(start);
    target
}

pub(crate) const GUARDED_CLASSES_SINCE: u32 = 22;

pub fn lower_nest(
    model: &Model,
    units: &mut Vec<ClassUnit>,
    major_version: u16,
    javac: u32,
    ecj: bool,
) {
    let legacy = javac < 22 && !ecj;
    let index: FxHashMap<ClassId, usize> = units
        .iter()
        .enumerate()
        .map(|(i, u)| (u.class, i))
        .collect();
    let outer: Vec<Option<usize>> = units
        .iter()
        .map(|u| u.nest.outer.and_then(|o| index.get(&o).copied()))
        .collect();
    let instance_outer: Vec<Option<usize>> = units
        .iter()
        .map(|u| u.nest.instance_outer.and_then(|o| index.get(&o).copied()))
        .collect();
    let mut frame_owner = FxHashMap::default();
    for (i, u) in units.iter().enumerate() {
        for m in &u.methods {
            frame_owner.insert(m.frame, i);
        }
        for init in &u.initializers {
            match init {
                Initializer::Block { frame, .. } | Initializer::Field { frame, .. } => {
                    frame_owner.insert(*frame, i);
                }
            }
        }
    }
    let mut legacy_capture = vec![None; units.len()];
    let mut legacy_outer = vec![false; units.len()];
    if legacy {
        for c in 0..units.len() {
            match legacy_outer_this(model, units, &index, &outer, &instance_outer, c) {
                Some(Legacy::Capture(pos, f)) => legacy_capture[c] = Some((pos, f)),
                Some(Legacy::Outer) => legacy_outer[c] = true,
                None => {}
            }
        }
    }
    let mut nest = Nest {
        index: index.clone(),
        outer: outer.clone(),
        frame_owner,
        free: vec![None; units.len()],
        visiting: FxHashSet::default(),
        legacy: legacy_capture,
        through_outer: (javac < crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE && !ecj).then(
            || {
                (0..units.len())
                    .map(|c| instance_outer[c].filter(|_| units[c].nest.has_outer_this))
                    .collect()
            },
        ),
    };
    let mut captured: Vec<Vec<CapturedVar>> = Vec::with_capacity(units.len());
    for c in 0..units.len() {
        let frees = if units[c].nest.local {
            nest.free_vars(units, c)
        } else {
            Vec::new()
        };
        let mut names: FxHashSet<Symbol> = FxHashSet::default();
        let mut vars = Vec::new();
        for f in frees.into_iter().rev() {
            let mut i = 0;
            let name = loop {
                let n = if i == 0 {
                    format!("val${}", f.name)
                } else {
                    format!("val${}${i}", f.name)
                };
                i += 1;
                if names.insert(Symbol::intern(&n)) {
                    break Symbol::intern(&n);
                }
            };
            let ty = erase(model, &f.ty);
            vars.push(CapturedVar {
                frame: f.frame,
                local: f.local,
                var: f.name,
                name,
                field: MemberRef {
                    owner: units[c].class,
                    name,
                    descriptor: Symbol::intern(&ty.descriptor(model)),
                    owner_is_interface: false,
                },
                ty,
            });
        }
        vars.reverse();
        captured.push(vars);
    }
    let outer_this: Vec<Option<MemberRef>> = (0..units.len())
        .map(|c| {
            let o = instance_outer[c]?;
            if !units[c].nest.has_outer_this {
                return None;
            }
            let name = match outer[c] {
                Some(k) if legacy_outer[c] => Symbol::intern(&format!(
                    "val${}",
                    outer_this_name(units, &instance_outer, &outer, k)
                )),
                _ => outer_this_name(units, &instance_outer, &outer, c),
            };
            Some(MemberRef {
                owner: units[c].class,
                name,
                descriptor: Symbol::intern(&format!("L{};", units[o].name)),
                owner_is_interface: false,
            })
        })
        .collect();
    let mut rw = Rewriter {
        in_lambda: 0,
        in_constructor_call: false,
        lambda_locals: (0, 0),
        lambda_extras: Vec::new(),
        alias_base: 0,
        aliases: Vec::new(),
        accesses: Vec::new(),
        moved_updates: Vec::new(),
        access_count: vec![0; units.len()],
        lvalue: false,
        model,
        index,
        outer: instance_outer.clone(),
        classes: units.iter().map(|u| u.class).collect(),
        outer_this,
        used: vec![false; units.len()],
        captured,
        ctor_extra: vec![Vec::new(); units.len()],
        pruned: units
            .iter()
            .flat_map(|u| u.label_classes.iter().copied())
            .collect(),
        prune_dead: !ecj,
        reads_target_first: ecj,
        guard_dead_classes: javac >= GUARDED_CLASSES_SINCE,
        lambdas_before_lower: !ecj && javac < crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE,
        prologue: false,
    };
    let mut ctor_params: Vec<CtorParams> = vec![Vec::new(); units.len()];
    let mut extended = Vec::new();
    for c in 0..units.len() {
        let has_outer = rw.outer_this[c].is_some();
        let caps = rw.captured[c].clone();
        for (mi, m) in units[c].methods.iter_mut().enumerate() {
            if !matches!(m.kind, MethodKind::Constructor { .. }) || (!has_outer && caps.is_empty())
            {
                continue;
            }
            let outer_param = if has_outer {
                let o = instance_outer[c]
                    .map(|o| Type::class(rw.classes[o]))
                    .unwrap_or(Type::Error);
                let id = LocalId(m.locals.len() as u32);
                m.locals.push(LocalVar {
                    name: rw.outer_this[c]
                        .map(|f| Symbol::intern(f.name.as_str().trim_end_matches('$')))
                        .unwrap_or_else(|| Symbol::intern("this$0")),
                    ty: o,
                    pos: m.pos,
                    synthetic: true,
                    is_final: true,
                    constant: false,
                    kind: VarKind::Param,
                    annos: Vec::new(),
                    decl_annos: Vec::new(),
                });
                m.params.insert(0, id);
                Some(id)
            } else {
                None
            };
            let mut cps = Vec::new();
            for v in &caps {
                let id = LocalId(m.locals.len() as u32);
                m.locals.push(LocalVar {
                    name: v.name,
                    ty: v.ty.clone(),
                    pos: m.pos,
                    synthetic: true,
                    is_final: true,
                    constant: false,
                    kind: VarKind::Param,
                    annos: Vec::new(),
                    decl_annos: Vec::new(),
                });
                m.params.push(id);
                cps.push((v.frame, v.local, id));
            }
            ctor_params[c].push((mi, outer_param, cps));
        }
        rw.ctor_extra[c] = caps.iter().map(|v| v.ty.clone()).collect();
    }
    for c in 0..units.len() {
        let unit = &units[c];
        if !rw.pruned.is_empty() {
            if unit.nest.outer.is_some_and(|o| rw.pruned.contains(&o)) {
                rw.pruned.insert(unit.class);
            }
            if rw.pruned.contains(&unit.class) {
                continue;
            }
        }
        let decl_pos = unit.decl_pos;
        let mut initializers = std::mem::take(&mut units[c].initializers);
        let mut methods = std::mem::take(&mut units[c].methods);
        let mut proxies = Vec::new();
        for (ii, init) in initializers.iter_mut().enumerate() {
            let (frame, locals) = match init {
                Initializer::Field { frame, locals, .. }
                | Initializer::Block { frame, locals, .. } => (*frame, std::mem::take(locals)),
            };
            let ctx = Ctx {
                class: c,
                frame,
                outer_param: None,
                captured_params: &[],
                locals: &locals,
                units,
            };
            rw.alias_base = locals.len() as u32;
            rw.aliases.clear();
            match init {
                Initializer::Field { value, .. } => rw.expr(&ctx, value),
                Initializer::Block { body, .. } => rw.stmts(&ctx, &mut body.stmts),
            }
            let kept = locals;
            let locals = match init {
                Initializer::Field { locals, .. } | Initializer::Block { locals, .. } => locals,
            };
            *locals = kept;
            for a in std::mem::take(&mut rw.aliases) {
                let id = LocalId(locals.len() as u32);
                locals.push(LocalVar {
                    name: a.name,
                    ty: a.ty,
                    pos: decl_pos,
                    synthetic: true,
                    is_final: a.frame != OUTER_FRAME && a.local != LocalId(u32::MAX),
                    constant: false,
                    kind: VarKind::Local,
                    annos: Vec::new(),
                    decl_annos: Vec::new(),
                });
                proxies.push((usize::MAX - ii, id, a.proxy));
            }
        }
        for (mi, m) in methods.iter_mut().enumerate() {
            let found = ctor_params[c].iter().find(|(i, _, _)| *i == mi);
            let (outer_param, cps): (Option<LocalId>, &[(u32, LocalId, LocalId)]) = match found {
                Some((_, o, cps)) => (*o, cps.as_slice()),
                None => (None, &[]),
            };
            let ctx = Ctx {
                class: c,
                frame: m.frame,
                outer_param,
                captured_params: cps,
                locals: &m.locals,
                units,
            };
            rw.alias_base = m.locals.len() as u32;
            rw.aliases.clear();
            if let Some(body) = &mut m.body {
                if legacy && !cps.is_empty() && !body.stmts.is_empty() {
                    let (call, rest) = body.stmts.split_at_mut(1);
                    rw.prologue = true;
                    rw.stmts(&ctx, call);
                    rw.prologue = false;
                    let ctx = Ctx {
                        captured_params: &[],
                        ..ctx
                    };
                    rw.stmts(&ctx, rest);
                } else {
                    let early = prologue_len(&body.stmts);
                    let (early, rest) = body.stmts.split_at_mut(early);
                    rw.prologue = true;
                    rw.stmts(&ctx, early);
                    rw.prologue = false;
                    rw.stmts(&ctx, rest);
                }
            }
            for a in std::mem::take(&mut rw.aliases) {
                let id = LocalId(m.locals.len() as u32);
                m.locals.push(LocalVar {
                    name: a.name,
                    ty: a.ty,
                    pos: m.pos,
                    synthetic: true,
                    is_final: a.frame != OUTER_FRAME && a.local != LocalId(u32::MAX),
                    constant: false,
                    kind: VarKind::Local,
                    annos: Vec::new(),
                    decl_annos: Vec::new(),
                });
                proxies.push((mi, id, a.proxy));
            }
        }
        let unit = &mut units[c];
        unit.initializers = initializers;
        unit.methods = methods;
        unit.nest.lambda_proxies.extend(proxies);
    }
    let optimize = major_version >= 62;
    let null_check = major_version >= 69;
    for c in 0..units.len() {
        let caps = rw.captured[c].clone();
        let outer_field = rw.outer_this[c];
        let value_class = units[c].flags.contains(Flags::VALUE_CLASS);
        let stores_outer = outer_field.is_some()
            && (!optimize
                || rw.used[c]
                || legacy_outer[c]
                || serializable(model, units[c].class)
                || value_class);
        let strict = if value_class { Flags::STRICT.0 } else { 0 };
        let synthetic_outer = legacy_outer[c]
            || (units[c].flags.contains(Flags::PRIVATE)
                && model.complete(units[c].class).is_ok_and(|info| {
                    matches!(info.nesting, merapi_model::Nesting::Member { .. })
                }));
        let unit = &mut units[c];
        for v in &caps {
            unit.fields.push(FieldUnit {
                name: v.name,
                descriptor: v.field.descriptor,
                flags: Flags(Flags::FINAL.0 | Flags::SYNTHETIC.0 | strict),
                constant: None,
                ty: v.ty.clone(),
                has_init: false,
                pos: unit.decl_pos,
                signature: None,
            });
        }
        if let (true, Some(f)) = (stores_outer, outer_field) {
            unit.fields.push(FieldUnit {
                name: f.name,
                descriptor: f.descriptor,
                flags: Flags(Flags::FINAL.0 | Flags::SYNTHETIC.0 | strict),
                constant: None,
                ty: Type::class(rw.classes[instance_outer[c].unwrap_or(c)]),
                has_init: false,
                pos: unit.decl_pos,
                signature: None,
            });
        }
        unit.nest.outer_this = outer_field.filter(|_| stores_outer);
        unit.nest.outer_this_used = rw.used[c];
        unit.nest.captured = caps.clone();
        let this_ty = Type::class(unit.class);
        for (mi, outer_param, cps) in ctor_params[c].clone() {
            let m = &mut unit.methods[mi];
            let declared = m.descriptor;
            let extra: Vec<Type> = caps.iter().map(|v| v.ty.clone()).collect();
            m.descriptor = patch_descriptor(m.descriptor, &extra, model);
            if m.descriptor != declared {
                extended.push(((unit.class, m.name, declared), m.descriptor));
            }
            if !extra.is_empty() && m.signature.is_none() && !unit.nest.anon_ctor {
                let d = declared.as_str();
                let sig = match (outer_param, d.find(';')) {
                    (Some(_), Some(semi)) if d.starts_with("(L") => format!("({}", &d[semi + 1..]),
                    _ => d.to_string(),
                };
                m.signature = Some(Symbol::intern(&sig));
            }
            if let Some(o) = outer_param {
                m.locals[o.index()].synthetic = synthetic_outer;
                let outer_flag = if synthetic_outer {
                    Flags::SYNTHETIC.0
                } else {
                    Flags::MANDATED.0
                };
                let mut flags = vec![(Flags::FINAL.0 | outer_flag) as u16];
                let declared_count = m.params.len() - 1 - cps.len();
                for &p in &m.params[1..1 + declared_count] {
                    let f = if m.locals[p.index()].is_final {
                        Flags::FINAL.0
                    } else {
                        0
                    };
                    flags.push(f as u16);
                }
                for _ in &cps {
                    flags.push((Flags::FINAL.0 | Flags::SYNTHETIC.0) as u16);
                }
                if !legacy_outer[c] {
                    m.param_flags = flags;
                }
            }
            let calls_this = matches!(
                m.kind,
                MethodKind::Constructor {
                    calls_this: true,
                    ..
                }
            );
            if calls_this {
                continue;
            }
            let Some(body) = &mut m.body else {
                continue;
            };
            if body.stmts.is_empty() {
                continue;
            }
            let pos = m.body_pos;
            let this = || Expr::new(ExprKind::This, this_ty.clone(), pos);
            let mut pre = Vec::new();
            for ((_, _, p), v) in cps.iter().zip(&caps) {
                pre.push(Stmt {
                    kind: StmtKind::Expr(Expr::new(
                        ExprKind::Assign {
                            target: Box::new(Expr::new(
                                ExprKind::Field {
                                    receiver: Box::new(this()),
                                    field: v.field,
                                    named: false,
                                    inline: None,
                                },
                                v.ty.clone(),
                                pos,
                            )),
                            value: Box::new(Expr::new(ExprKind::Local(*p), v.ty.clone(), pos)),
                        },
                        v.ty.clone(),
                        pos,
                    )),
                    pos,
                });
            }
            let captured_stores = pre.len();
            if let (Some(p), Some(f)) = (outer_param, outer_field) {
                let oty = Type::class(rw.classes[instance_outer[c].unwrap_or(c)]);
                let mut value = Expr::new(ExprKind::Local(p), oty.clone(), pos);
                if null_check {
                    value = Expr::new(ExprKind::NullCheck(Box::new(value)), oty.clone(), pos);
                }
                if stores_outer {
                    pre.push(Stmt {
                        kind: StmtKind::Expr(Expr::new(
                            ExprKind::Assign {
                                target: Box::new(Expr::new(
                                    ExprKind::Field {
                                        receiver: Box::new(this()),
                                        field: f,
                                        named: false,
                                        inline: None,
                                    },
                                    oty.clone(),
                                    pos,
                                )),
                                value: Box::new(value),
                            },
                            oty,
                            pos,
                        )),
                        pos,
                    });
                } else if null_check {
                    pre.push(Stmt {
                        kind: StmtKind::Expr(value),
                        pos,
                    });
                }
            }
            if legacy && pre.len() > captured_stores {
                let outer_stores = pre.len() - captured_stores;
                pre.rotate_right(outer_stores);
            }
            if pre.is_empty() {
                continue;
            }
            let at = body.stmts.iter().position(is_super_call).unwrap_or(0);
            let first = body.stmts.remove(at);
            pre.push(first);
            body.stmts.insert(
                at,
                Stmt {
                    kind: StmtKind::Block(Block {
                        stmts: pre,
                        end: pos,
                    }),
                    pos,
                },
            );
        }
    }
    for unit in units.iter_mut() {
        if let Some((class, Some((name, descriptor)))) = &mut unit.nest.enclosing_method
            && let Some((_, patched)) = extended
                .iter()
                .find(|(ctor, _)| *ctor == (*class, *name, *descriptor))
        {
            *descriptor = *patched;
        }
    }
    let _ = rw.ctor_extra;
    if let Some(unit) = units.first_mut() {
        unit.moved_updates = std::mem::take(&mut rw.moved_updates);
    }
    for a in std::mem::take(&mut rw.accesses) {
        let unit = &mut units[a.owner];
        let pos = unit.decl_pos;
        let owner_ty = Type::class(unit.class);
        let static_field = a.static_field;
        let throws = match a.kind {
            AccessKind::Method => crate::access::declared_throws(model, &a.target),
            _ => Vec::new(),
        };
        let mut locals = Vec::new();
        if !static_field {
            locals.push(LocalVar {
                name: Symbol::intern("x0"),
                ty: owner_ty.clone(),
                pos,
                synthetic: false,
                is_final: false,
                constant: false,
                kind: VarKind::Param,
                annos: Vec::new(),
                decl_annos: Vec::new(),
            });
        }
        for (i, p) in a.params.iter().enumerate() {
            let slot = if static_field { i } else { i + 1 };
            locals.push(LocalVar {
                name: Symbol::intern(&format!("x{}", slot)),
                ty: p.clone(),
                pos,
                synthetic: false,
                is_final: false,
                constant: false,
                kind: VarKind::Param,
                annos: Vec::new(),
                decl_annos: Vec::new(),
            });
        }
        let params: Vec<LocalId> = (0..locals.len()).map(|i| LocalId(i as u32)).collect();
        let args: Vec<Expr> = a
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let slot = if static_field { i } else { i + 1 };
                Expr::new(ExprKind::Local(LocalId(slot as u32)), p.clone(), pos)
            })
            .collect();
        let receiver = Box::new(Expr::new(
            ExprKind::Local(LocalId(0)),
            owner_ty.clone(),
            pos,
        ));
        let field = |receiver: Box<Expr>| {
            Expr::new(
                ExprKind::Field {
                    receiver,
                    field: a.target,
                    named: false,
                    inline: None,
                },
                a.ret.clone(),
                pos,
            )
        };
        let stored = |receiver: Box<Expr>| {
            let mut f = field(receiver);
            if !a.ret.is_primitive() {
                f.ty = descriptor_types(
                    model,
                    Some(a.target.owner),
                    &format!("(){}", a.target.descriptor),
                )
                .1;
            }
            Box::new(f)
        };
        let static_target = |ty: Type| {
            Expr::new(
                ExprKind::StaticField {
                    field: a.target,
                    named: false,
                    simple: false,
                },
                ty,
                pos,
            )
        };
        let static_stored = || {
            let ty = if a.ret.is_primitive() {
                a.ret.clone()
            } else {
                descriptor_types(
                    model,
                    Some(a.target.owner),
                    &format!("(){}", a.target.descriptor),
                )
                .1
            };
            Box::new(static_target(ty))
        };
        let local1 = || {
            let slot = if static_field { 0 } else { 1 };
            Box::new(Expr::new(
                ExprKind::Local(LocalId(slot)),
                a.params[0].clone(),
                pos,
            ))
        };
        let count = |long: bool| {
            if long {
                Box::new(crate::attr::convert_prim(
                    *local1(),
                    PrimitiveType::Long,
                    PrimitiveType::Int,
                ))
            } else {
                local1()
            }
        };
        let call = if static_field {
            match a.kind {
                AccessKind::Read => static_target(a.ret.clone()),
                AccessKind::Assign => Expr::new(
                    ExprKind::Assign {
                        target: Box::new(static_target(a.ret.clone())),
                        value: local1(),
                    },
                    a.ret.clone(),
                    pos,
                ),
                AccessKind::Compound(op, operand, long) => Expr::new(
                    ExprKind::CompoundAssign {
                        op,
                        operand: crate::access::access_operand(operand),
                        dependent: false,
                        target: static_stored(),
                        value: count(long),
                    },
                    a.ret.clone(),
                    pos,
                ),
                AccessKind::IncDec(increment, prefix, operand) => Expr::new(
                    ExprKind::IncDec {
                        target: static_stored(),
                        increment,
                        prefix,
                        operand,
                    },
                    a.ret.clone(),
                    pos,
                ),
                AccessKind::Method => Expr::new(
                    ExprKind::Invoke {
                        kind: InvokeKind::Static,
                        receiver: None,
                        method: a.target,
                        args,
                        thrown: Box::new([]),
                        param_types: a.params.clone().into_boxed_slice(),
                    },
                    a.ret.clone(),
                    pos,
                ),
            }
        } else {
            match a.kind {
                AccessKind::Read => field(receiver),
                AccessKind::Assign => Expr::new(
                    ExprKind::Assign {
                        target: Box::new(field(receiver)),
                        value: local1(),
                    },
                    a.ret.clone(),
                    pos,
                ),
                AccessKind::Compound(op, operand, long) => Expr::new(
                    ExprKind::CompoundAssign {
                        op,
                        operand: crate::access::access_operand(operand),
                        dependent: false,
                        target: stored(receiver),
                        value: count(long),
                    },
                    a.ret.clone(),
                    pos,
                ),
                AccessKind::IncDec(increment, prefix, operand) => Expr::new(
                    ExprKind::IncDec {
                        target: stored(receiver),
                        increment,
                        prefix,
                        operand,
                    },
                    a.ret.clone(),
                    pos,
                ),
                AccessKind::Method => Expr::new(
                    ExprKind::Invoke {
                        kind: InvokeKind::Special,
                        receiver: Some(receiver),
                        method: a.target,
                        args,
                        thrown: Box::new([]),
                        param_types: a.params.clone().into_boxed_slice(),
                    },
                    a.ret.clone(),
                    pos,
                ),
            }
        };
        let stmt = if matches!(a.ret, Type::Void) {
            vec![
                Stmt {
                    kind: StmtKind::Expr(call),
                    pos,
                },
                Stmt {
                    kind: StmtKind::Return(None),
                    pos,
                },
            ]
        } else {
            vec![Stmt {
                kind: StmtKind::Return(Some(call)),
                pos,
            }]
        };
        unit.lower_accesses.push(crate::ir::LowerAccess {
            name: a.name,
            descriptor: a.descriptor,
            code: a.code,
            pos: a.pos,
        });
        unit.methods.push(MethodUnit {
            name: a.name,
            descriptor: a.descriptor,
            flags: Flags(Flags::STATIC.0 | Flags::SYNTHETIC.0),
            kind: MethodKind::Method,
            ret: a.ret,
            params,
            locals,
            body: Some(Block {
                stmts: stmt,
                end: pos,
            }),
            pos,
            header_end: pos,
            body_pos: pos,
            throws,
            signature: None,
            frame: 0,
            param_flags: Vec::new(),
            param_names: Vec::new(),
            param_annos: Vec::new(),
        });
    }
    if !rw.pruned.is_empty() {
        units.retain(|unit| !rw.pruned.contains(&unit.class));
        for unit in units {
            unit.nest.nest_members.retain(|c| !rw.pruned.contains(c));
            unit.nest.local_classes.retain(|c| !rw.pruned.contains(c));
        }
    }
}

type MemberKey = (Symbol, bool, Symbol);

pub fn synthetic_conflicts(
    types: &crate::types::Types<'_>,
    units: &[ClassUnit],
) -> Vec<merapi_diag::Diagnostic> {
    let model = types.model;
    let index: FxHashMap<ClassId, usize> = units
        .iter()
        .enumerate()
        .map(|(i, u)| (u.class, i))
        .collect();
    let build = |class: ClassId| -> FxHashMap<MemberKey, (bool, bool)> {
        let mut map: FxHashMap<MemberKey, (bool, bool)> = FxHashMap::default();
        let mut add = |name: Symbol, method: bool, descriptor: Symbol, flags: Flags| {
            if flags.contains(Flags::BRIDGE) {
                return;
            }
            let e = map.entry((name, method, descriptor)).or_default();
            if flags.contains(Flags::SYNTHETIC) {
                e.0 = true;
            } else {
                e.1 = true;
            }
        };
        if let Some(&i) = index.get(&class) {
            let u = &units[i];
            for f in &u.fields {
                add(f.name, false, f.descriptor, f.flags);
            }
            for m in &u.methods {
                add(m.name, true, m.descriptor, m.flags);
            }
        } else if let Ok(info) = model.complete(class) {
            for f in info.fields.iter() {
                add(f.name, false, f.descriptor, f.flags);
            }
            for m in info.methods.iter() {
                add(m.name, true, m.descriptor, m.flags);
            }
        }
        map
    };
    let mut cache: FxHashMap<ClassId, FxHashMap<MemberKey, (bool, bool)>> = FxHashMap::default();
    let mut out = Vec::new();
    let mut first = None;
    for u in units {
        let top = crate::resolve::outermost_class(model, u.class);
        if first.is_some_and(|f| f != top) {
            continue;
        }
        let mut chain = vec![u.class];
        let mut cur = u.class;
        for _ in 0..64 {
            match model
                .complete(cur)
                .ok()
                .and_then(|i| i.superclass.as_ref().and_then(|s| s.class_id()))
            {
                Some(s) => {
                    chain.push(s);
                    cur = s;
                }
                None => break,
            }
        }
        for &c in &chain {
            cache.entry(c).or_insert_with(|| build(c));
        }
        let synthetic_fields = u
            .fields
            .iter()
            .filter(|f| f.flags.contains(Flags::SYNTHETIC))
            .rev()
            .map(|f| (f.pos, f.name, f.descriptor, false, f.flags));
        let mut declared: Vec<(TextSize, Symbol, Symbol, bool, Flags)> = u
            .fields
            .iter()
            .filter(|f| !f.flags.contains(Flags::SYNTHETIC))
            .map(|f| (f.pos, f.name, f.descriptor, false, f.flags))
            .chain(
                u.methods
                    .iter()
                    .filter(|m| !m.flags.contains(Flags::SYNTHETIC))
                    .map(|m| (m.pos, m.name, m.descriptor, true, m.flags)),
            )
            .collect();
        declared.sort_by_key(|d| d.0);
        let synthetic_methods = u
            .methods
            .iter()
            .filter(|m| m.flags.contains(Flags::SYNTHETIC))
            .map(|m| (m.pos, m.name, m.descriptor, true, m.flags));
        for (pos, name, descriptor, method, flags) in
            synthetic_fields.chain(declared).chain(synthetic_methods)
        {
            if flags.contains(Flags::BRIDGE) {
                continue;
            }
            let synthetic = flags.contains(Flags::SYNTHETIC);
            let key = (name, method, descriptor);
            let owner = chain.iter().copied().find(|c| {
                cache[c]
                    .get(&key)
                    .is_some_and(|&(syn, user)| if synthetic { user } else { syn })
            });
            if let Some(owner) = owner {
                let location = if synthetic { owner } else { u.class };
                out.push(
                    merapi_diag::Diagnostic::error(
                        crate::messages::CANNOT_GENERATE_CLASS_SYNTHETIC_CONFLICT,
                    )
                    .arg(types.class_symbol(location))
                    .arg(name.to_string())
                    .at(merapi_span::Span::new(
                        u.file,
                        merapi_span::TextRange::empty(pos),
                    )),
                );
                first = Some(top);
            }
        }
    }
    out
}

pub fn constant_field_ref(e: &Expr) -> Option<(&MemberRef, bool)> {
    e.constant.as_ref()?;
    match &e.kind {
        ExprKind::StaticField { field, simple, .. } => Some((field, *simple)),
        ExprKind::Field {
            receiver,
            field,
            named,
            ..
        } => match receiver.kind {
            ExprKind::This => Some((field, *named)),
            ExprKind::OuterThis { .. } => Some((field, true)),
            _ => None,
        },
        _ => None,
    }
}

pub fn may_prune(e: &Expr, current: ClassId, nest: Option<&[ClassId]>, nestmates: bool) -> bool {
    if !matches!(e.kind, ExprKind::Const) && matches!(e.ty, Type::Primitive(PrimitiveType::Boolean))
    {
        return true;
    }
    if e.constant.is_some()
        && matches!(
            &e.kind,
            ExprKind::Field {
                inline: Some(_),
                ..
            }
        )
    {
        return true;
    }
    let Some((field, simple)) = constant_field_ref(e) else {
        return false;
    };
    if field.owner == current {
        return !nestmates && !simple;
    }
    simple || !nestmates && nest.is_none_or(|n| n.contains(&field.owner))
}

pub fn may_prune_in(e: &Expr, current: ClassId, nest: Option<&[ClassId]>, nestmates: bool) -> bool {
    if e.constant.is_some() && may_prune(e, current, nest, nestmates) {
        return true;
    }
    let mut found = false;
    e.for_each_child(&mut |c| found = found || may_prune_in(c, current, nest, nestmates));
    found
}
