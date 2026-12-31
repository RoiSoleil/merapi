use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{Flags, PrimitiveType, Type};
use merapi_span::{FileId, Span, Symbol, TextRange, TextSize};

use rustc_hash::{FxHashMap, FxHashSet};

use crate::bits::Bits;
use crate::flow::{CaptureEvent, ClearEvent, FlowFacts, Jump, is_false, is_true};
use crate::ir::*;
use crate::messages;

#[derive(Clone, Copy, PartialEq, Eq)]
enum VarRef {
    Local(LocalId),
    Field(usize),
}

struct Var {
    name: Symbol,
    pos: TextSize,
    is_final: bool,
    kind: VarKind,
    field: Option<bool>,
    of: VarRef,
    table: usize,
}

struct Exit {
    jump: Jump,
    pos: TextSize,
    inits: Bits,
    uninits: Bits,
    cond: Option<Box<[Bits; 4]>>,
}

pub enum NullField {
    NonNull,
    Free(String),
}

pub struct NullFields {
    pub fields: Vec<Option<NullField>>,
    pub anno: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlowKind {
    Normal,
    SpeculativeLoop,
}

type Reads = Vec<(MemberRef, TextSize)>;

pub struct AnonReads<'u> {
    units: &'u [ClassUnit],
    anonymous: std::cell::OnceCell<FxHashMap<merapi_model::ClassId, usize>>,
    reads: std::cell::RefCell<FxHashMap<merapi_model::ClassId, std::rc::Rc<Reads>>>,
}

impl<'u> AnonReads<'u> {
    pub fn new(units: &'u [ClassUnit]) -> AnonReads<'u> {
        AnonReads {
            units,
            anonymous: Default::default(),
            reads: Default::default(),
        }
    }

    fn unit(&self, class: merapi_model::ClassId) -> Option<&ClassUnit> {
        let named = |u: &ClassUnit| {
            let simple = u.name.as_str().rsplit('$').next();
            simple.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        };
        let anonymous = self.anonymous.get_or_init(|| {
            let units = self.units.iter().enumerate();
            let units = units.filter(|(_, u)| named(u));
            units.map(|(i, u)| (u.class, i)).collect()
        });
        anonymous.get(&class).map(|&i| &self.units[i])
    }

    fn get(&self, class: merapi_model::ClassId) -> Option<std::rc::Rc<Reads>> {
        if let Some(known) = self.reads.borrow().get(&class) {
            return Some(known.clone());
        }
        let unit = self.unit(class)?;
        self.reads.borrow_mut().insert(class, Default::default());
        let mut scan = AnonScan::default();
        for init in &unit.initializers {
            match init {
                Initializer::Field { value, .. } => scan.expr(value, class),
                Initializer::Block { body, .. } => scan.block(body, class),
            }
        }
        for created in scan.created {
            if let Some(nested) = self.get(created) {
                scan.reads.extend_from_slice(&nested);
            }
        }
        let reads = std::rc::Rc::new(scan.reads);
        self.reads.borrow_mut().insert(class, reads.clone());
        Some(reads)
    }
}

#[derive(Default)]
struct AnonScan {
    reads: Vec<(MemberRef, TextSize)>,
    created: Vec<merapi_model::ClassId>,
}

fn reads_simple_name(read: &Expr, field: &MemberRef, receiver: &Expr) -> bool {
    receiver.pos == read.pos
        && matches!(receiver.kind, ExprKind::OuterThis { class } if class == field.owner)
}

impl AnonScan {
    fn block(&mut self, body: &Block, class: merapi_model::ClassId) {
        for st in &body.stmts {
            crate::walk::stmt_exprs(st, &mut |e| self.expr(e, class));
        }
    }

    fn expr(&mut self, e: &Expr, class: merapi_model::ClassId) {
        match &e.kind {
            ExprKind::Field {
                field,
                named,
                receiver,
                ..
            } if field.owner != class && (*named || reads_simple_name(e, field, receiver)) => {
                self.reads.push((*field, e.pos));
                return;
            }
            ExprKind::StaticField { field, simple, .. } if field.owner != class && *simple => {
                self.reads.push((*field, e.pos));
                return;
            }
            ExprKind::Lambda(l) => self.block(&l.body, class),
            ExprKind::New { class: created, .. } => self.created.push(*created),
            _ => {}
        }
        e.for_each_child(&mut |c| self.expr(c, class));
    }
}

fn ends_abruptly(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::Block(b) => b.stmts.last().is_some_and(ends_abruptly),
        StmtKind::Return(_)
        | StmtKind::Throw(_)
        | StmtKind::Break(_)
        | StmtKind::Continue(_)
        | StmtKind::Yield { .. } => true,
        _ => false,
    }
}

struct Assign<'u> {
    unit: &'u ClassUnit,
    facts: &'u FlowFacts,
    anon_reads: &'u AnonReads<'u>,
    file: FileId,
    diagnostics: Vec<Diagnostic>,
    vars: Vec<Var>,
    tables: Vec<(&'u [LocalVar], Vec<Option<usize>>)>,
    field_adr: Vec<Option<usize>>,
    inits: Bits,
    uninits: Bits,
    uninits_try: Bits,
    t_inits: Bits,
    f_inits: Bits,
    t_uninits: Bits,
    f_uninits: Bits,
    firstadr: usize,
    nextadr: usize,
    returnadr: usize,
    pending: Vec<Exit>,
    flow_kind: FlowKind,
    is_ctor: bool,
    scanning_inits: bool,
    not_effectively_final: FxHashSet<(usize, LocalId)>,
    cond_yields: Vec<TargetId>,
    seq: usize,
    clear_events: Vec<ClearEvent>,
    clear_seen: FxHashSet<(usize, LocalId, TextSize)>,
    capture_events: Vec<CaptureEvent>,
    capture_seen: FxHashSet<(usize, LocalId, TextSize)>,
    lambda_ranges: Vec<(u32, u32)>,
    in_guard: usize,
    loop_floor: usize,
    loop_finals: Vec<LoopFinal>,
    resource_scans: Vec<TextSize>,
    ecj: bool,
    null_fields: Option<&'u NullFields>,
    missing_default_ignored: bool,
    missing_default: bool,
}

struct LoopFinal {
    floor: usize,
    sites: Vec<(usize, TextSize)>,
}

impl<'u> Assign<'u> {
    fn error(&mut self, key: MessageKey, pos: TextSize, name: Symbol) {
        self.diagnostics.push(
            Diagnostic::error(key)
                .arg(name.to_string())
                .at(Span::new(self.file, TextRange::empty(pos))),
        );
    }

    fn adr_of(&self, v: VarRef) -> Option<usize> {
        match v {
            VarRef::Local(id) => self
                .tables
                .last()
                .and_then(|(_, adrs)| adrs.get(id.index()).copied().flatten()),
            VarRef::Field(i) => self.field_adr.get(i).copied().flatten(),
        }
    }

    fn new_var(&mut self, var: Var) -> usize {
        let adr = self.nextadr;
        match var.of {
            VarRef::Local(id) => {
                if let Some((_, adrs)) = self.tables.last_mut() {
                    adrs[id.index()] = Some(adr);
                }
            }
            VarRef::Field(i) => self.field_adr[i] = Some(adr),
        }
        if self.vars.len() <= adr {
            self.vars.push(var);
        } else {
            self.vars[adr] = var;
        }
        self.inits.excl(adr);
        self.uninits.incl(adr);
        self.nextadr += 1;
        adr
    }

