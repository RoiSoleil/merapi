use merapi_model::{ClassId, Model, Nesting};
use merapi_span::TextSize;
use rustc_hash::FxHashSet;

use crate::enter::Sources;
use crate::ir::{ClassUnit, Expr, ExprKind, Initializer, LocalId, MethodKind, Stmt, StmtKind};
use crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE;
use crate::walk::Part;

#[derive(Default)]
struct NullChecks {
    anonymous: Vec<ClassId>,
    outer: Option<LocalId>,
    end: TextSize,
    erased: Option<TextSize>,
    matched: Option<TextSize>,
    lowered: Option<(TextSize, TextSize)>,
    captured: Option<TextSize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Captured,
    Created,
    Assigned,
    Declared,
    Other,
}

impl NullChecks {
    fn unit(&mut self, unit: &ClassUnit, end: TextSize) {
        self.captured = None;
        self.end = end;
        for m in &unit.methods {
            let constructor = matches!(m.kind, MethodKind::Constructor { .. });
            self.outer = m.params.first().copied().filter(|_| constructor);
            if let Some(body) = &m.body {
                self.stmts(&body.stmts);
            }
        }
        self.outer = None;
        for i in &unit.initializers {
            match i {
                Initializer::Field { value, .. } => self.expr(value, Place::Other),
                Initializer::Block { body, .. } => self.stmts(&body.stmts),
            }
        }
    }

    fn stmts(&mut self, all: &[Stmt]) {
        for s in all {
            let place = match &s.kind {
                StmtKind::Local { .. } => Place::Declared,
                StmtKind::Expr(_) => Place::Assigned,
                _ => Place::Other,
            };
            s.visit_parts(&mut |part| match part {
                Part::Expr(e) => self.expr(e, place),
                Part::Stmt(s) => self.stmts(std::slice::from_ref(s)),
            });
        }
    }

    fn expr(&mut self, e: &Expr, place: Place) {
        if let ExprKind::NullCheck(inner) = &e.kind {
            let pos = inner.pos;
            let outer = matches!(inner.kind, ExprKind::Local(id) if Some(id) == self.outer);
            let last = match place {
                Place::Captured => &mut self.captured,
                Place::Created => &mut self.erased,
                Place::Declared => &mut self.matched,
                Place::Assigned if !outer => &mut self.erased,
                _ => {
                    let time = match place {
                        Place::Assigned => self.end,
                        _ => pos,
                    };
                    self.lowered = self.lowered.max(Some((time, pos)));
                    return self.expr(inner, Place::Other);
                }
            };
            *last = (*last).max(Some(pos));
        }
        let place = match &e.kind {
            ExprKind::Indy(_) => Place::Captured,
            ExprKind::New { class, .. } if self.anonymous.contains(class) => Place::Created,
            ExprKind::Assign { .. } => Place::Assigned,
            _ => Place::Other,
        };
        e.for_each_child(&mut |c| self.expr(c, place));
    }
}

fn unplaced(unit: &ClassUnit) -> bool {
    let generated = |k: &MethodKind| {
        matches!(
            k,
            MethodKind::Constructor {
                generated: true,
                calls_this: false,
                ..
            }
        )
    };
    let last = unit.initializers.iter().rev().find(|i| !i.is_static());
    matches!(last, Some(Initializer::Block { .. }))
        && !unit.uses_assert
        && unit.methods.iter().any(|m| generated(&m.kind))
        && last_field(unit).is_none()
}

fn last_field(unit: &ClassUnit) -> Option<TextSize> {
    unit.initializers.iter().rev().find_map(|i| match i {
        Initializer::Field {
            is_static,
            pos,
            start,
            ..
        } => Some(if *is_static { *pos } else { *start }),
        Initializer::Block { .. } => None,
    })
}

fn after(unit: &ClassUnit, position: TextSize) -> TextSize {
    let first_static = unit.initializers.iter().find(|i| i.is_static());
    match first_static {
        _ if unit.uses_assert => unit.start_pos,
        Some(Initializer::Field { pos, .. } | Initializer::Block { pos, .. }) => *pos,
        None => last_field(unit).unwrap_or(position),
    }
}

fn host(unit: &ClassUnit) -> ClassId {
    unit.nest.host.unwrap_or(unit.class)
}

fn translated_before(nests: &[Vec<ClassUnit>], model: &Model) -> FxHashSet<ClassId> {
    let hosts: FxHashSet<ClassId> = nests.iter().flatten().map(host).collect();
    let bases = |units: &[ClassUnit]| {
        let mut out = Vec::new();
        for unit in units {
            let mut base = unit.superclass;
            while let Some(class) = base {
                let outer = crate::resolve::outermost_class(model, class);
                if outer != host(unit) && hosts.contains(&outer) {
                    out.push(outer);
                    break;
                }
                base = model.complete(class).ok().and_then(|i| i.superclass_id());
            }
        }
        out
    };
    let mut before = FxHashSet::default();
    let mut done = FxHashSet::default();
    for units in nests {
        let mut open = bases(units);
        while let Some(class) = open.pop() {
            if !done.contains(&class) && before.insert(class) {
                let nest = nests.iter().find(|n| n.first().map(host) == Some(class));
                open.extend(nest.into_iter().flat_map(|n| bases(n)));
            }
        }
        done.extend(units.first().map(host));
    }
    before
}

pub fn place_returns(
    nests: &mut [Vec<ClassUnit>],
    sources: &Sources,
    model: &Model,
    javac: u32,
    ecj: bool,
) {
    if ecj || javac < LOWER_BEFORE_LAMBDAS_SINCE || !nests.iter().flatten().any(unplaced) {
        return;
    }
    let before = translated_before(nests, model);
    for units in nests.iter_mut().filter(|n| n.iter().any(unplaced)) {
        if units.first().is_none_or(|u| before.contains(&host(u))) {
            continue;
        }
        let end = |u: &ClassUnit| {
            let node = sources.class_index(u.class);
            let node = node.and_then(|i| sources.class_node(i));
            node.map_or(TextSize::from(u32::MAX), |n| n.text_range().end())
        };
        let mut order: Vec<usize> = (0..units.len()).collect();
        order.sort_by_cached_key(|&i| end(&units[i]));
        let anonymous = |c: &ClassId| {
            let info = model.complete(*c);
            info.is_ok_and(|i| matches!(i.nesting, Nesting::Anonymous { .. }))
        };
        let mut checks = NullChecks {
            anonymous: units.iter().map(|u| u.class).filter(anonymous).collect(),
            ..Default::default()
        };
        let mut captured = None;
        for &i in &order {
            checks.unit(&units[i], end(&units[i]));
            captured = checks.captured.or(captured);
        }
        let mut position = captured
            .or(checks.lowered.map(|(_, pos)| pos))
            .or(checks.matched)
            .or(checks.erased)
            .unwrap_or_default();
        for i in order {
            let unit = &mut units[i];
            if unplaced(unit) {
                unit.init_return = Some(position);
            }
            position = after(unit, position);
        }
    }
}
