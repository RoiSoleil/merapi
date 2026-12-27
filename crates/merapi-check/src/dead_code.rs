use merapi_model::ClassId;
use merapi_span::{FileId, TextSize};
use rustc_hash::FxHashSet;

use crate::ir::*;
use crate::walk::PartMut;

type IsDead<'d> = &'d dyn Fn(TextSize) -> bool;

fn clear_expr(e: &mut Expr, dead: IsDead<'_>) {
    if matches!(e.kind, ExprKind::Lambda(_) | ExprKind::MethodRef(_)) && dead(e.pos) {
        e.kind = ExprKind::Null;
        return;
    }
    if let ExprKind::Lambda(l) = &mut e.kind {
        clear_block(&mut l.body, dead);
    }
    if let ExprKind::Switch(s) = &mut e.kind {
        for case in &mut s.cases {
            clear_stmts(&mut case.stmts, dead);
        }
    }
    e.for_each_child_mut(&mut |child| clear_expr(child, dead));
}

fn clear_stmts(stmts: &mut [Stmt], dead: IsDead<'_>) {
    for stmt in stmts {
        if dead(stmt.pos) {
            stmt.kind = StmtKind::Empty;
            continue;
        }
        for part in stmt.parts_mut() {
            match part {
                PartMut::Expr(e) => clear_expr(e, dead),
                PartMut::Stmt(s) => clear_stmts(std::slice::from_mut(s), dead),
            }
        }
    }
}

fn clear_block(block: &mut Block, dead: IsDead<'_>) {
    clear_stmts(&mut block.stmts, dead);
}

pub fn remove_dead_code(units: &mut Vec<ClassUnit>, dead: &dyn Fn(FileId, TextSize) -> bool) {
    let mut removed: FxHashSet<ClassId> = FxHashSet::default();
    units.retain(|unit| {
        let kept = !dead(unit.file, unit.decl_pos);
        if !kept {
            removed.insert(unit.class);
        }
        kept
    });
    for unit in units {
        let file = unit.file;
        let dead = &|pos: TextSize| dead(file, pos);
        for method in &mut unit.methods {
            if let Some(body) = &mut method.body {
                clear_block(body, dead);
            }
        }
        for initializer in &mut unit.initializers {
            match initializer {
                Initializer::Field { value, .. } => clear_expr(value, dead),
                Initializer::Block { body, .. } => clear_block(body, dead),
            }
        }
        unit.nest.nest_members.retain(|c| !removed.contains(c));
        unit.nest.local_classes.retain(|c| !removed.contains(c));
    }
}
