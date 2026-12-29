use merapi_diag::MessageKey;
use merapi_syntax::messages::{ILLEGAL_MODIFIERS_FOR_ELIDED_TYPE, TYPE_ANNOTATIONS_ILLEGAL_HERE};
use merapi_syntax::{Repair, RepairPlace, SyntaxKind};

use super::UNTYPED;
use super::modifiers::modifier;
use super::report::{Problem, ecj};
use super::scan::{Lexeme, Source};
use super::token::{self as t, Token};

const ENUM_CONSTANT_MODIFIER: MessageKey = ecj(
    "M1412",
    "Illegal modifier for the enum constant {0}; no modifier is allowed",
);
const ANNOTATION_SUPERCLASS: MessageKey = ecj(
    "M1413",
    "Annotation type declaration cannot have an explicit superclass",
);
const ANNOTATION_SUPERINTERFACES: MessageKey = ecj(
    "M1414",
    "Annotation type declaration cannot have explicit superinterfaces",
);
const ANNOTATION_CONSTRUCTOR: MessageKey = ecj(
    "M1415",
    "Annotation type declaration cannot have a constructor",
);
const COMPACT_OUTSIDE_RECORD: MessageKey = ecj(
    "M1416",
    "A compact constructor is allowed only in record classes",
);
const CANONICAL_THROWS: MessageKey = ecj(
    "M1417",
    "Throws clause not allowed for canonical constructor {0}",
);
const LATER_THIS: MessageKey = ecj(
    "M1418",
    "Only the first formal parameter may be declared explicitly as 'this'",
);
const LAMBDA_THIS: MessageKey = ecj(
    "M1419",
    "Lambda expressions cannot declare a this parameter",
);
const ARRAY_OF_UNION: MessageKey = ecj("M1420", "Illegal attempt to create arrays of union types");
const NOT_THROWABLE: MessageKey = ecj(
    "M1421",
    "No exception of type {0} can be thrown; an exception type must be a subclass of Throwable",
);
const VOID_ARRAY: MessageKey = ecj("M1422", "void[] is an invalid type");
const LATE_DIMENSION: MessageKey = ecj(
    "M1423",
    "Cannot specify an array dimension after an empty dimension",
);
const MIXED_LABELS: MessageKey = ecj("M1424", "Cannot mix pattern with other case labels");
const LATE_NULL: MessageKey = ecj(
    "M1425",
    "A null case label has to be either the only expression in a case label or the first expression followed only by a default",
);
const LATE_DEFAULT: MessageKey = ecj(
    "M1426",
    "A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' ",
);

#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub start: u32,
    pub end: u32,
    pub pattern: bool,
}

#[derive(Default)]
pub struct Checks {
    pub problems: Vec<Problem>,
    pub repairs: Vec<Repair>,
    types: Vec<Declared>,
}

struct Declared {
    name: String,
    annotation: bool,
    record: bool,
}

fn closing(tokens: &[Lexeme], open: Token, close: Token) -> usize {
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate() {
        if token.kind == open {
            depth += 1;
        } else if token.kind == close {
            depth -= 1;
        }
        if depth == 0 {
            return i + 1;
        }
    }
    tokens.len()
}

fn annotation(tokens: &[Lexeme]) -> (usize, usize) {
    let mut end = 1;
    while tokens.get(end).is_some_and(|t| t.kind == t::IDENTIFIER) {
        end += 1;
        let dotted = |t: &Lexeme| t.kind == t::DOT;
        let named = |t: &Lexeme| t.kind == t::IDENTIFIER;
        if !tokens.get(end).is_some_and(dotted) || !tokens.get(end + 1).is_some_and(named) {
            break;
        }
        end += 1;
    }
    let named = end;
    if tokens.get(end).is_some_and(|t| t.kind == t::LPAREN) {
        end += closing(&tokens[end..], t::LPAREN, t::RPAREN);
    }
    (named, end)
}

fn dimensions(tokens: &[Lexeme]) -> usize {
    let mut count = 0;
    while matches!(tokens.get(count * 2..count * 2 + 2), Some([a, b]) if a.kind == t::LBRACKET && b.kind == t::RBRACKET)
    {
        count += 1;
    }
    count
}

impl Checks {
    fn problem(&mut self, key: MessageKey, start: u32, end: u32, args: &[&str]) {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let mut known = self.problems.iter();
        if !known.any(|p| p.key == key && p.start == start && p.end == end) {
            self.problems.push(Problem {
                key,
                args,
                start,
                end,
            });
        }
    }

