use merapi_diag::Diagnostic;
use merapi_model::{PrimitiveType, Type};
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use rustc_hash::FxHashMap;

use crate::ecj_messages as em;
use crate::enter::Sources;
use crate::ir::{ClassUnit, Expr, ExprKind, Initializer, Stmt};
use crate::unused::{Tainted, trimmed_range};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reach {
    Live,
    Dead,
    End,
}

impl Reach {
    fn merge(self, other: Reach) -> Reach {
        match (self, other) {
            (Reach::Live, _) | (_, Reach::Live) => Reach::Live,
            (Reach::Dead, _) | (_, Reach::Dead) => Reach::Dead,
            _ => Reach::End,
        }
    }

    fn dead(self) -> Reach {
        if self == Reach::End {
            Reach::End
        } else {
            Reach::Dead
        }
    }

    fn initial_level(self) -> u8 {
        if self == Reach::Live { 0 } else { 1 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CtxKind {
    Loop,
    Switch,
    Label,
    SwitchExpr,
}

struct Ctx {
    kind: CtxKind,
    label: Option<String>,
    breaks: Reach,
    continues: Reach,
}

pub(crate) struct Dead<'a> {
    file: FileId,
    constants: &'a FxHashMap<TextSize, bool>,
    trivial_if: bool,
    ctx: Vec<Ctx>,
    out: Vec<Diagnostic>,
}

pub fn dead_code(
    sources: &Sources,
    units: &[ClassUnit],
    tainted: &Tainted,
    trivial_if: bool,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut by_file: FxHashMap<FileId, FxHashMap<TextSize, bool>> = FxHashMap::default();
    for unit in units {
        let map = by_file.entry(unit.file).or_default();
        for m in &unit.methods {
            if let Some(b) = &m.body {
                for s in &b.stmts {
                    constants_in_stmt(s, map);
                }
            }
        }
        for init in &unit.initializers {
            match init {
                Initializer::Field { value, .. } => constants_in_expr(value, map),
                Initializer::Block { body, .. } => {
                    for s in &body.stmts {
                        constants_in_stmt(s, map);
                    }
                }
            }
        }
    }
    for unit in units {
        let Some(index) = sources.class_index(unit.class) else {
            continue;
        };
        let Some(node) = sources.class_node(index) else {
            continue;
        };
        let empty = FxHashMap::default();
        let mut d = Dead {
            file: unit.file,
            constants: by_file.get(&unit.file).unwrap_or(&empty),
            trivial_if,
            ctx: Vec::new(),
            out: Vec::new(),
        };
        d.members(&node, &node, tainted);
        out.extend(d.out);
    }
    out
}

fn constants_in_stmt(s: &Stmt, map: &mut FxHashMap<TextSize, bool>) {
    let mut exprs = Vec::new();
    let mut stmts = Vec::new();
    s.for_each_part(&mut |e| exprs.push(e), &mut |s| stmts.push(s));
    for e in exprs {
        constants_in_expr(e, map);
    }
    for s in stmts {
        constants_in_stmt(s, map);
    }
}

fn constants_in_expr(e: &Expr, map: &mut FxHashMap<TextSize, bool>) {
    if matches!(e.ty, Type::Primitive(PrimitiveType::Boolean))
        && let Some(v) = e.constant.as_ref().and_then(|c| c.as_bool())
    {
        map.entry(e.pos).or_insert(v);
    }
    match &e.kind {
        ExprKind::Lambda(l) => {
            for s in &l.body.stmts {
                constants_in_stmt(s, map);
            }
        }
        _ => e.for_each_child(&mut |c| constants_in_expr(c, map)),
    }
}

fn strip(e: ast::Expr) -> ast::Expr {
    let mut e = e;
    while let ast::Expr::ParenExpr(p) = &e {
        match p.expr() {
            Some(inner) => e = inner,
            None => break,
        }
    }
    e
}

fn is_known_pattern(e: &ast::Expr) -> bool {
    let mut e = strip(e.clone());
    if let ast::Expr::PrefixExpr(p) = &e
        && let Some(inner) = p.operand()
    {
        e = strip(inner);
    }
    matches!(e, ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_))
}

fn label_text(t: Option<merapi_syntax::SyntaxToken>) -> Option<String> {
    t.map(|t| ast::token_name(&t).to_string())
}

impl Dead<'_> {
    fn report(&mut self, range: TextRange) {
        self.out
            .push(Diagnostic::warning(em::DEAD_CODE).at(Span::new(self.file, range)));
    }

