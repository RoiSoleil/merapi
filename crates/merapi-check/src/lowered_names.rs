use merapi_span::Symbol;

use crate::ir::{
    Block, ClassUnit, Const, Expr, ExprKind, Initializer, LocalId, LocalVar, Stmt, StmtKind,
    SwitchStmt,
};
use crate::walk::PartMut;

pub fn name_lowered_locals(unit: &mut ClassUnit) {
    for init in &mut unit.initializers {
        match init {
            Initializer::Field { value, locals, .. } => Namer::new(locals).expr(value),
            Initializer::Block { body, locals, .. } => Namer::new(locals).block(body),
        }
    }
    for method in &mut unit.methods {
        if let Some(body) = &mut method.body {
            Namer::new(&mut method.locals).block(body);
        }
    }
}

struct Namer<'a> {
    table: &'a mut [LocalVar],
    index: u32,
    in_lambda: bool,
    resources: Vec<Symbol>,
}

impl<'a> Namer<'a> {
    fn new(table: &'a mut [LocalVar]) -> Namer<'a> {
        Namer {
            table,
            index: 0,
            in_lambda: false,
            resources: Vec::new(),
        }
    }

    fn name(&mut self, local: LocalId, name: Symbol) {
        if self.in_lambda {
            let var = &mut self.table[local.index()];
            var.name = name;
            var.synthetic = false;
        }
    }

    fn number(&mut self, local: LocalId, prefix: &str) {
        let name = Symbol::intern(&format!("{prefix}{}$", self.index));
        self.index += 1;
        self.name(local, name);
    }

    fn block(&mut self, block: &mut Block) {
        let saved = std::mem::replace(&mut self.index, 0);
        self.stmts(&mut block.stmts);
        self.index = saved;
    }

    fn stmts(&mut self, stmts: &mut [Stmt]) {
        for s in stmts {
            self.stmt(s);
        }
    }

    fn resource(&mut self, local: LocalId, depth: usize) {
        let mut name = format!("twrVar{depth}$");
        while self.resources.iter().any(|r| r.as_str() == name) {
            name.push('$');
        }
        let name = Symbol::intern(&name);
        self.resources.push(name);
        self.name(local, name);
    }

    fn switch(&mut self, sw: &mut SwitchStmt) {
        self.expr(&mut sw.selector);
        for c in &mut sw.cases {
            if let Some(g) = &mut c.guard {
                self.expr(g);
            }
            self.stmts(&mut c.stmts);
        }
        if let Some([value, index]) = sw.temps {
            self.number(value, "s");
            self.number(index, "tmp");
        }
    }

    fn stmt(&mut self, s: &mut Stmt) {
        match &mut s.kind {
            StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => self.block(b),
            StmtKind::Local { init, .. } => {
                if let Some(e) = init {
                    let saved = self.index;
                    self.expr(e);
                    self.index = saved;
                }
            }
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                let value = cond.constant.as_ref().and_then(Const::as_bool);
                self.expr(cond);
                if value != Some(false) {
                    self.stmt(then);
                }
                if value != Some(true)
                    && let Some(o) = otherwise
                {
                    self.stmt(o);
                }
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
                self.stmts(init);
                if let Some(c) = cond {
                    self.expr(c);
                }
                self.stmts(update);
                self.stmt(body);
            }
            StmtKind::ForEachArray { array, body, .. } => {
                let saved = self.index;
                self.expr(array);
                self.index = 0;
                self.stmt(body);
                self.index = saved;
            }
            StmtKind::Try(t) => {
                let saved = std::mem::replace(&mut self.index, 0);
                let outer = self.resources.len();
                for (depth, r) in t.resources.iter_mut().enumerate() {
                    if !r.declared {
                        self.resource(r.var, depth);
                    }
                }
                for r in &mut t.resources {
                    self.expr(&mut r.init);
                    self.index = 0;
                }
                self.block(&mut t.body);
                for c in &mut t.catches {
                    self.block(&mut c.body);
                }
                if let Some(f) = &mut t.finalizer {
                    self.block(f);
                }
                self.resources.truncate(outer);
                self.index = saved;
            }
            StmtKind::Synchronized { lock, body, .. } => {
                self.expr(lock);
                self.block(body);
            }
            StmtKind::Switch(sw) => self.switch(sw),
            _ => {
                for part in s.parts_mut() {
                    match part {
                        PartMut::Expr(e) => self.expr(e),
                        PartMut::Stmt(s) => self.stmt(s),
                    }
                }
            }
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Lambda(l) => {
                let saved = std::mem::replace(&mut self.in_lambda, true);
                if l.expression {
                    self.stmts(&mut l.body.stmts);
                } else {
                    self.block(&mut l.body);
                }
                self.in_lambda = saved;
            }
            ExprKind::Switch(sw) => self.switch(sw),
            ExprKind::Let { stmts, expr } => {
                for s in stmts {
                    self.stmt(s);
                    if let StmtKind::Local { local, .. } = s.kind {
                        let var = &self.table[local.index()];
                        let name = var.name.as_str();
                        if var.synthetic
                            && (name == "pv$" || name.starts_with("tmp") && name.ends_with('$'))
                        {
                            self.number(local, "tmp");
                        }
                    }
                }
                self.expr(expr);
            }
            _ => e.for_each_child_mut(&mut |c| self.expr(c)),
        }
    }
}
