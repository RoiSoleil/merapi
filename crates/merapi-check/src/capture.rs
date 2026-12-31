use merapi_diag::Diagnostic;
use merapi_model::{FieldLookup, Flags, Type};
use merapi_span::{FileId, Span, TextRange, TextSize};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::flow::FlowFacts;
use crate::ir::*;
use crate::messages;
use crate::types::Types;

struct Capture<'u, 't> {
    types: &'t Types<'t>,
    facts: &'u FlowFacts,
    file: FileId,
    table: &'u [LocalVar],
    diagnostics: Vec<Diagnostic>,
    reported: Vec<merapi_span::TextSize>,
    ecj: bool,
    tables: FxHashMap<usize, &'u [LocalVar]>,
    has_to: FxHashSet<(usize, LocalId)>,
    resource_has_to: FxHashSet<(usize, LocalId)>,
    guard_clears: FxHashSet<(usize, LocalId, TextSize)>,
}

impl Capture<'_, '_> {
    fn cleared_before(&self, local: LocalId, pos: TextSize) -> bool {
        let table = self.table.as_ptr() as usize;
        let seq = self
            .facts
            .capture_events
            .iter()
            .find(|e| e.table == table && e.local == local && e.pos == pos)
            .map(|e| e.seq);
        match seq {
            Some(seq) => self
                .facts
                .clear_events
                .iter()
                .any(|c| c.table == table && c.local == local && (c.seq < seq || c.pos == pos)),
            None => !self.facts.is_effectively_final(self.table, local),
        }
    }

    fn not_effectively_final(&self, local: LocalId, pos: TextSize) -> bool {
        if self.ecj {
            self.cleared_before(local, pos)
        } else {
            !self.facts.is_effectively_final(self.table, local)
        }
    }

    fn field_is_final(&self, field: &MemberRef) -> bool {
        let model = self.types.model;
        match model.find_field(field.owner, field.name.as_str()) {
            Ok(FieldLookup::Found(f)) => model
                .field(f)
                .is_some_and(|i| i.flags.contains(Flags::FINAL)),
            _ => true,
        }
    }