    fn replace(&mut self, start: u32, end: u32, kinds: Vec<SyntaxKind>) {
        if start < end {
            self.repairs.push(Repair {
                place: RepairPlace::Over(start, end),
                kinds,
            });
        }
    }

    fn insert(&mut self, after: u32, kinds: Vec<SyntaxKind>) {
        self.repairs.push(Repair {
            place: RepairPlace::After(after),
            kinds,
        });
    }

    fn type_annotations(&mut self, src: &Source, part: Part, leading: bool) {
        let tokens = src.lexemes(part.start, part.end);
        let mut i = 0;
        while i < tokens.len() {
            match tokens[i].kind {
                t::LESS => i += closing(&tokens[i..], t::LESS, t::GREATER),
                t::AT => {
                    let start = tokens[i].start;
                    let mut end = start;
                    while tokens.get(i).is_some_and(|t| t.kind == t::AT) {
                        let (named, whole) = annotation(&tokens[i..]);
                        end = tokens[i + named - 1].end;
                        i += whole;
                    }
                    self.problem(TYPE_ANNOTATIONS_ILLEGAL_HERE, start, end, &[]);
                    self.replace(start, tokens[i - 1].end, Vec::new());
                }
                _ => i += 1,
            }
            if leading {
                return;
            }
        }
    }

    fn header(&mut self, src: &Source, rule: i32, part: Part) {
        let tokens = src.lexemes(part.start, part.end);
        let at = tokens.iter().rposition(|t| {
            matches!(
                t.kind,
                t::CLASS | t::ENUM | t::INTERFACE | t::RESTRICTED_RECORD
            ) || t.kind == t::IDENTIFIER && src.slice(t.start, t.end) == "record"
        });
        let name = at.and_then(|at| tokens.get(at + 1));
        let name = name.map_or("", |n| src.slice(n.start, n.end));
        self.types.push(Declared {
            name: name.to_string(),
            annotation: rule == 888,
            record: src.tables.rule(rule).starts_with("Record"),
        });
    }

    fn constructor(&mut self, src: &Source, parts: &[Part]) {
        let tokens = src.lexemes(parts[0].start, parts[0].end);
        let [.., name, _] = tokens else {
            return;
        };
        let Some(ty) = self.types.last().filter(|ty| ty.annotation) else {
            return;
        };
        let close = parts[2].end;
        if src.slice(name.start, name.end) == ty.name {
            self.problem(ANNOTATION_CONSTRUCTOR, name.start, close, &[]);
            let rest = src.lexemes(close, src.end());
            let ends = |t: &Lexeme| matches!(t.kind, t::SEMICOLON | t::LBRACE);
            let last = rest.iter().position(ends).map(|i| match rest[i].kind {
                t::LBRACE => i + closing(&rest[i..], t::LBRACE, t::RBRACE) - 1,
                _ => i,
            });
            let end = last.map_or(close, |i| rest[i].end);
            self.replace(parts[0].start, end, Vec::new());
        } else {
            self.problem(UNTYPED, name.start, close, &[]);
            self.insert(src.last_end(name.start), vec![SyntaxKind::INT_KW]);
        }
    }

    fn annotation_header(&mut self, src: &Source, parts: &[Part]) {
        let named = src.lexemes(parts[0].start, parts[0].end);
        let after = named.iter().position(|t| t.kind == t::INTERFACE);
        if let Some(name) = after.and_then(|i| named.get(i + 1)) {
            for part in &parts[1..] {
                let clause = src.lexemes(part.start, part.end).first().map(|t| t.kind);
                let key = match clause {
                    Some(t::EXTENDS) => ANNOTATION_SUPERCLASS,
                    Some(_) => ANNOTATION_SUPERINTERFACES,
                    None => continue,
                };
                self.problem(key, name.start, name.end, &[]);
                self.replace(part.start, part.end, Vec::new());
            }
        }
    }

    fn compact(&mut self, src: &Source, parts: &[Part]) {
        let tokens = src.lexemes(parts[0].start, parts[0].end);
        let Some(name) = tokens.last() else {
            return;
        };
        if !self.types.last().is_some_and(|ty| ty.record) {
            self.problem(COMPACT_OUTSIDE_RECORD, name.start, name.end, &[]);
            self.insert(name.end, vec![SyntaxKind::L_PAREN, SyntaxKind::R_PAREN]);
        }
        if let Some(throws) = parts.get(1).filter(|p| p.start < p.end) {
            let shown = src.slice(name.start, name.end);
            self.problem(CANONICAL_THROWS, name.start, throws.end, &[shown]);
            self.replace(throws.start, throws.end, Vec::new());
        }
    }

