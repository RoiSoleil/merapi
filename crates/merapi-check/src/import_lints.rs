use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, Model, Nesting};
use merapi_span::{Span, TextRange, TextSize};
use merapi_syntax::ast::AstNode;
use rustc_hash::FxHashMap;

use crate::enter::{Sources, green_name_texts, green_token_positions};
use crate::messages;
use crate::types::Types;

struct Hit {
    declared: Option<usize>,
    warning: Diagnostic,
}

pub fn import_deprecations(model: &Model, sources: &Sources) -> Vec<Diagnostic> {
    let mut hits: Vec<(usize, Vec<Hit>)> = Vec::new();
    let mut checked: FxHashMap<ClassId, bool> = FxHashMap::default();
    for file in 0..sources.files.len() {
        let mut qualifiers = sources.scope(model, file).qualifiers.iter();
        let deprecated = qualifiers.any(|&class| {
            *checked
                .entry(class)
                .or_insert_with(|| has_deprecated(model, sources, class))
        });
        if !deprecated {
            continue;
        }
        let found = deprecated_imports(model, sources, file);
        if !found.is_empty() {
            hits.push((file, found));
        }
    }
    if hits.is_empty() {
        return Vec::new();
    }
    let times = &crate::todo::completion(model, sources).times;
    hits.sort_by_key(|(file, _)| times.imports[*file]);
    let known = |file: usize, hit: &Hit| {
        hit.declared
            .is_none_or(|class| times.headers[class] < times.imports[file])
    };
    hits.into_iter()
        .flat_map(|(file, found)| found.into_iter().filter(move |hit| known(file, hit)))
        .map(|hit| hit.warning)
        .collect()
}

fn has_deprecated(model: &Model, sources: &Sources, class: ClassId) -> bool {
    let deprecated = Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0);
    let nesting = model.complete(class).map(|info| info.nesting);
    sources
        .class_deprecation(model, class)
        .intersects(deprecated)
        || matches!(nesting, Ok(Nesting::Member { outer }) if has_deprecated(model, sources, outer))
}

fn deprecated_imports(model: &Model, sources: &Sources, file: usize) -> Vec<Hit> {
    let mut out = Vec::new();
    let on_import = sources.options.source <= 8;
    let root = sources.root(file);
    for import in root.imports() {
        let Some(name) = import.name().filter(|_| !import.is_module()) else {
            continue;
        };
        let texts = green_name_texts(name.syntax());
        let plain = !import.is_static() && !import.is_on_demand();
        let qualifier = match import.is_on_demand() {
            true => texts.len(),
            false => texts.len() - 1,
        };
        let mut chain: Vec<(ClassId, usize)> = Vec::new();
        let limit = match plain && !on_import {
            true => qualifier,
            false => texts.len(),
        };
        for i in 1..limit {
            let class = match chain.last() {
                Some(&(outer, _)) => sources.find_member_type(model, outer, &texts[i]),
                None => sources.find(model, file, &texts[..=i].join("/")),
            };
            match class {
                Some(class) => chain.push((class, i)),
                None if chain.is_empty() => {}
                None => break,
            }
        }
        if chain.is_empty() {
            continue;
        }
        let dots = {
            let green = import.syntax().green();
            let mut out = Vec::new();
            let start = import.syntax().text_range().start();
            let dot = merapi_syntax::SyntaxKind::DOT as u16;
            green_token_positions(&green, start, dot, &mut out);
            out
        };
        let mut report = |limit: usize| {
            for &(class, segment) in chain.iter().filter(|(_, segment)| *segment < limit) {
                let at = Span::new(
                    sources.files[file].file,
                    TextRange::empty(dots.get(segment - 1).copied().unwrap_or(TextSize::from(0))),
                );
                out.extend(hit(model, sources, class, at));
            }
        };
        report(qualifier);
        if plain && on_import {
            report(texts.len());
        }
    }
    out
}

fn hit(model: &Model, sources: &Sources, class: ClassId, at: Span) -> Option<Hit> {
    let deprecated = Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0);
    let source = sources.class_index(class);
    let (flags, declared) = match source.and_then(|i| Some((i, sources.class_node(i)?))) {
        Some((i, node)) => {
            let declaration = sources.decl(i);
            let mods = declaration.as_ref().and_then(crate::enter::decl_modifiers);
            let flags = crate::enter::decl_deprecation(&node, mods.as_ref(), false);
            let documented = crate::enter::javadoc_deprecated(&node);
            (Flags(flags), (!documented).then_some(i))
        }
        None => (model.complete(class).ok()?.flags, None),
    };
    if !flags.intersects(deprecated) {
        return None;
    }
    let types = Types::new(model, &sources.syms);
    let location = match model.complete(class).map(|i| i.nesting) {
        Ok(Nesting::Member { outer }) => types.class_symbol(outer),
        _ => match model.class_name(class).as_str().rsplit_once('/') {
            Some((package, _)) => package.replace('/', "."),
            None => "unnamed package".to_string(),
        },
    };
    let shown = types.class_symbol(class);
    let shown = match types.syms.raw {
        true => shown,
        false => {
            let name = merapi_diag::names::strip(&shown, &types);
            name.rsplit('.').next().unwrap_or_default().to_string()
        }
    };
    let (key, category) = match flags.contains(Flags::DEPRECATED_REMOVAL) {
        true => (messages::HAS_BEEN_DEPRECATED_FOR_REMOVAL, "removal"),
        false => (messages::HAS_BEEN_DEPRECATED, "deprecation"),
    };
    let warning = Diagnostic::warning(key)
        .arg(shown)
        .arg(location)
        .lint(category)
        .at(at);
    Some(Hit { declared, warning })
}
