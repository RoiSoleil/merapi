use merapi_model::{ClassId, Flags, Model, PrimitiveType, Type};
use merapi_span::{Symbol, TextSize};
use rustc_hash::FxHashMap;

use crate::ir::*;
use crate::lower::descriptor_types;

const DEREF: u32 = 0;
const ASSIGN: u32 = 2;
const PREINC: u32 = 4;
const PREDEC: u32 = 6;
const POSTINC: u32 = 8;
const POSTDEC: u32 = 10;
const CTOR: u32 = u32::MAX;
const FIRSTASGOP: u32 = 12;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Extra {
    None,
    Compound(BinaryOp, Operand, bool),
    Inc(PrimitiveType),
}

pub(crate) fn long_count(op: BinaryOp, value: &Expr) -> bool {
    matches!(op, BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr)
        && matches!(
            value.kind,
            ExprKind::Convert {
                from: PrimitiveType::Long,
                ..
            }
        )
}

pub(crate) fn compound_code(op: BinaryOp, operand: Operand, long_count: bool) -> u32 {
    let p = match operand {
        Operand::String => return (131 + 1 - 96) * 2 + FIRSTASGOP,
        Operand::Prim(p) => p,
    };
    if long_count {
        let base: u32 = match op {
            BinaryOp::Shl => 270,
            BinaryOp::Shr => 272,
            _ => 274,
        };
        let opcode = base + u32::from(p == PrimitiveType::Long);
        return (opcode - 270 + 131 + 2 - 96) * 2 + FIRSTASGOP;
    }
    let base: u32 = match op {
        BinaryOp::Add => 96,
        BinaryOp::Sub => 100,
        BinaryOp::Mul => 104,
        BinaryOp::Div => 108,
        BinaryOp::Rem => 112,
        BinaryOp::Shl => 120,
        BinaryOp::Shr => 122,
        BinaryOp::Ushr => 124,
        BinaryOp::And => 126,
        BinaryOp::Or => 128,
        _ => 130,
    };
    let offset = match p {
        PrimitiveType::Long => 1,
        PrimitiveType::Float => 2,
        PrimitiveType::Double => 3,
        _ => 0,
    };
    (base + offset - 96) * 2 + FIRSTASGOP
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Same,
    Boxed(PrimitiveType),
    Erased(Option<PrimitiveType>),
}

fn view_of(model: &Model, ty: &Type, descriptor: Symbol) -> View {
    if let Some(p) = boxed_prim(descriptor) {
        return View::Boxed(p);
    }
    if !ty.is_reference() || matches!(ty, Type::Null | Type::Error) {
        return View::Same;
    }
    let own = Symbol::intern(&ty.descriptor(model));
    if own == descriptor {
        return View::Same;
    }
    View::Erased(boxed_prim(own))
}

fn boxed_prim(descriptor: Symbol) -> Option<PrimitiveType> {
    Some(match descriptor.as_str() {
        "Ljava/lang/Boolean;" => PrimitiveType::Boolean,
        "Ljava/lang/Byte;" => PrimitiveType::Byte,
        "Ljava/lang/Character;" => PrimitiveType::Char,
        "Ljava/lang/Short;" => PrimitiveType::Short,
        "Ljava/lang/Integer;" => PrimitiveType::Int,
        "Ljava/lang/Long;" => PrimitiveType::Long,
        "Ljava/lang/Float;" => PrimitiveType::Float,
        "Ljava/lang/Double;" => PrimitiveType::Double,
        _ => return None,
    })
}

pub(crate) fn combined(
    op: BinaryOp,
    operand: Operand,
    read: Expr,
    value: Expr,
    ty: Type,
    pos: TextSize,
) -> Expr {
    let Operand::Prim(p) = operand else {
        let mut parts = vec![read];
        match value.kind {
            ExprKind::StringConcat(inner) if value.constant.is_none() => parts.extend(inner),
            kind => parts.push(Expr { kind, ..value }),
        }
        return Expr::new(ExprKind::StringConcat(parts), ty, pos);
    };
    let field = match ty {
        Type::Primitive(field) => field,
        _ => p,
    };
    let binary = Expr::new(
        ExprKind::Binary {
            op,
            operand: p,
            lhs: Box::new(crate::attr::convert_prim(read, field, p)),
            rhs: Box::new(value),
        },
        Type::Primitive(p),
        pos,
    );
    crate::attr::convert_prim(binary, p, field)
}

pub(crate) fn compound_param(op: BinaryOp, operand: Operand, long_count: bool) -> Type {
    match (op, operand) {
        (_, Operand::String) => Type::Error,
        _ if long_count => Type::Primitive(PrimitiveType::Long),
        (BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr, _) => Type::Primitive(PrimitiveType::Int),
        (_, Operand::Prim(PrimitiveType::Boolean)) => Type::Primitive(PrimitiveType::Int),
        (_, Operand::Prim(p)) => Type::Primitive(p),
    }
}

pub(crate) fn access_operand(operand: Operand) -> Operand {
    match operand {
        Operand::Prim(PrimitiveType::Boolean) => Operand::Prim(PrimitiveType::Int),
        other => other,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key {
    member: MemberRef,
    method: bool,
    is_static: bool,
    site: Option<(TextSize, u8)>,
}

impl Key {
    fn at(self, pos: TextSize, index: u8) -> Key {
        match self.site {
            Some(_) => Key {
                site: Some((pos, index)),
                ..self
            },
            None => self,
        }
    }
}

type Declared = Option<(ClassId, Flags)>;

struct Env<'a> {
    model: &'a Model,
    nest: &'a [ClassId],
    private: bool,
    access_ctors: &'a FxHashMap<MemberRef, MemberRef>,
    outer_this: rustc_hash::FxHashSet<ClassId>,
    lower: FxHashMap<(ClassId, Symbol, Symbol), (u32, TextSize)>,
    moved: rustc_hash::FxHashSet<TextSize>,
    decls: std::cell::RefCell<FxHashMap<(MemberRef, bool), Declared>>,
}

impl Env<'_> {
    fn declared(&self, m: &MemberRef, method: bool) -> Option<(ClassId, Flags)> {
        if let Some(d) = self.decls.borrow().get(&(*m, method)) {
            return *d;
        }
        let d = match member_flags(self.model, m, method) {
            Some(flags) => Some((m.owner, flags)),
            None => declared(self.model, m, method),
        };
        self.decls.borrow_mut().insert((*m, method), d);
        d
    }
}

struct Scan<'a> {
    env: &'a Env<'a>,
    current: ClassId,
    found: Vec<(TextSize, Key, u32, Extra)>,
    after: Vec<Deferred>,
    prunes: bool,
    rewrites: bool,
}

struct Deferred {
    args: std::ops::Range<usize>,
    late: std::ops::Range<usize>,
    pos: TextSize,
    classes: Vec<ClassId>,
    lambdas: Vec<LambdaKey>,
}

type LambdaKey = (ClassId, Symbol, Symbol);

fn lambda_impls(e: &Expr, out: &mut Vec<LambdaKey>) {
    crate::nested::walk_expr(e, false, &mut |e, _| {
        if let ExprKind::Indy(indy) = &e.kind
            && indy.implementation.name.as_str().starts_with("lambda$")
        {
            let m = &indy.implementation;
            out.push((m.owner, m.name, m.descriptor));
        }
    });
}

pub(crate) fn declared(model: &Model, m: &MemberRef, method: bool) -> Option<(ClassId, Flags)> {
    if method {
        let ids = model.methods_named(m.owner, m.name.as_str()).ok()?;
        ids.into_iter().find_map(|id| {
            let info = model.method(id)?;
            let inherited = id.class == m.owner
                || !info.flags.contains(Flags::STATIC)
                || !model
                    .complete(id.class)
                    .is_ok_and(|c| c.flags.contains(Flags::INTERFACE));
            (info.descriptor == m.descriptor && inherited).then_some((id.class, info.flags))
        })
    } else {
        match model.find_field(m.owner, m.name.as_str()).ok()? {
            merapi_model::FieldLookup::Found(f) => Some((f.class, model.field(f)?.flags)),
            _ => None,
        }
    }
}