    fn enum_constant(&mut self, src: &Source, parts: &[Part]) {
        let tokens = src.lexemes(parts[0].start, parts[0].end);
        let mut illegal = false;
        let mut i = 0;
        while i < tokens.len() {
            if tokens[i].kind == t::AT {
                i += annotation(&tokens[i..]).1;
                continue;
            }
            if modifier(tokens[i].kind) != 0 {
                illegal = true;
                self.replace(tokens[i].start, tokens[i].end, Vec::new());
            }
            i += 1;
        }
        if illegal {
            let name = parts[1];
            let shown = src.slice(name.start, name.end);
            self.problem(ENUM_CONSTANT_MODIFIER, name.start, name.end, &[shown]);
        }
    }

    fn elided(&mut self, src: &Source, parts: &[Part]) {
        let (modifiers, name) = (parts[0], parts[1]);
        if modifiers.start < modifiers.end {
            let shown = src.slice(name.start, name.end);
            let key = ILLEGAL_MODIFIERS_FOR_ELIDED_TYPE;
            self.problem(key, name.start, name.end, &[shown]);
            self.replace(modifiers.start, modifiers.end, Vec::new());
        }
    }

    fn parameter(&mut self, src: &Source, whole: Part, named: Part) {
        let tokens = src.lexemes(named.start, named.end);
        let Some(this) = tokens.last().filter(|t| t.kind == t::THIS) else {
            return;
        };
        let rest = src.lexemes(this.end, src.end());
        let mut depth = 0;
        let close = rest.iter().position(|t| {
            match t.kind {
                t::LPAREN => depth += 1,
                t::RPAREN => depth -= 1,
                _ => {}
            }
            depth < 0
        });
        let lambda = close
            .and_then(|i| rest.get(i + 1))
            .is_some_and(|t| t.kind == t::ARROW);
        let first = src.left(whole.start).is_some_and(|k| k == t::LPAREN);
        let key = match (lambda, first) {
            (true, _) => LAMBDA_THIS,
            (false, false) => LATER_THIS,
            (false, true) => return,
        };
        self.problem(key, this.start, this.end, &[]);
        self.replace(named.start, this.end, vec![SyntaxKind::IDENT]);
    }

    fn caught(&mut self, src: &Source, parts: &[Part]) {
        let (types, name) = (parts[1], parts[parts.len() - 1]);
        let extended = src.lexemes(name.start, name.end);
        let extended = extended.get(1..).unwrap_or_default();
        let more = dimensions(extended);
        let tokens = src.lexemes(types.start, types.end);
        let union = tokens.iter().any(|t| t.kind == t::OR);
        if let ([first, ..], [_, .., last]) = (extended, extended) {
            if union {
                self.problem(ARRAY_OF_UNION, types.start, last.end, &[]);
            }
            self.replace(first.start, last.end, Vec::new());
        }
        for alternative in tokens.split(|t| t.kind == t::OR) {
            let at = alternative.iter().position(|t| t.kind == t::LBRACKET);
            let own = at.map_or(0, |at| dimensions(&alternative[at..]));
            let count = own + if union { 0 } else { more };
            let at = at.unwrap_or(alternative.len());
            let (Some(first), Some(last)) = (alternative.first(), at.checked_sub(1)) else {
                continue;
            };
            if count == 0 {
                continue;
            }
            let end = match (union || more == 0, extended.last()) {
                (false, Some(last)) => last.end,
                _ => alternative[alternative.len() - 1].end,
            };
            let last = alternative[last];
            let shown = src.slice(last.start, last.end).to_string() + &"[]".repeat(count);
            if last.kind != t::VOID {
                self.problem(NOT_THROWABLE, first.start, end, &[&shown]);
            }
            self.replace(last.end, alternative[alternative.len() - 1].end, Vec::new());
        }
    }

