use merapi_model::Type;
use merapi_span::{FileId, TextSize};
use rustc_hash::FxHashMap;

use crate::ir::{Block, Expr, ExprKind, LocalId, LocalVar, Stmt, StmtKind, SwitchStmt, TryStmt};
use crate::types::Types;

pub(crate) struct Thrown<'a> {
    pub types: &'a Types<'a>,
    pub file: FileId,
    pub locals: &'a [LocalVar],
    pub assigned: &'a dyn Fn(TextSize) -> bool,
    pub caught: FxHashMap<LocalId, Vec<Type>>,
    pub raised: Vec<Type>,
}

impl Thrown<'_> {
    pub fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Try(t) => return self.try_stmt(t),
            StmtKind::Switch(sw) => return self.switch(sw),
            StmtKind::Throw(e) => {
                let rethrown = match &e.kind {
                    ExprKind::Local(id) => self.caught.get(id).cloned(),
                    _ => None,
                };
                self.raised
                    .extend(rethrown.unwrap_or_else(|| vec![e.ty.clone()]));
            }
            _ => {}
        }
        let mut exprs: Vec<&Expr> = Vec::new();
        let mut stmts: Vec<&Stmt> = Vec::new();
        s.for_each_part(&mut |e| exprs.push(e), &mut |st| stmts.push(st));
        for e in exprs {
            self.expr(e);
        }
        for st in stmts {
            self.stmt(st);
        }
    }

    fn switch(&mut self, sw: &SwitchStmt) {
        self.expr(&sw.selector);
        for c in &sw.cases {
            if let Some(g) = &c.guard {
                self.expr(g);
            }
            for s in &c.stmts {
                self.stmt(s);
            }
        }
    }

    pub fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Lambda(_) => return,
            ExprKind::Switch(sw) => return self.switch(sw),
            ExprKind::Let { stmts, expr } => {
                for s in stmts {
                    self.stmt(s);
                }
                return self.expr(expr);
            }
            ExprKind::Invoke { thrown, .. } | ExprKind::New { thrown, .. } => {
                self.raised.extend(thrown.iter().cloned());
            }
            _ => {}
        }
        let mut children: Vec<&Expr> = Vec::new();
        e.for_each_child(&mut |c| children.push(c));
        for c in children {
            self.expr(c);
        }
    }

    fn try_stmt(&mut self, t: &TryStmt) {
        let outer = std::mem::take(&mut self.raised);
        for r in &t.resources {
            self.expr(&r.init);
            self.raised.extend(r.close_thrown.iter().cloned());
        }
        self.block(&t.body);
        let mut raised = std::mem::take(&mut self.raised);
        let mut precise: Vec<Vec<Type>> = Vec::new();
        for c in &t.catches {
            let mut reaching = Vec::new();
            for (caught, _) in &c.types {
                raised.retain(|r| {
                    let specific = self.types.is_subtype(r, caught);
                    if specific {
                        reaching.push(r.clone());
                    } else if self.types.is_subtype(caught, r) {
                        reaching.push(caught.clone());
                    }
                    !specific
                });
            }
            precise.push(reaching);
        }
        self.raised = raised;
        for (c, reaching) in t.catches.iter().zip(precise) {
            let kept = self
                .locals
                .get(c.param.index())
                .is_some_and(|l| !(self.assigned)(l.pos));
            if kept {
                self.caught.insert(c.param, reaching);
            }
            self.block(&c.body);
        }
        if let Some(f) = &t.finalizer {
            if !crate::flow::can_complete_normally(self.file, f) {
                self.raised.clear();
            }
            self.block(f);
        }
        let inner = std::mem::replace(&mut self.raised, outer);
        self.raised.extend(inner);
    }
}
