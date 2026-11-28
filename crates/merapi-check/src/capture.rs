use merapi_diag::Diagnostic;
use merapi_model::{FieldLookup, Flags};
use merapi_span::{FileId, Span, TextRange};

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
}

impl Capture<'_, '_> {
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
            ExprKind::Local(id) => (!self.facts.is_effectively_final(self.table, *id))
                .then(|| self.table[id.index()].name),
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
                (!self.field_is_final(field)).then_some(field.name)
            }
            _ => None,
        };
        if let Some(name) = bad {
            self.diagnostics.push(
                Diagnostic::error(messages::TRY_WITH_RESOURCES_EXPR_EFFECTIVELY_FINAL_VAR)
                    .arg(name.to_string())
                    .at(Span::new(self.file, TextRange::empty(r.pos))),
            );
        }
    }

    fn refs(&mut self, refs: &[CaptureRef]) {
        for r in refs {
            if r.write || !self.facts.is_effectively_final(self.table, r.local) {
                let name = self.table[r.local.index()].name;
                self.diagnostics.push(
                    Diagnostic::error(messages::CANT_REF_NON_EFFECTIVELY_FINAL_VAR)
                        .arg(name.to_string())
                        .arg("an inner class")
                        .at(Span::new(self.file, TextRange::empty(r.pos))),
                );
            }
        }
    }

    fn body(&mut self, stmts: &[Stmt]) {
        let mut found: Vec<CaptureRef> = Vec::new();
        crate::nested::walk_stmts(stmts, &mut |e, _| {
            if let ExprKind::New { refs, .. } = &e.kind {
                found.extend(refs.iter().copied());
            }
        });
        let mut markers = Vec::new();
        local_class_refs(stmts, &mut markers);
        found.extend(markers);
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
                if outside
                    && e.constant.is_none()
                    && !self.facts.is_effectively_final(self.table, *id)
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

    fn stmt(&mut self, s: &Stmt) {
        self.lambdas(s);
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

fn local_class_refs(stmts: &[Stmt], out: &mut Vec<CaptureRef>) {
    for s in stmts {
        match &s.kind {
            StmtKind::LocalClass { refs } => out.extend(refs.iter().copied()),
            StmtKind::Block(b) => local_class_refs(&b.stmts, out),
            StmtKind::If {
                then, otherwise, ..
            } => {
                local_class_refs(std::slice::from_ref(then), out);
                if let Some(o) = otherwise {
                    local_class_refs(std::slice::from_ref(o), out);
                }
            }
            StmtKind::While { body, .. }
            | StmtKind::DoWhile { body, .. }
            | StmtKind::ForEachArray { body, .. }
            | StmtKind::Labeled { body, .. } => local_class_refs(std::slice::from_ref(body), out),
            StmtKind::For { init, body, .. } => {
                local_class_refs(init, out);
                local_class_refs(std::slice::from_ref(body), out);
            }
            StmtKind::Switch(sw) => {
                for c in &sw.cases {
                    local_class_refs(&c.stmts, out);
                }
            }
            StmtKind::Try(t) => {
                local_class_refs(&t.body.stmts, out);
                for c in &t.catches {
                    local_class_refs(&c.body.stmts, out);
                }
                if let Some(f) = &t.finalizer {
                    local_class_refs(&f.stmts, out);
                }
            }
            StmtKind::Synchronized { body, .. } => local_class_refs(&body.stmts, out),
            _ => {}
        }
    }
}

pub fn capture(unit: &ClassUnit, types: &Types<'_>, facts: &FlowFacts) -> Vec<Diagnostic> {
    let mut c = Capture {
        types,
        facts,
        file: unit.file,
        table: &[],
        diagnostics: Vec::new(),
        reported: Vec::new(),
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
            }
        }
    }
    for m in &unit.methods {
        if let Some(body) = &m.body {
            c.table = &m.locals;
            c.body(&body.stmts);
        }
    }
    c.diagnostics
}
