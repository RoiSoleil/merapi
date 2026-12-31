use crate::class_order::{Names, renamed_text};
use merapi_diag::{Diagnostic, Severity};
use merapi_model::{Flags, Type};
use merapi_span::{FileId, Span, Symbol, TextRange, TextSize};
use rustc_hash::FxHashMap;

use crate::ir::*;
use crate::types::Types;
use crate::walk::{Part, PartMut};

pub type OwnedClass = (merapi_model::ClassId, Symbol, Symbol);

#[derive(Clone, Copy)]
pub struct LambdaFlags {
    pub dedupe: bool,
    pub verbose_dedup: bool,
    pub verbose_deser: bool,
}

#[derive(Clone)]
struct OwnerInfo {
    component: &'static str,
    name: Symbol,
    signature: String,
    strict: bool,
}

struct Lowering<'t, 'a> {
    types: &'t Types<'a>,
    class: merapi_model::ClassId,
    class_names: Option<&'t Names>,
    is_interface: bool,
    private_virtual: bool,
    names: FxHashMap<String, u32>,
    added: Vec<MethodUnit>,
    deserialize: Vec<crate::lambda_serial::Case>,
    javac: u32,
    lambda_count: u32,
    dedupe: bool,
    shapes: FxHashMap<(Symbol, u32, String), Symbol>,
    receiver: Option<LocalId>,
    constant_receiver: Option<(LocalId, Const)>,
    bound_receiver: Option<(LocalId, Const)>,
    prune_dead: bool,
    ecj: bool,
    owned: Option<Vec<OwnedClass>>,
    file: FileId,
    verbose_dedup: bool,
    verbose_deser: bool,
    notes: Vec<Diagnostic>,
}

#[derive(Clone, Copy, PartialEq)]
enum Lowered {
    FreeVar,
    OuterThis,
}

struct Ctx<'v> {
    table: &'v mut Vec<LocalVar>,
    owner: OwnerInfo,
    pending_var: Option<Symbol>,
    field: Option<(Symbol, Symbol)>,
    proxies: Vec<(LocalId, Expr)>,
    lowered: FxHashMap<LocalId, Lowered>,
    source_types: FxHashMap<LocalId, Type>,
}

fn lowered_start(e: &Expr, javac: u32) -> Option<TextSize> {
    let mut e = e;
    loop {
        match &e.kind {
            ExprKind::CheckCast(inner) => return (!inner.is_parenthesized()).then_some(e.pos),
            ExprKind::Let { .. } => return (javac < LET_START_SINCE).then_some(e.pos),
            _ if e.is_parenthesized() => return None,
            ExprKind::StringConcat(parts) => e = parts.first()?,
            _ => e = e.leading()?,
        }
    }
}

fn constant_receiver(e: &Expr) -> Option<(LocalId, Const)> {
    let ExprKind::Seq { first, then } = &e.kind else {
        return None;
    };
    let (ExprKind::Assign { target, value }, ExprKind::Lambda(lambda)) = (&first.kind, &then.kind)
    else {
        return None;
    };
    let ExprKind::Local(receiver) = target.kind else {
        return None;
    };
    let mut value = &**value;
    while value.constant.is_none()
        && let ExprKind::NullCheck(inner) | ExprKind::CheckCast(inner) = &value.kind
    {
        value = inner;
    }
    let constant = value.constant.clone().filter(|_| lambda.from_method_ref)?;
    Some((receiver, constant))
}

impl Ctx<'_> {
    fn source_type(&self, local: LocalId) -> Type {
        self.source_types
            .get(&local)
            .cloned()
            .unwrap_or_else(|| self.table[local.index()].ty.clone())
    }

    fn reads_parameter(&self, local: LocalId) -> bool {
        let mut proxies = self.proxies.iter();
        proxies.any(|(l, e)| *l == local && matches!(e.kind, ExprKind::Local(_)))
    }

    fn lowered(&self, local: LocalId) -> Option<Lowered> {
        if let Some(&lowered) = self.lowered.get(&local) {
            return Some(lowered);
        }
        let var = &self.table[local.index()];
        let free = match var.kind {
            VarKind::Param => !var.name.as_str().starts_with("this$"),
            _ if self.proxies.iter().any(|(l, _)| *l == local) => var.is_final,
            _ => return None,
        };
        var.synthetic.then_some(if free {
            Lowered::FreeVar
        } else {
            Lowered::OuterThis
        })
    }
}

fn java_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for u in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u as i32);
    }
    h
}

pub(crate) struct Captures<'m> {
    before_lower: bool,
    prune_dead: bool,
    class_defs: crate::lower::ClassDefScan<'m>,
    first: u32,
    last: u32,
    extra: Vec<LocalId>,
    pub locals: Vec<LocalId>,
    pub this: bool,
}