    fn resource(&mut self, r: &Resource) {
        if r.declared {
            return;
        }
        let mut e = &r.init;
        while let ExprKind::Seq { then, .. } = &e.kind {
            e = then;
        }
        let bad = match &e.kind {
            ExprKind::Local(id) => {
                let pair = (self.table.as_ptr() as usize, *id);
                self.has_to.insert(pair);
                self.resource_has_to.insert(pair);
                self.not_effectively_final(*id, e.pos)
                    .then(|| (self.table[id.index()].name, false))
            }
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
                (!self.field_is_final(field)).then_some((field.name, true))
            }
            _ => None,
        };
        if let Some((name, field)) = bad {
            let key = if self.ecj {
                if field {
                    messages::FIELD_MUST_BE_FINAL_FOR_RESOURCE
                } else {
                    messages::RESOURCE_LOCAL_MUST_BE_EFFECTIVELY_FINAL
                }
            } else {
                messages::TRY_WITH_RESOURCES_EXPR_EFFECTIVELY_FINAL_VAR
            };
            let range = if self.ecj {
                let end = r.close_end;
                TextRange::new(end - TextSize::from(name.as_str().len() as u32), end)
            } else {
                TextRange::empty(r.pos)
            };
            self.diagnostics.push(
                Diagnostic::error(key)
                    .arg(name.to_string())
                    .at(Span::new(self.file, range)),
            );
        }
    }

    fn refs(&mut self, refs: &[CaptureRef]) {
        for r in refs {
            self.has_to.insert((self.table.as_ptr() as usize, r.local));
            if r.write || self.not_effectively_final(r.local, r.pos) {
                let name = self.table[r.local.index()].name;
                self.diagnostics.push(
                    Diagnostic::error(messages::CANT_REF_NON_EFFECTIVELY_FINAL_VAR)
                        .arg(name.to_string())
                        .arg(if r.lambda {
                            "a lambda expression"
                        } else {
                            "an inner class"
                        })
                        .at(Span::new(self.file, TextRange::empty(r.pos))),
                );
            }
        }
    }

    fn clear_diagnostics(&mut self) {
        if !self.ecj {
            return;
        }
        for c in &self.facts.clear_events {
            if c.captured_write {
                continue;
            }
            if self.guard_clears.contains(&(c.table, c.local, c.pos)) {
                continue;
            }
            let pair = (c.table, c.local);
            if !self.has_to.contains(&pair) {
                continue;
            }
            let Some(table) = self.tables.get(&c.table) else {
                continue;
            };
            let var = &table[c.local.index()];
            if var.is_final {
                continue;
            }
            let auto = Type::class(self.types.syms.auto_closeable);
            let key =
                if self.resource_has_to.contains(&pair) || self.types.is_subtype(&var.ty, &auto) {
                    messages::RESOURCE_LOCAL_MUST_BE_EFFECTIVELY_FINAL
                } else {
                    messages::LOCAL_MUST_BE_EFFECTIVELY_FINAL
                };
            self.diagnostics.push(
                Diagnostic::error(key)
                    .arg(var.name.to_string())
                    .at(Span::new(self.file, TextRange::empty(c.pos))),
            );
        }
    }

    fn body(&mut self, stmts: &[Stmt]) {
        let mut found: Vec<CaptureRef> = Vec::new();
        for s in stmts {
            stmt_refs(s, &mut found);
        }
        self.stmts(stmts);
        found.sort_by_key(|r| r.pos);
        self.refs(&found);
    }

    fn stmts(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            self.stmt(s);
        }
    }

    fn lambdas(&mut self, s: &Stmt) {
        let mut found = Vec::new();
        s.for_each_part(
            &mut |e| crate::walk::lambdas_in_expr(e, &mut found),
            &mut |_| {},
        );
        for l in found {
            self.lambda(l);
        }
    }

    fn lambda(&mut self, l: &Lambda) {
        for s in &l.body.stmts {
            self.lambda_stmt(s, l.locals);
        }
    }

    fn lambda_stmt(&mut self, s: &Stmt, range: (u32, u32)) {
        if let StmtKind::Try(t) = &s.kind {
            for r in &t.resources {
                self.resource(r);
            }
        }
        for part in s.parts() {
            match part {
                crate::walk::Part::Expr(e) => self.lambda_expr(e, range),
                crate::walk::Part::Stmt(st) => self.lambda_stmt(st, range),
            }
        }
    }

    fn lambda_expr(&mut self, e: &Expr, range: (u32, u32)) {
        match &e.kind {
            ExprKind::Local(id) => {
                let outside = id.0 < range.0 || id.0 >= range.1;
                if outside {
                    self.has_to.insert((self.table.as_ptr() as usize, *id));
                }
                if outside
                    && (e.constant.is_none() || self.ecj)
                    && self.not_effectively_final(*id, e.pos)
                    && !self.reported.contains(&e.pos)
                {
                    self.reported.push(e.pos);
                    let name = self.table[id.index()].name;
                    self.diagnostics.push(
                        Diagnostic::error(messages::CANT_REF_NON_EFFECTIVELY_FINAL_VAR)
                            .arg(name.to_string())
                            .arg("a lambda expression".to_string())
                            .at(Span::new(self.file, TextRange::empty(e.pos))),
                    );
                }
            }
            ExprKind::Lambda(inner) => self.lambda(inner),
            _ => e.for_each_child(&mut |c| self.lambda_expr(c, range)),
        }
    }

    fn guards(&mut self, s: &Stmt) {
        fn deep<'e>(s: &'e Stmt, out: &mut Vec<&'e Expr>) {
            if let StmtKind::Switch(sw) = &s.kind {
                for c in &sw.cases {
                    if let Some(g) = &c.guard {
                        out.push(g);
                    }
                }
            }
            for part in s.parts() {
                match part {
                    crate::walk::Part::Expr(e) => in_expr(e, out),
                    crate::walk::Part::Stmt(st) => deep(st, out),
                }
            }
        }
        fn in_expr<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
            match &e.kind {
                ExprKind::Lambda(l) => {
                    for st in &l.body.stmts {
                        deep(st, out);
                    }
                }
                ExprKind::Switch(sw) => {
                    in_expr(&sw.selector, out);
                    for c in &sw.cases {
                        if let Some(g) = &c.guard {
                            out.push(g);
                        }
                        for st in &c.stmts {
                            deep(st, out);
                        }
                    }
                }
                _ => e.for_each_child(&mut |c| in_expr(c, out)),
            }
        }
        let mut found = Vec::new();
        if let StmtKind::Switch(sw) = &s.kind {
            for c in &sw.cases {
                if let Some(g) = &c.guard {
                    found.push(g);
                }
            }
        }
        s.for_each_part(&mut |e| in_expr(e, &mut found), &mut |_| {});
        for g in found {
            let start = min_pos(g);
            self.guard_expr(g, start);
        }
    }

    fn guard_assign(&mut self, target: &Expr, start: TextSize) {
        let (name, key) = match &target.kind {
            ExprKind::Local(id) if self.table[id.index()].pos < start => {
                let var = &self.table[id.index()];
                let pair = (self.table.as_ptr() as usize, *id);
                self.has_to.insert(pair);
                self.guard_clears.insert((pair.0, *id, target.pos));
                let key = if self.ecj && var.is_final && var.kind == VarKind::Local {
                    messages::FINAL_OUTER_LOCAL_ASSIGNMENT
                } else {
                    messages::CANNOT_ASSIGN_NOT_DECLARED_GUARD
                };
                (var.name, key)
            }
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
                (field.name, messages::CANNOT_ASSIGN_NOT_DECLARED_GUARD)
            }
            _ => return,
        };
        if !self.reported.contains(&target.pos) {
            self.reported.push(target.pos);
            self.diagnostics.push(
                Diagnostic::error(key)
                    .arg(name.to_string())
                    .at(Span::new(self.file, TextRange::empty(target.pos))),
            );
        }
    }

    fn guard_expr(&mut self, e: &Expr, start: TextSize) {
        match &e.kind {
            ExprKind::Assign { target, value } => {
                if !matches!(target.kind, ExprKind::Local(_)) {
                    self.guard_expr(target, start);
                }
                self.guard_expr(value, start);
                self.guard_assign(target, start);
            }
            ExprKind::CompoundAssign { target, value, .. } => {
                self.guard_expr(target, start);
                self.guard_expr(value, start);
                self.guard_assign(target, start);
            }
            ExprKind::IncDec { target, .. } => {
                self.guard_expr(target, start);
                self.guard_assign(target, start);
            }
            ExprKind::Local(id) => {
                if self.table[id.index()].pos < start {
                    self.has_to.insert((self.table.as_ptr() as usize, *id));
                }
                if e.constant.is_none()
                    && self.table[id.index()].pos < start
                    && self.not_effectively_final(*id, e.pos)
                    && !self.reported.contains(&e.pos)
                {
                    self.reported.push(e.pos);
                    let name = self.table[id.index()].name;
                    let diagnostic = if self.ecj {
                        Diagnostic::error(messages::CANNOT_ASSIGN_NOT_DECLARED_GUARD)
                            .arg(name.to_string())
                    } else {
                        Diagnostic::error(messages::CANT_REF_NON_EFFECTIVELY_FINAL_VAR)
                            .arg(name.to_string())
                            .arg("a guard".to_string())
                    };
                    self.diagnostics
                        .push(diagnostic.at(Span::new(self.file, TextRange::empty(e.pos))));
                }
            }
            ExprKind::Lambda(_) => {}
            _ => e.for_each_child(&mut |c| self.guard_expr(c, start)),
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        self.lambdas(s);
        self.guards(s);
        match &s.kind {
            StmtKind::Block(b) => self.stmts(&b.stmts),
            StmtKind::If {
                then, otherwise, ..
            } => {
                self.stmt(then);
                if let Some(o) = otherwise {
                    self.stmt(o);
                }
            }
            StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::ForEachArray { body, .. }
            | StmtKind::Labeled { body, .. } => self.stmt(body),
            StmtKind::For {
                init, update, body, ..
            } => {
                self.stmts(init);
                self.stmt(body);
                self.stmts(update);
            }
            StmtKind::Switch(sw) => {
                for c in &sw.cases {
                    self.stmts(&c.stmts);
                }
            }
            StmtKind::Try(t) => {
                for r in &t.resources {
                    self.resource(r);
                }
                self.stmts(&t.body.stmts);
                for c in &t.catches {
                    self.stmts(&c.body.stmts);
                }
                if let Some(f) = &t.finalizer {
                    self.stmts(&f.stmts);
                }
            }
            StmtKind::Synchronized { body, .. } => self.stmts(&body.stmts),
            _ => {}
        }
    }
}