    fn constant(&self, e: &ast::Expr) -> Option<bool> {
        let e = strip(e.clone());
        if let ast::Expr::Literal(l) = &e {
            return match l.kind() {
                Some(TRUE_KW) => Some(true),
                Some(FALSE_KW) => Some(false),
                _ => None,
            };
        }
        self.constants.get(&crate::attr::pref(e.syntax())).copied()
    }

    fn optimized(&self, e: &ast::Expr) -> Option<bool> {
        let e = strip(e.clone());
        match &e {
            ast::Expr::PrefixExpr(p) if p.op() == Some(BANG) => {
                p.operand().and_then(|o| self.optimized(&o)).map(|v| !v)
            }
            ast::Expr::BinaryExpr(b) if matches!(b.op(), Some(AMP2 | AMP | PIPE2 | PIPE)) => {
                let and = matches!(b.op(), Some(AMP2 | AMP));
                let l = b.lhs().and_then(|l| self.optimized(&l));
                let r = || b.rhs().and_then(|r| self.optimized(&r));
                match l {
                    Some(v) if v != and => Some(v),
                    Some(_) => r(),
                    None => r().filter(|v| *v != and),
                }
            }
            ast::Expr::ConditionalExpr(c) => {
                let t = c.then_expr().and_then(|t| self.optimized(&t));
                let f = c.else_expr().and_then(|f| self.optimized(&f));
                if t.is_some() && t == f {
                    return t;
                }
                match c.condition().and_then(|c| self.optimized(&c)) {
                    Some(true) => t,
                    Some(false) => f,
                    None => None,
                }
            }
            ast::Expr::CastExpr(c) => {
                let boolean = c.ty().is_some_and(|t| {
                    matches!(
                        trimmed(t.syntax()).as_str(),
                        "boolean" | "Boolean" | "java.lang.Boolean"
                    )
                });
                if boolean {
                    c.expr().and_then(|e| self.optimized(&e))
                } else {
                    None
                }
            }
            _ => self.constant(&e),
        }
    }

    fn members(&mut self, root: &SyntaxNode, node: &SyntaxNode, tainted: &Tainted) {
        for child in node.children() {
            if child != *root && crate::enter::is_class_level(&child) {
                continue;
            }
            match child.kind() {
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL | INITIALIZER => {
                    if tainted.covers(self.file, &child) {
                        continue;
                    }
                    if let Some(body) = child.children().find_map(ast::Block::cast) {
                        self.ctx.clear();
                        self.block(&body, Reach::Live);
                    }
                }
                FIELD_DECL => {
                    if tainted.covers(self.file, &child) {
                        continue;
                    }
                    if let Some(f) = ast::FieldDecl::cast(child.clone()) {
                        for d in f.declarators() {
                            if let Some(init) = d.initializer() {
                                self.ctx.clear();
                                self.expr(init.syntax(), Reach::Live);
                            }
                        }
                    }
                }
                ENUM_CONSTANT => {
                    if !tainted.covers(self.file, &child) {
                        for n in child.children().filter(|n| n.kind() == ARG_LIST) {
                            self.ctx.clear();
                            self.expr(&n, Reach::Live);
                        }
                    }
                }
                _ => self.members(root, &child, tainted),
            }
        }
    }

