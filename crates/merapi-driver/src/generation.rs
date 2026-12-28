use std::io;
use std::path::PathBuf;

use merapi_check::class_order::Names;
use merapi_check::ir::ClassUnit;
use merapi_check::messages as limits;
use merapi_codegen::PLAIN_TEXT;
use merapi_codegen::{ClassError, Failure, Limit};
use merapi_diag::{Diagnostic, MessageKey, messages};
use merapi_model::{ClassId, Model};
use merapi_span::{Span, Symbol, TextRange};

pub type Generated = (
    Symbol,
    PathBuf,
    Result<io::Result<Option<Vec<u8>>>, Vec<Diagnostic>>,
);

pub fn errors(unit: &ClassUnit, failure: Failure, ecj: bool) -> Vec<Diagnostic> {
    let at = |pos| Span::new(unit.file, TextRange::empty(pos));
    let failed = |reason: String| {
        Diagnostic::error(messages::CODEGEN_FAILED)
            .arg(unit.name.as_str().replace('/', "."))
            .arg(reason)
    };
    let plain = |key: MessageKey, pos| match ecj {
        true => failed(key.ecj.to_string()),
        false => Diagnostic::error(key).at(at(pos)),
    };
    match failure {
        Failure::Write(error) if !ecj && fills_the_pool(error) => {
            vec![plain(limits::LIMIT_POOL, unit.decl_pos)]
        }
        Failure::LongString(start) if !ecj => vec![
            Diagnostic::error(limits::LIMIT_STRING_OVERFLOW)
                .arg(start)
                .at(at(unit.decl_pos)),
        ],
        Failure::LongString(_) => vec![failed(ClassError::ConstantTooLong.to_string())],
        Failure::Write(error) => vec![failed(error.to_string())],
        Failure::Limits(found) => found
            .into_iter()
            .map(|(pos, limit)| match limit {
                Limit::Code => plain(limits::LIMIT_CODE, pos),
                Limit::Locals => plain(limits::LIMIT_LOCALS, pos),
                Limit::Stack => plain(limits::LIMIT_STACK, pos),
                Limit::Pool => plain(limits::LIMIT_POOL, pos),
                Limit::String => plain(limits::LIMIT_STRING, pos),
                Limit::Dimensions => Diagnostic::error(limits::LIMIT_DIMENSIONS).at(at(pos)),
                Limit::Parameters(name) => {
                    let captured = name.as_str().starts_with("val$");
                    let key = match ecj && captured {
                        true => limits::ECJ_LIMIT_SYNTHETIC_PARAMETERS,
                        false => limits::LIMIT_PARAMETERS,
                    };
                    Diagnostic::error(key).arg(name.as_str()).at(at(pos))
                }
            })
            .collect(),
    }
}

fn fills_the_pool(error: ClassError) -> bool {
    matches!(
        error,
        ClassError::PoolOverflow | ClassError::TooMany("fields" | "methods")
    )
}

pub fn stop_at_errors(
    model: &Model,
    units: &[ClassUnit],
    results: Vec<Generated>,
    written: bool,
) -> Vec<Generated> {
    let mut results: Vec<Option<Generated>> = results.into_iter().map(Some).collect();
    let mut kept = Vec::with_capacity(results.len());
    let mut stopped = false;
    for group in generation_order(model, units) {
        let skipped = stopped;
        for index in group {
            let Some(mut generated) = results.get_mut(index).and_then(Option::take) else {
                continue;
            };
            if skipped && generated.2.is_err() {
                generated.2 = Err(Vec::new());
            }
            if stopped && let Ok(Ok(held)) = &generated.2 {
                if held.is_none() && written {
                    let _ = std::fs::remove_file(&generated.1);
                }
                generated.2 = Err(Vec::new());
            }
            stopped |= matches!(&generated.2, Err(found) if !found.is_empty());
            kept.push(generated);
        }
    }
    kept
}

