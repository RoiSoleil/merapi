use std::borrow::Cow;

const OPEN: char = '\u{2}';
const CLOSE: char = '\u{3}';
const PART: char = '\u{1e}';

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Simple,
    Display,
    Usage,
}

impl Form {
    fn tag(self) -> char {
        match self {
            Form::Simple => 'S',
            Form::Display => 'D',
            Form::Usage => 'U',
        }
    }

    fn of(tag: char) -> Option<Form> {
        match tag {
            'S' => Some(Form::Simple),
            'D' => Some(Form::Display),
            'U' => Some(Form::Usage),
            _ => None,
        }
    }
}

pub struct TypeVar {
    pub name: String,
    pub clause: Option<[String; 3]>,
    pub origin: Option<(usize, u32)>,
}

pub trait Resolve {
    fn class(&self, id: usize, form: Form) -> (String, String);
    fn type_var(&self, class: usize, index: u32, clause: bool) -> TypeVar;

    fn finish_headers(&self) {}

    fn parameters(&self, _class: usize, _method: u32) -> Option<String> {
        None
    }
}

pub fn mark_class(out: &mut String, id: usize, form: Form) {
    out.push(OPEN);
    out.push(form.tag());
    out.push_str(&id.to_string());
    out.push(CLOSE);
}

pub fn mark_type_var(out: &mut String, class: usize, index: u32) {
    out.push(OPEN);
    out.push('V');
    out.push_str(&class.to_string());
    out.push('.');
    out.push_str(&index.to_string());
    out.push(CLOSE);
}

pub fn mark_unattributed_type_var(out: &mut String, class: usize, index: u32) {
    let at = out.len() + OPEN.len_utf8();
    mark_type_var(out, class, index);
    out.replace_range(at..=at, "E");
}

pub fn unattribute(text: &str, class: usize) -> String {
    let marked = |tag: char| format!("{OPEN}{tag}{class}.");
    text.replace(&marked('V'), &marked('E'))
}

pub fn mark_parameters(out: &mut String, class: usize, method: u32, params: &str) {
    out.push(OPEN);
    out.push_str(&format!("P{class}.{method}"));
    out.push(PART);
    out.push_str(params);
    out.push(CLOSE);
}

pub fn open_hidden(out: &mut String) {
    out.push(OPEN);
    out.push('H');
}

pub fn open_intersection(out: &mut String) {
    out.push(OPEN);
    out.push('I');
}

pub fn mark_part(out: &mut String) {
    out.push(PART);
}

pub fn close_group(out: &mut String) {
    out.push(CLOSE);
}

pub fn is_marked(text: &str) -> bool {
    text.contains(OPEN)
}

pub fn sanitize(text: &str) -> Cow<'_, str> {
    if text.contains([OPEN, CLOSE, PART]) {
        Cow::Owned(text.replace([OPEN, CLOSE, PART], ""))
    } else {
        Cow::Borrowed(text)
    }
}

enum Node {
    Text(String),
    Class {
        qualified: String,
        simple: String,
        shown: bool,
    },
    Var {
        id: (usize, u32),
        name: String,
        source: (usize, u32),
        attributed: bool,
    },
    Intersection {
        raw: String,
        parts: Vec<Vec<Node>>,
    },
    Hidden(Vec<Vec<Node>>),
    Seq(Vec<Node>),
}

struct Parser<'t, 'r> {
    text: &'t str,
    at: usize,
    resolve: Option<&'r dyn Resolve>,
}

impl Parser<'_, '_> {
    fn seq(&mut self) -> Vec<Node> {
        let mut nodes = Vec::new();
        loop {
            let rest = &self.text[self.at..];
            let Some(i) = rest.find([OPEN, CLOSE, PART]) else {
                if !rest.is_empty() {
                    nodes.push(Node::Text(rest.to_string()));
                }
                self.at = self.text.len();
                return nodes;
            };
            if i > 0 {
                nodes.push(Node::Text(rest[..i].to_string()));
            }
            self.at += i;
            if !rest[i..].starts_with(OPEN) {
                return nodes;
            }
            let start = self.at;
            self.at += OPEN.len_utf8();
            if let Some(node) = self.marker(start) {
                nodes.push(node);
            }
        }
    }