    fn new_local(&mut self, id: LocalId) -> usize {
        let Some((vars, _)) = self.tables.last() else {
            return 0;
        };
        let v = &vars[id.index()];
        let var = Var {
            name: v.name,
            pos: v.pos,
            is_final: v.is_final,
            kind: v.kind,
            field: None,
            of: VarRef::Local(id),
            table: vars.as_ptr() as usize,
        };
        self.new_var(var)
    }

    fn init_param(&mut self, adr: usize) {
        self.inits.incl(adr);
        self.uninits.excl(adr);
    }

    fn mark_dead(&mut self) {
        self.inits.incl_range(self.returnadr, self.nextadr);
        self.uninits.incl_range(self.returnadr, self.nextadr);
    }

    fn record_exit(&mut self, jump: Jump, pos: TextSize) {
        self.pending.push(Exit {
            jump,
            pos,
            inits: self.inits.clone(),
            uninits: self.uninits.clone(),
            cond: None,
        });
        self.mark_dead();
    }

    fn resolve(&mut self, jump: Jump, saved: Vec<Exit>) {
        let exits = std::mem::replace(&mut self.pending, saved);
        for e in exits {
            if e.jump == jump {
                self.inits.and_set(&e.inits);
                self.uninits.and_set(&e.uninits);
            } else {
                self.pending.push(e);
            }
        }
    }

    fn resolve_continues(&mut self, target: TargetId) {
        let exits = std::mem::take(&mut self.pending);
        for e in exits {
            if e.jump == Jump::Continue(target) {
                self.inits.and_set(&e.inits);
                self.uninits.and_set(&e.uninits);
            } else {
                self.pending.push(e);
            }
        }
    }

    fn trackable(&self, adr: usize) -> bool {
        adr < self.nextadr
    }

    fn next_seq(&mut self) -> usize {
        let seq = self.seq;
        self.seq += 1;
        seq
    }

    fn record_clear(&mut self, table: usize, local: LocalId, pos: TextSize) {
        if self.clear_seen.insert((table, local, pos)) {
            let seq = self.next_seq();
            let captured_write = self
                .lambda_ranges
                .last()
                .is_some_and(|range| local.0 < range.0 || local.0 >= range.1);
            self.clear_events.push(ClearEvent {
                seq,
                table,
                local,
                pos,
                captured_write,
            });
        }
    }

    fn record_capture(&mut self, local: LocalId, pos: TextSize) {
        if let Some((vars, _)) = self.tables.last() {
            let table = vars.as_ptr() as usize;
            if self.capture_seen.insert((table, local, pos)) {
                let seq = self.next_seq();
                self.capture_events.push(CaptureEvent {
                    seq,
                    table,
                    local,
                    pos,
                });
            }
        }
    }

    fn lambda_capture(&mut self, local: LocalId, pos: TextSize) {
        if let Some(range) = self.lambda_ranges.last()
            && (local.0 < range.0 || local.0 >= range.1)
        {
            self.record_capture(local, pos);
        }
    }

    fn guard_capture(&mut self, local: LocalId, pos: TextSize) {
        if self.in_guard > 0 {
            self.record_capture(local, pos);
        }
    }

    fn let_init_adr(&mut self, pos: TextSize, adr: usize) {
        if adr >= self.firstadr && self.trackable(adr) {
            let var = &self.vars[adr];
            let name = var.name;
            let field = var.field.is_some();
            let kind_local = var.kind == VarKind::Local;
            let final_local = var.is_final && !field && kind_local;
            let fin_clear = match var.of {
                VarRef::Local(id) if var.is_final && !self.uninits.is_member(adr) => {
                    Some((var.table, id))
                }
                _ => None,
            };
            if !var.is_final {
                if self.uninits.is_member(adr) {
                    self.uninit(adr);
                } else if let VarRef::Local(id) = var.of {
                    self.not_effectively_final.insert((var.table, id));
                    self.record_clear(var.table, id, pos);
                }
            } else if matches!(var.kind, VarKind::Param | VarKind::CatchParam) {
                if let Some((table, id)) = fin_clear {
                    self.record_clear(table, id, pos);
                }
                self.error(messages::FINAL_PARAMETER_MAY_NOT_BE_ASSIGNED, pos, name);
            } else if var.kind == VarKind::MultiCatchParam {
                if let Some((table, id)) = fin_clear {
                    self.record_clear(table, id, pos);
                }
                self.error(
                    messages::MULTICATCH_PARAMETER_MAY_NOT_BE_ASSIGNED,
                    pos,
                    name,
                );
            } else if !self.uninits.is_member(adr) {
                if let Some((table, id)) = fin_clear {
                    self.record_clear(table, id, pos);
                }
                if !(self.ecj && self.in_guard > 0 && !field && kind_local)
                    && !(self.ecj
                        && self.flow_kind == FlowKind::SpeculativeLoop
                        && !field
                        && adr >= self.loop_floor)
                {
                    let key = match (self.flow_kind, field) {
                        (FlowKind::Normal, false) => messages::VAR_MIGHT_ALREADY_BE_ASSIGNED,
                        (FlowKind::Normal, true) => messages::FIELD_MIGHT_ALREADY_BE_ASSIGNED,
                        (FlowKind::SpeculativeLoop, false) => {
                            messages::VAR_MIGHT_BE_ASSIGNED_IN_LOOP
                        }
                        (FlowKind::SpeculativeLoop, true) => {
                            messages::FIELD_MIGHT_BE_ASSIGNED_IN_LOOP
                        }
                    };
                    self.error(key, pos, name);
                }
            } else {
                let dead = self.inits.is_member(adr) && self.uninits.is_member(adr);
                self.uninit(adr);
                if self.ecj && final_local && !dead {
                    for ctx in self.loop_finals.iter_mut().rev() {
                        if adr < ctx.floor {
                            ctx.sites.push((adr, pos));
                        }
                    }
                }
            }
            self.inits.incl(adr);
        } else if self.vars.get(adr).is_some_and(|v| v.is_final) {
            let name = self.vars[adr].name;
            let key = if self.vars[adr].field.is_some() {
                messages::FIELD_MIGHT_ALREADY_BE_ASSIGNED
            } else {
                messages::VAR_MIGHT_ALREADY_BE_ASSIGNED
            };
            self.error(key, pos, name);
        }
    }

    fn uninit(&mut self, adr: usize) {
        if !self.inits.is_member(adr) {
            self.uninits.excl(adr);
            self.uninits_try.excl(adr);
        } else {
            self.uninits.excl(adr);
        }
    }

    fn complain_final(&mut self) {
        if !self.ecj {
            return;
        }
        let Some(ctx) = self.loop_finals.last() else {
            return;
        };
        let sites = ctx.sites.clone();
        let mut keep = Vec::new();
        let mut resolved = Vec::new();
        for (adr, pos) in sites {
            let potential = adr < self.nextadr && !self.uninits.is_member(adr);
            if !potential {
                keep.push((adr, pos));
                continue;
            }
            let reported = self.diagnostics.iter().any(|d| {
                matches!(
                    d.key,
                    messages::VAR_MIGHT_ALREADY_BE_ASSIGNED
                        | messages::VAR_MIGHT_BE_ASSIGNED_IN_LOOP
                ) && d
                    .primary
                    .as_ref()
                    .is_some_and(|l| l.span.range.start() == pos)
            });
            if !reported {
                let name = self.vars[adr].name;
                self.error(messages::VAR_MIGHT_ALREADY_BE_ASSIGNED, pos, name);
            }
            resolved.push((adr, pos));
        }
        self.loop_finals.last_mut().unwrap().sites = keep;
        if !resolved.is_empty() {
            let n = self.loop_finals.len();
            for parent in self.loop_finals[..n - 1].iter_mut() {
                parent.sites.retain(|s| !resolved.contains(s));
            }
        }
    }

