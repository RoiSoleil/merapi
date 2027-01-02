use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{ClassId, Type};
use merapi_span::{FileId, Span, Symbol, TextRange, TextSize};
use rustc_hash::FxHashMap;

use crate::flow::FlowFacts;
use crate::ir::*;
use crate::messages;
use crate::types::Types;

#[derive(Clone)]
enum Kind {
    Normal,
    DefaultCtor,
    ImplicitClose(String, Option<TextRange>),
}

enum Exit {
    Thrown { pos: TextSize, ty: Type, kind: Kind },
    Jump,
}

struct Exc<'u, 't> {
    unit: Option<&'u ClassUnit>,
    types: &'t Types<'t>,
    facts: &'u FlowFacts,
    file: FileId,
    diagnostics: Vec<Diagnostic>,
    thrown: Vec<Type>,
    caught: Vec<Type>,
    pending: Vec<Exit>,
    precise: Vec<FxHashMap<LocalId, Vec<Type>>>,
    tables: Vec<&'u [LocalVar]>,
    generated_ctor: bool,
    scanning_inits: bool,
    anon_sites: &'u FxHashMap<ClassId, &'u [AnonThrow]>,
    pending_calls: &'u FxHashMap<TextSize, Vec<Type>>,
    pending_seen: Vec<TextSize>,
}

impl<'u, 't> Exc<'u, 't> {
    fn sub(&self, a: &Type, b: &Type) -> bool {
        self.types.is_subtype(a, b)
    }

    fn subset(&self, t: &Type, ts: &[Type]) -> bool {
        ts.iter().any(|s| self.sub(t, s))
    }

    fn intersects(&self, t: &Type, ts: &[Type]) -> bool {
        ts.iter().any(|s| self.sub(t, s) || self.sub(s, t))
    }

    fn excl(&self, t: &Type, ts: &[Type]) -> Vec<Type> {
        ts.iter().filter(|s| !self.sub(s, t)).cloned().collect()
    }

    fn incl(&self, t: &Type, ts: &[Type]) -> Vec<Type> {
        if self.subset(t, ts) {
            ts.to_vec()
        } else {
            let mut out = vec![t.clone()];
            out.extend(self.excl(t, ts));
            out
        }
    }

    fn union(&self, ts1: &[Type], ts2: &[Type]) -> Vec<Type> {
        let mut ts = ts1.to_vec();
        for t in ts2 {
            ts = self.incl(t, &ts);
        }
        ts
    }

    fn diff(&self, ts1: &[Type], ts2: &[Type]) -> Vec<Type> {
        let mut ts = ts1.to_vec();
        for t in ts2 {
            ts = self.excl(t, &ts);
        }
        ts
    }

    fn intersect(&self, ts1: &[Type], ts2: &[Type]) -> Vec<Type> {
        let mut ts = Vec::new();
        for t in ts1 {
            if self.subset(t, ts2) {
                ts = self.incl(t, &ts);
            }
        }
        for t in ts2 {
            if self.subset(t, ts1) {
                ts = self.incl(t, &ts);
            }
        }
        ts
    }

