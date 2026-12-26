use merapi_check::ir::*;
use merapi_check::walk::Part as WalkPart;
use merapi_classfile::write::ConstantPoolBuilder;
use merapi_model::{ClassId, FieldLookup, Flags, Model, Nesting, Type};
use rustc_hash::FxHashSet;

pub(crate) type ConstRefs = FxHashSet<(MemberRef, bool)>;

#[derive(Clone, Copy)]
pub(crate) struct ClassRefs<'a, 'm> {
    pub model: &'a Model,
    pub class: ClassId,
    pub nestmates: bool,
    pub inline_lambdas: bool,
    methods: &'m [MethodUnit],
}

impl<'a, 'm> ClassRefs<'a, 'm> {
    pub fn new(model: &'a Model, unit: &'m ClassUnit, opts: &crate::CodegenOptions) -> Self {
        ClassRefs {
            model,
            class: unit.class,
            nestmates: opts.major_version >= 55,
            inline_lambdas: opts.javac
                >= merapi_check::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE,
            methods: &unit.methods,
        }
    }

    #[inline]
    fn field_ref(e: &Expr) -> Option<(&MemberRef, bool)> {
        merapi_check::lower::constant_field_ref(e)
    }

    fn declared(&self, field: &MemberRef) -> Option<(ClassId, Flags)> {
        if let Ok(info) = self.model.complete(field.owner)
            && let Some(f) = info
                .fields
                .iter()
                .find(|f| f.name == field.name && !f.flags.contains(Flags::SYNTHETIC))
        {
            return Some((field.owner, f.flags));
        }
        match self.model.find_field(field.owner, field.name.as_str()) {
            Ok(FieldLookup::Found(id)) => {
                let flags = self.model.field(id).map_or(Flags(0), |f| f.flags);
                Some((id.class, flags))
            }
            _ => None,
        }
    }

    pub fn replaced(&self, e: &Expr) -> bool {
        let Some((field, simple)) = Self::field_ref(e) else {
            return false;
        };
        if field.owner == self.class && (self.nestmates || simple) {
            return false;
        }
        if !simple
            && (self.nestmates
                || merapi_check::outermost_class(self.model, field.owner)
                    != merapi_check::outermost_class(self.model, self.class))
        {
            return false;
        }
        let Some((owner, flags)) = self.declared(field) else {
            return simple && field.owner != self.class;
        };
        if simple && !self.member_of(owner, flags) {
            return true;
        }
        !self.nestmates && flags.contains(Flags::PRIVATE) && owner != self.class
    }

    fn prunes_label(&self, e: &Expr) -> bool {
        let inline = matches!(
            e.kind,
            ExprKind::Field {
                inline: Some(_),
                ..
            }
        );
        inline || Self::field_ref(e).is_none() || self.replaced(e)
    }

    fn member_of(&self, owner: ClassId, flags: Flags) -> bool {
        if owner == self.class {
            return true;
        }
        if flags.contains(Flags::PRIVATE)
            || !self.model.is_subclass(self.class, owner).unwrap_or(false)
        {
            return false;
        }
        flags.contains(Flags::PUBLIC)
            || flags.contains(Flags::PROTECTED)
            || self.model.class_package(owner) == self.model.class_package(self.class)
    }

    #[inline]
    fn put_type(&self, pool: &mut ConstantPoolBuilder, ty: &Type) {
        if let Type::Class(c) = ty {
            pool.class(self.model.class_name(c.class).as_str());
        }
    }

    pub fn reference(&self, pool: &mut ConstantPoolBuilder, e: &Expr) {
        match &e.kind {
            ExprKind::StaticField {
                field,
                simple: true,
                ..
            }
            | ExprKind::Field {
                field, named: true, ..
            } => {
                if let Some((owner, _)) = self.declared(field) {
                    pool.class(self.model.class_name(owner).as_str());
                }
            }
            ExprKind::StaticField { field, .. } => {
                pool.class(self.model.class_name(field.owner).as_str());
            }
            ExprKind::Field { receiver, .. } => self.put_type(pool, &receiver.ty),
            _ => {}
        }
    }

    #[inline]
    pub fn visit(&self, pool: &mut ConstantPoolBuilder, e: &Expr, seen: &mut ConstRefs) {
        match &e.kind {
            ExprKind::StaticField { .. } | ExprKind::Field { .. } => {
                if e.constant.is_some() {
                    self.visit_inner(pool, e, seen);
                }
            }
            ExprKind::Binary { .. }
            | ExprKind::RefCompare { .. }
            | ExprKind::CondAnd(..)
            | ExprKind::CondOr(..)
            | ExprKind::Conditional { .. }
            | ExprKind::Unary { .. }
            | ExprKind::Not(_)
            | ExprKind::CheckCast(_)
            | ExprKind::Convert { .. }
            | ExprKind::StringConcat(_) => self.visit_inner(pool, e, seen),
            _ => {}
        }
    }

