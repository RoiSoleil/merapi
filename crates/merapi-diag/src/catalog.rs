use std::fmt::Write;

use crate::emitter::Mode;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MessageKey {
    pub code: &'static str,
    pub merapi: &'static str,
    pub javac: &'static str,
    pub ecj: &'static str,
    pub raw: &'static str,
}

impl MessageKey {
    pub fn template(&self, mode: Mode) -> &'static str {
        match mode {
            Mode::Merapi => self.merapi,
            Mode::Javac => self.javac,
            Mode::Ecj => self.ecj,
        }
    }
}

const KIND_NAMES: &[(&str, &str)] = &[
    ("@interface", "kindname.annotation"),
    ("annotation", "kindname.annotation"),
    ("constructor", "kindname.constructor"),
    ("enum", "kindname.enum"),
    ("interface", "kindname.interface"),
    ("static", "kindname.static"),
    ("bound of type variable", "kindname.type.variable.bound"),
    ("type variable", "kindname.type.variable"),
    ("variable", "kindname.variable"),
    ("value", "kindname.value"),
    ("method", "kindname.method"),
    ("class", "kindname.class"),
    ("package", "kindname.package"),
    ("module", "kindname.module"),
    ("record component", "kindname.record.component"),
    ("record", "kindname.record"),
    ("static initializer", "kindname.static.init"),
    ("instance initializer", "kindname.instance.init"),
];

pub fn raw_kind_name(word: &str) -> Option<&'static str> {
    KIND_NAMES
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, raw)| *raw)
}

fn split_kind(text: &str) -> Option<(&'static str, &str)> {
    KIND_NAMES.iter().find_map(|(name, raw)| {
        text.strip_prefix(name)
            .and_then(|rest| rest.strip_prefix(' '))
            .map(|rest| (*raw, rest))
    })
}

