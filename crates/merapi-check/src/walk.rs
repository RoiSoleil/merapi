use crate::ir::*;

impl Expr {
    pub fn for_each_child<'e>(&'e self, f: &mut dyn FnMut(&'e Expr)) {
        match &self.kind {
            ExprKind::Const
            | ExprKind::Null
            | ExprKind::Local(_)
            | ExprKind::This
            | ExprKind::StaticField { .. }
            | ExprKind::ClassLit(_)
            | ExprKind::AssertionsDisabled
            | ExprKind::OuterThis { .. }
            | ExprKind::Captured { .. }
            | ExprKind::Lambda(_)
            | ExprKind::Error => {}
            ExprKind::Field { receiver: a, .. }
            | ExprKind::ArrayLength(a)
            | ExprKind::Unary { operand: a, .. }
            | ExprKind::Not(a)
            | ExprKind::InstanceOf { expr: a, .. }
            | ExprKind::CheckCast(a)
            | ExprKind::Convert { expr: a, .. }
            | ExprKind::Box { expr: a, .. }
            | ExprKind::Unbox { expr: a, .. }
            | ExprKind::NullCheck(a)
            | ExprKind::SelectorCheck(a)
            | ExprKind::Guarded(a)
            | ExprKind::IncDec { target: a, .. } => f(a),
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
                f(a);
                f(b);
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                f(cond);
                f(then);
                f(otherwise);
            }
            ExprKind::Invoke { receiver, args, .. } => {
                if let Some(r) = receiver {
                    f(r);
                }
                args.iter().for_each(f);
            }
            ExprKind::New { args, .. }
            | ExprKind::NewArray { dims: args }
            | ExprKind::ArrayLiteral { elements: args }
            | ExprKind::StringConcat(args) => args.iter().for_each(f),
            ExprKind::MethodRef(m) => {
                if let Some(r) = &m.receiver {
                    f(r);
                }
            }
            ExprKind::Indy(i) => i.args.iter().for_each(f),
            ExprKind::Bootstrap(b) => b.args.iter().for_each(f),
            ExprKind::PatternTest { expr, .. } => f(expr),
            ExprKind::Switch(sw) => {
                f(&sw.selector);
                for c in &sw.cases {
                    c.label_exprs.iter().for_each(&mut *f);
                    if let Some(g) = &c.guard {
                        f(g);
                    }
                    for st in &c.stmts {
                        stmt_exprs(st, f);
                    }
                }
            }
            ExprKind::Let { stmts, expr } => {
                for st in stmts {
                    stmt_exprs(st, f);
                }
                f(expr);
            }
        }
    }

    pub fn for_each_child_mut<'e>(&'e mut self, f: &mut dyn FnMut(&'e mut Expr)) {
        match &mut self.kind {
            ExprKind::Const
            | ExprKind::Null
            | ExprKind::Local(_)
            | ExprKind::This
            | ExprKind::StaticField { .. }
            | ExprKind::ClassLit(_)
            | ExprKind::AssertionsDisabled
            | ExprKind::OuterThis { .. }
            | ExprKind::Captured { .. }
            | ExprKind::Lambda(_)
            | ExprKind::Error => {}
            ExprKind::Field { receiver: a, .. }
            | ExprKind::ArrayLength(a)
            | ExprKind::Unary { operand: a, .. }
            | ExprKind::Not(a)
            | ExprKind::InstanceOf { expr: a, .. }
            | ExprKind::CheckCast(a)
            | ExprKind::Convert { expr: a, .. }
            | ExprKind::Box { expr: a, .. }
            | ExprKind::Unbox { expr: a, .. }
            | ExprKind::NullCheck(a)
            | ExprKind::SelectorCheck(a)
            | ExprKind::Guarded(a)
            | ExprKind::IncDec { target: a, .. } => f(a),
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
                f(a);
                f(b);
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                f(cond);
                f(then);
                f(otherwise);
            }
            ExprKind::Invoke { receiver, args, .. } => {
                if let Some(r) = receiver {
                    f(r);
                }
                args.iter_mut().for_each(f);
            }
            ExprKind::New { args, .. }
            | ExprKind::NewArray { dims: args }
            | ExprKind::ArrayLiteral { elements: args }
            | ExprKind::StringConcat(args) => args.iter_mut().for_each(f),
            ExprKind::MethodRef(m) => {
                if let Some(r) = &mut m.receiver {
                    f(r);
                }
            }
            ExprKind::Indy(i) => i.args.iter_mut().for_each(f),
            ExprKind::Bootstrap(b) => b.args.iter_mut().for_each(f),
            ExprKind::PatternTest { expr, .. } => f(expr),
            ExprKind::Switch(sw) => {
                f(&mut sw.selector);
                for c in &mut sw.cases {
                    c.label_exprs.iter_mut().for_each(&mut *f);
                    if let Some(g) = &mut c.guard {
                        f(g);
                    }
                    for st in &mut c.stmts {
                        stmt_exprs_mut(st, f);
                    }
                }
            }
            ExprKind::Let { stmts, expr } => {
                for st in stmts {
                    stmt_exprs_mut(st, f);
                }
                f(expr);
            }
        }
    }
}

