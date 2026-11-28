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

    fn stmts(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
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

pub fn capture(unit: &ClassUnit, types: &Types<'_>, facts: &FlowFacts) -> Vec<Diagnostic> {
    let mut c = Capture {
        types,
        facts,
        file: unit.file,
        table: &[],
        diagnostics: Vec::new(),
    };
    for init in &unit.initializers {
        if let Initializer::Block { locals, body, .. } = init {
            c.table = locals;
            c.stmts(&body.stmts);
        }
    }
    for m in &unit.methods {
        if let Some(body) = &m.body {
            c.table = &m.locals;
            c.stmts(&body.stmts);
        }
    }
    c.diagnostics
}