    fn close(&mut self) {
        if self.text[self.at..].starts_with(CLOSE) {
            self.at += CLOSE.len_utf8();
        }
    }

    fn marker(&mut self, start: usize) -> Option<Node> {
        let rest = &self.text[self.at..];
        let tag = rest.chars().next()?;
        self.at += tag.len_utf8();
        if tag == 'I' || tag == 'H' {
            let mut parts = Vec::new();
            while self.text[self.at..].starts_with(PART) {
                self.at += PART.len_utf8();
                parts.push(self.seq());
            }
            self.close();
            if tag == 'H' {
                return Some(Node::Hidden(parts));
            }
            return Some(Node::Intersection {
                raw: self.text[start..self.at].to_string(),
                parts,
            });
        }
        let body = &self.text[self.at..];
        let end = body.find([OPEN, CLOSE, PART]).unwrap_or(body.len());
        let id = &body[..end];
        if tag == 'P' && body[end..].starts_with(PART) {
            self.at += end + PART.len_utf8();
            let params = self.seq();
            self.close();
            let (class, method) = id.split_once('.')?;
            let method = (class.parse().ok()?, method.parse().ok()?);
            let shown = self.resolve.and_then(|r| r.parameters(method.0, method.1));
            return Some(Node::Seq(match shown {
                Some(text) => parse(&text, self.resolve),
                None => params,
            }));
        }
        if !body[end..].starts_with(CLOSE) {
            return Some(Node::Text(self.text[start..self.at].to_string()));
        }
        self.at += end;
        self.close();
        if tag == 'V' || tag == 'E' {
            let (class, index) = id.split_once('.')?;
            let source = (class.parse().ok()?, index.parse().ok()?);
            let var = self.resolve.map(|r| r.type_var(source.0, source.1, false));
            return Some(Node::Var {
                id: var.as_ref().and_then(|v| v.origin).unwrap_or(source),
                name: var.map_or_else(|| "?".to_string(), |v| v.name),
                source,
                attributed: tag == 'V',
            });
        }
        let form = Form::of(tag)?;
        let (qualified, simple) = match self.resolve {
            Some(r) => r.class(id.parse().ok()?, form),
            None => (id.to_string(), id.to_string()),
        };
        if simple.contains(OPEN) {
            return Some(Node::Seq(parse(&simple, self.resolve)));
        }
        Some(Node::Class {
            qualified,
            simple,
            shown: form != Form::Usage,
        })
    }
}

fn parse(text: &str, resolve: Option<&dyn Resolve>) -> Vec<Node> {
    let mut parser = Parser {
        text,
        at: 0,
        resolve,
    };
    let mut nodes = Vec::new();
    while parser.at < text.len() {
        nodes.extend(parser.seq());
        if let Some(c) = text[parser.at..].chars().next() {
            parser.at += c.len_utf8();
        }
    }
    nodes
}

fn key(simple: &str) -> &str {
    simple.rsplit('.').next().unwrap_or(simple)
}

fn unattributed([owner, hidden, bounds]: &mut [String; 3]) {
    let method = owner.split_once(" <").and_then(|(kind, rest)| {
        let name = rest.split_once('(')?.0.rsplit_once('>')?.1;
        Some(format!("{kind} {name}"))
    });
    match method {
        Some(method) => {
            *owner = method;
            hidden.clear();
        }
        None => bounds.clear(),
    }
}

type VarEntry = ((usize, u32), String, [Vec<Node>; 3]);

