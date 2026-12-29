mod checks;
mod diagnose;
mod lex;
mod modifiers;
mod parse;
mod partial;
mod recover;
mod report;
mod rules;
mod scan;
mod tables;
mod token;

use merapi_diag::{Diagnostic, MessageKey, Severity};
use merapi_span::{FileId, Span, TextRange};
use merapi_syntax::{Repair, RepairPlace, SyntaxKind, SyntaxNode, messages};

use diagnose::Edit;
use report::Problem;
use scan::Source;

pub use scan::Options;

const UNTYPED: MessageKey = messages::INVALID_METH_DECL_RET_TYPE_REQ;
const OWN_CHECKS: [MessageKey; 5] = [
    messages::ENUM_CANT_BE_GENERIC,
    messages::ILLEGAL_MODIFIERS,
    messages::ILLEGAL_MODIFIERS_FOR_ELIDED_TYPE,
    messages::NO_ANNOTATIONS_ON_DOT_CLASS,
    messages::TYPE_ANNOTATIONS_ILLEGAL_HERE,
];
const CASE_LABELS: [MessageKey; 2] = [
    merapi_check::ecj_messages::ARROW_IN_CASE_STATEMENT,
    merapi_check::ecj_messages::MULTI_CONSTANT_CASE_LABELS,
];
const MAX_PROBLEMS: usize = 100;

pub fn repeated(d: &Diagnostic) -> bool {
    d.key == merapi_check::messages::TYPE_FOUND_REQ
        || d.key == merapi_check::messages::ECJ_PRIMITIVE_BOUND
}

fn replaced(d: &Diagnostic) -> bool {
    d.severity == Severity::Error
        && !OWN_CHECKS.contains(&d.key)
        && (d.key.ecj.starts_with("Syntax error")
            || d.key == messages::PREMATURE_EOF
            || d.key == messages::ASSERT_AS_IDENTIFIER
            || d.key == messages::ENUM_AS_IDENTIFIER
            || merapi_syntax::lexical(d.key))
}

fn consumed(d: &Diagnostic) -> bool {
    CASE_LABELS.contains(&d.key)
        || d.key == merapi_check::ecj_messages::SWITCH_EXPRESSIONS_NOT_SUPPORTED
        || d.key == merapi_check::messages::JAVA_FEATURE_NOT_SUPPORTED
}

fn directive(kind: SyntaxKind) -> bool {
    use SyntaxKind::*;
    matches!(
        kind,
        REQUIRES_DIRECTIVE
            | EXPORTS_DIRECTIVE
            | OPENS_DIRECTIVE
            | USES_DIRECTIVE
            | PROVIDES_DIRECTIVE
    )
}

fn emptied(source: &Source, region: &recover::TypeRegion, repairs: &mut Vec<Repair>) {
    let mut from = region.start.max(0) as u32;
    let first = region.members.first().map_or(region.end, |m| m.0).max(0) as u32;
    if source.left_open(from).is_some() {
    } else if let Some(opened) = source.opened_between(from, first) {
        from = opened;
    } else {
        repairs.push(Repair {
            place: RepairPlace::After(from),
            kinds: vec![SyntaxKind::L_BRACE],
        });
    }
    let last = (region.end, region.end, false);
    for &(start, end, field) in region.members.iter().chain([&last]) {
        let start = start.max(0) as u32;
        if from < start && source.holds_more(from, start) {
            repairs.push(Repair {
                place: RepairPlace::Over(from, start),
                kinds: Vec::new(),
            });
        }
        let end = (end + 1).max(0) as u32;
        let unfinished = source.unfinished_value(start, end);
        if let Some(value) = unfinished.filter(|_| field) {
            repairs.push(Repair {
                place: RepairPlace::Over(value, end),
                kinds: vec![SyntaxKind::SEMICOLON],
            });
        } else if field && !source.ended(end) {
            repairs.push(Repair {
                place: RepairPlace::After(end),
                kinds: vec![SyntaxKind::SEMICOLON],
            });
        }
        from = from.max(end);
    }
}