impl<'m> Captures<'m> {
    pub(crate) fn of(l: &Lambda, prune_dead: bool, model: &'m merapi_model::Model) -> Captures<'m> {
        let mut c = Captures {
            before_lower: !prune_dead,
            prune_dead,
            class_defs: crate::lower::ClassDefScan {
                model,
                scan_lambdas: true,
            },
            first: l.locals.0,
            last: l.locals.1,
            extra: l.extra.clone(),
            locals: Vec::new(),
            this: !prune_dead && l.captures_this,
        };
        for s in &l.body.stmts {
            c.stmt(s);
        }
        c
    }

    fn local(&mut self, id: LocalId) {
        if (id.0 < self.first || id.0 >= self.last)
            && !self.extra.contains(&id)
            && !self.locals.contains(&id)
        {
            self.locals.push(id);
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Local(id) => {
                if e.constant.is_none() {
                    self.local(*id);
                }
            }
            ExprKind::This => self.this = true,
            ExprKind::OuterThis { .. } if self.before_lower => self.this = true,
            ExprKind::Lambda(l) => {
                for s in &l.body.stmts {
                    self.stmt(s);
                }
            }
            ExprKind::CondAnd(a, b) => {
                self.expr(a);
                let branched = a.constant.as_ref().and_then(Const::as_bool);
                if !self.prune_dead || branched != Some(false) {
                    self.expr(b);
                }
            }
            ExprKind::CondOr(a, b) => {
                self.expr(a);
                let branched = a.constant.as_ref().and_then(Const::as_bool);
                if !self.prune_dead || branched != Some(true) {
                    self.expr(b);
                }
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                let branched = cond.constant.as_ref().and_then(Const::as_bool);
                let drop_cond = self.prune_dead
                    && ((branched == Some(true) && !self.class_defs.class_def_in_expr(otherwise))
                        || (branched == Some(false) && !self.class_defs.class_def_in_expr(then)));
                if !drop_cond {
                    self.expr(cond);
                }
                if !self.prune_dead
                    || branched != Some(false)
                    || self.class_defs.class_def_in_expr(then)
                {
                    self.expr(then);
                }
                if !self.prune_dead
                    || branched != Some(true)
                    || self.class_defs.class_def_in_expr(otherwise)
                {
                    self.expr(otherwise);
                }
            }
            ExprKind::Switch(sw) if self.prune_dead => {
                self.expr(&sw.selector);
                for c in &sw.cases {
                    for e in &c.label_exprs {
                        self.expr(e);
                    }
                    if let Some(g) = &c.guard {
                        self.expr(g);
                    }
                    for st in &c.stmts {
                        self.stmt(st);
                    }
                }
            }
            _ => e.for_each_child(&mut |c| self.expr(c)),
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        if self.prune_dead
            && let StmtKind::If {
                cond,
                then,
                otherwise,
            } = &s.kind
        {
            let branched = cond.constant.as_ref().and_then(Const::as_bool);
            let drop_cond = (branched == Some(true)
                && otherwise
                    .as_ref()
                    .is_none_or(|o| !self.class_defs.class_def_in_stmt(o)))
                || (branched == Some(false) && !self.class_defs.class_def_in_stmt(then));
            if !drop_cond {
                self.expr(cond);
            }
            if branched != Some(false) || self.class_defs.class_def_in_stmt(then) {
                self.stmt(then);
            }
            if let Some(otherwise) = otherwise
                && (branched != Some(true) || self.class_defs.class_def_in_stmt(otherwise))
            {
                self.stmt(otherwise);
            }
            return;
        }
        if self.before_lower
            && let StmtKind::LocalClass {
                outer_this, refs, ..
            } = &s.kind
        {
            self.this |= *outer_this;
            for r in refs {
                self.local(r.local);
            }
        }
        for part in s.parts() {
            match part {
                Part::Expr(e) => self.expr(e),
                Part::Stmt(st) => self.stmt(st),
            }
        }
    }
}

struct Remap<'m> {
    map: &'m dyn Fn(LocalId) -> LocalId,
}

impl Remap<'_> {
    fn id(&self, id: &mut LocalId) {
        *id = (self.map)(*id);
    }

    fn expr(&self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Local(id) => self.id(id),
            ExprKind::Lambda(l) => {
                for p in l.params.iter_mut() {
                    self.id(p);
                }
                for e in l.extra.iter_mut() {
                    self.id(e);
                }
                let (a, b) = l.locals;
                if b > a {
                    let na = (self.map)(LocalId(a)).0;
                    l.locals = (na, na + (b - a));
                }
                for s in l.body.stmts.iter_mut() {
                    self.stmt(s);
                }
            }
            ExprKind::Switch(sw) => {
                self.expr(&mut sw.selector);
                if let Some(t) = &mut sw.temps {
                    for x in t.iter_mut() {
                        self.id(x);
                    }
                }
                for c in sw.cases.iter_mut() {
                    for e in c.label_exprs.iter_mut() {
                        self.expr(e);
                    }
                    if let Some(g) = &mut c.guard {
                        self.expr(g);
                    }
                    for st in c.stmts.iter_mut() {
                        self.stmt(st);
                    }
                }
            }
            ExprKind::Let { stmts, expr } => {
                for st in stmts.iter_mut() {
                    self.stmt(st);
                }
                self.expr(expr);
            }
            _ => e.for_each_child_mut(&mut |c| self.expr(c)),
        }
    }

    fn stmt(&self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Local { local, .. } => self.id(local),
            StmtKind::ForEachArray { var, temps, .. } => {
                self.id(var);
                for t in temps.iter_mut() {
                    self.id(t);
                }
            }
            StmtKind::Try(t) => {
                for r in t.resources.iter_mut() {
                    self.id(&mut r.var);
                    self.id(&mut r.primary);
                    self.id(&mut r.suppressed);
                }
                for c in t.catches.iter_mut() {
                    self.id(&mut c.param);
                }
            }
            StmtKind::Switch(sw) => {
                if let Some(t) = &mut sw.temps {
                    for x in t.iter_mut() {
                        self.id(x);
                    }
                }
            }
            StmtKind::Synchronized { temp, .. } => self.id(temp),
            StmtKind::LocalClass { refs, .. } => {
                for r in refs.iter_mut() {
                    self.id(&mut r.local);
                }
            }
            _ => {}
        }
        s.for_each_part_mut(&mut |e| self.expr(e), &mut |st| self.stmt(st));
    }
}

