use merapi_diag::{Diagnostic, MessageKey};
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use rustc_hash::FxHashMap;

use super::Options;
use super::context::*;
use super::facts::{AssertKind, Facts, Local, Raise};
use super::info::*;
use crate::ecj_messages as em;
use crate::unused::{Tainted, trimmed_range};

const NOT_COMPLAINED: u8 = 0;
const COMPLAINED_FAKE_REACHABLE: u8 = 1;
const COMPLAINED_UNREACHABLE: u8 = 2;

pub struct Walker<'a> {
    pub(super) file: FileId,
    pub(super) facts: &'a Facts,
    pub(super) opts: Options,
    pub(super) ctxs: Vec<Ctx>,
    pub(super) cur: usize,
    cond_status: FxHashMap<TextSize, u32>,
    pub(super) cond_branches: FxHashMap<TextSize, (u32, u32)>,
    slots: Vec<Ufi>,
    bool_updates: FxHashMap<TextSize, (Var, bool, bool)>,
    tainted: &'a Tainted,
    outer: Option<(Flow, usize)>,
    pub(super) offsets: std::cell::RefCell<(FxHashMap<u32, u32>, u32)>,
    pub(super) leak: super::leak::Leaks,
    concats: std::cell::RefCell<FxHashMap<TextSize, bool>>,
    in_else_if: bool,
    pub out: Vec<Diagnostic>,
    pub dead_compounds: Vec<TextSize>,
    pub dead_ranges: Vec<TextRange>,
    pub indirect: std::cell::RefCell<
        Vec<(
            merapi_model::ClassId,
            Option<merapi_model::ClassId>,
            TextSize,
        )>,
    >,
    pub(super) nulls: Option<&'a super::nulls::Nulls<'a>>,
    pub(super) ret_type: Option<super::nulls::NType>,
}

pub(super) fn strip(n: &SyntaxNode) -> SyntaxNode {
    let mut n = n.clone();
    while n.kind() == PAREN_EXPR {
        match n.children().find(|c| ast::Expr::can_cast(c.kind())) {
            Some(inner) => n = inner,
            None => break,
        }
    }
    n
}

pub(super) fn expr_child(n: &SyntaxNode) -> Option<SyntaxNode> {
    n.children().find(|c| ast::Expr::can_cast(c.kind()))
}

pub(super) fn cast_operand(n: &SyntaxNode) -> Option<SyntaxNode> {
    ast::CastExpr::cast(n.clone())
        .and_then(|c| c.expr())
        .map(|e| e.syntax().clone())
}

pub(super) fn switch_results(block: &SyntaxNode) -> Vec<SyntaxNode> {
    fn walk(n: &SyntaxNode, out: &mut Vec<SyntaxNode>) {
        for c in n.children() {
            match c.kind() {
                SWITCH_EXPR | LAMBDA_EXPR | CLASS_BODY => {}
                SWITCH_RULE => match ast::SwitchRule::cast(c.clone()).and_then(|r| r.body()) {
                    Some(ast::Stmt::ExprStmt(e)) => {
                        if let Some(x) = e.expr() {
                            out.push(x.syntax().clone());
                        }
                    }
                    Some(b) => walk(b.syntax(), out),
                    None => {}
                },
                YIELD_STMT => {
                    if let Some(x) = ast::YieldStmt::cast(c.clone()).and_then(|y| y.expr()) {
                        out.push(x.syntax().clone());
                    }
                }
                _ => walk(&c, out),
            }
        }
    }
    let mut out = Vec::new();
    walk(block, &mut out);
    out
}

fn is_known_pattern(e: &SyntaxNode) -> bool {
    let mut e = strip(e);
    if e.kind() == PREFIX_EXPR
        && let Some(inner) = expr_child(&e)
    {
        e = strip(&inner);
    }
    matches!(e.kind(), NAME_EXPR | FIELD_ACCESS)
}

fn label_text(t: Option<merapi_syntax::SyntaxToken>) -> Option<String> {
    t.map(|t| ast::token_name(&t).to_string())
}

pub(super) fn trimmed(node: &SyntaxNode) -> String {
    node.text()
        .to_string()
        .split_whitespace()
        .collect::<String>()
}

pub(super) fn has_declarations(b: &SyntaxNode) -> bool {
    b.children().any(|c| {
        matches!(
            ast::Stmt::cast(c),
            Some(
                ast::Stmt::LocalVarDecl(_)
                    | ast::Stmt::ClassDecl(_)
                    | ast::Stmt::InterfaceDecl(_)
                    | ast::Stmt::EnumDecl(_)
                    | ast::Stmt::RecordDecl(_)
            )
        )
    })
}

fn is_empty_block(s: &SyntaxNode) -> bool {
    s.kind() == BLOCK
        && ast::Block::cast(s.clone()).is_some_and(|b| b.statements().next().is_none())
}