    pub(crate) fn stmt_range(s: &SyntaxNode) -> TextRange {
        match s.kind() {
            EXPR_STMT => s
                .children()
                .next()
                .map(|e| trimmed_range(&e))
                .unwrap_or_else(|| trimmed_range(s)),
            k if crate::enter::class_decl_kind(k) => ast::TypeDecl::cast(s.clone())
                .and_then(|d| crate::enter::decl_name(&d))
                .map(|t| t.text_range())
                .unwrap_or_else(|| trimmed_range(s)),
            _ => trimmed_range(s),
        }
    }

    fn complain(&mut self, s: &SyntaxNode, reach: Reach, level: u8) -> u8 {
        match reach {
            Reach::Live => level,
            Reach::End => 2,
            Reach::Dead => {
                if level < 1 {
                    self.report(Self::stmt_range(s));
                }
                1
            }
        }
    }

    fn stmts(&mut self, stmts: impl Iterator<Item = ast::Stmt>, mut reach: Reach) -> Reach {
        let mut level = reach.initial_level();
        for s in stmts {
            level = self.complain(s.syntax(), reach, level);
            if level < 2 {
                reach = self.stmt(&s, reach);
            }
        }
        reach
    }

    fn block(&mut self, b: &ast::Block, reach: Reach) -> Reach {
        self.stmts(b.statements(), reach)
    }

    fn opt_expr(&mut self, e: Option<ast::Expr>, reach: Reach) {
        if let Some(e) = e {
            self.expr(e.syntax(), reach);
        }
    }

    fn is_empty_action(s: &Option<ast::Stmt>) -> bool {
        s.is_none()
    }

    fn find_ctx(&self, label: Option<&str>, continuing: bool) -> Option<usize> {
        match label {
            Some(l) => {
                let at = self
                    .ctx
                    .iter()
                    .rposition(|c| c.kind == CtxKind::Label && c.label.as_deref() == Some(l))?;
                if continuing {
                    (at + 1..self.ctx.len()).find(|&i| self.ctx[i].kind == CtxKind::Loop)
                } else {
                    Some(at)
                }
            }
            None => self.ctx.iter().rposition(|c| {
                c.kind == CtxKind::Loop || (!continuing && matches!(c.kind, CtxKind::Switch))
            }),
        }
    }

    fn merged_optimized(t: Reach, opt_true: bool, f: Reach, opt_false: bool, allow: bool) -> Reach {
        if opt_true {
            if t == Reach::End && allow {
                f.dead()
            } else {
                t
            }
        } else if opt_false {
            if f == Reach::End && allow {
                t.dead()
            } else {
                f
            }
        } else {
            t.merge(f)
        }
    }

    fn loop_body(&mut self, body: &ast::Stmt, reach: Reach) -> (Reach, Ctx) {
        self.ctx.push(Ctx {
            kind: CtxKind::Loop,
            label: None,
            breaks: Reach::End,
            continues: Reach::End,
        });
        let out = self.stmt(body, reach);
        let ctx = self.ctx.pop().expect("loop context");
        (out, ctx)
    }

