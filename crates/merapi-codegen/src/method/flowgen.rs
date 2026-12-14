use merapi_check::ir::*;
use merapi_classfile::Opcode;
use merapi_classfile::write::{Insn, Label, TargetInfo};
use merapi_model::{ModuleId, PrimitiveType, Type};
use merapi_span::{Symbol, TextSize};

use super::{
    Cond, CondOp, Env, FinData, FinKind, HandlerEntry, JumpEnv, MethodGen, SwitchExprCx, width,
};
use crate::state::{State, VT};

#[derive(Clone, Copy)]
enum TryBody<'u> {
    Block(&'u Block),
    Twr(&'u [Resource], &'u Block, TextSize),
    Close(&'u Resource, u16),
}

#[derive(Clone, Copy)]
enum Handler<'u> {
    User(&'u Catch),
    TwrRethrow(&'u Resource, u16, TextSize),
    Suppress(&'u Resource),
}

type Pos = (Label, usize);

struct TryPositions {
    body_end: TextSize,
    end: TextSize,
    fin_first: TextSize,
    fin_end: TextSize,
}

fn first_stat_pos(b: &Block) -> TextSize {
    b.stmts.first().map(|s| s.pos).unwrap_or(b.end)
}

impl<'a, 'u> MethodGen<'a, 'u> {
    fn pos_here(&mut self) -> Pos {
        let l = self.here();
        self.mark_entry(l);
        (l, self.insns)
    }

    pub(super) fn alloc_temp(&mut self, ty: &Type) -> u16 {
        let slot = self.next_reg;
        let w = width(ty);
        self.next_reg += w;
        self.max_reg = self.max_reg.max(self.next_reg);
        let needed = self.next_reg as usize;
        if self.lvar.len() < needed {
            self.lvar.resize(needed, None);
        }
        self.lvar[slot as usize] = Some(VT::of(ty, self.model));
        if w == 2 {
            self.lvar[slot as usize + 1] = None;
        }
        self.state.define(slot as usize, false);
        slot
    }

    pub(super) fn has_finally(&self) -> bool {
        self.envs.iter().any(|e| match e {
            Env::Fin(i) => {
                let f = &self.fins[*i];
                f.active && matches!(f.kind, FinKind::Block(_) | FinKind::TwrClose(..))
            }
            Env::Target(_) => false,
        })
    }

    fn fins_to(&self, target: Option<TargetId>) -> Vec<usize> {
        let mut out = Vec::new();
        for e in self.envs.iter().rev() {
            match e {
                Env::Fin(i) => out.push(*i),
                Env::Target(t) => {
                    if Some(*t) == target {
                        break;
                    }
                }
            }
        }
        out
    }

    pub(super) fn unwind(&mut self, target: Option<TargetId>) {
        self.unwind_twr_nullable = false;
        for id in self.fins_to(target) {
            self.gen_finalizer(id);
            self.unwind_twr_nullable =
                matches!(self.fins[id].kind, FinKind::TwrClose(r, _, _) if !r.non_null);
        }
    }

    pub(super) fn end_gaps(&mut self, target: Option<TargetId>) {
        for id in self.fins_to(target) {
            self.end_gap(id);
        }
    }

    fn end_gap(&mut self, id: usize) {
        if self.fins[id].gaps.len() % 2 == 1 {
            let p = self.pos_here();
            self.fins[id].gaps.push(p);
        }
    }

    fn with_outer_env(&mut self, id: usize, f: impl FnOnce(&mut Self)) {
        let index = self.fins[id].env_index;
        let saved = self.envs.split_off(index);
        f(self);
        self.envs.extend(saved);
    }

    fn gen_finalizer(&mut self, id: usize) {
        if !self.alive || !self.fins[id].active {
            return;
        }
        match self.fins[id].kind {
            FinKind::Empty => {
                let p = self.pos_here();
                self.fins[id].gaps.push(p);
            }
            FinKind::Block(b) => {
                let p = self.pos_here();
                self.fins[id].gaps.push(p);
                self.with_outer_env(id, |g| g.gen_block(b));
            }
            FinKind::TwrClose(r, slot, pos) => {
                let p = self.pos_here();
                self.fins[id].gaps.push(p);
                self.stat_begin(pos);
                self.with_outer_env(id, |g| g.gen_close_checked(r, slot));
            }
            FinKind::Sync(slot) => {
                let obj = self.model.object_class();
                let ty = Type::class(obj);
                self.load_local(slot, &ty);
                self.op(Opcode::Monitorexit, 1, None);
                let p = self.pos_here();
                self.fins[id].gaps.push(p);
            }
        }
    }

    fn register_catch(&mut self, start: Pos, end: Pos, handler: Pos, catch_type: u16) {
        self.handlers.push(HandlerEntry {
            start,
            end,
            handler,
            catch_type,
        });
    }

    fn entry_with(&mut self, state: &State, pushed: VT) -> Pos {
        self.fresh.clear();
        self.flush_goto();
        let label = self.code.here();
        self.mark_bound(label);
        self.mark_entry(label);
        self.state = state.clone();
        self.state.push(pushed);
        self.alive = true;
        self.sync_var_ranges(label);
        self.frame_here(label);
        (label, self.insns)
    }

    fn throwable(&self) -> Type {
        Type::class(
            self.model
                .enter_class(ModuleId::UNNAMED, "java/lang/Throwable"),
        )
    }

    fn handler_types(&mut self, h: &Handler<'u>) -> Vec<u16> {
        match h {
            Handler::User(c) => c
                .types
                .iter()
                .filter(|(t, _)| !matches!(t, Type::Error))
                .map(|(t, _)| {
                    let t = t.clone();
                    self.class_ref(&t)
                })
                .collect(),
            _ => vec![self.pool.class("java/lang/Throwable")],
        }
    }

    fn handler_vt(&self, h: &Handler<'u>) -> VT {
        match h {
            Handler::User(c) => self.vt(&self.local_ty(c.param)),
            _ => VT::Ref(Symbol::intern("java/lang/Throwable")),
        }
    }

    fn gen_try(
        &mut self,
        body: TryBody<'u>,
        handlers: &[Handler<'u>],
        fin: FinKind<'u>,
        is_try: bool,
        pos: TryPositions,
    ) {
        let limit = self.open_scope();
        let id = self.fins.len();
        self.fins.push(FinData {
            kind: fin,
            gaps: Vec::new(),
            active: true,
            env_index: self.envs.len(),
        });
        self.envs.push(Env::Fin(id));
        let start = self.pos_here();
        let state_try = self.state.clone();
        match body {
            TryBody::Block(b) => self.gen_block(b),
            TryBody::Twr(res, b, p) => self.gen_twr_block(res, b, p),
            TryBody::Close(r, slot) => self.gen_close(r, slot),
        }
        let end = self.pos_here();
        let gaps = self.fins[id].gaps.clone();
        self.stat_begin(pos.body_end);
        self.gen_finalizer(id);
        self.stat_begin(pos.end);
        let mut exit = Vec::new();
        if !(start.1 == end.1 && is_try) {
            exit.extend(self.branch(Opcode::Goto));
        }
        self.end_gap(id);
        if matches!(self.fins[id].kind, FinKind::TwrClose(..)) {
            self.fins[id].active = false;
        }
        let has_fin = self.fins[id].active && !matches!(self.fins[id].kind, FinKind::Empty);
        if start.1 != end.1 {
            for (i, h) in handlers.iter().enumerate() {
                let vt = self.handler_vt(h);
                let handler = self.entry_with(&state_try, vt);
                let types = self.handler_types(h);
                if let Handler::User(c) = h {
                    let mut seq = 0;
                    for ((ty, _), annos) in c.types.iter().zip(c.annos.iter()) {
                        if matches!(ty, Type::Error) {
                            continue;
                        }
                        let ct = self.class_ref(ty);
                        for (anno, path, _) in annos {
                            self.catch_annos.push((
                                (self.table_seq(), c.param.index() as u32, 0, seq),
                                (
                                    anno.clone(),
                                    path.clone(),
                                    0x42,
                                    TargetInfo::Catch {
                                        start: start.0,
                                        catch_type: ct,
                                    },
                                ),
                            ));
                            seq += 1;
                        }
                    }
                }
                let mut s = start;
                let mut k = 0;
                while k < gaps.len() {
                    for &t in &types {
                        self.register_catch(s, gaps[k], handler, t);
                    }
                    if k + 1 < gaps.len() {
                        s = gaps[k + 1];
                    }
                    k += 2;
                }
                if s.1 < end.1 {
                    for &t in &types {
                        self.register_catch(s, end, handler, t);
                    }
                }
                self.gen_handler(h);
                self.gen_finalizer(id);
                if has_fin || i + 1 < handlers.len() {
                    self.stat_begin(pos.end);
                    exit.extend(self.branch(Opcode::Goto));
                }
                self.end_gap(id);
            }
        }
        if has_fin && (start.1 != end.1 || !is_try) {
            self.next_reg = self.max_reg;
            let throwable = self.throwable();
            let catchall = self.entry_with(&state_try, VT::of(&throwable, self.model));
            let all_gaps = self.fins[id].gaps.clone();
            let mut startseg = start;
            let mut k = 0;
            while k + 1 < all_gaps.len() {
                self.register_catch(startseg, all_gaps[k], catchall, 0);
                startseg = all_gaps[k + 1];
                k += 2;
            }
            self.stat_begin(pos.fin_first);
            let exc = self.alloc_temp(&throwable);
            self.store_local(exc, &throwable);
            self.gen_finalizer(id);
            self.stat_begin(pos.fin_end);
            self.load_local(exc, &throwable);
            if let Some(&gap) = self.fins[id].gaps.get(k) {
                self.handlers.push(HandlerEntry {
                    start: startseg,
                    end: gap,
                    handler: catchall,
                    catch_type: 0,
                });
            }
            self.op(Opcode::Athrow, 1, None);
            self.alive = false;
        }
        self.resolve(exit);
        self.envs.pop();
        self.close_scope(limit);
    }

    fn gen_handler(&mut self, h: &Handler<'u>) {
        match *h {
            Handler::User(c) => {
                self.stat_begin(c.pos);
                let limit = self.open_scope();
                let slot = self.declare(c.param, false);
                let ty = self.local_ty(c.param);
                self.store_local(slot, &ty);
                self.gen_block(&c.body);
                self.close_scope(limit);
                self.stat_begin(c.body.end);
            }
            Handler::TwrRethrow(r, var, try_pos) => {
                self.stat_begin(try_pos);
                let throwable = self.throwable();
                let limit = self.open_scope();
                let t = self.declare(r.primary, false);
                self.store_local(t, &throwable);
                let mut skip = Vec::new();
                if !r.non_null {
                    let ty = self.local_ty(r.var);
                    self.load_local(var, &ty);
                    skip.extend(self.branch(Opcode::Ifnull));
                }
                self.gen_try(
                    TryBody::Close(r, var),
                    &[Handler::Suppress(r)],
                    FinKind::Empty,
                    true,
                    TryPositions {
                        body_end: try_pos,
                        end: try_pos,
                        fin_first: try_pos,
                        fin_end: try_pos,
                    },
                );
                self.resolve(skip);
                self.load_local(t, &throwable);
                self.op(Opcode::Athrow, 1, None);
                self.alive = false;
                self.close_scope(limit);
            }
            Handler::Suppress(r) => {
                let throwable = self.throwable();
                let limit = self.open_scope();
                let x = self.declare(r.suppressed, false);
                self.store_local(x, &throwable);
                let t = self.slot(r.primary);
                self.load_local(t, &throwable);
                self.load_local(x, &throwable);
                let i = self.pool.method_ref(
                    "java/lang/Throwable",
                    "addSuppressed",
                    "(Ljava/lang/Throwable;)V",
                );
                self.op_const(Opcode::Invokevirtual, i, 2, None);
                self.close_scope(limit);
            }
        }
    }

    fn gen_close(&mut self, r: &'u Resource, slot: u16) {
        let ty = self.local_ty(r.var);
        self.load_local(slot, &ty);
        let i = self.member_ref(&r.close, false);
        match r.close_kind {
            InvokeKind::Interface => {
                self.emit(Insn::InvokeInterface { index: i, count: 1 }, 1, None)
            }
            InvokeKind::Static => self.op_const(Opcode::Invokestatic, i, 1, None),
            InvokeKind::Special => self.op_const(Opcode::Invokespecial, i, 1, None),
            InvokeKind::Virtual => self.op_const(Opcode::Invokevirtual, i, 1, None),
        }
    }

    fn gen_close_checked(&mut self, r: &'u Resource, slot: u16) {
        if r.non_null {
            self.gen_close(r, slot);
            return;
        }
        let ty = self.local_ty(r.var);
        self.load_local(slot, &ty);
        let skip: Vec<Label> = self.branch(Opcode::Ifnull).into_iter().collect();
        self.gen_close(r, slot);
        self.resolve(skip);
    }

    fn gen_twr_block(&mut self, res: &'u [Resource], body: &'u Block, try_pos: TextSize) {
        let limit = self.open_scope();
        let r = &res[0];
        self.stat_begin(if r.declared { r.pos } else { try_pos });
        self.gen_expr(&r.init);
        let slot = self.declare(r.var, false);
        let ty = self.local_ty(r.var);
        self.store_local(slot, &ty);
        let inner = if res.len() > 1 {
            TryBody::Twr(&res[1..], body, try_pos)
        } else {
            TryBody::Block(body)
        };
        self.gen_try(
            inner,
            &[Handler::TwrRethrow(r, slot, try_pos)],
            FinKind::TwrClose(r, slot, body.end),
            true,
            TryPositions {
                body_end: body.end,
                end: body.end,
                fin_first: body.end,
                fin_end: body.end,
            },
        );
        self.close_scope(limit);
    }

    pub(super) fn gen_try_stmt(&mut self, t: &'u TryStmt, try_pos: TextSize) {
        if t.resources.is_empty()
            && t.catches.is_empty()
            && t.finalizer.as_ref().is_some_and(|f| f.stmts.is_empty())
        {
            self.gen_block(&t.body);
            return;
        }
        if !t.resources.is_empty() && t.catches.is_empty() && t.finalizer.is_none() {
            self.gen_twr_block(&t.resources, &t.body, try_pos);
            return;
        }
        let body = if t.resources.is_empty() {
            TryBody::Block(&t.body)
        } else {
            TryBody::Twr(&t.resources, &t.body, try_pos)
        };
        let handlers: Vec<Handler<'u>> = t.catches.iter().map(Handler::User).collect();
        let fin = match &t.finalizer {
            Some(f) => FinKind::Block(f),
            None => FinKind::Empty,
        };
        let (fin_first, fin_end) = match &t.finalizer {
            Some(f) => (first_stat_pos(f), f.end),
            None => (t.end, t.end),
        };
        self.gen_try(
            body,
            &handlers,
            fin,
            true,
            TryPositions {
                body_end: t.body.end,
                end: t.end,
                fin_first,
                fin_end,
            },
        );
    }

    pub(super) fn gen_synchronized(&mut self, lock: &'u Expr, temp: LocalId, body: &'u Block) {
        let limit = self.open_scope();
        self.gen_expr(lock);
        let top = self.state.top().cloned().unwrap_or(VT::Null);
        self.op(Opcode::Dup, 0, Some(top));
        let slot = self.declare(temp, false);
        let ty = self.local_ty(temp);
        self.store_local(slot, &ty);
        self.op(Opcode::Monitorenter, 1, None);
        self.gen_try(
            TryBody::Block(body),
            &[],
            FinKind::Sync(slot),
            false,
            TryPositions {
                body_end: body.end,
                end: body.end,
                fin_first: body.end,
                fin_end: body.end,
            },
        );
        self.close_scope(limit);
    }

    pub(super) fn gen_assert(
        &mut self,
        cond: &'u Expr,
        detail: Option<&'u Expr>,
        ctor: &MemberRef,
    ) {
        if cond.constant.as_ref().and_then(Const::as_bool) == Some(true) {
            return;
        }
        let i = self
            .pool
            .field_ref(self.assertions_owner.as_str(), "$assertionsDisabled", "Z");
        self.op_const(Opcode::Getstatic, i, 0, Some(VT::Int));
        let first = Cond::new(CondOp::Op(Opcode::Ifne)).negate();
        let c = if cond.constant.as_ref().and_then(Const::as_bool) == Some(false) {
            first
        } else {
            let false_jumps = self.jump_false(&first);
            self.resolve(first.true_jumps);
            let mut r = self.gen_cond(cond).negate();
            let mut merged = false_jumps;
            merged.append(&mut r.false_jumps);
            Cond {
                op: r.op,
                true_jumps: r.true_jumps,
                false_jumps: merged,
            }
        };
        let else_chain = self.jump_false(&c);
        if !c.is_false() {
            self.resolve(c.true_jumps);
            let label = self.here();
            let class = self.pool.class(self.model.class_name(ctor.owner).as_str());
            self.op_const(Opcode::New, class, 0, Some(VT::Uninit(label)));
            self.op(Opcode::Dup, 0, Some(VT::Uninit(label)));
            if let Some(d) = detail {
                self.gen_expr(d);
            }
            self.stat_begin(cond.pos);
            let i = self.member_ref(ctor, false);
            self.op_const(Opcode::Invokespecial, i, detail.iter().count() + 1, None);
            let vt = self.vt(&Type::class(ctor.owner));
            self.mark_initialized(&VT::Uninit(label), vt);
            self.op(Opcode::Athrow, 1, None);
            self.alive = false;
        }
        self.resolve(else_chain);
    }

    pub fn gen_assertions_probe(&mut self, pos: TextSize) {
        self.stat_begin(pos);
        let i = self
            .pool
            .field_ref(self.assertions_owner.as_str(), "$assertionsDisabled", "Z");
        self.op_const(Opcode::Getstatic, i, 0, Some(VT::Int));
        let c = Cond::new(CondOp::Op(Opcode::Ifne));
        let else_chain = self.jump_false(&c);
        self.resolve(c.true_jumps);
        self.resolve(else_chain);
    }

    pub fn gen_assertions_init(&mut self, pos: TextSize, status_class: Symbol) {
        self.stat_begin(pos);
        let name = self.class_name;
        let c = self.pool.class(status_class.as_str());
        self.emit(
            Insn::Ldc {
                index: c,
                wide: false,
            },
            0,
            Some(VT::Ref(Symbol::intern("java/lang/Class"))),
        );
        let i = self
            .pool
            .method_ref("java/lang/Class", "desiredAssertionStatus", "()Z");
        self.op_const(Opcode::Invokevirtual, i, 1, Some(VT::Int));
        let c = Cond::new(CondOp::Op(Opcode::Ifne)).negate();
        self.load_cond(c);
        let f = self
            .pool
            .field_ref(name.as_str(), "$assertionsDisabled", "Z");
        self.op_const(Opcode::Putstatic, f, 1, None);
    }

    fn bind_entry(&mut self, label: Label, state: &State) {
        self.fresh.clear();
        self.flush_goto();
        self.mark_entry(label);
        self.code.bind(label);
        self.mark_bound(label);
        self.state = state.clone();
        self.alive = true;
        self.sync_var_ranges(label);
        self.frame_here(label);
    }

    fn emit_switch(&mut self, keys: &[(i32, usize)], ncases: usize) -> (Vec<Label>, Label, State) {
        let labels: Vec<Label> = (0..ncases).map(|_| self.code.new_label()).collect();
        let default = self.code.new_label();
        for &label in &labels {
            self.mark_entry(label);
        }
        self.mark_entry(default);
        let nlabels = keys.len() as i64;
        let (lo, hi) = keys.iter().fold((i32::MAX, i32::MIN), |(lo, hi), (k, _)| {
            (lo.min(*k), hi.max(*k))
        });
        let table_space = 4 + (hi as i64 - lo as i64 + 1);
        let table_time = 3;
        let lookup_space = 3 + 2 * nlabels;
        let lookup_time = nlabels;
        let table = nlabels > 0 && table_space + 3 * table_time <= lookup_space + 3 * lookup_time;
        let insn = if table {
            let mut targets = vec![default; (hi as i64 - lo as i64 + 1) as usize];
            for (k, c) in keys {
                targets[(*k as i64 - lo as i64) as usize] = labels[*c];
            }
            Insn::TableSwitch {
                default,
                low: lo,
                targets,
            }
        } else {
            let mut pairs: Vec<(i32, Label)> = keys.iter().map(|(k, c)| (*k, labels[*c])).collect();
            pairs.sort_by_key(|p| p.0);
            Insn::LookupSwitch { default, pairs }
        };
        self.emit(insn, 1, None);
        let state = self.state.clone();
        self.alive = false;
        (labels, default, state)
    }

    fn gen_cases(&mut self, target: TargetId, cases: &'u [Case], keys: &[(i32, usize)]) {
        let (labels, default, state_switch) = self.emit_switch(keys, cases.len());
        self.targets.insert(target, JumpEnv::at(self.next_reg));
        self.envs.push(Env::Target(target));
        let mut default_bound = false;
        for (i, c) in cases.iter().enumerate() {
            self.bind_entry(labels[i], &state_switch);
            if c.is_default {
                self.code.bind(default);
                self.mark_bound(default);
                default_bound = true;
            }
            for s in &c.stmts {
                match &s.kind {
                    StmtKind::Local { local, .. } if !self.alive => {
                        self.declare(*local, false);
                    }
                    _ => self.gen_stmt(s),
                }
            }
            if c.rule && self.alive {
                match c.stmts.last() {
                    Some(Stmt {
                        kind: StmtKind::Block(b),
                        ..
                    }) => self.stat_begin(b.end),
                    Some(s) => self.stat_begin(s.pos),
                    None => {}
                }
            }
            if c.rule
                && self.alive
                && let Some(l) = self.branch(Opcode::Goto)
            {
                self.add_exit(target, l, false);
            }
            {
                let tail_exit = i + 1 == cases.len()
                    && !self.restart_used.contains(&target)
                    && self.pending_goto.is_some_and(|l| {
                        self.targets
                            .get(&target)
                            .is_some_and(|env| env.breaks.contains(&l))
                    });
                if !tail_exit {
                    self.flush_goto();
                }
                let end = self.code.here();
                let bindings = match self.scopes.last_mut() {
                    Some(scope) => {
                        let taken = std::mem::take(scope);
                        let mut kept = Vec::with_capacity(taken.len());
                        let mut out = Vec::new();
                        for v in taken {
                            if v.kind == VarKind::Binding {
                                out.push(v);
                            } else {
                                kept.push(v);
                            }
                        }
                        *scope = kept;
                        out
                    }
                    None => Vec::new(),
                };
                for v in bindings {
                    self.close_var(v, end);
                }
            }
        }
        self.envs.pop();
        let env = self.targets.remove(&target).unwrap_or_default();
        if default_bound {
            self.deferred_breaks.extend(env.breaks);
        } else {
            self.resolve(env.breaks);
            self.bind_entry(default, &state_switch);
        }
    }

    pub(super) fn gen_switch(&mut self, sw: &'u SwitchStmt) {
        let outer_deferred = std::mem::take(&mut self.deferred_breaks);
        let limit = self.open_scope();
        if sw.info.restart {
            let start = self.entry_point();
            self.restarts.insert(sw.target, start);
        }
        match sw.kind {
            SwitchKind::Int => {
                self.gen_expr(&sw.selector);
                if sw.cases.is_empty() {
                    self.op(Opcode::Pop, 1, None);
                } else {
                    let keys: Vec<(i32, usize)> = sw
                        .cases
                        .iter()
                        .enumerate()
                        .flat_map(|(i, c)| {
                            c.labels
                                .iter()
                                .filter_map(move |(k, _)| k.as_int().map(|k| (k, i)))
                        })
                        .collect();
                    self.gen_cases(sw.target, &sw.cases, &keys);
                }
            }
            SwitchKind::String => self.gen_string_switch(sw),
        }
        self.restarts.remove(&sw.target);
        if self.restart_used.remove(&sw.target) {
            self.fresh.clear();
            self.flush_goto();
        }
        self.close_scope(limit);
        let breaks = std::mem::replace(&mut self.deferred_breaks, outer_deferred);
        let bound = self
            .switch_exprs
            .last()
            .filter(|c| c.target == sw.target)
            .map_or(limit.0, |c| c.base.min(limit.0)) as usize;
        for l in &breaks {
            if let Some((st, _)) = self.pending.get_mut(l) {
                for slot in bound..st.defined.len() {
                    st.defined[slot] = false;
                }
            }
        }
        self.resolve(breaks);
        if self
            .switch_exprs
            .last()
            .is_some_and(|c| c.target == sw.target)
        {
            self.stat_begin(if sw.info.endpos_lost { sw.pos } else { sw.end });
        }
    }

    fn yield_vt(&self, sw: &SwitchStmt, ty: &Type) -> VT {
        let mut found: Option<VT> = None;
        let mut same = true;
        let mut visit = |v: &Expr| {
            let vt = self.vt(&v.ty);
            match &found {
                None => found = Some(vt),
                Some(f) if *f != vt => same = false,
                _ => {}
            }
        };
        for c in &sw.cases {
            for st in &c.stmts {
                yields_of(st, sw.target, &mut visit);
            }
        }
        match found {
            Some(vt) if same && vt != VT::Null => vt,
            _ => self.vt(ty),
        }
    }

    fn begin_switch_expr(&mut self, sw: &'u SwitchStmt, ty: &Type, cond: bool) {
        let mut stash = Vec::new();
        let base = self.next_reg;
        let mut result = None;
        if cases_have_try(&sw.cases) {
            let stack = self.state.stack.clone();
            for vt in stack.iter().rev() {
                let t = vt_type(vt, self.model);
                let slot = self.alloc_temp(&t);
                self.lvar[slot as usize] = Some(vt.clone());
                self.store_local(slot, &t);
                stash.push((slot, t));
            }
            stash.reverse();
            if !cond {
                let slot = self.alloc_temp(ty);
                result = Some((slot, ty.clone()));
            }
        }
        let exit_vt = self.yield_vt(sw, ty);
        self.switch_exprs.push(SwitchExprCx {
            target: sw.target,
            stash,
            base,
            result,
            exit_vt,
            cond: cond.then(|| (Vec::new(), Vec::new())),
        });
    }

    pub(super) fn gen_switch_expr(&mut self, sw: &'u SwitchStmt, ty: &Type) {
        let limit = self.open_scope();
        self.begin_switch_expr(sw, ty, false);
        self.gen_switch(sw);
        self.switch_exprs.pop();
        self.close_scope(limit);
    }

    pub(super) fn gen_switch_cond(&mut self, sw: &'u SwitchStmt) -> Cond {
        let limit = self.open_scope();
        let boolean = Type::Primitive(PrimitiveType::Boolean);
        self.begin_switch_expr(sw, &boolean, true);
        self.gen_switch(sw);
        let cx = self.switch_exprs.pop();
        self.close_scope(limit);
        let (true_jumps, false_jumps) = cx.and_then(|c| c.cond).unwrap_or_default();
        Cond {
            op: CondOp::Always,
            true_jumps,
            false_jumps,
        }
    }

    fn reload_stash(&mut self, index: usize) {
        let stash = self.switch_exprs[index].stash.clone();
        for (slot, t) in stash {
            self.load_local(slot, &t);
        }
    }

    pub(super) fn gen_yield(&mut self, target: TargetId, value: &'u Expr) {
        let Some(index) = self.switch_exprs.iter().rposition(|c| c.target == target) else {
            self.gen_expr(value);
            return;
        };
        if self.switch_exprs[index].cond.is_some() {
            let c = self.gen_cond(value);
            let false_jumps = self.jump_false(&c);
            self.resolve(c.true_jumps);
            let saved = self.pending_line;
            self.unwind(Some(target));
            self.pending_line = saved;
            self.reload_stash(index);
            let true_jumps: Vec<Label> = self.branch(Opcode::Goto).into_iter().collect();
            for &l in &true_jumps {
                self.exclude_exit(target, l);
            }
            self.end_gaps(Some(target));
            self.resolve(false_jumps);
            self.unwind(Some(target));
            self.pending_line = saved;
            self.reload_stash(index);
            let false_jumps: Vec<Label> = self.branch(Opcode::Goto).into_iter().collect();
            for &l in &false_jumps {
                self.exclude_exit(target, l);
            }
            if let Some((t, f)) = self.switch_exprs[index].cond.as_mut() {
                t.extend(true_jumps);
                f.extend(false_jumps);
            }
            self.end_gaps(Some(target));
            return;
        }
        self.gen_expr(value);
        let exit_vt = self.switch_exprs[index].exit_vt.clone();
        if let Some(top) = self.state.stack.last_mut() {
            *top = exit_vt;
        }
        let result = self.switch_exprs[index].result.clone();
        if let Some((slot, t)) = &result {
            self.store_local(*slot, t);
        }
        let saved = self.pending_line;
        self.unwind(Some(target));
        self.pending_line = saved;
        if self.alive {
            self.reload_stash(index);
            if let Some((slot, t)) = &result {
                self.load_local(*slot, t);
            }
            if let Some(l) = self.branch(Opcode::Goto) {
                self.add_exit(target, l, false);
            }
        }
        self.end_gaps(Some(target));
    }

    fn gen_string_switch(&mut self, sw: &'u SwitchStmt) {
        let string = Type::class(
            self.model
                .enter_class(ModuleId::UNNAMED, "java/lang/String"),
        );
        let int = Type::Primitive(PrimitiveType::Int);
        self.gen_expr(&sw.selector);
        if sw.cases.is_empty() {
            let top = self.state.top().cloned().unwrap_or(VT::Null);
            self.op(Opcode::Dup, 0, Some(top));
            let i = self.pool.method_ref(
                "java/util/Objects",
                "requireNonNull",
                "(Ljava/lang/Object;)Ljava/lang/Object;",
            );
            self.op_const(
                Opcode::Invokestatic,
                i,
                1,
                Some(VT::Ref(Symbol::intern("java/lang/Object"))),
            );
            self.op(Opcode::Pop, 1, None);
            self.op(Opcode::Pop, 1, None);
            return;
        }
        let Some([s_var, tmp_var]) = sw.temps else {
            return;
        };
        let s = self.declare(s_var, false);
        self.store_local(s, &string);
        self.push_const(&Const::Int(-1), &int);
        let tmp = self.declare(tmp_var, false);
        self.store_local(tmp, &int);
        let mut positions: Vec<(Vec<u16>, i32)> = Vec::new();
        let mut hashes: Vec<(i32, Vec<usize>)> = Vec::new();
        let mut position = 0i32;
        for c in &sw.cases {
            for (k, _) in &c.labels {
                if let Const::String(units) = k {
                    let units: Vec<u16> = units.to_vec();
                    let h = units
                        .iter()
                        .fold(0i32, |h, &u| h.wrapping_mul(31).wrapping_add(u as i32));
                    let idx = positions.len();
                    positions.push((units, position));
                    match hashes.iter_mut().find(|(hh, _)| *hh == h) {
                        Some((_, v)) => v.push(idx),
                        None => hashes.push((h, vec![idx])),
                    }
                }
                position += 1;
            }
            if c.is_default {
                position += 1;
            }
        }
        self.load_local(s, &string);
        let i = self.pool.method_ref("java/lang/String", "hashCode", "()I");
        self.op_const(Opcode::Invokevirtual, i, 1, Some(VT::Int));
        if hashes.is_empty() {
            self.op(Opcode::Pop, 1, None);
        } else {
            self.gen_hash_switch(s, tmp, &positions, &hashes);
        }
        self.load_local(tmp, &int);
        let mut keys = Vec::new();
        let mut position = 0i32;
        for (i, c) in sw.cases.iter().enumerate() {
            for _ in &c.labels {
                keys.push((position, i));
                position += 1;
            }
            if c.is_default {
                position += 1;
            }
        }
        self.gen_cases(sw.target, &sw.cases, &keys);
    }

    fn gen_hash_switch(
        &mut self,
        s: u16,
        tmp: u16,
        positions: &[(Vec<u16>, i32)],
        hashes: &[(i32, Vec<usize>)],
    ) {
        let string = Type::class(
            self.model
                .enter_class(ModuleId::UNNAMED, "java/lang/String"),
        );
        let int = Type::Primitive(PrimitiveType::Int);
        let keys: Vec<(i32, usize)> = hashes
            .iter()
            .enumerate()
            .map(|(i, (h, _))| (*h, i))
            .collect();
        let (labels, default, state_switch) = self.emit_switch(&keys, hashes.len());
        let mut exits = Vec::new();
        let equals = self
            .pool
            .method_ref("java/lang/String", "equals", "(Ljava/lang/Object;)Z");
        for (ci, (_, group)) in hashes.iter().enumerate() {
            self.bind_entry(labels[ci], &state_switch);
            let mut done = Vec::new();
            for (n, &idx) in group.iter().rev().enumerate() {
                let (units, pos) = positions[idx].clone();
                self.load_local(s, &string);
                let c = self.pool.string_utf16(&units);
                self.emit(
                    Insn::Ldc {
                        index: c,
                        wide: false,
                    },
                    0,
                    Some(VT::Ref(Symbol::intern("java/lang/String"))),
                );
                self.op_const(Opcode::Invokevirtual, equals, 2, Some(VT::Int));
                let else_chain: Vec<Label> = self.branch(Opcode::Ifeq).into_iter().collect();
                self.push_const(&Const::Int(pos), &int);
                self.store_local(tmp, &int);
                if n + 1 < group.len() {
                    done.extend(self.branch(Opcode::Goto));
                    self.resolve(else_chain);
                } else {
                    done.extend(else_chain);
                }
            }
            self.resolve(done);
            exits.extend(self.branch(Opcode::Goto));
        }
        self.resolve(exits);
        self.bind_entry(default, &state_switch);
    }
}

fn yields_of<'s>(s: &'s Stmt, target: TargetId, f: &mut dyn FnMut(&'s Expr)) {
    if let StmtKind::Yield { target: t, value } = &s.kind
        && *t == target
    {
        f(value);
        return;
    }
    for part in s.parts() {
        if let merapi_check::walk::Part::Stmt(st) = part {
            yields_of(st, target, f);
        }
    }
}

fn cases_have_try(cases: &[Case]) -> bool {
    fn stmt_has_try(s: &Stmt) -> bool {
        if matches!(s.kind, StmtKind::Try(_) | StmtKind::Synchronized { .. }) {
            return true;
        }
        let mut found = false;
        for part in s.parts() {
            match part {
                merapi_check::walk::Part::Stmt(st) => found |= stmt_has_try(st),
                merapi_check::walk::Part::Expr(e) => found |= expr_has_try(e),
            }
        }
        found
    }
    fn expr_has_try(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Lambda(_) => false,
            ExprKind::Switch(sw) => cases_have_try(&sw.cases),
            ExprKind::Let { stmts, expr } => stmts.iter().any(stmt_has_try) || expr_has_try(expr),
            _ => {
                let mut found = false;
                e.for_each_child(&mut |c| found |= expr_has_try(c));
                found
            }
        }
    }
    cases.iter().any(|c| c.stmts.iter().any(stmt_has_try))
}

fn vt_type(vt: &VT, model: &merapi_model::Model) -> Type {
    match vt {
        VT::Int => Type::Primitive(PrimitiveType::Int),
        VT::Float => Type::Primitive(PrimitiveType::Float),
        VT::Long => Type::Primitive(PrimitiveType::Long),
        VT::Double => Type::Primitive(PrimitiveType::Double),
        VT::Ref(name) if !name.as_str().starts_with('[') => {
            Type::class(model.enter_class(ModuleId::UNNAMED, name.as_str()))
        }
        _ => Type::class(model.object_class()),
    }
}

impl<'a, 'u> MethodGen<'a, 'u> {
    fn condy_invoke(&mut self, handle: u16, args: &[u16], desc: &str) -> u16 {
        let invoke = self.pool.method_ref(
            "java/lang/invoke/ConstantBootstraps",
            "invoke",
            "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/Class;Ljava/lang/invoke/MethodHandle;[Ljava/lang/Object;)Ljava/lang/Object;",
        );
        let bsm_handle = self
            .pool
            .method_handle(merapi_classfile::method_handle_kind::INVOKE_STATIC, invoke);
        let mut all = vec![handle];
        all.extend_from_slice(args);
        let bsm = self.pool.bootstrap_method(bsm_handle, &all);
        self.pool.dynamic(bsm, "invoke", desc)
    }

    pub(super) fn primitive_class(&mut self, c: char) -> u16 {
        let m = self.pool.method_ref(
            "java/lang/invoke/ConstantBootstraps",
            "primitiveClass",
            "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/Class;)Ljava/lang/Class;",
        );
        let handle = self
            .pool
            .method_handle(merapi_classfile::method_handle_kind::INVOKE_STATIC, m);
        let bsm = self.pool.bootstrap_method(handle, &[]);
        self.pool.dynamic(bsm, &c.to_string(), "Ljava/lang/Class;")
    }

    pub(super) fn enum_desc(&mut self, class: &str, name: &str) -> u16 {
        let class_of = self.pool.interface_method_ref(
            "java/lang/constant/ClassDesc",
            "of",
            "(Ljava/lang/String;)Ljava/lang/constant/ClassDesc;",
        );
        let class_of = self.pool.method_handle(
            merapi_classfile::method_handle_kind::INVOKE_STATIC,
            class_of,
        );
        let class_name = self.pool.string(class);
        let class_desc =
            self.condy_invoke(class_of, &[class_name], "Ljava/lang/constant/ClassDesc;");
        let enum_of = self.pool.method_ref(
            "java/lang/Enum$EnumDesc",
            "of",
            "(Ljava/lang/constant/ClassDesc;Ljava/lang/String;)Ljava/lang/Enum$EnumDesc;",
        );
        let enum_of = self
            .pool
            .method_handle(merapi_classfile::method_handle_kind::INVOKE_STATIC, enum_of);
        let constant = self.pool.string(name);
        self.condy_invoke(
            enum_of,
            &[class_desc, constant],
            "Ljava/lang/Enum$EnumDesc;",
        )
    }

    pub(super) fn gen_pattern_catch(&mut self, body: &'u Block, scoped: bool, pos: TextSize) {
        let state = self.state.clone();
        self.pm_catches.push((state, Vec::new()));
        if scoped {
            self.gen_block(body);
        } else {
            for s in &body.stmts {
                self.gen_stmt(s);
            }
        }
        let Some((state, ranges)) = self.pm_catches.pop() else {
            return;
        };
        self.emit_pattern_handler(&state, ranges, pos);
    }

    pub(super) fn flush_pattern_catch(&mut self, pos: TextSize) {
        let Some((state, ranges)) = self
            .pm_catches
            .last_mut()
            .map(|(s, r)| (s.clone(), std::mem::take(r)))
        else {
            return;
        };
        self.emit_pattern_handler(&state, ranges, pos);
    }

    pub(super) fn restart_pattern_catch(&mut self) {
        let state = self.state.clone();
        if let Some(top) = self.pm_catches.last_mut() {
            top.0 = state;
        }
    }

    fn emit_pattern_handler(
        &mut self,
        state: &State,
        ranges: Vec<super::CatchRange>,
        pos: TextSize,
    ) {
        if ranges.is_empty() {
            return;
        }
        let skip: Vec<Label> = self.branch(Opcode::Goto).into_iter().collect();
        let throwable = Symbol::intern("java/lang/Throwable");
        let handler = self.entry_with(state, VT::Ref(throwable));
        let catch_type = self.pool.class("java/lang/Throwable");
        for (start, end) in ranges {
            self.register_catch(start, end, handler, catch_type);
        }
        let saved = self.open_scope();
        self.stat_begin(pos);
        let t = self.throwable();
        let slot = self.alloc_temp(&t);
        self.store_local(slot, &t);
        let me = Symbol::intern("java/lang/MatchException");
        let label = self.here();
        let c = self.pool.class(me.as_str());
        self.op_const(Opcode::New, c, 0, Some(VT::Uninit(label)));
        self.op(Opcode::Dup, 0, Some(VT::Uninit(label)));
        self.load_local(slot, &t);
        let ts = self
            .pool
            .method_ref("java/lang/Throwable", "toString", "()Ljava/lang/String;");
        self.op_const(
            Opcode::Invokevirtual,
            ts,
            1,
            Some(VT::Ref(Symbol::intern("java/lang/String"))),
        );
        self.load_local(slot, &t);
        let init = self.pool.method_ref(
            "java/lang/MatchException",
            "<init>",
            "(Ljava/lang/String;Ljava/lang/Throwable;)V",
        );
        self.op_const(Opcode::Invokespecial, init, 3, None);
        self.mark_initialized(&VT::Uninit(label), VT::Ref(me));
        self.op(Opcode::Athrow, 1, None);
        self.alive = false;
        self.close_scope(saved);
        self.resolve(skip);
    }
}