pub(crate) fn raw_file_name(path: &str) -> &str {
    let path = match path.strip_suffix(')').and_then(|p| p.rsplit_once('(')) {
        Some((_, entry)) => entry,
        None => path,
    };
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

const RAW_FRAGMENT_TAG: char = '\u{1f}';

pub fn raw_fragment_ref(key: &str, text: impl Into<String>) -> String {
    format!("{RAW_FRAGMENT_TAG}{key}{RAW_FRAGMENT_TAG}{}", text.into())
}

fn fragment_text(arg: &str) -> &str {
    if let Some(rest) = arg.strip_prefix(RAW_FRAGMENT_TAG)
        && let Some((_, text)) = rest.split_once(RAW_FRAGMENT_TAG)
    {
        return text;
    }
    arg
}

fn fragment_key(arg: &str) -> Option<&str> {
    let rest = arg.strip_prefix(RAW_FRAGMENT_TAG)?;
    let (key, _) = rest.split_once(RAW_FRAGMENT_TAG)?;
    Some(key)
}

fn raw_argument(out: &mut String, arg: &str, conversion: &str) {
    let value = fragment_text(arg);
    match conversion {
        "kind" => out.push_str(raw_kind_name(value).unwrap_or(value)),
        "ks" => match split_kind(value) {
            Some((kind, rest)) => {
                out.push_str(kind);
                out.push_str(", ");
                out.push_str(rest);
            }
            None => out.push_str(value),
        },
        "frag" => match raw_fragment(arg, 0) {
            Some(fragment) => {
                out.push('(');
                out.push_str(&fragment);
                out.push(')');
            }
            None => out.push_str(value),
        },
        "args" if value == "no arguments" => out.push_str("compiler.misc.no.args"),
        _ if value == "unnamed package" => out.push_str("compiler.misc.unnamed.package"),
        "file" if value.ends_with(".sig") => out.push_str(value),
        "file" => out.push_str(raw_file_name(value)),
        _ if value == "<null>" => out.push_str("compiler.misc.type.null"),
        "tok" => out.push_str(match value {
            "<identifier>" => "token.identifier",
            "<character>" => "token.character",
            "<string>" => "token.string",
            "<integer>" => "token.integer",
            "<long integer>" => "token.long-integer",
            "<float>" => "token.float",
            "<double>" => "token.double",
            "<bad symbol>" => "token.bad-symbol",
            "<end of input>" => "token.end-of-input",
            _ => value,
        }),
        "loc" => match split_kind(value) {
            Some((kind, rest)) if !value.starts_with('(') => match rest.split_once(" of type ") {
                Some((name, ty)) => {
                    let _ = write!(out, "(compiler.misc.location.1: {kind}, {name}, {ty})");
                }
                None => {
                    let _ = write!(out, "(compiler.misc.location: {kind}, {rest}, null)");
                }
            },
            _ => out.push_str(value),
        },
        _ => out.push_str(value),
    }
}

pub fn format_raw(template: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(end) = after.find('}') else {
            out.push('{');
            rest = after;
            continue;
        };
        let spec = &after[..end];
        let (index, conversion) = spec.split_once(':').unwrap_or((spec, ""));
        match index.parse::<usize>() {
            Ok(index) => {
                if let Some(arg) = args.get(index) {
                    raw_argument(&mut out, arg, conversion);
                }
                rest = &after[end + 1..];
            }
            Err(_) => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    if out.contains(CAPTURE) {
        renumber_captures(&out)
    } else {
        out
    }
}

pub fn raw_reason(text: &str) -> String {
    let text = text.trim();
    let inner = text
        .strip_prefix('(')
        .and_then(|t| t.strip_suffix(')'))
        .unwrap_or(text);
    match raw_fragment(inner, 1) {
        Some(fragment) => format!("({fragment})"),
        None => format!("({inner})"),
    }
}

fn normalize_fragment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.trim().split('\n');
    if let Some(first) = lines.next() {
        out.push_str(first.trim_end());
    }
    for line in lines {
        out.push('\n');
        out.push_str(line.trim());
    }
    out
}

fn match_template<'a>(template: &str, text: &'a str, captures: &mut Vec<(usize, &'a str)>) -> bool {
    let Some(open) = template.find('{') else {
        return template == text;
    };
    let Some(prefix) = text.strip_prefix(&template[..open]) else {
        return false;
    };
    let after = &template[open + 1..];
    let Some(close) = after.find('}') else {
        return false;
    };
    let Ok(index) = after[..close].parse::<usize>() else {
        return false;
    };
    let rest = &after[close + 1..];
    let next_literal = &rest[..rest.find('{').unwrap_or(rest.len())];
    let depth = captures.len();
    if next_literal.is_empty() {
        if rest.is_empty() {
            captures.push((index, prefix));
            return true;
        }
        captures.push((index, ""));
        if match_template(rest, prefix, captures) {
            return true;
        }
        captures.truncate(depth);
        return false;
    }
    let mut ends = Vec::new();
    let mut from = 0;
    while let Some(at) = prefix[from..].find(next_literal) {
        let end = from + at;
        ends.push(end);
        from = end + 1;
        while !prefix.is_char_boundary(from) {
            from += 1;
        }
    }
    let balanced = |end: &usize| {
        let capture = &prefix[..*end];
        capture.matches('<').count() == capture.matches('>').count()
    };
    let (first, second): (Vec<usize>, Vec<usize>) = ends.into_iter().partition(balanced);
    for end in first.into_iter().chain(second) {
        captures.push((index, &prefix[..end]));
        if match_template(rest, &prefix[end..], captures) {
            return true;
        }
        captures.truncate(depth);
    }
    false
}

fn raw_fragment(text: &str, depth: usize) -> Option<String> {
    raw_fragment_with(text, depth, fragment_key(text))
}

fn raw_fragment_with(text: &str, depth: usize, preferred: Option<&str>) -> Option<String> {
    if depth > 4 {
        return None;
    }
    let text = fragment_text(text);
    let normalized = normalize_fragment(text);
    let unwrapped = normalized
        .strip_prefix('(')
        .and_then(|t| t.strip_suffix(')'));
    let mut captures = Vec::new();
    for (key, template, conversions) in crate::misc::FRAGMENTS {
        if preferred.is_some() && preferred != Some(*key) {
            continue;
        }
        captures.clear();
        if !match_template(template, &normalized, &mut captures)
            && !unwrapped.is_some_and(|t| {
                captures.clear();
                match_template(template, t, &mut captures)
            })
        {
            continue;
        }
        let mut out = String::from(*key);
        for index in 0..conversions.len() {
            out.push_str(if index == 0 { ": " } else { ", " });
            let Some((_, value)) = captures.iter().find(|(i, _)| *i == index) else {
                continue;
            };
            match conversions.as_bytes()[index] {
                b'k' => out.push_str(raw_kind_name(value).unwrap_or(value)),
                b'f' => match raw_fragment(value, depth + 1) {
                    Some(nested) => {
                        out.push('(');
                        out.push_str(&nested);
                        out.push(')');
                    }
                    None => out.push_str(value),
                },
                b'l' => raw_argument(&mut out, value, "loc"),
                _ if *value == "no arguments" => out.push_str("compiler.misc.no.args"),
                _ => out.push_str(value),
            }
        }
        return Some(out);
    }
    None
}

pub const POSITION_MARK: char = '\u{1}';

pub fn raw_position(offset: u32) -> String {
    format!("{POSITION_MARK}{offset}{POSITION_MARK}")
}

const CAPTURE: &str = "compiler.misc.type.captureof: ";

fn renumber_captures(text: &str) -> String {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(CAPTURE) {
        let start = at + CAPTURE.len();
        out.push_str(&rest[..start]);
        let digits = rest[start..]
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len() - start);
        let id = &rest[start..start + digits];
        let index = match seen.iter().position(|s| *s == id) {
            Some(index) => index,
            None => {
                seen.push(id);
                seen.len() - 1
            }
        };
        let _ = write!(out, "{}", index + 1);
        rest = &rest[start + digits..];
    }
    out.push_str(rest);
    out
}

pub fn format_message(template: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after
            .find('}')
            .and_then(|end| Some((end, after[..end].parse::<usize>().ok()?)))
        {
            Some((end, index)) => {
                if let Some(arg) = args.get(index) {
                    out.push_str(fragment_text(arg));
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::format_message;

    #[test]
    fn placeholders() {
        let args = vec!["-foo".to_string(), "x".to_string()];
        assert_eq!(
            format_message("invalid flag: {0}", &args),
            "invalid flag: -foo"
        );
        assert_eq!(format_message("{1}{0}{1}", &args), "x-foox");
        assert_eq!(
            format_message("no {placeholder}", &args),
            "no {placeholder}"
        );
        assert_eq!(format_message("tail {", &args), "tail {");
    }

    #[test]
    fn raw_conversions() {
        let args = vec![
            "method".to_string(),
            "class p.A".to_string(),
            "variable s of type java.lang.String".to_string(),
            "constructor A(int)".to_string(),
            "(compiler.misc.location: kindname.class, B, null)".to_string(),
        ];
        assert_eq!(
            super::format_raw("k: {0:kind}, {1:loc}, {2:loc}, {3:ks}, {4:loc}", &args),
            "k: kindname.method, (compiler.misc.location: kindname.class, p.A, null), \
             (compiler.misc.location.1: kindname.variable, s, java.lang.String), \
             kindname.constructor, A(int), (compiler.misc.location: kindname.class, B, null)"
        );
    }
}