    fn stmt(&mut self, s: &ast::Stmt, reach: Reach) -> Reach {
        match s {
            ast::Stmt::Block(b) => self.block(b, reach),
            ast::Stmt::LocalVarDecl(d) => {
                for decl in d.declarators() {
                    self.opt_expr(decl.initializer(), reach);
                }
                reach
            }
            ast::Stmt::ExprStmt(e) => {
                self.opt_expr(e.expr(), reach);
                reach
            }
            ast::Stmt::IfStmt(i) => self.if_stmt(i, reach),
            ast::Stmt::WhileStmt(w) => {
                let cond = w.condition();
                let constant = cond.as_ref().and_then(|c| self.constant(c));
                let opt = cond.as_ref().and_then(|c| self.optimized(c));
                self.opt_expr(cond, reach);
                let body = w.body();
                if Self::is_empty_action(&body) {
                    if constant == Some(true) {
                        return Reach::End;
                    }
                    return if opt == Some(true) {
                        reach.dead()
                    } else {
                        reach
                    };
                }
                let body = body.expect("loop body");
                let action = match (constant, opt) {
                    (Some(false), _) => Reach::End,
                    (_, Some(false)) => reach.dead(),
                    _ => reach,
                };
                let level = self.complain(body.syntax(), action, reach.initial_level());
                let breaks = if level < 2 {
                    self.loop_body(&body, action).1.breaks
                } else {
                    Reach::End
                };
                let t = if breaks != Reach::Live { breaks } else { reach };
                Self::merged_optimized(
                    t,
                    opt == Some(true),
                    reach,
                    opt == Some(false),
                    constant != Some(true),
                )
            }
            ast::Stmt::DoStmt(d) => {
                let cond = d.condition();
                let constant = cond.as_ref().and_then(|c| self.constant(c));
                let opt = cond.as_ref().and_then(|c| self.optimized(c));
                let body = d.body();
                let (out, ctx) = match &body {
                    Some(b) if !Self::is_empty_action(&body) && !is_empty_block(b) => {
                        self.loop_body(b, reach)
                    }
                    _ => (
                        reach,
                        Ctx {
                            kind: CtxKind::Loop,
                            label: None,
                            breaks: Reach::End,
                            continues: Reach::End,
                        },
                    ),
                };
                let action = if out == Reach::End { Reach::End } else { reach };
                let cond_reach = action.merge(ctx.continues);
                self.opt_expr(cond, cond_reach);
                let f = if cond_reach == Reach::Live {
                    reach
                } else {
                    cond_reach
                };
                let t = if ctx.breaks != Reach::Live {
                    ctx.breaks
                } else {
                    reach
                };
                Self::merged_optimized(t, opt == Some(true), f, false, constant != Some(true))
            }
            ast::Stmt::ForStmt(f) => self.for_stmt(f, reach),
            ast::Stmt::ForeachStmt(f) => {
                self.opt_expr(f.iterable(), reach);
                let breaks = match f.body() {
                    Some(b) => self.loop_body(&b, reach).1.breaks,
                    None => Reach::End,
                };
                let t = if breaks != Reach::Live { breaks } else { reach };
                t.merge(reach)
            }
            ast::Stmt::LabeledStmt(l) => {
                self.ctx.push(Ctx {
                    kind: CtxKind::Label,
                    label: label_text(l.label()),
                    breaks: Reach::End,
                    continues: Reach::End,
                });
                let out = match l.body() {
                    Some(b) => self.stmt(&b, reach),
                    None => reach,
                };
                let ctx = self.ctx.pop().expect("label context");
                out.merge(ctx.breaks)
            }
            ast::Stmt::SwitchStmt(sw) => {
                self.opt_expr(sw.selector(), reach);
                match sw.block() {
                    Some(b) => self.switch_block(&b, reach, CtxKind::Switch),
                    None => reach,
                }
            }
            ast::Stmt::TryStmt(t) => self.try_stmt(t, reach),
            ast::Stmt::SynchronizedStmt(s) => {
                self.opt_expr(s.lock(), reach);
                match s.body() {
                    Some(b) => self.block(&b, reach),
                    None => reach,
                }
            }
            ast::Stmt::ReturnStmt(r) => {
                if let Some(e) = r.syntax().children().find_map(ast::Expr::cast) {
                    self.expr(e.syntax(), reach);
                }
                Reach::End
            }
            ast::Stmt::ThrowStmt(t) => {
                if let Some(e) = t.syntax().children().find_map(ast::Expr::cast) {
                    self.expr(e.syntax(), reach);
                }
                Reach::End
            }
            ast::Stmt::BreakStmt(b) => {
                let label = label_text(b.label());
                if let Some(i) = self.find_ctx(label.as_deref(), false) {
                    self.ctx[i].breaks = self.ctx[i].breaks.merge(reach);
                }
                Reach::End
            }
            ast::Stmt::ContinueStmt(c) => {
                let label = label_text(c.label());
                if let Some(i) = self.find_ctx(label.as_deref(), true) {
                    self.ctx[i].continues = self.ctx[i].continues.merge(reach);
                }
                Reach::End
            }
            ast::Stmt::YieldStmt(y) => {
                self.opt_expr(y.expr(), reach);
                if let Some(i) = self.ctx.iter().rposition(|c| c.kind == CtxKind::SwitchExpr) {
                    self.ctx[i].breaks = self.ctx[i].breaks.merge(reach);
                }
                Reach::End
            }
            ast::Stmt::AssertStmt(a) => {
                let cond = a.condition();
                let opt = cond.as_ref().and_then(|c| self.optimized(c));
                self.opt_expr(cond, reach);
                if let Some(detail) = a.detail() {
                    let detail_reach = if opt == Some(true) {
                        reach.dead()
                    } else {
                        reach
                    };
                    self.expr(detail.syntax(), detail_reach);
                    if opt == Some(true) {
                        self.report(trimmed_range(detail.syntax()));
                    }
                }
                reach
            }
            _ => reach,
        }
    }