fn enclosing_class(model: &Model, c: ClassId) -> Option<ClassId> {
    match model.complete(c).ok()?.nesting {
        merapi_model::Nesting::Member { outer } => Some(outer),
        merapi_model::Nesting::Local { enclosing }
        | merapi_model::Nesting::Anonymous { enclosing } => Some(enclosing),
        merapi_model::Nesting::TopLevel => None,
    }
}

fn protected_key(
    env: &Env<'_>,
    current: ClassId,
    m: &MemberRef,
    method: bool,
    receiver: Option<&Expr>,
) -> Option<Key> {
    if m.name.as_str() == "<init>" {
        return None;
    }
    let model = env.model;
    let (decl, flags) = env.declared(m, method)?;
    if !flags.contains(Flags::PROTECTED)
        || flags.contains(Flags::SYNTHETIC)
        || model.class_package(decl) == model.class_package(current)
    {
        return None;
    }
    let sub = |a: ClassId, b: ClassId| model.is_subclass(a, b).unwrap_or(false);
    let is_static = flags.contains(Flags::STATIC);
    let qualifier = match receiver {
        _ if is_static => None,
        Some(Expr {
            kind: ExprKind::This,
            ..
        }) => Some(current),
        Some(r) => r.ty.class_id(),
        None => None,
    };
    if sub(current, decl) && !qualifier.is_some_and(|q| !sub(q, current)) {
        return None;
    }
    let mut c = current;
    match qualifier {
        Some(q) => {
            while !sub(q, c) {
                c = enclosing_class(model, c)?;
            }
        }
        None => {
            while !sub(c, decl) {
                c = enclosing_class(model, c)?;
            }
        }
    }
    Some(Key {
        member: MemberRef { owner: c, ..*m },
        method,
        is_static,
        site: Some((TextSize::from(0), 0)),
    })
}

fn access_key(
    env: &Env<'_>,
    current: ClassId,
    m: &MemberRef,
    method: bool,
    receiver: Option<&Expr>,
    special: bool,
) -> Option<Key> {
    if m.owner != current && env.nest.contains(&m.owner) && m.name.as_str() != "<init>" {
        let flags = env
            .declared(m, method)
            .filter(|(c, _)| *c == m.owner)
            .map(|(_, f)| f);
        if let Some(flags) = flags
            && flags.contains(Flags::PRIVATE)
        {
            if !env.private || flags.contains(Flags::SYNTHETIC) {
                return None;
            }
            return Some(Key {
                member: *m,
                method,
                is_static: flags.contains(Flags::STATIC),
                site: None,
            });
        }
    }
    if special {
        return None;
    }
    protected_key(env, current, m, method, receiver)
}

fn member_flags(model: &Model, m: &MemberRef, method: bool) -> Option<Flags> {
    let info = model.complete(m.owner).ok()?;
    if method {
        info.methods
            .iter()
            .find(|x| x.name == m.name && x.descriptor == m.descriptor)
            .map(|x| x.flags)
    } else {
        info.fields
            .iter()
            .find(|x| x.name == m.name)
            .map(|x| x.flags)
    }
}

impl Scan<'_> {
    fn needs(
        &self,
        m: &MemberRef,
        method: bool,
        receiver: Option<&Expr>,
        special: bool,
    ) -> Option<Key> {
        access_key(self.env, self.current, m, method, receiver, special)
    }

    fn ctor(&mut self, m: &MemberRef, pos: TextSize) {
        if let Some(original) = self.env.access_ctors.get(m) {
            self.found.push((
                pos,
                Key {
                    member: *original,
                    method: true,
                    is_static: false,
                    site: None,
                },
                CTOR,
                Extra::None,
            ));
        }
    }

    fn target_key(&self, t: &Expr) -> Option<Key> {
        match &t.kind {
            ExprKind::Field {
                field, receiver, ..
            } => self.needs(field, false, Some(receiver), false),
            ExprKind::StaticField { field, .. } => self.needs(field, false, None, false),
            ExprKind::Seq { then, .. } if matches!(then.kind, ExprKind::StaticField { .. }) => {
                self.target_key(then)
            }
            _ => None,
        }
    }

    fn expr(&mut self, e: &Expr) {
        if e.constant.is_some() && !self.prunes {
            self.prunes =
                crate::lower::may_prune(e, self.current, Some(self.env.nest), !self.env.private);
        }
        if let ExprKind::Invoke { method, .. } = &e.kind
            && let Some(&(code, pos)) =
                self.env
                    .lower
                    .get(&(method.owner, method.name, method.descriptor))
            && code > 1
        {
            self.found.push((
                pos,
                Key {
                    member: *method,
                    method: true,
                    is_static: true,
                    site: None,
                },
                code,
                Extra::None,
            ));
        }
        match &e.kind {
            ExprKind::Field {
                receiver,
                field,
                inline,
                ..
            } => {
                let key = self.needs(field, false, Some(receiver), false);
                if inline.is_some() && e.constant.is_none() && key.is_some() {
                    self.prunes = true;
                    self.rewrites = true;
                }
                if inline.is_none()
                    && e.constant.is_none()
                    && let Some(k) = key
                {
                    self.found.push((e.pos, k.at(e.pos, 0), DEREF, Extra::None));
                }
                self.expr(receiver);
                return;
            }
            ExprKind::Seq { first, then }
                if let ExprKind::StaticField { field, .. } = &then.kind
                    && then.constant.is_some()
                    && self.needs(field, false, None, false).is_some() =>
            {
                self.prunes = true;
                self.rewrites = true;
                self.expr(first);
                return;
            }
            ExprKind::StaticField { field, .. } => {
                if e.constant.is_none()
                    && let Some(k) = self.needs(field, false, None, false)
                {
                    self.found.push((e.pos, k.at(e.pos, 0), DEREF, Extra::None));
                }
                return;
            }
            ExprKind::Invoke {
                method,
                receiver,
                args,
                ..
            } if method.name.as_str() == "<init>" => {
                self.construct(method, args, e.pos);
                if let Some(receiver) = receiver {
                    self.expr(receiver);
                }
                return;
            }
            ExprKind::New { ctor, args, .. } => {
                self.construct(ctor, args, e.pos);
                return;
            }
            ExprKind::Invoke {
                method,
                receiver,
                kind,
                args,
                ..
            } => {
                let start = self.found.len();
                for arg in args {
                    self.expr(arg);
                }
                let after_args = self.found.len();
                if let Some(receiver) = receiver {
                    self.expr(receiver);
                }
                if let Some(k) = self.needs(
                    method,
                    true,
                    receiver.as_deref(),
                    *kind == InvokeKind::Special,
                ) {
                    self.found.push((e.pos, k.at(e.pos, 0), DEREF, Extra::None));
                }
                if let Some(&(code, pos)) =
                    self.env
                        .lower
                        .get(&(method.owner, method.name, method.descriptor))
                    && code == 1
                {
                    self.found.push((
                        pos,
                        Key {
                            member: *method,
                            method: true,
                            is_static: true,
                            site: None,
                        },
                        code,
                        Extra::None,
                    ));
                }
                self.defer(args, start..after_args, e.pos, false);
                return;
            }
            ExprKind::Assign { target, value } => {
                if let Some(k) = self.target_key(target) {
                    self.found
                        .push((e.pos, k.at(e.pos, 0), ASSIGN, Extra::None));
                    self.receiver_of(target);
                    self.expr(value);
                    return;
                }
            }
            ExprKind::CompoundAssign {
                target,
                value,
                op,
                operand,
                dependent,
            } => {
                if let Some(k) = self.target_key(target) {
                    let view = view_of(self.env.model, &e.ty, k.member.descriptor);
                    let split = match view {
                        View::Same | View::Erased(None) => *dependent,
                        View::Boxed(_) | View::Erased(Some(_)) => {
                            *dependent || *operand != Operand::String
                        }
                    };
                    if split {
                        self.found
                            .push((e.pos, k.at(e.pos, 0), ASSIGN, Extra::None));
                        self.found.push((e.pos, k.at(e.pos, 1), DEREF, Extra::None));
                    } else {
                        self.found.push((
                            e.pos,
                            k.at(e.pos, 0),
                            compound_code(*op, *operand, long_count(*op, value)),
                            Extra::Compound(*op, *operand, long_count(*op, value)),
                        ));
                    }
                    self.receiver_of(target);
                    self.expr(value);
                    return;
                }
            }
            ExprKind::IncDec {
                target,
                increment,
                prefix,
                operand,
            } => {
                if let Some(k) = self.target_key(target) {
                    let code = match (*prefix, *increment) {
                        (true, true) => PREINC,
                        (true, false) => PREDEC,
                        (false, true) => POSTINC,
                        (false, false) => POSTDEC,
                    };
                    if matches!(
                        view_of(self.env.model, &e.ty, k.member.descriptor),
                        View::Boxed(_) | View::Erased(Some(_))
                    ) {
                        if *prefix {
                            self.found
                                .push((e.pos, k.at(e.pos, 0), ASSIGN, Extra::None));
                            self.found.push((e.pos, k.at(e.pos, 1), DEREF, Extra::None));
                        } else {
                            self.found.push((e.pos, k.at(e.pos, 0), DEREF, Extra::None));
                            self.found
                                .push((e.pos, k.at(e.pos, 1), ASSIGN, Extra::None));
                            self.found.push((e.pos, k.at(e.pos, 2), DEREF, Extra::None));
                        }
                    } else {
                        self.found
                            .push((e.pos, k.at(e.pos, 0), code, Extra::Inc(*operand)));
                    }
                    self.receiver_of(target);
                    return;
                }
            }
            _ => {}
        }
        e.for_each_child(&mut |c| self.expr(c));
        if let ExprKind::Lambda(l) = &e.kind {
            for s in &l.body.stmts {
                self.stmt(s);
            }
        }
    }

    fn construct(&mut self, ctor: &MemberRef, args: &[Expr], pos: TextSize) {
        let outer = self.env.outer_this.contains(&ctor.owner) && !args.is_empty();
        let (qualifier, explicit) = match outer {
            true => (args.first(), &args[1..]),
            false => (None, args),
        };
        let start = self.found.len();
        for arg in explicit {
            self.expr(arg);
        }
        let after_args = self.found.len();
        self.ctor(ctor, pos);
        if let Some(q) = qualifier {
            self.expr(q);
        }
        self.defer(explicit, start..after_args, pos, true);
    }

    fn defer(
        &mut self,
        args: &[Expr],
        arg_events: std::ops::Range<usize>,
        pos: TextSize,
        always: bool,
    ) {
        if arg_events.end == self.found.len() {
            return;
        }
        let defs = crate::lower::ClassDefScan {
            model: self.env.model,
            scan_lambdas: true,
        };
        let mut classes = Vec::new();
        let mut lambdas = Vec::new();
        for arg in args {
            defs.class_defs_in(arg, &mut classes);
            lambda_impls(arg, &mut lambdas);
        }
        if !always && arg_events.is_empty() && classes.is_empty() && lambdas.is_empty() {
            return;
        }
        self.after.push(Deferred {
            late: arg_events.end..self.found.len(),
            args: arg_events,
            pos,
            classes,
            lambdas,
        });
    }

    fn receiver_of(&mut self, t: &Expr) {
        if let ExprKind::Field { receiver, .. }
        | ExprKind::Seq {
            first: receiver, ..
        } = &t.kind
        {
            self.expr(receiver);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        s.visit_parts(&mut |part| match part {
            crate::walk::Part::Expr(e) => self.expr(e),
            crate::walk::Part::Stmt(st) => self.stmt(st),
        });
    }
}