    fn var_of(&self, e: &Expr) -> Option<VarRef> {
        match &e.kind {
            ExprKind::Local(id) => Some(VarRef::Local(*id)),
            ExprKind::Field {
                field, named: true, ..
            }
            | ExprKind::StaticField {
                field, named: true, ..
            } => self.field_index(field).map(VarRef::Field),
            _ => None,
        }
    }

    fn field_index(&self, field: &MemberRef) -> Option<usize> {
        if field.owner != self.unit.class {
            return None;
        }
        self.unit
            .fields
            .iter()
            .position(|f| f.name == field.name && f.descriptor == field.descriptor)
    }

    fn let_init(&mut self, target: &Expr) {
        if let Some(v) = self.var_of(target)
            && let Some(adr) = self.adr_of(v)
        {
            self.let_init_adr(target.pos, adr);
        }
    }

    fn check_init(&mut self, pos: TextSize, v: VarRef) {
        let Some(adr) = self.adr_of(v) else {
            return;
        };
        let is_local = matches!(v, VarRef::Local(_));
        if self.null_var(adr) {
            return;
        }
        if (adr >= self.firstadr || is_local) && self.trackable(adr) && !self.inits.is_member(adr) {
            let key = if is_local {
                if self.ecj && self.missing_default {
                    messages::VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
                } else {
                    messages::VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED
                }
            } else if self.ecj && self.missing_default {
                messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
            } else {
                messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED
            };
            let name = self.vars[adr].name;
            self.error(key, pos, name);
            if !self.ecj {
                self.inits.incl(adr);
            }
        }
    }

    fn awaits_field(&self) -> bool {
        (self.firstadr..self.nextadr).any(|adr| {
            self.vars[adr].field.is_some() && self.trackable(adr) && !self.inits.is_member(adr)
        })
    }

    fn null_var(&self, adr: usize) -> bool {
        self.null_fields.is_some() && self.vars[adr].field.is_some() && !self.vars[adr].is_final
    }