struct Clauses<'r> {
    resolve: Option<&'r dyn Resolve>,
    usages: Vec<(String, String)>,
    vars: Vec<VarEntry>,
    intersections: Vec<(String, Vec<Vec<Node>>)>,
    simple: bool,
}

impl Clauses<'_> {
    fn usage(&mut self, simple: &str, qualified: &str) {
        let k = key(simple);
        if !self
            .usages
            .iter()
            .any(|(uk, uq)| uk == k && uq == qualified)
        {
            self.usages.push((k.to_string(), qualified.to_string()));
        }
    }

    fn discover(&mut self, nodes: &[Node]) {
        for n in nodes {
            match n {
                Node::Text(_) => {}
                Node::Hidden(parts) => {
                    for p in parts {
                        self.discover(p);
                    }
                }
                Node::Seq(nodes) => self.discover(nodes),
                Node::Class {
                    qualified, simple, ..
                } => self.usage(simple, qualified),
                Node::Var {
                    id,
                    name,
                    source,
                    attributed,
                } => {
                    if self.vars.iter().any(|(i, ..)| i == id) {
                        continue;
                    }
                    self.usage(name, "");
                    let Some(info) = self.resolve.map(|r| r.type_var(source.0, source.1, true))
                    else {
                        continue;
                    };
                    let Some(mut clause) = info.clause else {
                        continue;
                    };
                    if !attributed {
                        unattributed(&mut clause);
                    }
                    let parts = clause.map(|c| parse(&c, self.resolve));
                    let index = self.vars.len();
                    self.vars.push((*id, info.name, parts));
                    let parts = std::mem::take(&mut self.vars[index].2);
                    for p in &parts {
                        self.discover(p);
                    }
                    self.vars[index].2 = parts;
                }
                Node::Intersection { raw, parts } => {
                    if self.intersections.iter().any(|(r, _)| r == raw) {
                        continue;
                    }
                    self.intersections.push((raw.clone(), Vec::new()));
                    for p in parts {
                        self.discover(p);
                    }
                }
            }
        }
    }

    fn var_name(&self, id: (usize, u32), name: &str, out: &mut String) {
        out.push_str(name);
        let mut same = self.vars.iter().filter(|(_, n, _)| n == name);
        if self.vars.iter().filter(|(_, n, _)| n == name).count() > 1
            && let Some(pos) = same.position(|(i, ..)| *i == id)
        {
            out.push('#');
            out.push_str(&(pos + 1).to_string());
        }
    }

    fn render(&self, nodes: &[Node], out: &mut String) {
        for n in nodes {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::Class {
                    qualified,
                    simple,
                    shown: true,
                } => {
                    if !self.simple {
                        out.push_str(qualified);
                    } else {
                        let k = key(simple);
                        let clash = self
                            .usages
                            .iter()
                            .any(|(uk, uq)| uk == k && uq != qualified);
                        out.push_str(if clash { qualified } else { simple });
                    }
                }
                Node::Class { .. } | Node::Hidden(_) => {}
                Node::Seq(nodes) => self.render(nodes, out),
                Node::Var { id, name, .. } => self.var_name(*id, name, out),
                Node::Intersection { raw, .. } => {
                    let index = self
                        .intersections
                        .iter()
                        .position(|(r, _)| r == raw)
                        .unwrap_or(0);
                    out.push_str("INT#");
                    out.push_str(&(index + 1).to_string());
                }
            }
        }
    }

    fn header(names: &[String], one: &str, many: &str, out: &mut String) {
        out.push_str("\n  where ");
        out.push_str(&names.join(","));
        out.push_str(if names.len() == 1 { one } else { many });
    }

    fn var_clauses(&self, out: &mut String) {
        if self.vars.is_empty() {
            return;
        }
        let names: Vec<String> = self
            .vars
            .iter()
            .map(|(id, name, _)| {
                let mut s = String::new();
                self.var_name(*id, name, &mut s);
                s
            })
            .collect();
        Self::header(&names, " is a type-variable:", " are type-variables:", out);
        for ((_, _, [owner, _, bounds]), name) in self.vars.iter().zip(&names) {
            out.push_str("\n    ");
            out.push_str(name);
            if !bounds.is_empty() {
                out.push_str(" extends ");
                self.render(bounds, out);
            }
            out.push_str(" declared in ");
            self.render(owner, out);
        }
    }

    fn intersection_clauses(&self, body: &[Node], rest: &[Node], out: &mut String) {
        if self.intersections.is_empty() {
            return;
        }
        let names: Vec<String> = (1..=self.intersections.len())
            .map(|i| format!("INT#{i}"))
            .collect();
        Self::header(
            &names,
            " is an intersection type:",
            " are intersection types:",
            out,
        );
        for ((raw, _), name) in self.intersections.iter().zip(&names) {
            out.push_str("\n    ");
            out.push_str(name);
            out.push_str(" extends ");
            if let Some(parts) = self.find_intersection(raw, body, rest) {
                for (i, p) in parts.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    self.render(p, out);
                }
            }
        }
    }

    fn find_intersection<'n>(
        &'n self,
        raw: &str,
        body: &'n [Node],
        rest: &'n [Node],
    ) -> Option<&'n [Vec<Node>]> {
        fn search<'n>(raw: &str, nodes: &'n [Node]) -> Option<&'n [Vec<Node>]> {
            nodes.iter().find_map(|n| match n {
                Node::Intersection { raw: r, parts } if r == raw => Some(&parts[..]),
                Node::Intersection { parts, .. } | Node::Hidden(parts) => {
                    parts.iter().find_map(|p| search(raw, p))
                }
                Node::Seq(nodes) => search(raw, nodes),
                _ => None,
            })
        }
        search(raw, body).or_else(|| search(raw, rest)).or_else(|| {
            self.vars
                .iter()
                .flat_map(|(_, _, parts)| parts.iter())
                .find_map(|p| search(raw, p))
        })
    }
}