struct Accessor {
    owner: ClassId,
    name: Symbol,
    descriptor: Symbol,
    key: Key,
    code: u32,
    extra: Extra,
}

struct Rewrite<'a> {
    model: &'a Model,
    env: &'a Env<'a>,
    bases: &'a rustc_hash::FxHashSet<(MemberRef, bool, bool)>,
    temp_base: std::cell::Cell<u32>,
    temps: std::cell::RefCell<Vec<LocalVar>>,
    current: ClassId,
    names: &'a FxHashMap<(Key, u32), (Symbol, Symbol)>,
}

pub(crate) fn updates_in_place(e: &Expr) -> bool {
    matches!(
        e.kind,
        ExprKind::CompoundAssign { .. } | ExprKind::IncDec { prefix: true, .. }
    )
}

fn object_method(method: &MemberRef) -> bool {
    matches!(
        (method.name.as_str(), method.descriptor.as_str()),
        ("hashCode", "()I")
            | ("equals", "(Ljava/lang/Object;)Z")
            | ("toString", "()Ljava/lang/String;")
    )
}

fn stores_in_place(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Assign { .. } => true,
        ExprKind::Let { expr, .. } => stores_in_place(expr),
        _ => updates_in_place(e),
    }
}

pub(crate) fn widens(model: &Model, from: &Type, to: &Type) -> bool {
    from == to
        || matches!((from.class_id(), to.class_id()), (Some(from), Some(to))
            if model.is_subclass(from, to).unwrap_or(false))
}

fn cast(e: Expr, ty: Type) -> Expr {
    let pos = e.pos;
    Expr::new(ExprKind::CheckCast(Box::new(e)), ty, pos)
}

fn assign(target: Expr, value: Expr) -> Expr {
    let ty = target.ty.clone();
    let pos = value.pos;
    Expr::new(
        ExprKind::Assign {
            target: Box::new(target),
            value: Box::new(value),
        },
        ty,
        pos,
    )
}

fn seq(first: Option<Expr>, then: Expr) -> Expr {
    match first {
        Some(first) => {
            let ty = then.ty.clone();
            let pos = then.pos;
            Expr::new(
                ExprKind::Seq {
                    first: Box::new(first),
                    then: Box::new(then),
                },
                ty,
                pos,
            )
        }
        None => then,
    }
}

fn keep_annos(mut e: Expr, annos: Vec<crate::annotate::TypeAnno>) -> Expr {
    if !annos.is_empty() {
        e.annos.extend(annos);
    }
    e
}

fn pure(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::This | ExprKind::Local(_) | ExprKind::Const | ExprKind::Null => true,
        ExprKind::Field { receiver, .. } => pure(receiver),
        ExprKind::CheckCast(inner) => pure(inner),
        _ => false,
    }
}