    fn if_stmt(&mut self, i: &ast::IfStmt, reach: Reach) -> Reach {
        let cond = i.condition();
        let opt = cond.as_ref().and_then(|c| self.optimized(c));
        let report = self.trivial_if || !cond.as_ref().is_some_and(is_known_pattern);
        self.opt_expr(cond, reach);
        let initial = reach.initial_level();
        let then_reach = if opt == Some(false) {
            reach.dead()
        } else {
            reach
        };
        let else_reach = if opt == Some(true) {
            reach.dead()
        } else {
            reach
        };
        let then = i.then_branch();
        let otherwise = i.else_branch();
        let mut then_out = then_reach;
        if let Some(t) = &then {
            if then_reach != Reach::Live && report {
                self.complain(t.syntax(), then_reach, initial);
            }
            then_out = self.stmt(t, then_reach);
        }
        let mut else_out = else_reach;
        if let Some(e) = &otherwise {
            if else_reach != Reach::Live && report {
                self.complain(e.syntax(), else_reach, initial);
            }
            else_out = self.stmt(e, else_reach);
        }
        if opt == Some(true) {
            if then_out == Reach::End {
                if !report {
                    if otherwise.is_none() || else_out != Reach::End {
                        reach
                    } else {
                        else_out
                    }
                } else {
                    else_out.dead()
                }
            } else {
                then_out
            }
        } else if opt == Some(false) {
            if else_out == Reach::End {
                if !report {
                    if then_out != Reach::End {
                        reach
                    } else {
                        then_out
                    }
                } else {
                    then_out.dead()
                }
            } else {
                else_out
            }
        } else {
            then_out.merge(else_out)
        }
    }