fn capture_refs(text: &str) -> impl Iterator<Item = (usize, usize, usize)> {
    text.match_indices("CAP#").filter_map(|(at, mark)| {
        let digits = &text[at + mark.len()..];
        let len = digits.bytes().take_while(u8::is_ascii_digit).count();
        Some((at, at + mark.len() + len, digits[..len].parse().ok()?))
    })
}

pub fn order_captures(message: &str, args: &[&str], tail: &str) -> Option<(String, String)> {
    const HEAD: &str = "\n  where CAP#";
    const LINE: &str = "\n    CAP#";
    let at = tail.find(HEAD)?;
    let start = at + tail[at..].find(LINE)?;
    let lines: Vec<&str> = tail[start + 1..].split('\n').collect();
    if lines.iter().any(|l| !l.starts_with(&LINE[1..])) {
        return None;
    }
    let mut order: Vec<usize> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let shown = args.iter().copied().chain([message, &tail[..at]]);
    for (_, _, n) in shown.flat_map(capture_refs) {
        open.push(n);
        while let Some(n) = open.pop() {
            if order.contains(&n) || n == 0 || n > lines.len() {
                continue;
            }
            order.push(n);
            let line = lines[n - 1];
            let from = line.find(" from capture of ").unwrap_or(line.len());
            let (bounds, wildcard) = line.split_at(from);
            let lower = bounds.find(" super: ").unwrap_or(bounds.len());
            let (upper, lower) = bounds.split_at(lower);
            for part in [upper, lower, wildcard] {
                let refs: Vec<usize> = capture_refs(part).map(|r| r.2).collect();
                open.extend(refs.into_iter().rev().filter(|&m| m != n));
            }
        }
    }
    if order.is_empty() || order.len() == lines.len() && order.is_sorted() {
        return None;
    }
    let renumber = |text: &str| {
        let mut out = String::with_capacity(text.len());
        let mut done = 0;
        for (start, end, n) in capture_refs(text) {
            if let Some(i) = order.iter().position(|&o| o == n) {
                out.push_str(&text[done..start]);
                out.push_str(&format!("CAP#{}", i + 1));
                done = end;
            }
        }
        out + &text[done..]
    };
    let names: Vec<String> = (1..=order.len()).map(|i| format!("CAP#{i}")).collect();
    let mut clause = match names.len() {
        1 => "\n  where CAP#1 is a fresh type-variable:".to_string(),
        _ => format!("\n  where {} are fresh type-variables:", names.join(",")),
    };
    for &n in &order {
        clause.push('\n');
        clause.push_str(&renumber(lines[n - 1]));
    }
    Some((renumber(message), renumber(&tail[..at]) + &clause))
}