    fn null_field(&self, adr: usize) -> Option<&'u NullField> {
        match self.vars[adr].of {
            VarRef::Field(i) => self.null_fields?.fields.get(i)?.as_ref(),
            VarRef::Local(_) => None,
        }
    }

    fn report_null_fields(&mut self, adrs: &[usize], range: Option<TextRange>, hint: bool) {
        let Some(nf) = self.null_fields else {
            return;
        };
        let mut adrs: Vec<usize> = adrs.to_vec();
        adrs.sort_by(|a, b| self.vars[*a].name.as_str().cmp(self.vars[*b].name.as_str()));
        for adr in adrs {
            let Some(kind) = self.null_field(adr) else {
                continue;
            };
            let var = &self.vars[adr];
            let name = var.name.as_str();
            let range =
                range.unwrap_or_else(|| TextRange::at(var.pos, TextSize::from(name.len() as u32)));
            let d = match kind {
                NullField::NonNull => Diagnostic::warning(if hint {
                    crate::ecj_messages::UNINITIALIZED_NON_NULL_FIELD_HINT_MISSING_DEFAULT
                } else {
                    crate::ecj_messages::UNINITIALIZED_NON_NULL_FIELD
                })
                .arg(nf.anno.clone())
                .arg(name.to_string()),
                NullField::Free(ty) => Diagnostic::warning(if hint {
                    crate::ecj_messages::UNINITIALIZED_FREE_TYPE_VARIABLE_FIELD_HINT_MISSING_DEFAULT
                } else {
                    crate::ecj_messages::UNINITIALIZED_FREE_TYPE_VARIABLE_FIELD
                })
                .arg(name.to_string())
                .arg(ty.clone())
                .arg(nf.anno.clone()),
            };
            self.diagnostics.push(d.at(Span::new(self.file, range)));
        }
    }

    fn check_init_key(&mut self, pos: TextSize, adr: usize, key: MessageKey) {
        if self.null_var(adr) {
            return;
        }
        if adr >= self.firstadr && self.trackable(adr) && !self.inits.is_member(adr) {
            let key = if self.ecj && self.missing_default {
                match key {
                    messages::VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED => {
                        messages::VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
                    }
                    messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED => {
                        messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
                    }
                    _ => key,
                }
            } else {
                key
            };
            let name = self.vars[adr].name;
            self.error(key, pos, name);
            if !self.ecj {
                self.inits.incl(adr);
            }
        }
    }

    fn split(&mut self) {
        self.f_inits = self.inits.clone();
        self.f_uninits = self.uninits.clone();
        self.t_inits = self.inits.clone();
        self.t_uninits = self.uninits.clone();
    }

    fn merge(&mut self) {
        self.f_inits.and_set(&self.t_inits);
        self.f_uninits.and_set(&self.t_uninits);
        self.inits = self.f_inits.clone();
        self.uninits = self.f_uninits.clone();
    }

    fn is_cond(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::CondAnd(..) | ExprKind::CondOr(..) | ExprKind::Not(_) => true,
            ExprKind::Switch(_) => is_boolean(&e.ty),
            ExprKind::Conditional {
                then, otherwise, ..
            } => is_boolean(&then.ty) && is_boolean(&otherwise.ty),
            _ => false,
        }
    }

    fn ecj_tolerated_condition(&self, cond: &Expr) -> Option<bool> {
        let mut e = cond;
        if let ExprKind::Not(inner) = &e.kind {
            e = inner;
        }
        let reference = matches!(
            e.kind,
            ExprKind::StaticField { .. } | ExprKind::Field { .. } | ExprKind::Local(_)
        );
        match reference {
            true if is_true(cond) => Some(true),
            true if is_false(cond) => Some(false),
            _ => None,
        }
    }

    #[cold]
    fn ecj_tolerate_condition(&mut self, cond: &Expr, then: &Stmt, otherwise: Option<&Stmt>) {
        match self.ecj_tolerated_condition(cond) {
            Some(true) if ends_abruptly(then) => self.f_inits = self.t_inits.clone(),
            Some(false) if otherwise.is_some_and(ends_abruptly) => {
                self.t_inits = self.f_inits.clone();
            }
            _ => {}
        }
    }

    fn scan_cond(&mut self, e: &Expr) {
        if is_false(e) {
            self.t_inits = self.inits.clone();
            self.t_inits.incl_range(self.firstadr, self.nextadr);
            self.t_uninits = self.uninits.clone();
            self.t_uninits.incl_range(self.firstadr, self.nextadr);
            self.f_inits = self.inits.clone();
            self.f_uninits = self.uninits.clone();
            return;
        }
        if is_true(e) {
            self.f_inits = self.inits.clone();
            self.f_inits.incl_range(self.firstadr, self.nextadr);
            self.f_uninits = self.uninits.clone();
            self.f_uninits.incl_range(self.firstadr, self.nextadr);
            self.t_inits = self.inits.clone();
            self.t_uninits = self.uninits.clone();
            return;
        }
        match &e.kind {
            ExprKind::CondAnd(a, b) => {
                self.scan_cond(a);
                let f_left = self.f_inits.clone();
                let fu_left = self.f_uninits.clone();
                self.inits = self.t_inits.clone();
                self.uninits = self.t_uninits.clone();
                self.scan_cond(b);
                self.f_inits.and_set(&f_left);
                self.f_uninits.and_set(&fu_left);
            }
            ExprKind::CondOr(a, b) => {
                self.scan_cond(a);
                let t_left = self.t_inits.clone();
                let tu_left = self.t_uninits.clone();
                self.inits = self.f_inits.clone();
                self.uninits = self.f_uninits.clone();
                self.scan_cond(b);
                self.t_inits.and_set(&t_left);
                self.t_uninits.and_set(&tu_left);
            }
            ExprKind::Not(x) => {
                self.scan_cond(x);
                std::mem::swap(&mut self.t_inits, &mut self.f_inits);
                std::mem::swap(&mut self.t_uninits, &mut self.f_uninits);
            }
            ExprKind::Switch(sw) if is_boolean(&e.ty) => {
                self.switch(sw, true, true);
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } if Self::is_cond(e) => {
                self.scan_cond(cond);
                let before_else = (self.f_inits.clone(), self.f_uninits.clone());
                self.inits = self.t_inits.clone();
                self.uninits = self.t_uninits.clone();
                self.scan_cond(then);
                let after_then = (
                    self.t_inits.clone(),
                    self.f_inits.clone(),
                    self.t_uninits.clone(),
                    self.f_uninits.clone(),
                );
                self.inits = before_else.0;
                self.uninits = before_else.1;
                self.scan_cond(otherwise);
                self.t_inits.and_set(&after_then.0);
                self.f_inits.and_set(&after_then.1);
                self.t_uninits.and_set(&after_then.2);
                self.f_uninits.and_set(&after_then.3);
            }
            _ => {
                self.scan_expr(e);
                self.split();
            }
        }
    }

    fn scan_expr(&mut self, e: &Expr) {
        if Self::is_cond(e) {
            self.scan_cond(e);
            self.merge();
            return;
        }
        match &e.kind {
            ExprKind::Error => {
                let found = self
                    .unit
                    .final_assigns
                    .iter()
                    .rev()
                    .find(|(_, start, end)| {
                        *start <= e.pos && e.pos <= *end + TextSize::from(16u32)
                    })
                    .map(|(id, _, _)| *id);
                if let Some(id) = found
                    && let Some((vars, _)) = self.tables.last()
                {
                    let table = vars.as_ptr() as usize;
                    self.record_clear(table, id, e.pos);
                    if self.ecj
                        && let Some(adr) = self.adr_of(VarRef::Local(id))
                    {
                        self.inits.incl(adr);
                        self.uninits.excl(adr);
                        self.uninits_try.excl(adr);
                    }
                }
            }
            ExprKind::Const
            | ExprKind::Null
            | ExprKind::This
            | ExprKind::ClassLit(_)
            | ExprKind::AssertionsDisabled
            | ExprKind::OuterThis { .. }
            | ExprKind::Captured { .. } => {}
            ExprKind::NullCheck(inner)
            | ExprKind::SelectorCheck(inner)
            | ExprKind::Guarded(inner) => self.scan_expr(inner),
            ExprKind::Bootstrap(call) => {
                for a in &call.args {
                    self.scan_expr(a);
                }
            }
            ExprKind::Local(id) => {
                self.lambda_capture(*id, e.pos);
                self.guard_capture(*id, e.pos);
                self.check_init(e.pos, VarRef::Local(*id));
            }
            ExprKind::StaticField { named, field, .. } => {
                if *named && let Some(i) = self.field_index(field) {
                    self.check_init(e.pos, VarRef::Field(i));
                }
            }
            ExprKind::Field {
                receiver,
                field,
                named,
                ..
            } => {
                if *named {
                    if let Some(i) = self.field_index(field) {
                        self.check_init(e.pos, VarRef::Field(i));
                    }
                } else {
                    self.scan_expr(receiver);
                }
            }
            ExprKind::ArrayLength(a)
            | ExprKind::Unary { operand: a, .. }
            | ExprKind::CheckCast(a)
            | ExprKind::Convert { expr: a, .. }
            | ExprKind::Box { expr: a, .. }
            | ExprKind::Unbox { expr: a, .. }
            | ExprKind::InstanceOf { expr: a, .. } => self.scan_expr(a),
            ExprKind::PatternTest { expr, pattern, .. } => {
                self.scan_expr(expr);
                self.bind_pattern(pattern);
            }
            ExprKind::Switch(sw) => self.switch(sw, true, false),
            ExprKind::Let { stmts, expr } => {
                self.stats(stmts);
                self.scan_expr(expr);
            }
            ExprKind::ArrayElement { array, index } => {
                self.scan_expr(array);
                self.scan_expr(index);
            }
            ExprKind::Invoke {
                receiver,
                method,
                args,
                ..
            } => {
                if let Some(r) = receiver {
                    self.scan_expr(r);
                }
                for a in args {
                    self.scan_expr(a);
                }
                if self.is_ctor
                    && method.name.as_str() == "<init>"
                    && receiver
                        .as_ref()
                        .is_some_and(|r| matches!(r.kind, ExprKind::This))
                {
                    if method.owner == self.unit.class {
                        for adr in self.firstadr..self.nextadr {
                            if self.vars[adr].field == Some(false) {
                                self.let_init_adr(e.pos, adr);
                            }
                        }
                    } else {
                        for adr in self.firstadr..self.nextadr {
                            if self.vars[adr].field == Some(false) && self.strict_var(adr) {
                                self.check_init_key(
                                    e.pos,
                                    adr,
                                    messages::STRICT_FIELD_NOT_INITIALIZED_BEFORE_SUPER,
                                );
                            }
                        }
                        self.instance_initializers(false);
                    }
                }
            }
            ExprKind::New {
                args, refs, class, ..
            } => {
                for a in args {
                    self.scan_expr(a);
                }
                self.capture_refs(refs);
                if self.awaits_field()
                    && let Some(reads) = self.anon_reads.get(*class)
                {
                    let saved = self.inits.clone();
                    for (field, pos) in reads.iter() {
                        if let Some(i) = self.field_index(field) {
                            self.check_init(*pos, VarRef::Field(i));
                        }
                    }
                    self.inits = saved;
                }
            }
            ExprKind::NewArray { dims } => {
                for d in dims {
                    self.scan_expr(d);
                }
            }
            ExprKind::ArrayLiteral { elements } => {
                for d in elements {
                    self.scan_expr(d);
                }
            }
            ExprKind::Binary { lhs, rhs, .. } | ExprKind::RefCompare { lhs, rhs, .. } => {
                self.scan_expr(lhs);
                self.scan_expr(rhs);
            }
            ExprKind::Not(_) | ExprKind::CondAnd(..) | ExprKind::CondOr(..) => {}
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                self.scan_cond(cond);
                let before_else = (self.f_inits.clone(), self.f_uninits.clone());
                self.inits = self.t_inits.clone();
                self.uninits = self.t_uninits.clone();
                self.scan_expr(then);
                let after_then = (self.inits.clone(), self.uninits.clone());
                self.inits = before_else.0;
                self.uninits = before_else.1;
                self.scan_expr(otherwise);
                self.inits.and_set(&after_then.0);
                self.uninits.and_set(&after_then.1);
            }
            ExprKind::StringConcat(parts) => {
                for p in parts {
                    self.scan_expr(p);
                }
            }
            ExprKind::Seq { first, then } => {
                self.scan_expr(first);
                self.scan_expr(then);
            }
            ExprKind::Assign { target, value } => {
                if self.var_of(target).is_none() {
                    self.scan_lhs(target);
                }
                self.scan_expr(value);
                if let ExprKind::Local(id) = &target.kind {
                    self.lambda_capture(*id, target.pos);
                    self.guard_capture(*id, target.pos);
                }
                self.let_init(target);
            }
            ExprKind::CompoundAssign { target, value, .. } => {
                self.scan_expr(target);
                self.scan_expr(value);
                self.let_init(target);
            }
            ExprKind::IncDec { target, .. } => {
                self.scan_expr(target);
                self.let_init(target);
            }
            ExprKind::MethodRef(m) => {
                if let Some(r) = &m.receiver {
                    self.scan_expr(r);
                }
            }
            ExprKind::Indy(i) => {
                for a in &i.args {
                    self.scan_expr(a);
                }
            }
            ExprKind::Lambda(l) => self.lambda(l),
        }
    }

    fn lambda(&mut self, l: &Lambda) {
        let prev_uninits = self.uninits.clone();
        let prev_uninits_try = self.uninits_try.clone();
        let prev_inits = self.inits.clone();
        let returnadr = self.returnadr;
        let nextadr = self.nextadr;
        let prev_pending = std::mem::take(&mut self.pending);
        self.uninits.exclude_from(self.firstadr);
        self.returnadr = self.nextadr;
        let missing_default = self.missing_default;
        self.missing_default =
            self.ecj && crate::flow::missing_default_in(&l.body, self.missing_default_ignored);
        self.lambda_ranges.push(l.locals);
        for &p in &l.params {
            let adr = self.new_local(p);
            self.init_param(adr);
        }
        self.stats(&l.body.stmts);
        self.lambda_ranges.pop();
        self.missing_default = missing_default;
        self.returnadr = returnadr;
        self.uninits = prev_uninits;
        self.uninits_try = prev_uninits_try;
        self.inits = prev_inits;
        self.pending = prev_pending;
        self.nextadr = nextadr;
    }

    fn scan_lhs(&mut self, target: &Expr) {
        match &target.kind {
            ExprKind::Field {
                receiver,
                named: false,
                ..
            } => self.scan_expr(receiver),
            ExprKind::Field { .. } | ExprKind::StaticField { .. } => {}
            _ => self.scan_expr(target),
        }
    }

    fn strict_var(&self, adr: usize) -> bool {
        match self.vars[adr].of {
            VarRef::Field(i) => self.unit.fields[i].flags.contains(Flags::STRICT),
            VarRef::Local(_) => false,
        }
    }

    fn strict_init(&self, init: &Initializer) -> bool {
        match init {
            Initializer::Field { field, .. } => self
                .field_index(field)
                .is_some_and(|i| self.unit.fields[i].flags.contains(Flags::STRICT)),
            Initializer::Block { .. } => false,
        }
    }

    fn instance_initializers(&mut self, early: bool) {
        if self.scanning_inits {
            return;
        }
        self.scanning_inits = true;
        let missing_default = self.missing_default;
        let unit = self.unit;
        for init in unit.initializers.iter().filter(|i| !i.is_static()) {
            if self.strict_init(init) != early {
                continue;
            }
            self.initializer(init);
            self.pending.clear();
        }
        self.missing_default = missing_default;
        self.scanning_inits = false;
    }

    fn initializer(&mut self, init: &'u Initializer) {
        match init {
            Initializer::Field { value, locals, .. } => {
                self.tables.push((locals, vec![None; locals.len()]));
                self.scan_expr(value);
                self.tables.pop();
            }
            Initializer::Block { locals, body, .. } => {
                let missing_default = self.missing_default;
                self.missing_default =
                    self.ecj && crate::flow::missing_default_in(body, self.missing_default_ignored);
                self.tables.push((locals, vec![None; locals.len()]));
                self.block(body);
                self.tables.pop();
                self.missing_default = missing_default;
            }
        }
    }

    fn block(&mut self, b: &Block) {
        let prev = self.nextadr;
        self.stats(&b.stmts);
        self.nextadr = prev;
    }

    fn stats(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            self.stmt(s);
        }
    }

    fn capture_refs(&mut self, refs: &[CaptureRef]) {
        for r in refs {
            self.record_capture(r.local, r.pos);
            if !r.write {
                self.check_init(r.pos, VarRef::Local(r.local));
            }
        }
    }

    fn errors(&self) -> usize {
        self.diagnostics.len()
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Expr(e) => self.scan_expr(e),
            StmtKind::Local { local, init } => {
                let adr = self.new_local(*local);
                if let Some(init) = init {
                    self.scan_expr(init);
                    self.let_init_adr(s.pos, adr);
                }
            }
            StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => self.block(b),
            StmtKind::Empty => {}
            StmtKind::LocalClass { refs, .. } => self.capture_refs(refs),
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.scan_cond(cond);
                if self.ecj {
                    self.ecj_tolerate_condition(cond, then, otherwise.as_deref());
                }
                let before_else = (self.f_inits.clone(), self.f_uninits.clone());
                self.inits = self.t_inits.clone();
                self.uninits = self.t_uninits.clone();
                self.stmt(then);
                match otherwise {
                    Some(o) => {
                        let after_then = (self.inits.clone(), self.uninits.clone());
                        self.inits = before_else.0;
                        self.uninits = before_else.1;
                        self.stmt(o);
                        self.inits.and_set(&after_then.0);
                        self.uninits.and_set(&after_then.1);
                    }
                    None => {
                        self.inits.and_set(&before_else.0);
                        self.uninits.and_set(&before_else.1);
                    }
                }
            }
            StmtKind::While { target, cond, body } => {
                let saved = std::mem::take(&mut self.pending);
                let prev_kind = self.flow_kind;
                let prev_floor = self.loop_floor;
                self.loop_floor = self.nextadr;
                if self.ecj {
                    self.loop_finals.push(LoopFinal {
                        floor: self.loop_floor,
                        sites: Vec::new(),
                    });
                }
                self.flow_kind = FlowKind::Normal;
                let mut inits_skip = Bits::new();
                let mut uninits_skip = Bits::new();
                let prev_errors = self.errors();
                let mut uninits_entry = self.uninits.clone();
                uninits_entry.exclude_from(self.nextadr);
                loop {
                    self.scan_cond(cond);
                    if self.flow_kind == FlowKind::Normal {
                        inits_skip = self.f_inits.clone();
                        uninits_skip = self.f_uninits.clone();
                    }
                    self.inits = self.t_inits.clone();
                    self.uninits = self.t_uninits.clone();
                    self.stmt(body);
                    self.resolve_continues(*target);
                    self.complain_final();
                    if self.errors() != prev_errors
                        || self.flow_kind == FlowKind::SpeculativeLoop
                        || uninits_entry
                            .clone()
                            .diff_set(&self.uninits)
                            .next_bit(self.firstadr)
                            .is_none()
                    {
                        break;
                    }
                    uninits_entry.and_set(&self.uninits);
                    self.uninits = uninits_entry.clone();
                    self.flow_kind = FlowKind::SpeculativeLoop;
                }
                self.flow_kind = prev_kind;
                if self.ecj {
                    self.loop_finals.pop();
                }
                self.loop_floor = prev_floor;
                self.inits = inits_skip;
                self.uninits = uninits_skip;
                self.resolve(Jump::Break(*target), saved);
            }
            StmtKind::DoWhile { target, body, cond } => {
                let once = self.ecj && optimized_bool(cond) == Some(false);
                let saved = std::mem::take(&mut self.pending);
                let prev_kind = self.flow_kind;
                let prev_floor = self.loop_floor;
                self.loop_floor = self.nextadr;
                if self.ecj {
                    self.loop_finals.push(LoopFinal {
                        floor: self.loop_floor,
                        sites: Vec::new(),
                    });
                }
                self.flow_kind = FlowKind::Normal;
                let mut inits_skip = Bits::new();
                let mut uninits_skip = Bits::new();
                let prev_errors = self.errors();
                loop {
                    let mut uninits_entry = self.uninits.clone();
                    uninits_entry.exclude_from(self.nextadr);
                    self.stmt(body);
                    self.resolve_continues(*target);
                    self.scan_cond(cond);
                    if !once {
                        self.complain_final();
                    }
                    if self.flow_kind == FlowKind::Normal {
                        inits_skip = self.f_inits.clone();
                        uninits_skip = self.f_uninits.clone();
                    }
                    if once
                        || self.errors() != prev_errors
                        || self.flow_kind == FlowKind::SpeculativeLoop
                        || uninits_entry
                            .clone()
                            .diff_set(&self.t_uninits)
                            .next_bit(self.firstadr)
                            .is_none()
                    {
                        break;
                    }
                    self.inits = self.t_inits.clone();
                    uninits_entry.and_set(&self.t_uninits);
                    self.uninits = uninits_entry;
                    self.flow_kind = FlowKind::SpeculativeLoop;
                }
                self.flow_kind = prev_kind;
                if self.ecj {
                    self.loop_finals.pop();
                }
                self.loop_floor = prev_floor;
                self.inits = inits_skip;
                self.uninits = uninits_skip;
                self.resolve(Jump::Break(*target), saved);
            }
            StmtKind::For {
                target,
                init,
                cond,
                update,
                body,
            } => {
                let prev_kind = self.flow_kind;
                let prev_floor = self.loop_floor;
                self.flow_kind = FlowKind::Normal;
                let nextadr_prev = self.nextadr;
                self.loop_floor = nextadr_prev;
                self.stats(init);
                if self.ecj {
                    self.loop_finals.push(LoopFinal {
                        floor: self.loop_floor,
                        sites: Vec::new(),
                    });
                }
                let mut inits_skip = Bits::new();
                let mut uninits_skip = Bits::new();
                let saved = std::mem::take(&mut self.pending);
                let prev_errors = self.errors();
                loop {
                    let mut uninits_entry = self.uninits.clone();
                    uninits_entry.exclude_from(self.nextadr);
                    match cond {
                        Some(c) => {
                            self.scan_cond(c);
                            if self.flow_kind == FlowKind::Normal {
                                inits_skip = self.f_inits.clone();
                                uninits_skip = self.f_uninits.clone();
                            }
                            self.inits = self.t_inits.clone();
                            self.uninits = self.t_uninits.clone();
                        }
                        None => {
                            if self.flow_kind == FlowKind::Normal {
                                inits_skip = self.inits.clone();
                                inits_skip.incl_range(self.firstadr, self.nextadr);
                                uninits_skip = self.uninits.clone();
                                uninits_skip.incl_range(self.firstadr, self.nextadr);
                            }
                        }
                    }
                    self.stmt(body);
                    self.resolve_continues(*target);
                    self.complain_final();
                    self.stats(update);
                    self.complain_final();
                    if self.errors() != prev_errors
                        || self.flow_kind == FlowKind::SpeculativeLoop
                        || uninits_entry
                            .clone()
                            .diff_set(&self.uninits)
                            .next_bit(self.firstadr)
                            .is_none()
                    {
                        break;
                    }
                    uninits_entry.and_set(&self.uninits);
                    self.uninits = uninits_entry;
                    self.flow_kind = FlowKind::SpeculativeLoop;
                }
                self.flow_kind = prev_kind;
                if self.ecj {
                    self.loop_finals.pop();
                }
                self.loop_floor = prev_floor;
                self.inits = inits_skip;
                self.uninits = uninits_skip;
                self.resolve(Jump::Break(*target), saved);
                self.nextadr = nextadr_prev;
            }
            StmtKind::ForEachArray {
                target,
                var,
                array,
                body,
                ..
            } => {
                let prev_kind = self.flow_kind;
                let prev_floor = self.loop_floor;
                self.loop_floor = self.nextadr;
                let adr = self.new_local(*var);
                self.flow_kind = FlowKind::Normal;
                let nextadr_prev = self.nextadr;
                self.scan_expr(array);
                let inits_start = self.inits.clone();
                let mut uninits_start = self.uninits.clone();
                self.let_init_adr(s.pos, adr);
                if self.ecj {
                    self.loop_finals.push(LoopFinal {
                        floor: self.loop_floor,
                        sites: Vec::new(),
                    });
                }
                let saved = std::mem::take(&mut self.pending);
                let prev_errors = self.errors();
                loop {
                    let mut uninits_entry = self.uninits.clone();
                    uninits_entry.exclude_from(self.nextadr);
                    self.stmt(body);
                    self.resolve_continues(*target);
                    self.complain_final();
                    if self.errors() != prev_errors
                        || self.flow_kind == FlowKind::SpeculativeLoop
                        || uninits_entry
                            .clone()
                            .diff_set(&self.uninits)
                            .next_bit(self.firstadr)
                            .is_none()
                    {
                        break;
                    }
                    uninits_entry.and_set(&self.uninits);
                    self.uninits = uninits_entry;
                    self.flow_kind = FlowKind::SpeculativeLoop;
                }
                self.flow_kind = prev_kind;
                if self.ecj {
                    self.loop_finals.pop();
                }
                self.loop_floor = prev_floor;
                self.inits = inits_start;
                uninits_start.and_set(&self.uninits);
                self.uninits = uninits_start;
                self.resolve(Jump::Break(*target), saved);
                self.nextadr = nextadr_prev;
            }
            StmtKind::Labeled { target, body, .. } => {
                let saved = std::mem::take(&mut self.pending);
                self.stmt(body);
                self.resolve(Jump::Break(*target), saved);
            }
            StmtKind::Switch(sw) => self.switch(sw, false, false),
            StmtKind::Yield { target, value } if self.cond_yields.contains(target) => {
                self.scan_cond(value);
                let bits = Box::new([
                    self.t_inits.clone(),
                    self.f_inits.clone(),
                    self.t_uninits.clone(),
                    self.f_uninits.clone(),
                ]);
                self.merge();
                self.pending.push(Exit {
                    jump: Jump::Break(*target),
                    pos: s.pos,
                    inits: self.inits.clone(),
                    uninits: self.uninits.clone(),
                    cond: Some(bits),
                });
                self.mark_dead();
            }
            StmtKind::Yield { target, value } => {
                self.scan_expr(value);
                self.record_exit(Jump::Break(*target), s.pos);
            }
            StmtKind::Try(t) => self.try_stmt(t),
            StmtKind::Synchronized { lock, body, .. } => {
                self.scan_expr(lock);
                self.block(body);
            }
            StmtKind::Assert { cond, detail, .. } => {
                let inits_exit = self.inits.clone();
                let mut uninits_exit = self.uninits.clone();
                self.scan_cond(cond);
                uninits_exit.and_set(&self.t_uninits);
                if let Some(d) = detail {
                    self.inits = self.f_inits.clone();
                    self.uninits = self.f_uninits.clone();
                    self.scan_expr(d);
                }
                self.inits = inits_exit;
                self.uninits = uninits_exit;
            }
            StmtKind::Break(t) => self.record_exit(Jump::Break(*t), s.pos),
            StmtKind::Continue(t) => self.record_exit(Jump::Continue(*t), s.pos),
            StmtKind::Return(v) => {
                if let Some(v) = v {
                    self.scan_expr(v);
                }
                self.record_exit(Jump::Return, s.pos);
            }
            StmtKind::Throw(e) => {
                self.scan_expr(e);
                self.mark_dead();
            }
        }
    }

    fn bind_pattern(&mut self, p: &Pattern) {
        match &p.kind {
            PatternKind::Binding(Some(id)) => {
                let adr = match self.adr_of(VarRef::Local(*id)) {
                    Some(adr) if adr < self.nextadr && self.vars[adr].of == VarRef::Local(*id) => {
                        adr
                    }
                    _ => self.new_local(*id),
                };
                self.init_param(adr);
            }
            PatternKind::Binding(None) | PatternKind::Any => {}
            PatternKind::Record { components, .. } => {
                for c in components {
                    self.bind_pattern(&c.pattern);
                }
            }
        }
    }

    fn switch(&mut self, sw: &SwitchStmt, expression: bool, cond: bool) {
        let saved = std::mem::take(&mut self.pending);
        let nextadr_prev = self.nextadr;
        self.scan_expr(&sw.selector);
        let mut inits_switch = self.inits.clone();
        let mut uninits_switch = self.uninits.clone();
        if cond {
            self.cond_yields.push(sw.target);
        }
        for c in &sw.cases {
            self.inits = inits_switch.clone();
            self.uninits.and_set(&uninits_switch);
            for &(local, pos) in &c.label_uses {
                self.check_init(pos, VarRef::Local(local));
            }
            for e in &c.label_exprs {
                self.scan_expr(e);
            }
            for (label, _) in &c.pats {
                if let CaseLabel::Pattern(p) = label {
                    self.bind_pattern(p);
                }
            }
            if let Some(g) = &c.guard {
                self.in_guard += 1;
                self.scan_cond(g);
                self.in_guard -= 1;
                self.inits = self.t_inits.clone();
                self.uninits = self.t_uninits.clone();
            }
            self.stats(&c.stmts);
            if c.rule && !expression {
                self.record_exit(Jump::Break(sw.target), c.pos);
            }
            for st in &c.stmts {
                if let StmtKind::Local { local, .. } = st.kind
                    && let Some(adr) = self.adr_of(VarRef::Local(local))
                {
                    inits_switch.excl(adr);
                    uninits_switch.incl(adr);
                }
            }
        }
        if cond {
            self.cond_yields.pop();
        }
        let exhaustive = sw.info.unconditional || sw.info.exhaustive;
        if !exhaustive {
            if expression {
                self.mark_dead();
            } else if !sw.info.needs_exhaustive {
                self.inits = inits_switch.clone();
                self.uninits.and_set(&uninits_switch);
            }
        }
        if cond {
            let mut dead = self.inits.clone();
            dead.incl_range(self.firstadr, self.nextadr);
            let mut dead_u = self.uninits.clone();
            dead_u.incl_range(self.firstadr, self.nextadr);
            self.t_inits = dead.clone();
            self.f_inits = dead;
            self.t_uninits = dead_u.clone();
            self.f_uninits = dead_u;
            let exits = std::mem::replace(&mut self.pending, saved);
            for e in exits {
                match (e.jump == Jump::Break(sw.target), e.cond) {
                    (true, Some(b)) => {
                        self.t_inits.and_set(&b[0]);
                        self.f_inits.and_set(&b[1]);
                        self.t_uninits.and_set(&b[2]);
                        self.f_uninits.and_set(&b[3]);
                    }
                    (true, None) => {}
                    (false, cond) => self.pending.push(Exit { cond, ..e }),
                }
            }
        } else {
            self.resolve(Jump::Break(sw.target), saved);
        }
        self.nextadr = nextadr_prev;
    }

    fn try_stmt(&mut self, t: &TryStmt) {
        let uninits_try_prev = self.uninits_try.clone();
        let saved = std::mem::take(&mut self.pending);
        let inits_try = self.inits.clone();
        self.uninits_try = self.uninits.clone();
        for r in &t.resources {
            if r.declared {
                let adr = self.new_local(r.var);
                self.scan_expr(&r.init);
                self.let_init_adr(r.pos, adr);
            } else {
                let mut e = &r.init;
                while let ExprKind::Seq { then, .. } = &e.kind {
                    e = then;
                }
                if let ExprKind::Local(id) = &e.kind {
                    self.record_capture(*id, e.pos);
                }
                self.scan_expr(&r.init);
            }
        }
        self.block(&t.body);
        let declared = t.resources.iter().filter(|r| r.declared);
        self.resource_scans.extend(declared.map(|r| r.pos));
        self.uninits_try.and_set(&self.uninits);
        let mut inits_end = self.inits.clone();
        let mut uninits_end = self.uninits.clone();
        let nextadr_catch = self.nextadr;
        let inits_catch_prev = inits_try.clone();
        let uninits_catch_prev = self.uninits_try.clone();
        for c in &t.catches {
            self.inits = inits_catch_prev.clone();
            self.uninits = uninits_catch_prev.clone();
            let adr = self.new_local(c.param);
            self.init_param(adr);
            self.block(&c.body);
            inits_end.and_set(&self.inits);
            uninits_end.and_set(&self.uninits);
            self.nextadr = nextadr_catch;
        }
        match &t.finalizer {
            Some(f) => {
                self.inits = inits_try.clone();
                self.uninits = self.uninits_try.clone();
                let exits = std::mem::replace(&mut self.pending, saved);
                self.block(f);
                if !self.facts.finally_cannot_complete.contains(&t.id) {
                    self.uninits.and_set(&uninits_end);
                    for mut e in exits {
                        e.inits.or_set(&self.inits);
                        e.uninits.and_set(&self.uninits);
                        self.pending.push(e);
                    }
                    self.inits.or_set(&inits_end);
                }
            }
            None => {
                self.inits = inits_end;
                self.uninits = uninits_end;
                let exits = std::mem::replace(&mut self.pending, saved);
                self.pending.extend(exits);
            }
        }
        self.uninits_try.and_set(&uninits_try_prev);
        let u = self.uninits.clone();
        self.uninits_try.and_set(&u);
    }

    fn method(&mut self, m: &'u MethodUnit) {
        let Some(body) = &m.body else {
            return;
        };
        let inits_prev = self.inits.clone();
        let uninits_prev = self.uninits.clone();
        let nextadr_prev = self.nextadr;
        let firstadr_prev = self.firstadr;
        let returnadr_prev = self.returnadr;
        let ctor = matches!(m.kind, MethodKind::Constructor { .. });
        let generated = matches!(
            m.kind,
            MethodKind::Constructor {
                generated: true,
                ..
            }
        );
        self.is_ctor = ctor;
        if !ctor {
            self.firstadr = self.nextadr;
        }
        self.tables.push((&m.locals, vec![None; m.locals.len()]));
        for &p in &m.params {
            let adr = self.new_local(p);
            self.init_param(adr);
        }
        if ctor
            && !matches!(
                m.kind,
                MethodKind::Constructor {
                    calls_this: true,
                    ..
                }
            )
        {
            self.instance_initializers(true);
        }
        self.missing_default =
            self.ecj && crate::flow::missing_default_in(body, self.missing_default_ignored);
        self.block(body);
        let ecj_fields = self.ecj && ctor && !generated;
        if ecj_fields {
            let mut missing: Vec<usize> = (self.firstadr..self.nextadr)
                .filter(|&adr| {
                    self.vars[adr].field == Some(false)
                        && (self.vars[adr].is_final || self.null_var(adr))
                        && (!self.inits.is_member(adr)
                            || self
                                .pending
                                .iter()
                                .any(|e| e.jump == Jump::Return && !e.inits.is_member(adr)))
                })
                .collect();
            missing.sort_by(|a, b| self.vars[*a].name.as_str().cmp(self.vars[*b].name.as_str()));
            let range = TextRange::new(m.pos, m.header_end.max(m.pos));
            let hint = self.missing_default;
            for adr in missing {
                if self.vars[adr].is_final {
                    let key = if hint {
                        messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
                    } else {
                        messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED
                    };
                    self.diagnostics.push(
                        Diagnostic::error(key)
                            .arg(self.vars[adr].name.to_string())
                            .at(Span::new(self.file, range)),
                    );
                } else {
                    self.report_null_fields(&[adr], Some(range), hint);
                }
            }
        } else if ctor && generated && self.null_fields.is_some() {
            let missing: Vec<usize> = (self.firstadr..self.nextadr)
                .filter(|&adr| {
                    self.vars[adr].field == Some(false)
                        && self.null_var(adr)
                        && !self.inits.is_member(adr)
                })
                .collect();
            self.report_null_fields(&missing, None, false);
        }
        if ctor && !ecj_fields {
            for adr in self.firstadr..self.nextadr {
                if self.vars[adr].field == Some(false) {
                    if generated {
                        let pos = self.vars[adr].pos;
                        self.check_init_key(
                            pos,
                            adr,
                            messages::VAR_NOT_INITIALIZED_IN_DEFAULT_CTOR,
                        );
                    } else {
                        self.check_init_key(
                            body.end,
                            adr,
                            messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED,
                        );
                    }
                }
            }
        }
        let exits = std::mem::take(&mut self.pending);
        for e in exits {
            if ctor {
                self.inits = e.inits;
                for adr in self.firstadr..self.nextadr {
                    if ecj_fields && self.vars[adr].field.is_some() {
                        continue;
                    }
                    let key = if self.vars[adr].field.is_some() {
                        messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED
                    } else {
                        messages::VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED
                    };
                    self.check_init_key(e.pos, adr, key);
                }
            }
        }
        self.tables.pop();
        self.inits = inits_prev;
        self.uninits = uninits_prev;
        self.nextadr = nextadr_prev;
        self.firstadr = firstadr_prev;
        self.returnadr = returnadr_prev;
        self.is_ctor = false;
    }
}