impl Stmt {
    pub fn for_each_part<'s>(
        &'s self,
        on_expr: &mut dyn FnMut(&'s Expr),
        on_stmt: &mut dyn FnMut(&'s Stmt),
    ) {
        match &self.kind {
            StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield { value: e, .. } => on_expr(e),
            StmtKind::LocalClass { .. } => {}
            StmtKind::Local { init, .. } => {
                if let Some(e) = init {
                    on_expr(e);
                }
            }
            StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => {
                b.stmts.iter().for_each(on_stmt)
            }
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                on_expr(cond);
                on_stmt(then);
                if let Some(o) = otherwise {
                    on_stmt(o);
                }
            }
            StmtKind::While { cond, body, .. } => {
                on_expr(cond);
                on_stmt(body);
            }
            StmtKind::DoWhile { body, cond, .. } => {
                on_stmt(body);
                on_expr(cond);
            }
            StmtKind::For {
                init,
                cond,
                update,
                body,
                ..
            } => {
                init.iter().for_each(&mut *on_stmt);
                if let Some(c) = cond {
                    on_expr(c);
                }
                on_stmt(body);
                update.iter().for_each(on_stmt);
            }
            StmtKind::ForEachArray { array, body, .. } => {
                on_expr(array);
                on_stmt(body);
            }
            StmtKind::Labeled { body, .. } => on_stmt(body),
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    on_expr(e);
                }
            }
            StmtKind::Try(t) => {
                for r in &t.resources {
                    on_expr(&r.init);
                }
                t.body.stmts.iter().for_each(&mut *on_stmt);
                for c in &t.catches {
                    c.body.stmts.iter().for_each(&mut *on_stmt);
                }
                if let Some(f) = &t.finalizer {
                    f.stmts.iter().for_each(on_stmt);
                }
            }
            StmtKind::Switch(sw) => {
                on_expr(&sw.selector);
                for c in &sw.cases {
                    c.label_exprs.iter().for_each(&mut *on_expr);
                    if let Some(g) = &c.guard {
                        on_expr(g);
                    }
                    c.stmts.iter().for_each(&mut *on_stmt);
                }
            }
            StmtKind::Synchronized { lock, body, .. } => {
                on_expr(lock);
                body.stmts.iter().for_each(on_stmt);
            }
            StmtKind::Assert { cond, detail, .. } => {
                on_expr(cond);
                if let Some(d) = detail {
                    on_expr(d);
                }
            }
            StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Empty => {}
        }
    }

    pub fn for_each_part_mut<'s>(
        &'s mut self,
        on_expr: &mut dyn FnMut(&'s mut Expr),
        on_stmt: &mut dyn FnMut(&'s mut Stmt),
    ) {
        match &mut self.kind {
            StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Yield { value: e, .. } => on_expr(e),
            StmtKind::LocalClass { .. } => {}
            StmtKind::Local { init, .. } => {
                if let Some(e) = init {
                    on_expr(e);
                }
            }
            StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => {
                b.stmts.iter_mut().for_each(on_stmt)
            }
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                on_expr(cond);
                on_stmt(then);
                if let Some(o) = otherwise {
                    on_stmt(o);
                }
            }
            StmtKind::While { cond, body, .. } => {
                on_expr(cond);
                on_stmt(body);
            }
            StmtKind::DoWhile { body, cond, .. } => {
                on_stmt(body);
                on_expr(cond);
            }
            StmtKind::For {
                init,
                cond,
                update,
                body,
                ..
            } => {
                init.iter_mut().for_each(&mut *on_stmt);
                if let Some(c) = cond {
                    on_expr(c);
                }
                on_stmt(body);
                update.iter_mut().for_each(on_stmt);
            }
            StmtKind::ForEachArray { array, body, .. } => {
                on_expr(array);
                on_stmt(body);
            }
            StmtKind::Labeled { body, .. } => on_stmt(body),
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    on_expr(e);
                }
            }
            StmtKind::Try(t) => {
                for r in &mut t.resources {
                    on_expr(&mut r.init);
                }
                t.body.stmts.iter_mut().for_each(&mut *on_stmt);
                for c in &mut t.catches {
                    c.body.stmts.iter_mut().for_each(&mut *on_stmt);
                }
                if let Some(f) = &mut t.finalizer {
                    f.stmts.iter_mut().for_each(on_stmt);
                }
            }
            StmtKind::Switch(sw) => {
                on_expr(&mut sw.selector);
                for c in &mut sw.cases {
                    c.label_exprs.iter_mut().for_each(&mut *on_expr);
                    if let Some(g) = &mut c.guard {
                        on_expr(g);
                    }
                    c.stmts.iter_mut().for_each(&mut *on_stmt);
                }
            }
            StmtKind::Synchronized { lock, body, .. } => {
                on_expr(lock);
                body.stmts.iter_mut().for_each(on_stmt);
            }
            StmtKind::Assert { cond, detail, .. } => {
                on_expr(cond);
                if let Some(d) = detail {
                    on_expr(d);
                }
            }
            StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Empty => {}
        }
    }
}