impl Rewrite<'_> {
    fn temp(&self, ty: Type, pos: TextSize) -> Expr {
        let mut temps = self.temps.borrow_mut();
        let id = LocalId(self.temp_base.get() + temps.len() as u32);
        temps.push(LocalVar {
            name: Symbol::intern("access$tmp"),
            ty: ty.clone(),
            pos,
            synthetic: true,
            is_final: false,
            constant: false,
            kind: VarKind::Local,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        });
        Expr::new(ExprKind::Local(id), ty, pos)
    }

    fn once(&self, recv: Vec<Expr>) -> (Option<Expr>, Vec<Expr>) {
        let mut recv = recv;
        for r in recv.iter_mut() {
            self.expr(r);
        }
        match recv.pop() {
            Some(r) if !pure(&r) => {
                let t = self.temp(r.ty.clone(), r.pos);
                let store = assign(t.clone(), r);
                (Some(store), vec![t])
            }
            Some(r) => (None, vec![r]),
            None => (None, Vec::new()),
        }
    }

    fn boxed_op(
        &self,
        field_prim: PrimitiveType,
        read: Expr,
        op: BinaryOp,
        p: PrimitiveType,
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
        let lhs = crate::attr::convert_prim(unboxed, field_prim, p);
        let bin = Expr::new(
            ExprKind::Binary {
                op,
                operand: p,
                lhs: Box::new(lhs),
                rhs: Box::new(value),
            },
            Type::Primitive(p),
            pos,
        );
        let narrowed = crate::attr::convert_prim(bin, p, field_prim);
        Expr::new(
            ExprKind::Box {
                expr: Box::new(narrowed),
                prim: field_prim,
            },
            Type::class(self.box_class(field_prim)),
            pos,
        )
    }

    fn box_class(&self, p: PrimitiveType) -> ClassId {
        self.model
            .find(crate::types::box_name(p))
            .unwrap_or_else(|| self.model.object_class())
    }

    fn line_pos(&self, target: &Expr) -> TextSize {
        match !self.env.moved.is_empty() && self.env.moved.contains(&target.pos) {
            true => target.start(),
            false => target.pos,
        }
    }

    fn receives_update(&self, receiver: &Expr) -> bool {
        match &receiver.kind {
            ExprKind::CheckCast(v) if v.pos == receiver.pos => {
                receiver.literal && stores_in_place(v) || self.is_lowered_update(v)
            }
            ExprKind::Invoke { .. } => self.is_lowered_update(receiver),
            _ => stores_in_place(receiver),
        }
    }

    fn is_lowered_update(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Invoke { method, receiver: None, .. }
            if self.env.lower.get(&(method.owner, method.name, method.descriptor))
                .is_some_and(|(code, _)| *code != 1))
    }

    fn call_on_object(&self, e: &mut Expr) {
        let object = self.model.object_class();
        let ExprKind::Invoke {
            kind,
            receiver: Some(r),
            method,
            ..
        } = &mut e.kind
        else {
            return;
        };
        if method.owner != object && !object_method(method) {
            return;
        }
        let stored = match &mut r.kind {
            ExprKind::CheckCast(v) if !r.literal => v,
            _ => r,
        };
        if stored.ty.class_id() == Some(object) && !matches!(stored.kind, ExprKind::CheckCast(_)) {
            let stored = std::mem::replace(&mut **stored, Expr::error(e.pos));
            **r = stored;
            *kind = InvokeKind::Virtual;
            method.owner = object;
            method.owner_is_interface = false;
        }
    }

    fn reads_moved(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Field { .. } | ExprKind::StaticField { .. } => {
                self.env.moved.contains(&e.pos)
            }
            _ => e.leading().is_some_and(|e| self.reads_moved(e)),
        }
    }

    fn access_start(&self, e: &Expr) -> Option<TextSize> {
        match &e.kind {
            ExprKind::Invoke {
                method,
                receiver: None,
                args,
                ..
            } if method.name.as_str().starts_with("access$") => {
                let lowered = (method.owner, method.name, method.descriptor);
                let instance = self.env.lower.contains_key(&lowered) && !args.is_empty();
                Some(if instance { e.pos } else { e.start() })
            }
            _ => self.access_start(e.leading()?),
        }
    }

    fn call_at(
        &self,
        key: Key,
        code: u32,
        args: Vec<Expr>,
        ty: Type,
        (pos, line, start): (TextSize, TextSize, TextSize),
    ) -> Expr {
        let mut call = self.call(key, code, args, ty, pos);
        call.pos = line;
        call.set_start(if key.is_static { start } else { line });
        call
    }

    fn call(&self, key: Key, code: u32, mut args: Vec<Expr>, ty: Type, pos: TextSize) -> Expr {
        for a in args.iter_mut() {
            self.expr(a);
        }
        self.invoke(key.at(pos, 0), code, args, ty, pos)
    }

    fn invoke(&self, key: Key, code: u32, args: Vec<Expr>, ty: Type, pos: TextSize) -> Expr {
        let Some(&(name, descriptor)) = self.names.get(&(key, code)) else {
            debug_assert!(false, "no access method for {key:?} code {code}");
            return Expr::error(pos);
        };
        Expr::new(
            ExprKind::Invoke {
                kind: InvokeKind::Static,
                receiver: None,
                method: MemberRef {
                    owner: key.member.owner,
                    name,
                    descriptor,
                    owner_is_interface: false,
                },
                args,
                thrown: Box::new([]),
                param_types: Box::new([]),
            },
            ty,
            pos,
        )
    }

    fn key(
        &self,
        m: &MemberRef,
        method: bool,
        receiver: Option<&Expr>,
        special: bool,
    ) -> Option<Key> {
        let k = access_key(self.env, self.current, m, method, receiver, special)?;
        self.bases
            .contains(&(k.member, k.method, k.site.is_some()))
            .then_some(k)
    }

    fn split(&self, target: Expr) -> (Option<Key>, Vec<Expr>, Type, Expr) {
        let ty = target.ty.clone();
        let annos = target.annos;
        match target.kind {
            ExprKind::Field {
                receiver,
                field,
                named,
                inline,
            } => match self.key(&field, false, Some(receiver.as_ref()), false) {
                Some(k) => (Some(k), vec![*receiver], ty, Expr::error(target.pos)),
                None => (
                    None,
                    Vec::new(),
                    ty.clone(),
                    Expr {
                        kind: ExprKind::Field {
                            receiver,
                            field,
                            named,
                            inline,
                        },
                        ty,
                        constant: target.constant,
                        pos: target.pos,
                        annos,
                        literal: target.literal,
                        before: target.before,
                    },
                ),
            },
            ExprKind::StaticField {
                field,
                named,
                simple,
            } => match self.key(&field, false, None, false) {
                Some(k) => (Some(k), Vec::new(), ty, Expr::error(target.pos)),
                None => (
                    None,
                    Vec::new(),
                    ty.clone(),
                    Expr {
                        kind: ExprKind::StaticField {
                            field,
                            named,
                            simple,
                        },
                        ty,
                        constant: target.constant,
                        pos: target.pos,
                        annos,
                        literal: target.literal,
                        before: target.before,
                    },
                ),
            },
            kind => (
                None,
                Vec::new(),
                ty.clone(),
                Expr {
                    kind,
                    ty,
                    constant: target.constant,
                    pos: target.pos,
                    annos,
                    literal: target.literal,
                    before: target.before,
                },
            ),
        }
    }

    fn expr(&self, e: &mut Expr) {
        let pos = e.pos;
        let ty = e.ty.clone();
        let taken = std::mem::replace(e, Expr::error(pos));
        *e = self.rewrite(taken, ty, pos);
    }

    fn static_target_qualifier(&self, e: &mut Expr) -> Option<Expr> {
        let (ExprKind::Assign { target, .. }
        | ExprKind::CompoundAssign { target, .. }
        | ExprKind::IncDec { target, .. }) = &mut e.kind
        else {
            return None;
        };
        let ExprKind::Seq { first, then } = &mut target.kind else {
            return None;
        };
        let ExprKind::StaticField { field, .. } = &then.kind else {
            return None;
        };
        self.key(field, false, None, false)?;
        let pos = target.pos;
        let first = std::mem::replace(&mut **first, Expr::error(pos));
        let then = std::mem::replace(&mut **then, Expr::error(pos));
        **target = then;
        Some(first)
    }

    fn rewrite(&self, mut e: Expr, ty: Type, pos: TextSize) -> Expr {
        let (line, start) = match &e.kind {
            ExprKind::Field { .. } | ExprKind::StaticField { .. } => (self.line_pos(&e), e.start()),
            _ => (pos, pos),
        };
        if let Some(mut first) = self.static_target_qualifier(&mut e) {
            self.expr(&mut first);
            let then = self.rewrite(e, ty.clone(), pos);
            return Expr::new(
                ExprKind::Seq {
                    first: Box::new(first),
                    then: Box::new(then),
                },
                ty,
                pos,
            );
        }
        let annos = e.annos;
        match e.kind {
            ExprKind::Field {
                receiver,
                field,
                named,
                inline,
            } if e.constant.is_none() => {
                if inline.is_some()
                    && access_key(
                        self.env,
                        self.current,
                        &field,
                        false,
                        Some(&receiver),
                        false,
                    )
                    .is_some()
                {
                    let constant = inline.as_ref().map(|c| (**c).clone());
                    Expr {
                        kind: ExprKind::Field {
                            receiver,
                            field,
                            named,
                            inline,
                        },
                        ty,
                        constant,
                        pos,
                        annos,
                        literal: false,
                        before: [0; 3],
                    }
                } else if inline.is_none()
                    && let Some(k) = self.key(&field, false, Some(receiver.as_ref()), false)
                {
                    keep_annos(
                        self.call_at(k, DEREF, vec![*receiver], ty, (pos, line, start)),
                        annos,
                    )
                } else {
                    let mut out = Expr {
                        kind: ExprKind::Field {
                            receiver,
                            field,
                            named,
                            inline,
                        },
                        ty,
                        constant: None,
                        pos,
                        annos,
                        literal: false,
                        before: [0; 3],
                    };
                    if let ExprKind::Field { receiver, .. } = &mut out.kind {
                        self.expr(receiver);
                    }
                    out
                }
            }
            ExprKind::Seq { first, then }
                if let ExprKind::StaticField { field, .. } = &then.kind
                    && then.constant.is_some()
                    && access_key(self.env, self.current, field, false, None, false).is_some() =>
            {
                let ExprKind::StaticField { field, .. } = then.kind else {
                    unreachable!();
                };
                let constant = then.constant.expect("static super constant");
                let mut out = Expr::new(
                    ExprKind::Field {
                        receiver: first,
                        field,
                        named: false,
                        inline: Some(Box::new(constant.clone())),
                    },
                    ty,
                    pos,
                );
                out.constant = Some(constant);
                keep_annos(out, annos)
            }
            ExprKind::StaticField {
                field,
                named,
                simple,
            } if e.constant.is_none() => match self.key(&field, false, None, false) {
                Some(k) => keep_annos(
                    self.call_at(k, DEREF, Vec::new(), ty, (pos, line, start)),
                    annos,
                ),
                None => Expr {
                    kind: ExprKind::StaticField {
                        field,
                        named,
                        simple,
                    },
                    ty,
                    constant: None,
                    pos,
                    annos,
                    literal: false,
                    before: [0; 3],
                },
            },
            ExprKind::Invoke {
                kind,
                receiver,
                method,
                args,
                thrown,
                param_types,
            } if self
                .key(
                    &method,
                    true,
                    receiver.as_deref(),
                    kind == InvokeKind::Special,
                )
                .is_some() =>
            {
                let k = self
                    .key(
                        &method,
                        true,
                        receiver.as_deref(),
                        kind == InvokeKind::Special,
                    )
                    .unwrap_or(Key {
                        member: method,
                        method: true,
                        is_static: true,
                        site: None,
                    });
                let mut all = Vec::new();
                if let Some(r) = receiver {
                    all.push(*r);
                }
                all.extend(args);
                let _ = (kind, thrown, param_types);
                keep_annos(self.call(k, DEREF, all, ty, pos), annos)
            }
            ExprKind::Assign { target, value } => {
                let (line, start) = (self.line_pos(&target), target.start());
                let (k, recv, fty, target) = self.split(*target);
                match k {
                    Some(k) => {
                        let mut args = recv;
                        args.push(*value);
                        keep_annos(
                            self.call_at(k, ASSIGN, args, fty, (pos, line, start)),
                            annos,
                        )
                    }
                    None => {
                        let mut t = target;
                        self.inner(&mut t);
                        let mut v = *value;
                        self.expr(&mut v);
                        keep_annos(
                            Expr::new(
                                ExprKind::Assign {
                                    target: Box::new(t),
                                    value: Box::new(v),
                                },
                                ty,
                                pos,
                            ),
                            annos,
                        )
                    }
                }
            }
            ExprKind::CompoundAssign {
                op,
                operand,
                target,
                value,
                dependent,
            } => {
                let (line, start) = (self.line_pos(&target), target.start());
                let (k, recv, fty, target) = self.split(*target);
                let view = k.map_or(View::Same, |k| {
                    view_of(self.model, &ty, k.member.descriptor)
                });
                match k {
                    Some(k) if dependent && matches!(view, View::Same | View::Erased(None)) => {
                        let erased = view != View::Same;
                        let as_view = |e: Expr| if erased { cast(e, ty.clone()) } else { e };
                        let (store, recv) = self.once(recv);
                        let mut v = *value;
                        self.expr(&mut v);
                        let read =
                            self.invoke(k.at(pos, 1), DEREF, recv.clone(), fty.clone(), line);
                        let sum = combined(op, operand, as_view(read), v, ty.clone(), pos);
                        let mut args = recv;
                        args.push(sum);
                        let update = self.invoke(k.at(pos, 0), ASSIGN, args, fty, line);
                        keep_annos(seq(store, update), annos)
                    }
                    Some(k)
                        if matches!(view, View::Boxed(_) | View::Erased(Some(_)))
                            && operand != Operand::String =>
                    {
                        let Operand::Prim(p) = operand else {
                            return Expr::error(pos);
                        };
                        let field_prim = match view {
                            View::Boxed(f) | View::Erased(Some(f)) => f,
                            _ => p,
                        };
                        let erased = matches!(view, View::Erased(_));
                        let (store, recv) = self.once(recv);
                        let mut v = *value;
                        self.expr(&mut v);
                        let read =
                            self.invoke(k.at(pos, 1), DEREF, recv.clone(), fty.clone(), line);
                        let read = if erased { cast(read, ty.clone()) } else { read };
                        let combined = self.boxed_op(field_prim, read, op, p, v, pos);
                        let mut args = recv;
                        args.push(combined);
                        let update = self.invoke(k.at(pos, 0), ASSIGN, args, fty, line);
                        keep_annos(seq(store, update), annos)
                    }
                    Some(k) => {
                        let mut args = recv;
                        let value = *value;
                        let value = match (operand, &value.ty) {
                            (Operand::String, Type::Primitive(_)) => {
                                crate::lower::string_value_of(self.model, value)
                            }
                            _ => value,
                        };
                        let long = long_count(op, &value);
                        let code = compound_code(op, operand, long);
                        let value = match value.kind {
                            ExprKind::Convert { expr, .. } if long => *expr,
                            kind => Expr { kind, ..value },
                        };
                        args.push(value);
                        keep_annos(self.call_at(k, code, args, fty, (pos, line, start)), annos)
                    }
                    None => {
                        let mut t = target;
                        self.inner(&mut t);
                        let mut v = *value;
                        self.expr(&mut v);
                        keep_annos(
                            Expr::new(
                                ExprKind::CompoundAssign {
                                    op,
                                    operand,
                                    dependent,
                                    target: Box::new(t),
                                    value: Box::new(v),
                                },
                                ty,
                                pos,
                            ),
                            annos,
                        )
                    }
                }
            }
            ExprKind::IncDec {
                target,
                increment,
                prefix,
                operand,
            } => {
                let (line, start) = (self.line_pos(&target), target.start());
                let (k, recv, fty, target) = self.split(*target);
                let view = k.map_or(View::Same, |k| {
                    view_of(self.model, &ty, k.member.descriptor)
                });
                match k {
                    Some(k) if matches!(view, View::Boxed(_) | View::Erased(Some(_))) => {
                        let erased = matches!(view, View::Erased(_));
                        let field_prim = match view {
                            View::Boxed(f) | View::Erased(Some(f)) => f,
                            _ => operand,
                        };
                        let as_view = |e: Expr| if erased { cast(e, ty.clone()) } else { e };
                        let (store, recv) = self.once(recv);
                        let one =
                            Expr::constant(Const::Int(1), Type::Primitive(PrimitiveType::Int), pos);
                        let op = if increment {
                            BinaryOp::Add
                        } else {
                            BinaryOp::Sub
                        };
                        let p = crate::types::binary_promote(operand, PrimitiveType::Int);
                        let one = crate::attr::convert_prim(one, PrimitiveType::Int, p);
                        let (update_at, read_at) = if prefix { (0, 1) } else { (1, 2) };
                        let read = as_view(self.invoke(
                            k.at(pos, read_at),
                            DEREF,
                            recv.clone(),
                            fty.clone(),
                            line,
                        ));
                        let combined = self.boxed_op(field_prim, read, op, p, one, pos);
                        let mut args = recv.clone();
                        args.push(combined);
                        let update =
                            self.invoke(k.at(pos, update_at), ASSIGN, args, fty.clone(), line);
                        if prefix {
                            keep_annos(seq(store, update), annos)
                        } else {
                            let old_ty = if erased { ty.clone() } else { fty.clone() };
                            let old = self.temp(old_ty, pos);
                            let read =
                                as_view(self.invoke(k.at(pos, 0), DEREF, recv, fty.clone(), line));
                            let rest = seq(Some(update), old.clone());
                            keep_annos(seq(store, seq(Some(assign(old, read)), rest)), annos)
                        }
                    }
                    Some(k) => {
                        let code = match (prefix, increment) {
                            (true, true) => PREINC,
                            (true, false) => PREDEC,
                            (false, true) => POSTINC,
                            (false, false) => POSTDEC,
                        };
                        keep_annos(self.call_at(k, code, recv, fty, (pos, line, start)), annos)
                    }
                    None => {
                        let mut t = target;
                        self.inner(&mut t);
                        keep_annos(
                            Expr::new(
                                ExprKind::IncDec {
                                    target: Box::new(t),
                                    increment,
                                    prefix,
                                    operand,
                                },
                                ty,
                                pos,
                            ),
                            annos,
                        )
                    }
                }
            }
            kind => {
                let mut out = Expr {
                    kind,
                    ty,
                    constant: e.constant,
                    pos,
                    annos,
                    literal: e.literal,
                    before: e.before,
                };
                let stored = match &out.kind {
                    ExprKind::CheckCast(v) if out.literal && stores_in_place(v) => {
                        Some(v.ty.clone())
                    }
                    ExprKind::Let { expr, .. } if stores_in_place(expr) => Some(expr.ty.clone()),
                    _ => None,
                };
                let moved = matches!(&out.kind,
                    ExprKind::Box { expr, .. } | ExprKind::Unbox { expr, .. }
                        if !self.env.moved.is_empty() && self.reads_moved(expr));
                let receiver = matches!(&out.kind,
                    ExprKind::Invoke { receiver: Some(r), .. } if self.receives_update(r));
                self.inner(&mut out);
                if receiver {
                    self.call_on_object(&mut out);
                }
                match &out.kind {
                    ExprKind::CheckCast(v) if stored.as_ref().is_some_and(|ty| *ty != v.ty) => {
                        out.literal = widens(self.model, &v.ty, &out.ty);
                    }
                    ExprKind::Let { expr, .. }
                        if stored.as_ref().is_some_and(|ty| *ty != expr.ty) =>
                    {
                        out.ty = expr.ty.clone();
                    }
                    ExprKind::Box { expr, .. } | ExprKind::Unbox { expr, .. } if !moved => {
                        if let Some(start) = self.access_start(expr) {
                            out.pos = start;
                            out.set_start(start);
                        }
                    }
                    _ => {}
                }
                out
            }
        }
    }

    fn inner(&self, e: &mut Expr) {
        if let ExprKind::Lambda(l) = &mut e.kind {
            for s in l.body.stmts.iter_mut() {
                self.stmt(s);
            }
            return;
        }
        e.for_each_child_mut(&mut |c| self.expr(c));
    }

    fn stmt(&self, s: &mut Stmt) {
        s.for_each_part_mut(&mut |e| self.expr(e), &mut |st| self.stmt(st));
    }
}