    fn for_stmt(&mut self, f: &ast::ForStmt, reach: Reach) -> Reach {
        if let Some(init) = f.init() {
            if let Some(d) = init.local_var_decl() {
                for decl in d.declarators() {
                    self.opt_expr(decl.initializer(), reach);
                }
            }
            for e in init.expressions() {
                self.opt_expr(e.expr(), reach);
            }
        }
        let cond = f.condition();
        let (constant, opt) = match &cond {
            None => (Some(true), Some(true)),
            Some(c) => (self.constant(c), self.optimized(c)),
        };
        if constant != Some(true) {
            self.opt_expr(cond, reach);
        }
        let body = f.body();
        let initial = reach.initial_level();
        let (action_out, continue_dead, breaks) = if Self::is_empty_action(&body) {
            if constant == Some(true) {
                return Reach::End;
            }
            (reach, constant == Some(false), Reach::End)
        } else {
            let body = body.expect("loop body");
            let action = match (constant, opt) {
                (Some(false), _) => Reach::End,
                (_, Some(false)) => reach.dead(),
                _ => reach,
            };
            let level = self.complain(body.syntax(), action, initial);
            let (out, ctx) = if level < 2 {
                self.loop_body(&body, action)
            } else {
                (
                    Reach::End,
                    Ctx {
                        kind: CtxKind::Loop,
                        label: None,
                        breaks: Reach::End,
                        continues: Reach::End,
                    },
                )
            };
            let continue_dead = out != Reach::Live && ctx.continues != Reach::Live;
            (out.merge(ctx.continues), continue_dead, ctx.breaks)
        };
        if let Some(update) = f.update() {
            let updates: Vec<ast::ExprStmt> = update.expressions().collect();
            if continue_dead {
                if initial == 0
                    && let Some(first) = updates.first()
                {
                    self.report(Self::stmt_range(first.syntax()));
                }
            } else {
                for u in updates {
                    self.opt_expr(u.expr(), action_out);
                }
            }
        }
        let t = if breaks != Reach::Live { breaks } else { reach };
        Self::merged_optimized(
            t,
            opt == Some(true),
            reach,
            opt == Some(false),
            constant != Some(true),
        )
    }

    fn try_stmt(&mut self, t: &ast::TryStmt, reach: Reach) -> Reach {
        let mut has_resources = false;
        if let Some(spec) = t.resources() {
            for r in spec.resources() {
                has_resources = true;
                for e in r.syntax().descendants().filter_map(ast::Expr::cast) {
                    if e.syntax()
                        .parent()
                        .is_some_and(|p| p.kind() == VARIABLE_DECLARATOR || p.kind() == RESOURCE)
                    {
                        self.expr(e.syntax(), reach);
                    }
                }
            }
        }
        let body = t.body();
        let empty = body
            .as_ref()
            .is_none_or(|b| b.statements().next().is_none());
        let mut out = match &body {
            Some(b) => self.block(b, reach),
            None => reach,
        };
        let catch_reach = if empty && !has_resources {
            reach.dead()
        } else {
            reach
        };
        for c in t.catches() {
            let catch_out = match c.body() {
                Some(b) => self.block(&b, catch_reach),
                None => catch_reach,
            };
            out = out.merge(catch_out);
        }
        if let Some(f) = t.finally().and_then(|f| f.body())
            && self.block(&f, reach) == Reach::End
        {
            return Reach::End;
        }
        out
    }

    fn switch_block(&mut self, b: &ast::SwitchBlock, reach: Reach, kind: CtxKind) -> Reach {
        self.ctx.push(Ctx {
            kind,
            label: None,
            breaks: Reach::End,
            continues: Reach::End,
        });
        let initial = reach.initial_level();
        let mut case_reach = Reach::End;
        let mut has_default = false;
        let mut patterns = false;
        for case in b.cases() {
            let label = match &case {
                ast::SwitchCase::SwitchGroup(g) => g.label(),
                ast::SwitchCase::SwitchRule(r) => r.label(),
            };
            if let Some(l) = &label {
                if l.is_default() || l.syntax().descendants().any(|n| n.kind() == DEFAULT_LABEL) {
                    has_default = true;
                }
                if l.syntax().descendants().any(|n| n.kind() == CASE_PATTERN) {
                    patterns = true;
                }
                if let Some(g) = l.guard() {
                    for e in g.syntax().children().filter_map(ast::Expr::cast) {
                        self.expr(e.syntax(), reach);
                    }
                }
            }
            case_reach = case_reach.merge(reach);
            match case {
                ast::SwitchCase::SwitchGroup(g) => {
                    let mut level = initial;
                    for s in g.statements() {
                        level = self.complain(s.syntax(), case_reach, level);
                        if level < 2 {
                            case_reach = self.stmt(&s, case_reach);
                        }
                    }
                }
                ast::SwitchCase::SwitchRule(r) => {
                    let out = match r.body() {
                        Some(body) => {
                            let level = self.complain(body.syntax(), case_reach, initial);
                            if level < 2 {
                                self.stmt(&body, case_reach)
                            } else {
                                Reach::End
                            }
                        }
                        None => {
                            for e in r.syntax().children().filter_map(ast::Expr::cast) {
                                self.expr(e.syntax(), case_reach);
                            }
                            case_reach
                        }
                    };
                    let last = self.ctx.len() - 1;
                    self.ctx[last].breaks = self.ctx[last].breaks.merge(out);
                    case_reach = Reach::End;
                }
            }
        }
        let ctx = self.ctx.pop().expect("switch context");
        if kind == CtxKind::SwitchExpr {
            return reach;
        }
        if !has_default && !patterns {
            return reach;
        }
        case_reach.merge(ctx.breaks)
    }

