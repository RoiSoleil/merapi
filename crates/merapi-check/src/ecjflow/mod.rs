mod context;
mod facts;
mod info;
mod leak;
mod walk;

use merapi_diag::Diagnostic;
use merapi_span::{FileId, TextSize};

use crate::enter::Sources;
use crate::ir::ClassUnit;
use crate::unused::Tainted;

#[derive(Clone, Copy)]
pub struct Options {
    pub dead_code: bool,
    pub trivial_if: bool,
    pub null: bool,
    pub asserts: bool,
    pub comparing_identical: bool,
    pub leak: bool,
    pub leak_owning: bool,
}

pub type Analysis = (Vec<Diagnostic>, Vec<(FileId, TextSize)>);

pub fn analyse(
    sources: &Sources,
    types: &crate::types::Types<'_>,
    units: &[ClassUnit],
    tainted: &Tainted,
    options: Options,
    owning: Option<(&str, &str)>,
) -> Analysis {
    let names = owning.map(|(o, n)| facts::OwningNames {
        sources,
        owning: o,
        not_owning: n,
    });
    let facts = facts::collect(types, units, options.leak, names.as_ref());
    let empty = facts::Facts::default();
    let mut out = Vec::new();
    let mut dead = Vec::new();
    for unit in units {
        let Some(index) = sources.class_index(unit.class) else {
            continue;
        };
        let Some(node) = sources.class_node(index) else {
            continue;
        };
        if node.ancestors().skip(1).any(|a| {
            matches!(
                a.kind(),
                merapi_syntax::SyntaxKind::BLOCK | merapi_syntax::SyntaxKind::NEW_EXPR
            )
        }) {
            continue;
        }
        let mut w = walk::Walker::new(
            unit.file,
            facts.get(&unit.file).unwrap_or(&empty),
            options,
            tainted,
        );
        w.members(&node, &node, tainted);
        out.extend(w.out);
        dead.extend(w.dead_compounds.into_iter().map(|p| (unit.file, p)));
    }
    (out, dead)
}
