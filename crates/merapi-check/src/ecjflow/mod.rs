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
    pub unnecessary_else: bool,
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
        model: types.model,
        owning: o,
        not_owning: n,
        wrapper_cache: std::cell::RefCell::new(rustc_hash::FxHashMap::default()),
    });
    let mut facts = facts::collect(types, units, options.leak, names.as_ref());
    if options.leak {
        for unit in units {
            let Some(f) = facts.get_mut(&unit.file) else {
                continue;
            };
            if !f.lines.is_empty() {
                continue;
            }
            let Some(node) = sources
                .class_index(unit.class)
                .and_then(|i| sources.class_node(i))
            else {
                continue;
            };
            let top = node.ancestors().last().unwrap_or(node);
            let text = top.text().to_string();
            f.lines.push(0);
            for (i, b) in text.bytes().enumerate() {
                if b == b'\n' {
                    f.lines.push(i as u32 + 1);
                }
            }
        }
    }
    let empty = facts::Facts::default();
    let mut out = Vec::new();
    let mut dead = Vec::new();
    let mut field_info_files: Vec<FileId> = Vec::new();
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
        if !field_info_files.contains(&unit.file) {
            field_info_files.push(unit.file);
            if let Some(f) = facts.get(&unit.file) {
                out.extend(f.field_infos.iter().cloned());
            }
        }
        dead.extend(w.dead_compounds.into_iter().map(|p| (unit.file, p)));
    }
    (out, dead)
}