    fn visit_inner(&self, pool: &mut ConstantPoolBuilder, e: &Expr, seen: &mut ConstRefs) {
        match &e.kind {
            ExprKind::StaticField { .. } | ExprKind::Field { .. } if e.constant.is_some() => {
                if let Some((field, simple)) = Self::field_ref(e) {
                    if seen.insert((*field, simple)) && !self.replaced(e) {
                        self.reference(pool, e);
                    }
                } else if let ExprKind::Field { receiver, .. } = &e.kind {
                    self.put_type(pool, &receiver.ty);
                }
            }
            ExprKind::Binary { lhs, rhs, .. } | ExprKind::RefCompare { lhs, rhs, .. } => {
                self.visit(pool, lhs, seen);
                self.visit(pool, rhs, seen);
            }
            ExprKind::CondAnd(lhs, rhs) | ExprKind::CondOr(lhs, rhs) => {
                self.visit(pool, lhs, seen);
                if !decided(e, lhs) {
                    self.visit(pool, rhs, seen);
                }
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                self.visit(pool, cond, seen);
                let taken = cond.constant.as_ref().and_then(Const::as_bool);
                if taken != Some(false) || self.class_def_in(then) {
                    self.visit(pool, then, seen);
                }
                if taken != Some(true) || self.class_def_in(otherwise) {
                    self.visit(pool, otherwise, seen);
                }
            }
            ExprKind::Unary { operand: a, .. }
            | ExprKind::Not(a)
            | ExprKind::CheckCast(a)
            | ExprKind::Convert { expr: a, .. } => self.visit(pool, a, seen),
            ExprKind::StringConcat(parts) => {
                for p in parts {
                    self.visit(pool, p, seen);
                }
            }
            _ => {}
        }
    }

    fn class_def_in_stmt(&self, s: &Stmt) -> bool {
        if matches!(s.kind, StmtKind::LocalClass { .. }) {
            return true;
        }
        s.any_part(&mut |p| match p {
            WalkPart::Expr(e) => self.class_def_in(e),
            WalkPart::Stmt(st) => self.class_def_in_stmt(st),
        })
    }

    fn class_def_in(&self, e: &Expr) -> bool {
        if let ExprKind::New { class, .. } = &e.kind
            && self
                .model
                .complete(*class)
                .is_ok_and(|info| matches!(info.nesting, Nesting::Anonymous { .. }))
        {
            return true;
        }
        if let ExprKind::Switch(sw) = &e.kind {
            return self.class_def_in(&sw.selector)
                || sw.cases.iter().any(|c| {
                    c.guard.as_ref().is_some_and(|g| self.class_def_in(g))
                        || c.stmts.iter().any(|st| self.class_def_in_stmt(st))
                });
        }
        if let ExprKind::Let { stmts, expr } = &e.kind {
            return stmts.iter().any(|st| self.class_def_in_stmt(st)) || self.class_def_in(expr);
        }
        if self.inline_lambdas
            && let ExprKind::Indy(indy) = &e.kind
            && indy.implementation.owner == self.class
            && indy.implementation.name.as_str().starts_with("lambda$")
            && let Some(body) = self
                .methods
                .iter()
                .find(|m| {
                    m.name == indy.implementation.name
                        && m.descriptor == indy.implementation.descriptor
                })
                .and_then(|m| m.body.as_ref())
            && body.stmts.iter().any(|st| self.class_def_in_stmt(st))
        {
            return true;
        }
        let mut found = false;
        e.for_each_child(&mut |c| found |= self.class_def_in(c));
        found
    }

    pub fn prunes_stmt(&self, cond: &Expr, dropped: Option<&Stmt>) -> bool {
        cond.constant.is_some() && !dropped.is_some_and(|d| self.class_def_in_stmt(d))
    }

    pub fn prunes_expr(&self, cond: &Expr, dropped: &Expr) -> bool {
        cond.constant.is_some() && !self.class_def_in(dropped)
    }
}

fn decided(e: &Expr, lhs: &Expr) -> bool {
    let value = lhs.constant.as_ref().and_then(Const::as_bool);
    match e.kind {
        ExprKind::CondAnd(..) => value == Some(false),
        ExprKind::CondOr(..) => value == Some(true),
        _ => false,
    }
}

pub(crate) struct Pruned<'u, 'a> {
    refs: ClassRefs<'a, 'u>,
    unit: &'u ClassUnit,
    pub events: Vec<&'u Expr>,
}