fn rename_access_expr(e: &mut Expr, rename: &FxHashMap<(ClassId, Symbol, Symbol), Symbol>) {
    match &mut e.kind {
        ExprKind::Invoke {
            method,
            receiver,
            args,
            ..
        } => {
            if let Some(name) = rename.get(&(method.owner, method.name, method.descriptor)) {
                method.name = *name;
            }
            if let Some(receiver) = receiver {
                rename_access_expr(receiver, rename);
            }
            for a in args {
                rename_access_expr(a, rename);
            }
        }
        ExprKind::Lambda(l) => {
            l.body
                .stmts
                .iter_mut()
                .for_each(|s| rename_access_stmt(s, rename));
        }
        ExprKind::Switch(sw) => {
            rename_access_expr(&mut sw.selector, rename);
            for c in &mut sw.cases {
                if let Some(g) = &mut c.guard {
                    rename_access_expr(g, rename);
                }
                c.stmts
                    .iter_mut()
                    .for_each(|s| rename_access_stmt(s, rename));
            }
        }
        ExprKind::Let { stmts, expr } => {
            stmts.iter_mut().for_each(|s| rename_access_stmt(s, rename));
            rename_access_expr(expr, rename);
        }
        _ => e.for_each_child_mut(&mut |c| rename_access_expr(c, rename)),
    }
}

