use merapi_diag::Diagnostic;
use merapi_model::Type;
use merapi_span::{FileId, Span, TextRange, TextSize};
use rustc_hash::FxHashSet;

use crate::ir::*;
use crate::lint_messages as lm;
use crate::messages;
use crate::types::Types;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Liveness {
    Alive,
    Dead,
    Recovery,
}

impl Liveness {
    fn from(alive: bool) -> Liveness {
        if alive {
            Liveness::Alive
        } else {
            Liveness::Dead
        }
    }

    fn or(self, other: Liveness) -> Liveness {
        match self {
            Liveness::Alive => Liveness::Alive,
            Liveness::Dead => other,
            Liveness::Recovery => {
                if other == Liveness::Alive {
                    Liveness::Alive
                } else {
                    Liveness::Recovery
                }
            }
        }
    }

    fn and(self, other: Liveness) -> Liveness {
        match self {
            Liveness::Alive => other,
            Liveness::Dead => Liveness::Dead,
            Liveness::Recovery => {
                if other == Liveness::Dead {
                    Liveness::Dead
                } else {
                    Liveness::Recovery
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Jump {
    Break(TargetId),
    Continue(TargetId),
    Return,
}

pub(crate) fn is_true(e: &Expr) -> bool {
    e.constant.as_ref().and_then(Const::as_bool) == Some(true)
}

pub(crate) fn is_false(e: &Expr) -> bool {
    e.constant.as_ref().and_then(Const::as_bool) == Some(false)
}

#[derive(Clone, Copy)]
pub struct ClearEvent {
    pub seq: usize,
    pub table: usize,
    pub local: LocalId,
    pub pos: TextSize,
    pub captured_write: bool,
}

#[derive(Clone, Copy)]
pub struct CaptureEvent {
    pub seq: usize,
    pub table: usize,
    pub local: LocalId,
    pub pos: TextSize,
}

#[derive(Default)]
pub struct FlowFacts {
    pub finally_cannot_complete: FxHashSet<u32>,
    pub not_effectively_final: FxHashSet<(usize, LocalId)>,
    pub clear_events: Vec<ClearEvent>,
    pub capture_events: Vec<CaptureEvent>,
}

impl FlowFacts {
    pub fn is_effectively_final(&self, table: &[LocalVar], local: LocalId) -> bool {
        table[local.index()].is_final
            || !self
                .not_effectively_final
                .contains(&(table.as_ptr() as usize, local))
    }
}

fn expr_binds_pattern(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::PatternTest { pattern, .. } => crate::switch::pattern_has_bindings(pattern),
        _ => {
            let mut found = false;
            e.for_each_child(&mut |c| found = found || expr_binds_pattern(c));
            found
        }
    }
}

fn case_binds_pattern(c: &Case) -> bool {
    c.pats.iter().any(|(label, _)| {
        matches!(label, CaseLabel::Pattern(p) if crate::switch::pattern_has_bindings(p))
    }) || c.guard.as_ref().is_some_and(expr_binds_pattern)
}

fn expr_refers(e: &Expr, var: LocalId) -> bool {
    match &e.kind {
        ExprKind::Local(id) => *id == var,
        ExprKind::Lambda(l) => l.body.stmts.iter().any(|s| stmt_refers(s, var)),
        ExprKind::New { refs, .. } if refs.iter().any(|r| r.local == var) => true,
        _ => {
            let mut found = false;
            e.for_each_child(&mut |c| found = found || expr_refers(c, var));
            found
        }
    }
}

fn stmt_refers(s: &Stmt, var: LocalId) -> bool {
    if let StmtKind::LocalClass { refs, .. } = &s.kind
        && refs.iter().any(|r| r.local == var)
    {
        return true;
    }
    let mut found = false;
    for part in s.parts() {
        found = found
            || match part {
                crate::walk::Part::Expr(e) => expr_refers(e, var),
                crate::walk::Part::Stmt(st) => stmt_refers(st, var),
            };
    }
    found
}

struct Alive {
    names: Vec<merapi_span::Symbol>,
    unnamed: Vec<LocalId>,
    file: FileId,
    diagnostics: Vec<Diagnostic>,
    alive: Liveness,
    pending: Vec<Jump>,
    facts: FlowFacts,
    legacy_exhaustive: bool,
    missing_cases: bool,
    live_breaks: Vec<TargetId>,
    ecj: bool,
}

enum Nested<'e> {
    Lambda(&'e Lambda),
    Switch(&'e SwitchStmt),
}

fn nested_in_expr<'e>(e: &'e Expr, out: &mut Vec<Nested<'e>>) {
    match &e.kind {
        ExprKind::Lambda(l) => out.push(Nested::Lambda(l)),
        ExprKind::Switch(sw) => out.push(Nested::Switch(sw)),
        _ => e.for_each_child(&mut |c| nested_in_expr(c, out)),
    }
}

fn yields_value(e: &Expr) -> bool {
    let mut nested = Vec::new();
    nested_in_expr(e, &mut nested);
    nested.iter().any(|n| matches!(n, Nested::Switch(_)))
}

impl Alive {
    fn error(&mut self, key: merapi_diag::MessageKey, pos: TextSize) {
        self.diagnostics
            .push(Diagnostic::error(key).at(Span::new(self.file, TextRange::empty(pos))));
    }

    fn set_locals(&mut self, locals: &[LocalVar]) {
        self.names = locals.iter().map(|l| l.name).collect();
        self.unnamed = (0..locals.len())
            .filter(|&i| locals[i].name.as_str() == "_")
            .map(|i| LocalId(i as u32))
            .collect();
    }

    fn warning(&mut self, category: &'static str, key: merapi_diag::MessageKey, pos: TextSize) {
        self.diagnostics.push(
            Diagnostic::warning(key)
                .lint(category)
                .at(Span::new(self.file, TextRange::empty(pos))),
        );
    }

    fn resolve(&mut self, jump: Jump, saved: Vec<Jump>) -> Liveness {
        let exits = std::mem::replace(&mut self.pending, saved);
        let mut resolved = false;
        for e in exits {
            if e == jump {
                resolved = true;
            } else {
                self.pending.push(e);
            }
        }
        Liveness::from(resolved)
    }

    fn resolve_continues(&mut self, target: TargetId) -> Liveness {
        let mut resolved = false;
        self.pending.retain(|e| {
            if *e == Jump::Continue(target) {
                resolved = true;
                false
            } else {
                true
            }
        });
        Liveness::from(resolved)
    }

    fn stats(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            if self.ecj && self.alive == Liveness::Dead {
                self.error(messages::UNREACHABLE, s.pos);
                return;
            }
            self.scan_stat(s);
        }
    }

    fn scan_stat(&mut self, s: &Stmt) {
        if self.alive == Liveness::Dead {
            self.error(messages::UNREACHABLE, s.pos);
            if !matches!(s.kind, StmtKind::Empty) {
                self.alive = Liveness::Recovery;
            }
        }
        self.stmt(s);
    }

    fn scan_block(&mut self, b: &Block, pos: TextSize) {
        if self.alive == Liveness::Dead {
            self.error(messages::UNREACHABLE, pos);
            self.alive = Liveness::Recovery;
        }
        self.stats(&b.stmts);
    }

    fn lambdas(&mut self, s: &Stmt) {
        let mut found = Vec::new();
        s.for_each_part(&mut |e| nested_in_expr(e, &mut found), &mut |_| {});
        self.nested(found);
    }

    fn nested(&mut self, found: Vec<Nested<'_>>) {
        for n in found {
            match n {
                Nested::Lambda(l) => self.lambda(l),
                Nested::Switch(sw) => self.switch_expr(sw),
            }
        }
    }

    fn switch_expr(&mut self, sw: &SwitchStmt) {
        let mut found = Vec::new();
        nested_in_expr(&sw.selector, &mut found);
        self.nested(found);
        let saved = std::mem::take(&mut self.pending);
        let prev_alive = self.alive;
        let n = sw.cases.len();
        for (i, c) in sw.cases.iter().enumerate() {
            self.alive = Liveness::Alive;
            if let Some(g) = &c.guard {
                let mut found = Vec::new();
                nested_in_expr(g, &mut found);
                self.nested(found);
            }
            self.stats(&c.stmts);
            if self.ecj
                && self.alive == Liveness::Alive
                && !c.rule
                && !c.stmts.is_empty()
                && let Some(next) = sw.cases.get(i + 1)
                && !case_binds_pattern(next)
            {
                self.warning("fallthrough", lm::POSSIBLE_FALL_THROUGH, next.pos);
            }
            if self.alive == Liveness::Alive {
                if c.rule {
                    self.error(messages::RULE_COMPLETES_NORMALLY, c.end);
                } else if i + 1 == n {
                    self.error(messages::SWITCH_EXPRESSION_COMPLETES_NORMALLY, sw.end);
                }
            }
        }
        if !self.ecj && !sw.info.unconditional && !sw.info.exhaustive {
            self.not_exhaustive(sw, true);
        }
        self.alive = prev_alive;
        let b = self.resolve(Jump::Break(sw.target), saved);
        self.alive = self.alive.or(b);
    }

    fn not_exhaustive(&mut self, sw: &SwitchStmt, expression: bool) {
        let at = Span::new(self.file, TextRange::empty(sw.pos));
        let missing = &sw.missing;
        let d = if missing.is_empty() || self.legacy_exhaustive {
            let key = match (expression, missing.is_empty()) {
                (true, true) => messages::NOT_EXHAUSTIVE,
                (false, true) => messages::NOT_EXHAUSTIVE_STATEMENT,
                (true, false) => messages::NOT_EXHAUSTIVE_LEGACY_DETAILS,
                (false, false) => messages::NOT_EXHAUSTIVE_STATEMENT_LEGACY_DETAILS,
            };
            let d = Diagnostic::error(key);
            if missing.is_empty() {
                d
            } else {
                d.arg(missing.join(", "))
            }
        } else {
            let key = match (expression, self.missing_cases) {
                (true, false) => messages::NOT_EXHAUSTIVE_DETAILS,
                (false, false) => messages::NOT_EXHAUSTIVE_STATEMENT_DETAILS,
                (true, true) => messages::NOT_EXHAUSTIVE_CASES,
                (false, true) => messages::NOT_EXHAUSTIVE_STATEMENT_CASES,
            };
            let items = missing
                .iter()
                .map(|m| raw_pattern(m))
                .collect::<Vec<_>>()
                .join(",");
            let raw = if self.missing_cases {
                let header = if missing.len() == 1 {
                    "missing.case"
                } else {
                    "missing.cases"
                };
                format!("(compiler.misc.{header},{{{items}}})")
            } else {
                items
            };
            let lines: Vec<String> = missing.iter().map(|m| format!("      {m}")).collect();
            let header = match (self.missing_cases, missing.len()) {
                (false, _) => "missing patterns:",
                (true, 1) => "missing case:",
                (true, _) => "missing cases:",
            };
            Diagnostic::error(key)
                .arg(missing.join(", "))
                .arg(lines.join("\n"))
                .arg(header)
                .arg(raw)
        };
        self.diagnostics.push(d.at(at));
    }

    fn lambda(&mut self, l: &Lambda) {
        let saved_alive = std::mem::replace(&mut self.alive, Liveness::Alive);
        let saved_pending = std::mem::take(&mut self.pending);
        for s in &l.body.stmts {
            self.scan_stat(s);
        }
        self.alive = saved_alive;
        self.pending = saved_pending;
    }

    fn stmt(&mut self, s: &Stmt) {
        self.lambdas(s);
        match &s.kind {
            StmtKind::Expr(_)
            | StmtKind::Local { .. }
            | StmtKind::Empty
            | StmtKind::LocalClass { .. }
            | StmtKind::Assert { .. } => {}
            StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => self.stats(&b.stmts),
            StmtKind::If {
                then, otherwise, ..
            } => {
                self.scan_stat(then);
                match otherwise {
                    Some(o) => {
                        let after_then = self.alive;
                        self.alive = Liveness::Alive;
                        self.scan_stat(o);
                        self.alive = self.alive.or(after_then);
                    }
                    None => self.alive = Liveness::Alive,
                }
            }
            StmtKind::While { target, cond, body } => {
                let saved = std::mem::take(&mut self.pending);
                self.alive = Liveness::from(!is_false(cond));
                self.scan_stat(body);
                let c = self.resolve_continues(*target);
                self.alive = self.alive.or(c);
                self.alive = self
                    .resolve(Jump::Break(*target), saved)
                    .or(Liveness::from(!is_true(cond)));
            }
            StmtKind::DoWhile { target, body, cond } => {
                let saved = std::mem::take(&mut self.pending);
                self.scan_stat(body);
                let c = self.resolve_continues(*target);
                self.alive = self.alive.or(c);
                if !self.ecj && yields_value(cond) {
                    self.alive = Liveness::Alive;
                }
                self.alive = self.alive.and(Liveness::from(!is_true(cond)));
                let b = self.resolve(Jump::Break(*target), saved);
                self.alive = self.alive.or(b);
            }
            StmtKind::For {
                target,
                init,
                cond,
                body,
                ..
            } => {
                self.stats(init);
                let saved = std::mem::take(&mut self.pending);
                self.alive = match cond {
                    Some(c) => Liveness::from(!is_false(c)),
                    None => Liveness::Alive,
                };
                self.scan_stat(body);
                let c = self.resolve_continues(*target);
                self.alive = self.alive.or(c);
                let exits = cond.as_ref().is_some_and(|c| !is_true(c));
                self.alive = self
                    .resolve(Jump::Break(*target), saved)
                    .or(Liveness::from(exits));
            }
            StmtKind::ForEachArray { target, body, .. } => {
                let saved = std::mem::take(&mut self.pending);
                self.scan_stat(body);
                let c = self.resolve_continues(*target);
                self.alive = self.alive.or(c);
                self.resolve(Jump::Break(*target), saved);
                self.alive = Liveness::Alive;
            }
            StmtKind::Labeled { target, body, .. } => {
                let saved = std::mem::take(&mut self.pending);
                self.scan_stat(body);
                let b = self.resolve(Jump::Break(*target), saved);
                self.alive = self.alive.or(b);
            }
            StmtKind::Switch(sw) => {
                let saved = std::mem::take(&mut self.pending);
                for (i, c) in sw.cases.iter().enumerate() {
                    self.alive = Liveness::Alive;
                    if let Some(g) = &c.guard {
                        let mut found = Vec::new();
                        nested_in_expr(g, &mut found);
                        self.nested(found);
                    }
                    self.stats(&c.stmts);
                    if self.alive != Liveness::Dead && c.rule {
                        self.pending.push(Jump::Break(sw.target));
                        self.alive = Liveness::Dead;
                    }
                    if self.alive == Liveness::Alive
                        && !c.stmts.is_empty()
                        && let Some(next) = sw.cases.get(i + 1)
                    {
                        self.warning("fallthrough", lm::POSSIBLE_FALL_THROUGH, next.pos);
                    }
                }
                if !self.ecj
                    && sw.info.needs_exhaustive
                    && !sw.info.unconditional
                    && !sw.info.exhaustive
                {
                    self.not_exhaustive(sw, false);
                }
                if !sw.info.unconditional && !sw.info.needs_exhaustive {
                    self.alive = Liveness::Alive;
                }
                let b = self.resolve(Jump::Break(sw.target), saved);
                self.alive = self.alive.or(b);
            }
            StmtKind::Yield { target, .. } => {
                self.pending.push(Jump::Break(*target));
                self.alive = Liveness::Dead;
            }
            StmtKind::Try(t) => {
                for (i, r) in t.resources.iter().enumerate().filter(|(_, r)| r.declared) {
                    if let Some(name) = self.names.get(r.var.index()).copied()
                        && !self.unnamed.contains(&r.var)
                        && !t.resources[i + 1..]
                            .iter()
                            .any(|later| expr_refers(&later.init, r.var))
                        && !t.body.stmts.iter().any(|s| stmt_refers(s, r.var))
                    {
                        self.diagnostics.push(
                            Diagnostic::warning(lm::TRY_RESOURCE_NOT_REFERENCED)
                                .arg(name.to_string())
                                .lint("try")
                                .at(Span::new(self.file, TextRange::empty(r.pos))),
                        );
                    }
                }
                let saved = std::mem::take(&mut self.pending);
                self.scan_block(&t.body, s.pos);
                let mut alive_end = self.alive;
                for c in &t.catches {
                    self.alive = Liveness::Alive;
                    self.stats(&c.body.stmts);
                    alive_end = alive_end.or(self.alive);
                }
                match &t.finalizer {
                    Some(f) => {
                        let exits = std::mem::replace(&mut self.pending, saved);
                        self.alive = Liveness::Alive;
                        self.stats(&f.stmts);
                        if self.alive == Liveness::Dead {
                            self.warning("finally", lm::FINALLY_CANNOT_COMPLETE, f.end);
                            self.facts.finally_cannot_complete.insert(t.id);
                        } else {
                            self.pending.extend(exits);
                            self.alive = alive_end;
                        }
                    }
                    None => {
                        self.alive = alive_end;
                        let exits = std::mem::replace(&mut self.pending, saved);
                        self.pending.extend(exits);
                    }
                }
            }
            StmtKind::Synchronized { body, .. } => self.stats(&body.stmts),
            StmtKind::Break(TargetId(u32::MAX)) if self.ecj => {}
            StmtKind::Break(t) => {
                if self.alive == Liveness::Alive {
                    self.live_breaks.push(*t);
                }
                self.pending.push(Jump::Break(*t));
                self.alive = Liveness::Dead;
            }
            StmtKind::Continue(t) => {
                self.pending.push(Jump::Continue(*t));
                self.alive = Liveness::Dead;
            }
            StmtKind::Return(_) => {
                self.pending.push(Jump::Return);
                self.alive = Liveness::Dead;
            }
            StmtKind::Throw(_) => self.alive = Liveness::Dead,
        }
    }
}

pub(crate) fn stmt_can_complete(file: FileId, s: &Stmt) -> bool {
    let mut flow = Alive {
        names: Vec::new(),
        unnamed: Vec::new(),
        file,
        diagnostics: Vec::new(),
        alive: Liveness::Alive,
        pending: Vec::new(),
        facts: FlowFacts::default(),
        legacy_exhaustive: false,
        missing_cases: false,
        live_breaks: Vec::new(),
        ecj: false,
    };
    flow.scan_stat(s);
    flow.alive != Liveness::Dead
}

pub(crate) fn breaks_to(file: FileId, s: &Stmt, target: TargetId) -> bool {
    let mut flow = Alive {
        names: Vec::new(),
        unnamed: Vec::new(),
        file,
        diagnostics: Vec::new(),
        alive: Liveness::Alive,
        pending: Vec::new(),
        facts: FlowFacts::default(),
        legacy_exhaustive: false,
        missing_cases: false,
        live_breaks: Vec::new(),
        ecj: false,
    };
    flow.scan_stat(s);
    flow.live_breaks.contains(&target)
}

pub(crate) fn can_complete_normally(file: FileId, block: &Block) -> bool {
    can_complete_normally_for(file, block, false)
}

pub(crate) fn can_complete_normally_for(file: FileId, block: &Block, ecj: bool) -> bool {
    let mut flow = Alive {
        names: Vec::new(),
        unnamed: Vec::new(),
        file,
        diagnostics: Vec::new(),
        alive: Liveness::Alive,
        pending: Vec::new(),
        facts: FlowFacts::default(),
        legacy_exhaustive: false,
        missing_cases: false,
        live_breaks: Vec::new(),
        ecj,
    };
    flow.stats(&block.stmts);
    flow.alive != Liveness::Dead
}

pub(crate) fn block_facts(file: FileId, block: &Block) -> FlowFacts {
    let mut flow = Alive {
        names: Vec::new(),
        unnamed: Vec::new(),
        file,
        diagnostics: Vec::new(),
        alive: Liveness::Alive,
        pending: Vec::new(),
        facts: FlowFacts::default(),
        legacy_exhaustive: false,
        missing_cases: false,
        live_breaks: Vec::new(),
        ecj: false,
    };
    flow.stats(&block.stmts);
    flow.facts
}

pub(crate) fn missing_default_in(body: &Block, missing_default_ignored: bool) -> bool {
    fn switch_missing(sw: &SwitchStmt, expression: bool, ignored: bool) -> bool {
        sw.info.enum_selector && (expression || ignored) && !sw.cases.iter().any(|c| c.is_default)
    }
    fn expr(e: &Expr, ignored: bool) -> bool {
        match &e.kind {
            ExprKind::Switch(sw) => {
                if switch_missing(sw, true, ignored) {
                    return true;
                }
                if expr(&sw.selector, ignored) {
                    return true;
                }
                for c in &sw.cases {
                    if c.label_exprs.iter().any(|le| expr(le, ignored)) {
                        return true;
                    }
                    if let Some(guard) = &c.guard
                        && expr(guard, ignored)
                    {
                        return true;
                    }
                    if c.stmts.iter().any(|st| stmt(st, ignored)) {
                        return true;
                    }
                }
                false
            }
            ExprKind::Let { stmts, expr: tail } => {
                stmts.iter().any(|st| stmt(st, ignored)) || expr(tail, ignored)
            }
            _ => {
                let mut found = false;
                e.for_each_child(&mut |child| {
                    if !found && expr(child, ignored) {
                        found = true;
                    }
                });
                found
            }
        }
    }
    fn stmt(s: &Stmt, ignored: bool) -> bool {
        if let StmtKind::Switch(sw) = &s.kind
            && switch_missing(sw, false, ignored)
        {
            return true;
        }
        let found = std::cell::Cell::new(false);
        s.for_each_part(
            &mut |e| {
                if !found.get() && expr(e, ignored) {
                    found.set(true);
                }
            },
            &mut |child| {
                if !found.get() && stmt(child, ignored) {
                    found.set(true);
                }
            },
        );
        found.get()
    }
    body.stmts.iter().any(|s| stmt(s, missing_default_ignored))
}

pub fn alive(
    unit: &ClassUnit,
    types: &Types<'_>,
    missing_default_ignored: bool,
) -> (Vec<Diagnostic>, FlowFacts) {
    let mut flow = Alive {
        names: Vec::new(),
        unnamed: Vec::new(),
        file: unit.file,
        diagnostics: Vec::new(),
        alive: Liveness::Alive,
        pending: Vec::new(),
        facts: FlowFacts::default(),
        legacy_exhaustive: types.syms.javac < 27,
        missing_cases: types.syms.javac >= 28,
        live_breaks: Vec::new(),
        ecj: types.syms.ecj,
    };
    for statics in [true, false] {
        for entry in unit.init_order.iter().filter(|e| e.is_static == statics) {
            if flow.alive == Liveness::Dead {
                if !flow.ecj {
                    flow.error(messages::UNREACHABLE, entry.pos);
                }
                flow.alive = Liveness::Recovery;
            }
            let Some(Initializer::Block { body, locals, .. }) =
                entry.block.and_then(|i| unit.initializers.get(i))
            else {
                if entry.block.is_none() {
                    let field = unit.initializers.iter().find_map(|i| match i {
                        Initializer::Field {
                            value,
                            pos,
                            is_static,
                            locals,
                            ..
                        } if *pos == entry.pos && *is_static == entry.is_static => {
                            Some((value, locals))
                        }
                        _ => None,
                    });
                    if let Some((value, locals)) = field {
                        flow.set_locals(locals);
                        let mut found = Vec::new();
                        nested_in_expr(value, &mut found);
                        flow.nested(found);
                    }
                }
                continue;
            };
            flow.set_locals(locals);
            flow.stats(&body.stmts);
            if flow.alive == Liveness::Dead {
                flow.error(messages::INITIALIZER_MUST_COMPLETE, entry.pos);
            }
            flow.pending.clear();
        }
    }
    for m in &unit.methods {
        let Some(body) = &m.body else {
            continue;
        };
        flow.alive = Liveness::Alive;
        flow.set_locals(&m.locals);
        let mandated = crate::records::compact_assignment_count(unit, m).min(body.stmts.len());
        let (user, assigns) = body.stmts.split_at(body.stmts.len() - mandated);
        flow.stats(user);
        if flow.alive != Liveness::Dead {
            flow.stats(assigns);
        }
        let unknown = types.syms.ecj && crate::ecj_spans::unknown_type(&m.ret);
        let returns_value = (unknown || !matches!(m.ret, Type::Void | Type::Error))
            && matches!(m.kind, MethodKind::Method);
        if flow.alive == Liveness::Alive && returns_value {
            let span = if types.syms.ecj && m.header_end > m.pos {
                TextRange::new(m.pos, m.header_end)
            } else {
                TextRange::empty(body.end)
            };
            let key = if types.syms.ecj && missing_default_in(body, missing_default_ignored) {
                messages::MISSING_RETURN_HINT_MISSING_DEFAULT
            } else {
                messages::MISSING_RETURN
            };
            flow.diagnostics.push(
                Diagnostic::error(key)
                    .arg(match unknown {
                        true => String::new(),
                        false => types.display(&m.ret),
                    })
                    .at(Span::new(unit.file, span)),
            );
        }
        flow.pending.clear();
    }
    (flow.diagnostics, flow.facts)
}

pub fn flow_nest(
    units: &[ClassUnit],
    types: &Types<'_>,
    null: Option<(&crate::enter::Sources, &crate::ecjflow::nulls::NullEnv<'_>)>,
    root: impl Fn(&[Diagnostic]) -> Option<merapi_syntax::SyntaxNode>,
    javac: u32,
    missing_default_ignored: bool,
) -> Vec<Diagnostic> {
    crate::types::clear_captures();
    let mut diagnostics = Vec::new();
    let mut facts = Vec::with_capacity(units.len());
    for unit in units {
        let (d, f) = alive(unit, types, missing_default_ignored);
        diagnostics.extend(d);
        facts.push(f);
    }
    if !types.syms.ecj
        && diagnostics.len() > 1
        && let Some(root) = root(&diagnostics)
    {
        use crate::flow_order::{Analyzer, sort};
        let (mut resources, mut alive): (Vec<_>, Vec<_>) = diagnostics
            .drain(..)
            .partition(|d| d.key == lm::TRY_RESOURCE_NOT_REFERENCED);
        sort(&mut alive, &root, Analyzer::Alive, javac);
        sort(&mut resources, &root, Analyzer::Assign, javac);
        diagnostics.append(&mut alive);
        diagnostics.append(&mut resources);
    }
    let anon_reads = crate::assign::AnonReads::new(units);
    let nulls = null.map(|(sources, env)| {
        crate::ecjflow::nulls::Nulls::new(types.model, sources, env, types.mt)
    });
    for (unit, f) in units.iter().zip(facts.iter_mut()) {
        let null_fields = nulls.as_ref().map(|n| crate::assign::NullFields {
            fields: n
                .uninitialized_fields(unit)
                .into_iter()
                .zip(&unit.fields)
                .map(|(k, field)| {
                    k.map(|nonnull| {
                        if nonnull {
                            crate::assign::NullField::NonNull
                        } else {
                            crate::assign::NullField::Free(types.display(&field.ty))
                        }
                    })
                })
                .collect(),
            anno: n.nonnull_name.clone(),
        });
        let (assign, not_effectively_final, clear_events, capture_events, resource_scans) =
            crate::assign::assign(
                unit,
                f,
                &anon_reads,
                types.syms.ecj,
                missing_default_ignored,
                null_fields.as_ref(),
            );
        if !types.syms.ecj {
            repeat_unused_resources(&mut diagnostics, &resource_scans);
        }
        diagnostics.extend(assign);
        f.not_effectively_final = not_effectively_final;
        f.clear_events = clear_events;
        f.capture_events = capture_events;
    }
    let anon_sites = crate::exc::anon_sites(units);
    for (unit, f) in units.iter().zip(&facts) {
        diagnostics.extend(crate::exc::exceptions(unit, types, f, &anon_sites));
    }
    for (unit, f) in units.iter().zip(&facts) {
        diagnostics.extend(crate::capture::capture(unit, types, f));
    }
    diagnostics
}

fn repeat_unused_resources(diagnostics: &mut Vec<Diagnostic>, scans: &[TextSize]) {
    if scans.len() < 2 {
        return;
    }
    let seen: rustc_hash::FxHashSet<TextSize> = scans.iter().copied().collect();
    if seen.len() == scans.len() {
        return;
    }
    let start = |d: &Diagnostic| d.primary.as_ref().map(|l| l.span.range.start());
    let unused = |d: &Diagnostic| {
        d.key == lm::TRY_RESOURCE_NOT_REFERENCED && start(d).is_some_and(|pos| seen.contains(&pos))
    };
    let Some(first) = diagnostics.iter().position(unused) else {
        return;
    };
    let warned: Vec<Diagnostic> = diagnostics.extract_if(.., |d| unused(d)).collect();
    let warned_at = |pos: &TextSize| warned.iter().find(|d| start(d) == Some(*pos)).cloned();
    diagnostics.splice(first..first, scans.iter().filter_map(warned_at));
}

fn split_top(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' | '<' => depth += 1,
            ')' | '>' => depth -= 1,
            ',' if depth == 0 => {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    let last = s[start..].trim();
    if !last.is_empty() {
        out.push(last);
    }
    out
}

fn raw_pattern(p: &str) -> String {
    let p = p.trim();
    if let Some(ty) = p.strip_suffix(" _") {
        return format!("(compiler.misc.binding.pattern: {ty})");
    }
    if let (Some(open), true) = (p.find('('), p.ends_with(')')) {
        let nested: Vec<String> = split_top(&p[open + 1..p.len() - 1])
            .into_iter()
            .map(raw_pattern)
            .collect();
        return format!(
            "(compiler.misc.record.pattern: {}, {})",
            &p[..open],
            nested.join(",")
        );
    }
    match p.rsplit_once('.') {
        Some((ty, constant)) => {
            format!("(compiler.misc.enum.constant.pattern: {ty}, {constant})")
        }
        None => p.to_string(),
    }
}