impl<'u, 'a> Pruned<'u, 'a> {
    pub fn collect(refs: ClassRefs<'a, 'u>, unit: &'u ClassUnit, all: bool) -> Vec<&'u Expr> {
        let mut p = Pruned {
            refs,
            unit,
            events: Vec::new(),
        };
        let mut members: Vec<(merapi_span::TextSize, Member<'u>)> = Vec::new();
        for m in &unit.methods {
            if m.flags.contains(Flags::SYNTHETIC) {
                continue;
            }
            if let Some(body) = &m.body {
                members.push((m.pos, Member::Body(body)));
            }
        }
        for init in &unit.initializers {
            match init {
                Initializer::Field { value, pos, .. } => members.push((*pos, Member::Expr(value))),
                Initializer::Block { body, pos, .. } => members.push((*pos, Member::Body(body))),
            }
        }
        for (pos, value) in &unit.constant_inits {
            members.push((*pos, Member::Expr(value)));
        }
        members.sort_by_key(|m| m.0);
        if !all {
            let mut held: Vec<merapi_span::TextSize> = unit
                .label_refs
                .iter()
                .filter(|label| p.refs.prunes_label(label))
                .filter_map(|label| {
                    let next = members.partition_point(|m| m.0 <= label.pos);
                    members[..next].last().map(|m| m.0)
                })
                .collect();
            if held.is_empty() {
                return p.events;
            }
            held.sort_unstable();
            members.retain(|m| held.binary_search(&m.0).is_ok());
        }
        for (_, part) in members {
            match part {
                Member::Expr(e) => p.expr(e),
                Member::Body(b) => p.block(b),
            }
        }
        if !p.refs.inline_lambdas {
            for m in &unit.methods {
                if m.name.as_str().starts_with("lambda$")
                    && let Some(body) = &m.body
                {
                    p.block(body);
                }
            }
        }
        p.events.reverse();
        p.events
    }

    fn block(&mut self, b: &'u Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &'u Stmt) {
        if let StmtKind::If {
            cond,
            then,
            otherwise,
        } = &s.kind
            && let Some(value) = cond.constant.as_ref().and_then(Const::as_bool)
        {
            let (kept, dropped) = if value {
                (Some(&**then), otherwise.as_deref())
            } else {
                (otherwise.as_deref(), Some(&**then))
            };
            if self.refs.prunes_stmt(cond, dropped) {
                self.expr(cond);
                if let Some(k) = kept {
                    self.stmt(k);
                }
                self.events.push(cond);
                return;
            }
        }
        if let StmtKind::Switch(sw) = &s.kind {
            self.switch(sw);
            return;
        }
        s.visit_parts(&mut |part| match part {
            WalkPart::Expr(e) => self.expr(e),
            WalkPart::Stmt(st) => self.stmt(st),
        });
    }

    fn switch(&mut self, sw: &'u SwitchStmt) {
        self.expr(&sw.selector);
        for c in &sw.cases {
            for label in &c.label_refs {
                self.expr(label);
            }
            if let Some(g) = &c.guard {
                self.expr(g);
            }
            for st in &c.stmts {
                self.stmt(st);
            }
        }
    }

    fn expr(&mut self, e: &'u Expr) {
        if self.refs.replaced(e) {
            self.events.push(e);
            return;
        }
        if matches!(
            &e.kind,
            ExprKind::Field {
                inline: Some(_),
                ..
            }
        ) && e.constant.is_some()
        {
            self.events.push(e);
            return;
        }
        match &e.kind {
            ExprKind::CondAnd(lhs, _) | ExprKind::CondOr(lhs, _) if decided(e, lhs) => {
                self.expr(lhs);
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } if cond.constant.as_ref().and_then(Const::as_bool).is_some() => {
                let value = cond.constant.as_ref().and_then(Const::as_bool) == Some(true);
                let (kept, dropped) = if value {
                    (then, otherwise)
                } else {
                    (otherwise, then)
                };
                if self.refs.prunes_expr(cond, dropped) {
                    self.expr(cond);
                    self.expr(kept);
                    self.events.push(cond);
                } else {
                    self.expr(cond);
                    self.expr(then);
                    self.expr(otherwise);
                }
            }
            ExprKind::Indy(indy) => {
                for a in &indy.args {
                    self.expr(a);
                }
                if self.refs.inline_lambdas
                    && indy.implementation.owner == self.unit.class
                    && indy.implementation.name.as_str().starts_with("lambda$")
                    && let Some(body) = self
                        .unit
                        .methods
                        .iter()
                        .find(|m| {
                            m.name == indy.implementation.name
                                && m.descriptor == indy.implementation.descriptor
                        })
                        .and_then(|m| m.body.as_ref())
                {
                    self.block(body);
                }
            }
            ExprKind::Switch(sw) => self.switch(sw),
            ExprKind::Let { stmts, expr } => {
                for st in stmts {
                    self.stmt(st);
                }
                self.expr(expr);
            }
            _ => e.for_each_child(&mut |c| self.expr(c)),
        }
    }
}

enum Member<'u> {
    Expr(&'u Expr),
    Body(&'u Block),
}
