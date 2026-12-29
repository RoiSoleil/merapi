use merapi_span::TextRange;
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::{Repair, RepairPlace, SyntaxNode};

fn statement(node: &SyntaxNode) -> bool {
    let kind = node.kind();
    (BLOCK as u16..=LABELED_STMT as u16).contains(&(kind as u16))
        && !matches!(
            kind,
            FOR_INIT
                | FOR_UPDATE
                | RESOURCE_SPEC
                | RESOURCE
                | CATCH_CLAUSE
                | CATCH_PARAMETER
                | FINALLY_CLAUSE
                | SWITCH_BLOCK
                | SWITCH_GROUP
                | SWITCH_RULE
                | SWITCH_LABEL
                | DEFAULT_LABEL
                | CASE_CONSTANT
                | CASE_PATTERN
                | GUARD
        )
}

pub fn trimmed(node: &SyntaxNode) -> TextRange {
    let tokens = node.descendants_with_tokens();
    let mut tokens = tokens
        .filter_map(|e| e.into_token())
        .filter(|t| !t.kind().is_trivia());
    let Some(first) = tokens.next() else {
        return node.text_range();
    };
    let last = tokens.last().unwrap_or_else(|| first.clone());
    TextRange::new(first.text_range().start(), last.text_range().end())
}

fn ended(node: &SyntaxNode) -> bool {
    let tokens = node
        .descendants_with_tokens()
        .filter_map(|e| e.into_token());
    let last = tokens.filter(|t| !t.kind().is_trivia()).last();
    last.is_some_and(|t| matches!(t.kind(), SEMICOLON | R_BRACE))
}

fn complete(node: &SyntaxNode, at: u32, kept: &mut Vec<(u32, u32)>) {
    for child in node.children() {
        let range = trimmed(&child);
        let (start, end) = (u32::from(range.start()), u32::from(range.end()));
        if start >= at {
            break;
        }
        if statement(&child) && end <= at && ended(&child) {
            kept.push((start, end));
        } else if end > at {
            complete(&child, at, kept);
        }
    }
}

pub fn keep(root: &SyntaxNode, start: u32, end: u32, at: u32, repairs: &mut Vec<Repair>) {
    let mut kept = Vec::new();
    let around = root.descendants().filter(|n| {
        let range = n.text_range();
        n.kind() == BLOCK
            && u32::from(range.start()) < start.max(1)
            && u32::from(range.end()) >= at
            && u32::from(range.start()) + 1 >= start
    });
    if let Some(body) = around.into_iter().next() {
        complete(&body, at, &mut kept);
    }
    repairs.retain(|r| match r.place {
        RepairPlace::After(place) => {
            !(start..=end).contains(&place) || kept.iter().any(|k| k.0 < place && place <= k.1)
        }
        RepairPlace::Over(from, to) => {
            from < start || to > end || kept.iter().any(|k| k.0 <= from && to <= k.1)
        }
    });
    let mut from = start;
    kept.push((end, end));
    for (first, last) in kept {
        if from < first {
            repairs.push(Repair {
                place: RepairPlace::Over(from, first),
                kinds: Vec::new(),
            });
        }
        from = last;
    }
}