fn rename_access_stmt(s: &mut Stmt, rename: &FxHashMap<(ClassId, Symbol, Symbol), Symbol>) {
    s.for_each_part_mut(&mut |e| rename_access_expr(e, rename), &mut |st| {
        rename_access_stmt(st, rename)
    });
}

pub(crate) fn declared_throws(model: &Model, method: &MemberRef) -> Vec<Type> {
    let mut class = Some(method.owner);
    while let Some(info) = class.and_then(|c| model.complete(c).ok()) {
        if let Some(m) = info
            .methods
            .iter()
            .find(|m| m.name == method.name && m.descriptor == method.descriptor)
        {
            return m.throws.to_vec();
        }
        class = info.superclass_id();
    }
    Vec::new()
}

fn accessor_body(model: &Model, a: &Accessor, pos: TextSize) -> MethodUnit {
    let key = a.key;
    let (params, ret) = descriptor_types(model, Some(a.owner), a.descriptor.as_str());
    let locals: Vec<LocalVar> = params
        .iter()
        .enumerate()
        .map(|(i, t)| LocalVar {
            name: Symbol::intern(&format!("x{i}")),
            ty: t.clone(),
            pos,
            synthetic: false,
            is_final: false,
            constant: false,
            kind: VarKind::Param,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        })
        .collect();
    let local = |i: usize| Expr::new(ExprKind::Local(LocalId(i as u32)), params[i].clone(), pos);
    let ids: Vec<LocalId> = (0..params.len()).map(|i| LocalId(i as u32)).collect();
    let value = if key.method {
        let (mparams, mret) = descriptor_types(
            model,
            Some(key.member.owner),
            key.member.descriptor.as_str(),
        );
        let skip = usize::from(!key.is_static);
        let args: Vec<Expr> = (skip..params.len()).map(local).collect();
        let private =
            member_flags(model, &key.member, true).is_some_and(|f| f.contains(Flags::PRIVATE));
        Expr::new(
            ExprKind::Invoke {
                kind: if key.is_static {
                    InvokeKind::Static
                } else if private {
                    InvokeKind::Special
                } else {
                    InvokeKind::Virtual
                },
                receiver: (!key.is_static).then(|| Box::new(local(0))),
                method: key.member,
                args,
                thrown: Box::new([]),
                param_types: mparams.into_boxed_slice(),
            },
            mret,
            pos,
        )
    } else {
        let fty = ret.clone();
        let target = if key.is_static {
            Expr::new(
                ExprKind::StaticField {
                    field: key.member,
                    named: false,
                    simple: false,
                },
                fty.clone(),
                pos,
            )
        } else {
            Expr::new(
                ExprKind::Field {
                    receiver: Box::new(local(0)),
                    field: key.member,
                    named: false,
                    inline: None,
                },
                fty.clone(),
                pos,
            )
        };
        let prim = match (&fty, a.extra) {
            (_, Extra::Inc(p)) => p,
            (Type::Primitive(p), _) => *p,
            _ => PrimitiveType::Int,
        };
        if let Extra::Compound(op, operand, long) = a.extra {
            let count = local(params.len() - 1);
            let count = if long {
                crate::attr::convert_prim(count, PrimitiveType::Long, PrimitiveType::Int)
            } else {
                count
            };
            let value = Expr::new(
                ExprKind::CompoundAssign {
                    op,
                    operand: access_operand(operand),
                    dependent: false,
                    target: Box::new(target),
                    value: Box::new(count),
                },
                fty.clone(),
                pos,
            );
            return finish(a, value, ret, ids, locals, Vec::new(), pos);
        }
        match a.code {
            ASSIGN => Expr::new(
                ExprKind::Assign {
                    target: Box::new(target),
                    value: Box::new(local(params.len() - 1)),
                },
                fty,
                pos,
            ),
            PREINC | PREDEC | POSTINC | POSTDEC => Expr::new(
                ExprKind::IncDec {
                    target: Box::new(target),
                    increment: matches!(a.code, PREINC | POSTINC),
                    prefix: matches!(a.code, PREINC | PREDEC),
                    operand: prim,
                },
                fty,
                pos,
            ),
            _ => target,
        }
    };
    let throws = if key.method {
        declared_throws(model, &key.member)
    } else {
        Vec::new()
    };
    finish(a, value, ret, ids, locals, throws, pos)
}