    fn expr(&mut self, node: &SyntaxNode, reach: Reach) {
        match node.kind() {
            BINARY_EXPR => {
                let Some(b) = ast::BinaryExpr::cast(node.clone()) else {
                    return;
                };
                let op = b.op();
                if !matches!(op, Some(AMP2 | PIPE2)) {
                    self.children(node, reach);
                    return;
                }
                let and = op == Some(AMP2);
                let lhs = b.lhs();
                let l = lhs.as_ref().and_then(|l| self.optimized(l));
                self.opt_expr(lhs, reach);
                let Some(rhs) = b.rhs() else {
                    return;
                };
                if l == Some(!and) {
                    if reach == Reach::Live {
                        self.report(trimmed_range(rhs.syntax()));
                    }
                    self.expr(rhs.syntax(), reach.dead());
                } else {
                    self.expr(rhs.syntax(), reach);
                }
            }
            CONDITIONAL_EXPR => {
                let Some(c) = ast::ConditionalExpr::cast(node.clone()) else {
                    return;
                };
                let cond = c.condition();
                let opt = cond.as_ref().and_then(|e| self.optimized(e));
                let report = self.trivial_if || !cond.as_ref().is_some_and(is_known_pattern);
                self.opt_expr(cond, reach);
                for (value, dead) in [
                    (c.then_expr(), opt == Some(false)),
                    (c.else_expr(), opt == Some(true)),
                ] {
                    let Some(value) = value else {
                        continue;
                    };
                    let value_reach = if dead && reach == Reach::Live {
                        Reach::Dead
                    } else {
                        reach
                    };
                    if dead && report && value_reach == Reach::Dead && reach == Reach::Live {
                        self.report(trimmed_range(value.syntax()));
                    }
                    self.expr(value.syntax(), value_reach);
                }
            }
            LAMBDA_EXPR => {
                let Some(l) = ast::LambdaExpr::cast(node.clone()) else {
                    return;
                };
                let saved = std::mem::take(&mut self.ctx);
                if let Some(b) = l.body_block() {
                    self.block(&b, reach);
                } else if let Some(e) = l.body_expr() {
                    self.expr(e.syntax(), reach);
                }
                self.ctx = saved;
            }
            SWITCH_EXPR => {
                let Some(sw) = ast::SwitchExpr::cast(node.clone()) else {
                    return;
                };
                self.opt_expr(sw.selector(), reach);
                if let Some(b) = sw.block() {
                    self.switch_block(&b, reach, CtxKind::SwitchExpr);
                }
            }
            CLASS_BODY => {}
            _ => self.children(node, reach),
        }
    }

    fn children(&mut self, node: &SyntaxNode, reach: Reach) {
        for child in node.children() {
            self.expr(&child, reach);
        }
    }
}

fn is_empty_block(s: &ast::Stmt) -> bool {
    matches!(s, ast::Stmt::Block(b) if b.statements().next().is_none())
}

fn trimmed(node: &SyntaxNode) -> String {
    node.text()
        .to_string()
        .split_whitespace()
        .collect::<String>()
}