impl<'t, 'a> Lowering<'t, 'a> {
    fn model(&self) -> &'a merapi_model::Model {
        self.types.model
    }

    fn class_defs(&self) -> crate::lower::ClassDefScan<'_> {
        crate::lower::ClassDefScan {
            model: self.model(),
            scan_lambdas: true,
        }
    }

    fn descriptor(&self, params: &[Type], ret: &Type) -> Symbol {
        let model = self.model();
        let mut d = String::from("(");
        for p in params {
            d.push_str(&p.erasure(model).descriptor(model));
        }
        d.push(')');
        d.push_str(&ret.erasure(model).descriptor(model));
        Symbol::intern(&d)
    }

    fn next_index(&mut self, prefix: &str, start: u32) -> u32 {
        let count = self.names.entry(prefix.to_string()).or_insert(start);
        let n = *count;
        *count += 1;
        n
    }

    fn indy_descriptor(&self, args: &[Expr], iface: merapi_model::ClassId) -> Symbol {
        let model = self.model();
        let mut d = String::from("(");
        for a in args {
            d.push_str(&a.ty.erasure(model).descriptor(model));
        }
        d.push(')');
        d.push_str(&Type::class(iface).descriptor(model));
        Symbol::intern(&d)
    }

    fn expr(&mut self, e: &mut Expr, cx: &mut Ctx<'_>) {
        if let ExprKind::Seq { .. } = e.kind
            && let Some(receiver) = constant_receiver(e)
            && self.constant_receiver.as_ref().map(|r| r.0) != Some(receiver.0)
        {
            let outer = self.constant_receiver.replace(receiver);
            self.expr(e, cx);
            self.constant_receiver = outer;
            return;
        }
        match &mut e.kind {
            ExprKind::Local(id) => {
                let receiver = self.bound_receiver.as_ref();
                if let Some((_, value)) = receiver.filter(|(r, _)| r == id) {
                    e.constant = Some(value.clone());
                }
            }
            ExprKind::Lambda(_) => {
                let pos = e.pos;
                let annos = std::mem::take(&mut e.annos);
                let ExprKind::Lambda(l) = std::mem::replace(&mut e.kind, ExprKind::Error) else {
                    return;
                };
                *e = self.lambda(*l, pos, cx);
                e.annos = annos;
            }
            ExprKind::Seq { first, then }
                if self.javac < POST_ORDER_NAMES_BEFORE
                    && matches!(&then.kind, ExprKind::Lambda(l) if l.from_method_ref)
                    && matches!(&first.kind, ExprKind::Assign { target, .. }
                        if matches!(target.kind, ExprKind::Local(_))) =>
            {
                let nothing = || Expr::new(ExprKind::Null, Type::Null, e.pos);
                let first = std::mem::replace(&mut **first, nothing());
                let mut lambda = std::mem::replace(&mut **then, nothing());
                let ExprKind::Assign { target, mut value } = first.kind else {
                    return;
                };
                self.expr(&mut value, cx);
                if let ExprKind::Local(receiver) = target.kind {
                    self.receiver = Some(receiver);
                }
                self.expr(&mut lambda, cx);
                self.receiver = None;
                if let (ExprKind::Indy(indy), ExprKind::Local(receiver)) =
                    (&mut lambda.kind, &target.kind)
                    && let Some(arg) = indy
                        .args
                        .iter_mut()
                        .find(|a| matches!(&a.kind, ExprKind::Local(l) if l == receiver))
                {
                    *arg = *value;
                }
                *e = lambda;
            }
            ExprKind::MethodRef(_) => {
                let pos = e.pos;
                let ty = e.ty.clone();
                let annos = std::mem::take(&mut e.annos);
                let ExprKind::MethodRef(m) = std::mem::replace(&mut e.kind, ExprKind::Error) else {
                    return;
                };
                let mut m = *m;
                let mut args = Vec::new();
                if let Some(r) = m.receiver.take() {
                    let mut r = *r;
                    self.expr(&mut r, cx);
                    args.push(r);
                }
                let descriptor = self.indy_descriptor(&args, m.func.iface);
                if m.func.serializable {
                    let recorded = match m.object_method {
                        Some(method) => (HandleKind::InvokeVirtual, method),
                        None => (m.handle, m.method),
                    };
                    self.add_deserialization(&m.func, (m.handle, m.method), recorded, &args, pos);
                }
                *e = Expr::new(
                    ExprKind::Indy(Box::new(Indy {
                        func: m.func,
                        handle: m.handle,
                        implementation: m.method,
                        args,
                        descriptor,
                    })),
                    ty,
                    pos,
                );
                e.annos = annos;
            }
            ExprKind::CondAnd(a, b) => {
                let branched = a.constant.as_ref().and_then(Const::as_bool);
                self.expr(a, cx);
                if !self.prune_dead || branched != Some(false) {
                    self.expr(b, cx);
                }
            }
            ExprKind::CondOr(a, b) => {
                let branched = a.constant.as_ref().and_then(Const::as_bool);
                self.expr(a, cx);
                if !self.prune_dead || branched != Some(true) {
                    self.expr(b, cx);
                }
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                let branched = cond.constant.as_ref().and_then(Const::as_bool);
                let drop_cond = self.prune_dead
                    && ((branched == Some(true)
                        && !self.class_defs().class_def_in_expr(otherwise))
                        || (branched == Some(false) && !self.class_defs().class_def_in_expr(then)));
                if !drop_cond {
                    self.expr(cond, cx);
                }
                if !self.prune_dead
                    || branched != Some(false)
                    || self.class_defs().class_def_in_expr(then)
                {
                    self.expr(then, cx);
                }
                if !self.prune_dead
                    || branched != Some(true)
                    || self.class_defs().class_def_in_expr(otherwise)
                {
                    self.expr(otherwise, cx);
                }
            }
            ExprKind::Switch(sw) => {
                self.expr(&mut sw.selector, cx);
                for c in sw.cases.iter_mut() {
                    for e in c.label_exprs.iter_mut() {
                        self.expr(e, cx);
                    }
                    if let Some(g) = &mut c.guard {
                        self.expr(g, cx);
                    }
                    for st in c.stmts.iter_mut() {
                        self.stmt(st, cx);
                    }
                }
            }
            _ => e.for_each_child_mut(&mut |c| self.expr(c, cx)),
        }
    }

    fn stmt(&mut self, s: &mut Stmt, cx: &mut Ctx<'_>) {
        if let StmtKind::If {
            cond,
            then,
            otherwise,
        } = &mut s.kind
        {
            let branched = cond.constant.as_ref().and_then(Const::as_bool);
            let drop_cond = self.prune_dead
                && ((branched == Some(true)
                    && otherwise
                        .as_ref()
                        .is_none_or(|o| !self.class_defs().class_def_in_stmt(o)))
                    || (branched == Some(false) && !self.class_defs().class_def_in_stmt(then)));
            if !drop_cond {
                self.expr(cond, cx);
            }
            if !self.prune_dead
                || branched != Some(false)
                || self.class_defs().class_def_in_stmt(then)
            {
                self.stmt(then, cx);
            }
            if let Some(o) = otherwise
                && (!self.prune_dead
                    || branched != Some(true)
                    || self.class_defs().class_def_in_stmt(o))
            {
                self.stmt(o, cx);
            }
            return;
        }
        let pending = match &s.kind {
            StmtKind::Local { local, .. } => Some(cx.table[local.index()].name),
            _ => None,
        };
        for part in s.parts_mut() {
            match part {
                PartMut::Expr(e) => {
                    let saved = cx.pending_var;
                    if pending.is_some() {
                        cx.pending_var = pending;
                    }
                    self.expr(e, cx);
                    cx.pending_var = saved;
                }
                PartMut::Stmt(st) => self.stmt(st, cx),
            }
        }
    }

    fn lambda(&mut self, mut l: Lambda, pos: TextSize, cx: &mut Ctx<'_>) -> Expr {
        let caps = Captures::of(&l, self.prune_dead, self.model());
        let mut captured = caps.locals;
        if !self.ecj && self.javac < LOWER_BEFORE_LAMBDAS_SINCE {
            captured.sort_by_key(|&c| cx.lowered(c) == Some(Lowered::OuterThis));
        }
        let this = caps.this;
        let post_order = self.javac < POST_ORDER_NAMES_BEFORE;
        let early_name =
            (!post_order).then(|| self.lambda_name(&l.func, l.from_method_ref, cx, &captured));
        let (first, last) = l.locals;
        let lambda_annos = std::mem::take(&mut l.param_annos);
        let ncap = captured.len() as u32;
        let mut table: Vec<LocalVar> = Vec::new();
        let mut source_types: FxHashMap<LocalId, Type> = captured
            .iter()
            .enumerate()
            .map(|(i, &c)| (LocalId(i as u32), cx.source_type(c)))
            .collect();
        for &c in &captured {
            let mut v = cx.table[c.index()].clone();
            if !self.ecj
                && v.synthetic
                && (v.kind == VarKind::Param || cx.reads_parameter(c))
                && cx.lowered(c) == Some(Lowered::FreeVar)
                && self.javac >= LOWER_BEFORE_LAMBDAS_SINCE
            {
                v.name = Symbol::intern(&format!("val${}", v.name));
            }
            v.ty = v.ty.erasure(self.model());
            v.synthetic = false;
            v.annos = Vec::new();
            v.is_final = true;
            v.kind = VarKind::Param;
            table.push(v);
        }
        let hides_locals = self.ecj || self.javac >= SYNTHETIC_LAMBDA_LOCALS_SINCE;
        let hides_lowered = hides_locals || post_order;
        for i in first..last {
            let mut v = cx.table[i as usize].clone();
            let lowered = v.synthetic;
            v.synthetic &= hides_lowered || !LOWERED_LOCALS.contains(&v.name.as_str());
            if lowered && !v.synthetic {
                v.ty = v.ty.erasure(self.model());
            }
            table.push(v);
        }
        for e in &l.extra {
            let mut v = cx.table[e.index()].clone();
            let lowered = v.synthetic;
            v.synthetic &= hides_locals || v.name.as_str().starts_with("tmp");
            if lowered && !v.synthetic {
                v.ty = v.ty.erasure(self.model());
            }
            table.push(v);
        }
        let caps = captured.clone();
        let extra = l.extra.clone();
        let base = ncap + (last - first);
        let map = move |id: LocalId| -> LocalId {
            if id.0 >= first && id.0 < last {
                LocalId(ncap + (id.0 - first))
            } else if let Some(i) = extra.iter().position(|e| *e == id) {
                LocalId(base + i as u32)
            } else {
                match caps.iter().position(|c| *c == id) {
                    Some(i) => LocalId(i as u32),
                    None => id,
                }
            }
        };
        for v in table.iter_mut() {
            for anno in v.annos.iter_mut().filter(|a| a.2 != 0) {
                anno.2 = map(LocalId(anno.2 - 1)).0 + 1;
            }
        }
        let remap = Remap { map: &map };
        for p in l.params.iter_mut() {
            remap.id(p);
        }
        for p in &l.params {
            if let Some(v) = table.get_mut(p.index()) {
                v.synthetic = false;
                let erased = v.ty.erasure(self.model());
                source_types.insert(*p, std::mem::replace(&mut v.ty, erased));
            }
        }
        for s in l.body.stmts.iter_mut() {
            remap.stmt(s);
        }
        let mut params: Vec<LocalId> = (0..ncap).map(LocalId).collect();
        params.extend(l.params.iter().copied());
        let mut param_types: Vec<Type> = captured
            .iter()
            .map(|c| cx.table[c.index()].ty.clone())
            .collect();
        if l.from_method_ref {
            param_types.extend(l.params.iter().map(|p| table[p.index()].ty.clone()));
        } else {
            param_types.extend(l.func.desc_params.iter().cloned());
        }
        let descriptor = self.descriptor(&param_types, &l.func.desc_ret);
        let mut flags = Flags(Flags::PRIVATE.0 | Flags::SYNTHETIC.0);
        if !this {
            flags = Flags(flags.0 | Flags::STATIC.0);
        }
        if cx.owner.strict {
            flags = Flags(flags.0 | Flags::STRICT.0);
        }
        let mut body = l.body;
        if l.expression
            && let Some(s) = body.stmts.first_mut()
        {
            if let StmtKind::Return(Some(value)) = &s.kind
                && !l.from_method_ref
                && let Some(start) = lowered_start(value, self.javac)
            {
                s.pos = start;
            }
            body.end = s.pos;
        }
        {
            let lowered = captured
                .iter()
                .enumerate()
                .filter_map(|(i, &c)| Some((LocalId(i as u32), cx.lowered(c)?)))
                .collect();
            let mut inner = Ctx {
                table: &mut table,
                owner: cx.owner.clone(),
                pending_var: if post_order { None } else { cx.pending_var },
                field: None,
                proxies: Vec::new(),
                lowered,
                source_types,
            };
            let receiver = self.constant_receiver.as_ref();
            let bound = receiver
                .filter(|_| l.from_method_ref)
                .and_then(|(id, value)| {
                    let index = captured.iter().position(|c| c == id)?;
                    Some((LocalId(index as u32), value.clone()))
                });
            let outer = std::mem::replace(&mut self.bound_receiver, bound);
            for s in body.stmts.iter_mut() {
                self.stmt(s, &mut inner);
            }
            self.bound_receiver = outer;
        }
        let name = match early_name {
            Some(name) => name,
            None => self.lambda_name(&l.func, l.from_method_ref, cx, &captured),
        };
        if l.can_complete_normally
            && !l.expression
            && self
                .types
                .erasure(&l.func.desc_ret)
                .class_id()
                .is_some_and(|c| self.model().class_name(c).as_str() == "java/lang/Void")
        {
            body.stmts.push(Stmt {
                kind: StmtKind::Return(Some(Expr::new(ExprKind::Null, Type::Null, body.end))),
                pos: body.end,
            });
        }
        let ret = self.types.erasure(&l.func.desc_ret);
        let thrown = l.func.desc_thrown.clone();
        let mut param_annos: Vec<(u8, crate::annotate::PathAnno)> = Vec::new();
        for (i, anno) in lambda_annos {
            param_annos.push((i, anno));
        }
        if self.owned.is_some() {
            let mut classes = Vec::new();
            for s in &body.stmts {
                self.class_defs().class_defs_in_stmt(s, &mut classes);
            }
            if let Some(owned) = &mut self.owned {
                owned.extend(classes.into_iter().map(|c| (c, name, descriptor)));
            }
        }
        let mut method = MethodUnit {
            name,
            descriptor,
            flags,
            kind: MethodKind::Method,
            ret,
            params,
            locals: table,
            body: Some(body),
            pos,
            header_end: pos,
            body_pos: pos,
            throws: thrown,
            signature: None,
            frame: 0,
            param_flags: Vec::new(),
            param_names: Vec::new(),
            param_annos,
        };
        let name = match self.duplicate_of(&method, l.func.serializable) {
            Some(existing) => {
                if self.verbose_dedup {
                    let params = descriptor_params(method.descriptor.as_str());
                    self.notes.push(
                        Diagnostic::new(Severity::Note, crate::messages::VERBOSE_L2M_DEDUPLICATE)
                            .arg(format!("{existing}({params})"))
                            .at(Span::new(self.file, TextRange::empty(pos))),
                    );
                }
                existing
            }
            None => {
                for v in method
                    .locals
                    .iter_mut()
                    .filter(|v| v.kind == VarKind::Local)
                {
                    v.is_final = false;
                    v.constant = false;
                }
                self.added.push(method);
                name
            }
        };
        let handle = if this {
            if !self.private_virtual {
                HandleKind::InvokeSpecial
            } else if self.is_interface {
                HandleKind::InvokeInterface
            } else {
                HandleKind::InvokeVirtual
            }
        } else {
            HandleKind::InvokeStatic
        };
        let mut args = Vec::new();
        if this {
            args.push(Expr::new(ExprKind::This, Type::class(self.class), pos));
        }
        for &c in &captured {
            let v = &cx.table[c.index()];
            match cx.proxies.iter().find(|(l, _)| *l == c) {
                Some((_, e)) => {
                    let mut e = e.clone();
                    e.pos = pos;
                    e.before = [0; 3];
                    args.push(e);
                }
                None => {
                    let mut arg = Expr::new(ExprKind::Local(c), v.ty.erasure(self.model()), pos);
                    if let Some((_, value)) = self
                        .constant_receiver
                        .as_ref()
                        .filter(|(r, _)| *r == c && self.javac >= POST_ORDER_NAMES_BEFORE)
                    {
                        arg.constant = Some(value.clone());
                    }
                    args.push(arg);
                }
            }
        }
        let implementation = MemberRef {
            owner: self.class,
            name,
            descriptor,
            owner_is_interface: self.is_interface,
        };
        if l.func.serializable {
            let method = (handle, implementation);
            self.add_deserialization(&l.func, method, method, &args, pos);
        }
        let descriptor = self.indy_descriptor(&args, l.func.iface);
        let iface = l.func.iface;
        Expr::new(
            ExprKind::Indy(Box::new(Indy {
                func: l.func,
                handle,
                implementation,
                args,
                descriptor,
            })),
            Type::class(iface),
            pos,
        )
    }

    fn duplicate_of(&mut self, method: &MethodUnit, serializable: bool) -> Option<Symbol> {
        if !self.dedupe || serializable {
            return None;
        }
        let before_lower = self.javac < POST_ORDER_NAMES_BEFORE;
        let shape = crate::lambda_shape::shape(method, self.model(), before_lower)?;
        let key = (method.descriptor, method.flags.0, shape);
        match self.shapes.entry(key) {
            std::collections::hash_map::Entry::Occupied(known) => Some(*known.get()),
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(method.name);
                None
            }
        }
    }

    fn add_deserialization(
        &mut self,
        func: &Functional,
        (handle, implementation): (HandleKind, MemberRef),
        (kind, recorded): (HandleKind, MemberRef),
        args: &[Expr],
        pos: TextSize,
    ) {
        let model = self.model();
        let impl_class = model.class_name(recorded.owner).to_string();
        let iface_class = model.class_name(func.iface).to_string();
        if self.verbose_deser {
            self.notes.push(
                Diagnostic::new(Severity::Note, crate::messages::LAMBDA_DESERIALIZATION_STAT)
                    .arg(iface_class.clone())
                    .arg(func.sam_name.as_str())
                    .arg(func.sam_desc.as_str())
                    .arg(kind.code().to_string())
                    .arg(impl_class.clone())
                    .arg(recorded.name.as_str())
                    .arg(recorded.descriptor.as_str())
                    .arg(func.inst_desc.as_str())
                    .at(Span::new(self.file, TextRange::empty(pos))),
            );
        }
        self.deserialize.push(crate::lambda_serial::Case {
            impl_name: recorded.name,
            kind,
            iface_class,
            sam_name: func.sam_name,
            sam_desc: func.sam_desc,
            impl_class,
            impl_desc: recorded.descriptor,
            inst_desc: func.inst_desc,
            func: func.clone(),
            handle,
            implementation,
            arg_types: args.iter().map(|a| a.ty.erasure(model)).collect(),
            indy_desc: self.indy_descriptor(args, func.iface),
        });
    }

    fn lambda_name(
        &mut self,
        func: &Functional,
        from_method_ref: bool,
        cx: &Ctx<'_>,
        captured: &[LocalId],
    ) -> Symbol {
        let field = cx
            .field
            .as_ref()
            .filter(|_| from_method_ref && self.javac >= POST_ORDER_NAMES_BEFORE);
        let component = if let Some((name, _)) = field {
            name.to_string()
        } else if cx.owner.component.is_empty() {
            cx.owner.name.to_string()
        } else {
            cx.owner.component.to_string()
        };
        if func.serializable {
            let final_signature = |signature: &str| {
                let renamed = self.class_names.and_then(|n| renamed_text(signature, n));
                renamed.unwrap_or_else(|| signature.to_string())
            };
            let mut disam = String::new();
            let owner = field.map_or(cx.owner.signature.as_str(), |(_, sig)| sig.as_str());
            disam.push_str(&final_signature(owner));
            disam.push(':');
            let model = self.model();
            let owner_flat = self
                .types
                .mt
                .and_then(|mt| {
                    let class = match &func.target {
                        Type::Intersection(i) => i
                            .explicit_components()
                            .iter()
                            .filter_map(|c| c.class_id())
                            .find(|&c| mt.is_functional_interface(c))?,
                        t => t.class_id()?,
                    };
                    mt.find_descriptor_symbol(class).ok()
                })
                .map(|m| {
                    let name = model.class_name(m.class);
                    let name = *self.class_names.and_then(|n| n.get(&name)).unwrap_or(&name);
                    name.as_str().replace('/', ".")
                })
                .unwrap_or_default();
            disam.push_str(&owner_flat);
            disam.push(' ');
            if let Some(v) = cx.pending_var {
                disam.push_str(v.as_str());
                disam.push('=');
            }
            for &c in captured.iter().filter(|c| self.receiver != Some(**c)) {
                let lowered = cx.lowered(c).filter(|_| !self.ecj);
                if lowered == Some(Lowered::OuterThis) && self.javac < LOWER_BEFORE_LAMBDAS_SINCE {
                    continue;
                }
                disam.push_str(&final_signature(&cx.source_type(c).signature(model)));
                disam.push(' ');
                let name = cx.table[c.index()].name.as_str();
                if lowered == Some(Lowered::FreeVar)
                    && self.javac >= LOWER_BEFORE_LAMBDAS_SINCE
                    && !name.starts_with("val$")
                {
                    disam.push_str("val$");
                }
                disam.push_str(name);
                disam.push(',');
            }
            let prefix = format!("lambda${component}${:x}$", java_hash(&disam) as u32);
            let n = self.next_index(&prefix, 1);
            return Symbol::intern(&format!("{prefix}{n}"));
        }
        let prefix = format!("lambda${component}$");
        let n = if self.javac < POST_ORDER_NAMES_BEFORE {
            self.lambda_count += 1;
            self.lambda_count - 1
        } else {
            self.next_index(&prefix, 0)
        };
        Symbol::intern(&format!("{prefix}{n}"))
    }
}