    fn is_unchecked(&self, t: &Type) -> bool {
        let syms = self.types.syms;
        match t {
            Type::Class(_) | Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_) => {
                self.sub(t, &Type::class(syms.runtime_exception))
                    || self.sub(t, &Type::class(syms.error))
            }
            Type::Error | Type::Null => true,
            _ => false,
        }
    }

    fn is_exception_or_throwable(&self, t: &Type) -> bool {
        let syms = self.types.syms;
        t.class_id()
            .is_some_and(|c| c == syms.throwable || c == syms.exception)
    }

    fn mark_pending(&mut self, pos: TextSize, t: Type) {
        if matches!(t, Type::Infer(_)) {
            if !self.thrown.contains(&t) {
                self.thrown.push(t);
            }
        } else {
            self.mark_thrown(pos, &t, Kind::Normal);
        }
    }

    fn mark_thrown(&mut self, pos: TextSize, ty: &Type, kind: Kind) {
        let model = self.types.model;
        if let Some(class) = crate::enter::missing_top_class(model, ty) {
            let at = Span::new(self.file, TextRange::empty(pos));
            let d = crate::enter::missing_class_file(model, class, at);
            self.diagnostics.push(d);
            return;
        }
        if self.is_unchecked(ty) || !self.sub(ty, &Type::class(self.types.syms.throwable)) {
            return;
        }
        if !self.subset(ty, &self.caught) {
            self.pending.push(Exit::Thrown {
                pos,
                ty: ty.clone(),
                kind,
            });
        }
        self.thrown = self.incl(ty, &self.thrown);
    }

    fn report(&mut self, key: MessageKey, pos: TextSize, args: Vec<String>) {
        self.report_range(key, TextRange::empty(pos), args);
    }

    fn report_range(&mut self, key: MessageKey, range: TextRange, args: Vec<String>) {
        let mut d = Diagnostic::error(key).at(Span::new(self.file, range));
        d.args = args;
        d.where_clause = self.types.take_capture_where();
        self.diagnostics.push(d);
    }

    fn error_uncaught(&mut self) {
        let exits = std::mem::take(&mut self.pending);
        for e in exits {
            if let Exit::Thrown { pos, ty, kind } = e {
                let _ = self.types.take_capture_where();
                let shown = self.types.display(&ty);
                match kind {
                    Kind::Normal => self.report(messages::UNREPORTED_EXCEPTION, pos, vec![shown]),
                    Kind::DefaultCtor => self.report(
                        messages::UNREPORTED_EXCEPTION_DEFAULT_CTOR,
                        pos,
                        vec![shown],
                    ),
                    Kind::ImplicitClose(name, range) => self.report_range(
                        messages::UNREPORTED_EXCEPTION_IMPLICIT_CLOSE,
                        range.unwrap_or_else(|| TextRange::empty(pos)),
                        vec![shown, name],
                    ),
                }
            }
        }
    }

    fn expr(&mut self, e: &'u Expr) {
        match &e.kind {
            ExprKind::Const
            | ExprKind::Null
            | ExprKind::This
            | ExprKind::Local(_)
            | ExprKind::StaticField { .. }
            | ExprKind::ClassLit(_)
            | ExprKind::AssertionsDisabled
            | ExprKind::OuterThis { .. }
            | ExprKind::Captured { .. } => {}
            ExprKind::Error => {
                if !self.pending_seen.contains(&e.pos)
                    && let Some(thrown) = self.pending_calls.get(&e.pos)
                {
                    self.pending_seen.push(e.pos);
                    for t in thrown.clone() {
                        self.mark_pending(e.pos, t);
                    }
                }
            }
            ExprKind::NullCheck(a) | ExprKind::SelectorCheck(a) | ExprKind::Guarded(a) => {
                self.expr(a)
            }
            ExprKind::Bootstrap(call) => {
                for a in &call.args {
                    self.expr(a);
                }
            }
            ExprKind::Field { receiver: a, .. }
            | ExprKind::ArrayLength(a)
            | ExprKind::Unary { operand: a, .. }
            | ExprKind::Not(a)
            | ExprKind::CheckCast(a)
            | ExprKind::Convert { expr: a, .. }
            | ExprKind::Box { expr: a, .. }
            | ExprKind::Unbox { expr: a, .. }
            | ExprKind::InstanceOf { expr: a, .. }
            | ExprKind::PatternTest { expr: a, .. } => self.expr(a),
            ExprKind::Switch(sw) => {
                self.expr(&sw.selector);
                for c in &sw.cases {
                    if let Some(g) = &c.guard {
                        self.expr(g);
                    }
                    self.stats(&c.stmts);
                }
            }
            ExprKind::Let { stmts, expr } => {
                self.stats(stmts);
                self.expr(expr);
            }
            ExprKind::ArrayElement { array: a, index: b }
            | ExprKind::Binary { lhs: a, rhs: b, .. }
            | ExprKind::RefCompare { lhs: a, rhs: b, .. }
            | ExprKind::CondAnd(a, b)
            | ExprKind::CondOr(a, b)
            | ExprKind::Seq { first: a, then: b }
            | ExprKind::Assign {
                target: a,
                value: b,
            }
            | ExprKind::CompoundAssign {
                target: a,
                value: b,
                ..
            } => {
                self.expr(a);
                self.expr(b);
            }
            ExprKind::IncDec { target, .. } => self.expr(target),
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                self.expr(cond);
                self.expr(then);
                self.expr(otherwise);
            }
            ExprKind::Invoke {
                receiver,
                method,
                args,
                thrown,
                ..
            } => {
                if let Some(r) = receiver {
                    self.expr(r);
                }
                for a in args {
                    self.expr(a);
                }
                let kind = if self.generated_ctor {
                    Kind::DefaultCtor
                } else {
                    Kind::Normal
                };
                for t in thrown.iter() {
                    self.mark_thrown(e.pos, t, kind.clone());
                }
                if method.name.as_str() == "<init>"
                    && self.unit.is_some_and(|u| method.owner != u.class)
                    && receiver
                        .as_ref()
                        .is_some_and(|r| matches!(r.kind, ExprKind::This))
                {
                    self.instance_initializers();
                }
            }
            ExprKind::New {
                class,
                args,
                thrown,
                ..
            } => {
                for a in args {
                    self.expr(a);
                }
                for t in thrown.iter() {
                    self.mark_thrown(e.pos, t, Kind::Normal);
                }
                if let Some(sites) = self.anon_sites.get(class) {
                    for site in sites.iter() {
                        let kind = match site.closed {
                            Some(name) => Kind::ImplicitClose(name.as_str().to_string(), None),
                            None => Kind::Normal,
                        };
                        self.mark_thrown(site.pos, &site.ty, kind);
                    }
                }
            }
            ExprKind::NewArray { dims: list }
            | ExprKind::ArrayLiteral { elements: list }
            | ExprKind::StringConcat(list) => {
                for a in list {
                    self.expr(a);
                }
            }
            ExprKind::MethodRef(m) => {
                if let Some(r) = &m.receiver {
                    self.expr(r);
                }
            }
            ExprKind::Indy(i) => {
                for a in &i.args {
                    self.expr(a);
                }
            }
            ExprKind::Lambda(l) => {
                let caught = std::mem::replace(&mut self.caught, l.func.desc_thrown.clone());
                let thrown = std::mem::take(&mut self.thrown);
                let pending = std::mem::take(&mut self.pending);
                let generated = std::mem::replace(&mut self.generated_ctor, false);
                self.stats(&l.body.stmts);
                let exits = std::mem::take(&mut self.pending);
                for e in exits {
                    if matches!(e, Exit::Thrown { .. }) {
                        self.pending.push(e);
                    }
                }
                self.error_uncaught();
                self.caught = caught;
                self.thrown = thrown;
                self.pending = pending;
                self.generated_ctor = generated;
            }
        }
    }

    fn instance_initializers(&mut self) {
        if self.scanning_inits {
            return;
        }
        self.scanning_inits = true;
        let generated = std::mem::replace(&mut self.generated_ctor, false);
        let Some(unit) = self.unit else {
            return;
        };
        for init in unit.initializers.iter().filter(|i| !i.is_static()) {
            self.initializer(init);
            self.error_uncaught();
        }
        self.generated_ctor = generated;
        self.scanning_inits = false;
    }

    fn initializer(&mut self, init: &'u Initializer) {
        match init {
            Initializer::Field { value, locals, .. } => {
                self.tables.push(locals);
                self.expr(value);
                self.tables.pop();
            }
            Initializer::Block { locals, body, .. } => {
                self.tables.push(locals);
                self.stats(&body.stmts);
                self.tables.pop();
            }
        }
    }

    fn stats(&mut self, stmts: &'u [Stmt]) {
        for s in stmts {
            self.stmt(s);
        }
    }

    fn precise_types(&self, e: &Expr) -> Option<Vec<Type>> {
        let ExprKind::Local(id) = e.kind else {
            return None;
        };
        self.precise.last().and_then(|m| m.get(&id)).cloned()
    }

    fn stmt(&mut self, s: &'u Stmt) {
        match &s.kind {
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Local { init, .. } => {
                if let Some(i) = init {
                    self.expr(i);
                }
            }
            StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => self.stats(&b.stmts),
            StmtKind::LocalClass { .. } => {}
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.expr(cond);
                self.stmt(then);
                if let Some(o) = otherwise {
                    self.stmt(o);
                }
            }
            StmtKind::While { cond, body, .. } => {
                self.expr(cond);
                self.stmt(body);
            }
            StmtKind::DoWhile { body, cond, .. } => {
                self.stmt(body);
                self.expr(cond);
            }
            StmtKind::For {
                init,
                cond,
                update,
                body,
                ..
            } => {
                self.stats(init);
                if let Some(c) = cond {
                    self.expr(c);
                }
                self.stmt(body);
                self.stats(update);
            }
            StmtKind::ForEachArray { array, body, .. } => {
                self.expr(array);
                self.stmt(body);
            }
            StmtKind::Labeled { body, .. } => self.stmt(body),
            StmtKind::Switch(sw) => {
                self.expr(&sw.selector);
                for c in &sw.cases {
                    if let Some(g) = &c.guard {
                        self.expr(g);
                    }
                    self.stats(&c.stmts);
                }
            }
            StmtKind::Yield { value, .. } => {
                self.expr(value);
                self.pending.push(Exit::Jump);
            }
            StmtKind::Try(t) => self.try_stmt(t),
            StmtKind::Synchronized { lock, body, .. } => {
                self.expr(lock);
                self.stats(&body.stmts);
            }
            StmtKind::Assert { cond, detail, .. } => {
                self.expr(cond);
                if let Some(d) = detail {
                    self.expr(d);
                }
            }
            StmtKind::Break(_) | StmtKind::Continue(_) => self.pending.push(Exit::Jump),
            StmtKind::Return(v) => {
                if let Some(v) = v {
                    self.expr(v);
                }
                self.pending.push(Exit::Jump);
            }
            StmtKind::Throw(e) => {
                self.expr(e);
                match self.precise_types(e) {
                    Some(types) => {
                        for t in types {
                            self.mark_thrown(s.pos, &t, Kind::Normal);
                        }
                    }
                    None => self.mark_thrown(s.pos, &e.ty, Kind::Normal),
                }
            }
            StmtKind::Empty => {}
        }
    }

    fn try_stmt(&mut self, t: &'u TryStmt) {
        let caught_prev = self.caught.clone();
        let thrown_prev = std::mem::take(&mut self.thrown);
        for c in &t.catches {
            for (ty, _) in &c.types {
                self.caught = self.incl(ty, &self.caught);
            }
        }
        let saved = std::mem::take(&mut self.pending);
        for r in &t.resources {
            self.expr(&r.init);
        }
        for r in &t.resources {
            if let Some(error) = &r.close_error {
                self.diagnostics.push((**error).clone());
            }
            let kind = if self.types.syms.ecj {
                Kind::ImplicitClose(
                    r.close_name.to_string(),
                    Some(TextRange::new(r.close_start, r.close_end)),
                )
            } else if r.declared {
                let name = self
                    .tables
                    .last()
                    .map(|vars| vars[r.var.index()].name.to_string())
                    .unwrap_or_default();
                Kind::ImplicitClose(name, None)
            } else {
                Kind::Normal
            };
            for ty in r.close_thrown.iter() {
                self.mark_thrown(r.pos, ty, kind.clone());
            }
        }
        self.stats(&t.body.stmts);
        let syms = self.types.syms;
        let thrown_in_try = self.union(
            &self.thrown,
            &[Type::class(syms.runtime_exception), Type::class(syms.error)],
        );
        self.thrown = thrown_prev.clone();
        self.caught = caught_prev;
        let ecj = self.types.syms.ecj;
        let mut sequence_bad = vec![false; t.catches.len()];
        if ecj {
            for (i, c) in t.catches.iter().enumerate() {
                'alt: for (ty, pos) in &c.types {
                    if matches!(ty, Type::Error | Type::Array(_)) {
                        continue;
                    }
                    for prev in &t.catches[..i] {
                        for (pty, _) in &prev.types {
                            if !matches!(pty, Type::Error)
                                && !matches!(pty, Type::Array(_))
                                && self.types.is_subtype(ty, pty)
                            {
                                self.diagnostics.push(
                                    Diagnostic::error(messages::INVALID_CATCH_BLOCK_SEQUENCE)
                                        .arg(self.types.display(ty))
                                        .arg(self.types.display(pty))
                                        .at(Span::new(self.file, TextRange::empty(*pos))),
                                );
                                sequence_bad[i] = true;
                                break 'alt;
                            }
                        }
                    }
                }
            }
        }
        let mut caught_in_try: Vec<Type> = Vec::new();
        for (index, c) in t.catches.iter().enumerate() {
            let mut ctypes = Vec::new();
            let rethrown = self.diff(&thrown_in_try, &caught_in_try);
            let multi = c.types.len() > 1;
            for (exc, pos) in &c.types {
                if matches!(exc, Type::Error) {
                    continue;
                }
                ctypes.push(exc.clone());
                if exc.class_id() == Some(syms.object) {
                    continue;
                }
                let pos = if ecj || multi { *pos } else { c.pos };
                if !sequence_bad[index] {
                    self.check_caught_type(pos, exc, &thrown_in_try, &caught_in_try);
                }
                caught_in_try = self.incl(exc, &caught_in_try);
            }
            let precise = self.intersect(&ctypes, &rethrown);
            let effectively_final = !assigned_in(&c.body.stmts, c.param);
            let mut map = self.precise.last().cloned().unwrap_or_default();
            if effectively_final {
                map.insert(c.param, precise);
            } else {
                map.remove(&c.param);
            }
            self.precise.push(map);
            self.stats(&c.body.stmts);
            self.precise.pop();
        }
        match &t.finalizer {
            Some(f) => {
                let saved_thrown = std::mem::take(&mut self.thrown);
                let exits = std::mem::replace(&mut self.pending, saved);
                self.stats(&f.stmts);
                if self.facts.finally_cannot_complete.contains(&t.id) {
                    self.thrown = self.union(&self.thrown, &thrown_prev);
                } else {
                    let rest = self.diff(&thrown_in_try, &caught_in_try);
                    self.thrown = self.union(&self.thrown, &rest);
                    self.thrown = self.union(&self.thrown, &saved_thrown);
                    self.pending.extend(exits);
                }
            }
            None => {
                let rest = self.diff(&thrown_in_try, &caught_in_try);
                self.thrown = self.union(&self.thrown, &rest);
                let exits = std::mem::replace(&mut self.pending, saved);
                self.pending.extend(exits);
            }
        }
    }

    fn check_caught_type(
        &mut self,
        pos: TextSize,
        exc: &Type,
        thrown_in_try: &[Type],
        caught_in_try: &[Type],
    ) {
        let shown = self.types.display(exc);
        if self.types.syms.ecj {
            if self.subset(exc, caught_in_try) {
                return;
            }
            if !self.is_unchecked(exc)
                && !self.is_exception_or_throwable(exc)
                && !self.intersects(exc, thrown_in_try)
            {
                self.report(messages::EXCEPT_NEVER_THROWN, pos, vec![shown]);
                return;
            }
            let catchable = self.intersect(std::slice::from_ref(exc), thrown_in_try);
            if self.diff(&catchable, caught_in_try).is_empty()
                && !self.is_exception_or_throwable(exc)
            {
                self.diagnostics.push(
                    Diagnostic::warning(messages::MASKED_CATCH)
                        .arg(shown)
                        .at(Span::new(self.file, TextRange::empty(pos))),
                );
            }
            return;
        }
        if self.subset(exc, caught_in_try) {
            self.report(messages::EXCEPT_ALREADY_CAUGHT, pos, vec![shown]);
        } else if !self.is_unchecked(exc)
            && !self.is_exception_or_throwable(exc)
            && !self.intersects(exc, thrown_in_try)
        {
            self.report(messages::EXCEPT_NEVER_THROWN, pos, vec![shown]);
        } else {
            let catchable = self.intersect(std::slice::from_ref(exc), thrown_in_try);
            if self.diff(&catchable, caught_in_try).is_empty()
                && !self.is_exception_or_throwable(exc)
            {
                let list = catchable
                    .iter()
                    .map(|t| self.types.display(t))
                    .collect::<Vec<_>>()
                    .join(",");
                let key = if catchable.len() == 1 {
                    messages::UNREACHABLE_CATCH
                } else {
                    messages::UNREACHABLE_CATCH1
                };
                let mut d =
                    Diagnostic::warning(key).at(Span::new(self.file, TextRange::empty(pos)));
                d.args = vec![list];
                self.diagnostics.push(d);
            }
        }
    }

    fn method(&mut self, m: &'u MethodUnit) {
        let Some(body) = &m.body else {
            return;
        };
        let caught_prev = self.caught.clone();
        self.caught = self.union(&self.caught, &m.throws);
        self.generated_ctor = matches!(
            m.kind,
            MethodKind::Constructor {
                generated: true,
                ..
            }
        );
        self.tables.push(&m.locals);
        self.stats(&body.stmts);
        self.tables.pop();
        self.generated_ctor = false;
        let exits = std::mem::take(&mut self.pending);
        for e in exits {
            if matches!(e, Exit::Thrown { .. }) {
                self.pending.push(e);
            }
        }
        self.caught = caught_prev;
    }
}