pub enum PartMut<'s> {
    Expr(&'s mut Expr),
    Stmt(&'s mut Stmt),
}

pub enum Part<'s> {
    Expr(&'s Expr),
    Stmt(&'s Stmt),
}

impl Stmt {
    pub fn visit_parts<'s>(&'s self, visit: &mut dyn FnMut(Part<'s>)) {
        let visit = std::cell::RefCell::new(visit);
        self.for_each_part(&mut |e| (visit.borrow_mut())(Part::Expr(e)), &mut |s| {
            (visit.borrow_mut())(Part::Stmt(s))
        });
    }

    pub fn any_part<'s>(&'s self, test: &mut dyn FnMut(Part<'s>) -> bool) -> bool {
        let mut found = false;
        self.visit_parts(&mut |part| found = found || test(part));
        found
    }

    pub fn parts(&self) -> Vec<Part<'_>> {
        let parts = std::cell::RefCell::new(Vec::new());
        self.for_each_part(&mut |e| parts.borrow_mut().push(Part::Expr(e)), &mut |s| {
            parts.borrow_mut().push(Part::Stmt(s))
        });
        parts.into_inner()
    }

    pub fn parts_mut(&mut self) -> Vec<PartMut<'_>> {
        let parts = std::cell::RefCell::new(Vec::new());
        self.for_each_part_mut(
            &mut |e| parts.borrow_mut().push(PartMut::Expr(e)),
            &mut |s| parts.borrow_mut().push(PartMut::Stmt(s)),
        );
        parts.into_inner()
    }
}

pub fn lambdas_in_expr<'e>(e: &'e Expr, out: &mut Vec<&'e Lambda>) {
    if let ExprKind::Lambda(l) = &e.kind {
        out.push(l);
        return;
    }
    e.for_each_child(&mut |c| lambdas_in_expr(c, out));
}

pub fn stmt_exprs<'s>(s: &'s Stmt, f: &mut dyn FnMut(&'s Expr)) {
    s.visit_parts(&mut |part| match part {
        Part::Expr(e) => f(e),
        Part::Stmt(st) => stmt_exprs(st, f),
    });
}

pub fn stmt_exprs_mut<'s>(s: &'s mut Stmt, f: &mut dyn FnMut(&'s mut Expr)) {
    for part in s.parts_mut() {
        match part {
            PartMut::Expr(e) => f(e),
            PartMut::Stmt(st) => stmt_exprs_mut(st, f),
        }
    }
}