fn captured_clause(text: &str) -> Option<usize> {
    let at = text.find("\n  where CAP#")?;
    let mut lines = text[at + 1..].lines();
    lines
        .all(|l| l.starts_with("  where CAP#") || l.starts_with("    CAP#"))
        .then_some(at)
}

pub fn render(
    message: &str,
    args: &[&str],
    tail: &str,
    resolve: Option<&dyn Resolve>,
) -> Option<String> {
    render_with(message, args, tail, resolve, true)
}

pub fn render_with(
    message: &str,
    args: &[&str],
    tail: &str,
    resolve: Option<&dyn Resolve>,
    simple: bool,
) -> Option<String> {
    if !message.contains(OPEN) && !tail.contains(OPEN) && !args.iter().any(|a| a.contains(OPEN)) {
        return None;
    }
    let body = parse(message, resolve);
    let rest = parse(tail, resolve);
    let mut clauses = Clauses {
        resolve,
        usages: Vec::new(),
        vars: Vec::new(),
        intersections: Vec::new(),
        simple,
    };
    for arg in args.iter().filter(|a| a.contains(OPEN)) {
        clauses.discover(&parse(arg, resolve));
    }
    clauses.discover(&body);
    clauses.discover(&rest);
    let mut out = String::with_capacity(message.len() + tail.len());
    clauses.render(&body, &mut out);
    let captured = captured_clause(&out).map(|at| out.split_off(at));
    clauses.var_clauses(&mut out);
    out.push_str(captured.as_deref().unwrap_or_default());
    clauses.render(&rest, &mut out);
    clauses.intersection_clauses(&body, &rest, &mut out);
    Some(out)
}

fn plain(nodes: &[Node], qualify: bool, out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Class {
                qualified,
                simple,
                shown: true,
            } => out.push_str(if qualify && !qualified.is_empty() {
                qualified
            } else {
                simple
            }),
            Node::Class { .. } | Node::Hidden(_) => {}
            Node::Seq(nodes) => plain(nodes, qualify, out),
            Node::Var { name, .. } => out.push_str(name),
            Node::Intersection { parts, .. } => {
                for (i, p) in parts.iter().enumerate() {
                    if i > 0 {
                        out.push('&');
                    }
                    plain(p, qualify, out);
                }
            }
        }
    }
}

pub fn strip<'t>(text: &'t str, resolve: &dyn Resolve) -> Cow<'t, str> {
    if !text.contains(OPEN) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    plain(&parse(text, Some(resolve)), false, &mut out);
    Cow::Owned(out)
}