fn assigned_in(stmts: &[Stmt], local: LocalId) -> bool {
    stmts.iter().any(|s| stmt_assigns(s, local))
}

fn stmt_assigns(s: &Stmt, l: LocalId) -> bool {
    let e = |x: &Expr| expr_assigns(x, l);
    match &s.kind {
        StmtKind::Expr(x) | StmtKind::Throw(x) | StmtKind::Yield { value: x, .. } => e(x),
        StmtKind::Local { init, .. } => init.as_ref().is_some_and(e),
        StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => assigned_in(&b.stmts, l),
        StmtKind::If {
            cond,
            then,
            otherwise,
        } => {
            e(cond)
                || stmt_assigns(then, l)
                || otherwise.as_ref().is_some_and(|o| stmt_assigns(o, l))
        }
        StmtKind::While { cond, body, .. } | StmtKind::DoWhile { body, cond, .. } => {
            e(cond) || stmt_assigns(body, l)
        }
        StmtKind::For {
            init,
            cond,
            update,
            body,
            ..
        } => {
            assigned_in(init, l)
                || cond.as_ref().is_some_and(e)
                || assigned_in(update, l)
                || stmt_assigns(body, l)
        }
        StmtKind::ForEachArray { array, body, .. } => e(array) || stmt_assigns(body, l),
        StmtKind::Labeled { body, .. } => stmt_assigns(body, l),
        StmtKind::Switch(sw) => switch_assigns(sw, l),
        StmtKind::Try(t) => {
            t.resources.iter().any(|r| e(&r.init))
                || assigned_in(&t.body.stmts, l)
                || t.catches.iter().any(|c| assigned_in(&c.body.stmts, l))
                || t.finalizer
                    .as_ref()
                    .is_some_and(|f| assigned_in(&f.stmts, l))
        }
        StmtKind::Synchronized { lock, body, .. } => e(lock) || assigned_in(&body.stmts, l),
        StmtKind::Assert { cond, detail, .. } => e(cond) || detail.as_deref().is_some_and(e),
        StmtKind::Return(v) => v.as_ref().is_some_and(e),
        StmtKind::Break(_)
        | StmtKind::Continue(_)
        | StmtKind::Empty
        | StmtKind::LocalClass { .. } => false,
    }
}

