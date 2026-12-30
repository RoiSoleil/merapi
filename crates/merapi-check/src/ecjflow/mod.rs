mod context;
mod facts;
mod info;
mod leak;
mod nullbounds;
mod nulldefaults;
mod nulloverride;
pub mod nulls;
mod nullwalk;
mod walk;

use merapi_diag::Diagnostic;
use merapi_span::{FileId, Span, TextRange, TextSize};

use crate::enter::Sources;
use crate::ir::ClassUnit;
use crate::messages;
use crate::unused::Tainted;
use merapi_syntax::ast;
use merapi_syntax::ast::AstNode;

fn int_literal_zero(node: &merapi_syntax::SyntaxNode) -> bool {
    let mut node = node.clone();
    while node.kind() == merapi_syntax::SyntaxKind::PAREN_EXPR {
        let Some(inner) = node.children().find(|c| ast::Expr::can_cast(c.kind())) else {
            return false;
        };
        node = inner;
    }
    ast::Literal::cast(node)
        .is_some_and(|l| !l.is_negated() && l.value() == ast::LiteralValue::Int(0))
}

#[derive(Clone, Copy)]
pub struct Options {
    pub dead_code: bool,
    pub unnecessary_else: bool,
    pub trivial_if: bool,
    pub null: bool,
    pub asserts: bool,
    pub comparing_identical: bool,
    pub empty_statement: bool,
    pub unused_label: bool,
    pub unused_allocation: bool,
    pub leak: bool,
    pub leak_owning: bool,
}

pub use nulldefaults::missing_defaults;

pub type Analysis = (Vec<Diagnostic>, Vec<(FileId, TextRange)>);

pub fn analyse(
    sources: &Sources,
    types: &crate::types::Types<'_>,
    units: &[ClassUnit],
    tainted: &Tainted,
    options: Options,
    owning: Option<(&str, &str)>,
    null_env: Option<&nulls::NullEnv<'_>>,
) -> Analysis {
    let null_ctx = null_env.map(|env| nulls::Nulls::new(types.model, sources, env, types.mt));
    let names = owning.map(|(o, n)| facts::OwningNames {
        sources,
        model: types.model,
        owning: o,
        not_owning: n,
        wrapper_cache: std::cell::RefCell::new(rustc_hash::FxHashMap::default()),
    });
    let mut facts = facts::collect(
        types,
        units,
        options.leak,
        names.as_ref(),
        null_ctx.as_ref(),
    );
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
        if options.empty_statement {
            empty_statements(&node, unit.file, tainted, &mut out);
        }
        let mut w = walk::Walker::new(
            unit.file,
            facts.get(&unit.file).unwrap_or(&empty),
            options,
            tainted,
        );
        w.nulls = null_ctx.as_ref();
        w.members(&node, &node, tainted);
        out.extend(w.out);
        let file_index = sources.classes()[index].file;
        for (missing, referencing, pos) in w.indirect.take() {
            let order = (
                (1u64 << 60) | ((file_index as u64) << 32),
                crate::enter::ECJ_INDIRECT_ANALYSIS,
                TextSize::from(0),
                0,
                String::new(),
                pos,
            );
            let mut d = Diagnostic::error(crate::messages::INDIRECTLY_REFERENCED_MISSING_TYPE);
            if let Some(referencing) = referencing {
                d = d
                    .arg(types.raw_class_name(missing))
                    .arg(types.raw_class_name(referencing))
                    .at(merapi_span::Span::new(
                        unit.file,
                        merapi_span::TextRange::new(TextSize::from(0), TextSize::from(0)),
                    ));
            }
            sources.ecj_indirect_first(missing, order, d);
        }
        if !field_info_files.contains(&unit.file) {
            field_info_files.push(unit.file);
            if let Some(f) = facts.get(&unit.file) {
                out.extend(f.field_infos.iter().cloned());
            }
            if let Some(n) = null_ctx.as_ref().filter(|n| n.type_use) {
                let root = node.ancestors().last().unwrap_or_else(|| node.clone());
                out.extend(nullbounds::check_file(n, sources, units, unit.file, &root));
            }
        }
        let compounds = w.dead_compounds.into_iter().map(TextRange::empty);
        dead.extend(compounds.chain(w.dead_ranges).map(|r| (unit.file, r)));
    }
    if let Some(n) = null_ctx.as_ref() {
        for unit in units {
            let facts = facts.get(&unit.file).and_then(|f| f.nulls.as_deref());
            out.extend(nulldefaults::check_unit(n, sources, unit, facts));
        }
    }
    if let Some(n) = null_ctx.as_ref().filter(|n| n.mt.is_some()) {
        for unit in units {
            out.extend(nulloverride::check_unit(n, sources, unit));
        }
    }
    (out, dead)
}

pub fn compilation_unit_empty_statements(sources: &Sources) -> Vec<Diagnostic> {
    use merapi_syntax::SyntaxKind::*;
    let mut out = Vec::new();
    for (index, file) in sources.files.iter().enumerate() {
        let root = sources.root(index);
        if root.is_implicitly_declared_class() {
            continue;
        }
        for child in root.syntax().children() {
            if child.kind() == EMPTY_DECL {
                out.push(
                    Diagnostic::warning(messages::SUPERFLUOUS_SEMICOLON)
                        .at(Span::new(file.file, child.text_range())),
                );
            }
        }
    }
    out
}

