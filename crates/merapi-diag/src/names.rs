use std::borrow::Cow;

const OPEN: char = '\u{2}';
const SEP: char = '\u{1f}';
const SHOWN: char = '\u{3}';
const HIDDEN: char = '\u{4}';

pub fn mark_class(out: &mut String, qualified: &str, simple: &str) {
    out.push(OPEN);
    out.push_str(qualified);
    out.push(SEP);
    out.push_str(simple);
    out.push(SHOWN);
}

pub fn mark_usage(out: &mut String, qualified: &str, simple: &str) {
    out.push(OPEN);
    out.push_str(qualified);
    out.push(SEP);
    out.push_str(simple);
    out.push(HIDDEN);
}

struct Name<'a> {
    start: usize,
    end: usize,
    qualified: &'a str,
    simple: &'a str,
    shown: bool,
}

fn key(simple: &str) -> &str {
    simple.rsplit('.').next().unwrap_or(simple)
}

fn scan(text: &str) -> Vec<Name<'_>> {
    let mut names = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find(OPEN).map(|i| from + i) {
        let body = open + OPEN.len_utf8();
        let Some(close) = text[body..].find([SHOWN, HIDDEN]).map(|i| body + i) else {
            break;
        };
        let inner = &text[body..close];
        let (qualified, simple) = inner.split_once(SEP).unwrap_or((inner, inner));
        names.push(Name {
            start: open,
            end: close + SHOWN.len_utf8(),
            qualified,
            simple,
            shown: text[close..].starts_with(SHOWN),
        });
        from = close + SHOWN.len_utf8();
    }
    names
}

pub fn simplify(text: &str) -> Cow<'_, str> {
    if !text.contains(OPEN) {
        return Cow::Borrowed(text);
    }
    let names = scan(text);
    let mut usages: Vec<(&str, &str)> = Vec::new();
    for n in &names {
        let usage = (key(n.simple), n.qualified);
        if !usages.contains(&usage) {
            usages.push(usage);
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for n in &names {
        out.push_str(&text[last..n.start]);
        if n.shown {
            let k = key(n.simple);
            let clash = usages.iter().any(|(uk, uq)| *uk == k && *uq != n.qualified);
            out.push_str(if clash { n.qualified } else { n.simple });
        }
        last = n.end;
    }
    out.push_str(&text[last..]);
    Cow::Owned(out)
}

pub fn strip(text: &str) -> Cow<'_, str> {
    if !text.contains(OPEN) {
        return Cow::Borrowed(text);
    }
    let names = scan(text);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for n in &names {
        out.push_str(&text[last..n.start]);
        if n.shown {
            out.push_str(n.simple);
        }
        last = n.end;
    }
    out.push_str(&text[last..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(q: &str, s: &str) -> String {
        let mut out = String::new();
        mark_class(&mut out, q, s);
        out
    }

    fn usage(q: &str, s: &str) -> String {
        let mut out = String::new();
        mark_usage(&mut out, q, s);
        out
    }

    #[test]
    fn distinct_simple_names_stay_short() {
        let text = format!(
            "{} to {}",
            class("java.util.List", "List"),
            class("p.Map", "Map")
        );
        assert_eq!(simplify(&text), "List to Map");
    }

    #[test]
    fn clashing_simple_names_are_qualified() {
        let text = format!(
            "{}<{}> cannot be converted to {}",
            class("java.util.List", "List"),
            class("java.lang.String", "String"),
            class("p.List", "List")
        );
        assert_eq!(
            simplify(&text),
            "java.util.List<String> cannot be converted to p.List"
        );
    }

    #[test]
    fn inner_chains_clash_on_their_own_name() {
        let text = format!("{} and {}", class("p.A.B", "A.B"), class("q.B", "B"));
        assert_eq!(simplify(&text), "p.A.B and q.B");
    }

    #[test]
    fn hidden_usages_qualify_without_printing() {
        let text = format!("{}T and {}", usage("", "T"), class("p.T", "T"));
        assert_eq!(simplify(&text), "T and p.T");
        assert_eq!(strip(&text), "T and T");
    }
}