fn switch_assigns(sw: &SwitchStmt, l: LocalId) -> bool {
    expr_assigns(&sw.selector, l)
        || sw.cases.iter().any(|c| {
            c.guard.as_ref().is_some_and(|g| expr_assigns(g, l)) || assigned_in(&c.stmts, l)
        })
}

fn expr_assigns(x: &Expr, l: LocalId) -> bool {
    let r = |y: &Expr| expr_assigns(y, l);
    match &x.kind {
        ExprKind::Assign { target, value } | ExprKind::CompoundAssign { target, value, .. } => {
            matches!(target.kind, ExprKind::Local(id) if id == l) || r(target) || r(value)
        }
        ExprKind::IncDec { target, .. } => {
            matches!(target.kind, ExprKind::Local(id) if id == l) || r(target)
        }
        ExprKind::Field { receiver: a, .. }
        | ExprKind::ArrayLength(a)
        | ExprKind::Unary { operand: a, .. }
        | ExprKind::Not(a)
        | ExprKind::CheckCast(a)
        | ExprKind::Convert { expr: a, .. }
        | ExprKind::Box { expr: a, .. }
        | ExprKind::Unbox { expr: a, .. }
        | ExprKind::InstanceOf { expr: a, .. }
        | ExprKind::PatternTest { expr: a, .. } => r(a),
        ExprKind::Switch(sw) => switch_assigns(sw, l),
        ExprKind::Let { stmts, expr } => assigned_in(stmts, l) || r(expr),
        ExprKind::ArrayElement { array: a, index: b }
        | ExprKind::Binary { lhs: a, rhs: b, .. }
        | ExprKind::RefCompare { lhs: a, rhs: b, .. }
        | ExprKind::CondAnd(a, b)
        | ExprKind::CondOr(a, b)
        | ExprKind::Seq { first: a, then: b } => r(a) || r(b),
        ExprKind::Conditional {
            cond,
            then,
            otherwise,
            ..
        } => r(cond) || r(then) || r(otherwise),
        ExprKind::Invoke { receiver, args, .. } => {
            receiver.as_deref().is_some_and(r) || args.iter().any(r)
        }
        ExprKind::New { args, .. }
        | ExprKind::NewArray { dims: args }
        | ExprKind::ArrayLiteral { elements: args }
        | ExprKind::StringConcat(args) => args.iter().any(r),
        _ => false,
    }
}