pub fn undocumented_empty_blocks(sources: &Sources) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (index, file) in sources.files.iter().enumerate() {
        let root = sources.root(index);
        for node in root.syntax().descendants() {
            if let Some(range) = undocumented_empty_block(&node) {
                out.push(
                    Diagnostic::warning(crate::ecj_messages::UNDOCUMENTED_EMPTY_BLOCK)
                        .at(Span::new(file.file, range)),
                );
            }
        }
    }
    out
}

fn undocumented_empty_block(node: &merapi_syntax::SyntaxNode) -> Option<TextRange> {
    use merapi_syntax::SyntaxKind::*;
    if !matches!(node.kind(), BLOCK | CLASS_BODY | ENUM_BODY | SWITCH_BLOCK) {
        return None;
    }
    let parent = node.parent()?;
    match parent.kind() {
        RECORD_DECL | ENUM_CONSTANT | COMPACT_CONSTRUCTOR_DECL => return None,
        CONSTRUCTOR_DECL => {
            let parameters = ast::ConstructorDecl::cast(parent)?.parameters()?;
            parameters.params().next()?;
        }
        _ => {}
    }
    let mut start = None;
    for element in node.children_with_tokens() {
        match element.kind() {
            L_BRACE => start = Some(element.text_range().start()),
            R_BRACE => return Some(TextRange::new(start?, element.text_range().end())),
            WHITESPACE => {}
            SEMICOLON if node.kind() == ENUM_BODY => {}
            _ => return None,
        }
    }
    None
}

fn block_unclosed(block: &merapi_syntax::SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::*;
    !block
        .children_with_tokens()
        .any(|e| e.as_token().is_some_and(|t| t.kind() == R_BRACE))
}

fn body_bearing(node: &merapi_syntax::SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::*;
    matches!(
        node.kind(),
        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL | INITIALIZER | LAMBDA_EXPR
    )
}

fn recovery_suppressed(
    stmt: &merapi_syntax::SyntaxNode,
    file: FileId,
    tainted: &Tainted,
    unit_broken: bool,
) -> bool {
    use merapi_syntax::SyntaxKind::*;
    if unit_broken || tainted.hard_syntax_suppressed(file, stmt.text_range().start()) {
        return true;
    }
    for anc in stmt.ancestors() {
        if anc.kind() != BLOCK {
            continue;
        }
        let Some(parent) = anc.parent() else {
            continue;
        };
        if !body_bearing(&parent) || !block_unclosed(&anc) {
            continue;
        }
        if matches!(parent.kind(), INITIALIZER | LAMBDA_EXPR) {
            return true;
        }
        if parent
            .parent()
            .is_some_and(|p| p.kind() == COMPILATION_UNIT)
        {
            return true;
        }
    }
    false
}

fn empty_statements(
    root: &merapi_syntax::SyntaxNode,
    file: FileId,
    tainted: &Tainted,
    out: &mut Vec<Diagnostic>,
) {
    use merapi_syntax::SyntaxKind::*;
    let top = root.ancestors().last().unwrap_or_else(|| root.clone());
    let implicit =
        ast::CompilationUnit::cast(top.clone()).is_some_and(|u| u.is_implicitly_declared_class());
    let implicit_unclosed = implicit
        && top.descendants().any(|n| {
            if n.kind() != BLOCK || !block_unclosed(&n) {
                return false;
            }
            let Some(parent) = n.parent() else {
                return false;
            };
            if !body_bearing(&parent) {
                return false;
            }
            if parent
                .parent()
                .is_some_and(|p| p.kind() == COMPILATION_UNIT)
            {
                return true;
            }
            parent.kind() == LAMBDA_EXPR
                && parent.ancestors().any(|a| {
                    a.kind() == FIELD_DECL
                        && a.parent().is_some_and(|p| p.kind() == COMPILATION_UNIT)
                })
        });
    let unit_broken = implicit && (tainted.unit_syntax(file) || implicit_unclosed);
    fn scan(
        node: &merapi_syntax::SyntaxNode,
        root: &merapi_syntax::SyntaxNode,
        file: FileId,
        tainted: &Tainted,
        unit_broken: bool,
        out: &mut Vec<Diagnostic>,
    ) {
        for child in node.children() {
            if child != *root
                && crate::enter::is_class_level(&child)
                && !child
                    .ancestors()
                    .any(|a| matches!(a.kind(), BLOCK | NEW_EXPR))
            {
                continue;
            }
            if child.kind() == EMPTY_DECL {
                out.push(
                    Diagnostic::warning(messages::SUPERFLUOUS_SEMICOLON)
                        .at(Span::new(file, child.text_range())),
                );
            }
            if child.kind() == EMPTY_STMT {
                let then_without_else = child
                    .parent()
                    .and_then(ast::IfStmt::cast)
                    .is_some_and(|i| i.else_branch().is_none());
                if !then_without_else && !recovery_suppressed(&child, file, tainted, unit_broken) {
                    let useful = child.parent().is_some_and(|p| {
                        matches!(
                            p.kind(),
                            IF_STMT | WHILE_STMT | DO_STMT | FOR_STMT | FOREACH_STMT | LABELED_STMT
                        )
                    });
                    let key = if useful {
                        messages::EMPTY_CONTROL_FLOW_STATEMENT
                    } else {
                        messages::SUPERFLUOUS_SEMICOLON
                    };
                    out.push(Diagnostic::warning(key).at(Span::new(file, child.text_range())));
                }
            }
            scan(&child, root, file, tainted, unit_broken, out);
        }
    }
    scan(root, root, file, tainted, unit_broken, out);
}