fn rebuilt(source: &Source, header: &parse::Header, repairs: &mut Vec<Repair>) {
    repairs.retain(|r| {
        let (RepairPlace::After(place) | RepairPlace::Over(place, _)) = r.place;
        !(header.name_end..=header.end).contains(&place)
    });
    let mut gap = |from: u32, to: u32, kinds: Vec<SyntaxKind>| {
        if !kinds.is_empty() {
            repairs.push(Repair {
                place: RepairPlace::After(from),
                kinds,
            });
        }
        if !source.empty(from, to) {
            repairs.push(Repair {
                place: RepairPlace::Over(from, to),
                kinds: Vec::new(),
            });
        }
    };
    let opened = source.end_of(token::LPAREN, header.name_end);
    let mut from = opened.unwrap_or(header.name_end);
    let mut kinds = match opened {
        Some(_) => Vec::new(),
        None => vec![SyntaxKind::L_PAREN],
    };
    for &(start, end) in &header.parameters {
        gap(from, start, std::mem::take(&mut kinds));
        from = end;
        kinds.push(SyntaxKind::COMMA);
    }
    kinds.retain(|&k| k != SyntaxKind::COMMA);
    match source.end_of(token::RPAREN, from) {
        Some(closed) if closed <= header.closed => from = source.past_arguments(header.closed),
        _ => kinds.push(SyntaxKind::R_PAREN),
    }
    if !header.body {
        kinds.push(SyntaxKind::SEMICOLON);
    }
    gap(from, header.end, kinds);
}

fn place(d: &Diagnostic) -> Option<TextRange> {
    d.primary.as_ref().map(|l| l.span.range)
}

fn repair(source: &Source, edit: &Edit) -> Repair {
    let assigned = !edit.over && edit.tokens == [token::IDENTIFIER] && source.lone_name(edit.start);
    let tokens = match assigned {
        true => &[token::EQUAL, token::IDENTIFIER],
        false => edit.tokens.as_slice(),
    };
    let kinds = tokens.iter().flat_map(|&token| scan::kinds(token));
    Repair {
        place: match edit.over {
            true => RepairPlace::Over(edit.start, edit.end),
            false => RepairPlace::After(edit.start),
        },
        kinds: kinds.copied().collect(),
    }
}

pub fn rediagnose(
    file: FileId,
    text: &str,
    options: Options,
    diagnostics: Vec<Diagnostic>,
    reparse: impl FnMut(&[Repair]) -> (SyntaxNode, Vec<Diagnostic>),
) -> Vec<Diagnostic> {
    let mut found = diagnose(file, text, options, diagnostics, reparse);
    found.retain(|d| d.key != messages::ECJ_GRAMMAR_CHECK);
    found
}