fn generation_order(model: &Model, units: &[ClassUnit]) -> Vec<Vec<usize>> {
    let mut groups: Vec<(ClassId, Vec<usize>)> = Vec::new();
    let mut known = rustc_hash::FxHashMap::default();
    for (index, unit) in units.iter().enumerate() {
        let top = merapi_check::outermost_class(model, unit.class);
        let at = *known.entry(top).or_insert(groups.len());
        if at == groups.len() {
            groups.push((top, Vec::new()));
        }
        groups[at].1.push(index);
    }
    let inner_first = |(_, mut group): (ClassId, Vec<usize>)| {
        group.sort_by_key(|&i| units[i].start_pos);
        let encloses = |outer: usize, inner: usize| {
            let nested = units[inner].name.as_str();
            let rest = nested.strip_prefix(units[outer].name.as_str());
            rest.is_some_and(|rest| rest.starts_with('$'))
        };
        let mut order = Vec::with_capacity(group.len());
        let mut open: Vec<usize> = Vec::new();
        for index in group {
            while let Some(last) = open.pop_if(|last| !encloses(*last, index)) {
                order.push(last);
            }
            open.push(index);
        }
        order.extend(open.into_iter().rev());
        order
    };
    groups.into_iter().map(inner_first).collect()
}

pub fn renamed(bytes: Vec<u8>, names: &Names) -> Vec<u8> {
    let short = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]);
    let count = short(8);
    let mut out = Vec::with_capacity(bytes.len() + 64);
    let mut copied = 0;
    let mut at = 10;
    let mut index = 1;
    while index < count {
        let size = match bytes[at] {
            1 => {
                let end = at + 3 + usize::from(short(at + 1));
                let text = &bytes[at + 3..end];
                let new = match text.strip_prefix(&[PLAIN_TEXT]) {
                    Some(plain) => Some(plain.to_vec()),
                    None => std::str::from_utf8(text)
                        .ok()
                        .and_then(|text| renamed_text(text, names))
                        .map(String::into_bytes),
                };
                if let Some(new) = new {
                    out.extend_from_slice(&bytes[copied..=at]);
                    out.extend_from_slice(&(new.len() as u16).to_be_bytes());
                    out.extend_from_slice(&new);
                    copied = end;
                }
                end - at
            }
            7 | 8 | 16 | 19 | 20 => 3,
            15 => 4,
            5 | 6 => 9,
            _ => 5,
        };
        index += if matches!(bytes[at], 5 | 6) { 2 } else { 1 };
        at += size;
    }
    out.extend_from_slice(&bytes[copied..]);
    out
}

fn renamed_text(text: &str, names: &Names) -> Option<String> {
    if !text.contains('$') {
        return None;
    }
    let known = |name: &str| names.get(&Symbol::intern(name));
    if let Some(name) = known(text) {
        return Some(name.as_str().to_string());
    }
    if !text.contains(';') {
        return None;
    }
    let mut out = String::new();
    let mut copied = 0;
    let mut at = 0;
    while let Some(kind) = text.as_bytes().get(at) {
        at += 1;
        if !matches!(kind, b'L' | b'T' | b'.') {
            continue;
        }
        let Some(length) = text[at..].find([';', '<', '.', ':']) else {
            break;
        };
        let end = at + length;
        if *kind == b'L'
            && let Some(name) = known(&text[at..end])
        {
            out.push_str(&text[copied..at]);
            out.push_str(name.as_str());
            copied = end;
        }
        at = end;
    }
    (copied > 0).then(|| out + &text[copied..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use merapi_classfile::write::ClassBuilder;

    #[test]
    fn too_many_members_are_too_many_constants() {
        let mut fields = ClassBuilder::new(65, 0x400, "C", Some("java/lang/Object"));
        let mut methods = ClassBuilder::new(65, 0x400, "C", Some("java/lang/Object"));
        for _ in 0..0xFFFF {
            fields.add_field(0, "a", "I");
            methods.add_method(0x400, "a", "()V");
        }
        assert!(fields.clone().begin_javac_order(0).is_ok());
        assert!(methods.clone().begin_javac_order(0).is_ok());
        fields.add_field(0, "a", "I");
        methods.add_method(0x400, "a", "()V");
        for mut class in [fields, methods] {
            let error = class.begin_javac_order(0).err().unwrap();
            assert!(fills_the_pool(error), "{error}");
        }
    }
}