pub fn qualified<'t>(text: &'t str, resolve: Option<&dyn Resolve>) -> Cow<'t, str> {
    if !text.contains(OPEN) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    plain(&parse(text, resolve), true, &mut out);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Table;

    const CLASSES: [(&str, &str); 6] = [
        ("java.util.List", "List"),
        ("java.lang.String", "String"),
        ("p.List", "List"),
        ("p.A.B", "A.B"),
        ("q.B", "B"),
        ("p.T", "T"),
    ];

    impl Resolve for Table {
        fn class(&self, id: usize, form: Form) -> (String, String) {
            let (q, s) = CLASSES[id];
            let s = if form == Form::Simple { key(s) } else { s };
            (q.to_string(), s.to_string())
        }

        fn type_var(&self, class: usize, index: u32, _: bool) -> TypeVar {
            let mut owner = String::new();
            if index == 9 {
                owner.push_str("method <");
                mark_type_var(&mut owner, class, index);
                owner.push_str(">m()");
            } else {
                owner.push_str("class ");
                mark_class(&mut owner, class, Form::Display);
            }
            let mut bounds = String::new();
            mark_class(&mut bounds, 1, Form::Display);
            TypeVar {
                name: "T".to_string(),
                clause: Some([owner, String::new(), bounds]),
                origin: None,
            }
        }
    }

    fn class(id: usize) -> String {
        let mut out = String::new();
        mark_class(&mut out, id, Form::Display);
        out
    }

    fn var(class: usize, index: u32) -> String {
        let mut out = String::new();
        mark_type_var(&mut out, class, index);
        out
    }

    fn simplify(text: &str) -> String {
        render(text, &[], "", Some(&Table)).unwrap_or_else(|| text.to_string())
    }

    #[test]
    fn distinct_simple_names_stay_short() {
        assert_eq!(
            simplify(&format!("{} to {}", class(0), class(1))),
            "List to String"
        );
    }

    #[test]
    fn clashing_simple_names_are_qualified() {
        let text = format!(
            "{}<{}> cannot be converted to {}",
            class(0),
            class(1),
            class(2)
        );
        assert_eq!(
            simplify(&text),
            "java.util.List<String> cannot be converted to p.List"
        );
    }

    #[test]
    fn inner_chains_clash_on_their_own_name() {
        assert_eq!(
            simplify(&format!("{} and {}", class(3), class(4))),
            "p.A.B and q.B"
        );
    }

    #[test]
    fn type_variables_qualify_clashing_classes() {
        let text = format!("{} and {}", var(3, 0), class(5));
        assert!(simplify(&text).starts_with("T and p.T\n  where T is a type-variable:"));
        assert_eq!(strip(&text, &Table), "T and T");
    }

    #[test]
    fn type_variables_get_where_clauses() {
        let text = format!("{} cannot be converted to {}", class(1), var(3, 0));
        assert_eq!(
            simplify(&text),
            "String cannot be converted to T\n  where T is a type-variable:\n    T extends String declared in class A.B"
        );
        assert_eq!(strip(&text, &Table), "String cannot be converted to T");
    }

    #[test]
    fn same_named_type_variables_are_numbered() {
        assert_eq!(
            simplify(&format!("{} and {}", var(3, 0), var(3, 9))),
            "T#1 and T#2\n  where T#1,T#2 are type-variables:\n    T#1 extends String declared in class A.B\n    T#2 extends String declared in method <T#2>m()"
        );
    }

    #[test]
    fn intersections_are_named_after_their_where_clause() {
        let mut text = String::from("cast to ");
        open_intersection(&mut text);
        mark_part(&mut text);
        text.push_str("Object");
        mark_part(&mut text);
        text.push_str(&class(1));
        close_group(&mut text);
        assert_eq!(
            simplify(&text),
            "cast to INT#1\n  where INT#1 is an intersection type:\n    INT#1 extends Object,String"
        );
        assert_eq!(strip(&text, &Table), "cast to Object&String");
    }

    #[test]
    fn qualified_text_has_no_clauses() {
        let text = format!("{} cannot be converted to {}", class(2), class(0));
        assert_eq!(
            qualified(&text, Some(&Table)),
            "p.List cannot be converted to java.util.List"
        );
    }

    #[test]
    fn user_text_cannot_forge_markers() {
        let forged = format!("x{OPEN}S1 y");
        assert_eq!(strip(&forged, &Table), forged);
        assert_eq!(sanitize(&format!("a{OPEN}S1{CLOSE}b{PART}")), "aS1b");
    }
}
