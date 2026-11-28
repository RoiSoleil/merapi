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

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key {
    member: MemberRef,
    method: bool,
    is_static: bool,
}

struct Scan<'a> {
    model: &'a Model,
    current: ClassId,
    nest: &'a [ClassId],
    found: Vec<(TextSize, Key, u32)>,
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
    fn needs(&self, m: &MemberRef, method: bool) -> Option<Key> {
        if m.owner == self.current || !self.nest.contains(&m.owner) || m.name.as_str() == "<init>" {
            return None;
        }
        let flags = member_flags(self.model, m, method)?;
        if !flags.contains(Flags::PRIVATE) || flags.contains(Flags::SYNTHETIC) {
            return None;
        }
        Some(Key {
            member: *m,
            method,
            is_static: flags.contains(Flags::STATIC),
        })
    }

    fn ctor(&mut self, m: &MemberRef, pos: TextSize) {
        if m.owner == self.current || !self.nest.contains(&m.owner) {
            return;
        }
        if member_flags(self.model, m, true).is_some_and(|f| f.contains(Flags::PRIVATE)) {
            self.found.push((
                pos,
                Key {
                    member: *m,
                    method: true,
                    is_static: false,
                },
                CTOR,
            ));
        }
    }

    fn target_key(&self, t: &Expr) -> Option<Key> {
        match &t.kind {
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
                self.needs(field, false)
            }
            _ => None,
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Field {
                receiver, field, ..
            } => {
                if let Some(k) = self.needs(field, false) {
                    self.found.push((e.pos, k, DEREF));
                }
                self.expr(receiver);
                return;
            }
            ExprKind::StaticField { field, .. } => {
                if let Some(k) = self.needs(field, false) {
                    self.found.push((e.pos, k, DEREF));
                }
                return;
            }
            ExprKind::Invoke { method, .. } => {
                if let Some(k) = self.needs(method, true) {
                    self.found.push((e.pos, k, DEREF));
                }
                if method.name.as_str() == "<init>" {
                    self.ctor(method, e.pos);
                }
            }
            ExprKind::New { ctor, .. } => self.ctor(ctor, e.pos),
            ExprKind::Assign { target, value } => {
                if let Some(k) = self.target_key(target) {
                    self.found.push((target.pos, k, ASSIGN));
                    self.receiver_of(target);
                    self.expr(value);
                    return;
                }
            }
            ExprKind::CompoundAssign { target, value, .. } => {
                if let Some(k) = self.target_key(target) {
                    self.found.push((target.pos, k, ASSIGN));
                    self.found.push((target.pos, k, DEREF));
                    self.receiver_of(target);
                    self.expr(value);
                    return;
                }
            }
            ExprKind::IncDec {
                target,
                increment,
                prefix,
                ..
            } => {
                if let Some(k) = self.target_key(target) {
                    let code = match (*prefix, *increment) {
                        (true, true) => PREINC,
                        (true, false) => PREDEC,
                        (false, true) => POSTINC,
                        (false, false) => POSTDEC,
                    };
                    self.found.push((target.pos, k, code));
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

    fn receiver_of(&mut self, t: &Expr) {
        if let ExprKind::Field { receiver, .. } = &t.kind {
            self.expr(receiver);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        for part in s.parts() {
            match part {
                crate::walk::Part::Expr(e) => self.expr(e),
                crate::walk::Part::Stmt(st) => self.stmt(st),
            }
        }
    }
}

struct Accessor {
    owner: ClassId,
    name: Symbol,
    descriptor: Symbol,
    key: Key,
    code: u32,
}

struct Rewrite<'a> {
    current: ClassId,
    names: &'a FxHashMap<(Key, u32), (Symbol, Symbol)>,
}

impl Rewrite<'_> {
    fn call(&self, key: Key, code: u32, mut args: Vec<Expr>, ty: Type, pos: TextSize) -> Expr {
        let (name, descriptor) = self.names[&(key, code)];
        for a in args.iter_mut() {
            self.expr(a);
        }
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

    fn key(&self, m: &MemberRef, method: bool) -> Option<Key> {
        if m.owner == self.current {
            return None;
        }
        self.names
            .keys()
            .find(|(k, _)| k.member == *m && k.method == method)
            .map(|(k, _)| *k)
    }

    fn split(&self, target: Expr) -> (Option<Key>, Vec<Expr>, Type, Expr) {
        let ty = target.ty.clone();
        match target.kind {
            ExprKind::Field {
                receiver,
                field,
                named,
            } => match self.key(&field, false) {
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
                        },
                        ty,
                        constant: target.constant,
                        pos: target.pos,
                    },
                ),
            },
            ExprKind::StaticField { field, named } => match self.key(&field, false) {
                Some(k) => (Some(k), Vec::new(), ty, Expr::error(target.pos)),
                None => (
                    None,
                    Vec::new(),
                    ty.clone(),
                    Expr {
                        kind: ExprKind::StaticField { field, named },
                        ty,
                        constant: target.constant,
                        pos: target.pos,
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

    fn rewrite(&self, e: Expr, ty: Type, pos: TextSize) -> Expr {
        match e.kind {
            ExprKind::Field {
                receiver,
                field,
                named,
            } if e.constant.is_none() => match self.key(&field, false) {
                Some(k) => self.call(k, DEREF, vec![*receiver], ty, pos),
                None => {
                    let mut out = Expr {
                        kind: ExprKind::Field {
                            receiver,
                            field,
                            named,
                        },
                        ty,
                        constant: None,
                        pos,
                    };
                    if let ExprKind::Field { receiver, .. } = &mut out.kind {
                        self.expr(receiver);
                    }
                    out
                }
            },
            ExprKind::StaticField { field, named } if e.constant.is_none() => {
                match self.key(&field, false) {
                    Some(k) => self.call(k, DEREF, Vec::new(), ty, pos),
                    None => Expr {
                        kind: ExprKind::StaticField { field, named },
                        ty,
                        constant: None,
                        pos,
                    },
                }
            }
            ExprKind::Invoke {
                kind,
                receiver,
                method,
                args,
                thrown,
                param_types,
            } if self.key(&method, true).is_some() => {
                let k = self.key(&method, true).unwrap_or(Key {
                    member: method,
                    method: true,
                    is_static: true,
                });
                let mut all = Vec::new();
                if let Some(r) = receiver {
                    all.push(*r);
                }
                all.extend(args);
                let _ = (kind, thrown, param_types);
                self.call(k, DEREF, all, ty, pos)
            }
            ExprKind::Assign { target, value } => {
                let (k, recv, fty, target) = self.split(*target);
                match k {
                    Some(k) => {
                        let mut args = recv;
                        args.push(*value);
                        self.call(k, ASSIGN, args, fty, pos)
                    }
                    None => {
                        let mut t = target;
                        self.inner(&mut t);
                        let mut v = *value;
                        self.expr(&mut v);
                        Expr::new(
                            ExprKind::Assign {
                                target: Box::new(t),
                                value: Box::new(v),
                            },
                            ty,
                            pos,
                        )
                    }
                }
            }
            ExprKind::CompoundAssign {
                op,
                operand,
                target,
                value,
            } => {
                let (k, recv, fty, target) = self.split(*target);
                match k {
                    Some(k) => {
                        let read = self.call(k, DEREF, recv.clone(), fty.clone(), pos);
                        let combined = compound_value(op, operand, read, *value, &fty, pos);
                        let mut args = recv;
                        args.push(combined);
                        self.call(k, ASSIGN, args, fty, pos)
                    }
                    None => {
                        let mut t = target;
                        self.inner(&mut t);
                        let mut v = *value;
                        self.expr(&mut v);
                        Expr::new(
                            ExprKind::CompoundAssign {
                                op,
                                operand,
                                target: Box::new(t),
                                value: Box::new(v),
                            },
                            ty,
                            pos,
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
                let (k, recv, fty, target) = self.split(*target);
                match k {
                    Some(k) => {
                        let code = match (prefix, increment) {
                            (true, true) => PREINC,
                            (true, false) => PREDEC,
                            (false, true) => POSTINC,
                            (false, false) => POSTDEC,
                        };
                        self.call(k, code, recv, fty, pos)
                    }
                    None => {
                        let mut t = target;
                        self.inner(&mut t);
                        Expr::new(
                            ExprKind::IncDec {
                                target: Box::new(t),
                                increment,
                                prefix,
                                operand,
                            },
                            ty,
                            pos,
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
                };
                self.inner(&mut out);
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

fn compound_value(
    op: BinaryOp,
    operand: Operand,
    read: Expr,
    value: Expr,
    fty: &Type,
    pos: TextSize,
) -> Expr {
    match operand {
        Operand::String => Expr::new(ExprKind::StringConcat(vec![read, value]), fty.clone(), pos),
        Operand::Prim(p) => {
            let field_prim = match fty {
                Type::Primitive(fp) => *fp,
                _ => p,
            };
            let lhs = if field_prim != p {
                crate::attr::convert_prim(read, field_prim, p)
            } else {
                read
            };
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
            if field_prim != p {
                crate::attr::convert_prim(bin, p, field_prim)
            } else {
                bin
            }
        }
    }
}

fn accessor_body(model: &Model, a: &Accessor, pos: TextSize) -> MethodUnit {
    let key = a.key;
    let (params, ret) = descriptor_types(model, a.descriptor.as_str());
    let locals: Vec<LocalVar> = params
        .iter()
        .enumerate()
        .map(|(i, t)| LocalVar {
            name: Symbol::intern(&format!("x{i}")),
            ty: t.clone(),
            pos,
            synthetic: true,
            is_final: false,
            kind: VarKind::Param,
        })
        .collect();
    let local = |i: usize| Expr::new(ExprKind::Local(LocalId(i as u32)), params[i].clone(), pos);
    let ids: Vec<LocalId> = (0..params.len()).map(|i| LocalId(i as u32)).collect();
    let value = if key.method {
        let (mparams, mret) = descriptor_types(model, key.member.descriptor.as_str());
        let skip = usize::from(!key.is_static);
        let args: Vec<Expr> = (skip..params.len()).map(local).collect();
        Expr::new(
            ExprKind::Invoke {
                kind: if key.is_static {
                    InvokeKind::Static
                } else {
                    InvokeKind::Special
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
                },
                fty.clone(),
                pos,
            )
        };
        let prim = match &fty {
            Type::Primitive(p) => *p,
            _ => PrimitiveType::Int,
        };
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
        throws: Vec::new(),
        signature: None,
        frame: 0,
        param_flags: Vec::new(),
        param_names: Vec::new(),
    }
}

fn unit_exprs<'u>(unit: &'u ClassUnit, f: &mut dyn FnMut(&'u Stmt), g: &mut dyn FnMut(&'u Expr)) {
    for init in &unit.initializers {
        match init {
            Initializer::Field { value, .. } => g(value),
            Initializer::Block { body, .. } => body.stmts.iter().for_each(&mut *f),
        }
    }
    for m in &unit.methods {
        if let Some(b) = &m.body {
            b.stmts.iter().for_each(&mut *f);
        }
    }
}

fn relax_constructors(units: &mut [ClassUnit]) {
    let mut used: Vec<MemberRef> = Vec::new();
    for u in units.iter() {
        let current = u.class;
        let mut visit = |e: &Expr| {
            let m = match &e.kind {
                ExprKind::New { ctor, .. } => Some(*ctor),
                ExprKind::Invoke { method, .. } if method.name.as_str() == "<init>" => {
                    Some(*method)
                }
                _ => None,
            };
            if let Some(m) = m
                && m.owner != current
            {
                used.push(m);
            }
        };
        for m in &u.methods {
            if let Some(b) = &m.body {
                crate::nested::walk_stmts(&b.stmts, &mut |e, _| visit(e));
            }
        }
        for init in &u.initializers {
            match init {
                Initializer::Field { value, .. } => {
                    crate::nested::walk_expr(value, false, &mut |e, _| visit(e))
                }
                Initializer::Block { body, .. } => {
                    crate::nested::walk_stmts(&body.stmts, &mut |e, _| visit(e))
                }
            }
        }
    }
    for u in units.iter_mut() {
        for m in u.methods.iter_mut() {
            if m.flags.contains(Flags::PRIVATE)
                && used
                    .iter()
                    .any(|r| r.owner == u.class && r.name == m.name && r.descriptor == m.descriptor)
            {
                m.flags = Flags(m.flags.0 & !Flags::PRIVATE.0);
            }
        }
    }
}

pub fn private_access(model: &Model, units: &mut [ClassUnit]) {
    relax_constructors(units);
    let nest: Vec<ClassId> = units.iter().map(|u| u.class).collect();
    let mut found = Vec::new();
    for u in units.iter() {
        let mut scan = Scan {
            model,
            current: u.class,
            nest: &nest,
            found: Vec::new(),
        };
        let cell = std::cell::RefCell::new(&mut scan);
        unit_exprs(u, &mut |s| cell.borrow_mut().stmt(s), &mut |e| {
            cell.borrow_mut().expr(e)
        });
        found.extend(scan.found);
    }
    if found.is_empty() {
        return;
    }
    found.sort_by_key(|(pos, _, _)| *pos);
    let mut nums: Vec<Key> = Vec::new();
    let mut accessors: Vec<Accessor> = Vec::new();
    let mut names: FxHashMap<(Key, u32), (Symbol, Symbol)> = FxHashMap::default();
    for (_, key, code) in found {
        let anum = match nums.iter().position(|k| *k == key) {
            Some(i) => i,
            None => {
                nums.push(key);
                nums.len() - 1
            }
        };
        if code == CTOR || names.contains_key(&(key, code)) {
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
            match code {
                ASSIGN => format!("({this}{f}){f}"),
                _ => format!("({this}){f}"),
            }
        };
        let descriptor = Symbol::intern(&descriptor);
        names.insert((key, code), (name, descriptor));
        accessors.push(Accessor {
            owner: key.member.owner,
            name,
            descriptor,
            key,
            code,
        });
    }
    for u in units.iter_mut() {
        let rw = Rewrite {
            current: u.class,
            names: &names,
        };
        for init in u.initializers.iter_mut() {
            match init {
                Initializer::Field { value, .. } => rw.expr(value),
                Initializer::Block { body, .. } => body.stmts.iter_mut().for_each(|s| rw.stmt(s)),
            }
        }
        for m in u.methods.iter_mut() {
            if let Some(b) = &mut m.body {
                b.stmts.iter_mut().for_each(|s| rw.stmt(s));
            }
        }
    }
    let index: FxHashMap<ClassId, usize> = units
        .iter()
        .enumerate()
        .map(|(i, u)| (u.class, i))
        .collect();
    let _ = &index;
    for a in &accessors {
        if let Some(&i) = index.get(&a.owner) {
            let pos = units[i].decl_pos;
            units[i].methods.push(accessor_body(model, a, pos));
        }
    }
}