pub fn exceptions<'u>(
    unit: &'u ClassUnit,
    types: &Types<'_>,
    facts: &'u FlowFacts,
    anon_sites: &'u FxHashMap<ClassId, &'u [AnonThrow]>,
) -> Vec<Diagnostic> {
    let mut x = Exc {
        unit: Some(unit),
        types,
        facts,
        file: unit.file,
        diagnostics: Vec::new(),
        thrown: Vec::new(),
        caught: Vec::new(),
        pending: Vec::new(),
        precise: Vec::new(),
        tables: Vec::new(),
        generated_ctor: false,
        scanning_inits: false,
        anon_sites,
        pending_calls: &FxHashMap::default(),
        pending_seen: Vec::new(),
    };
    for init in unit.initializers.iter().filter(|i| i.is_static()) {
        x.initializer(init);
        x.error_uncaught();
    }
    for m in &unit.methods {
        x.method(m);
        x.error_uncaught();
    }
    x.diagnostics
}

pub(crate) fn anon_init_thrown(
    unit: &ClassUnit,
    nested: &[ClassUnit],
    types: &Types<'_>,
    super_thrown: &[Type],
) -> (Vec<AnonThrow>, Vec<Type>) {
    let anon_sites = anon_sites(nested);
    let anon_sites = &anon_sites;
    let inits: Vec<(&Initializer, FlowFacts)> = unit
        .initializers
        .iter()
        .filter(|i| !i.is_static())
        .map(|i| {
            let facts = match i {
                Initializer::Block { body, .. } => crate::flow::block_facts(unit.file, body),
                Initializer::Field { .. } => FlowFacts::default(),
            };
            (i, facts)
        })
        .collect();
    let none = FlowFacts::default();
    let mut x = Exc {
        unit: Some(unit),
        types,
        facts: &none,
        file: unit.file,
        diagnostics: Vec::new(),
        thrown: Vec::new(),
        caught: super_thrown.to_vec(),
        pending: Vec::new(),
        precise: Vec::new(),
        tables: Vec::new(),
        generated_ctor: false,
        scanning_inits: true,
        anon_sites,
        pending_calls: &FxHashMap::default(),
        pending_seen: Vec::new(),
    };
    for t in super_thrown {
        x.mark_thrown(unit.decl_pos, t, Kind::Normal);
    }
    let mut sites = Vec::new();
    for (init, facts) in &inits {
        x.facts = facts;
        x.initializer(init);
        for e in std::mem::take(&mut x.pending) {
            if let Exit::Thrown { pos, ty, kind } = e {
                let closed = match kind {
                    Kind::ImplicitClose(name, _) => Some(Symbol::intern(&name)),
                    Kind::Normal | Kind::DefaultCtor => None,
                };
                sites.push(AnonThrow { pos, ty, closed });
            }
        }
    }
    (sites, x.thrown)
}

