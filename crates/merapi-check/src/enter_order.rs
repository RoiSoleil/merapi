use merapi_diag::Diagnostic;
use merapi_model::Model;
use merapi_span::TextSize;
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};
use rustc_hash::FxHashMap;

use crate::enter::{NestKind, Sources};
use crate::todo::CompletionTimes;

struct Place {
    file: usize,
    class: Option<usize>,
    pos: TextSize,
    cyclic: bool,
    validated: bool,
}

struct Places<'a> {
    sources: &'a Sources,
    files: FxHashMap<usize, Vec<usize>>,
}

impl Places<'_> {
    fn find(&mut self, d: &Diagnostic) -> Option<Place> {
        let sources = self.sources;
        let span = d.primary.as_ref()?.span;
        let pos = span.range.start();
        let file = sources.files.iter().position(|f| f.file == span.file)?;
        let entered = |&c: &usize| {
            let class = &sources.classes()[c];
            class.file == file
                && matches!(class.kind, NestKind::Top | NestKind::Member)
                && !matches!(class.node.kind, PACKAGE_DECL | MODULE_DECL)
                && !sources.inside_local(c)
        };
        let classes = self.files.entry(file).or_insert_with(|| {
            let classes = 0..sources.classes().len();
            classes.filter(entered).collect()
        });
        let range = |c: usize| sources.classes()[c].node.range;
        let around = classes.iter().copied().filter(|&c| range(c).contains(pos));
        let class = around.max_by_key(|&c| range(c).start());
        let cyclic = d.key == crate::messages::CYCLIC_INHERITANCE;
        Some(Place {
            file,
            class,
            pos,
            cyclic,
            validated: d.key == crate::messages::CANT_SELECT_STATIC_CLASS_FROM_PARAM_TYPE,
        })
    }
}

fn child_at(node: &SyntaxNode, kind: impl Fn(SyntaxKind) -> bool) -> Option<SyntaxNode> {
    node.children().find(|n| kind(n.kind()))
}

fn time(
    sources: &Sources,
    times: &CompletionTimes,
    place: &Place,
    repeated: impl Fn() -> bool,
) -> Option<(usize, bool)> {
    if place.validated {
        return Some((usize::MAX, false));
    }
    let known = |time: usize| (time != usize::MAX).then_some((time, false));
    let Some(class) = place.class else {
        return known(times.imports[place.file]);
    };
    let node = sources.class_node(class)?;
    let within = |n: &SyntaxNode| n.text_range().contains(place.pos);
    if place.cyclic && child_at(&node, |k| k == TYPE_PARAMETERS).is_some_and(|p| within(&p)) {
        return known(times.members[class]);
    }
    let body = child_at(&node, |k| matches!(k, CLASS_BODY | ENUM_BODY));
    if let Some(body) = body.filter(|b| place.pos >= b.text_range().start()) {
        let constructor = node.kind() == RECORD_DECL
            && body.children().any(|m| {
                matches!(m.kind(), CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL) && within(&m)
            });
        return known(match constructor {
            true => times.records[class],
            false => times.members[class],
        });
    }
    if child_at(&node, |k| k == RECORD_HEADER).is_some_and(|h| within(&h)) {
        return known(times.records[class]);
    }
    let supertypes = child_at(&node, |k| matches!(k, EXTENDS_CLAUSE | IMPLEMENTS_CLAUSE))
        .is_some_and(|clause| place.pos >= clause.text_range().start());
    let argument = || {
        let token = node.token_at_offset(place.pos).right_biased()?;
        let nested = token.parent_ancestors().take_while(|n| *n != node);
        let arguments = nested.filter(|n| ast::TypeArguments::can_cast(n.kind()));
        let mut next = arguments.last()?.last_token()?.next_token();
        while let Some(t) = next.as_ref().filter(|t| t.kind().is_trivia()) {
            next = t.next_token();
        }
        Some(next.is_none_or(|t| t.kind() != DOT))
    };
    match supertypes && !argument().unwrap_or(false) && !repeated() {
        true => known(times.hierarchies[class]),
        false => known(times.headers[class]).map(|(time, _)| (time, !supertypes)),
    }
}

pub(crate) fn sort_entries(
    model: &Model,
    sources: &Sources,
    entries: Vec<(Option<usize>, Diagnostic)>,
) -> Vec<Diagnostic> {
    let times = &crate::todo::completion(model, sources).times;
    let mut places = Places {
        sources,
        files: FxHashMap::default(),
    };
    let mut last = (0, false);
    let mut timed: Vec<((usize, bool, usize), Diagnostic)> = Vec::with_capacity(entries.len());
    for (finished, d) in entries {
        let mut rank = 0;
        let found = match finished {
            Some(file) => Some((times.finished[file], false)).filter(|t| t.0 != usize::MAX),
            None => places.find(&d).and_then(|place| {
                if d.key == crate::messages::ALREADY_DEFINED_SINGLE_IMPORT
                    || d.key == crate::messages::ALREADY_DEFINED_STATIC_SINGLE_IMPORT
                    || d.key == crate::messages::ALREADY_DEFINED_THIS_UNIT
                {
                    return Some((times.finished[place.file], false));
                }
                if (place.cyclic || d.key == crate::messages::CANT_RESOLVE_TYPE)
                    && let Some(class) = place.class
                    && let Some(&(root, order)) = sources.cycles.get()?.qualifier_order.get(&class)
                {
                    rank = if place.cyclic { usize::MAX } else { order };
                    return Some((times.hierarchies[root], false));
                }
                let repeated = || timed.iter().any(|(_, seen)| *seen == d);
                time(sources, times, &place, repeated)
            }),
        };
        last = found.unwrap_or(last);
        timed.push(((last.0, last.1, rank), d));
    }
    timed.sort_by_key(|(time, _)| *time);
    timed.into_iter().map(|(_, d)| d).collect()
}

pub fn sort_entered(
    model: &Model,
    sources: &Sources,
    diagnostics: Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    if diagnostics.len() < 2 {
        return diagnostics;
    }
    let entries = diagnostics.into_iter().map(|d| (None, d)).collect();
    sort_entries(model, sources, entries)
}