fn diagnose(
    file: FileId,
    text: &str,
    options: Options,
    diagnostics: Vec<Diagnostic>,
    mut reparse: impl FnMut(&[Repair]) -> (SyntaxNode, Vec<Diagnostic>),
) -> Vec<Diagnostic> {
    if !diagnostics.iter().any(replaced) {
        return diagnostics;
    }
    let source = Source::new(text, options);
    let Some(found) = parse::unit(&source, MAX_PROBLEMS) else {
        return diagnostics;
    };
    let within = |d: &Diagnostic, ranges: &[(u32, u32)]| {
        let start = d.primary.as_ref().map(|l| u32::from(l.span.range.start()));
        start.is_some_and(|at| {
            ranges
                .iter()
                .any(|&(start, end)| (start..end).contains(&at))
        })
    };
    if found.problems.is_empty() && found.checked.is_empty() {
        let (_, repaired) = reparse(&[]);
        let kept = repaired.into_iter();
        return kept
            .filter(|d| !replaced(d) || !within(d, &found.ignored))
            .collect();
    }
    let stopped = |d: &Diagnostic| {
        let at = u32::from(place(d)?.start());
        let mut bodies = found.stopped.iter();
        bodies.find(|b| (b.start..b.end).contains(&at))
    };
    let reduced = |d: &&Diagnostic| {
        let Some((body, range)) = stopped(d).filter(|_| consumed(d)).zip(place(d)) else {
            return false;
        };
        let end = u32::from(range.end());
        end <= body.at
            && (!CASE_LABELS.contains(&d.key) || !source.lexemes(end, body.at).is_empty())
    };
    let before: Vec<Diagnostic> = diagnostics.iter().filter(reduced).cloned().collect();
    let mut diagnostics = diagnostics;
    let arrays = diagnostics
        .iter()
        .filter(|d| d.key == messages::RESTRICTED_TYPE_NOT_ALLOWED_ARRAY);
    let arrays: Vec<Diagnostic> = arrays.cloned().collect();
    let known: Vec<_> = diagnostics.iter().map(|d| (d.key, place(d))).collect();
    let mut repairs: Vec<Repair> = found.adapted;
    let closes = |start: u32, edit: &Edit| {
        edit.over && edit.start == start && edit.tokens.is_empty() && source.emptily_closed(start)
    };
    for edit in &found.edits {
        let mut bodies = found.bodies.iter();
        if bodies.any(|b| b.0 <= edit.start && edit.end <= b.1 && !closes(b.0, edit)) {
            repairs.push(repair(&source, edit));
        }
    }
    let broken = |h: &&parse::Header| {
        let mut problems = found.problems.iter();
        problems.any(|p| h.start <= p.start && p.start < h.end)
    };
    let headers: Vec<&parse::Header> = found.headers.iter().filter(broken).collect();
    for header in &headers {
        rebuilt(&source, header, &mut repairs);
    }
    for region in &found.regions {
        emptied(&source, region, &mut repairs);
    }
    let open = found.headers.iter().filter_map(|h| h.unclosed);
    repairs.extend(open.map(|end| Repair {
        place: RepairPlace::After(source.last_end(end)),
        kinds: vec![SyntaxKind::R_BRACE],
    }));
    repairs.extend(found.unclosed.iter().map(|&end| Repair {
        place: RepairPlace::After(end),
        kinds: vec![SyntaxKind::R_BRACE],
    }));
    for &(start, end) in &found.removed {
        let inside = |place| start <= place && place <= end;
        repairs.retain(|r| match r.place {
            RepairPlace::After(place) | RepairPlace::Over(place, _) => !inside(place),
        });
        repairs.push(Repair {
            place: RepairPlace::Over(start, end),
            kinds: Vec::new(),
        });
    }
    repairs.extend(found.dropped.iter().map(|&(start, end)| Repair {
        place: RepairPlace::Over(start, end),
        kinds: Vec::new(),
    }));
    if options.module {
        let (root, _) = reparse(&[]);
        let directives = root.descendants().filter(|n| directive(n.kind()));
        for node in directives {
            let range = partial::trimmed(&node);
            let list = node.kind() == SyntaxKind::PROVIDES_DIRECTIVE;
            let words = node.children_with_tokens();
            let mut words = words.filter(|w| !w.kind().is_trivia());
            let first = words.nth(1).map_or(0, |w| w.text_range().end().into());
            let (start, end) = (range.start().into(), range.end().into());
            let mut problems = found.problems.iter();
            if problems.any(|p| start <= p.start && p.start < end && !(list && p.start > first)) {
                repairs.push(Repair {
                    place: RepairPlace::Over(start, end),
                    kinds: Vec::new(),
                });
            }
        }
    }
    let touched = |&(start, _): &(u32, u32)| {
        !source.emptily_closed(start)
            && !headers.iter().any(|h| h.start < start && start < h.end)
            && !found.removed.iter().any(|r| r.0 < start && start < r.1)
    };
    let mut touched: Vec<(u32, u32)> = found.failed.iter().copied().filter(touched).collect();
    touched.dedup();
    if !touched.is_empty() || !repairs.is_empty() {
        let (root, repaired) = reparse(&repairs);
        diagnostics = repaired;
        let source = source.repaired(&repairs);
        let mut cut = false;
        for (start, end) in touched {
            if let Some(at) = parse::broken_at(&source, start, end) {
                partial::keep(&root, start, end, at, &mut repairs);
                cut = true;
            }
        }
        if cut {
            diagnostics = reparse(&repairs).1;
        }
    }
    diagnostics.retain(|d| {
        d.key != messages::RESTRICTED_TYPE_NOT_ALLOWED_ARRAY && known.contains(&(d.key, place(d)))
    });
    diagnostics.retain(|d| {
        let mut types = found.types.iter();
        !consumed(d) && d.key != messages::ECJ_NOT_STATEMENT
            || stopped(d).is_none() && types.all(|types| within(d, types))
    });
    diagnostics.extend(before);
    diagnostics.extend(arrays);
    let error = |key, start: u32, end: u32| {
        let range = TextRange::new(start.into(), end.max(start).into());
        Diagnostic::error(key).at(Span::new(file, range))
    };
    let mut all: Vec<Diagnostic> = found
        .problems
        .into_iter()
        .chain(found.checked)
        .map(|p| {
            let mut d = error(p.key, p.start, p.end);
            d.args = p.args;
            d
        })
        .collect();
    let recovered = found.untyped.is_some();
    all.extend(
        diagnostics.into_iter().filter(|d| {
            !replaced(d) && (!recovered || d.key != UNTYPED || within(d, &found.bodies))
        }),
    );
    let untyped = found.untyped.into_iter().flatten();
    all.extend(untyped.map(|(start, end)| error(UNTYPED, start, end)));
    all.sort_by_key(|d| d.primary.as_ref().map(|l| l.span.range.start()));
    all
}
