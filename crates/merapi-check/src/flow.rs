use merapi_diag::Diagnostic;
use merapi_model::Type;
use merapi_span::{FileId, Span, TextRange};
use rustc_hash::FxHashSet;

use crate::ir::*;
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
        match (self, other) {
            (Liveness::Alive, _) | (_, Liveness::Alive) => Liveness::Alive,
            (Liveness::Recovery, _) | (_, Liveness::Recovery) => Liveness::Recovery,
            _ => Liveness::Dead,
        }
    }
}

struct Flow {
    file: FileId,
    diagnostics: Vec<Diagnostic>,
    breaks: FxHashSet<TargetId>,
    continues: FxHashSet<TargetId>,
}

fn is_true(e: &Expr) -> bool {
    e.constant.as_ref().and_then(Const::as_bool) == Some(true)
}

fn is_false(e: &Expr) -> bool {
    e.constant.as_ref().and_then(Const::as_bool) == Some(false)
}

impl Flow {
    fn stmts(&mut self, stmts: &[Stmt], mut alive: Liveness) -> Liveness {
        for s in stmts {
            alive = self.scan(s, alive);
        }
        alive
    }

    fn scan(&mut self, s: &Stmt, alive: Liveness) -> Liveness {
        let mut alive = alive;
        if alive == Liveness::Dead {
            self.diagnostics.push(
                Diagnostic::error(messages::UNREACHABLE)
                    .at(Span::new(self.file, TextRange::empty(s.pos))),
            );
            if !matches!(s.kind, StmtKind::Empty) {
                alive = Liveness::Recovery;
            }
        }
        self.stmt(s, alive)
    }

    fn stmt(&mut self, s: &Stmt, alive: Liveness) -> Liveness {
        match &s.kind {
            StmtKind::Expr(_) | StmtKind::Local { .. } | StmtKind::Empty => alive,
            StmtKind::Block(b) => self.stmts(&b.stmts, alive),
            StmtKind::If {
                then, otherwise, ..
            } => {
                let after_then = self.scan(then, alive);
                match otherwise {
                    Some(o) => after_then.or(self.scan(o, alive)),
                    None => after_then.or(alive),
                }
            }
            StmtKind::While { target, cond, body } => {
                let body_alive = Liveness::from(!is_false(cond));
                self.scan(body, body_alive);
                Liveness::from(self.breaks.contains(target) || !is_true(cond))
            }
            StmtKind::DoWhile { target, body, cond } => {
                let after = self.scan(body, alive);
                let after = after.or(Liveness::from(self.continues.contains(target)));
                let normal = after != Liveness::Dead && !is_true(cond);
                Liveness::from(normal || self.breaks.contains(target))
            }
            StmtKind::For {
                target,
                init,
                cond,
                update,
                body,
            } => {
                let alive = self.stmts(init, alive);
                let cond_false = cond.as_ref().is_some_and(is_false);
                let cond_true = cond.as_ref().is_none_or(is_true);
                let body_alive = if cond_false { Liveness::Dead } else { alive };
                let after = self.scan(body, body_alive);
                let _ = after;
                let _ = update;
                Liveness::from(self.breaks.contains(target) || !cond_true)
            }
            StmtKind::ForEachArray { body, .. } => {
                self.scan(body, alive);
                alive
            }
            StmtKind::Labeled { target, body } => {
                let after = self.scan(body, alive);
                after.or(Liveness::from(self.breaks.contains(target)))
            }
            StmtKind::Break(t) => {
                self.breaks.insert(*t);
                Liveness::Dead
            }
            StmtKind::Continue(t) => {
                self.continues.insert(*t);
                Liveness::Dead
            }
            StmtKind::Return(_) | StmtKind::Throw(_) => Liveness::Dead,
        }
    }
}

pub fn flow(unit: &ClassUnit, types: &Types<'_>) -> Vec<Diagnostic> {
    let mut flow = Flow {
        file: unit.file,
        diagnostics: Vec::new(),
        breaks: FxHashSet::default(),
        continues: FxHashSet::default(),
    };
    let mut alive = Liveness::Alive;
    for statics in [true, false] {
        for entry in unit.init_order.iter().filter(|e| e.is_static == statics) {
            if alive == Liveness::Dead {
                flow.diagnostics.push(
                    Diagnostic::error(messages::UNREACHABLE)
                        .at(Span::new(unit.file, TextRange::empty(entry.pos))),
                );
                alive = Liveness::Recovery;
            }
            let Some(Initializer::Block { body, .. }) =
                entry.block.and_then(|i| unit.initializers.get(i))
            else {
                continue;
            };
            flow.breaks.clear();
            flow.continues.clear();
            alive = flow.stmts(&body.stmts, alive);
            if alive == Liveness::Dead {
                flow.diagnostics.push(
                    Diagnostic::error(messages::INITIALIZER_MUST_COMPLETE)
                        .at(Span::new(unit.file, TextRange::empty(entry.pos))),
                );
            }
        }
    }
    for m in &unit.methods {
        let Some(body) = &m.body else {
            continue;
        };
        flow.breaks.clear();
        flow.continues.clear();
        let alive = flow.stmts(&body.stmts, Liveness::Alive);
        let returns_value =
            !matches!(m.ret, Type::Void | Type::Error) && matches!(m.kind, MethodKind::Method);
        if alive == Liveness::Alive && returns_value {
            flow.diagnostics.push(
                Diagnostic::error(messages::MISSING_RETURN)
                    .arg(types.display(&m.ret))
                    .at(Span::new(unit.file, TextRange::empty(body.end))),
            );
        }
    }
    flow.diagnostics
}
