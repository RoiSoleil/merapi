use merapi_model::ClassId;
use merapi_span::{TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use rustc_hash::FxHashMap;

use super::context::Kind;
use super::facts::{CLOSEABLE, Local, RESOURCE_FREE, WRAPPER};
use super::info::*;
use super::walk::{Walker, cast_operand, strip, switch_results};
use crate::ecj_messages as em;

const CLOSE_SEEN: u32 = 1;
const SHARED_WITH_OUTSIDE: u32 = 2;
const OWNED_BY_OUTSIDE: u32 = 4;
const CLOSED_IN_NESTED_METHOD: u32 = 8;
const REPORTED_EXPLICIT_CLOSE: u32 = 16;
const REPORTED_POTENTIAL_LEAK: u32 = 32;
const REPORTED_DEFINITIVE_LEAK: u32 = 64;
const FOREACH_ELEMENT_VAR: u32 = 128;
const TWR_EFFECTIVELY_FINAL: u32 = 256;

const NOT_OWNED: i8 = -2;
const OWNED_PER_DEFAULT: i8 = 1;
const OWNED: i8 = 2;

pub(super) const TAG_OWNING: u8 = 1;
pub(super) const TAG_NOT_OWNING: u8 = 2;

fn owning_state(tags: u8, default: i8) -> i8 {
    if tags == TAG_OWNING {
        OWNED
    } else if tags == TAG_NOT_OWNING {
        NOT_OWNED
    } else {
        default
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LocKind {
    Decl,
    Assign,
    Exit,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Loc {
    pub range: TextRange,
    pub kind: LocKind,
}

#[derive(Clone, Debug)]
struct Ftv {
    name: Option<String>,
    range: TextRange,
    var: Var,
    original: Option<Var>,
    param: bool,
    inner: Option<usize>,
    outer: Option<usize>,
    state: u32,
    method: Option<usize>,
    scope: usize,
    block_scope: Option<usize>,
    try_ctx: Option<usize>,
    recorded: Option<Vec<(Loc, u32)>>,
    current_assignment: Option<Loc>,
    mod_ctxs: Option<Vec<usize>>,
    acquisition: Option<TextSize>,
    owning: i8,
    param_owning: bool,
    field: bool,
    field_close_exempt: bool,
    field_owner: Option<ClassId>,
}

#[derive(Clone, Debug, Default)]
struct Scope {
    parent: Option<usize>,
    children: Vec<usize>,
    trackers: Vec<usize>,
    finally_info: Option<Ufi>,
    method: bool,
    lambda: bool,
    locals: Vec<u32>,
    body: Option<Vec<SyntaxNode>>,
}

#[derive(Default)]
pub struct Leaks {
    ftvs: Vec<Ftv>,
    scopes: Vec<Scope>,
    cur: Option<usize>,
    locals: FxHashMap<u32, usize>,
    exprs: FxHashMap<TextSize, usize>,
    local_scopes: FxHashMap<u32, usize>,
    resources: Vec<u32>,
    field_trackers: FxHashMap<(ClassId, String), usize>,
}

fn key(e: &SyntaxNode) -> TextSize {
    crate::attr::pref(&strip(e))
}

fn unwrap_assign_cast(e: &SyntaxNode) -> SyntaxNode {
    let mut e = strip(e);
    loop {
        match e.kind() {
            ASSIGN_EXPR => match ast::AssignExpr::cast(e.clone()).and_then(|a| a.rhs()) {
                Some(r) => e = strip(r.syntax()),
                None => return e,
            },
            CAST_EXPR => match cast_operand(&e) {
                Some(i) => e = strip(&i),
                None => return e,
            },
            _ => return e,
        }
    }
}

fn conditional_branches(e: &SyntaxNode) -> Option<(SyntaxNode, SyntaxNode)> {
    let c = ast::ConditionalExpr::cast(e.clone())?;
    Some((
        c.then_expr()?.syntax().clone(),
        c.else_expr()?.syntax().clone(),
    ))
}

fn aggressive_status(flow: &Flow, var: Var) -> u32 {
    if flow.is_dead_end() {
        return UNKNOWN;
    }
    let mut f = flow.clone();
    match &mut f {
        Flow::U(u) => u.tag &= !UNREACHABLE,
        Flow::C(t, e) => {
            t.tag &= !UNREACHABLE;
            e.tag &= !UNREACHABLE;
        }
    }
    f.null_status(var)
}

impl Walker<'_> {
    pub(super) fn rl_on(&self) -> bool {
        self.opts.leak && self.leak.cur.is_some()
    }

    fn rl_bits(&self, e: &SyntaxNode) -> u8 {
        let s = strip(e);
        if s.kind() == METHOD_REF {
            let bits = self.facts.closeable_refs.get(&key(&s));
            return bits.copied().unwrap_or(0);
        }
        if let Some(&missing) = self.facts.silent_missing.get(&key(&s)) {
            self.indirect.borrow_mut().push((missing, None, key(&s)));
        }
        match self.facts.closeables.get(&key(&s)) {
            Some(b) => *b,
            None if s.kind() == CAST_EXPR => {
                cast_operand(&s).map_or(0, |i| self.rl_bits(&i) & CLOSEABLE)
            }
            None => 0,
        }
    }

    pub(super) fn rl_any_closeable(&self, e: &SyntaxNode) -> bool {
        self.rl_bits(e) & CLOSEABLE != 0
    }

    fn rl_not_white_listed(&self, e: &SyntaxNode) -> bool {
        let b = self.rl_bits(e);
        b & CLOSEABLE != 0 && b & RESOURCE_FREE == 0
    }

    pub(super) fn rl_null_typed(&self, e: &SyntaxNode) -> bool {
        self.facts.null_typed.contains(&key(e))
    }

    pub(super) fn rl_clear(&mut self) {
        self.leak.ftvs.clear();
        self.leak.scopes.clear();
        self.leak.cur = None;
        self.leak.locals.clear();
        self.leak.exprs.clear();
        self.leak.local_scopes.clear();
        self.leak.resources.clear();
        self.leak.field_trackers.clear();
    }

    pub(super) fn rl_wrapper(&self, e: &SyntaxNode) -> bool {
        self.rl_bits(e) & WRAPPER != 0
    }

    pub(super) fn rl_is_fluent(&self, call: &SyntaxNode) -> bool {
        self.rl_fluent(call)
    }

    pub(super) fn rl_call_closes(
        &mut self,
        node: &SyntaxNode,
        recv: Option<&SyntaxNode>,
        flow: &mut Flow,
    ) {
        let Some(call) = self.facts.calls.get(&crate::attr::pref(node)).copied() else {
            return;
        };
        if !call.is_static {
            if call.closing || call.owning_receiver {
                match recv {
                    Some(r) if matches!(strip(r).kind(), THIS_EXPR | SUPER_EXPR) => {
                        self.rl_record_this_super_close(flow, call.declaring);
                    }
                    Some(r) => self.rl_record_calling_close(r, flow),
                    None => self.rl_record_this_super_close(flow, call.declaring),
                }
            }
        } else if call.close_helper > 0 {
            let args: Vec<SyntaxNode> = node
                .children()
                .find(|c| c.kind() == ARG_LIST)
                .map(|a| {
                    a.children()
                        .filter(|c| ast::Expr::can_cast(c.kind()))
                        .collect()
                })
                .unwrap_or_default();
            for a in args.iter().take(call.close_helper) {
                self.rl_record_calling_close(a, flow);
            }
        }
    }

    fn rl_line(&self, pos: TextSize) -> usize {
        let p = u32::from(pos);
        match self.facts.lines.binary_search(&p) {
            Ok(i) => i + 1,
            Err(i) => i,
        }
    }

    pub(super) fn rl_push_scope(
        &mut self,
        method: bool,
        lambda: bool,
        body: Option<Vec<SyntaxNode>>,
    ) -> Option<usize> {
        if !self.opts.leak {
            return self.leak.cur;
        }
        let parent = if method && !lambda {
            None
        } else {
            self.leak.cur
        };
        if parent.is_none() && !method {
            return self.leak.cur;
        }
        self.leak.scopes.push(Scope {
            parent,
            method,
            lambda,
            body,
            ..Default::default()
        });
        let id = self.leak.scopes.len() - 1;
        if let Some(p) = parent {
            self.leak.scopes[p].children.push(id);
        }
        self.leak.cur.replace(id)
    }

    pub(super) fn rl_pop_scope(&mut self, prev: Option<usize>) {
        self.leak.cur = prev;
    }

    pub(super) fn rl_scope(&self) -> Option<usize> {
        self.leak.cur
    }

    pub(super) fn rl_declare(&mut self, local: &Local) {
        if let Some(s) = self.leak.cur {
            self.leak.local_scopes.insert(local.var.slot, s);
            self.leak.scopes[s].locals.push(local.var.slot);
            if local.resource {
                self.leak.resources.push(local.var.slot);
            }
        }
    }

    fn rl_method_of(&self, mut s: usize) -> usize {
        loop {
            if self.leak.scopes[s].method {
                return s;
            }
            match self.leak.scopes[s].parent {
                Some(p) => s = p,
                None => return s,
            }
        }
    }

    fn rl_new_slot(&self) -> Var {
        let mut o = self.offsets.borrow_mut();
        let slot = o.1;
        o.1 += 1;
        Var {
            slot,
            base: false,
            constant: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn rl_ftv(
        &mut self,
        name: Option<String>,
        range: TextRange,
        scope: usize,
        original: Option<&Local>,
        flow: &mut Flow,
        with_ctx: bool,
        status: u32,
        block_scope: Option<usize>,
    ) -> usize {
        let var = self.rl_new_slot();
        let mut try_ctx = None;
        if with_ctx {
            let mut c = Some(self.cur);
            while let Some(i) = c {
                if self.ctxs[i].kind == Kind::Finally {
                    try_ctx = self.ctxs[i].try_ctx;
                    break;
                }
                c = self.ctxs[i].parent;
            }
        }
        let method = Some(self.rl_method_of(scope));
        let param_owning =
            original.is_some_and(|l| l.param && self.facts.owning_params.contains(&l.pos));
        let status = if param_owning && status == UNKNOWN {
            NULL
        } else {
            status
        };
        let id = self.leak.ftvs.len();
        self.leak.ftvs.push(Ftv {
            name,
            range,
            var,
            original: original.map(|l| l.var),
            param: original.is_some_and(|l| l.param),
            inner: None,
            outer: None,
            state: 0,
            method,
            scope,
            block_scope,
            try_ctx,
            recorded: None,
            current_assignment: None,
            mod_ctxs: None,
            acquisition: None,
            owning: 0,
            param_owning,
            field: false,
            field_close_exempt: false,
            field_owner: None,
        });
        self.leak.scopes[scope].trackers.push(id);
        if status != 0 {
            flow.mark_null_status(var, status);
        }
        id
    }

    fn rl_attach(&mut self, t: usize, l: &Local) {
        let param_owning = l.param && self.facts.owning_params.contains(&l.pos);
        let f = &mut self.leak.ftvs[t];
        f.original = Some(l.var);
        f.param = l.param;
        f.param_owning = param_owning;
    }

    fn rl_local_range(&self, l: &Local) -> TextRange {
        TextRange::at(l.pos, TextSize::of(l.name.as_str()))
    }

    fn rl_for_local(
        &mut self,
        l: &Local,
        loc: TextRange,
        flow: &mut Flow,
        with_ctx: bool,
        status: u32,
        block_scope: Option<usize>,
    ) -> usize {
        let cur = self.leak.cur.unwrap_or(0);
        let scope = self
            .leak
            .local_scopes
            .get(&l.var.slot)
            .copied()
            .unwrap_or(cur);
        self.rl_ftv(
            Some(l.name.clone()),
            loc,
            scope,
            Some(l),
            flow,
            with_ctx,
            status,
            block_scope,
        )
    }

    pub(super) fn rl_declare_owning_param(&mut self, l: &Local, flow: &mut Flow) {
        if !self.rl_on()
            || !self.opts.leak_owning
            || !self.facts.owning_params.contains(&l.pos)
            || self.leak.locals.contains_key(&l.var.slot)
        {
            return;
        }
        let range = self.rl_local_range(l);
        let t = self.rl_for_local(l, range, flow, true, UNKNOWN, None);
        self.leak.ftvs[t].state |= OWNED_BY_OUTSIDE;
        self.leak.locals.insert(l.var.slot, t);
    }

    fn rl_unassigned(&mut self, range: TextRange, flow: &mut Flow, status: u32) -> usize {
        let scope = self.leak.cur.unwrap_or(0);
        self.rl_ftv(None, range, scope, None, flow, false, status, None)
    }

    fn rl_withdraw(&mut self, t: usize) {
        let scope = self.leak.ftvs[t].scope;
        self.rl_remove_tracking_var(scope, t);
        if let Some(a) = self.leak.ftvs[t].acquisition
            && self.leak.exprs.get(&a) == Some(&t)
        {
            self.leak.exprs.remove(&a);
        }
    }

    fn rl_remove_tracking_var(&mut self, scope: usize, t: usize) {
        if let Some(inner) = self.leak.ftvs[t].inner.take() {
            self.rl_withdraw(inner);
        }
        let mut s = Some(scope);
        while let Some(i) = s {
            if let Some(p) = self.leak.scopes[i].trackers.iter().position(|x| *x == t) {
                self.leak.scopes[i].trackers.remove(p);
                return;
            }
            s = self.leak.scopes[i].parent;
        }
    }

    fn rl_connected(&self, t: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut c = Some(t);
        while let Some(i) = c {
            if out.contains(&i) {
                break;
            }
            out.push(i);
            c = self.leak.ftvs[i].inner;
        }
        let mut c = self.leak.ftvs[t].outer;
        while let Some(i) = c {
            if out.contains(&i) {
                break;
            }
            out.push(i);
            c = self.leak.ftvs[i].outer;
        }
        out
    }

    fn rl_inner_chain(&self, t: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut c = Some(t);
        while let Some(i) = c {
            if out.contains(&i) {
                break;
            }
            out.push(i);
            c = self.leak.ftvs[i].inner;
        }
        out
    }

    fn rl_mark_null_status(&mut self, t: usize, flow: &mut Flow, status: u32) {
        for c in self.rl_connected(t) {
            let v = self.leak.ftvs[c].var;
            flow.mark_null_status(v, status);
            self.mark_finally_null_status(self.cur, v, status);
        }
    }

    fn rl_mark_close(&mut self, t: usize, flow: &mut Flow) {
        for c in self.rl_connected(t) {
            let v = self.leak.ftvs[c].var;
            flow.mark_as_definitely_non_null(v);
            self.leak.ftvs[c].state |= CLOSE_SEEN;
            self.mark_finally_null_status(self.cur, v, NON_NULL);
        }
    }

    fn rl_is_not_owned(&self, t: usize) -> bool {
        if self.opts.leak_owning {
            return self.leak.ftvs[t].owning < 0;
        }
        self.leak.ftvs[t].state & OWNED_BY_OUTSIDE != 0
    }

    fn rl_call_tags(&self, call: &SyntaxNode) -> u8 {
        self.facts
            .owning_calls
            .get(&key(call))
            .map_or(0, |(m, _, _)| *m)
    }

    fn rl_param_tags(&self, call: &SyntaxNode, rank: usize) -> u8 {
        self.facts
            .owning_calls
            .get(&key(call))
            .and_then(|(_, p, _)| p.get(rank.min(p.len().saturating_sub(1))).copied())
            .unwrap_or(0)
    }

    fn rl_field_tags(&self, lhs: &SyntaxNode) -> Option<u8> {
        let lhs = strip(lhs);
        let name = match lhs.kind() {
            NAME_EXPR => lhs.text().to_string(),
            FIELD_ACCESS => {
                let f = ast::FieldAccess::cast(lhs.clone())?;
                if f.receiver()?.syntax().kind() != THIS_EXPR {
                    return None;
                }
                f.name()?.text().to_string()
            }
            _ => return None,
        };
        let name: String = name.chars().filter(|c| !c.is_whitespace()).collect();
        let body = lhs
            .ancestors()
            .find(|a| matches!(a.kind(), CLASS_BODY | ENUM_BODY))?;
        Some(
            self.facts
                .field_tags
                .get(&(body.text_range().start(), name))
                .copied()
                .unwrap_or(0),
        )
    }

    fn rl_field_key(&self, e: &SyntaxNode) -> Option<(ClassId, String)> {
        let e = strip(e);
        match e.kind() {
            NAME_EXPR => {
                if self.local_of(&e).is_some() {
                    return None;
                }
            }
            FIELD_ACCESS => {
                let f = ast::FieldAccess::cast(e.clone())?;
                if strip(f.receiver()?.syntax()).kind() != THIS_EXPR {
                    return None;
                }
            }
            _ => return None,
        }
        let (owner, name, _) = self.facts.field_refs.get(&crate::attr::pref(&e))?;
        Some((*owner, name.clone()))
    }

    fn rl_null_checked_field_key(&self, cond: &SyntaxNode) -> Option<(ClassId, String)> {
        let b = ast::BinaryExpr::cast(strip(cond))?;
        if !matches!(b.op(), Some(EQ2 | NEQ)) {
            return None;
        }
        let lhs = b.lhs()?.syntax().clone();
        let rhs = b.rhs()?.syntax().clone();
        let is_null = |n: &SyntaxNode| {
            ast::Literal::cast(strip(n))
                .and_then(|l| l.kind())
                .is_some_and(|k| k == NULL_KW)
        };
        if is_null(&rhs) {
            self.rl_field_key(&lhs)
        } else if is_null(&lhs) {
            self.rl_field_key(&rhs)
        } else {
            None
        }
    }

    pub(super) fn rl_correlate_null_checked_field(
        &mut self,
        cond: &SyntaxNode,
        then: &Flow,
        other: &mut Flow,
    ) {
        let Some(key) = self.rl_null_checked_field_key(cond) else {
            return;
        };
        let Some(&t) = self.leak.field_trackers.get(&key) else {
            return;
        };
        let var = self.leak.ftvs[t].var;
        let status = then.null_status(var);
        if status == NON_NULL || status == POTENTIALLY_NON_NULL {
            other.mark_null_status(var, status);
        }
    }

    pub(super) fn rl_field_assignment(
        &mut self,
        lhs: &SyntaxNode,
        rhs: &SyntaxNode,
        flow: &mut Flow,
    ) {
        if self.rl_null_typed(rhs) {
            return;
        }
        let Some(t) = self.rl_tracking_variable(rhs, flow) else {
            return;
        };
        let Some(tags) = self.rl_field_tags(lhs) else {
            return;
        };
        if tags & TAG_NOT_OWNING != 0 {
            return;
        }
        if tags & TAG_OWNING != 0 {
            self.rl_mark_null_status(t, flow, NON_NULL);
        } else {
            self.leak.ftvs[t].state |= SHARED_WITH_OUTSIDE;
        }
    }

    fn rl_enclosing_method_tags(&self, node: &SyntaxNode) -> u8 {
        let Some(a) = node
            .ancestors()
            .find(|a| matches!(a.kind(), METHOD_DECL | CONSTRUCTOR_DECL | LAMBDA_EXPR))
        else {
            return 0;
        };
        if a.kind() == LAMBDA_EXPR {
            if ast::LambdaExpr::cast(a.clone())
                .and_then(|l| l.body_block())
                .is_some()
            {
                return 0;
            }
            return self
                .facts
                .lambda_tags
                .get(&crate::attr::pref(&a))
                .copied()
                .unwrap_or(0);
        }
        self.facts
            .method_tags
            .get(&a.text_range().start())
            .copied()
            .unwrap_or(0)
    }

    pub(super) fn rl_passed_to_invocation(
        &mut self,
        call: &SyntaxNode,
        arg: &SyntaxNode,
        rank: usize,
        flow: Flow,
    ) -> Flow {
        if !self.opts.leak_owning {
            return self.rl_passed_to_outside(arg, flow, false);
        }
        let mut flow = flow;
        if let Some(t) = self.rl_tracking_variable(arg, &mut flow) {
            let tags = self.rl_param_tags(call, rank);
            if tags == TAG_OWNING {
                for c in self.rl_connected(t) {
                    let v = self.leak.ftvs[c].var;
                    flow.mark_as_definitely_non_null(v);
                    self.mark_finally_null_status(self.cur, v, NON_NULL);
                    self.leak.ftvs[c].state = OWNED_BY_OUTSIDE;
                }
            } else if tags != TAG_NOT_OWNING {
                self.leak.ftvs[t].state |= SHARED_WITH_OUTSIDE;
            }
        }
        flow
    }

    fn rl_has_definitely_no_resource(&self, t: usize, flow: &Flow) -> bool {
        let Some(o) = self.leak.ftvs[t].original else {
            return false;
        };
        if flow.is_definitely_null(o) {
            return true;
        }
        !(flow.is_definitely_assigned(o) || flow.is_potentially_assigned(o))
    }

    fn rl_aggressive(&self, this: usize, var: Var, flow: &Flow) -> u32 {
        if flow.is_dead_end() {
            return UNKNOWN;
        }
        let status = aggressive_status(flow, var);
        if status & NULL != 0 {
            if status & (NON_NULL | POTENTIALLY_NON_NULL) != 0 {
                return POTENTIALLY_NULL;
            }
            return NULL;
        } else if status & NON_NULL != 0 {
            if status & POTENTIALLY_NULL != 0 {
                return POTENTIALLY_NULL;
            }
            return NON_NULL;
        } else if status & POTENTIALLY_NULL != 0 {
            return POTENTIALLY_NULL;
        } else if status == UNKNOWN && self.leak.ftvs[this].original.is_none() {
            return NULL;
        }
        status
    }

    fn rl_risky(&self, t: usize, flow: &Flow) -> u32 {
        if self.rl_has_definitely_no_resource(t, flow) {
            return 0;
        }
        let status = self.rl_aggressive(t, self.leak.ftvs[t].var, flow);
        if status & (UNKNOWN | NON_NULL) == 0 {
            status
        } else {
            0
        }
    }

    fn rl_record_error_location(&mut self, t: usize, loc: Loc, status: u32) {
        if self.rl_is_not_owned(t) {
            return;
        }
        let rec = self.leak.ftvs[t].recorded.get_or_insert_with(Vec::new);
        if let Some(e) = rec.iter_mut().find(|(l, _)| *l == loc) {
            e.1 = status;
        } else {
            rec.push((loc, status));
        }
    }

    fn rl_name_for_reporting(&self, t: usize, loc: Option<Loc>) -> String {
        let f = &self.leak.ftvs[t];
        match &f.name {
            Some(n) => n.clone(),
            None => {
                if let Some(l) = loc {
                    let a = self.rl_line(f.range.start());
                    let b = self.rl_line(l.range.start());
                    if a != b {
                        return format!("<unassigned Closeable value from line {a}>");
                    }
                }
                "<unassigned Closeable value>".to_string()
            }
        }
    }

    fn rl_report_error(&mut self, t: usize, loc: Option<Loc>, status: u32) -> u32 {
        if self.rl_is_not_owned(t) {
            return 0;
        }
        let state = self.leak.ftvs[t].state;
        let potential = if status == NULL {
            state & CLOSED_IN_NESTED_METHOD != 0
        } else {
            status & (POTENTIALLY_NULL | POTENTIALLY_NON_NULL) != 0
        };
        let name = self.rl_name_for_reporting(t, loc);
        let f_range = self.leak.ftvs[t].range;
        let located = loc.filter(|_| self.leak.ftvs[t].original.is_some());
        if potential {
            if state & (REPORTED_POTENTIAL_LEAK | REPORTED_DEFINITIVE_LEAK) != 0 {
                return 0;
            }
            match located {
                None => self.report(em::POTENTIALLY_UNCLOSED, &[&name], f_range),
                Some(l) => self.report(em::POTENTIALLY_UNCLOSED_AT_EXIT, &[&name], l.range),
            }
        } else {
            if state & REPORTED_DEFINITIVE_LEAK != 0 {
                return 0;
            }
            let shared = state & SHARED_WITH_OUTSIDE != 0;
            match (located, shared) {
                (None, false) => self.report(em::UNCLOSED, &[&name], f_range),
                (None, true) => self.report(em::MANDATORY_CLOSE_NOT_SHOWN, &[&name], f_range),
                (Some(l), false) => self.report(em::UNCLOSED_AT_EXIT, &[&name], l.range),
                (Some(l), true) => {
                    self.report(em::MANDATORY_CLOSE_NOT_SHOWN_AT_EXIT, &[&name], l.range)
                }
            }
        }
        let flag = if potential {
            REPORTED_POTENTIAL_LEAK
        } else {
            REPORTED_DEFINITIVE_LEAK
        };
        if loc.is_none() {
            for c in self.rl_connected(t) {
                self.leak.ftvs[c].state |= flag;
            }
        }
        flag
    }

    fn rl_report_recorded_errors(&mut self, t: usize, mut merged: u32, at_dead_end: bool) -> bool {
        let mut cur = t;
        while self.leak.ftvs[cur].state == 0 {
            match self.leak.ftvs[cur].inner {
                Some(i) if i != cur => cur = i,
                _ => {
                    if at_dead_end && self.rl_never_closed_at_locations(t) {
                        merged = NULL;
                    }
                    if merged & (NULL | POTENTIALLY_NULL | POTENTIALLY_NON_NULL) != 0 {
                        self.rl_report_error(t, None, merged);
                        return true;
                    }
                    break;
                }
            }
        }
        let mut has = false;
        if let Some(rec) = self.leak.ftvs[t].recorded.clone() {
            let mut flags = 0;
            for (loc, status) in rec {
                flags |= self.rl_report_error(t, Some(loc), status);
                has = true;
            }
            if flags != 0 {
                for c in self.rl_inner_chain(t) {
                    self.leak.ftvs[c].state |= flags;
                }
            }
        }
        has
    }

    fn rl_never_closed_at_locations(&self, t: usize) -> bool {
        self.leak.ftvs[t]
            .recorded
            .as_ref()
            .is_none_or(|r| r.iter().all(|(_, s)| *s == NULL))
    }

    fn rl_report_explicit_closing(&mut self, t: usize) {
        let f = &self.leak.ftvs[t];
        if f.field && f.field_close_exempt {
            return;
        }
        if f.param || f.state & CLOSE_SEEN == 0 {
            return;
        }
        if f.state
            & (TWR_EFFECTIVELY_FINAL
                | OWNED_BY_OUTSIDE
                | REPORTED_EXPLICIT_CLOSE
                | FOREACH_ELEMENT_VAR)
            == 0
        {
            let name = f.name.clone().unwrap_or_default();
            let range = f.range;
            self.leak.ftvs[t].state |= REPORTED_EXPLICIT_CLOSE;
            self.report(em::EXPLICITLY_CLOSED_AUTOCLOSEABLE, &[&name], range);
        }
    }

    fn rl_close_tracker_for(&self, scope: usize, slot: u32) -> Option<usize> {
        let mut s = Some(scope);
        while let Some(i) = s {
            for &t in &self.leak.scopes[i].trackers {
                if self.leak.ftvs[t].original.is_some_and(|o| o.slot == slot) {
                    return Some(t);
                }
            }
            s = self.leak.scopes[i].parent;
        }
        None
    }

    fn rl_risky_tracker_at(&self, l: &Local, flow: &Flow) -> Option<usize> {
        let t = *self.leak.locals.get(&l.var.slot)?;
        if flow.null_status(self.leak.ftvs[t].var) != UNKNOWN {
            return Some(t);
        }
        let mut s = self.leak.cur;
        while let Some(i) = s {
            if let Some(tr) = self.rl_close_tracker_for(i, l.var.slot) {
                if self.rl_risky(tr, flow) != 0 {
                    return Some(tr);
                }
                if self.rl_has_definitely_no_resource(tr, flow) {
                    return None;
                }
            }
            s = self.leak.scopes[i].parent;
        }
        None
    }

    fn rl_pick_more_unsafe(
        &mut self,
        a: Option<usize>,
        b: Option<usize>,
        flow: &Flow,
    ) -> Option<usize> {
        let (Some(t1), Some(t2)) = (a, b) else {
            return a.or(b);
        };
        if t1 == t2 {
            return Some(t1);
        }
        let s1 = flow.null_status(self.leak.ftvs[t1].var);
        let s2 = flow.null_status(self.leak.ftvs[t2].var);
        let first = if s1 == NULL || s2 == NON_NULL {
            true
        } else if s1 == NON_NULL || s2 == NULL {
            false
        } else if s1 & POTENTIALLY_NULL != 0 {
            true
        } else {
            s2 & POTENTIALLY_NULL == 0
        };
        if first {
            self.rl_withdraw(t2);
            Some(t1)
        } else {
            self.rl_withdraw(t1);
            Some(t2)
        }
    }

    pub(super) fn rl_tracking_variable(
        &mut self,
        e: &SyntaxNode,
        flow: &mut Flow,
    ) -> Option<usize> {
        if flow.reach_mode() != REACHABLE {
            return None;
        }
        let e = unwrap_assign_cast(e);
        match e.kind() {
            CONDITIONAL_EXPR => {
                let (t, f) = conditional_branches(&e)?;
                let a = self.rl_tracking_variable(&t, flow);
                let b = self.rl_tracking_variable(&f, flow);
                self.rl_pick_more_unsafe(a, b, flow)
            }
            SWITCH_EXPR => {
                let block = ast::SwitchExpr::cast(e.clone())?.block()?;
                for r in switch_results(block.syntax()) {
                    if let Some(t) = self.rl_tracking_variable(&r, flow) {
                        return Some(t);
                    }
                }
                None
            }
            NAME_EXPR => {
                if let Some(l) = self.local_of(&e) {
                    if let Some(t) = self.leak.locals.get(&l.var.slot) {
                        return Some(*t);
                    }
                    if !self.rl_not_white_listed(&e) || self.leak.resources.contains(&l.var.slot) {
                        return None;
                    }
                    let range = self.rl_local_range(&l);
                    let t = self.rl_for_local(&l, range, flow, true, UNKNOWN, None);
                    self.leak.locals.insert(l.var.slot, t);
                    if l.param {
                        self.leak.ftvs[t].state |= OWNED_BY_OUTSIDE;
                    }
                    return Some(t);
                }
                self.rl_field_close_tracker(&e)
            }
            FIELD_ACCESS => {
                let fa = ast::FieldAccess::cast(e.clone())?;
                let recv_ok = match fa.receiver() {
                    None => true,
                    Some(r) => strip(r.syntax()).kind() == THIS_EXPR,
                };
                if !recv_ok {
                    return None;
                }
                self.rl_field_close_tracker(&e)
            }
            NEW_EXPR | METHOD_CALL => self.leak.exprs.get(&key(&e)).copied(),
            _ => None,
        }
    }

    fn rl_field_close_tracker(&self, e: &SyntaxNode) -> Option<usize> {
        let (owner, name, tags) = self.facts.field_refs.get(&crate::attr::pref(e))?;
        if tags & TAG_OWNING == 0 {
            return None;
        }
        self.leak
            .field_trackers
            .get(&(*owner, name.clone()))
            .copied()
    }

    pub(super) fn rl_pre_create_fields(&mut self, method: &SyntaxNode, flow: &mut Flow) {
        if !self.rl_on() {
            return;
        }
        let Some(name_tok) = ast::MethodDecl::cast(method.clone()).and_then(|d| d.name()) else {
            return;
        };
        let Some(fields) = self
            .facts
            .closing_fields
            .get(&name_tok.text_range().start())
            .cloned()
        else {
            return;
        };
        for (owner, name, range) in fields {
            let key = (owner, name.clone());
            if self.leak.field_trackers.contains_key(&key) {
                continue;
            }
            let t = self.rl_ftv(
                Some(format!("this.{name}")),
                range,
                self.leak.cur.unwrap_or(0),
                None,
                flow,
                false,
                NULL,
                None,
            );
            self.leak.ftvs[t].owning = NOT_OWNED;
            self.leak.ftvs[t].field = true;
            self.leak.ftvs[t].field_close_exempt = true;
            self.leak.ftvs[t].field_owner = Some(owner);
            self.leak.field_trackers.insert(key, t);
        }
    }

    fn rl_contains_allocation(&self, e: &SyntaxNode) -> bool {
        let e = strip(e);
        match e.kind() {
            NEW_EXPR => true,
            CONDITIONAL_EXPR => conditional_branches(&e).is_some_and(|(t, f)| {
                self.rl_contains_allocation(&t) || self.rl_contains_allocation(&f)
            }),
            SWITCH_EXPR => ast::SwitchExpr::cast(e.clone())
                .and_then(|s| s.block())
                .is_some_and(|b| {
                    switch_results(b.syntax())
                        .iter()
                        .any(|r| self.rl_contains_allocation(r))
                }),
            CAST_EXPR => cast_operand(&e).is_some_and(|i| self.rl_contains_allocation(&i)),
            METHOD_CALL => {
                self.rl_fluent(&e)
                    && ast::MethodCall::cast(e.clone())
                        .and_then(|m| m.receiver())
                        .is_some_and(|r| self.rl_contains_allocation(r.syntax()))
            }
            _ => false,
        }
    }

    fn rl_fluent(&self, call: &SyntaxNode) -> bool {
        self.facts
            .calls
            .get(&crate::attr::pref(call))
            .is_some_and(|c| c.fluent)
    }

    fn rl_files(&self, e: &SyntaxNode) -> bool {
        let e = strip(e);
        e.kind() == METHOD_CALL
            && self
                .facts
                .calls
                .get(&crate::attr::pref(&e))
                .is_some_and(|c| c.files)
    }

    fn rl_first_arg(node: &SyntaxNode) -> Option<SyntaxNode> {
        node.children()
            .find(|c| c.kind() == ARG_LIST)?
            .children()
            .find(|c| ast::Expr::can_cast(c.kind()))
    }

    pub(super) fn rl_pre_connect(
        &mut self,
        loc: Loc,
        l: &Local,
        rhs: &SyntaxNode,
        flow: &mut Flow,
    ) -> Option<usize> {
        let rhs = strip(rhs);
        let mut tracker = None;
        if self.rl_contains_allocation(&rhs) {
            tracker = self.leak.locals.get(&l.var.slot).copied();
            if tracker.is_none() && !self.rl_null_typed(&rhs) {
                let t = self.rl_for_local(l, loc.range, flow, false, UNKNOWN, None);
                if l.param {
                    self.leak.ftvs[t].state |= OWNED_BY_OUTSIDE;
                }
                tracker = Some(t);
            }
            if let Some(t) = tracker {
                self.leak.ftvs[t].current_assignment = Some(loc);
                self.rl_pre_connect_expr(loc, l, flow, t, &rhs);
            }
        } else if rhs.kind() == METHOD_CALL {
            tracker = self.leak.locals.get(&l.var.slot).copied();
            if let Some(t) = tracker {
                tracker = self.rl_handle_reassignment(flow, t, loc);
            }
            let b = self.rl_bits(&rhs);
            if !self.rl_null_typed(&rhs) && (b & RESOURCE_FREE == 0 || self.rl_files(&rhs)) {
                let t = match tracker {
                    Some(t) => t,
                    None => self.rl_for_local(l, loc.range, flow, false, UNKNOWN, None),
                };
                self.leak.exprs.insert(key(&rhs), t);
                self.leak.ftvs[t].current_assignment = Some(loc);
                tracker = Some(t);
            }
            if let Some(t) = tracker
                && self.rl_call_tags(&rhs) & TAG_NOT_OWNING == 0
            {
                self.leak.ftvs[t].owning = OWNED;
            }
        } else if rhs.kind() == CAST_EXPR
            && let Some(i) = cast_operand(&rhs)
        {
            return self.rl_pre_connect(loc, l, &i, flow);
        }
        tracker
    }

    fn rl_pre_connect_expr(
        &mut self,
        loc: Loc,
        l: &Local,
        flow: &mut Flow,
        tracker: usize,
        e: &SyntaxNode,
    ) {
        let e = strip(e);
        match e.kind() {
            NEW_EXPR => {
                self.leak.exprs.insert(key(&e), tracker);
                if let Some(first) = Self::rl_first_arg(&e)
                    && self.rl_not_white_listed(&first)
                {
                    let inner = self.rl_pre_connect(loc, l, &first, flow);
                    if inner != Some(tracker) && self.leak.ftvs[tracker].inner.is_none() {
                        self.leak.ftvs[tracker].inner = inner;
                    }
                }
            }
            CONDITIONAL_EXPR => {
                if let Some((t, f)) = conditional_branches(&e) {
                    self.rl_pre_connect_expr(loc, l, flow, tracker, &f);
                    self.rl_pre_connect_expr(loc, l, flow, tracker, &t);
                }
            }
            SWITCH_EXPR => {
                if let Some(b) = ast::SwitchExpr::cast(e.clone()).and_then(|s| s.block()) {
                    for r in switch_results(b.syntax()) {
                        self.rl_pre_connect_expr(loc, l, flow, tracker, &r);
                    }
                }
            }
            CAST_EXPR => {
                if let Some(i) = cast_operand(&e) {
                    self.rl_pre_connect(loc, l, &i, flow);
                }
            }
            METHOD_CALL => {
                if self.rl_fluent(&e)
                    && let Some(r) = ast::MethodCall::cast(e.clone()).and_then(|m| m.receiver())
                {
                    self.rl_pre_connect(loc, l, r.syntax(), flow);
                }
            }
            _ => {}
        }
    }

    fn rl_handle_reassignment(&mut self, flow: &Flow, t: usize, loc: Loc) -> Option<usize> {
        let risky = self.rl_risky(t, flow);
        if risky != 0 && loc.kind != LocKind::Decl {
            self.rl_record_error_location(t, loc, risky);
            return None;
        }
        Some(t)
    }

    fn rl_find_close_tracker(&self, arg: &SyntaxNode) -> Option<usize> {
        let mut arg = strip(arg);
        while arg.kind() == ASSIGN_EXPR {
            let a = ast::AssignExpr::cast(arg.clone())?;
            let lhs = strip(a.lhs()?.syntax());
            if lhs.kind() == NAME_EXPR
                && let Some(l) = self.local_of(&lhs)
            {
                return self.leak.locals.get(&l.var.slot).copied();
            }
            arg = strip(a.rhs()?.syntax());
        }
        match arg.kind() {
            NAME_EXPR => {
                let l = self.local_of(&arg)?;
                self.leak.locals.get(&l.var.slot).copied()
            }
            NEW_EXPR | METHOD_CALL => self.leak.exprs.get(&key(&arg)).copied(),
            _ => None,
        }
    }

    fn rl_in_finally_block_of(&self, t: usize) -> bool {
        let Some(tc) = self.leak.ftvs[t].try_ctx else {
            return false;
        };
        let mut c = Some(self.cur);
        while let Some(i) = c {
            if i == tc {
                return true;
            }
            c = self.ctxs[i].parent;
        }
        false
    }

    fn rl_record_first_modification(&mut self, t: usize) -> bool {
        let cur = self.cur;
        let chain: Vec<usize> = {
            let mut v = Vec::new();
            let mut c = Some(cur);
            while let Some(i) = c {
                v.push(i);
                c = self.ctxs[i].parent;
            }
            v
        };
        let f = &mut self.leak.ftvs[t];
        match &mut f.mod_ctxs {
            None => {
                f.mod_ctxs = Some(vec![cur]);
                true
            }
            Some(m) => {
                if chain.iter().any(|c| m.contains(c)) {
                    return false;
                }
                if m.contains(&cur) {
                    false
                } else {
                    m.push(cur);
                    true
                }
            }
        }
    }

    pub(super) fn rl_allocation(&mut self, node: &SyntaxNode, flow: &mut Flow) {
        if flow.reach_mode() != REACHABLE {
            return;
        }
        let k = key(node);
        let bits = self.rl_bits(node);
        if bits & RESOURCE_FREE != 0 {
            if let Some(t) = self.leak.exprs.remove(&k) {
                self.rl_withdraw(t);
            }
        } else if bits & WRAPPER != 0 {
            let first = Self::rl_first_arg(node);
            let mut is_wrapper = true;
            if let Some(first) = first {
                let mut inner = self.rl_find_close_tracker(&first);
                if inner.is_none()
                    && self.opts.leak_owning
                    && strip(&first).kind() == NAME_EXPR
                    && self.local_of(&first).is_some()
                {
                    inner = self.rl_tracking_variable(&first, flow);
                }
                if let Some(mut inner) = inner {
                    let alloc = self.leak.exprs.get(&k).copied();
                    let mut cur = Some(inner);
                    let mut guard = 0;
                    while let Some(c) = cur {
                        if Some(c) == alloc {
                            return;
                        }
                        guard += 1;
                        if guard > 64 {
                            break;
                        }
                        cur = self.leak.ftvs[c].inner;
                    }
                    let mut new_status = NULL;
                    let t = match alloc {
                        None => {
                            let t = self.rl_unassigned(node.text_range(), flow, UNKNOWN);
                            self.leak.exprs.insert(k, t);
                            t
                        }
                        Some(t) => {
                            if let Some(s) = self.leak.cur
                                && let Some(fi) = &self.leak.scopes[s].finally_info
                            {
                                let fs = fi.null_status(self.leak.ftvs[t].var);
                                if fs != UNKNOWN {
                                    new_status = fs;
                                }
                            }
                            t
                        }
                    };
                    if let Some(old) = self.leak.ftvs[t].inner
                        && old != inner
                    {
                        inner = self
                            .rl_pick_more_unsafe(Some(old), Some(inner), flow)
                            .unwrap_or(inner);
                    }
                    self.leak.ftvs[t].inner = Some(inner);
                    self.leak.ftvs[inner].outer = Some(t);
                    let v = self.leak.ftvs[t].var;
                    flow.mark_null_status(v, new_status);
                    if new_status != NULL {
                        let gs = self.leak.ftvs[t].state;
                        for c in self.rl_inner_chain(inner) {
                            let cv = self.leak.ftvs[c].var;
                            flow.mark_null_status(cv, new_status);
                            self.leak.ftvs[c].state |= gs;
                        }
                    }
                    return;
                } else if self.rl_bits(&first) & CLOSEABLE == 0 {
                    is_wrapper = false;
                }
            } else {
                is_wrapper = false;
            }
            if is_wrapper {
                if let Some(t) = self.leak.exprs.remove(&k) {
                    self.rl_withdraw(t);
                }
            } else {
                self.rl_regular_resource(node, flow);
            }
        } else {
            self.rl_regular_resource(node, flow);
        }
    }

    fn rl_regular_resource(&mut self, node: &SyntaxNode, flow: &mut Flow) {
        let k = key(node);
        let preset = self.leak.exprs.get(&k).copied();
        match preset {
            Some(p) if self.leak.ftvs[p].original.is_some() => {
                if self.rl_in_finally_block_of(p) && self.rl_record_first_modification(p) {
                } else {
                    let orig = self.leak.ftvs[p].original;
                    let ca = self.leak.ftvs[p].current_assignment;
                    if let Some(ca) = ca {
                        self.rl_handle_reassignment(flow, p, ca);
                    }
                    if let Some(o) = orig
                        && !self.rl_has_definitely_no_resource(p, flow)
                        && let Some(ca) = ca.filter(|c| c.kind == LocKind::Assign)
                    {
                        let name = self.leak.ftvs[p].name.clone();
                        let param = self.leak.ftvs[p].param;
                        let scope = self.leak.ftvs[p].scope;
                        let cur = self.leak.cur;
                        let l = Local {
                            var: o,
                            name: name.clone().unwrap_or_default(),
                            frame: 0,
                            param,
                            pos: TextSize::default(),
                            resource: false,
                        };
                        let t = self.rl_ftv(name, ca.range, scope, Some(&l), flow, true, NULL, cur);
                        if self.opts.leak_owning {
                            self.leak.ftvs[t].owning = OWNED;
                        }
                        self.leak.exprs.insert(k, t);
                        self.leak.locals.insert(o.slot, t);
                        let mut s = self.leak.cur;
                        let mut fin = None;
                        while let Some(i) = s {
                            if self.leak.scopes[i].finally_info.is_some() {
                                fin = Some(i);
                                break;
                            }
                            s = self.leak.scopes[i].parent;
                        }
                        if let Some(i) = fin {
                            let pv = self.leak.ftvs[p].var;
                            let tv = self.leak.ftvs[t].var;
                            if let Some(fi) = self.leak.scopes[i].finally_info.as_mut() {
                                let st = fi.null_status(pv);
                                fi.mark_null_status(tv, st);
                            }
                        }
                        self.rl_mark_null_status(p, flow, UNKNOWN);
                    }
                }
            }
            _ => {
                let t = self.rl_unassigned(node.text_range(), flow, UNKNOWN);
                self.leak.exprs.insert(k, t);
            }
        }
        if let Some(t) = self.leak.exprs.get(&k).copied() {
            self.rl_mark_null_status(t, flow, NULL);
        }
    }

    pub(super) fn rl_field_receiver_acquisition(&mut self, recv: &SyntaxNode, flow: &mut Flow) {
        if !self.rl_on() || self.opts.leak_owning {
            return;
        }
        let k = key(recv);
        let Some(t) = self.leak.exprs.get(&k).copied() else {
            return;
        };
        if self.leak.ftvs[t].acquisition != Some(k) {
            return;
        }
        self.rl_mark_null_status(t, flow, NULL);
    }

    pub(super) fn rl_acquisition(&mut self, node: &SyntaxNode, flow: Flow) -> Flow {
        let k = key(node);
        if self.rl_fluent(node) {
            let recv = ast::MethodCall::cast(node.clone()).and_then(|m| m.receiver());
            match recv.and_then(|r| self.rl_find_close_tracker(r.syntax())) {
                Some(t) => {
                    self.leak.exprs.insert(k, t);
                }
                None => {
                    self.leak.exprs.remove(&k);
                }
            }
            return flow;
        }
        if self.rl_bits(node) & RESOURCE_FREE != 0 && !self.rl_files(node) {
            if let Some(t) = self.leak.exprs.remove(&k) {
                self.rl_withdraw(t);
            }
            return flow;
        }
        if self.opts.leak_owning {
            let mut flow = flow;
            let tags = self.rl_call_tags(node);
            let initial = if tags == TAG_NOT_OWNING {
                NON_NULL
            } else {
                NULL
            };
            let t = match self.leak.exprs.get(&k).copied() {
                None => {
                    let t = self.rl_unassigned(trimmed_call_range(node), &mut flow, initial);
                    self.leak.ftvs[t].owning = owning_state(tags, OWNED_PER_DEFAULT);
                    self.leak.exprs.insert(k, t);
                    t
                }
                Some(t) => {
                    let v = self.leak.ftvs[t].var;
                    flow.mark_null_status(v, initial);
                    t
                }
            };
            self.leak.ftvs[t].acquisition = Some(k);
            return flow;
        }
        if let Some(t) = self.leak.exprs.remove(&k) {
            self.rl_withdraw(t);
            return flow;
        }
        let mut flow = flow;
        let t = self.rl_unassigned(trimmed_call_range(node), &mut flow, UNKNOWN);
        self.leak.exprs.insert(k, t);
        self.leak.ftvs[t].acquisition = Some(k);
        self.leak.ftvs[t].state |= SHARED_WITH_OUTSIDE;
        let mut outside = flow.unconditional_copy();
        outside.mark_as_definitely_non_null(self.leak.ftvs[t].var);
        self.rl_mark_null_status(t, &mut flow, NULL);
        Flow::conditional(Flow::U(outside), flow)
    }

    fn rl_record_this_super_close(&mut self, flow: &mut Flow, declaring: Option<ClassId>) {
        let here = self.leak.cur.map(|c| self.rl_method_of(c));
        let owned_chain;
        let chain = match declaring {
            Some(d) => {
                owned_chain = self
                    .facts
                    .supers
                    .get(&d)
                    .cloned()
                    .unwrap_or_else(|| vec![d]);
                Some(&owned_chain)
            }
            None => None,
        };
        let mut ids: Vec<usize> = self
            .leak
            .field_trackers
            .iter()
            .filter(|((owner, _), t)| {
                self.leak.ftvs[**t].method == here && chain.is_none_or(|c| c.contains(owner))
            })
            .map(|(_, &t)| t)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        for t in ids {
            self.rl_mark_close(t, flow);
        }
    }

    pub(super) fn rl_record_calling_close(&mut self, target: &SyntaxNode, flow: &mut Flow) {
        let s = strip(target);
        if matches!(s.kind(), THIS_EXPR | SUPER_EXPR) {
            return;
        }
        if let Some(t) = self.rl_tracking_variable(target, flow) {
            let here = self.leak.cur.map(|c| self.rl_method_of(c));
            let m = self.leak.ftvs[t].method;
            if m.is_none() || m == here {
                self.rl_mark_close(t, flow);
            } else {
                self.leak.ftvs[t].state |= CLOSED_IN_NESTED_METHOD;
            }
        }
    }

    pub(super) fn rl_twr_close(&mut self, target: &SyntaxNode, flow: &mut Flow) {
        if let Some(t) = self.rl_tracking_variable(target, flow) {
            let here = self.leak.cur.map(|c| self.rl_method_of(c));
            if self.leak.ftvs[t].method == here {
                self.rl_mark_close(t, flow);
            } else {
                self.leak.ftvs[t].state |= CLOSED_IN_NESTED_METHOD;
            }
            self.leak.ftvs[t].state |= TWR_EFFECTIVELY_FINAL;
        }
    }

    pub(super) fn rl_twr_local(&mut self, l: &Local, keep: bool) {
        if let Some(t) = self.leak.locals.get(&l.var.slot).copied() {
            self.rl_withdraw(t);
            if !keep {
                self.leak.locals.remove(&l.var.slot);
            }
        }
    }

    pub(super) fn rl_method_ref_close(&mut self, lhs: &SyntaxNode, flow: &mut Flow) {
        if let Some(t) = self.rl_tracking_variable(lhs, flow) {
            self.leak.ftvs[t].state |= CLOSED_IN_NESTED_METHOD;
        }
    }

    pub(super) fn rl_passed_to_outside(&mut self, e: &SyntaxNode, flow: Flow, owned: bool) -> Flow {
        let mut flow = flow;
        let Some(t) = self.rl_tracking_variable(e, &mut flow) else {
            return flow;
        };
        let unmarked = if owned { None } else { Some(flow.clone()) };
        let flag = if owned {
            OWNED_BY_OUTSIDE
        } else {
            SHARED_WITH_OUTSIDE
        };
        let here = self.leak.cur.map(|c| self.rl_method_of(c));
        for c in self.rl_connected(t) {
            self.leak.ftvs[c].state |= flag;
            if here != self.leak.ftvs[c].method {
                self.leak.ftvs[c].state |= CLOSED_IN_NESTED_METHOD;
            }
            self.rl_mark_null_status(c, &mut flow, NON_NULL);
        }
        match unmarked {
            None => flow,
            Some(u) => Flow::U(Flow::conditional(flow, u).unconditional_inits()),
        }
    }

    pub(super) fn rl_clean_up_after_assignment(&mut self, field: bool, e: &SyntaxNode) {
        if field && self.opts.leak_owning {
            return;
        }
        let e = unwrap_assign_cast(e);
        match e.kind() {
            NEW_EXPR | METHOD_CALL => {
                let k = key(&e);
                if let Some(t) = self.leak.exprs.get(&k).copied()
                    && self.leak.ftvs[t].original.is_none()
                {
                    self.rl_withdraw(t);
                    self.leak.exprs.remove(&k);
                }
            }
            _ => {
                if field
                    && e.kind() == NAME_EXPR
                    && let Some(l) = self.local_of(&e)
                    && let Some(t) = self.leak.locals.get(&l.var.slot).copied()
                {
                    self.rl_withdraw(t);
                }
            }
        }
    }

    pub(super) fn rl_clean_up_unassigned(&mut self, node: &SyntaxNode, flow: &Flow) {
        self.rl_clean_up_unassigned_at(node, flow, false);
    }

    fn rl_clean_up_unassigned_at(&mut self, node: &SyntaxNode, flow: &Flow, missing_owning: bool) {
        let Some(s) = self.leak.cur else {
            return;
        };
        if self.leak.scopes[s].trackers.is_empty() {
            return;
        }
        let mut nodes: Vec<SyntaxNode> = std::iter::once(node.clone())
            .chain(node.descendants().skip(1))
            .filter(|n| matches!(n.kind(), METHOD_CALL | NEW_EXPR))
            .collect();
        nodes.sort_by_key(|n| n.text_range().start());
        for n in nodes {
            let k = key(&n);
            let Some(t) = self.leak.exprs.get(&k).copied() else {
                continue;
            };
            if self.leak.ftvs[t].original.is_some() {
                continue;
            }
            let status = self.rl_risky(t, flow);
            if status != 0 {
                let loc = Loc {
                    range: if n.kind() == METHOD_CALL {
                        trimmed_call_range(&n)
                    } else {
                        n.text_range()
                    },
                    kind: LocKind::Other,
                };
                let flag = self.rl_report_error(t, Some(loc), status);
                for c in self.rl_connected(t) {
                    self.leak.ftvs[c].state |= flag;
                }
            } else if missing_owning && self.opts.leak_owning {
                let name = self.facts.owning_simple.clone();
                self.report(
                    em::SHOULD_MARK_METHOD_AS_OWNING,
                    &[&name],
                    node.text_range(),
                );
            }
            self.rl_withdraw(t);
            if n.kind() == NEW_EXPR {
                self.leak.exprs.remove(&k);
            }
        }
    }

    pub(super) fn rl_resource_assignment(
        &mut self,
        upstream: &Flow,
        flow: &mut Flow,
        loc: Loc,
        rhs: &SyntaxNode,
        l: &Local,
    ) {
        let mut previous = self.rl_risky_tracker_at(l, upstream);
        let mut disconnected = None;
        match previous {
            Some(p) => {
                if self.rl_risky(p, upstream) != 0 {
                    disconnected = Some(p);
                }
            }
            None => previous = self.leak.locals.get(&l.var.slot).copied(),
        }
        let rhs_s = strip(rhs);
        'rhs: {
            if self.rl_null_typed(&rhs_s) {
                break 'rhs;
            }
            let rhs_track = self.rl_tracking_variable(&rhs_s, flow);
            if let Some(rt) = rhs_track {
                match self.leak.locals.get(&l.var.slot).copied() {
                    None => {
                        if self.leak.ftvs[rt].original.is_some() || self.leak.ftvs[rt].field {
                            self.leak.locals.insert(l.var.slot, rt);
                        }
                        if self.leak.ftvs[rt].current_assignment == Some(loc) {
                            self.leak.ftvs[rt].state &=
                                !(SHARED_WITH_OUTSIDE | OWNED_BY_OUTSIDE | FOREACH_ELEMENT_VAR);
                        }
                    }
                    Some(lt) => {
                        if matches!(
                            rhs_s.kind(),
                            NEW_EXPR | CONDITIONAL_EXPR | SWITCH_EXPR | METHOD_CALL
                        ) {
                            if Some(rt) == disconnected {
                                return;
                            }
                            if lt == rt && self.rl_is_not_owned(rt) {
                                let t = self.rl_for_local(
                                    l,
                                    loc.range,
                                    flow,
                                    true,
                                    NULL,
                                    self.leak.cur,
                                );
                                self.leak.locals.insert(l.var.slot, t);
                                break 'rhs;
                            }
                        }
                        self.leak.locals.insert(l.var.slot, rt);
                        self.rl_attach(rt, l);
                    }
                }
            } else if let Some(p) = previous {
                let reuse = match self.leak.ftvs[p].try_ctx {
                    Some(tc) => {
                        let mut c = Some(self.cur);
                        let mut found = false;
                        while let Some(i) = c {
                            if i == tc {
                                found = true;
                                break;
                            }
                            c = self.ctxs[i].parent;
                        }
                        !found
                    }
                    None => true,
                };
                if reuse {
                    if self.leak.ftvs[p].state
                        & (SHARED_WITH_OUTSIDE | OWNED_BY_OUTSIDE | FOREACH_ELEMENT_VAR)
                        == 0
                        && flow.has_null_info_for(self.leak.ftvs[p].var)
                    {
                        self.rl_mark_null_status(p, flow, NULL);
                    }
                    match self.rl_analyse_closeable_expression(flow, l, loc, &rhs_s, Some(p)) {
                        Some(t) => {
                            self.leak.locals.insert(l.var.slot, t);
                        }
                        None => {
                            self.leak.locals.remove(&l.var.slot);
                        }
                    }
                }
            } else {
                let rt = self.rl_analyse_closeable_expression(flow, l, loc, &rhs_s, None);
                if let Some(rt) = rt {
                    self.leak.locals.insert(l.var.slot, rt);
                    self.rl_attach(rt, l);
                    if !self.opts.leak_owning
                        && self.leak.ftvs[rt].state
                            & (SHARED_WITH_OUTSIDE | OWNED_BY_OUTSIDE | FOREACH_ELEMENT_VAR)
                            == 0
                    {
                        self.rl_mark_null_status(rt, flow, NULL);
                    }
                }
            }
        }
        if let Some(d) = disconnected {
            let inner_here = self.leak.ftvs[d]
                .inner
                .filter(|i| Some(self.leak.ftvs[*i].scope) == self.leak.cur);
            if let Some(i) = inner_here {
                self.leak.ftvs[i].outer = None;
                if let Some(s) = self.leak.cur {
                    self.leak.scopes[s].trackers.retain(|x| *x != d);
                }
            } else {
                let st = self.rl_risky(d, upstream);
                if st != 0 {
                    self.rl_record_error_location(d, loc, st);
                }
            }
        }
    }

    fn rl_analyse_closeable_expression(
        &mut self,
        flow: &mut Flow,
        l: &Local,
        loc: Loc,
        e: &SyntaxNode,
        previous: Option<usize>,
    ) -> Option<usize> {
        let e = unwrap_assign_cast(e);
        if e.kind() == LITERAL {
            return None;
        }
        if e.kind() == CONDITIONAL_EXPR {
            let (t, f) = conditional_branches(&e)?;
            let a = self.rl_analyse_closeable_expression(flow, l, loc, &t, previous);
            let b = self.rl_analyse_closeable_expression(flow, l, loc, &f, previous);
            return self.rl_pick_more_unsafe(a, b, flow);
        }
        if e.kind() == SWITCH_EXPR {
            let block = ast::SwitchExpr::cast(e.clone())?.block()?;
            let mut most = None;
            for r in switch_results(block.syntax()) {
                let c = self.rl_analyse_closeable_expression(flow, l, loc, &r, previous);
                most = self.rl_pick_more_unsafe(most, c, flow);
            }
            return most;
        }
        let mut producer = false;
        if self.rl_bits(&e) & RESOURCE_FREE != 0 {
            if self.rl_files(&e) {
                producer = true;
            } else {
                return None;
            }
        }
        match e.kind() {
            NEW_EXPR => {
                let t = self.leak.exprs.get(&key(&e)).copied()?;
                self.leak.ftvs[t].original?;
                return Some(t);
            }
            METHOD_CALL | ARRAY_ACCESS => {
                if self.rl_files(&e) {
                    return Some(self.rl_for_local(l, loc.range, flow, true, NULL, None));
                }
                if self.opts.leak_owning && e.kind() == METHOD_CALL {
                    let status = if self.rl_call_tags(&e) & TAG_NOT_OWNING != 0 {
                        NON_NULL
                    } else {
                        NULL
                    };
                    return Some(self.rl_for_local(l, loc.range, flow, true, status, None));
                }
                let t = self.rl_for_local(l, loc.range, flow, true, POTENTIALLY_NULL, None);
                if !producer && !self.opts.leak_owning {
                    self.leak.ftvs[t].state |= SHARED_WITH_OUTSIDE;
                }
                return Some(t);
            }
            FIELD_ACCESS if !self.opts.leak_owning => {
                let t = self.rl_for_local(l, loc.range, flow, true, UNKNOWN, None);
                self.leak.ftvs[t].state |= OWNED_BY_OUTSIDE;
                return Some(t);
            }
            NAME_EXPR if self.local_of(&e).is_none() && !self.opts.leak_owning => {
                let t = self.rl_for_local(l, loc.range, flow, true, UNKNOWN, None);
                self.leak.ftvs[t].state |= OWNED_BY_OUTSIDE;
                return Some(t);
            }
            LAMBDA_EXPR => {
                return Some(self.rl_for_local(l, loc.range, flow, true, NULL, None));
            }
            _ => {}
        }
        if let Some(t) = self.leak.locals.get(&l.var.slot) {
            return Some(*t);
        }
        let _ = previous;
        let t = self.rl_for_local(l, loc.range, flow, true, UNKNOWN, None);
        if let Some(rl) = self.local_of(&e)
            && rl.param
        {
            self.leak.ftvs[t].state |= OWNED_BY_OUTSIDE;
        }
        Some(t)
    }

    pub(super) fn rl_correlate_if_else(&mut self, then: &mut Flow, other: &mut Flow) {
        let mut s = self.leak.cur;
        while let Some(si) = s {
            let trackers = self.leak.scopes[si].trackers.clone();
            for (i, &t) in trackers.iter().enumerate() {
                let tv = self.leak.ftvs[t].var;
                let Some(orig) = self.leak.ftvs[t].original else {
                    let in_then = then.has_null_info_for(tv);
                    let in_else = other.has_null_info_for(tv);
                    if in_then && !in_else {
                        let st = then.null_status(tv);
                        other.mark_null_status(tv, st);
                    } else if !in_then && in_else {
                        let st = other.null_status(tv);
                        then.mark_null_status(tv, st);
                    }
                    continue;
                };
                if then.is_definitely_non_null(tv) && other.is_definitely_null(orig) {
                    other.mark_as_definitely_non_null(tv);
                } else if other.is_definitely_non_null(tv) && then.is_definitely_null(orig) {
                    then.mark_as_definitely_non_null(tv);
                } else {
                    if then.is_dead_end() || other.is_dead_end() {
                        continue;
                    }
                    for &t2 in &trackers[i + 1..] {
                        if self.leak.ftvs[t2].original != Some(orig) {
                            continue;
                        }
                        let v2 = self.leak.ftvs[t2].var;
                        let s1t = then.has_null_info_for(tv);
                        let s1e = other.has_null_info_for(tv);
                        let s2t = then.has_null_info_for(v2);
                        let s2e = other.has_null_info_for(v2);
                        let new_status = if !s1t && s1e && s2t && !s2e {
                            merge_null_status(then.null_status(v2), other.null_status(tv))
                        } else if s1t && !s1e && !s2t && s2e {
                            merge_null_status(then.null_status(tv), other.null_status(v2))
                        } else {
                            continue;
                        };
                        then.mark_null_status(tv, new_status);
                        other.mark_null_status(tv, new_status);
                        self.leak.locals.insert(orig.slot, t);
                        then.mark_null_status(v2, NON_NULL);
                        other.mark_null_status(v2, NON_NULL);
                    }
                }
            }
            s = self.leak.scopes[si].parent;
        }
    }

    pub(super) fn rl_mark_foreach_element(&mut self, l: &Local) {
        if let Some(t) = self.leak.locals.get(&l.var.slot).copied() {
            self.leak.ftvs[t].state |= FOREACH_ELEMENT_VAR;
        }
    }

    pub(super) fn rl_return_expression(&mut self, e: &SyntaxNode, flow: Flow) -> Flow {
        let mut flow = flow;
        let tags = self.rl_enclosing_method_tags(e);
        let mut without_owning = false;
        if let Some(t) = self.rl_tracking_variable(e, &mut flow) {
            let mut delegating = true;
            if self.opts.leak_owning {
                without_owning = tags == 0;
                delegating = tags & TAG_NOT_OWNING == 0;
            }
            let here = self.leak.cur.map(|c| self.rl_method_of(c));
            if here != self.leak.ftvs[t].method && delegating {
                self.leak.ftvs[t].state |= CLOSED_IN_NESTED_METHOD;
            }
            if delegating {
                flow = self.rl_passed_to_outside(e, flow, true);
            }
        }
        self.rl_clean_up_unassigned_at(e, &flow, without_owning);
        flow
    }

    pub(super) fn rl_set_finally_info(&mut self, scope: Option<usize>, info: Ufi) {
        if let Some(s) = scope {
            self.leak.scopes[s].finally_info = Some(info);
        }
    }

    fn rl_is_last_in_method(&self, scope: usize, loc: Option<Loc>) -> bool {
        let Some(loc) = loc else {
            return false;
        };
        let m = self.rl_method_of(scope);
        let Some(body) = self.leak.scopes[m].body.as_ref() else {
            return false;
        };
        Self::rl_last_in(body, loc.range)
    }

    fn rl_last_in(stmts: &[SyntaxNode], range: TextRange) -> bool {
        let Some(last) = stmts.last() else {
            return false;
        };
        if crate::unused::stmt_range(last) == range || last.text_range() == range {
            return true;
        }
        if last.kind() == TRY_STMT
            && let Some(t) = ast::TryStmt::cast(last.clone())
        {
            let block = match t.finally().and_then(|f| f.body()) {
                Some(f) if f.statements().next().is_some() => Some(f),
                _ if t.catches().next().is_some() => None,
                _ => t.body(),
            };
            if let Some(b) = block {
                let inner: Vec<SyntaxNode> = b.statements().map(|s| s.syntax().clone()).collect();
                return Self::rl_last_in_block(&inner, range);
            }
        }
        false
    }

    fn rl_last_in_block(stmts: &[SyntaxNode], range: TextRange) -> bool {
        let Some(last) = stmts.last() else {
            return false;
        };
        if crate::unused::stmt_range(last) == range || last.text_range() == range {
            return true;
        }
        match last.kind() {
            BLOCK => ast::Block::cast(last.clone()).is_some_and(|b| {
                let inner: Vec<SyntaxNode> = b.statements().map(|s| s.syntax().clone()).collect();
                Self::rl_last_in_block(&inner, range)
            }),
            TRY_STMT => Self::rl_last_in(std::slice::from_ref(last), range),
            _ => false,
        }
    }

    fn rl_next_for_reporting(
        &self,
        set: &mut Vec<usize>,
        stage: &mut u8,
        scope: usize,
        at_exit: bool,
    ) -> Option<usize> {
        loop {
            match *stage {
                0 => {
                    if let Some(p) = set.iter().position(|t| self.leak.ftvs[*t].outer.is_none()) {
                        return Some(set.remove(p));
                    }
                    *stage = 1;
                }
                1 => {
                    if let Some(p) = set.iter().position(|t| {
                        self.leak.ftvs[*t]
                            .outer
                            .is_some_and(|o| self.leak.ftvs[o].scope == scope && !set.contains(&o))
                    }) {
                        return Some(set.remove(p));
                    }
                    *stage = 2;
                }
                2 => {
                    let mut i = 0;
                    while i < set.len() {
                        let t = set[i];
                        if let Some(o) = self.leak.ftvs[t].outer
                            && !set.contains(&o)
                        {
                            let os = self.leak.ftvs[o].scope;
                            let mut cs = self.leak.scopes[scope].parent;
                            let mut enclosing = false;
                            while let Some(c) = cs {
                                if c == os {
                                    enclosing = true;
                                    break;
                                }
                                cs = self.leak.scopes[c].parent;
                            }
                            if enclosing {
                                break;
                            }
                            return Some(set.remove(i));
                        }
                        i += 1;
                    }
                    *stage = 3;
                }
                _ => {
                    if at_exit && !set.is_empty() {
                        return Some(set.remove(0));
                    }
                    return None;
                }
            }
        }
    }

    fn rl_merge_close_status(&self, scope: usize, mut status: u32, var: Var, outer: usize) -> u32 {
        let mut cur = scope;
        loop {
            if status == NON_NULL {
                return status;
            }
            if let Some(fi) = &self.leak.scopes[cur].finally_info {
                let fs = fi.null_status(var);
                if fs == NON_NULL {
                    return fs;
                }
                if fs != NULL && fi.has_null_info_for(var) {
                    status = POTENTIALLY_NULL;
                }
            }
            if cur == outer {
                return status;
            }
            match self.leak.scopes[cur].parent {
                Some(p) => cur = p,
                None => return status,
            }
        }
    }

    fn rl_most_specific_status(
        &self,
        t: usize,
        flow: &Flow,
        scope: usize,
        location_scope: Option<usize>,
    ) -> u32 {
        let mut status = UNKNOWN;
        for c in self.rl_inner_chain(t) {
            let v = self.leak.ftvs[c].var;
            let mut st = self.rl_aggressive(t, v, flow);
            if let Some(ls) = location_scope {
                st = self.rl_merge_close_status(ls, st, v, scope);
            }
            if st == NON_NULL {
                status = st;
                break;
            } else if status == NULL || status == UNKNOWN {
                status = st;
            }
        }
        status
    }

    fn rl_closed_in_finally_of_enclosing(&self, t: usize, scope: usize) -> bool {
        let v = self.leak.ftvs[t].var;
        let mut s = Some(scope);
        while let Some(i) = s {
            if self.leak.scopes[i]
                .finally_info
                .as_ref()
                .is_some_and(|f| f.is_definitely_non_null(v))
            {
                return true;
            }
            s = self.leak.scopes[i].parent;
        }
        false
    }

    fn rl_record_exit_against_resource(
        &mut self,
        ctx: usize,
        flow: &Flow,
        t: usize,
        loc: Loc,
    ) -> bool {
        if self.ctxs[ctx].kind != Kind::Loop {
            return false;
        }
        let v = self.leak.ftvs[t].var;
        if flow.is_definitely_non_null(v) {
            return false;
        }
        if flow.is_definitely_null(v) {
            let name = self.rl_name_for_reporting(t, Some(loc));
            let shared = self.leak.ftvs[t].state & SHARED_WITH_OUTSIDE != 0;
            if shared {
                self.rl_report_at(
                    t,
                    em::MANDATORY_CLOSE_NOT_SHOWN_AT_EXIT,
                    em::MANDATORY_CLOSE_NOT_SHOWN,
                    &name,
                    loc,
                );
            } else {
                self.rl_report_at(t, em::UNCLOSED_AT_EXIT, em::UNCLOSED, &name, loc);
            }
            return true;
        }
        if flow.is_potentially_null(v) {
            let name = self.rl_name_for_reporting(t, Some(loc));
            self.rl_report_at(
                t,
                em::POTENTIALLY_UNCLOSED_AT_EXIT,
                em::POTENTIALLY_UNCLOSED,
                &name,
                loc,
            );
            return true;
        }
        let scope = self.leak.cur.unwrap_or(0);
        self.ctxs[ctx]
            .resource_exits
            .push((t, loc, scope, flow.unconditional_copy()));
        true
    }

    fn rl_report_at(
        &mut self,
        t: usize,
        located: merapi_diag::MessageKey,
        plain: merapi_diag::MessageKey,
        name: &str,
        loc: Loc,
    ) {
        if self.leak.ftvs[t].original.is_none() {
            let range = self.leak.ftvs[t].range;
            self.report(plain, &[name], range);
        } else {
            self.report(located, &[name], loc.range);
        }
    }

    pub(super) fn rl_deferred_exits(&mut self, ci: usize, incoming: &Ufi, defer: bool) {
        let exits = std::mem::take(&mut self.ctxs[ci].resource_exits);
        for (t, loc, scope, info) in exits {
            let mut f = incoming.clone();
            f.add_info_from(&info, false);
            let flow = Flow::U(f);
            if defer {
                if self.rl_has_definitely_no_resource(t, &flow)
                    || self.rl_closed_in_finally_of_enclosing(t, scope)
                {
                    continue;
                }
                if let Some(p) = self.ctxs[ci].parent {
                    self.rl_record_exit_against_resource(p, &flow, t, loc);
                }
                continue;
            }
            let v = self.leak.ftvs[t].var;
            if flow.null_status(v) == NON_NULL {
                continue;
            }
            if self.rl_has_definitely_no_resource(t, &flow)
                || self.rl_closed_in_finally_of_enclosing(t, scope)
            {
                continue;
            }
            let home = self.leak.ftvs[t].scope;
            let location_scope = if self.opts.leak_owning {
                None
            } else {
                Some(scope)
            };
            let status = self.rl_most_specific_status(t, &flow, home, location_scope);
            self.rl_record_error_location(t, loc, status);
            self.rl_report_recorded_errors(t, status, flow.reach_mode() != REACHABLE);
        }
    }

    pub(super) fn rl_check_unclosed(
        &mut self,
        scope: usize,
        flow: &Flow,
        ctx: Option<usize>,
        loc: Option<Loc>,
        location_scope: Option<usize>,
        ret: Option<&SyntaxNode>,
    ) {
        if !self.opts.leak {
            return;
        }
        let exit_at_end =
            loc.is_some() && location_scope == Some(scope) && self.rl_is_last_in_method(scope, loc);
        let sc = &self.leak.scopes[scope];
        let is_method_scope = sc.method;
        let has_desc_trackers = loc.is_none() && sc.method && {
            let mut stack: Vec<usize> = sc.children.clone();
            let mut found = false;
            while let Some(child) = stack.pop() {
                if !self.leak.scopes[child].trackers.is_empty() {
                    found = true;
                    break;
                }
                stack.extend(self.leak.scopes[child].children.iter().copied());
            }
            found
        };
        if (sc.trackers.is_empty() && !has_desc_trackers) || (!sc.method && exit_at_end) {
            if loc.is_some()
                && let Some(p) = sc.parent
                && !sc.lambda
            {
                self.rl_check_unclosed(p, flow, ctx, loc, location_scope, ret);
            }
            return;
        }
        if loc.is_some() && flow.reach_mode() != 0 {
            return;
        }
        let mut flow_m = flow.clone();
        let return_var = match ret {
            Some(r) => self.rl_tracking_variable(r, &mut flow_m),
            None => None,
        };
        let flow = &flow_m;
        let mut set = self.leak.scopes[scope].trackers.clone();
        if loc.is_none() && is_method_scope {
            let mut stack: Vec<usize> = self.leak.scopes[scope].children.clone();
            while let Some(child) = stack.pop() {
                for t in &self.leak.scopes[child].trackers {
                    if !set.contains(t) {
                        set.push(*t);
                    }
                }
                stack.extend(self.leak.scopes[child].children.iter().copied());
            }
        }
        let mut stage = 0u8;
        while let Some(t) = self.rl_next_for_reporting(&mut set, &mut stage, scope, loc.is_some()) {
            if let Some(rv) = return_var
                && self.rl_inner_chain(t).contains(&rv)
            {
                if self.opts.leak_owning {
                    let tags = ret.map_or(0, |r| self.rl_enclosing_method_tags(r));
                    if tags & TAG_OWNING == 0 {
                        let original_param = self.leak.ftvs[t].original.is_some()
                            && self.leak.ftvs[t].param
                            && !self.leak.ftvs[t].param_owning;
                        if original_param {
                            self.leak.ftvs[t].state |= SHARED_WITH_OUTSIDE;
                        } else if tags & TAG_NOT_OWNING == 0 {
                            if let Some(l) = loc {
                                let name = self.facts.owning_simple.clone();
                                self.report(em::SHOULD_MARK_METHOD_AS_OWNING, &[&name], l.range);
                            }
                            self.rl_withdraw(t);
                        }
                        if !exit_at_end {
                            continue;
                        }
                    } else {
                        self.leak.ftvs[t].state |= SHARED_WITH_OUTSIDE;
                    }
                } else {
                    self.leak.ftvs[t].state |= REPORTED_DEFINITIVE_LEAK;
                    continue;
                }
            }
            if self.leak.ftvs[t].field {
                let state = self.leak.ftvs[t].state;
                if state & REPORTED_DEFINITIVE_LEAK == 0
                    && state & REPORTED_POTENTIAL_LEAK == 0
                    && !(loc.is_some() && self.rl_has_definitely_no_resource(t, flow))
                {
                    let status = self.rl_most_specific_status(t, flow, scope, location_scope);
                    let nested = state & CLOSED_IN_NESTED_METHOD != 0;
                    let potential = if status == NULL {
                        nested
                    } else {
                        status & (POTENTIALLY_NULL | POTENTIALLY_NON_NULL) != 0
                    };
                    if potential {
                        let name = self.leak.ftvs[t].name.clone().unwrap_or_default();
                        let range = self.leak.ftvs[t].range;
                        self.report(em::POTENTIALLY_UNCLOSED, &[&name], range);
                        self.leak.ftvs[t].state |= REPORTED_POTENTIAL_LEAK;
                    } else if status == NULL {
                        let name = self.leak.ftvs[t].name.clone().unwrap_or_default();
                        let range = self.leak.ftvs[t].range;
                        if state & SHARED_WITH_OUTSIDE != 0 {
                            self.report(em::MANDATORY_CLOSE_NOT_SHOWN, &[&name], range);
                        } else {
                            self.report(em::UNCLOSED, &[&name], range);
                        }
                        self.leak.ftvs[t].state |= REPORTED_DEFINITIVE_LEAK;
                    }
                }
                continue;
            }
            if loc.is_some() && self.rl_has_definitely_no_resource(t, flow) {
                continue;
            }
            let state = self.leak.ftvs[t].state;
            let mut blame = loc;
            if state & (SHARED_WITH_OUTSIDE | CLOSE_SEEN) == 0
                && let Some(ls) = location_scope
                && self.rl_is_last_in_method(ls, loc)
            {
                blame = None;
            }
            if let (Some(b), Some(c)) = (blame, ctx)
                && self.rl_record_exit_against_resource(c, flow, t, b)
            {
                continue;
            }
            if self.leak.ftvs[t].recorded.is_none()
                && let Some(bs) = self.leak.ftvs[t].block_scope
                && self.rl_closed_in_finally_of_enclosing(t, bs)
            {
                continue;
            }
            let mut status = self.rl_most_specific_status(t, flow, scope, location_scope);
            if status == NULL {
                if self.leak.ftvs[t].state & CLOSED_IN_NESTED_METHOD != 0 {
                    status = POTENTIALLY_NULL;
                } else {
                    self.rl_report_resource_leak(t, blame, status, exit_at_end);
                    continue;
                }
            }
            if (blame.is_none() || exit_at_end)
                && self.rl_report_recorded_errors(t, status, flow.reach_mode() != REACHABLE)
            {
                continue;
            }
            if status == POTENTIALLY_NULL {
                self.rl_report_resource_leak(t, blame, status, exit_at_end);
            } else if status == NON_NULL {
                self.rl_report_explicit_closing(t);
            }
        }
        if loc.is_none() || exit_at_end {
            let locals = self.leak.scopes[scope].locals.clone();
            for l in locals {
                self.leak.locals.remove(&l);
            }
            self.leak.scopes[scope].trackers.clear();
        }
    }

    fn rl_report_resource_leak(&mut self, t: usize, loc: Option<Loc>, status: u32, now: bool) {
        match loc {
            Some(l) if !now && self.leak.ftvs[t].original.is_some() => {
                self.rl_record_error_location(t, l, status)
            }
            _ => {
                self.rl_report_error(t, loc, status);
            }
        }
    }

    pub(super) fn rl_exit(&mut self, flow: &Flow, loc: Loc, ret: Option<&SyntaxNode>) {
        if let Some(s) = self.leak.cur {
            self.rl_check_unclosed(s, flow, Some(self.cur), Some(loc), Some(s), ret);
        }
    }

    pub(super) fn rl_end_of_block(&mut self, flow: &Flow) {
        if let Some(s) = self.leak.cur {
            self.rl_check_unclosed(s, flow, None, None, None, None);
        }
    }
}

fn trimmed_call_range(n: &SyntaxNode) -> TextRange {
    crate::unused::trimmed_range(n)
}

fn merge_null_status(a: u32, b: u32) -> u32 {
    if a == b {
        return a;
    }
    let mut status = 0;
    for s in [a, b] {
        status |= match s {
            NULL => POTENTIALLY_NULL,
            NON_NULL => POTENTIALLY_NON_NULL,
            UNKNOWN => POTENTIALLY_UNKNOWN,
            other => other,
        };
    }
    let c = compute_null_status(0, status);
    if c > 0 { c } else { UNKNOWN }
}