fn declared_constructor(
    types: &Types<'_>,
    class: merapi_model::ClassId,
    index: usize,
) -> Option<String> {
    let info = types.model.complete(class).ok()?;
    let ctor = info
        .methods
        .iter()
        .filter(|m| m.is_constructor() && !m.flags.contains(Flags::SYNTHETIC))
        .nth(index)?;
    Some(types.model.method_signature(ctor))
}

const LET_START_SINCE: u32 = 28;
const POST_ORDER_NAMES_BEFORE: u32 = 24;
const SYNTHETIC_LAMBDA_LOCALS_SINCE: u32 = 27;
const LOWERED_LOCALS: [&str; 6] = ["arr$", "len$", "i$", "t$", "x2", "rec$"];
pub(crate) const RUNTIME_NEST_ACCESS_SINCE: u16 = 59;
pub const LOWER_BEFORE_LAMBDAS_SINCE: u32 = 24;

fn descriptor_params(desc: &str) -> String {
    let bytes = desc.as_bytes();
    let mut i = usize::from(bytes.first() == Some(&b'('));
    let mut out = Vec::new();
    while i < bytes.len() && bytes[i] != b')' {
        let mut dims = 0;
        while i < bytes.len() && bytes[i] == b'[' {
            dims += 1;
            i += 1;
        }
        let mut name = if bytes.get(i) == Some(&b'L') {
            let from = i + 1;
            let end = desc[from..].find(';').map_or(bytes.len(), |at| from + at);
            i = (end + 1).min(bytes.len());
            desc[from..end].replace('/', ".")
        } else {
            let name = match bytes.get(i) {
                Some(b'B') => "byte",
                Some(b'C') => "char",
                Some(b'D') => "double",
                Some(b'F') => "float",
                Some(b'I') => "int",
                Some(b'J') => "long",
                Some(b'S') => "short",
                Some(b'Z') => "boolean",
                _ => "",
            };
            i += 1;
            name.to_string()
        };
        name = name.replace('$', ".");
        for _ in 0..dims {
            name.push_str("[]");
        }
        out.push(name);
    }
    out.join(", ")
}

