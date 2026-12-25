mod diagnose;
mod lex;
mod modifiers;
mod parse;
mod report;
mod scan;
mod tables;
mod token;

use merapi_diag::{Diagnostic, MessageKey, Severity};
use merapi_span::{FileId, Span, TextRange};
use merapi_syntax::messages;

use report::Problem;
use scan::Source;

pub use scan::Options;

const OWN_CHECKS: [MessageKey; 5] = [
    messages::ENUM_CANT_BE_GENERIC,
    messages::ILLEGAL_MODIFIERS,
    messages::ILLEGAL_MODIFIERS_FOR_ELIDED_TYPE,
    messages::NO_ANNOTATIONS_ON_DOT_CLASS,
    messages::TYPE_ANNOTATIONS_ILLEGAL_HERE,
];
const MAX_PROBLEMS: usize = 100;

fn replaced(d: &Diagnostic) -> bool {
    d.severity == Severity::Error
        && !OWN_CHECKS.contains(&d.key)
        && (d.key.ecj.starts_with("Syntax error") || d.key == messages::PREMATURE_EOF)
}

pub fn rediagnose(
    file: FileId,
    text: &str,
    options: Options,
    diagnostics: Vec<Diagnostic>,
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
    if found.problems.is_empty() {
        let kept = diagnostics.into_iter();
        return kept
            .filter(|d| !replaced(d) || !within(d, &found.ignored))
            .collect();
    }
    let mut all: Vec<Diagnostic> = found
        .problems
        .into_iter()
        .map(|p| {
            let range = TextRange::new(p.start.into(), p.end.max(p.start).into());
            let mut d = Diagnostic::error(p.key).at(Span::new(file, range));
            d.args = p.args;
            d
        })
        .collect();
    all.extend(diagnostics.into_iter().filter(|d| !replaced(d)));
    all.sort_by_key(|d| d.primary.as_ref().map(|l| l.span.range.start()));
    all
}
