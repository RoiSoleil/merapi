use merapi_diag::Diagnostic;
use merapi_span::TextSize;
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;

const NESTED_CLASSES_FIRST_SINCE: u32 = 22;

#[derive(Clone, Copy)]
pub(crate) enum Analyzer {
    Alive,
    Assign,
}

fn in_class_body(node: &SyntaxNode) -> bool {
    let parent = node.parent();
    parent.is_some_and(|p| matches!(p.kind(), CLASS_BODY | ENUM_BODY))
}

fn is_class(node: &SyntaxNode) -> bool {
    matches!(
        node.kind(),
        CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL
    )
}

fn rank(member: &SyntaxNode, analyzer: Analyzer, javac: u32) -> u8 {
    let method = matches!(
        member.kind(),
        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
    );
    let is_static = member.kind() == ENUM_CONSTANT
        || member.children().any(|c| {
            c.kind() == MODIFIERS && c.children_with_tokens().any(|t| t.kind() == STATIC_KW)
        })
        || member.children_with_tokens().any(|t| t.kind() == STATIC_KW);
    if javac < NESTED_CLASSES_FIRST_SINCE {
        return match (method, is_static) {
            (true, _) => 2,
            (false, true) => 0,
            (false, false) => 1,
        };
    }
    match (analyzer, is_class(member), method) {
        (Analyzer::Alive, true, _) => 0,
        (Analyzer::Alive, _, true) => 3,
        (Analyzer::Alive, _, _) => 2 - u8::from(is_static),
        (Analyzer::Assign, true, _) => 3,
        (Analyzer::Assign, _, true) => 2,
        (Analyzer::Assign, _, _) => 1 - u8::from(is_static),
    }
}

fn key(root: &SyntaxNode, pos: TextSize, analyzer: Analyzer, javac: u32) -> Vec<(u8, TextSize)> {
    let token = root.token_at_offset(pos).right_biased();
    let ancestors = || token.iter().flat_map(|t| t.parent_ancestors());
    let leaf = match analyzer {
        Analyzer::Alive => None,
        Analyzer::Assign => ancestors()
            .find(|n| n.kind() == TRY_STMT)
            .and_then(|t| t.children().find(|c| c.kind() == BLOCK)),
    };
    let mut path = vec![(0, leaf.map_or(pos, |body| body.text_range().end()))];
    for node in ancestors() {
        let start = node.text_range().start();
        if in_class_body(&node) {
            path.push((rank(&node, analyzer, javac), start));
        } else if is_class(&node)
            || node.kind() == CLASS_BODY && !node.parent().is_some_and(|p| is_class(&p))
        {
            path.push((0, start));
        }
        if node == *root {
            break;
        }
    }
    path.reverse();
    path
}

pub(crate) fn sort(
    diagnostics: &mut [Diagnostic],
    root: &SyntaxNode,
    analyzer: Analyzer,
    javac: u32,
) {
    diagnostics.sort_by_cached_key(|d| {
        let pos = d.primary.as_ref().map(|l| l.span.range.start());
        pos.map(|pos| key(root, pos, analyzer, javac))
    });
}