fn is_boolean(t: &Type) -> bool {
    matches!(t, Type::Primitive(PrimitiveType::Boolean))
}

type AssignResult = (
    Vec<Diagnostic>,
    FxHashSet<(usize, LocalId)>,
    Vec<ClearEvent>,
    Vec<CaptureEvent>,
    Vec<TextSize>,
);

pub fn assign(
    unit: &ClassUnit,
    facts: &FlowFacts,
    anon_reads: &AnonReads<'_>,
    ecj: bool,
    missing_default_ignored: bool,
    null_fields: Option<&NullFields>,
) -> AssignResult {
    let mut a = Assign {
        unit,
        facts,
        anon_reads,
        file: unit.file,
        diagnostics: Vec::new(),
        vars: Vec::new(),
        tables: Vec::new(),
        field_adr: vec![None; unit.fields.len()],
        inits: Bits::new(),
        uninits: Bits::new(),
        uninits_try: Bits::new(),
        t_inits: Bits::new(),
        f_inits: Bits::new(),
        t_uninits: Bits::new(),
        f_uninits: Bits::new(),
        firstadr: 0,
        nextadr: 0,
        returnadr: 0,
        pending: Vec::new(),
        flow_kind: FlowKind::Normal,
        is_ctor: false,
        scanning_inits: false,
        not_effectively_final: FxHashSet::default(),
        cond_yields: Vec::new(),
        seq: 0,
        clear_events: Vec::new(),
        clear_seen: FxHashSet::default(),
        capture_events: Vec::new(),
        capture_seen: FxHashSet::default(),
        lambda_ranges: Vec::new(),
        in_guard: 0,
        loop_floor: 0,
        loop_finals: Vec::new(),
        resource_scans: Vec::new(),
        ecj,
        null_fields,
        missing_default_ignored,
        missing_default: false,
    };
    let blank = |f: &FieldUnit| f.flags.contains(Flags::FINAL) && !f.has_init;
    let null_tracked =
        |i: usize| null_fields.is_some_and(|nf| nf.fields.get(i).is_some_and(|k| k.is_some()));
    for (i, f) in unit.fields.iter().enumerate() {
        if f.flags.contains(Flags::STATIC) && (blank(f) || null_tracked(i)) {
            a.new_var(Var {
                name: f.name,
                pos: f.pos,
                is_final: blank(f),
                kind: VarKind::Local,
                field: Some(true),
                of: VarRef::Field(i),
                table: 0,
            });
        }
    }
    for init in unit.initializers.iter().filter(|i| i.is_static()) {
        a.initializer(init);
        a.pending.clear();
    }
    for adr in a.firstadr..a.nextadr {
        if a.vars[adr].field == Some(true) {
            let pos = a.vars[adr].pos;
            a.check_init_key(pos, adr, messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED);
        }
    }
    if null_fields.is_some() {
        let missing: Vec<usize> = (a.firstadr..a.nextadr)
            .filter(|&adr| {
                a.vars[adr].field == Some(true)
                    && a.null_var(adr)
                    && matches!(a.null_field(adr), Some(NullField::NonNull))
                    && !a.inits.is_member(adr)
            })
            .collect();
        a.report_null_fields(&missing, None, false);
    }
    for (i, f) in unit.fields.iter().enumerate() {
        if !f.flags.contains(Flags::STATIC) && (blank(f) || null_tracked(i)) {
            a.new_var(Var {
                name: f.name,
                pos: f.pos,
                is_final: blank(f),
                kind: VarKind::Local,
                field: Some(false),
                of: VarRef::Field(i),
                table: 0,
            });
        }
    }
    for m in &unit.methods {
        a.method(m);
    }
    (
        a.diagnostics,
        a.not_effectively_final,
        a.clear_events,
        a.capture_events,
        a.resource_scans,
    )
}

fn optimized_bool(e: &Expr) -> Option<bool> {
    if let Some(value) = e.constant.as_ref().and_then(Const::as_bool) {
        return Some(value);
    }
    let (and, a, b) = match &e.kind {
        ExprKind::Not(x) => return optimized_bool(x).map(|v| !v),
        ExprKind::Conditional {
            cond,
            then,
            otherwise,
            ..
        } => {
            let (t, f) = (optimized_bool(then), optimized_bool(otherwise));
            return match optimized_bool(cond) {
                Some(true) => t,
                Some(false) => f,
                None => t.filter(|_| t == f),
            };
        }
        ExprKind::CondAnd(a, b) => (true, a, b),
        ExprKind::CondOr(a, b) => (false, a, b),
        ExprKind::Binary {
            op: BinaryOp::And,
            lhs,
            rhs,
            ..
        } => (true, lhs, rhs),
        ExprKind::Binary {
            op: BinaryOp::Or,
            lhs,
            rhs,
            ..
        } => (false, lhs, rhs),
        _ => return None,
    };
    match (optimized_bool(a), optimized_bool(b)) {
        (Some(v), _) | (_, Some(v)) if v != and => Some(v),
        (Some(_), right) => right,
        (None, _) => None,
    }
}