pub(crate) fn lambda_thrown(
    file: FileId,
    types: &Types<'_>,
    body: &Block,
    nested: &[ClassUnit],
    pending_calls: &FxHashMap<TextSize, Vec<Type>>,
) -> Vec<Type> {
    let facts = crate::flow::block_facts(file, body);
    let mut x = Exc {
        unit: None,
        types,
        facts: &facts,
        file,
        diagnostics: Vec::new(),
        thrown: Vec::new(),
        caught: vec![Type::class(types.syms.throwable)],
        pending: Vec::new(),
        precise: Vec::new(),
        tables: Vec::new(),
        generated_ctor: false,
        scanning_inits: false,
        anon_sites: &anon_sites(nested),
        pending_calls,
        pending_seen: Vec::new(),
    };
    x.stats(&body.stmts);
    if let Some(thrown) = pending_calls.get(&TextSize::from(u32::MAX)) {
        for t in thrown {
            if matches!(t, Type::Infer(_)) {
                if !x.thrown.contains(t) {
                    x.thrown.push(t.clone());
                }
            } else {
                x.thrown = x.incl(t, &x.thrown);
            }
        }
    }
    x.thrown
}

pub fn anon_sites(units: &[ClassUnit]) -> FxHashMap<ClassId, &[AnonThrow]> {
    units
        .iter()
        .filter(|u| !u.nest.anon_init_thrown.is_empty())
        .map(|u| (u.class, u.nest.anon_init_thrown.as_slice()))
        .collect()
}