impl<'a> Walker<'a> {
    pub fn new(file: FileId, facts: &'a Facts, opts: Options, tainted: &'a Tainted) -> Walker<'a> {
        Walker {
            file,
            facts,
            opts,
            ctxs: Vec::new(),
            cur: 0,
            cond_status: FxHashMap::default(),
            cond_branches: FxHashMap::default(),
            slots: Vec::new(),
            bool_updates: FxHashMap::default(),
            tainted,
            outer: None,
            offsets: Default::default(),
            leak: Default::default(),
            concats: Default::default(),
            in_else_if: false,
            out: Vec::new(),
            dead_compounds: Vec::new(),
            dead_ranges: Vec::new(),
            indirect: Default::default(),
            nulls: None,
            ret_type: None,
        }
    }

    pub(super) fn report(&mut self, key: MessageKey, args: &[&str], range: TextRange) {
        if key != em::COMPARING_IDENTICAL && self.tainted.in_collision(self.file, range) {
            return;
        }
        let mut d = Diagnostic::warning(key).at(Span::new(self.file, range));
        d.args = args.iter().map(|s| s.to_string()).collect();
        self.out.push(d);
    }

    fn note_dead(&mut self, node: &SyntaxNode, flow: &Flow) {
        if flow.tag() & UNREACHABLE_OR_DEAD == 0 {
            return;
        }
        let range = node.text_range();
        let known = self.dead_ranges.last();
        if !known.is_some_and(|known| known.contains_range(range)) {
            self.dead_ranges.push(range);
        }
    }

    fn fake_reachable(&mut self, range: TextRange) {
        if self.opts.dead_code {
            self.report(em::DEAD_CODE, &[], range);
        }
    }

    fn null_report(&mut self, key: MessageKey, s: &Subject) {
        if !self.opts.null {
            return;
        }
        let key = match (&s.unboxed, key) {
            (Some(_), k) if k == em::NULL_LOCAL => em::NULL_UNBOXING,
            (Some(_), k) if k == em::POTENTIAL_NULL_LOCAL => em::POTENTIAL_NULL_UNBOXING,
            (_, k) => k,
        };
        if let Some(n) = self.nulls {
            if key == em::POTENTIAL_NULL_LOCAL
                && let Some(ty) = &s.free_var
            {
                let name = n.nullable_name.clone();
                self.report(em::FREE_TYPE_VARIABLE_REFERENCE, &[ty, &name], s.range);
                return;
            }
            if key == em::POTENTIAL_NULL_LOCAL
                && s.specd & super::nulls::NULLABLE != 0
                && n.type_use
            {
                let name = n.nullable_name.clone();
                self.report(em::DEREFERENCING_NULLABLE, &[&name], s.range);
                return;
            }
            if s.specd & super::nulls::NONNULL != 0
                && (key == em::REDUNDANT_CHECK_ON_NON_NULL || key == em::NON_NULL_COMPARED_TO_NULL)
            {
                let key = if key == em::REDUNDANT_CHECK_ON_NON_NULL {
                    em::REDUNDANT_CHECK_ON_SPECD_NON_NULL_LOCAL
                } else {
                    em::SPECD_NON_NULL_LOCAL_COMPARISON
                };
                let name = n.nonnull_name.clone();
                self.report(key, &[&s.name, &name], s.range);
                return;
            }
        }
        let arg = if key == em::NULL_UNBOXING || key == em::POTENTIAL_NULL_UNBOXING {
            s.unboxed.clone().unwrap_or_default()
        } else {
            s.name.clone()
        };
        self.report(key, &[&arg], s.range);
    }

    fn push_ctx(&mut self, kind: Kind, upstream: &Flow) -> usize {
        let parent = self.cur;
        let tag = self.ctxs[parent].tag;
        let mut c = Ctx::new(kind, Some(parent), tag, upstream);
        c.conditional_level = self.ctxs[parent].conditional_level;
        c.fin = self.ctxs[parent].fin;
        self.ctxs.push(c);
        self.ctxs.len() - 1
    }

    fn enter(&mut self, ci: usize) -> usize {
        std::mem::replace(&mut self.cur, ci)
    }

    pub fn members(&mut self, root: &SyntaxNode, node: &SyntaxNode, tainted: &Tainted) {
        for child in node.children() {
            if child != *root && crate::enter::is_class_level(&child) && self.outer.is_none() {
                continue;
            }
            match child.kind() {
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL | INITIALIZER => {
                    if tainted.covers(self.file, &child) {
                        if self.nulls_active() {
                            for node in child.descendants().filter(|n| n.kind() == INSTANCEOF_EXPR)
                            {
                                self.instanceof_null_annotations(&node);
                            }
                        }
                        continue;
                    }
                    if let Some(body) = child.children().find_map(ast::Block::cast) {
                        if self.nulls_active() {
                            self.ret_type = if child.kind() == METHOD_DECL {
                                child
                                    .children_with_tokens()
                                    .filter_map(|t| t.into_token())
                                    .find(|t| t.kind() == IDENT)
                                    .and_then(|t| {
                                        self.facts
                                            .nulls
                                            .as_ref()
                                            .and_then(|n| n.returns.get(&t.text_range().start()))
                                            .cloned()
                                    })
                            } else {
                                None
                            };
                        }
                        let mut flow = self.member_root();
                        let stmts: Vec<SyntaxNode> =
                            body.statements().map(|s| s.syntax().clone()).collect();
                        let initializer = child.kind() == INITIALIZER;
                        let prev =
                            self.rl_push_scope(true, false, (!initializer).then(|| stmts.clone()));
                        for p in child.descendants().filter(|n| n.kind() == PARAMETER) {
                            if p.ancestors().any(|a| a.kind() == BLOCK) {
                                continue;
                            }
                            self.declare_parameter(&p, &mut flow);
                        }
                        self.rl_pre_create_fields(&child, &mut flow);
                        let out = self.statements(stmts.into_iter(), flow);
                        if self.rl_on() && (!initializer || has_declarations(body.syntax())) {
                            self.rl_end_of_block(&out);
                        }
                        self.rl_pop_scope(prev);
                    }
                }
                FIELD_DECL => {
                    if tainted.covers(self.file, &child) {
                        continue;
                    }
                    self.ret_type = None;
                    if let Some(f) = ast::FieldDecl::cast(child.clone()) {
                        for d in f.declarators() {
                            if let Some(init) = d.initializer() {
                                let flow = self.member_root();
                                let scope = self.rl_push_scope(true, false, None);
                                let flow =
                                    Flow::U(self.expr(init.syntax(), flow).unconditional_inits());
                                self.rl_pop_scope(scope);
                                self.check_npe_by_unboxing(init.syntax(), &flow);
                                if self.nulls_active()
                                    && let Some(name) = d.name()
                                    && let Some(fd) =
                                        self.facts.nulls.as_ref().and_then(|n| {
                                            n.field_decls.get(&name.text_range().start())
                                        })
                                {
                                    let status = self.null_status(init.syntax(), &flow);
                                    let ty = fd.ty.clone();
                                    let tag = fd.decl_tag;
                                    self.check_assignment(
                                        &ty,
                                        tag,
                                        false,
                                        init.syntax(),
                                        status,
                                        &flow,
                                    );
                                }
                            }
                        }
                    }
                }
                ENUM_CONSTANT => {
                    self.ret_type = None;
                    if !tainted.covers(self.file, &child) {
                        for n in child.children().filter(|n| n.kind() == ARG_LIST) {
                            let flow = self.member_root();
                            let scope = self.rl_push_scope(true, false, None);
                            self.children(&n, flow);
                            self.rl_pop_scope(scope);
                        }
                        let mut bodies = child.children().filter(|n| n.kind() == CLASS_BODY);
                        if let Some(body) = bodies.next().filter(|_| self.outer.is_some()) {
                            let flow = self.member_root();
                            self.local_type(&body, &flow);
                        }
                    }
                }
                _ => self.members(root, &child, tainted),
            }
        }
    }

    fn member_root(&mut self) -> Flow {
        let Some((flow, base)) = self.outer.clone() else {
            return self.start_root();
        };
        self.cur = base;
        let ci = self.push_ctx(Kind::Root, &flow);
        let inherited = self.ctxs[base].tag & (DEFER_NULL_DIAGNOSTIC | PREEMPT_NULL_DIAGNOSTIC);
        self.ctxs[ci].tag = if inherited != 0 {
            DEFER_NULL_DIAGNOSTIC
        } else {
            0
        };
        self.cur = ci;
        Flow::U(flow.unconditional_copy())
    }

    fn local_type(&mut self, body: &SyntaxNode, flow: &Flow) {
        let saved_outer = self.outer.replace((flow.clone(), self.cur));
        let saved_cur = self.cur;
        let saved_ret = self.ret_type.take();
        let tainted = self.tainted;
        self.members(body, body, tainted);
        self.cur = saved_cur;
        self.outer = saved_outer;
        self.ret_type = saved_ret;
    }

    fn placed(&self, l: &Local) -> Local {
        let mut o = self.offsets.borrow_mut();
        let (map, next) = &mut *o;
        let base = match map.get(&l.frame) {
            Some(b) => *b,
            None => {
                let b = *next;
                *next += self.facts.frame_sizes.get(&l.frame).copied().unwrap_or(0);
                map.insert(l.frame, b);
                b
            }
        };
        let mut l = l.clone();
        l.var.slot += base;
        l
    }

    fn start_root(&mut self) -> Flow {
        *self.offsets.borrow_mut() = Default::default();
        self.rl_clear();
        self.ctxs.clear();
        self.slots.clear();
        self.cond_status.clear();
        self.cond_branches.clear();
        let flow = Flow::U(Ufi::initial());
        self.ctxs.push(Ctx::new(Kind::Root, None, 0, &flow));
        self.cur = 0;
        flow
    }

    fn decl_local(&self, name: Option<merapi_syntax::SyntaxToken>) -> Option<Local> {
        let t = name?;
        self.facts
            .decls
            .get(&t.text_range().start())
            .map(|l| self.placed(l))
    }

    fn declare_parameter(&mut self, p: &SyntaxNode, flow: &mut Flow) {
        let name = ast::Parameter::cast(p.clone()).and_then(|p| p.name());
        if let Some(l) = self.decl_local(name) {
            self.rl_declare(&l);
            if self.nulls_active() {
                self.seed_parameter(&l, flow);
            }
            if !flow.unconditional_inits().has_null_info_for(l.var) {
                flow.mark_null_status(l.var, UNKNOWN);
            }
            flow.mark_as_definitely_assigned(l.var);
            self.rl_declare_owning_param(&l, flow);
        }
    }

    pub(super) fn local_of(&self, e: &SyntaxNode) -> Option<Local> {
        let e = strip(e);
        match e.kind() {
            NAME_EXPR => self
                .facts
                .locals
                .get(&crate::attr::pref(&e))
                .map(|l| self.placed(l)),
            CAST_EXPR => cast_operand(&e).and_then(|i| self.local_of(&i)),
            ASSIGN_EXPR => ast::AssignExpr::cast(e)
                .and_then(|a| a.lhs())
                .and_then(|l| self.local_of(l.syntax())),
            _ => None,
        }
    }

    pub(super) fn subject(&self, e: &SyntaxNode, local: Option<&Local>) -> Subject {
        let s = strip(e);
        Subject {
            var: local.map(|l| l.var),
            name: local.map(|l| l.name.clone()).unwrap_or_default(),
            range: trimmed_range(e),
            unboxed: self.facts.unboxed.get(&self.unbox_key(&s)).cloned(),
            fixed_status: UNKNOWN,
            specd: local.map_or(0, |l| self.specd_tag(l)),
            free_var: local.and_then(|l| self.free_var_name(l)),
        }
    }

    fn unbox_key(&self, e: &SyntaxNode) -> TextSize {
        let s = strip(e);
        let pos = crate::attr::pref(&s);
        if s.kind() == CAST_EXPR
            && !self.facts.unboxed.contains_key(&pos)
            && let Some(c) = ast::CastExpr::cast(s.clone())
            && c.ty().is_some_and(|t| t.syntax().kind() != PRIMITIVE_TYPE)
            && let Some(i) = c.expr()
        {
            return self.unbox_key(i.syntax());
        }
        pos
    }

    pub(super) fn file_id(&self) -> FileId {
        self.file
    }

    pub(super) fn push_diagnostic(&mut self, d: Diagnostic) {
        if let Some(p) = &d.primary
            && self.tainted.in_collision(self.file, p.span.range)
        {
            return;
        }
        self.out.push(d);
    }

    pub(super) fn null_status_of(&self, e: &SyntaxNode, flow: &Flow) -> u32 {
        self.null_status(e, flow)
    }

    fn null_status(&self, e: &SyntaxNode, flow: &Flow) -> u32 {
        let e = strip(e);
        let pos = crate::attr::pref(&e);
        if self.facts.boxed.contains(&pos) {
            return NON_NULL;
        }
        match e.kind() {
            LITERAL => {
                if ast::Literal::cast(e.clone()).and_then(|l| l.kind()) == Some(NULL_KW) {
                    NULL
                } else {
                    NON_NULL
                }
            }
            NAME_EXPR => match self.facts.locals.get(&pos).map(|l| self.placed(l)) {
                Some(l) => flow.null_status(l.var),
                None => {
                    if self.facts.constants.contains(&pos) {
                        NON_NULL
                    } else {
                        self.annotated_status(&e).unwrap_or(UNKNOWN)
                    }
                }
            },
            FIELD_ACCESS => {
                if self.facts.constants.contains(&pos) {
                    NON_NULL
                } else {
                    self.annotated_status(&e).unwrap_or(UNKNOWN)
                }
            }
            METHOD_CALL | ARRAY_ACCESS => self.annotated_status(&e).unwrap_or(UNKNOWN),
            SUPER_EXPR => UNKNOWN,
            CAST_EXPR => cast_operand(&e).map_or(UNKNOWN, |i| self.null_status(&i, flow)),
            ASSIGN_EXPR => {
                let a = ast::AssignExpr::cast(e.clone());
                if a.as_ref().and_then(|a| a.op()) == Some(EQ) {
                    a.and_then(|a| a.rhs())
                        .map_or(UNKNOWN, |r| self.null_status(r.syntax(), flow))
                } else {
                    NON_NULL
                }
            }
            CONDITIONAL_EXPR | SWITCH_EXPR => self
                .cond_status
                .get(&e.text_range().start())
                .copied()
                .unwrap_or(UNKNOWN),
            _ => NON_NULL,
        }
    }

    fn check_unused_allocation(&mut self, node: &SyntaxNode) {
        let ex = strip(node);
        if self.opts.unused_allocation && ex.kind() == NEW_EXPR {
            self.out.push(
                Diagnostic::warning(crate::messages::UNUSED_OBJECT_ALLOCATION)
                    .at(Span::new(self.file, trimmed_range(&ex))),
            );
        }
    }

    fn complain(&mut self, s: &SyntaxNode, flow: &Flow, level: u8) -> u8 {
        if flow.reach_mode() & UNREACHABLE != 0 {
            if flow.is_dead_end() {
                return COMPLAINED_UNREACHABLE;
            }
            if level < COMPLAINED_FAKE_REACHABLE {
                self.fake_reachable(crate::unused::stmt_range(s));
            }
            return COMPLAINED_FAKE_REACHABLE;
        }
        level
    }

    fn initial_level(flow: &Flow) -> u8 {
        if flow.reach_mode() & UNREACHABLE != 0 {
            COMPLAINED_FAKE_REACHABLE
        } else {
            NOT_COMPLAINED
        }
    }

    fn statements(&mut self, stmts: impl Iterator<Item = SyntaxNode>, mut flow: Flow) -> Flow {
        let mut level = Self::initial_level(&flow);
        for s in stmts {
            let before = level;
            level = self.complain(&s, &flow, level);
            if level > before && self.rl_on() {
                self.rl_end_of_block(&flow);
            }
            if level < COMPLAINED_UNREACHABLE {
                flow = self.stmt(&s, flow);
            }
            self.merge_finally_null_info(self.cur, &flow);
            if self.syn_fields() {
                self.expire_checked_fields(self.cur);
            }
            if self.rl_on() {
                self.rl_clean_up_unassigned(&s, &flow);
            }
        }
        flow
    }

    fn stmt(&mut self, s: &SyntaxNode, flow: Flow) -> Flow {
        self.note_dead(s, &flow);
        let Some(st) = ast::Stmt::cast(s.clone()) else {
            return flow;
        };
        match st {
            ast::Stmt::Block(b) => self.block(&b, flow),
            ast::Stmt::LocalVarDecl(d) => {
                let mut flow = flow;
                for decl in d.declarators() {
                    flow = self.local_declaration(decl.name(), decl.initializer(), flow);
                }
                flow
            }
            ast::Stmt::ExprStmt(e) => match e.expr() {
                Some(e) => {
                    self.check_unused_allocation(e.syntax());
                    Flow::U(self.expr(e.syntax(), flow).unconditional_inits())
                }
                None => flow,
            },
            ast::Stmt::IfStmt(i) => self.if_stmt(&i, flow),
            ast::Stmt::WhileStmt(w) => self.while_stmt(&w, flow),
            ast::Stmt::DoStmt(d) => self.do_stmt(&d, flow),
            ast::Stmt::ForStmt(f) => self.for_stmt(&f, flow),
            ast::Stmt::ForeachStmt(f) => self.foreach_stmt(&f, flow),
            ast::Stmt::LabeledStmt(l) => {
                if self.opts.unused_label
                    && let Some(tok) = l.label()
                    && !label_referenced(l.syntax(), &ast::token_name(&tok))
                {
                    self.out.push(
                        Diagnostic::warning(crate::messages::UNUSED_LABEL)
                            .arg(ast::token_name(&tok))
                            .at(Span::new(self.file, tok.text_range())),
                    );
                }
                let ci = self.push_ctx(Kind::Label, &flow);
                self.ctxs[ci].label = label_text(l.label());
                let saved = self.enter(ci);
                let incoming = flow.clone();
                let out = match l.body() {
                    Some(b) => self.stmt(b.syntax(), flow),
                    None => flow,
                };
                self.cur = saved;
                let breaks = self.ctxs[ci].inits_on_break.clone();
                let reinject = out.tag() & UNREACHABLE != 0 && breaks.tag & UNREACHABLE == 0;
                let mut merged = out.unconditional_inits().merged_with(&breaks);
                if reinject {
                    merged.add_info_from(&incoming.unconditional_inits(), true);
                    merged.add_info_from(&breaks, true);
                }
                Flow::U(merged)
            }
            ast::Stmt::SwitchStmt(sw) => {
                let block = sw.block();
                self.switch(sw.selector(), block, flow, false)
            }
            ast::Stmt::TryStmt(t) => self.try_stmt(&t, flow),
            ast::Stmt::SynchronizedStmt(s) => {
                let mut flow = flow;
                if let Some(lock) = s.lock() {
                    flow = Flow::U(self.expr(lock.syntax(), flow).unconditional_inits());
                    self.check_npe_ttl(lock.syntax(), &mut flow, 1);
                }
                match s.body() {
                    Some(b) => {
                        let ci = self.push_ctx(Kind::InsideFinally, &flow);
                        let saved = self.enter(ci);
                        let out = self.statements(b.statements().map(|s| s.syntax().clone()), flow);
                        self.cur = saved;
                        out
                    }
                    None => flow,
                }
            }
            ast::Stmt::ReturnStmt(r) => {
                let mut flow = flow;
                let ret = expr_child(r.syntax());
                if let Some(e) = &ret {
                    flow = self.expr(e, flow);
                    self.check_npe_by_unboxing(e, &flow);
                    if self.nulls_active() {
                        self.check_return(e, &flow);
                    }
                    if self.rl_on() && flow.reach_mode() == REACHABLE {
                        flow = self.rl_return_expression(e, flow);
                    }
                }
                self.record_return(&flow);
                if self.rl_on() {
                    let loc = super::leak::Loc {
                        range: crate::unused::stmt_range(r.syntax()),
                        kind: super::leak::LocKind::Exit,
                    };
                    self.rl_exit(&flow, loc, ret.as_ref());
                }
                self.record_abrupt_exit(self.cur);
                if self.syn_fields() {
                    self.expire_checked_fields(self.cur);
                }
                Flow::dead_end()
            }
            ast::Stmt::ThrowStmt(t) => {
                let mut flow = flow;
                if let Some(e) = expr_child(t.syntax()) {
                    flow = Flow::U(self.expr(&e, flow).unconditional_inits());
                    self.check_npe(&e, &mut flow);
                    let key = crate::attr::pref(&strip(&e));
                    if let Some(r) = self.facts.throw_raises.get(&key).cloned() {
                        self.raise(&r, &flow);
                    }
                }
                if self.rl_on() {
                    let loc = super::leak::Loc {
                        range: crate::unused::stmt_range(t.syntax()),
                        kind: super::leak::LocKind::Exit,
                    };
                    self.rl_exit(&flow, loc, None);
                }
                self.record_abrupt_exit(self.cur);
                Flow::dead_end()
            }
            ast::Stmt::BreakStmt(b) => self.break_stmt(label_text(b.label()), flow),
            ast::Stmt::ContinueStmt(c) => self.continue_stmt(label_text(c.label()), flow),
            ast::Stmt::YieldStmt(y) => {
                let mut flow = flow;
                if let Some(e) = y.expr() {
                    flow = self.expr(e.syntax(), flow);
                    self.check_npe_by_unboxing(e.syntax(), &flow);
                }
                let mut c = Some(self.cur);
                while let Some(i) = c {
                    if self.ctxs[i].kind == Kind::SwitchExpr {
                        self.record_break_from(i, &flow);
                        break;
                    }
                    if self.ctxs[i].is_boundary() {
                        break;
                    }
                    c = self.ctxs[i].parent;
                }
                Flow::dead_end()
            }
            ast::Stmt::AssertStmt(a) => self.assert_stmt(&a, flow),
            ast::Stmt::ClassDecl(_)
            | ast::Stmt::InterfaceDecl(_)
            | ast::Stmt::EnumDecl(_)
            | ast::Stmt::RecordDecl(_)
            | ast::Stmt::AnnotationTypeDecl(_) => {
                self.local_type(s, &flow);
                flow
            }
            _ => flow,
        }
    }

    fn local_declaration(
        &mut self,
        name: Option<merapi_syntax::SyntaxToken>,
        init: Option<ast::Expr>,
        flow: Flow,
    ) -> Flow {
        let range = name.as_ref().map(|n| n.text_range());
        let local = self.decl_local(name);
        if let Some(l) = &local {
            self.rl_declare(l);
        }
        let Some(init) = init else {
            return flow;
        };
        self.check_npe_by_unboxing(init.syntax(), &flow);
        let mut flow = flow;
        let resource = match (&local, range) {
            (Some(l), Some(range))
                if self.rl_on()
                    && flow.reach_mode() == REACHABLE
                    && self.rl_any_closeable(init.syntax()) =>
            {
                let loc = super::leak::Loc {
                    range,
                    kind: super::leak::LocKind::Decl,
                };
                let pre = Flow::U(flow.unconditional_copy());
                self.rl_pre_connect(loc, l, init.syntax(), &mut flow);
                Some((pre, loc, l.clone()))
            }
            _ => None,
        };
        let mut flow = Flow::U(self.expr(init.syntax(), flow).unconditional_inits());
        match resource {
            Some((pre, loc, l)) => {
                self.rl_resource_assignment(&pre, &mut flow, loc, init.syntax(), &l)
            }
            None if self.rl_on() => self.rl_clean_up_after_assignment(false, init.syntax()),
            None => {}
        }
        let mut status = self.null_status(init.syntax(), &flow);
        if let Some(l) = local {
            flow.mark_as_definitely_assigned(l.var);
            if self.nulls_active()
                && let Some(t) = self.decl_type(&l).cloned()
            {
                status = self.check_assignment(&t, t.tag, true, init.syntax(), status, &flow);
            }
            if !l.var.base {
                flow.mark_null_status(l.var, status);
            }
        }
        flow
    }

    fn optimized(&self, e: &SyntaxNode) -> Option<bool> {
        let e = strip(e);
        match e.kind() {
            PREFIX_EXPR => {
                let p = ast::PrefixExpr::cast(e.clone())?;
                if p.op() == Some(BANG) {
                    p.operand()
                        .and_then(|o| self.optimized(o.syntax()))
                        .map(|v| !v)
                } else {
                    self.constant(&e)
                }
            }
            BINARY_EXPR => {
                let b = ast::BinaryExpr::cast(e.clone())?;
                if !matches!(b.op(), Some(AMP2 | AMP | PIPE2 | PIPE)) {
                    return self.constant(&e);
                }
                let and = matches!(b.op(), Some(AMP2 | AMP));
                let l = b.lhs().and_then(|l| self.optimized(l.syntax()));
                let r = || b.rhs().and_then(|r| self.optimized(r.syntax()));
                match l {
                    Some(v) if v != and => Some(v),
                    Some(_) => r(),
                    None => r().filter(|v| *v != and),
                }
            }
            CONDITIONAL_EXPR => {
                let c = ast::ConditionalExpr::cast(e.clone())?;
                let t = c.then_expr().and_then(|t| self.optimized(t.syntax()));
                let f = c.else_expr().and_then(|f| self.optimized(f.syntax()));
                if t.is_some() && t == f {
                    return t;
                }
                match c.condition().and_then(|c| self.optimized(c.syntax())) {
                    Some(true) => t,
                    Some(false) => f,
                    None => None,
                }
            }
            CAST_EXPR => {
                let c = ast::CastExpr::cast(e.clone())?;
                let boolean = c.ty().is_some_and(|t| {
                    matches!(
                        trimmed(t.syntax()).as_str(),
                        "boolean" | "Boolean" | "java.lang.Boolean"
                    )
                });
                if boolean {
                    c.expr().and_then(|e| self.optimized(e.syntax()))
                } else {
                    None
                }
            }
            _ => self.constant(&e),
        }
    }

    fn constant(&self, e: &SyntaxNode) -> Option<bool> {
        let e = strip(e);
        if e.kind() == LITERAL {
            return match ast::Literal::cast(e.clone()).and_then(|l| l.kind()) {
                Some(TRUE_KW) => Some(true),
                Some(FALSE_KW) => Some(false),
                _ => None,
            };
        }
        self.facts.booleans.get(&crate::attr::pref(&e)).copied()
    }

    fn if_stmt(&mut self, i: &ast::IfStmt, flow: Flow) -> Flow {
        let is_else_if = self.in_else_if;
        self.in_else_if = false;
        let Some(cond) = i.condition() else {
            return flow;
        };
        let cond = cond.syntax().clone();
        let incoming = flow.clone();
        let condition_flow = self.expr(&cond, flow);
        let syn = self.syn_fields();
        let null_fields = (syn
            && ast::BinaryExpr::cast(strip(&cond))
                .is_some_and(|b| matches!(b.op(), Some(EQ2 | NEQ))))
        .then(|| self.checked_field_keys(self.cur, NULL));
        let initial = Self::initial_level(&incoming);
        let opt = self.optimized(&cond);
        self.check_npe_by_unboxing(&cond, &incoming);
        let opt_true = opt == Some(true);
        let opt_false = opt == Some(false);
        self.ctxs[self.cur].conditional_level += 1;
        let mut then_flow = condition_flow.safe_inits_when_true();
        if opt_false {
            then_flow.set_reach_mode(UNREACHABLE_OR_DEAD);
        }
        let mut else_flow = condition_flow.inits_when_false();
        if opt_true {
            else_flow.set_reach_mode(UNREACHABLE_OR_DEAD);
        }
        let reachable = incoming.tag() & UNREACHABLE == 0;
        let mut then_unreachable = reachable && then_flow.tag() & UNREACHABLE != 0;
        let mut else_unreachable =
            !then_unreachable && reachable && else_flow.tag() & UNREACHABLE != 0;
        let report = !is_known_pattern(&cond) || self.opts.trivial_if;
        let then = i.then_branch();
        let otherwise = i.else_branch();
        if let Some(t) = &then {
            if opt_false || then_unreachable {
                if report {
                    self.complain(t.syntax(), &then_flow, initial);
                } else {
                    then_unreachable = false;
                }
            }
            self.update_on_bool(&cond, &mut then_flow, true);
            then_flow = self.stmt(t.syntax(), then_flow);
            if syn && t.syntax().kind() != BLOCK {
                self.expire_checked_fields(self.cur);
            }
        }
        if syn {
            self.expire_checked_fields(self.cur);
            let then_exit = then_flow.tag() & UNREACHABLE_OR_DEAD != 0;
            if let Some(keys) = null_fields
                && (otherwise.is_some() || then_exit)
            {
                let ttl = if otherwise.is_some() { 1 } else { 2 };
                for k in keys {
                    self.record_checked_field(self.cur, k, ttl, NON_NULL);
                }
            }
        }
        if let Some(e) = &otherwise {
            if self.opts.unnecessary_else
                && then_flow.is_dead_end()
                && !is_else_if
                && e.syntax().kind() != IF_STMT
            {
                let range = e.syntax().text_range();
                self.report(crate::ecj_messages::UNNECESSARY_ELSE, &[], range);
            }
            if opt_true || else_unreachable {
                if report {
                    self.complain(e.syntax(), &else_flow, initial);
                } else {
                    else_unreachable = false;
                }
            }
            self.update_on_bool(&cond, &mut else_flow, false);
            if e.syntax().kind() == IF_STMT {
                self.in_else_if = true;
            }
            else_flow = self.stmt(e.syntax(), else_flow);
            if syn && e.syntax().kind() != BLOCK {
                self.expire_checked_fields(self.cur);
            }
        }
        if self.rl_on() {
            self.rl_correlate_null_checked_field(&cond, &then_flow, &mut else_flow);
            self.rl_correlate_if_else(&mut then_flow, &mut else_flow);
        }
        let merged = self.merged_if_else(
            then_flow,
            opt_true,
            else_flow,
            opt_false,
            &incoming,
            then.is_none(),
            otherwise.is_none(),
            then_unreachable,
            else_unreachable,
            report,
        );
        self.ctxs[self.cur].conditional_level -= 1;
        Flow::U(merged)
    }

    #[allow(clippy::too_many_arguments)]
    fn merged_if_else(
        &self,
        when_true: Flow,
        opt_true: bool,
        when_false: Flow,
        opt_false: bool,
        flow: &Flow,
        no_then: bool,
        no_else: bool,
        then_unreachable: bool,
        else_unreachable: bool,
        report: bool,
    ) -> Ufi {
        if opt_true {
            if when_true.is_dead_end() {
                if !report {
                    if no_else {
                        return flow.unconditional_inits();
                    }
                    let mut m = when_false.unconditional_inits();
                    if !when_false.is_dead_end() {
                        m.set_reach_mode(flow.reach_mode());
                    }
                    return m;
                }
                let mut f = when_false;
                f.set_reach_mode(UNREACHABLE_OR_DEAD);
                return f.unconditional_inits();
            }
            let mut t = when_true;
            t.add_potential_initializations_from(&Flow::U(
                when_false.null_info_less_unconditional_copy(),
            ));
            return t.unconditional_inits();
        }
        if opt_false {
            if when_false.is_dead_end() {
                if !report {
                    if no_then {
                        return flow.unconditional_inits();
                    }
                    let mut m = when_true.unconditional_inits();
                    if !when_true.is_dead_end() {
                        m.set_reach_mode(flow.reach_mode());
                    }
                    return m;
                }
                let mut t = when_true;
                t.set_reach_mode(UNREACHABLE_OR_DEAD);
                return t.unconditional_inits();
            }
            let mut f = when_false;
            f.add_potential_initializations_from(&Flow::U(
                when_true.null_info_less_unconditional_copy(),
            ));
            return f.unconditional_inits();
        }
        let reachable = flow.tag() & UNREACHABLE == 0;
        if reachable && else_unreachable && !when_true.is_dead_end() && !when_false.is_dead_end() {
            let mut t = when_true;
            t.add_potential_initializations_from(&Flow::U(
                when_false.null_info_less_unconditional_copy(),
            ));
            let mut m = t
                .unconditional_inits()
                .merge_definite_inits_with(&when_false.unconditional_copy());
            if m.tag & UNREACHABLE_OR_DEAD != 0
                && when_false.tag() & UNREACHABLE == UNREACHABLE_BY_NULLANALYSIS
            {
                m.tag &= !UNREACHABLE_OR_DEAD;
                m.tag |= UNREACHABLE_BY_NULLANALYSIS;
            }
            return m;
        }
        if reachable && then_unreachable && !when_true.is_dead_end() && !when_false.is_dead_end() {
            let mut f = when_false;
            f.add_potential_initializations_from(&Flow::U(
                when_true.null_info_less_unconditional_copy(),
            ));
            let mut m = f
                .unconditional_inits()
                .merge_definite_inits_with(&when_true.unconditional_copy());
            if m.tag & UNREACHABLE_OR_DEAD != 0
                && when_true.tag() & UNREACHABLE == UNREACHABLE_BY_NULLANALYSIS
            {
                m.tag &= !UNREACHABLE_OR_DEAD;
                m.tag |= UNREACHABLE_BY_NULLANALYSIS;
            }
            return m;
        }
        when_true
            .unconditional_inits()
            .merged_with(&when_false.unconditional_inits())
    }

    fn loop_ctx(&mut self, upstream: &Flow, body: bool, pre_test: bool) -> usize {
        let ci = self.push_ctx(Kind::Loop, upstream);
        if pre_test && self.ctxs[ci].conditional_level > -1 {
            self.ctxs[ci].conditional_level += 1;
        }
        if body {
            self.ctxs[ci].loop_body = Some(ci);
        }
        ci
    }

    fn analyse_in(&mut self, ci: usize, e: &SyntaxNode, flow: Flow) -> Flow {
        let saved = self.enter(ci);
        let out = self.expr(e, flow);
        self.cur = saved;
        out
    }

    fn stmt_in(&mut self, ci: usize, s: &SyntaxNode, flow: Flow) -> Flow {
        let saved = self.enter(ci);
        let out = self.stmt(s, flow);
        self.cur = saved;
        out
    }

    fn while_stmt(&mut self, w: &ast::WhileStmt, flow: Flow) -> Flow {
        let Some(cond) = w.condition() else {
            return flow;
        };
        let cond = cond.syntax().clone();
        let initial = Self::initial_level(&flow);
        let cst = self.constant(&cond);
        let is_true = cst == Some(true);
        let is_false = cst == Some(false);
        let opt = self.optimized(&cond);
        let opt_true = opt == Some(true);
        let opt_false = opt == Some(false);
        let cond_ctx = self.loop_ctx(&flow, false, true);
        let cond_info = self.analyse_in(
            cond_ctx,
            &cond,
            Flow::U(flow.null_info_less_unconditional_copy()),
        );
        self.check_npe_by_unboxing(&cond, &flow);
        let body = w.body().map(|b| b.syntax().clone());
        let Some(body) = body.filter(|b| b.kind() != EMPTY_STMT || true) else {
            self.complain_on_deferred_null_checks(cond_ctx, &cond_info.unconditional_inits(), true);
            if is_true {
                return Flow::dead_end();
            }
            let mut merged = flow.clone();
            merged.add_initializations_from(&cond_info.inits_when_false());
            if opt_true {
                merged.set_reach_mode(UNREACHABLE_OR_DEAD);
            }
            return merged;
        };
        let looping = self.loop_ctx(&flow, true, true);
        let mut action = if is_false {
            Flow::dead_end()
        } else {
            let mut a = cond_info.inits_when_true();
            if opt_false {
                a.set_reach_mode(UNREACHABLE_OR_DEAD);
            }
            a
        };
        let mut exit_branch;
        if self.complain(&body, &action, initial) < COMPLAINED_UNREACHABLE {
            self.update_on_bool(&cond, &mut action, true);
            action = self.stmt_in(looping, &body, action);
            exit_branch = flow.clone();
            let on_continue = self.ctxs[looping].inits_on_continue.clone();
            let combined = action.tag() & on_continue.tag;
            let merged = action.unconditional_inits().merged_with(&on_continue);
            if combined & UNREACHABLE != 0 {
                exit_branch.add_initializations_from(&cond_info.inits_when_false());
                self.complain_on_deferred_null_checks(cond_ctx, &merged, false);
                self.complain_on_deferred_null_checks(looping, &merged, false);
            } else {
                self.complain_on_deferred_null_checks(cond_ctx, &merged, true);
                self.complain_on_deferred_null_checks(looping, &merged, true);
                exit_branch.add_potential_initializations_from(&Flow::U(merged.clone()));
                exit_branch.add_initializations_from(&cond_info.inits_when_false());
            }
            let bottom = combined & UNREACHABLE_OR_DEAD == 0;
            self.simulate_throw_after_loop_back(looping, &flow, bottom.then_some(&merged));
        } else {
            exit_branch = flow.clone();
            exit_branch.add_initializations_from(&cond_info.inits_when_false());
        }
        let breaks = self.ctxs[looping].inits_on_break.clone();
        let when_true = if breaks.tag & UNREACHABLE != 0 {
            Flow::U(breaks)
        } else {
            let mut f = flow;
            f.add_initializations_from(&Flow::U(breaks));
            f
        };
        let mut merged = Flow::U(merged_optimized_branches(
            when_true,
            opt_true,
            exit_branch,
            opt_false,
            !is_true,
        ));
        self.update_on_bool(&cond, &mut merged, false);
        merged
    }

    fn do_stmt(&mut self, d: &ast::DoStmt, mut flow: Flow) -> Flow {
        let looping = self.loop_ctx(&flow, true, false);
        let cond = d.condition().map(|c| c.syntax().clone());
        let cst = cond.as_ref().and_then(|c| self.constant(c));
        let is_true = cst == Some(true);
        let opt = cond.as_ref().and_then(|c| self.optimized(c));
        let opt_true = opt == Some(true);
        let opt_false = opt == Some(false);
        let previous_mode = flow.reach_mode();
        let mut action = flow.null_info_less_unconditional_copy();
        let body = d.body().map(|b| b.syntax().clone());
        let mut continue_dead = false;
        let has_body = body.as_ref().is_some_and(|b| !is_empty_block(b));
        let mut inits_on_condition = flow.clone();
        if let Some(b) = body.as_ref().filter(|b| !is_empty_block(b)) {
            action = self
                .stmt_in(looping, b, Flow::U(action))
                .unconditional_inits();
            if action.tag & self.ctxs[looping].inits_on_continue.tag & UNREACHABLE_OR_DEAD != 0 {
                continue_dead = true;
            }
            if let Some(c) = &cond
                && self.facts.unboxed.contains_key(&self.unbox_key(c))
            {
                let cont = self.ctxs[looping].inits_on_continue.clone();
                let merged = action.merge_in_place(&cont);
                let mut u = flow.unconditional_inits();
                u.add_info_from(&merged, true);
                if let Flow::U(_) = flow {
                    flow = Flow::U(u.clone());
                }
                inits_on_condition = Flow::U(u);
            }
        }
        let Some(cond) = cond else {
            action.set_reach_mode(previous_mode);
            return Flow::U(action);
        };
        self.check_npe_by_unboxing(&cond, &inits_on_condition);
        action.set_reach_mode(previous_mode);
        let cond_ctx = self.loop_ctx(&flow, false, true);
        let cond_input = if has_body {
            let cont = self.ctxs[looping].inits_on_continue.clone();
            action.merge_in_place(&cont)
        } else {
            action.clone()
        };
        let cond_info = self.analyse_in(cond_ctx, &cond, Flow::U(cond_input));
        let cont = self.ctxs[looping].inits_on_continue.clone();
        action.merge_in_place(&cont);
        let mut upstream = flow.unconditional_copy();
        upstream.add_potential_null_info_from(&cond_info.inits_when_true().unconditional_inits());
        let mut action2 = action.clone();
        action2.add_potential_null_info_from(&cond_info.inits_when_true().unconditional_inits());
        let update = !opt_false && !continue_dead;
        self.complain_on_deferred_null_checks(looping, &upstream, update);
        self.complain_on_deferred_null_checks(cond_ctx, &action2, update);
        let when_true_cond = cond_info.inits_when_true().unconditional_inits();
        self.simulate_throw_after_loop_back(looping, &flow, Some(&when_true_cond));
        let breaks = self.ctxs[looping].inits_on_break.clone();
        let when_true = if breaks.tag & UNREACHABLE != 0 {
            Flow::U(breaks)
        } else {
            let mut f = Flow::U(flow.unconditional_copy());
            f.add_initializations_from(&Flow::U(breaks));
            f
        };
        let when_false = if cond_info.tag() & UNREACHABLE == 0 {
            let mut f = flow.clone();
            f.add_initializations_from(&cond_info.inits_when_false());
            f
        } else {
            cond_info
        };
        Flow::U(merged_optimized_branches(
            when_true, opt_true, when_false, false, !is_true,
        ))
    }

    fn for_stmt(&mut self, f: &ast::ForStmt, flow: Flow) -> Flow {
        let prev = self.rl_push_scope(false, false, None);
        let out = self.for_stmt_scoped(f, flow);
        if self.rl_on() && f.init().is_some_and(|i| i.local_var_decl().is_some()) {
            self.rl_end_of_block(&out);
        }
        self.rl_pop_scope(prev);
        out
    }

    fn for_stmt_scoped(&mut self, f: &ast::ForStmt, flow: Flow) -> Flow {
        let initial = Self::initial_level(&flow);
        let mut flow = flow;
        if let Some(init) = f.init() {
            if let Some(d) = init.local_var_decl() {
                for decl in d.declarators() {
                    flow = self.local_declaration(decl.name(), decl.initializer(), flow);
                }
            }
            for e in init.expressions() {
                if let Some(e) = e.expr() {
                    self.check_unused_allocation(e.syntax());
                    flow = Flow::U(self.expr(e.syntax(), flow).unconditional_inits());
                }
            }
        }
        let cond = f.condition().map(|c| c.syntax().clone());
        let cst = match &cond {
            None => Some(true),
            Some(c) => self.constant(c),
        };
        let is_true = cst == Some(true);
        let is_false = cst == Some(false);
        let opt = match &cond {
            None => Some(true),
            Some(c) => self.optimized(c),
        };
        let opt_true = opt == Some(true);
        let opt_false = opt == Some(false);
        let mut cond_ctx = None;
        let mut cond_info = Flow::U(flow.null_info_less_unconditional_copy());
        if let Some(c) = &cond
            && !is_true
        {
            let ci = self.loop_ctx(&flow, false, true);
            cond_ctx = Some(ci);
            cond_info = self.analyse_in(ci, c, cond_info);
            self.check_npe_by_unboxing(c, &flow);
        }
        let body = f.body().map(|b| b.syntax().clone());
        let looping;
        let mut action: Ufi;
        let mut continue_dead = false;
        match &body {
            None => {
                if is_true {
                    if let Some(ci) = cond_ctx {
                        self.complain_on_deferred_null_checks(
                            ci,
                            &cond_info.unconditional_inits(),
                            true,
                        );
                    }
                    return Flow::dead_end();
                }
                if is_false {
                    continue_dead = true;
                }
                action = cond_info.inits_when_true().unconditional_copy();
                looping = self.loop_ctx(&flow, true, false);
            }
            Some(b) => {
                looping = self.loop_ctx(&flow, true, true);
                let start = if is_false {
                    Flow::dead_end()
                } else {
                    let mut a = Flow::U(cond_info.inits_when_true().unconditional_copy());
                    if opt_false {
                        a.set_reach_mode(UNREACHABLE_OR_DEAD);
                    }
                    a
                };
                if self.complain(b, &start, initial) < COMPLAINED_UNREACHABLE {
                    let mut start = start;
                    if let Some(c) = &cond {
                        self.update_on_bool(c, &mut start, true);
                    }
                    action = self.stmt_in(looping, b, start).unconditional_inits();
                    if action.tag & self.ctxs[looping].inits_on_continue.tag & UNREACHABLE_OR_DEAD
                        != 0
                    {
                        continue_dead = true;
                    } else {
                        action = action.merged_with(&self.ctxs[looping].inits_on_continue);
                    }
                } else {
                    action = start.unconditional_inits();
                    continue_dead = true;
                }
            }
        }
        let mut exit_branch = flow.clone();
        let mut increment_ctx = None;
        let updates: Vec<SyntaxNode> = f
            .update()
            .map(|u| u.expressions().map(|e| e.syntax().clone()).collect())
            .unwrap_or_default();
        if !continue_dead {
            if !updates.is_empty() {
                let ci = self.loop_ctx(&flow, false, true);
                increment_ctx = Some(ci);
                let mut info = Flow::U(action.clone());
                for u in &updates {
                    info = self.stmt_in(ci, u, info);
                }
                action = info.unconditional_inits();
            }
            exit_branch.add_potential_initializations_from(&Flow::U(action.clone()));
            exit_branch.add_initializations_from(&cond_info.inits_when_false());
        } else {
            exit_branch.add_initializations_from(&cond_info.inits_when_false());
            if let Some(first) = updates.first()
                && initial == NOT_COMPLAINED
            {
                self.fake_reachable(crate::unused::stmt_range(first));
            }
        }
        if let Some(ci) = cond_ctx {
            self.complain_on_deferred_null_checks(ci, &action, true);
        }
        self.complain_on_deferred_null_checks(looping, &action, true);
        if let Some(ci) = increment_ctx {
            self.complain_on_deferred_null_checks(ci, &action, true);
        }
        self.simulate_throw_after_loop_back(looping, &flow, (!continue_dead).then_some(&action));
        let breaks = self.ctxs[looping].inits_on_break.clone();
        let when_true = if breaks.tag & UNREACHABLE != 0 {
            Flow::U(breaks)
        } else {
            let mut f = flow;
            f.add_initializations_from(&Flow::U(breaks));
            f
        };
        let mut merged = Flow::U(merged_optimized_branches(
            when_true,
            opt_true,
            exit_branch,
            opt_false,
            !is_true,
        ));
        if let Some(c) = &cond {
            self.update_on_bool(c, &mut merged, false);
        }
        merged
    }

    fn foreach_stmt(&mut self, f: &ast::ForeachStmt, flow: Flow) -> Flow {
        let prev = self.rl_push_scope(false, false, None);
        let out = self.foreach_stmt_scoped(f, flow);
        self.rl_pop_scope(prev);
        out
    }

    fn foreach_stmt_scoped(&mut self, f: &ast::ForeachStmt, flow: Flow) -> Flow {
        let initial = Self::initial_level(&flow);
        let mut flow = flow;
        if let Some(it) = f.iterable() {
            flow = Flow::U(self.expr(it.syntax(), flow).unconditional_inits());
            let mut probe = flow.clone();
            self.check_npe_ttl(it.syntax(), &mut probe, 1);
        }
        let element = f
            .variable()
            .and_then(|d| d.declarators().next())
            .and_then(|d| self.decl_local(d.name()));
        if let Some(l) = &element {
            self.rl_declare(l);
        }
        let mut cond_info = flow.unconditional_inits();
        if let Some(l) = &element {
            cond_info.mark_as_definitely_assigned(l.var);
        }
        let looping = self.loop_ctx(&flow, true, true);
        let mut action = cond_info.null_info_less_unconditional_copy();
        if let Some(l) = &element {
            action.mark_as_definitely_unknown(l.var);
            if self.nulls_active()
                && let Some(it) = f.iterable()
                && let Some(elem) = self.foreach_element_type(it.syntax())
                && let Some(var) = self.decl_type(l).cloned()
            {
                let iterable = !matches!(
                    self.provided_type(&strip(it.syntax())).kind,
                    super::nulls::NKind::Array(_)
                );
                let elem_status = match elem.tag & super::nulls::MASK {
                    0 if self.is_free(&elem) => POTENTIALLY_NULL | POTENTIALLY_NON_NULL,
                    0 => UNKNOWN,
                    super::nulls::NONNULL => NON_NULL,
                    _ => POTENTIALLY_NON_NULL | POTENTIALLY_NULL,
                };
                let status = self.check_assignment_with(
                    &var,
                    var.tag,
                    true,
                    it.syntax(),
                    elem_status,
                    &Flow::U(action.clone()),
                    elem,
                    false,
                );
                let status = if iterable {
                    self.iterator_next_status().unwrap_or(status)
                } else {
                    status
                };
                if var.is_reference() && !l.var.base {
                    action.mark_null_status(l.var, status);
                }
            }
        }
        let body = f.body().map(|b| b.syntax().clone());
        let Some(body) = body.filter(|b| !is_empty_block(b)) else {
            let mut exit = flow.unconditional_copy();
            exit.add_potential_initializations_from(&action);
            return Flow::U(exit);
        };
        let mut action = Flow::U(action);
        if self.complain(&body, &action, initial) < COMPLAINED_UNREACHABLE {
            action = Flow::U(self.stmt_in(looping, &body, action).unconditional_copy());
            if self.rl_on() {
                if let Some(l) = &element {
                    self.rl_mark_foreach_element(l);
                }
                let mut action_null_info = cond_info.clone();
                action_null_info.add_info_from(&action.unconditional_inits(), false);
                self.rl_end_of_block(&Flow::U(action_null_info));
            }
        }
        let mut exit_branch = flow.clone();
        let on_continue = self.ctxs[looping].inits_on_continue.clone();
        let mut action = action.unconditional_inits();
        let bottom = action.tag & on_continue.tag & UNREACHABLE_OR_DEAD == 0;
        if bottom {
            action = action.merged_with(&on_continue);
            exit_branch.add_potential_initializations_from(&Flow::U(action.clone()));
        }
        self.complain_on_deferred_null_checks(looping, &action, true);
        self.simulate_throw_after_loop_back(looping, &flow, bottom.then_some(&action));
        let breaks = self.ctxs[looping].inits_on_break.clone();
        let when_true = if breaks.tag & UNREACHABLE != 0 {
            Flow::U(breaks)
        } else {
            let mut f = flow;
            f.add_initializations_from(&Flow::U(breaks));
            f
        };
        Flow::U(merged_optimized_branches(
            when_true,
            false,
            exit_branch,
            false,
            true,
        ))
    }

    fn switch(
        &mut self,
        selector: Option<ast::Expr>,
        block: Option<ast::SwitchBlock>,
        flow: Flow,
        is_expr: bool,
    ) -> Flow {
        let mut flow = flow;
        if let Some(sel) = &selector {
            flow = Flow::U(self.expr(sel.syntax(), flow).unconditional_inits());
            if self.nulls_active() {
                let contains_null = block.as_ref().is_some_and(|b| {
                    b.syntax().descendants().any(|n| {
                        n.kind() == LITERAL
                            && ast::Literal::cast(n.clone()).and_then(|l| l.kind()) == Some(NULL_KW)
                            && n.ancestors().any(|a| a.kind() == SWITCH_LABEL)
                    })
                });
                let is_ref = self.provided_type(sel.syntax()).is_reference()
                    || self.local_of(sel.syntax()).is_some_and(|l| !l.var.base);
                if !contains_null && is_ref {
                    self.check_npe_ttl(sel.syntax(), &mut flow, 1);
                } else {
                    self.check_npe_by_unboxing(sel.syntax(), &flow);
                }
            } else if self.local_of(sel.syntax()).is_some_and(|l| !l.var.base) {
                self.check_npe(sel.syntax(), &mut flow);
            } else {
                self.check_npe_by_unboxing(sel.syntax(), &flow);
            }
        }
        let Some(block) = block else {
            return flow;
        };
        let kind = if is_expr {
            Kind::SwitchExpr
        } else {
            Kind::Switch
        };
        let ci = self.push_ctx(kind, &flow);
        if self.ctxs[ci].conditional_level > -1 {
            self.ctxs[ci].conditional_level += 1;
        }
        let saved = self.enter(ci);
        let initial = Self::initial_level(&flow);
        let mut case_inits = Flow::dead_end();
        let mut has_default = false;
        let mut patterns = false;
        for case in block.cases() {
            let label = match &case {
                ast::SwitchCase::SwitchGroup(g) => g.label(),
                ast::SwitchCase::SwitchRule(r) => r.label(),
            };
            let mut entry = flow.clone();
            if let Some(l) = &label {
                if l.is_default() || l.syntax().descendants().any(|n| n.kind() == DEFAULT_LABEL) {
                    has_default = true;
                }
                if l.is_default()
                    && matches!(case, ast::SwitchCase::SwitchRule(_))
                    && let Some(sel) = &selector
                {
                    let sel = sel.syntax();
                    if let Some(local) = self
                        .local_of(sel)
                        .filter(|_| strip(sel).kind() == NAME_EXPR)
                    {
                        if !local.var.base {
                            entry.mark_as_definitely_non_null(local.var);
                        }
                    } else if self.syn_fields()
                        && self.provided_type(sel).is_reference()
                        && (strip(sel).kind() == FIELD_ACCESS || self.is_reference_field(sel))
                    {
                        self.record_checked_reference(ci, sel, 2, NON_NULL);
                    }
                }
                if l.syntax().descendants().any(|n| n.kind() == CASE_PATTERN) {
                    patterns = true;
                }
                for p in l
                    .syntax()
                    .descendants()
                    .filter(|n| n.kind() == TYPE_PATTERN)
                {
                    let tok = p
                        .children_with_tokens()
                        .filter_map(|t| t.into_token())
                        .find(|t| t.kind() == IDENT);
                    if let Some(local) = self.decl_local(tok) {
                        entry.mark_as_definitely_assigned(local.var);
                        let nested = p
                            .ancestors()
                            .skip(1)
                            .take_while(|a| a != l.syntax())
                            .any(|a| a.kind() == RECORD_PATTERN);
                        if !nested {
                            entry.mark_as_definitely_non_null(local.var);
                        }
                    }
                }
                if let Some(g) = l.guard() {
                    for e in g
                        .syntax()
                        .children()
                        .filter(|c| ast::Expr::can_cast(c.kind()))
                    {
                        entry =
                            Flow::U(self.expr(&e, entry).inits_when_true().unconditional_inits());
                    }
                }
            }
            if self.syn_fields() {
                self.expire_checked_fields(ci);
            }
            match case {
                ast::SwitchCase::SwitchGroup(g) => {
                    case_inits = Flow::U(
                        case_inits
                            .unconditional_inits()
                            .merged_with(&entry.unconditional_inits()),
                    );
                    let mut level = initial;
                    for s in g.statements() {
                        level = self.complain(s.syntax(), &case_inits, level);
                        if level < COMPLAINED_UNREACHABLE {
                            case_inits = self.stmt(s.syntax(), case_inits);
                            if self.syn_fields() {
                                self.expire_checked_fields(ci);
                            }
                        }
                    }
                }
                ast::SwitchCase::SwitchRule(r) => {
                    let out = match r.body() {
                        Some(body) => {
                            let level = self.complain(body.syntax(), &entry, initial);
                            if level < COMPLAINED_UNREACHABLE {
                                if is_expr && body.syntax().kind() == EXPR_STMT {
                                    let e = expr_child(body.syntax());
                                    match e {
                                        Some(e) => {
                                            let f = self.expr(&e, entry);
                                            self.check_npe_by_unboxing(&e, &f);
                                            f
                                        }
                                        None => entry,
                                    }
                                } else {
                                    self.stmt(body.syntax(), entry)
                                }
                            } else {
                                Flow::dead_end()
                            }
                        }
                        None => {
                            let mut f = entry;
                            for e in r
                                .syntax()
                                .children()
                                .filter(|c| ast::Expr::can_cast(c.kind()))
                            {
                                f = self.expr(&e, f);
                            }
                            f
                        }
                    };
                    if self.syn_fields() {
                        self.expire_checked_fields(ci);
                    }
                    self.record_break_from(ci, &out);
                    case_inits = Flow::dead_end();
                }
            }
        }
        self.cur = saved;
        let breaks = self.ctxs[ci].inits_on_break.clone();
        if is_expr {
            return if breaks.tag & UNREACHABLE != 0 {
                flow
            } else {
                Flow::U(breaks)
            };
        }
        if !has_default && !patterns {
            let mut out = flow;
            out.add_potential_initializations_from(&Flow::U(
                case_inits.unconditional_inits().merged_with(&breaks),
            ));
            return out;
        }
        Flow::U(case_inits.unconditional_inits().merged_with(&breaks))
    }

    fn catch_key(c: &ast::CatchClause) -> Option<merapi_syntax::SyntaxToken> {
        c.parameter().and_then(|p| {
            p.syntax()
                .children_with_tokens()
                .filter_map(|t| t.into_token())
                .find(|t| t.kind() == IDENT)
        })
    }

    fn try_stmt(&mut self, t: &ast::TryStmt, flow: Flow) -> Flow {
        let prev_scope = self.rl_push_scope(false, false, None);
        let out = self.try_stmt_scoped(t, flow);
        self.rl_pop_scope(prev_scope);
        out
    }

    fn scoped_statements(&mut self, b: &ast::Block, flow: Flow, fin: Option<&Ufi>) -> Flow {
        let prev = self.rl_push_scope(false, false, None);
        if let Some(f) = fin {
            self.rl_set_finally_info(self.rl_scope(), f.clone());
        }
        let out = self.statements(b.statements().map(|s| s.syntax().clone()), flow);
        if self.rl_on() {
            self.rl_end_of_block(&out);
        }
        self.rl_pop_scope(prev);
        out
    }

    fn try_stmt_scoped(&mut self, t: &ast::TryStmt, flow: Flow) -> Flow {
        let finally_block = t.finally().and_then(|f| f.body());
        let outer_ctx = self.cur;
        let inside = finally_block
            .as_ref()
            .map(|_| self.push_ctx(Kind::InsideFinally, &flow));
        let saved_inside = inside.map(|ci| self.enter(ci));
        let handling = self.push_ctx(Kind::Try, &flow);
        self.cur = saved_inside.unwrap_or(self.cur);
        let catches: Vec<ast::CatchClause> = t.catches().collect();
        let keys: Vec<Option<TextSize>> = catches
            .iter()
            .map(|c| Self::catch_key(c).map(|t| t.text_range().start()))
            .collect();
        {
            let unchecked: Vec<bool> = keys
                .iter()
                .map(|k| k.is_none_or(|k| self.facts.unchecked_catches.contains(&k)))
                .collect();
            let entry = flow.unconditional_copy();
            let ctx = &mut self.ctxs[handling];
            ctx.catch_keys = keys.iter().map(|k| k.unwrap_or_default()).collect();
            ctx.on_exc = unchecked
                .iter()
                .map(|u| if *u { entry.clone() } else { Ufi::dead_end() })
                .collect();
            ctx.inits_on_return = Ufi::dead_end();
            let mut fin = flow.unconditional_copy();
            fin.accept_all_incoming_nullness();
            fin.tag |= UNROOTED;
            self.slots.push(fin);
            ctx.fin = Some(self.slots.len() - 1);
        }
        if let Some(ci) = inside {
            self.ctxs[ci].fin = self.ctxs[handling].fin;
        }
        let mut finally_ctx = None;
        let mut finally_info = None;
        if let Some(fb) = &finally_block {
            let saved = self.enter(outer_ctx);
            let fc = self.push_ctx(Kind::Finally, &flow);
            self.ctxs[fc].try_ctx = Some(handling);
            self.cur = fc;
            let fi = self
                .scoped_statements(fb, Flow::U(flow.null_info_less_unconditional_copy()), None)
                .unconditional_inits();
            self.cur = saved;
            finally_ctx = Some(fc);
            if let Some(ci) = inside {
                self.ctxs[ci].finally_inits = Some(fi.clone());
            }
            finally_info = Some(fi);
        }
        let fin_copy = finally_info.as_ref().filter(|f| !f.dead_end).cloned();
        self.ctxs[handling].conditional_level = 0;
        let saved = self.enter(handling);
        let mut try_info = flow.clone();
        let mut has_resources = false;
        let resource_scope = t
            .resources()
            .map(|_| self.rl_push_scope(false, false, None));
        if let Some(spec) = t.resources() {
            for r in spec.resources() {
                has_resources = true;
                if let Some(d) = r.declarator() {
                    try_info = self.local_declaration(d.name(), d.initializer(), try_info);
                    if self.rl_on()
                        && let Some(l) = self.decl_local(d.name())
                    {
                        self.rl_twr_local(&l, finally_block.is_some());
                    }
                } else if let Some(e) = r.expr() {
                    try_info = self.expr(e.syntax(), try_info);
                    if self.rl_on() {
                        self.rl_twr_close(e.syntax(), &mut try_info);
                    }
                }
            }
        }
        let body = t.body();
        let empty = body
            .as_ref()
            .is_none_or(|b| b.statements().next().is_none());
        if let Some(b) = &body
            && !empty
        {
            try_info = self.scoped_statements(b, try_info, fin_copy.as_ref());
        }
        if let Some(prev) = resource_scope {
            self.rl_pop_scope(prev);
        }
        self.cur = saved;
        let incoming = try_info.clone();
        let mut merged = try_info.unconditional_inits();
        let catch_ctx = inside.unwrap_or(self.cur);
        for (i, c) in catches.iter().enumerate() {
            let handling_ctx = &self.ctxs[handling];
            let unchecked = keys[i].is_none_or(|k| self.facts.unchecked_catches.contains(&k));
            let exc = handling_ctx.on_exc[i].clone();
            let mut catch_info = if unchecked {
                let mut ci = flow.unconditional_copy();
                ci.add_potential_initializations_from(&exc);
                ci.add_potential_initializations_from(&incoming.unconditional_inits());
                ci.add_potential_initializations_from(&handling_ctx.inits_on_return);
                if let Some(slot) = handling_ctx.fin {
                    ci.add_info_from(&self.slots[slot], false);
                }
                ci
            } else {
                let mut ci = flow.null_info_less_unconditional_copy();
                ci.add_potential_initializations_from(&exc);
                ci.add_info_from(&exc, false);
                ci.add_potential_initializations_from(
                    &incoming.null_info_less_unconditional_copy(),
                );
                ci.add_potential_initializations_from(
                    &handling_ctx
                        .inits_on_return
                        .null_info_less_unconditional_copy(),
                );
                ci
            };
            if let Some(l) = self.decl_local(Self::catch_key(c)) {
                self.rl_declare(&l);
                catch_info.mark_as_definitely_assigned(l.var);
                catch_info.mark_as_definitely_non_null(l.var);
            }
            if empty && !has_resources {
                catch_info.set_reach_mode(UNREACHABLE_OR_DEAD);
            }
            let saved = self.enter(catch_ctx);
            let previous_level = self.ctxs[catch_ctx].conditional_level;
            if inside.is_some() {
                self.ctxs[catch_ctx].conditional_level = 1;
            } else {
                self.ctxs[catch_ctx].conditional_level += 1;
            }
            let out = match c.body() {
                Some(b) => self.scoped_statements(&b, Flow::U(catch_info), fin_copy.as_ref()),
                None => Flow::U(catch_info),
            };
            if inside.is_none() {
                self.ctxs[catch_ctx].conditional_level -= 1;
            } else {
                let _ = previous_level;
            }
            self.cur = saved;
            merged = merged.merged_with(&out.unconditional_inits());
        }
        let fin_info = self.ctxs[handling].fin.map(|s| self.slots[s].clone());
        if let (Some(fc), Some(ci)) = (finally_ctx, inside) {
            let mut info = if merged.tag & UNREACHABLE == 0 {
                let mut i = flow.unconditional_copy();
                i.add_potential_initializations_from(&merged);
                i.add_potential_initializations_from(&self.ctxs[ci].inits_on_return);
                i
            } else {
                self.ctxs[ci].inits_on_return.clone()
            };
            if let Some(f) = &fin_info {
                info.add_info_from(f, false);
            }
            self.complain_on_deferred_finally(fc, &info);
        }
        if let Some(f) = &fin_info {
            self.merge_finally_null_info(self.cur, &Flow::U(f.clone()));
        }
        match finally_info {
            Some(fi) if fi.dead_end => Flow::dead_end(),
            Some(fi) => {
                let mut m = merged;
                m.add_info_from(&fi, true);
                Flow::U(m)
            }
            None => Flow::U(merged),
        }
    }

    fn assert_stmt(&mut self, a: &ast::AssertStmt, flow: Flow) -> Flow {
        let Some(cond) = a.condition() else {
            return flow;
        };
        let cond = cond.syntax().clone();
        let opt = self.optimized(&cond);
        self.check_npe_by_unboxing(&cond, &flow);
        let opt_true = opt == Some(true);
        let opt_false = opt == Some(false);
        let ci = self.cur;
        let had = self.ctxs[ci].tag & HIDE_NULL_COMPARISON_WARNING;
        self.ctxs[ci].tag |= HIDE_NULL_COMPARISON_WARNING;
        let cond_flow = self.expr(&cond, flow.clone());
        if self.syn_fields() {
            self.extend_checked_fields(ci, 1);
        }
        self.ctxs[ci].tag = (self.ctxs[ci].tag & !HIDE_NULL_COMPARISON_WARNING) | had;
        let assert_when_true = cond_flow.inits_when_true().unconditional_inits();
        let mut assert_info = cond_flow.inits_when_false();
        if opt_true {
            assert_info.set_reach_mode(UNREACHABLE_OR_DEAD);
        }
        if let Some(detail) = a.detail() {
            self.expr(detail.syntax(), assert_info.clone());
            if opt_true {
                self.fake_reachable(trimmed_range(detail.syntax()));
            }
        }
        self.record_abrupt_exit(self.cur);
        if opt_false {
            return flow;
        }
        if !self.opts.asserts {
            let mut out = flow
                .null_info_less_unconditional_copy()
                .merged_with(&assert_info.null_info_less_unconditional_copy());
            out.add_info_from(&flow.unconditional_inits(), false);
            return Flow::U(out);
        }
        let mut when_true = assert_when_true;
        when_true.discard_initialization_info();
        let mut out = flow
            .unconditional_inits()
            .merged_with(&assert_info.null_info_less_unconditional_copy());
        out.add_info_from(&when_true, true);
        Flow::U(out)
    }

    fn find_break_target(&self, label: Option<&str>) -> Option<usize> {
        let mut c = Some(self.cur);
        while let Some(i) = c {
            let ctx = &self.ctxs[i];
            if ctx.kind == Kind::SwitchExpr {
                return None;
            }
            match label {
                Some(l) => {
                    if ctx.kind == Kind::Label && ctx.label.as_deref() == Some(l) {
                        return Some(i);
                    }
                }
                None => {
                    if ctx.is_breakable()
                        && ctx.kind != Kind::Label
                        && (ctx.kind != Kind::Loop || ctx.loop_body.is_some())
                    {
                        return Some(i);
                    }
                }
            }
            if ctx.is_boundary() {
                return None;
            }
            c = ctx.parent;
        }
        None
    }

    fn find_continue_target(&self, label: Option<&str>) -> Option<usize> {
        let mut c = Some(self.cur);
        let mut last_loop = None;
        while let Some(i) = c {
            let ctx = &self.ctxs[i];
            if ctx.kind == Kind::SwitchExpr {
                return None;
            }
            if ctx.is_continuable() {
                if label.is_none() {
                    return Some(i);
                }
                last_loop = Some(i);
            }
            if let Some(l) = label
                && ctx.kind == Kind::Label
                && ctx.label.as_deref() == Some(l)
            {
                return last_loop;
            }
            if ctx.is_boundary() {
                return None;
            }
            c = ctx.parent;
        }
        None
    }

    fn record_break_from(&mut self, ci: usize, flow: &Flow) {
        let ctx = &mut self.ctxs[ci];
        if ctx.inits_on_break.tag & UNREACHABLE_OR_DEAD == 0 {
            ctx.inits_on_break = ctx.inits_on_break.merged_with(&flow.unconditional_inits());
        } else {
            ctx.inits_on_break = flow.unconditional_copy();
        }
    }

    fn record_return_from(&mut self, ci: usize, flow: &Ufi) {
        if !matches!(self.ctxs[ci].kind, Kind::Try | Kind::InsideFinally) {
            return;
        }
        if flow.tag & UNREACHABLE_OR_DEAD != 0 {
            return;
        }
        let ctx = &mut self.ctxs[ci];
        if ctx.inits_on_return.tag & UNREACHABLE_OR_DEAD == 0 {
            ctx.inits_on_return = ctx.inits_on_return.merged_with(flow);
        } else {
            ctx.inits_on_return = flow.clone();
        }
    }

    fn record_return(&mut self, flow: &Flow) {
        let mut u = flow.unconditional_inits();
        let mut c = Some(self.cur);
        while let Some(i) = c {
            self.record_return_from(i, &u);
            if self.ctxs[i].kind == Kind::InsideFinally
                && let Some(fi) = self.ctxs[i].finally_inits.clone()
            {
                u.add_info_from(&fi, true);
            }
            if self.ctxs[i].is_boundary() {
                break;
            }
            c = self.ctxs[i].parent;
        }
    }

    fn raise(&mut self, r: &Raise, flow: &Flow) {
        let mut info = flow.unconditional_inits();
        let mut next = 0;
        let mut loops: Vec<usize> = Vec::new();
        let mut c = Some(self.cur);
        while let Some(i) = c {
            match self.ctxs[i].kind {
                Kind::Try => {
                    if let Some((key, idxs)) = r.handlers.get(next)
                        && self.ctxs[i].catch_keys.first() == Some(key)
                    {
                        next += 1;
                        for &ci in idxs {
                            if loops.is_empty() {
                                self.record_handling(i, ci, &info);
                            } else {
                                for &l in &loops {
                                    self.ctxs[l].escaping.push((i, ci, info.clone()));
                                }
                            }
                        }
                        if next == r.handlers.len() && r.caught {
                            return;
                        }
                    }
                }
                Kind::Loop => loops.push(i),
                _ => {}
            }
            if self.ctxs[i].is_boundary() {
                return;
            }
            self.record_return_from(i, &info);
            if self.ctxs[i].kind == Kind::InsideFinally
                && let Some(fi) = self.ctxs[i].finally_inits.clone()
            {
                info.add_info_from(&fi, true);
            }
            c = self.ctxs[i].parent;
        }
    }

    fn record_handling(&mut self, t: usize, ci: usize, info: &Ufi) {
        let Some(e) = self.ctxs[t].on_exc.get_mut(ci) else {
            return;
        };
        if e.tag & UNREACHABLE == 0 {
            *e = e.merged_with(info);
        } else {
            *e = info.clone();
        }
    }

    fn simulate_throw_after_loop_back(&mut self, l: usize, entry: &Flow, action: Option<&Ufi>) {
        let sites = std::mem::take(&mut self.ctxs[l].escaping);
        if sites.is_empty() {
            return;
        }
        let mut loopback = entry.unconditional_copy();
        if let Some(a) = action {
            let mut x = loopback.clone();
            x.add_info_from(a, false);
            loopback = loopback.merged_with(&x);
        }
        for (t, ci, exc) in sites {
            let mut f = loopback.clone();
            f.add_info_from(&exc, false);
            self.record_handling(t, ci, &f);
        }
    }

    fn break_stmt(&mut self, label: Option<String>, flow: Flow) -> Flow {
        let Some(target) = self.find_break_target(label.as_deref()) else {
            return flow;
        };
        self.record_abrupt_exit(target);
        if self.syn_fields() {
            self.expire_checked_fields(target);
        }
        let mut u = flow.unconditional_inits();
        let mut c = Some(self.cur);
        while let Some(i) = c {
            self.record_return_from(i, &u);
            if self.ctxs[i].kind == Kind::Loop && self.ctxs[target].kind == Kind::Label {
                self.ctxs[i].break_targets.push(target);
            }
            if self.ctxs[i].kind == Kind::InsideFinally {
                if let Some(fi) = self.ctxs[i].finally_inits.clone() {
                    u.add_info_from(&fi, true);
                }
            } else if i == target {
                self.record_break_from(target, &Flow::U(u));
                break;
            }
            c = self.ctxs[i].parent;
        }
        Flow::dead_end()
    }

    fn continue_stmt(&mut self, label: Option<String>, flow: Flow) -> Flow {
        let Some(target) = self.find_continue_target(label.as_deref()) else {
            return flow;
        };
        self.record_abrupt_exit(target);
        if self.syn_fields() {
            self.expire_checked_fields(target);
        }
        let mut u = flow.unconditional_inits();
        let mut c = Some(self.cur);
        while let Some(i) = c {
            self.record_return_from(i, &u);
            if self.ctxs[i].kind == Kind::InsideFinally {
                if let Some(fi) = self.ctxs[i].finally_inits.clone() {
                    u.add_info_from(&fi, true);
                }
            } else if i == target {
                self.record_continue_from(target, self.cur, &Flow::U(u));
                break;
            }
            c = self.ctxs[i].parent;
        }
        Flow::dead_end()
    }

    fn record_continue_from(&mut self, ci: usize, inner: usize, flow: &Flow) {
        if flow.tag() & UNREACHABLE_OR_DEAD != 0 {
            return;
        }
        let u = flow.unconditional_inits();
        {
            let ctx = &mut self.ctxs[ci];
            if ctx.inits_on_continue.tag & UNREACHABLE_OR_DEAD == 0 {
                ctx.inits_on_continue = ctx.inits_on_continue.merged_with(&u);
            } else {
                ctx.inits_on_continue = u.clone();
            }
        }
        let mut i = inner;
        while i != ci && self.ctxs[i].kind != Kind::Loop {
            match self.ctxs[i].parent {
                Some(p) => i = p,
                None => break,
            }
        }
        if i == ci {
            self.ctxs[ci].upstream.add_potential_null_info_from(&u);
        } else {
            self.ctxs[ci].inner_loops.push((i, u));
        }
    }

    fn record_abrupt_exit(&mut self, ci: usize) {
        let mut c = Some(ci);
        while let Some(i) = c {
            if self.ctxs[i].conditional_level <= -1 {
                return;
            }
            self.ctxs[i].conditional_level += 1;
            if matches!(self.ctxs[i].kind, Kind::Try | Kind::Root | Kind::Lambda) {
                return;
            }
            c = self.ctxs[i].parent;
        }
    }

    fn finally_slot(&self, ci: usize) -> Option<usize> {
        if self.ctxs[ci].conditional_level == -1 {
            return None;
        }
        self.ctxs[ci].fin
    }

    fn merge_finally_null_info(&mut self, ci: usize, flow: &Flow) {
        let Some(slot) = self.finally_slot(ci) else {
            return;
        };
        if self.ctxs[ci].conditional_level == 0 {
            self.slots[slot].add_info_from(&flow.unconditional_inits(), false);
        } else {
            self.slots[slot] = self.slots[slot].merged_with(&flow.unconditional_copy());
        }
    }

    pub(super) fn mark_finally_null_status(&mut self, ci: usize, var: Var, status: u32) {
        let Some(slot) = self.finally_slot(ci) else {
            return;
        };
        if self.ctxs[ci].conditional_level == 0 {
            self.slots[slot].mark_null_status(var, status);
        } else {
            let mut n = self.slots[slot].clone();
            n.mark_null_status(var, status);
            self.slots[slot] = self.slots[slot].merged_with(&n);
        }
    }

    fn check_npe(&mut self, e: &SyntaxNode, flow: &mut Flow) -> bool {
        self.check_npe_ttl(e, flow, 0)
    }

    fn check_npe_ttl(&mut self, e: &SyntaxNode, flow: &mut Flow, ttl: i32) -> bool {
        let s = strip(e);
        if s.kind() == CAST_EXPR
            && self
                .nf()
                .and_then(|nf| nf.cast_types.get(&crate::attr::pref(&s)))
                .is_some_and(|t| t.tag & super::nulls::MASK == super::nulls::NONNULL)
        {
            return true;
        }
        if matches!(s.kind(), CONDITIONAL_EXPR | SWITCH_EXPR) {
            let status = self
                .cond_status
                .get(&s.text_range().start())
                .copied()
                .unwrap_or(UNKNOWN);
            if self.opts.null {
                if status & NULL != 0 {
                    self.report(em::NULL_EXPRESSION_REFERENCE, &[], trimmed_range(e));
                } else if status & POTENTIALLY_NULL != 0 {
                    self.report(
                        em::POTENTIAL_NULL_EXPRESSION_REFERENCE,
                        &[],
                        trimmed_range(e),
                    );
                }
            }
            return true;
        }
        if self.nulls_active()
            && let Some(done) = self.null_check_npe(e, ttl)
        {
            return done;
        }
        let Some(local) = self.local_of(e) else {
            return false;
        };
        if local.var.base {
            return false;
        }
        let s = strip(e);
        if s.kind() == THIS_EXPR {
            return false;
        }
        let subject = self.subject(e, Some(&local));
        self.record_using_null_reference(self.cur, &subject, MAY_NULL, flow);
        if !flow.is_definitely_non_null(local.var) {
            self.record_abrupt_exit(self.cur);
        }
        flow.mark_as_compared_equal_to_non_null(local.var);
        self.mark_finally_null_status(self.cur, local.var, NON_NULL);
        true
    }

    fn check_npe_by_unboxing(&mut self, e: &SyntaxNode, flow: &Flow) {
        let s = strip(e);
        if !self.facts.unboxed.contains_key(&self.unbox_key(&s)) {
            return;
        }
        let status = self.null_status(&s, flow);
        if status == NON_NULL {
            return;
        }
        let local = self.local_of(&s).filter(|_| s.kind() == NAME_EXPR);
        let mut subject = self.subject(e, local.as_ref());
        subject.fixed_status = status;
        self.record_unboxing(self.cur, &subject, status, flow);
    }

    fn subject_status(&self, s: &Subject, flow: &Flow) -> u32 {
        match s.var {
            Some(v) => flow.null_status(v),
            None => s.fixed_status,
        }
    }

    fn check_unboxing(&mut self, ci: usize, s: &Subject, flow: &Flow) {
        let status = self.subject_status(s, flow);
        let ty = s.unboxed.clone().unwrap_or_default();
        if status & NULL != 0 {
            if self.opts.null {
                self.report(em::NULL_UNBOXING, &[&ty], s.range);
            }
            return;
        } else if status & POTENTIALLY_NULL != 0 {
            if self.opts.null {
                self.report(em::POTENTIAL_NULL_UNBOXING, &[&ty], s.range);
            }
            return;
        } else if status & NON_NULL != 0 {
            return;
        }
        if let Some(p) = self.ctxs[ci].parent {
            self.record_unboxing(p, s, UNKNOWN, flow);
        }
    }

    fn record_unboxing(&mut self, ci: usize, s: &Subject, status: u32, flow: &Flow) {
        if matches!(self.ctxs[ci].kind, Kind::Loop | Kind::Finally) && status != NULL {
            let info = (self.ctxs[ci].kind == Kind::Loop).then(|| flow.unconditional_copy());
            self.ctxs[ci].nulls.push(NullRec {
                subject: s.clone(),
                check: IN_UNBOXING,
                info,
                mismatch: None,
            });
            return;
        }
        self.check_unboxing(ci, s, flow);
    }

    fn record_null_reference(&mut self, ci: usize, s: &Subject, check: u32, flow: &Flow) {
        if self.ctxs[ci].kind != Kind::Loop {
            return;
        }
        self.ctxs[ci].nulls.push(NullRec {
            subject: s.clone(),
            check,
            info: Some(flow.unconditional_copy()),
            mismatch: None,
        });
    }

    fn record_using_null_reference(&mut self, ci: usize, s: &Subject, check: u32, flow: &mut Flow) {
        let Some(var) = s.var else {
            return;
        };
        if flow.tag() & UNREACHABLE != 0 || flow.is_definitely_unknown(var) {
            return;
        }
        let check = check | (self.ctxs[ci].tag & HIDE_NULL_COMPARISON_WARNING);
        if self.ctxs[ci].kind == Kind::Loop {
            self.loop_record(ci, s, var, check, flow);
        } else if self.ctxs[ci].kind == Kind::Finally {
            self.finally_record(ci, s, var, check, flow);
        } else {
            self.base_record(ci, s, var, check, flow);
        }
    }

    fn base_record(&mut self, ci: usize, s: &Subject, var: Var, check: u32, flow: &mut Flow) {
        let hide = check & HIDE_NULL_COMPARISON_WARNING != 0;
        let c = check & !HIDE_NULL_COMPARISON_WARNING_MASK;
        let mut fall = false;
        if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NULL
            || c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL
        {
            if flow.is_definitely_non_null(var) {
                if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL {
                    if !hide {
                        self.null_report(em::REDUNDANT_CHECK_ON_NON_NULL, s);
                    }
                    flow.when_false_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                } else {
                    self.null_report(em::NON_NULL_COMPARED_TO_NULL, s);
                    flow.when_true_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                }
                return;
            } else if flow.cannot_be_definitely_null_or_non_null(var) {
                return;
            }
            fall = true;
        }
        if fall
            || matches!(
                c,
                x if x == CAN_ONLY_NULL | IN_COMPARISON_NULL
                    || x == CAN_ONLY_NULL | IN_COMPARISON_NON_NULL
                    || x == CAN_ONLY_NULL | IN_ASSIGNMENT
                    || x == CAN_ONLY_NULL | IN_INSTANCEOF
            )
        {
            let unboxing = c & CHECK_MASK == CAN_ONLY_NULL && s.unboxed.is_some();
            if flow.is_definitely_null(var) {
                match c & CONTEXT_MASK {
                    IN_COMPARISON_NULL => {
                        if unboxing {
                            self.null_report(em::NULL_LOCAL, s);
                            return;
                        }
                        if !hide {
                            self.null_report(em::REDUNDANT_CHECK_ON_NULL, s);
                        }
                        flow.when_false_mut()
                            .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                        return;
                    }
                    IN_COMPARISON_NON_NULL => {
                        if unboxing {
                            self.null_report(em::NULL_LOCAL, s);
                            return;
                        }
                        self.null_report(em::NULL_COMPARED_TO_NON_NULL, s);
                        flow.when_true_mut()
                            .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                        return;
                    }
                    IN_ASSIGNMENT => {
                        self.null_report(em::REDUNDANT_NULL_ASSIGNMENT, s);
                        return;
                    }
                    IN_INSTANCEOF => {
                        self.null_report(em::NULL_INSTANCEOF, s);
                        return;
                    }
                    _ => {}
                }
            } else if flow.is_potentially_null(var) {
                if matches!(
                    c & CONTEXT_MASK,
                    IN_COMPARISON_NULL | IN_COMPARISON_NON_NULL
                ) && unboxing
                {
                    self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                    return;
                }
            } else if flow.cannot_be_definitely_null_or_non_null(var) {
                return;
            }
        } else if c == MAY_NULL {
            if flow.is_definitely_null(var) {
                self.null_report(em::NULL_LOCAL, s);
                return;
            }
            if flow.is_potentially_null(var) {
                self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                return;
            }
        }
        if let Some(p) = self.ctxs[ci].parent {
            self.record_using_null_reference(p, s, check, flow);
        }
    }

    fn loop_record(&mut self, ci: usize, s: &Subject, var: Var, check: u32, flow: &mut Flow) {
        let hide = self.ctxs[ci].tag & HIDE_NULL_COMPARISON_WARNING != 0;
        let c = check & !HIDE_NULL_COMPARISON_WARNING_MASK;
        if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NULL
            || c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL
        {
            if flow.is_definitely_non_null(var) {
                if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL {
                    if !hide {
                        self.null_report(em::REDUNDANT_CHECK_ON_NON_NULL, s);
                    }
                    flow.when_false_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                } else {
                    self.null_report(em::NON_NULL_COMPARED_TO_NULL, s);
                    flow.when_true_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                }
            } else if flow.is_definitely_null(var) {
                if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NULL {
                    if !hide {
                        self.null_report(em::REDUNDANT_CHECK_ON_NULL, s);
                    }
                    flow.when_false_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                } else {
                    self.null_report(em::NULL_COMPARED_TO_NON_NULL, s);
                    flow.when_true_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                }
            } else if self.ctxs[ci].upstream.is_definitely_non_null(var)
                && !flow.is_potentially_null(var)
                && !flow.is_potentially_unknown(var)
            {
                self.record_null_reference(ci, s, check, flow);
                flow.mark_as_definitely_non_null(var);
            } else if flow.cannot_be_definitely_null_or_non_null(var) {
            } else if flow.is_potentially_non_null(var) {
                let ch =
                    CAN_ONLY_NON_NULL | check & (CONTEXT_MASK | HIDE_NULL_COMPARISON_WARNING_MASK);
                self.record_null_reference(ci, s, ch, flow);
            } else if flow.is_potentially_null(var) {
                let ch = CAN_ONLY_NULL | check & (CONTEXT_MASK | HIDE_NULL_COMPARISON_WARNING_MASK);
                self.record_null_reference(ci, s, ch, flow);
            } else {
                self.record_null_reference(ci, s, check, flow);
            }
            return;
        }
        if c == CAN_ONLY_NULL | IN_COMPARISON_NULL
            || c == CAN_ONLY_NULL | IN_COMPARISON_NON_NULL
            || c == CAN_ONLY_NULL | IN_ASSIGNMENT
            || c == CAN_ONLY_NULL | IN_INSTANCEOF
        {
            if flow.is_potentially_non_null(var)
                || flow.is_potentially_unknown(var)
                || flow.is_protected_non_null(var)
            {
                return;
            }
            let unboxing = c & CHECK_MASK == CAN_ONLY_NULL && s.unboxed.is_some();
            if flow.is_definitely_null(var) {
                match c & CONTEXT_MASK {
                    IN_COMPARISON_NULL => {
                        if unboxing {
                            self.null_report(em::NULL_LOCAL, s);
                            return;
                        }
                        if !hide {
                            self.null_report(em::REDUNDANT_CHECK_ON_NULL, s);
                        }
                        flow.when_false_mut()
                            .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                        return;
                    }
                    IN_COMPARISON_NON_NULL => {
                        if unboxing {
                            self.null_report(em::NULL_LOCAL, s);
                            return;
                        }
                        self.null_report(em::NULL_COMPARED_TO_NON_NULL, s);
                        flow.when_true_mut()
                            .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                        return;
                    }
                    IN_ASSIGNMENT => {
                        self.null_report(em::REDUNDANT_NULL_ASSIGNMENT, s);
                        return;
                    }
                    IN_INSTANCEOF => {
                        self.null_report(em::NULL_INSTANCEOF, s);
                        return;
                    }
                    _ => {}
                }
            } else if flow.is_potentially_null(var)
                && matches!(
                    c & CONTEXT_MASK,
                    IN_COMPARISON_NULL | IN_COMPARISON_NON_NULL
                )
                && unboxing
            {
                self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                return;
            }
            self.record_null_reference(ci, s, check, flow);
            return;
        }
        if c == MAY_NULL {
            if flow.is_definitely_non_null(var) {
                return;
            }
            if flow.is_definitely_null(var) {
                self.null_report(em::NULL_LOCAL, s);
                return;
            }
            if flow.is_potentially_null(var) {
                self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                return;
            }
            self.record_null_reference(ci, s, check, flow);
        }
    }

    fn finally_record(&mut self, ci: usize, s: &Subject, var: Var, check: u32, flow: &mut Flow) {
        let hide = check & HIDE_NULL_COMPARISON_WARNING != 0;
        let c = check & !HIDE_NULL_COMPARISON_WARNING_MASK;
        let null_kinds = c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NULL
            || c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL
            || c == CAN_ONLY_NULL | IN_COMPARISON_NULL
            || c == CAN_ONLY_NULL | IN_COMPARISON_NON_NULL
            || c == CAN_ONLY_NULL | IN_ASSIGNMENT
            || c == CAN_ONLY_NULL | IN_INSTANCEOF;
        let unboxing = c & CHECK_MASK == CAN_ONLY_NULL && s.unboxed.is_some();
        if self.ctxs[ci].tag & DEFER_NULL_DIAGNOSTIC != 0 {
            if null_kinds {
                if flow.cannot_be_null(var) {
                    if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL {
                        if !hide {
                            self.null_report(em::REDUNDANT_CHECK_ON_NON_NULL, s);
                        }
                        flow.when_false_mut()
                            .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                    } else if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NULL {
                        self.null_report(em::NON_NULL_COMPARED_TO_NULL, s);
                        flow.when_true_mut()
                            .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                    }
                    return;
                }
                if flow.can_only_be_null(var) {
                    if self.definitely_null_report(s, c, hide, unboxing, flow) {
                        return;
                    }
                } else if flow.is_potentially_null(var)
                    && matches!(
                        c & CONTEXT_MASK,
                        IN_COMPARISON_NULL | IN_COMPARISON_NON_NULL
                    )
                    && unboxing
                {
                    self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                    return;
                }
            } else if c == MAY_NULL {
                if flow.cannot_be_null(var) {
                    return;
                }
                if flow.can_only_be_null(var) {
                    self.null_report(em::NULL_LOCAL, s);
                    return;
                }
            }
        } else {
            let mut fall = null_kinds && c & CHECK_MASK != CAN_ONLY_NULL_NON_NULL;
            if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NULL
                || c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL
            {
                if flow.is_definitely_non_null(var) {
                    if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL {
                        if !hide {
                            self.null_report(em::REDUNDANT_CHECK_ON_NON_NULL, s);
                        }
                        flow.when_false_mut()
                            .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                    } else {
                        self.null_report(em::NON_NULL_COMPARED_TO_NULL, s);
                        flow.when_true_mut()
                            .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                    }
                    return;
                }
                fall = true;
            }
            if fall {
                if flow.is_definitely_null(var) {
                    if self.definitely_null_report(s, c, hide, unboxing, flow) {
                        return;
                    }
                } else if flow.is_potentially_null(var)
                    && matches!(
                        c & CONTEXT_MASK,
                        IN_COMPARISON_NULL | IN_COMPARISON_NON_NULL
                    )
                    && unboxing
                {
                    self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                    return;
                }
            } else if c == MAY_NULL {
                if flow.is_definitely_null(var) {
                    self.null_report(em::NULL_LOCAL, s);
                    return;
                }
                if flow.is_potentially_null(var) {
                    self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                    return;
                }
                if flow.is_definitely_non_null(var) {
                    return;
                }
            }
        }
        self.ctxs[ci].nulls.push(NullRec {
            subject: s.clone(),
            check,
            info: None,
            mismatch: None,
        });
    }

    fn definitely_null_report(
        &mut self,
        s: &Subject,
        c: u32,
        hide: bool,
        unboxing: bool,
        flow: &mut Flow,
    ) -> bool {
        match c & CONTEXT_MASK {
            IN_COMPARISON_NULL => {
                if unboxing {
                    self.null_report(em::NULL_LOCAL, s);
                    return true;
                }
                if !hide {
                    self.null_report(em::REDUNDANT_CHECK_ON_NULL, s);
                }
                flow.when_false_mut()
                    .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                true
            }
            IN_COMPARISON_NON_NULL => {
                if unboxing {
                    self.null_report(em::NULL_LOCAL, s);
                    return true;
                }
                self.null_report(em::NULL_COMPARED_TO_NON_NULL, s);
                flow.when_true_mut()
                    .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                true
            }
            IN_ASSIGNMENT => {
                self.null_report(em::REDUNDANT_NULL_ASSIGNMENT, s);
                true
            }
            IN_INSTANCEOF => {
                self.null_report(em::NULL_INSTANCEOF, s);
                true
            }
            _ => false,
        }
    }

    fn complain_on_deferred_finally(&mut self, ci: usize, info: &Ufi) {
        let nulls = std::mem::take(&mut self.ctxs[ci].nulls);
        let defer = self.ctxs[ci].tag & DEFER_NULL_DIAGNOSTIC != 0;
        let parent = self.ctxs[ci].parent;
        for rec in nulls {
            let s = &rec.subject;
            let mut flow = Flow::U(info.clone());
            let check = rec.check;
            let c = check & !HIDE_NULL_COMPARISON_WARNING_MASK;
            if c == IN_UNBOXING {
                self.check_unboxing(ci, s, &flow);
                continue;
            }
            let Some(var) = s.var else {
                continue;
            };
            if c == ASSIGN_TO_NONNULL {
                if let Some(mm) = &rec.mismatch {
                    self.deferred_mismatch(mm, flow.null_status(var), defer, parent, &flow);
                }
                continue;
            }
            if defer {
                if let Some(p) = parent {
                    self.record_using_null_reference(p, s, check, &mut flow);
                }
                continue;
            }
            let hide = check & HIDE_NULL_COMPARISON_WARNING != 0;
            let unboxing = c & CHECK_MASK == CAN_ONLY_NULL && s.unboxed.is_some();
            let both = c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NULL
                || c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL;
            let null_kind = c == CAN_ONLY_NULL | IN_COMPARISON_NULL
                || c == CAN_ONLY_NULL | IN_COMPARISON_NON_NULL
                || c == CAN_ONLY_NULL | IN_ASSIGNMENT
                || c == CAN_ONLY_NULL | IN_INSTANCEOF;
            if both && flow.is_definitely_non_null(var) {
                if c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL {
                    if !hide {
                        self.null_report(em::REDUNDANT_CHECK_ON_NON_NULL, s);
                    }
                } else {
                    self.null_report(em::NON_NULL_COMPARED_TO_NULL, s);
                }
                continue;
            }
            if both || null_kind {
                if flow.is_definitely_null(var) {
                    self.definitely_null_report(s, c, hide, unboxing, &mut flow);
                    continue;
                }
                if flow.is_potentially_null(var)
                    && matches!(
                        c & CONTEXT_MASK,
                        IN_COMPARISON_NULL | IN_COMPARISON_NON_NULL
                    )
                    && unboxing
                {
                    self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                }
                continue;
            }
            if c == MAY_NULL {
                if flow.is_definitely_null(var) {
                    self.null_report(em::NULL_LOCAL, s);
                } else if flow.is_potentially_null(var) {
                    self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                }
            }
        }
    }

    fn complain_on_deferred_null_checks(&mut self, ci: usize, caller: &Ufi, update_breaks: bool) {
        let inner = std::mem::take(&mut self.ctxs[ci].inner_loops);
        for (i, info) in inner {
            let up = self.ctxs[i].upstream.clone();
            self.ctxs[ci].upstream.add_potential_null_info_from(&up);
            self.ctxs[ci].upstream.add_potential_null_info_from(&info);
        }
        let upstream_copy = self.ctxs[ci].upstream.clone();
        self.ctxs[ci].upstream.add_potential_null_info_from(caller);
        let incoming = self.ctxs[ci].upstream.clone();
        let defer = self.ctxs[ci].tag & DEFER_NULL_DIAGNOSTIC != 0;
        let parent = self.ctxs[ci].parent;
        let nulls = std::mem::take(&mut self.ctxs[ci].nulls);
        for rec in nulls {
            let s = &rec.subject;
            let mut flow = match &rec.info {
                Some(info) => {
                    let mut f = incoming.clone();
                    f.add_info_from(info, false);
                    Flow::U(f)
                }
                None => Flow::U(incoming.clone()),
            };
            let check = rec.check;
            let hide = check & HIDE_NULL_COMPARISON_WARNING != 0;
            let c = check & !HIDE_NULL_COMPARISON_WARNING_MASK;
            if c == IN_UNBOXING {
                self.check_unboxing(ci, s, &flow);
                continue;
            }
            let Some(var) = s.var else {
                continue;
            };
            if c == ASSIGN_TO_NONNULL {
                if let Some(mm) = &rec.mismatch {
                    self.deferred_mismatch(mm, flow.null_status(var), defer, parent, &flow);
                }
                continue;
            }
            let unboxing = c & CHECK_MASK & !HIDE_NULL_COMPARISON_WARNING_MASK == CAN_ONLY_NULL
                && s.unboxed.is_some();
            let mut handled = false;
            let is_non_null_kind = c == CAN_ONLY_NON_NULL | IN_COMPARISON_NULL
                || c == CAN_ONLY_NON_NULL | IN_COMPARISON_NON_NULL;
            let is_both = c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NULL
                || c == CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL;
            let is_null_kind = c == CAN_ONLY_NULL | IN_COMPARISON_NULL
                || c == CAN_ONLY_NULL | IN_COMPARISON_NON_NULL
                || c == CAN_ONLY_NULL | IN_ASSIGNMENT
                || c == CAN_ONLY_NULL | IN_INSTANCEOF;
            if (defer && (is_non_null_kind || is_both)) || (!defer && is_both) {
                if flow.is_definitely_non_null(var) {
                    if c & IN_COMPARISON_NON_NULL == IN_COMPARISON_NON_NULL
                        && c & CONTEXT_MASK == IN_COMPARISON_NON_NULL
                    {
                        if !hide {
                            self.null_report(em::REDUNDANT_CHECK_ON_NON_NULL, s);
                        }
                    } else {
                        self.null_report(em::NON_NULL_COMPARED_TO_NULL, s);
                    }
                    continue;
                }
                if defer && is_both && flow.is_definitely_null(var) {
                    if c & CONTEXT_MASK == IN_COMPARISON_NULL {
                        if !hide {
                            self.null_report(em::REDUNDANT_CHECK_ON_NULL, s);
                        }
                    } else {
                        self.null_report(em::NULL_COMPARED_TO_NON_NULL, s);
                    }
                    continue;
                }
                if defer {
                    handled = true;
                }
            }
            if !handled && (is_null_kind || (!defer && is_both)) {
                if flow.is_definitely_null(var) {
                    match c & CONTEXT_MASK {
                        IN_COMPARISON_NULL => {
                            if unboxing {
                                self.null_report(em::NULL_LOCAL, s);
                            } else if !hide {
                                self.null_report(em::REDUNDANT_CHECK_ON_NULL, s);
                            }
                            continue;
                        }
                        IN_COMPARISON_NON_NULL => {
                            if unboxing {
                                self.null_report(em::NULL_LOCAL, s);
                            } else {
                                self.null_report(em::NULL_COMPARED_TO_NON_NULL, s);
                            }
                            continue;
                        }
                        IN_ASSIGNMENT => {
                            self.null_report(em::REDUNDANT_NULL_ASSIGNMENT, s);
                            continue;
                        }
                        IN_INSTANCEOF => {
                            self.null_report(em::NULL_INSTANCEOF, s);
                            continue;
                        }
                        _ => {}
                    }
                } else if flow.is_potentially_null(var)
                    && matches!(
                        c & CONTEXT_MASK,
                        IN_COMPARISON_NULL | IN_COMPARISON_NON_NULL
                    )
                    && unboxing
                {
                    self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                    continue;
                }
            } else if c == MAY_NULL {
                if flow.is_definitely_null(var) {
                    self.null_report(em::NULL_LOCAL, s);
                    continue;
                }
                if !defer && flow.is_potentially_null(var) {
                    self.null_report(em::POTENTIAL_NULL_LOCAL, s);
                    continue;
                }
            }
            if defer
                && !(c == MAY_NULL && upstream_copy.is_definitely_non_null(var))
                && let Some(p) = parent
            {
                self.record_using_null_reference(p, s, check, &mut flow);
            }
        }
        if !self.ctxs[ci].resource_exits.is_empty() {
            self.rl_deferred_exits(ci, &incoming, defer);
        }
        if update_breaks {
            let targets = self.ctxs[ci].break_targets.clone();
            self.ctxs[ci]
                .inits_on_break
                .add_potential_null_info_from(&incoming);
            self.ctxs[ci]
                .inits_on_break
                .accept_incoming_nullness_from(&incoming);
            for t in targets {
                self.ctxs[t]
                    .inits_on_break
                    .add_potential_null_info_from(&incoming);
                self.ctxs[t]
                    .inits_on_break
                    .accept_incoming_nullness_from(&incoming);
            }
        }
    }

    fn children(&mut self, node: &SyntaxNode, mut flow: Flow) -> Flow {
        for child in node.children() {
            if ast::Expr::can_cast(child.kind()) || child.kind() == ARG_LIST {
                flow = self.expr(&child, flow);
            }
        }
        flow
    }

    fn arguments(&mut self, node: &SyntaxNode, mut flow: Flow) -> Flow {
        let kinds = if node.kind() == METHOD_CALL {
            self.facts.asserts.get(&crate::attr::pref(node)).cloned()
        } else {
            None
        };
        let pass = self.rl_on()
            && match node.kind() {
                METHOD_CALL => flow.reach_mode() == REACHABLE,
                NEW_EXPR => !self.rl_wrapper(node),
                _ => false,
            };
        if let Some(args) = node.children().find(|c| c.kind() == ARG_LIST) {
            for (i, a) in args
                .children()
                .filter(|c| ast::Expr::can_cast(c.kind()))
                .enumerate()
            {
                self.check_npe_by_unboxing(&a, &flow);
                let kind = kinds
                    .as_ref()
                    .and_then(|k| k.get(i).copied())
                    .unwrap_or(AssertKind::None);
                flow = match kind {
                    AssertKind::True => self.boolean_assertion(&a, flow, true),
                    AssertKind::False => self.boolean_assertion(&a, flow, false),
                    AssertKind::NonNull => self.null_assertion(&a, flow, false),
                    AssertKind::Null => self.null_assertion(&a, flow, true),
                    AssertKind::ArgNonNullIfTrue
                    | AssertKind::ArgNonNullIfTrueNegatable
                    | AssertKind::ArgNullIfTrue => {
                        let local = self.local_of(&a);
                        let out = Flow::U(self.expr(&a, flow).unconditional_inits());
                        match local {
                            Some(l) => {
                                let (non_null, negatable) = match kind {
                                    AssertKind::ArgNonNullIfTrue => (true, false),
                                    AssertKind::ArgNonNullIfTrueNegatable => (true, true),
                                    _ => (false, true),
                                };
                                self.bool_updates
                                    .insert(crate::attr::pref(node), (l.var, non_null, negatable));
                                self.set_unreachable(out, l.var, kind)
                            }
                            None => out,
                        }
                    }
                    AssertKind::None => Flow::U(self.expr(&a, flow).unconditional_inits()),
                };
                if pass {
                    flow = self.rl_passed_to_invocation(node, &a, i, flow);
                }
            }
        }
        if self.nulls_active() {
            self.analyse_arguments(node, &flow);
        }
        flow
    }

    fn set_unreachable(&mut self, flow: Flow, var: Var, kind: AssertKind) -> Flow {
        if flow.tag() & UNREACHABLE != 0 {
            return flow;
        }
        let null = flow.is_definitely_null(var);
        let non_null = flow.is_definitely_non_null(var);
        match kind {
            AssertKind::ArgNonNullIfTrue => {
                if null {
                    let mut f = Flow::conditional(flow.clone(), flow);
                    f.when_true_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                    return f;
                }
                flow
            }
            AssertKind::ArgNullIfTrue => {
                let mut f = Flow::conditional(flow.clone(), flow);
                if null {
                    f.when_false_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                } else if non_null {
                    f.when_true_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                }
                f
            }
            AssertKind::ArgNonNullIfTrueNegatable => {
                let mut f = Flow::conditional(flow.clone(), flow);
                if null {
                    f.when_true_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                } else if non_null {
                    f.when_false_mut()
                        .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
                }
                f
            }
            _ => flow,
        }
    }

    fn update_on_bool(&mut self, cond: &SyntaxNode, flow: &mut Flow, result: bool) {
        let c = strip(cond);
        match c.kind() {
            PREFIX_EXPR => {
                if let Some(p) = ast::PrefixExpr::cast(c.clone())
                    && p.op() == Some(BANG)
                    && let Some(o) = p.operand()
                {
                    self.update_on_bool(o.syntax(), flow, !result);
                }
            }
            METHOD_CALL => {
                if let Some(&(var, non_null_if_true, negatable)) =
                    self.bool_updates.get(&crate::attr::pref(&c))
                    && (result || negatable)
                {
                    if result == non_null_if_true {
                        flow.mark_as_definitely_non_null(var);
                    } else {
                        flow.mark_as_definitely_null(var);
                    }
                }
            }
            _ => {}
        }
    }

    fn boolean_assertion(&mut self, arg: &SyntaxNode, flow: Flow, pass_on_true: bool) -> Flow {
        let opt = self.optimized(arg);
        let ci = self.cur;
        let saved = self.ctxs[ci].tag;
        self.ctxs[ci].tag |= HIDE_NULL_COMPARISON_WARNING;
        if !pass_on_true {
            self.ctxs[ci].tag |= INSIDE_NEGATION;
        }
        let cond = self.expr(arg, flow.clone());
        if self.syn_fields() {
            self.extend_checked_fields(ci, 2);
        }
        self.ctxs[ci].tag = saved;
        let (pass, mut fail) = if pass_on_true {
            (
                cond.inits_when_true().unconditional_inits(),
                cond.inits_when_false(),
            )
        } else {
            (
                cond.inits_when_false().unconditional_inits(),
                cond.inits_when_true(),
            )
        };
        let passing = opt == Some(pass_on_true);
        let failing = opt == Some(!pass_on_true);
        if passing {
            fail.set_reach_mode(UNREACHABLE_OR_DEAD);
        }
        if failing {
            return flow;
        }
        let mut out = flow
            .unconditional_inits()
            .merged_with(&fail.null_info_less_unconditional_copy());
        let mut pass = pass;
        pass.discard_initialization_info();
        out.add_info_from(&pass, true);
        Flow::U(out)
    }

    fn null_assertion(&mut self, arg: &SyntaxNode, flow: Flow, expect_null: bool) -> Flow {
        let status = self.null_status(arg, &flow);
        let will_fail = status == if expect_null { NON_NULL } else { NULL };
        let mut out = Flow::U(self.expr(arg, flow).unconditional_inits());
        if let Some(l) = self.local_of(arg) {
            if expect_null {
                out.mark_as_definitely_null(l.var);
            } else {
                out.mark_as_definitely_non_null(l.var);
            }
        } else if !expect_null && self.syn_fields() && self.is_reference_field(arg) {
            self.record_checked_reference(self.cur, arg, 3, NON_NULL);
        }
        if will_fail {
            out.set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
        }
        out
    }

    pub(crate) fn expr(&mut self, node: &SyntaxNode, flow: Flow) -> Flow {
        self.note_dead(node, &flow);
        match node.kind() {
            PAREN_EXPR => match expr_child(node) {
                Some(e) => self.expr(&e, flow),
                None => flow,
            },
            NAME_EXPR | LITERAL | THIS_EXPR | CLASS_LITERAL => flow,
            FIELD_ACCESS => {
                let Some(recv) = expr_child(node) else {
                    return flow;
                };
                let mut flow = Flow::U(self.expr(&recv, flow).unconditional_inits());
                self.rl_field_receiver_acquisition(&recv, &mut flow);
                if !self.facts.static_fields.contains(&crate::attr::pref(node)) {
                    self.check_npe_ttl(&recv, &mut flow, 1);
                }
                flow
            }
            METHOD_CALL => {
                let recv = ast::MethodCall::cast(node.clone()).and_then(|m| m.receiver());
                let mut flow = flow;
                if let Some(r) = &recv {
                    flow = Flow::U(self.expr(r.syntax(), flow).unconditional_inits());
                    let is_static = self.facts.static_calls.contains(&crate::attr::pref(node));
                    if !is_static {
                        let ttl = if node.parent().is_some_and(|p| p.kind() == EXPR_STMT) {
                            3
                        } else {
                            2
                        };
                        self.check_npe_ttl(r.syntax(), &mut flow, ttl);
                    }
                }
                let analyse_resources = self.opts.leak && flow.reach_mode() == REACHABLE;
                let resources = self.rl_on() && flow.reach_mode() == REACHABLE;
                if resources {
                    self.rl_call_closes(node, recv.as_ref().map(|r| r.syntax()), &mut flow);
                }
                let mut flow = self.arguments(node, flow);
                if let Some(r) = self.facts.raises.get(&crate::attr::pref(node)).cloned() {
                    self.raise(&r, &flow);
                }
                if resources {
                    if self.rl_any_closeable(node) {
                        flow = self.rl_acquisition(node, flow);
                    }
                    if !self.rl_is_fluent(node)
                        && let Some(r) = &recv
                    {
                        self.rl_clean_up_unassigned(r.syntax(), &flow);
                    }
                }
                if analyse_resources
                    && let Some((missing, referencing)) = self
                        .facts
                        .calls
                        .get(&crate::attr::pref(node))
                        .and_then(|c| c.fluent_missing)
                {
                    self.indirect.borrow_mut().push((
                        missing,
                        referencing,
                        crate::attr::pref(node),
                    ));
                }
                self.record_abrupt_exit(self.cur);
                if self.syn_fields() {
                    self.expire_checked_fields(self.cur);
                }
                flow
            }
            ARRAY_CREATION_EXPR => {
                let Some(a) = ast::ArrayCreationExpr::cast(node.clone()) else {
                    return flow;
                };
                let mut flow = flow;
                for d in a.dim_exprs() {
                    if let Some(e) = d.expr() {
                        flow = self.expr(e.syntax(), flow);
                        self.check_npe_by_unboxing(e.syntax(), &flow);
                    }
                }
                self.record_abrupt_exit(self.cur);
                match a.initializer() {
                    Some(i) => self.expr(i.syntax(), flow),
                    None => flow,
                }
            }
            NEW_EXPR => {
                let mut flow = flow;
                if let Some(outer) = ast::NewExpr::cast(node.clone()).and_then(|n| n.outer()) {
                    flow = self.expr(outer.syntax(), flow);
                }
                let mut flow = self.arguments(node, flow);
                if let Some(body) = node.children().find(|c| c.kind() == CLASS_BODY) {
                    self.local_type(&body, &flow);
                }
                if let Some(r) = self.facts.raises.get(&crate::attr::pref(node)).cloned() {
                    self.raise(&r, &flow);
                }
                if self.rl_on() && self.rl_any_closeable(node) {
                    self.rl_allocation(node, &mut flow);
                }
                self.record_abrupt_exit(self.cur);
                flow
            }
            ARRAY_ACCESS => {
                let a = ast::ArrayAccess::cast(node.clone());
                let mut flow = flow;
                if let Some(arr) = a.as_ref().and_then(|a| a.array()) {
                    flow = Flow::U(self.expr(arr.syntax(), flow).unconditional_inits());
                    self.check_npe_ttl(arr.syntax(), &mut flow, 1);
                }
                if let Some(idx) = a.and_then(|a| a.index()) {
                    flow = Flow::U(self.expr(idx.syntax(), flow).unconditional_inits());
                    self.check_npe_by_unboxing(idx.syntax(), &flow);
                }
                self.record_abrupt_exit(self.cur);
                flow
            }
            CAST_EXPR => {
                let Some(inner) = cast_operand(node) else {
                    return flow;
                };
                self.check_cast_null(node);
                let out = Flow::U(self.expr(&inner, flow.clone()).unconditional_inits());
                if self.type_use()
                    && strip(&inner).kind() == METHOD_REF
                    && let Some(target) = self
                        .nf()
                        .and_then(|nf| nf.cast_types.get(&crate::attr::pref(&strip(&inner))))
                        .cloned()
                    && !super::nulls::mentions_other(&target)
                {
                    self.method_ref_checks_in(&inner, &target);
                }
                if ast::CastExpr::cast(node.clone())
                    .and_then(|c| c.ty())
                    .is_some_and(|t| t.syntax().kind() == PRIMITIVE_TYPE)
                {
                    self.check_npe_by_unboxing(&inner, &flow);
                }
                self.record_abrupt_exit(self.cur);
                out
            }
            PREFIX_EXPR => self.prefix(node, flow),
            POSTFIX_EXPR => {
                let Some(target) = expr_child(node) else {
                    return flow;
                };
                self.compound_target(&target, flow)
            }
            BINARY_EXPR => self.binary(node, flow),
            INSTANCEOF_EXPR => {
                self.instanceof_null_annotations(node);
                self.instanceof(node, flow)
            }
            CONDITIONAL_EXPR => self.conditional(node, flow),
            ASSIGN_EXPR => self.assign(node, flow),
            LAMBDA_EXPR => {
                let Some(l) = ast::LambdaExpr::cast(node.clone()) else {
                    return flow;
                };
                let saved_cur = self.cur;
                let saved_ret = self.ret_type.take();
                if self.nulls_active() {
                    self.ret_type = self
                        .facts
                        .nulls
                        .as_ref()
                        .and_then(|n| n.lambda_returns.get(&crate::attr::pref(node)))
                        .cloned();
                }
                let ci = self.push_ctx(Kind::Lambda, &flow);
                self.ctxs[ci].tag &= !(DEFER_NULL_DIAGNOSTIC | PREEMPT_NULL_DIAGNOSTIC);
                self.ctxs[ci].conditional_level = -1;
                self.cur = ci;
                let mut lambda_flow = Flow::U(flow.unconditional_copy());
                let prev = self.rl_push_scope(true, true, None);
                for p in l.parameters() {
                    self.declare_parameter(p.syntax(), &mut lambda_flow);
                }
                if let Some(b) = l.body_block() {
                    self.block(&b, lambda_flow);
                } else if let Some(e) = l.body_expr() {
                    let f = self.expr(e.syntax(), lambda_flow);
                    self.check_npe_by_unboxing(e.syntax(), &f);
                    if self.nulls_active() && f.reach_mode() == REACHABLE {
                        self.check_lambda_expression(e.syntax(), &f);
                    }
                    if self.rl_on() && f.reach_mode() == REACHABLE {
                        self.rl_return_expression(e.syntax(), f);
                    }
                }
                self.rl_pop_scope(prev);
                self.cur = saved_cur;
                self.ret_type = saved_ret;
                flow
            }
            SWITCH_EXPR => {
                let Some(sw) = ast::SwitchExpr::cast(node.clone()) else {
                    return flow;
                };
                let out = self.switch(sw.selector(), sw.block(), flow, true);
                let results = sw
                    .block()
                    .map(|b| switch_results(b.syntax()))
                    .unwrap_or_default();
                let mut status = UNKNOWN;
                if let Some(first) = results.first() {
                    let mut combined = self.null_status(first, &out);
                    let mut identical = true;
                    for r in &results {
                        status = self.null_status(r, &out);
                        identical &= combined == status;
                        combined |= status;
                    }
                    if !identical {
                        let c = compute_null_status(0, combined);
                        status = if c > 0 { c } else { UNKNOWN };
                    }
                }
                self.cond_status.insert(node.text_range().start(), status);
                out
            }
            CLASS_BODY => {
                self.local_type(node, &flow);
                flow
            }
            ARRAY_INITIALIZER if self.rl_on() || self.type_use() => {
                let elements = self.initializer_elements(node);
                let mut flow = flow;
                for child in node.children() {
                    if ast::Expr::can_cast(child.kind()) {
                        flow = Flow::U(self.expr(&child, flow).unconditional_inits());
                        if self.rl_on() && self.rl_any_closeable(&child) {
                            flow = self.rl_passed_to_outside(&child, flow, false);
                        }
                        if let Some(required) = &elements {
                            self.check_against(required, &child, &flow);
                        }
                    } else if child.kind() == ARRAY_INITIALIZER {
                        flow = self.expr(&child, flow);
                    }
                }
                flow
            }
            METHOD_REF => {
                let mut flow = self.children(node, flow);
                if self.rl_on()
                    && let Some(m) = ast::MethodRef::cast(node.clone())
                    && m.name().is_some_and(|n| n.text() == "close")
                    && let Some(q) = m.qualifier()
                {
                    self.rl_method_ref_close(q.syntax(), &mut flow);
                }
                let receiver = node.children().find(|n| ast::Expr::can_cast(n.kind()));
                if let Some(receiver) = receiver {
                    self.check_npe(&receiver, &mut flow);
                }
                flow
            }
            _ => self.children(node, flow),
        }
    }

    fn prefix(&mut self, node: &SyntaxNode, flow: Flow) -> Flow {
        let Some(p) = ast::PrefixExpr::cast(node.clone()) else {
            return flow;
        };
        let Some(operand) = p.operand() else {
            return flow;
        };
        let operand = operand.syntax().clone();
        match p.op() {
            Some(BANG) => {
                let ci = self.cur;
                self.ctxs[ci].tag ^= INSIDE_NEGATION;
                let out = self.expr(&operand, flow).into_negated_condition();
                self.ctxs[ci].tag ^= INSIDE_NEGATION;
                out
            }
            Some(PLUS2 | MINUS2) => self.compound_target(&operand, flow),
            _ => {
                let mut out = self.expr(&operand, flow);
                if self
                    .facts
                    .unboxed
                    .contains_key(&crate::attr::pref(&strip(&operand)))
                {
                    self.check_npe(&operand, &mut out);
                }
                out
            }
        }
    }

    fn note_dead_compound(&mut self, target: &SyntaxNode, flow: &Flow) {
        if flow.tag() & UNREACHABLE_OR_DEAD != 0 && target.kind() == NAME_EXPR {
            self.dead_compounds.push(crate::attr::pref(target));
        }
    }

    fn compound_target(&mut self, target: &SyntaxNode, flow: Flow) -> Flow {
        let t = strip(target);
        self.note_dead_compound(&t, &flow);
        let mut flow = flow;
        match t.kind() {
            NAME_EXPR => {
                if self.facts.unboxed.contains_key(&crate::attr::pref(&t)) {
                    self.check_npe(&t, &mut flow);
                }
            }
            _ => flow = self.expr(&t, flow),
        }
        if let Some(l) = self.local_of(&t)
            && !l.var.base
        {
            flow.mark_as_definitely_assigned(l.var);
        }
        flow
    }

    fn binary(&mut self, node: &SyntaxNode, flow: Flow) -> Flow {
        let Some(b) = ast::BinaryExpr::cast(node.clone()) else {
            return flow;
        };
        let (Some(lhs), Some(rhs)) = (b.lhs(), b.rhs()) else {
            return self.children(node, flow);
        };
        let lhs = lhs.syntax().clone();
        let rhs = rhs.syntax().clone();
        if self.opts.comparing_identical {
            self.comparing_identical(node, &lhs, &rhs, b.op());
        }
        match b.op() {
            Some(AMP2) => self.and_and(&lhs, &rhs, flow),
            Some(PIPE2) => self.or_or(&lhs, &rhs, flow),
            Some(EQ2 | NEQ) => self.equal(node, &lhs, &rhs, b.op() == Some(EQ2), flow),
            _ => {
                let string = self.is_string_concat(node);
                let expire = !string && b.op() != Some(AMP) && self.syn_fields();
                let mut flow = Flow::U(self.expr(&lhs, flow).unconditional_inits());
                if !string {
                    self.check_npe(&lhs, &mut flow);
                }
                if expire {
                    self.expire_checked_fields(self.cur);
                }
                let mut flow = Flow::U(self.expr(&rhs, flow).unconditional_inits());
                if !string {
                    self.check_npe(&rhs, &mut flow);
                }
                if expire {
                    self.expire_checked_fields(self.cur);
                }
                self.record_abrupt_exit(self.cur);
                flow
            }
        }
    }

    fn direct_binding(&self, e: &SyntaxNode) -> Option<String> {
        let e = strip(e);
        match e.kind() {
            NAME_EXPR => {
                if let Some(l) = self.local_of(&e) {
                    return Some(format!("local:{}:{}", l.var.slot, l.name));
                }
                let text = trimmed(&e);
                let owner = self.facts.field_owners.get(&crate::attr::pref(&e));
                match text.rsplit_once('.') {
                    None => Some(format!("field:{owner:?}:{text}")),
                    Some((_, last)) => self
                        .facts
                        .static_fields
                        .contains(&crate::attr::pref(&e))
                        .then(|| format!("field:{owner:?}:{last}")),
                }
            }
            FIELD_ACCESS => {
                let recv = expr_child(&e)?;
                let name = e
                    .children_with_tokens()
                    .filter_map(|t| t.into_token())
                    .filter(|t| t.kind() == IDENT)
                    .last()?;
                let recv = strip(&recv);
                let owner = self.facts.field_owners.get(&crate::attr::pref(&e));
                if recv.kind() == THIS_EXPR
                    && expr_child(&recv).is_none()
                    && trimmed(&recv) == "this"
                {
                    return Some(format!("field:{owner:?}:{}", name.text()));
                }
                if self.facts.static_fields.contains(&crate::attr::pref(&e))
                    && matches!(recv.kind(), NAME_EXPR | FIELD_ACCESS)
                    && self.local_of(&recv).is_none()
                {
                    return Some(format!("field:{owner:?}:{}", name.text()));
                }
                None
            }
            THIS_EXPR if trimmed(&e) == "this" => Some("this".to_string()),
            ASSIGN_EXPR => {
                let a = ast::AssignExpr::cast(e.clone())?;
                if a.op() == Some(EQ) {
                    self.direct_binding(a.lhs()?.syntax())
                } else {
                    None
                }
            }
            PREFIX_EXPR => {
                let p = ast::PrefixExpr::cast(e.clone())?;
                if matches!(p.op(), Some(PLUS2 | MINUS2)) {
                    self.direct_binding(p.operand()?.syntax())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn comparing_identical(
        &mut self,
        node: &SyntaxNode,
        lhs: &SyntaxNode,
        rhs: &SyntaxNode,
        op: Option<merapi_syntax::SyntaxKind>,
    ) {
        let equality = matches!(op, Some(EQ2 | NEQ));
        if !equality && !matches!(op, Some(AMP2 | PIPE2)) {
            return;
        }
        let pos = crate::attr::pref(node);
        let right_assign = strip(rhs).kind() == ASSIGN_EXPR;
        let left = self.direct_binding(lhs);
        let same = left.is_some() && left == self.direct_binding(rhs);
        let report = if same {
            !right_assign && !(equality && self.facts.float_compares.contains(&pos))
        } else if equality && self.facts.primitive_compares.contains(&pos) {
            self.facts.booleans.get(&pos) == Some(&(op == Some(EQ2)))
        } else {
            false
        };
        if report {
            let mut outer = node.clone();
            while let Some(p) = outer.parent().filter(|p| {
                p.kind() == PAREN_EXPR && p.parent().is_none_or(|g| !ast::Stmt::can_cast(g.kind()))
            }) {
                outer = p;
            }
            self.report(em::COMPARING_IDENTICAL, &[], trimmed_range(&outer));
        }
    }

    fn is_string_concat(&self, node: &SyntaxNode) -> bool {
        let pos = crate::attr::pref(node);
        if let Some(&known) = self.concats.borrow().get(&pos) {
            return known;
        }
        let mut chain = vec![node.clone()];
        let result = loop {
            let current = chain.last().cloned().unwrap_or_else(|| node.clone());
            match self.string_concat_step(&current) {
                Ok(known) => break known,
                Err(parent) => {
                    if let Some(&known) = self.concats.borrow().get(&crate::attr::pref(&parent)) {
                        break known;
                    }
                    chain.push(parent);
                }
            }
        };
        let mut memo = self.concats.borrow_mut();
        for n in chain {
            memo.insert(crate::attr::pref(&n), result);
        }
        result
    }

    fn string_concat_step(&self, node: &SyntaxNode) -> Result<bool, SyntaxNode> {
        let Some(b) = ast::BinaryExpr::cast(node.clone()) else {
            return Ok(false);
        };
        if b.op() != Some(PLUS) {
            return Ok(false);
        }
        let pos = crate::attr::pref(node);
        if self.facts.string_concats.contains(&pos) {
            return Ok(true);
        }
        if self.facts.numeric_binaries.contains(&pos) {
            return Ok(false);
        }
        if self.facts.constants.contains(&pos) {
            return Ok([b.lhs(), b.rhs()].into_iter().flatten().any(|o| {
                let o = strip(o.syntax());
                o.kind() == LITERAL
                    && ast::Literal::cast(o).and_then(|l| l.kind()) == Some(STRING_LITERAL)
            }));
        }
        let mut child = node.clone();
        while let Some(parent) = child.parent() {
            if parent.kind() == PAREN_EXPR {
                child = parent;
                continue;
            }
            let lhs = parent.kind() == BINARY_EXPR
                && ast::BinaryExpr::cast(parent.clone())
                    .and_then(|p| p.lhs())
                    .is_some_and(|l| *l.syntax() == child);
            return if lhs { Err(parent) } else { Ok(false) };
        }
        Ok(false)
    }

    fn and_and(&mut self, lhs: &SyntaxNode, rhs: &SyntaxNode, flow: Flow) -> Flow {
        let opt = self.optimized(lhs);
        if opt == Some(true) {
            let merged = Flow::U(self.expr(lhs, flow).unconditional_inits());
            return self.expr(rhs, merged);
        }
        let left = self.expr(lhs, flow.clone());
        let negation_expire = |w: &Self| w.syn_fields() && w.ctxs[w.cur].tag & INSIDE_NEGATION != 0;
        if negation_expire(self) {
            self.expire_checked_fields(self.cur);
        }
        let mut right = Flow::U(left.inits_when_true().unconditional_copy());
        let previous = right.reach_mode();
        if opt == Some(false) && right.reach_mode() & UNREACHABLE == 0 {
            self.fake_reachable(trimmed_range(rhs));
            right.set_reach_mode(UNREACHABLE_OR_DEAD);
        }
        self.update_on_bool(lhs, &mut right, true);
        let right = self.expr(rhs, right);
        if negation_expire(self) {
            self.expire_checked_fields(self.cur);
        }
        self.check_npe_by_unboxing(lhs, &flow);
        self.check_npe_by_unboxing(rhs, &left.inits_when_true());
        let mut rf = right.inits_when_false();
        rf.set_reach_mode(previous);
        let when_false = left
            .inits_when_false()
            .unconditional_inits()
            .merged_with(&rf.unconditional_inits());
        Flow::conditional(right.safe_inits_when_true(), Flow::U(when_false))
    }

    fn or_or(&mut self, lhs: &SyntaxNode, rhs: &SyntaxNode, flow: Flow) -> Flow {
        let opt = self.optimized(lhs);
        if opt == Some(false) {
            let merged = Flow::U(self.expr(lhs, flow).unconditional_inits());
            if self.syn_fields() {
                self.expire_checked_fields(self.cur);
            }
            let merged = self.expr(rhs, merged);
            if self.syn_fields() {
                self.expire_checked_fields(self.cur);
            }
            return merged;
        }
        let ci = self.cur;
        let old = self.ctxs[ci].tag & INSIDE_NEGATION;
        self.ctxs[ci].tag |= INSIDE_NEGATION;
        let left = self.expr(lhs, flow.clone());
        let positive_expire = |w: &Self| w.syn_fields() && w.ctxs[w.cur].tag & INSIDE_NEGATION == 0;
        if positive_expire(self) {
            self.expire_checked_fields(self.cur);
        }
        if old == 0 {
            self.ctxs[ci].tag &= !INSIDE_NEGATION;
        }
        let mut right = Flow::U(left.inits_when_false().unconditional_copy());
        let previous = right.reach_mode();
        if opt == Some(true) && right.reach_mode() & UNREACHABLE == 0 {
            self.fake_reachable(trimmed_range(rhs));
            right.set_reach_mode(UNREACHABLE_OR_DEAD);
        }
        self.update_on_bool(lhs, &mut right, false);
        let right = self.expr(rhs, right);
        if positive_expire(self) {
            self.expire_checked_fields(self.cur);
        }
        self.check_npe_by_unboxing(lhs, &flow);
        self.check_npe_by_unboxing(rhs, &left.inits_when_false());
        let mut rt = right.safe_inits_when_true();
        rt.set_reach_mode(previous);
        let when_true = left
            .inits_when_true()
            .unconditional_inits()
            .merged_with(&rt.unconditional_inits());
        Flow::conditional(Flow::U(when_true), right.inits_when_false())
    }

    fn equal(
        &mut self,
        node: &SyntaxNode,
        lhs: &SyntaxNode,
        rhs: &SyntaxNode,
        eq: bool,
        flow: Flow,
    ) -> Flow {
        let lc = self.constant(lhs);
        let rc = self.constant(rhs);
        let _ = node;
        let mut result = if let Some(v) = lc {
            let r = self.expr(rhs, flow.clone());
            if v == eq {
                r
            } else {
                r.into_negated_condition()
            }
        } else if let Some(v) = rc {
            let r = self.expr(lhs, flow.clone());
            if v == eq {
                r
            } else {
                r.into_negated_condition()
            }
        } else {
            let l = Flow::U(self.expr(lhs, flow).unconditional_inits());
            Flow::U(self.expr(rhs, l).unconditional_inits())
        };
        if matches!(result, Flow::U(_)) && result.tag() & UNREACHABLE == 0 {
            result = Flow::conditional(result.clone(), result);
        }
        self.check_null_comparison(lhs, rhs, eq, &mut result);
        result
    }

    fn check_null_comparison(
        &mut self,
        lhs: &SyntaxNode,
        rhs: &SyntaxNode,
        eq: bool,
        result: &mut Flow,
    ) {
        let right_status = self.null_status(rhs, result);
        let left_status = self.null_status(lhs, result);
        let ci = self.cur;
        let check_equality = eq ^ (self.ctxs[ci].tag & INSIDE_NEGATION != 0);
        let mut left_checked = false;
        let mut right_checked = false;
        if self.ctxs[ci].tag & HIDE_NULL_COMPARISON_WARNING_MASK == 0 {
            if left_status == NON_NULL && right_status == NULL {
                left_checked = self.expression_non_null_comparison(lhs, check_equality);
            } else if left_status == NULL && right_status == NON_NULL {
                right_checked = self.expression_non_null_comparison(rhs, check_equality);
            }
        }
        if !left_checked {
            if let Some(l) = self.local_of(lhs) {
                if !l.var.base {
                    self.check_variable_comparison(lhs, &l, right_status, eq, result);
                }
            } else if matches!(right_status, NON_NULL | NULL)
                && self.syn_fields()
                && self.is_reference_field(lhs)
            {
                let info = if check_equality {
                    right_status
                } else {
                    null_inverse(right_status)
                };
                self.record_checked_reference(ci, lhs, 1, info);
            }
        }
        if !right_checked {
            if let Some(l) = self.local_of(rhs) {
                if !l.var.base {
                    self.check_variable_comparison(rhs, &l, left_status, eq, result);
                }
            } else if matches!(left_status, NON_NULL | NULL)
                && self.syn_fields()
                && self.is_reference_field(rhs)
            {
                let info = if check_equality {
                    left_status
                } else {
                    null_inverse(left_status)
                };
                self.record_checked_reference(ci, rhs, 1, info);
            }
        }
        if left_checked || right_checked {
            if check_equality {
                result
                    .when_true_mut()
                    .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
            } else {
                result
                    .when_false_mut()
                    .set_reach_mode(UNREACHABLE_BY_NULLANALYSIS);
            }
        }
    }

    fn expression_non_null_comparison(&mut self, e: &SyntaxNode, check_for_null: bool) -> bool {
        if self.nulls_active()
            && let Some(r) = self.annotated_non_null_comparison(e, check_for_null)
        {
            return r;
        }
        let location = strip(e);
        let mut x = location.clone();
        loop {
            match x.kind() {
                ASSIGN_EXPR => return false,
                CAST_EXPR => match cast_operand(&x) {
                    Some(i) => x = strip(&i),
                    None => break,
                },
                _ => break,
            }
        }
        match x.kind() {
            METHOD_CALL => return false,
            NAME_EXPR | FIELD_ACCESS => {
                let pos = crate::attr::pref(&x);
                if self.local_of(&x).is_some() || !self.facts.constants.contains(&pos) {
                    return false;
                }
                let Some(name) = x
                    .descendants_with_tokens()
                    .filter_map(|t| t.into_token())
                    .filter(|t| t.kind() == IDENT)
                    .last()
                else {
                    return false;
                };
                if self.opts.null {
                    let key = if check_for_null {
                        em::CONST_NON_NULL_FIELD_COMPARISON
                    } else {
                        em::REDUNDANT_CHECK_ON_CONST_NON_NULL_FIELD
                    };
                    let range = if x.kind() == NAME_EXPR {
                        trimmed_range(e)
                    } else {
                        name.text_range()
                    };
                    self.report(key, &[name.text()], range);
                }
                return true;
            }
            NEW_EXPR | ARRAY_CREATION_EXPR | ARRAY_INITIALIZER | CLASS_LITERAL | THIS_EXPR
            | LAMBDA_EXPR | CONDITIONAL_EXPR | SWITCH_EXPR => {}
            LITERAL => {
                if ast::Literal::cast(x.clone())
                    .and_then(|l| l.kind())
                    .is_some_and(|k| k != STRING_LITERAL && k != TEXT_BLOCK)
                {
                    return false;
                }
            }
            BINARY_EXPR => {
                if !self.is_string_concat(&x) {
                    return false;
                }
            }
            _ => return false,
        }
        if self.opts.null {
            let key = if check_for_null {
                em::NON_NULL_EXPRESSION_COMPARISON
            } else {
                em::REDUNDANT_CHECK_ON_NON_NULL_EXPRESSION
            };
            self.report(key, &[], trimmed_range(e));
        }
        true
    }

    fn check_variable_comparison(
        &mut self,
        reference: &SyntaxNode,
        local: &Local,
        status: u32,
        eq: bool,
        result: &mut Flow,
    ) {
        let s = self.subject(reference, Some(local));
        let var = local.var;
        let ci = self.cur;
        match status {
            NULL => {
                if eq {
                    self.record_using_null_reference(
                        ci,
                        &s,
                        CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NULL,
                        result,
                    );
                    result.when_true_mut().mark_as_compared_equal_to_null(var);
                    result
                        .when_false_mut()
                        .mark_as_compared_equal_to_non_null(var);
                } else {
                    self.record_using_null_reference(
                        ci,
                        &s,
                        CAN_ONLY_NULL_NON_NULL | IN_COMPARISON_NON_NULL,
                        result,
                    );
                    result
                        .when_true_mut()
                        .mark_as_compared_equal_to_non_null(var);
                    result.when_false_mut().mark_as_compared_equal_to_null(var);
                }
            }
            NON_NULL => {
                if eq {
                    self.record_using_null_reference(
                        ci,
                        &s,
                        CAN_ONLY_NULL | IN_COMPARISON_NON_NULL,
                        result,
                    );
                    result
                        .when_true_mut()
                        .mark_as_compared_equal_to_non_null(var);
                } else {
                    self.record_using_null_reference(
                        ci,
                        &s,
                        CAN_ONLY_NULL | IN_COMPARISON_NULL,
                        result,
                    );
                }
            }
            _ => {}
        }
    }

    fn instanceof(&mut self, node: &SyntaxNode, flow: Flow) -> Flow {
        let Some(i) = ast::InstanceofExpr::cast(node.clone()) else {
            return flow;
        };
        let Some(e) = i.expr() else {
            return flow;
        };
        let e = e.syntax().clone();
        let local = self.local_of(&e).filter(|l| !l.var.base);
        let mut when_true = None;
        let mut flow = flow;
        if let Some(l) = &local {
            flow = Flow::U(self.expr(&e, flow).unconditional_inits());
            let mut t = flow.clone();
            t.mark_as_compared_equal_to_non_null(l.var);
            let s = self.subject(&e, Some(l));
            self.record_using_null_reference(
                self.cur,
                &s,
                CAN_ONLY_NULL | IN_INSTANCEOF,
                &mut flow,
            );
            when_true = Some(t);
        } else {
            if self.syn_fields() && self.is_reference_field(&e) {
                self.record_checked_reference(self.cur, &e, 1, NON_NULL);
            }
            flow = Flow::U(self.expr(&e, flow).unconditional_inits());
        }
        if let Some(p) = i.pattern() {
            let mut pf = when_true.clone().unwrap_or_else(|| flow.clone());
            for d in p.syntax().descendants() {
                let tok = d
                    .children_with_tokens()
                    .filter_map(|t| t.into_token())
                    .find(|t| t.kind() == IDENT);
                if matches!(d.kind(), VARIABLE_DECLARATOR | PARAMETER | TYPE_PATTERN)
                    && let Some(l) = self.decl_local(tok)
                {
                    pf.mark_as_definitely_assigned(l.var);
                    pf.mark_as_definitely_non_null(l.var);
                }
            }
            when_true = Some(match when_true {
                None => pf,
                Some(mut t) => {
                    t.add_initializations_from(&pf);
                    t
                }
            });
        }
        match when_true {
            None => flow,
            Some(t) => Flow::conditional(t, flow),
        }
    }

    fn conditional(&mut self, node: &SyntaxNode, flow: Flow) -> Flow {
        let Some(c) = ast::ConditionalExpr::cast(node.clone()) else {
            return flow;
        };
        let (Some(cond), Some(t), Some(f)) = (c.condition(), c.then_expr(), c.else_expr()) else {
            return self.children(node, flow);
        };
        let cond = cond.syntax().clone();
        let t = t.syntax().clone();
        let f = f.syntax().clone();
        let initial = Self::initial_level(&flow);
        let opt = self.optimized(&cond);
        let opt_true = opt == Some(true);
        let opt_false = opt == Some(false);
        let mode = flow.reach_mode();
        let flow = self.expr(&cond, flow);
        let report = !is_known_pattern(&cond) || self.opts.trivial_if;
        self.ctxs[self.cur].conditional_level += 1;
        let mut true_flow = flow.inits_when_true();
        if opt_false && mode & UNREACHABLE == 0 {
            true_flow.set_reach_mode(UNREACHABLE_OR_DEAD);
            if report && initial < COMPLAINED_FAKE_REACHABLE {
                self.fake_reachable(trimmed_range(&t));
            }
        }
        self.update_on_bool(&cond, &mut true_flow, true);
        let true_flow = self.expr(&t, true_flow);
        self.check_npe_by_unboxing(&t, &true_flow);
        let syn = self.syn_fields();
        let mut if_true_status = None;
        if syn {
            if_true_status = Some(self.null_status(&t, &true_flow));
            self.expire_checked_fields(self.cur);
        }
        let mut false_flow = flow.inits_when_false();
        if opt_true && mode & UNREACHABLE == 0 {
            false_flow.set_reach_mode(UNREACHABLE_OR_DEAD);
            if report && initial < COMPLAINED_FAKE_REACHABLE {
                self.fake_reachable(trimmed_range(&f));
            }
        }
        self.update_on_bool(&cond, &mut false_flow, false);
        let syn_false = syn
            && ast::BinaryExpr::cast(strip(&cond))
                .is_some_and(|b| matches!(b.op(), Some(EQ2 | NEQ)));
        if syn_false {
            self.syntactic_false_branch(&cond, &flow);
        }
        let false_flow = self.expr(&f, false_flow);
        self.check_npe_by_unboxing(&f, &false_flow);
        let mut if_false_status = None;
        if syn_false {
            if_false_status = Some(self.null_status(&f, &false_flow));
            self.expire_checked_fields(self.cur);
        }
        self.ctxs[self.cur].conditional_level -= 1;
        let status;
        let mut merged = if opt_true {
            status = if_true_status.unwrap_or_else(|| self.null_status(&t, &true_flow));
            let mut m = true_flow.clone();
            m.add_potential_initializations_from(&false_flow);
            m
        } else if opt_false {
            status = self.null_status(&f, &false_flow);
            let mut m = false_flow.clone();
            m.add_potential_initializations_from(&true_flow);
            m
        } else {
            let ts = if_true_status.unwrap_or_else(|| self.null_status(&t, &true_flow));
            let fs = if_false_status.unwrap_or_else(|| self.null_status(&f, &false_flow));
            if_true_status = Some(ts);
            if_false_status = Some(fs);
            status = if ts == fs {
                ts
            } else if true_flow.reach_mode() != REACHABLE {
                fs
            } else if false_flow.reach_mode() != REACHABLE {
                ts
            } else {
                let s = compute_null_status(0, ts | fs);
                if s > 0 { s } else { UNKNOWN }
            };
            let t_opt = self.optimized(&t);
            let f_opt = self.optimized(&f);
            let mut tt = true_flow.inits_when_true().unconditional_copy();
            let mut ft = false_flow.inits_when_true().unconditional_copy();
            let mut tf = true_flow.inits_when_false().unconditional_inits();
            let mut ff = false_flow.inits_when_false().unconditional_inits();
            if t_opt == Some(false) {
                tt.set_reach_mode(UNREACHABLE_OR_DEAD);
            }
            if f_opt == Some(false) {
                ft.set_reach_mode(UNREACHABLE_OR_DEAD);
            }
            if t_opt == Some(true) {
                tf.set_reach_mode(UNREACHABLE_OR_DEAD);
            }
            if f_opt == Some(true) {
                ff.set_reach_mode(UNREACHABLE_OR_DEAD);
            }
            Flow::C(tt.merged_with(&ft), tf.merged_with(&ff))
        };
        self.cond_status.insert(node.text_range().start(), status);
        if self.nulls_active() {
            self.cond_branches.insert(
                node.text_range().start(),
                (
                    if_true_status.unwrap_or(u32::MAX),
                    if_false_status.unwrap_or(u32::MAX),
                ),
            );
        }
        merged.set_reach_mode(mode);
        merged
    }

    fn assign(&mut self, node: &SyntaxNode, flow: Flow) -> Flow {
        let Some(a) = ast::AssignExpr::cast(node.clone()) else {
            return flow;
        };
        let (Some(lhs), Some(rhs)) = (a.lhs(), a.rhs()) else {
            return self.children(node, flow);
        };
        let lhs = strip(lhs.syntax());
        let rhs = rhs.syntax().clone();
        if a.op() != Some(EQ) {
            self.note_dead_compound(&lhs, &flow);
            let mut flow = flow;
            let string = self
                .facts
                .string_compounds
                .contains(&crate::attr::pref(&lhs));
            if !string {
                if lhs.kind() == NAME_EXPR
                    && self.facts.unboxed.contains_key(&crate::attr::pref(&lhs))
                {
                    self.check_npe(&lhs, &mut flow);
                }
                self.record_abrupt_exit(self.cur);
            }
            if lhs.kind() != NAME_EXPR {
                flow = self.lhs_receiver(&lhs, flow);
            }
            self.check_npe_by_unboxing(&rhs, &flow);
            let mut flow = Flow::U(self.expr(&rhs, flow).unconditional_inits());
            if let Some(l) = self.local_of(&lhs)
                && lhs.kind() == NAME_EXPR
            {
                flow.mark_as_definitely_assigned(l.var);
                if string && !l.var.base {
                    flow.mark_as_definitely_non_null(l.var);
                    self.mark_finally_null_status(self.cur, l.var, NON_NULL);
                }
            }
            return flow;
        }
        let local = if lhs.kind() == NAME_EXPR {
            self.local_of(&lhs)
        } else {
            None
        };
        self.check_npe_by_unboxing(&rhs, &flow);
        let mut flow = if local.is_some() {
            flow
        } else {
            self.lhs_receiver(&lhs, flow)
        };
        let resource = match &local {
            Some(l)
                if self.rl_on()
                    && flow.reach_mode() == REACHABLE
                    && (self.rl_any_closeable(&rhs) || self.rl_null_typed(&rhs)) =>
            {
                let loc = super::leak::Loc {
                    range: crate::unused::trimmed_range(node),
                    kind: super::leak::LocKind::Assign,
                };
                let pre = Flow::U(flow.unconditional_copy());
                self.rl_pre_connect(loc, l, &rhs, &mut flow);
                Some((pre, loc, l.clone()))
            }
            _ => None,
        };
        let mut flow = Flow::U(self.expr(&rhs, flow).unconditional_inits());
        let first = local
            .as_ref()
            .is_some_and(|l| !flow.is_definitely_assigned(l.var));
        if let Some(l) = &local {
            flow.mark_as_definitely_assigned(l.var);
        }
        let mut status = self.null_status(&rhs, &flow);
        if self.nulls_active() {
            if let Some(l) = &local {
                if let Some(t) = self.decl_type(l).cloned() {
                    if status == NULL && !first && !l.var.base {
                        let s = self.subject(&lhs, Some(l));
                        self.record_using_null_reference(
                            self.cur,
                            &s,
                            CAN_ONLY_NULL | IN_ASSIGNMENT,
                            &mut flow,
                        );
                    }
                    let checked = self.check_assignment(&t, t.tag, true, &rhs, status, &flow);
                    if !l.var.base {
                        flow.mark_null_status(l.var, checked);
                        self.mark_finally_null_status(self.cur, l.var, checked);
                    }
                    status = u32::MAX;
                }
            } else if let Some(f) = self
                .facts
                .nulls
                .as_ref()
                .and_then(|n| n.fields.get(&crate::attr::pref(&lhs)))
            {
                let ty = f.ty.clone();
                let tag = f.decl_tag;
                let checked = self.check_assignment(&ty, tag, false, &rhs, status, &flow);
                if checked == NON_NULL
                    && self.syn_fields()
                    && matches!(strip(&lhs).kind(), NAME_EXPR | FIELD_ACCESS)
                {
                    let ttl = if node.parent().is_some_and(|p| p.kind() == EXPR_STMT) {
                        2
                    } else {
                        1
                    };
                    self.record_checked_reference(self.cur, &lhs, ttl, NON_NULL);
                }
            } else if lhs.kind() == ARRAY_ACCESS && self.type_use() {
                let ty = self.provided_type(&lhs);
                if ty.is_reference() {
                    self.check_assignment(&ty, ty.tag, false, &rhs, status, &flow);
                }
            }
        }
        if status != u32::MAX
            && let Some(l) = &local
            && !l.var.base
        {
            if status == NULL && !first {
                let s = self.subject(&lhs, Some(l));
                self.record_using_null_reference(
                    self.cur,
                    &s,
                    CAN_ONLY_NULL | IN_ASSIGNMENT,
                    &mut flow,
                );
            }
            flow.mark_null_status(l.var, status);
            self.mark_finally_null_status(self.cur, l.var, status);
        }
        match resource {
            Some((pre, loc, l)) => self.rl_resource_assignment(&pre, &mut flow, loc, &rhs, &l),
            None if self.rl_on() => {
                let of_local = local.is_none()
                    && self.rl_any_closeable(&rhs)
                    && self.facts.locals.contains_key(&trimmed_range(&lhs).start());
                let field =
                    local.is_none() && !of_local && matches!(lhs.kind(), NAME_EXPR | FIELD_ACCESS);
                if field
                    && self.opts.leak_owning
                    && flow.reach_mode() == REACHABLE
                    && (self.rl_any_closeable(&rhs) || self.rl_null_typed(&rhs))
                {
                    self.rl_field_assignment(&lhs, &rhs, &mut flow);
                }
                self.rl_clean_up_after_assignment(field, &rhs)
            }
            None => {}
        }
        flow
    }

    fn block(&mut self, b: &ast::Block, flow: Flow) -> Flow {
        let scoped = self.opts.leak && has_declarations(b.syntax());
        let prev = if scoped {
            Some(self.rl_push_scope(false, false, None))
        } else {
            None
        };
        let out = self.statements(b.statements().map(|s| s.syntax().clone()), flow);
        if let Some(prev) = prev {
            if self.rl_on() {
                self.rl_end_of_block(&out);
            }
            self.rl_pop_scope(prev);
        }
        out
    }

    fn lhs_receiver(&mut self, lhs: &SyntaxNode, flow: Flow) -> Flow {
        match lhs.kind() {
            FIELD_ACCESS => {
                let Some(recv) = expr_child(lhs) else {
                    return flow;
                };
                let mut flow = Flow::U(self.expr(&recv, flow).unconditional_inits());
                if !self.facts.static_fields.contains(&crate::attr::pref(lhs)) {
                    self.check_npe(&recv, &mut flow);
                }
                flow
            }
            ARRAY_ACCESS => {
                let a = ast::ArrayAccess::cast(lhs.clone());
                let mut flow = flow;
                if let Some(arr) = a.as_ref().and_then(|a| a.array()) {
                    flow = Flow::U(self.expr(arr.syntax(), flow).unconditional_inits());
                    self.check_npe(arr.syntax(), &mut flow);
                }
                if let Some(idx) = a.and_then(|a| a.index()) {
                    flow = Flow::U(self.expr(idx.syntax(), flow).unconditional_inits());
                }
                flow
            }
            _ => flow,
        }
    }
}

fn label_referenced(node: &SyntaxNode, label: &str) -> bool {
    for child in node.children() {
        match child.kind() {
            BREAK_STMT => {
                if ast::BreakStmt::cast(child.clone())
                    .and_then(|b| b.label())
                    .is_some_and(|t| ast::token_name(&t) == label)
                {
                    return true;
                }
            }
            CONTINUE_STMT => {
                if ast::ContinueStmt::cast(child.clone())
                    .and_then(|b| b.label())
                    .is_some_and(|t| ast::token_name(&t) == label)
                {
                    return true;
                }
            }
            LAMBDA_EXPR | SWITCH_EXPR | CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL
            | ANNOTATION_TYPE_DECL => {}
            _ => {
                if label_referenced(&child, label) {
                    return true;
                }
            }
        }
    }
    false
}

fn null_inverse(status: u32) -> u32 {
    match status {
        NULL => NON_NULL,
        NON_NULL => NULL,
        s => s,
    }
}