fn finish(
    a: &Accessor,
    value: Expr,
    ret: Type,
    ids: Vec<LocalId>,
    locals: Vec<LocalVar>,
    throws: Vec<Type>,
    pos: TextSize,
) -> MethodUnit {
    let stmts = if matches!(ret, Type::Void) {
        vec![
            Stmt {
                kind: StmtKind::Expr(value),
                pos,
            },
            Stmt {
                kind: StmtKind::Return(None),
                pos,
            },
        ]
    } else {
        vec![Stmt {
            kind: StmtKind::Return(Some(value)),
            pos,
        }]
    };
    MethodUnit {
        name: a.name,
        descriptor: a.descriptor,
        flags: Flags(Flags::STATIC.0 | Flags::SYNTHETIC.0),
        kind: MethodKind::Method,
        ret,
        params: ids,
        locals,
        body: Some(Block { stmts, end: pos }),
        pos,
        header_end: pos,
        body_pos: pos,
        throws,
        signature: None,
        frame: 0,
        param_flags: Vec::new(),
        param_names: Vec::new(),
        param_annos: Vec::new(),
    }
}

struct Nested<'a> {
    units: &'a [ClassUnit],
    found: &'a [(TextSize, Key, u32, Extra)],
    lambdas: &'a FxHashMap<LambdaKey, (std::ops::Range<usize>, usize, usize)>,
    classes: &'a FxHashMap<ClassId, TextSize>,
    defs: crate::lower::ClassDefScan<'a>,
}

impl Nested<'_> {
    fn lambda_last(&self, key: &LambdaKey, depth: u32) -> Option<TextSize> {
        let (range, ui, mi) = self.lambdas.get(key)?;
        let mut last = self.found[range.clone()].iter().map(|(p, ..)| *p).max();
        let body = self.units[*ui].methods[*mi].body.as_ref()?;
        if depth > 16 {
            return last;
        }
        let mut classes = Vec::new();
        let mut lambdas = Vec::new();
        for s in &body.stmts {
            self.defs.class_defs_in_stmt(s, &mut classes);
        }
        crate::nested::walk_stmts(&body.stmts, &mut |e, _| {
            if let ExprKind::Indy(indy) = &e.kind
                && indy.implementation.name.as_str().starts_with("lambda$")
            {
                let m = &indy.implementation;
                lambdas.push((m.owner, m.name, m.descriptor));
            }
        });
        for c in &classes {
            last = last.max(self.classes.get(c).copied());
        }
        for l in &lambdas {
            last = last.max(self.lambda_last(l, depth + 1));
        }
        last
    }
}

