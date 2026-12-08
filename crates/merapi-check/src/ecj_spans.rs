use merapi_diag::Diagnostic;
use merapi_span::{Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::enter::Sources;
use crate::messages;
use crate::unused::{statement_range, trimmed_range};

fn node_at(
    root: &SyntaxNode,
    pos: TextSize,
    accept: impl Fn(&SyntaxNode) -> bool,
) -> Option<SyntaxNode> {
    let token = root.token_at_offset(pos).right_biased()?;
    token
        .parent_ancestors()
        .take_while(|n| n.text_range().start() <= pos)
        .find(|n| accept(n) && crate::attr::pref(n) == pos)
}

fn exception_site(root: &SyntaxNode, pos: TextSize) -> Option<TextRange> {
    let node = node_at(root, pos, |n| {
        matches!(n.kind(), METHOD_CALL | NEW_EXPR | THROW_STMT)
    })
    .or_else(|| {
        let token = root.token_at_offset(pos).right_biased()?;
        token
            .parent_ancestors()
            .find(|n| n.kind() == THROW_STMT && n.text_range().start() == pos)
    })?;
    Some(match node.kind() {
        METHOD_CALL => statement_range(&node),
        _ => trimmed_range(&node),
    })
}

fn class_name(root: &SyntaxNode, pos: TextSize) -> Option<TextRange> {
    let token = root.token_at_offset(pos).right_biased()?;
    let decl = token
        .parent_ancestors()
        .find(|n| crate::enter::class_decl_kind(n.kind()))?;
    let name = ast::TypeDecl::cast(decl).and_then(|d| crate::enter::decl_name(&d))?;
    Some(name.text_range())
}

pub fn adjust(sources: &Sources, diagnostics: &[Diagnostic]) -> Vec<Diagnostic> {
    diagnostics
        .iter()
        .map(|d| {
            let mut d = d.clone();
            let Some(label) = d.primary.as_mut() else {
                return d;
            };
            if !label.span.range.is_empty() {
                return d;
            }
            let Some(file) = sources.files.iter().find(|f| f.file == label.span.file) else {
                return d;
            };
            let root = SyntaxNode::new_root(file.green.clone());
            let pos = label.span.range.start();
            if pos >= root.text_range().end() {
                return d;
            }
            let key = d.key;
            let range = if key == messages::UNREPORTED_EXCEPTION {
                exception_site(&root, pos)
            } else if key == messages::UNREPORTED_EXCEPTION_DEFAULT_CTOR {
                class_name(&root, pos)
            } else {
                None
            };
            if let Some(range) = range {
                label.span = Span::new(label.span.file, range);
            }
            d
        })
        .collect()
}