pub fn lambda_to_method(
    types: &Types<'_>,
    unit: &mut ClassUnit,
    major_version: u16,
    javac: u32,
    ecj: bool,
    flags: LambdaFlags,
    class_names: Option<&Names>,
) -> (Vec<OwnedClass>, Vec<Diagnostic>) {
    crate::types::clear_captures();
    if !unit_has_functional(unit) {
        return (Vec::new(), Vec::new());
    }
    if !ecj && (LOWER_BEFORE_LAMBDAS_SINCE..SYNTHETIC_LAMBDA_LOCALS_SINCE).contains(&javac) {
        crate::lowered_names::name_lowered_locals(unit);
    }
    let is_interface = unit.flags.contains(Flags::INTERFACE);
    let mut low = Lowering {
        types,
        class: unit.class,
        class_names,
        is_interface,
        private_virtual: major_version >= RUNTIME_NEST_ACCESS_SINCE,
        names: FxHashMap::default(),
        added: Vec::new(),
        deserialize: Vec::new(),
        javac,
        lambda_count: 0,
        dedupe: flags.dedupe,
        shapes: FxHashMap::default(),
        receiver: None,
        constant_receiver: None,
        bound_receiver: None,
        prune_dead: !ecj && javac >= LOWER_BEFORE_LAMBDAS_SINCE,
        ecj,
        owned: None,
        file: unit.file,
        verbose_dedup: flags.verbose_dedup,
        verbose_deser: flags.verbose_deser,
        notes: Vec::new(),
    };
    let mut owned = Vec::new();
    let class_strict = unit.flags.contains(Flags::STRICT);
    let mut order: Vec<(TextSize, bool, usize)> = Vec::new();
    for (i, m) in unit.methods.iter().enumerate() {
        order.push((m.pos, false, i));
    }
    for (i, init) in unit.initializers.iter().enumerate() {
        let pos = match init {
            Initializer::Field { pos, .. } | Initializer::Block { pos, .. } => *pos,
        };
        order.push((pos, true, i));
    }
    order.sort_by_key(|(p, _, _)| *p);
    let instance_signature = (!ecj && javac < LOWER_BEFORE_LAMBDAS_SINCE)
        .then(|| {
            let info = types.model.complete(unit.class).ok()?;
            let ctor = info.methods.iter().rev().find(|m| m.is_constructor())?;
            Some(types.model.method_signature(ctor))
        })
        .flatten();
    let mut constructors = 0;
    for (_, is_init, i) in order {
        if is_init {
            let is_static = unit.initializers[i].is_static();

            let init_proxies: Vec<(LocalId, Expr)> = unit
                .nest
                .lambda_proxies
                .iter()
                .filter(|(k, _, _)| *k == usize::MAX - i)
                .map(|(_, l, e)| (*l, e.clone()))
                .collect();
            let init = &mut unit.initializers[i];
            let owner = OwnerInfo {
                component: if is_static { "static" } else { "new" },
                name: Symbol::intern(if is_static { "<clinit>" } else { "<init>" }),
                signature: instance_signature
                    .as_ref()
                    .filter(|_| !is_static)
                    .map_or_else(|| "()V".to_string(), Clone::clone),
                strict: class_strict,
            };
            let owner = match (&*init, unit.nest.local_name) {
                (Initializer::Field { .. }, Some(name))
                    if !ecj && javac < LOWER_BEFORE_LAMBDAS_SINCE =>
                {
                    OwnerInfo {
                        component: "",
                        name,
                        signature: format!("L{};", types.model.class_name(unit.class)),
                        strict: class_strict,
                    }
                }
                _ => owner,
            };
            match init {
                Initializer::Field {
                    value,
                    locals,
                    field,
                    ..
                } => {
                    let mut cx = Ctx {
                        table: locals,
                        owner,
                        pending_var: Some(field.name),
                        field: Some((
                            field.name,
                            if low.javac >= POST_ORDER_NAMES_BEFORE {
                                unit.fields
                                    .iter()
                                    .find(|f| f.name == field.name)
                                    .and_then(|f| f.signature)
                                    .unwrap_or(field.descriptor)
                            } else {
                                field.descriptor
                            },
                        )),
                        proxies: init_proxies.clone(),
                        lowered: FxHashMap::default(),
                        source_types: FxHashMap::default(),
                    };
                    if unit.nest.local_name.is_some() && !ecj && javac < LOWER_BEFORE_LAMBDAS_SINCE
                    {
                        low.owned = Some(std::mem::take(&mut owned));
                    }
                    low.expr(value, &mut cx);
                    if let Some(classes) = low.owned.take() {
                        owned = classes;
                    }
                }
                Initializer::Block { locals, body, .. } => {
                    let mut cx = Ctx {
                        table: locals,
                        owner,
                        pending_var: None,
                        field: None,
                        proxies: init_proxies,
                        lowered: FxHashMap::default(),
                        source_types: FxHashMap::default(),
                    };
                    let anonymous = unit.nest.local_name.is_some_and(|n| n.as_str().is_empty());
                    let ctor = match !ecj && javac < LOWER_BEFORE_LAMBDAS_SINCE && anonymous {
                        false => None,
                        true if is_static => {
                            Some((Symbol::intern("<clinit>"), Symbol::intern("()V")))
                        }
                        true => unit
                            .methods
                            .iter()
                            .find(|m| matches!(m.kind, MethodKind::Constructor { .. }))
                            .map(|m| (m.name, m.descriptor)),
                    };
                    low.owned = ctor.is_some().then(Vec::new);
                    for s in body.stmts.iter_mut() {
                        low.stmt(s, &mut cx);
                    }
                    if let (Some(classes), Some((name, descriptor))) = (low.owned.take(), ctor) {
                        owned.extend(classes.into_iter().map(|(c, _, _)| (c, name, descriptor)));
                    }
                }
            }
        } else {
            let m = &mut unit.methods[i];
            let ctor = matches!(m.kind, MethodKind::Constructor { .. });
            let signature = (ctor && !ecj)
                .then(|| declared_constructor(types, unit.class, constructors))
                .flatten()
                .unwrap_or_else(|| m.signature.unwrap_or(m.descriptor).as_str().to_string());
            constructors += usize::from(ctor && !m.flags.contains(Flags::SYNTHETIC));
            let Some(body) = &mut m.body else {
                continue;
            };
            let owner = OwnerInfo {
                component: if ctor { "new" } else { "" },
                name: m.name,
                signature,
                strict: m.flags.contains(Flags::STRICT) || class_strict,
            };
            let proxies: Vec<(LocalId, Expr)> = unit
                .nest
                .lambda_proxies
                .iter()
                .filter(|(mi, _, _)| *mi == i)
                .map(|(_, l, e)| (*l, e.clone()))
                .collect();
            let mut cx = Ctx {
                table: &mut m.locals,
                owner,
                pending_var: None,
                field: None,
                proxies,
                lowered: FxHashMap::default(),
                source_types: FxHashMap::default(),
            };
            for s in body.stmts.iter_mut() {
                low.stmt(s, &mut cx);
            }
        }
    }
    let mut added = std::mem::take(&mut low.added);
    if !low.deserialize.is_empty() {
        let cases = std::mem::take(&mut low.deserialize);
        added.extend(crate::lambda_serial::deserialize_methods(
            types, unit, cases, javac,
        ));
    }
    added.reverse();
    let at = if javac < LOWER_BEFORE_LAMBDAS_SINCE {
        unit.methods
            .iter()
            .position(|m| {
                m.flags.contains(Flags::SYNTHETIC)
                    && (m.name.as_str().starts_with("access$") || m.name.as_str() == "$values")
            })
            .unwrap_or(unit.methods.len())
    } else {
        unit.methods.len()
    };
    unit.methods.splice(at..at, added);
    (owned, std::mem::take(&mut low.notes))
}

fn unit_has_functional(unit: &ClassUnit) -> bool {
    fn expr(e: &Expr) -> bool {
        if matches!(e.kind, ExprKind::Lambda(_) | ExprKind::MethodRef(_)) {
            return true;
        }
        let mut found = false;
        e.for_each_child(&mut |c| found = found || expr(c));
        found
    }
    fn stmt(s: &Stmt) -> bool {
        let found = std::cell::Cell::new(false);
        s.for_each_part(
            &mut |e| {
                if !found.get() && expr(e) {
                    found.set(true);
                }
            },
            &mut |st| {
                if !found.get() && stmt(st) {
                    found.set(true);
                }
            },
        );
        found.get()
    }
    unit.initializers.iter().any(|i| match i {
        Initializer::Field { value, .. } => expr(value),
        Initializer::Block { body, .. } => body.stmts.iter().any(stmt),
    }) || unit
        .methods
        .iter()
        .any(|m| m.body.as_ref().is_some_and(|b| b.stmts.iter().any(stmt)))
}