pub fn private_access(model: &Model, units: &mut Vec<ClassUnit>, major_version: u16, javac: u32) {
    let private = major_version < 55;
    let (access_ctors, mut ctor_bodies) = if private {
        crate::accessctor::access_constructors(model, units, major_version)
    } else {
        Default::default()
    };
    let mut lower: FxHashMap<(ClassId, Symbol, Symbol), (u32, TextSize)> = FxHashMap::default();
    for u in units.iter() {
        for a in &u.lower_accesses {
            lower.insert((u.class, a.name, a.descriptor), (a.code, a.pos));
        }
    }
    let nest: Vec<ClassId> = units.iter().map(|u| u.class).collect();
    let env = Env {
        model,
        nest: &nest,
        private,
        access_ctors: &access_ctors,
        outer_this: units
            .iter()
            .filter(|u| u.nest.has_outer_this)
            .map(|u| u.class)
            .collect(),
        lower,
        moved: units
            .iter_mut()
            .flat_map(|u| std::mem::take(&mut u.moved_updates))
            .collect(),
        decls: std::cell::RefCell::new(FxHashMap::default()),
    };
    let mut found = Vec::new();
    let mut unit_ranges = Vec::with_capacity(units.len());
    let mut prunes = Vec::with_capacity(units.len());
    let mut rewrites = false;
    let mut after: Vec<Deferred> = Vec::new();
    let mut last_event: FxHashMap<ClassId, TextSize> = FxHashMap::default();
    let mut lambda_ranges: FxHashMap<LambdaKey, (std::ops::Range<usize>, usize, usize)> =
        FxHashMap::default();
    for (ui, u) in units.iter().enumerate() {
        let mut scan = Scan {
            env: &env,
            current: u.class,
            found: Vec::new(),
            after: Vec::new(),
            prunes: false,
            rewrites: false,
        };
        let offset = found.len();
        for init in &u.initializers {
            match init {
                Initializer::Field { value, .. } => scan.expr(value),
                Initializer::Block { body, .. } => body.stmts.iter().for_each(|s| scan.stmt(s)),
            }
        }
        for (mi, m) in u.methods.iter().enumerate() {
            let before = scan.found.len();
            if let Some(b) = &m.body {
                b.stmts.iter().for_each(|s| scan.stmt(s));
            }
            if m.name.as_str().starts_with("lambda$") {
                let range = offset + before..offset + scan.found.len();
                lambda_ranges.insert((u.class, m.name, m.descriptor), (range, ui, mi));
            }
        }
        if let Some(last) = scan.found.iter().map(|(p, ..)| *p).max() {
            last_event.insert(u.class, last);
        }
        let shift = |r: std::ops::Range<usize>| r.start + offset..r.end + offset;
        after.extend(scan.after.into_iter().map(|d| Deferred {
            args: shift(d.args),
            late: shift(d.late),
            ..d
        }));
        found.extend(scan.found);
        unit_ranges.push(offset..found.len());
        prunes.push(scan.prunes);
        rewrites |= scan.rewrites;
    }
    for (u, p) in units.iter_mut().zip(prunes) {
        u.pruned_refs = p;
    }
    if found.is_empty() && ctor_bodies.is_empty() && !rewrites {
        return;
    }
    let outer_of: FxHashMap<ClassId, ClassId> = units
        .iter()
        .filter_map(|u| u.nest.outer.map(|o| (u.class, o)))
        .collect();
    let mut nested_last: FxHashMap<ClassId, TextSize> = FxHashMap::default();
    for (&class, &last) in &last_event {
        let mut cur = Some(class);
        while let Some(c) = cur {
            let at = nested_last.entry(c).or_insert(last);
            *at = (*at).max(last);
            cur = outer_of.get(&c).copied();
        }
    }
    let mut anchored = vec![false; found.len()];
    let nested = Nested {
        units,
        found: &found,
        lambdas: &lambda_ranges,
        classes: &nested_last,
        defs: crate::lower::ClassDefScan {
            model,
            scan_lambdas: true,
        },
    };
    let mut anchors = Vec::with_capacity(after.len());
    for d in &after {
        let mut anchor = d.pos;
        for c in &d.classes {
            anchor = anchor.max(nested.classes.get(c).copied().unwrap_or(anchor));
        }
        if javac >= crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE {
            for l in &d.lambdas {
                anchor = anchor.max(nested.lambda_last(l, 0).unwrap_or(anchor));
            }
        }
        anchors.push(anchor);
    }
    for (d, anchor) in after.into_iter().zip(anchors) {
        let anchor = found[d.args].iter().fold(anchor, |at, (p, ..)| at.max(*p));
        for i in d.late {
            found[i].0 = anchor;
            anchored[i] = true;
        }
    }
    let mut own: Vec<Option<(TextSize, u32, usize)>> = vec![None; found.len()];
    let mut moved: Vec<Option<(u32, TextSize, usize)>> = vec![None; found.len()];
    if javac < crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE {
        let depth_of = |class: ClassId| {
            let mut depth = 0u32;
            let mut cur = outer_of.get(&class);
            while let Some(c) = cur {
                depth += 1;
                cur = outer_of.get(c);
            }
            depth
        };
        let defs_scan = crate::lower::ClassDefScan {
            model,
            scan_lambdas: false,
        };
        let mut lambdas: Vec<_> = lambda_ranges.values().collect();
        lambdas.sort_by_key(|(_, ui, mi)| (*ui, *mi));
        for (range, ui, mi) in lambdas {
            let class = units[*ui].class;
            let end = nested_last.get(&class).copied().unwrap_or_default();
            let depth = depth_of(class);
            for i in range.clone() {
                own[i] = Some((end, depth, *mi));
            }
            let mut defs = Vec::new();
            if let Some(body) = &units[*ui].methods[*mi].body {
                for st in &body.stmts {
                    defs_scan.class_defs_in_stmt(st, &mut defs);
                }
            }
            if defs.is_empty() {
                continue;
            }
            for (uj, u) in units.iter().enumerate() {
                let mut cur = Some(u.class);
                while let Some(c) = cur {
                    if defs.contains(&c) {
                        for i in unit_ranges[uj].clone() {
                            if moved[i].is_none_or(|(d, ..)| d > depth) {
                                moved[i] = Some((depth, end, *mi));
                            }
                        }
                        break;
                    }
                    cur = outer_of.get(&c).copied();
                }
            }
        }
    }
    let zero = (0u32, 0usize, TextSize::default(), false);
    let mut found: Vec<_> = found
        .into_iter()
        .zip(anchored)
        .enumerate()
        .map(|(i, ((pos, key, code, extra), late))| {
            let plain = ((pos, late), zero);
            let order = match (moved[i], own[i]) {
                (Some((depth, end, mi)), own) => {
                    let inner =
                        own.map_or(plain, |(e, d, m)| ((e, true), (u32::MAX - d, m, pos, late)));
                    ((end, true), (u32::MAX - depth, mi), inner)
                }
                (None, Some((end, depth, mi))) => ((end, true), (u32::MAX - depth, mi), plain),
                (None, None) => ((pos, late), (0, 0), plain),
            };
            (order, key, code, extra)
        })
        .collect();
    found.sort_by_key(|(order, _, _, _)| *order);
    let mut nums: FxHashMap<Key, usize> = FxHashMap::default();
    let mut accessors: Vec<Accessor> = Vec::new();
    let mut entered: Vec<(ClassId, Result<usize, MethodUnit>)> = Vec::new();
    let mut names: FxHashMap<(Key, u32), (Symbol, Symbol)> = FxHashMap::default();
    let mut bases: rustc_hash::FxHashSet<(MemberRef, bool, bool)> = Default::default();
    let mut lower_renames: FxHashMap<(ClassId, Symbol, Symbol), Symbol> = FxHashMap::default();
    let mut lower_seen: rustc_hash::FxHashSet<Key> = Default::default();
    for (_, key, code, extra) in found {
        let next = nums.len();
        let anum = *nums.entry(key).or_insert(next);
        if env
            .lower
            .contains_key(&(key.member.owner, key.member.name, key.member.descriptor))
        {
            if !lower_seen.insert(key) {
                continue;
            }
            let name = Symbol::intern(&format!("access${anum}{}{}", code / 10, code % 10));
            lower_renames.insert(
                (key.member.owner, key.member.name, key.member.descriptor),
                name,
            );
            if let Some(unit) = units.iter_mut().find(|u| u.class == key.member.owner)
                && let Some(idx) = unit.methods.iter().position(|m| {
                    m.name == key.member.name
                        && m.descriptor == key.member.descriptor
                        && m.flags.contains(Flags::SYNTHETIC)
                })
            {
                let mut body = unit.methods.remove(idx);
                body.name = name;
                entered.push((key.member.owner, Err(body)));
            }
            continue;
        }
        if code == CTOR {
            if let Some(body) = ctor_bodies.remove(&key.member) {
                entered.push((key.member.owner, Err(body)));
            }
            continue;
        }
        bases.insert((key.member, key.method, key.site.is_some()));
        if names.contains_key(&(key, code)) {
            continue;
        }
        let name = Symbol::intern(&format!("access${anum}{}{}", code / 10, code % 10));
        let owner_desc = format!("L{};", model.class_name(key.member.owner));
        let this = if key.is_static {
            String::new()
        } else {
            owner_desc
        };
        let descriptor = if key.method {
            let d = key.member.descriptor.as_str();
            format!("({this}{}", &d[1..])
        } else {
            let f = key.member.descriptor.as_str();
            match (code, extra) {
                (ASSIGN, _) => format!("({this}{f}){f}"),
                (_, Extra::Compound(op, operand, long)) => {
                    let param = match compound_param(op, operand, long) {
                        Type::Primitive(p) => p.descriptor().to_string(),
                        _ => "Ljava/lang/Object;".to_string(),
                    };
                    format!("({this}{param}){f}")
                }
                _ => format!("({this}){f}"),
            }
        };
        let descriptor = Symbol::intern(&descriptor);
        names.insert((key, code), (name, descriptor));
        entered.push((key.member.owner, Ok(accessors.len())));
        accessors.push(Accessor {
            owner: key.member.owner,
            name,
            descriptor,
            key,
            code,
            extra,
        });
    }
    let mut leftover: Vec<(MemberRef, MethodUnit)> = ctor_bodies.into_iter().collect();
    leftover.sort_by(|a, b| {
        (a.0.owner, a.0.descriptor.as_str()).cmp(&(b.0.owner, b.0.descriptor.as_str()))
    });
    entered.extend(leftover.into_iter().map(|(m, body)| (m.owner, Err(body))));
    for u in units.iter_mut().filter(|_| !names.is_empty() || rewrites) {
        let rw = Rewrite {
            model,
            env: &env,
            bases: &bases,
            temp_base: std::cell::Cell::new(0),
            temps: std::cell::RefCell::new(Vec::new()),
            current: u.class,
            names: &names,
        };
        for init in u.initializers.iter_mut() {
            match init {
                Initializer::Field { value, locals, .. } => {
                    rw.temp_base.set(locals.len() as u32);
                    rw.expr(value);
                    locals.extend(rw.temps.borrow_mut().drain(..));
                }
                Initializer::Block { body, locals, .. } => {
                    rw.temp_base.set(locals.len() as u32);
                    body.stmts.iter_mut().for_each(|s| rw.stmt(s));
                    locals.extend(rw.temps.borrow_mut().drain(..));
                }
            }
        }
        for m in u.methods.iter_mut() {
            rw.temp_base.set(m.locals.len() as u32);
            if let Some(b) = &mut m.body {
                b.stmts.iter_mut().for_each(|s| rw.stmt(s));
            }
            m.locals.extend(rw.temps.borrow_mut().drain(..));
        }
    }
    if !lower_renames.is_empty() {
        for u in units.iter_mut() {
            for init in u.initializers.iter_mut() {
                match init {
                    Initializer::Field { value, .. } => rename_access_expr(value, &lower_renames),
                    Initializer::Block { body, .. } => body
                        .stmts
                        .iter_mut()
                        .for_each(|s| rename_access_stmt(s, &lower_renames)),
                }
            }
            for m in u.methods.iter_mut() {
                if let Some(b) = &mut m.body {
                    b.stmts
                        .iter_mut()
                        .for_each(|s| rename_access_stmt(s, &lower_renames));
                }
            }
        }
    }
    let index: FxHashMap<ClassId, usize> = units
        .iter()
        .enumerate()
        .map(|(i, u)| (u.class, i))
        .collect();
    let mut insert_at: Vec<usize> = units
        .iter()
        .map(|u| {
            u.methods
                .iter()
                .position(|m| {
                    m.flags.contains(Flags::SYNTHETIC)
                        && ((javac >= crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE
                            && (m.name.as_str().starts_with("lambda$")
                                || m.name.as_str().starts_with("$deserializeLambda$")))
                            || m.name.as_str().starts_with("access$"))
                })
                .unwrap_or(u.methods.len())
        })
        .collect();
    for (owner, member) in entered {
        if let Some(&i) = index.get(&owner) {
            let body = match member {
                Ok(a) => accessor_body(model, &accessors[a], units[i].decl_pos),
                Err(body) => body,
            };
            units[i].methods.insert(insert_at[i], body);
            insert_at[i] += 1;
        }
    }
}