fn stmt_refs(s: &Stmt, out: &mut Vec<CaptureRef>) {
    if let StmtKind::LocalClass { refs, .. } = &s.kind {
        out.extend(refs.iter().copied());
    }
    s.visit_parts(&mut |part| match part {
        crate::walk::Part::Expr(e) => expr_refs(e, out),
        crate::walk::Part::Stmt(st) => stmt_refs(st, out),
    });
}

fn expr_refs(e: &Expr, out: &mut Vec<CaptureRef>) {
    match &e.kind {
        ExprKind::New { refs, .. } => out.extend(refs.iter().copied()),
        ExprKind::Lambda(l) => {
            for s in &l.body.stmts {
                stmt_refs(s, out);
            }
        }
        _ => {}
    }
    e.for_each_child(&mut |c| expr_refs(c, out));
}

pub fn capture(unit: &ClassUnit, types: &Types<'_>, facts: &FlowFacts) -> Vec<Diagnostic> {
    let mut tables: FxHashMap<usize, &[LocalVar]> = FxHashMap::default();
    for init in &unit.initializers {
        let locals = match init {
            Initializer::Block { locals, .. } | Initializer::Field { locals, .. } => locals,
        };
        tables.insert(locals.as_ptr() as usize, locals);
    }
    for m in &unit.methods {
        tables.insert(m.locals.as_ptr() as usize, &m.locals);
    }
    let mut c = Capture {
        types,
        facts,
        file: unit.file,
        table: &[],
        diagnostics: Vec::new(),
        reported: Vec::new(),
        ecj: types.syms.ecj,
        tables,
        has_to: FxHashSet::default(),
        resource_has_to: FxHashSet::default(),
        guard_clears: FxHashSet::default(),
    };
    for init in &unit.initializers {
        match init {
            Initializer::Block { locals, body, .. } => {
                c.table = locals;
                c.body(&body.stmts);
            }
            Initializer::Field { locals, value, .. } => {
                c.table = locals;
                let mut found = Vec::new();
                crate::walk::lambdas_in_expr(value, &mut found);
                for l in found {
                    c.lambda(l);
                }
                let mut refs = Vec::new();
                expr_refs(value, &mut refs);
                refs.sort_by_key(|r| r.pos);
                c.refs(&refs);
            }
        }
    }
    for m in &unit.methods {
        if let Some(body) = &m.body {
            c.table = &m.locals;
            c.body(&body.stmts);
        }
    }
    c.clear_diagnostics();
    c.diagnostics
}

fn min_pos(e: &Expr) -> TextSize {
    let mut start = e.pos;
    e.for_each_child(&mut |c| start = start.min(min_pos(c)));
    start
}