    pub fn void(&mut self, src: &Source, start: u32, end: u32) {
        let rest = src.lexemes(end, src.end());
        if rest.first().is_none_or(|t| t.kind != t::LBRACKET) {
            return;
        }
        let mut last = dimensions(rest) * 2;
        let mut from = start;
        let assigned = |t: &Lexeme| matches!(t.kind, t::IDENTIFIER | t::EQUAL);
        let value = last + rest[last..].iter().take_while(|t| assigned(t)).count();
        if rest.get(value).is_some_and(|t| t.kind == t::LBRACE) {
            let end = value + closing(&rest[value..], t::LBRACE, t::RBRACE) - 1;
            self.replace(rest[value].end, rest[end].start, Vec::new());
        }
        if src.left(start) == Some(t::NEW) {
            from = src.before(start);
            last = 0;
            while rest.get(last).is_some_and(|t| t.kind == t::LBRACKET) {
                last += closing(&rest[last..], t::LBRACKET, t::RBRACKET);
            }
            if rest.get(last).is_some_and(|t| t.kind == t::LBRACE) {
                last += closing(&rest[last..], t::LBRACE, t::RBRACE);
            }
        }
        if last > 0 {
            self.problem(VOID_ARRAY, from, rest[last - 1].end, &[]);
            self.replace(start, end, vec![SyntaxKind::INT_KW]);
        }
    }

    fn dimension(&mut self, src: &Source, parts: &[Part]) {
        let before = src.lexemes(parts[0].start, parts[0].end);
        let after = src.lexemes(parts[1].start, parts[1].end);
        let open = after.iter().position(|t| t.kind == t::LBRACKET);
        let ([.., last, _], Some(open)) = (before, open) else {
            return;
        };
        if last.kind == t::LBRACKET && after.len() > open + 2 {
            let (first, last) = (after[open + 1], after[after.len() - 2]);
            self.problem(LATE_DIMENSION, first.start, last.end, &[]);
            self.replace(first.start, last.end, Vec::new());
        }
    }

    fn labels(&mut self, src: &Source, parts: &[Part]) {
        let (before, element) = (parts[0], parts[2]);
        if before.pattern == element.pattern {
            return;
        }
        let (start, end) = (element.start, element.end);
        self.problem(MIXED_LABELS, start, end, &[]);
        match src.lexemes(start, end).first().map(|t| t.kind) {
            Some(t::NULL) => self.problem(LATE_NULL, start, end, &[]),
            Some(t::DEFAULT) => self.problem(LATE_DEFAULT, start, end, &[]),
            _ => {}
        }
        self.replace(parts[1].start, end, Vec::new());
    }

    pub fn reduce(&mut self, src: &Source, rule: i32, parts: &[Part], below: &[Part]) {
        let Some(&first) = parts.first() else {
            if rule == 88 {
                let dot = |p: &&Part| src.slice(p.start, p.end) != ".";
                if let Some(&name) = below.iter().rev().take(2).find(dot) {
                    self.type_annotations(src, name, false);
                }
            }
            return;
        };
        let last = parts[parts.len() - 1];
        let whole = Part {
            end: last.end,
            ..first
        };
        match rule {
            138 | 140 => self.type_annotations(src, last, false),
            141 | 299 | 300 | 303 | 304 | 510 | 513..=515 | 518 | 557 | 584 | 592 | 596 => {
                self.type_annotations(src, first, false)
            }
            826 | 828 | 830 | 833 | 835 | 838 | 840 | 842 | 845 | 847 | 849 | 851 | 853 | 857
            | 859 | 862 | 865 | 868 | 871 | 874 | 878 | 879 => {
                self.type_annotations(src, first, false)
            }
            516 | 517 => {
                self.type_annotations(src, first, false);
                self.type_annotations(src, parts[1], false);
            }
            711 => self.type_annotations(src, last, false),
            895 => self.type_annotations(src, parts[parts.len() - 3], true),
            269 => self.constructor(src, parts),
            273 => self.compact(src, parts),
            277..=279 => self.parameter(src, whole, last),
            280 => self.caught(src, parts),
            453 => self.labels(src, parts),
            545 => self.elided(src, parts),
            573 => self.dimension(src, parts),
            733 => self.enum_constant(src, parts),
            888 => {
                self.annotation_header(src, parts);
                self.header(src, rule, whole);
            }
            _ => match src.tables.rule(rule) {
                "ClassHeader" | "EnumHeader" | "RecordHeaderPart" | "InterfaceHeader" => {
                    self.header(src, rule, whole);
                }
                "ClassDeclaration"
                | "EnumDeclaration"
                | "RecordDeclaration"
                | "InterfaceDeclaration"
                | "AnnotationTypeDeclaration" => {
                    self.types.pop();
                }
                _ => {}
            },
        }
    }
}
