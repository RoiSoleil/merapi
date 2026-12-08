mod context;
mod facts;
mod info;
mod walk;

use merapi_diag::Diagnostic;

use crate::enter::Sources;
use crate::ir::ClassUnit;
use crate::unused::Tainted;

#[derive(Clone, Copy)]
pub struct Options {
    pub dead_code: bool,
    pub trivial_if: bool,
    pub null: bool,
    pub asserts: bool,
}

pub fn analyse(
    sources: &Sources,
    types: &crate::types::Types<'_>,
    units: &[ClassUnit],
    tainted: &Tainted,
    options: Options,
) -> Vec<Diagnostic> {
    let facts = facts::collect(types, units);
    let empty = facts::Facts::default();
    let mut out = Vec::new();
    for unit in units {
        let Some(index) = sources.class_index(unit.class) else {
            continue;
        };
        let Some(node) = sources.class_node(index) else {
            continue;
        };
        let mut w = walk::Walker::new(unit.file, facts.get(&unit.file).unwrap_or(&empty), options);
        w.members(&node, &node, tainted);
        out.extend(w.out);
    }
    out
}
