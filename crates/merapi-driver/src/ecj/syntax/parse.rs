use std::sync::OnceLock;

use merapi_syntax::Repair;

use super::Problem;
use super::checks::{Checks, Part};
use super::diagnose::{DiagnoseParser, Edit};
use super::lex::{Interval, LexStream};
use super::modifiers::{bodiless, modifier};
use super::recover::{Member, Recovery, TypeRegion};
use super::scan::{Running, Scanner, Source, Stack};
use super::tables::{ACCEPT_ACTION, ERROR_ACTION, NUM_RULES, START_STATE, Tables};
use super::token::{self as t, Token};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Nothing,
    Jump,
    ForceNoDiet,
    RestoreDiet,
    MethodHeader,
    ConstructorHeader,
    Diet,
    MethodName,
    ClassHeader,
    InterfaceHeader,
    TypeDone,
}

fn actions(tables: &Tables) -> &'static [Action] {
    static ACTIONS: OnceLock<Vec<Action>> = OnceLock::new();
    ACTIONS.get_or_init(|| {
        let action = |rule: i32| match tables.rule(rule) {
            "NestedMethod" => Action::Jump,
            "Diet" | "StaticOnly" => Action::Diet,
            "ForceNoDiet" => Action::ForceNoDiet,
            "RestoreDiet" => Action::RestoreDiet,
            "MethodHeader" | "DefaultMethodHeader" => Action::MethodHeader,
            "MethodHeaderName" | "DefaultMethodHeaderName" => Action::MethodName,
            "ClassHeader" | "EnumHeader" | "RecordHeaderPart" => Action::ClassHeader,
            "InterfaceHeader" | "AnnotationTypeDeclarationHeader" => Action::InterfaceHeader,
            "ClassDeclaration"
            | "EnumDeclaration"
            | "RecordDeclaration"
            | "InterfaceDeclaration"
            | "AnnotationTypeDeclaration" => Action::TypeDone,
            "ConstructorHeader" | "CompactConstructorHeader" => Action::ConstructorHeader,
            _ => Action::Nothing,
        };
        (0..=NUM_RULES)
            .map(|r| if r == 0 { Action::Nothing } else { action(r) })
            .collect()
    })
}

struct Body {
    start: u32,
    end: u32,
    end_name: &'static str,
    ignored: bool,
}

enum Outcome {
    Accepted,
    Syntax,
    Lexical(Problem),
}

fn lexical(src: &Source, start: u32, end: u32) -> Option<Problem> {
    let fault = src.fault(start, end)?;
    Some(Problem {
        key: fault.key,
        args: Vec::new(),
        start: fault.range.start().into(),
        end: fault.range.end().into(),
    })
}

pub fn broken_at(src: &Source, start: u32, end: u32) -> Option<u32> {
    match pass(src, t::TWIDDLE, start, end, false) {
        Pass {
            outcome: Outcome::Accepted,
            ..
        } => None,
        Pass { at, .. } => Some(at),
    }
}

struct Pass {
    outcome: Outcome,
    bodies: Vec<Body>,
    at: u32,
    checks: Checks,
}

fn pass(src: &Source, first: Token, start: u32, limit: u32, diet: bool) -> Pass {
    let tables = src.tables;
    let actions = actions(tables);
    let mut scanner = Scanner::new(src, start, limit);
    let mut stack = Stack::new();
    let mut act = START_STATE;
    let mut token = first;
    let mut nested = 0i32;
    let mut bodies = Vec::new();
    let mut end_name = "end of initializer";
    let mut modifiers: Vec<u8> = Vec::new();
    let mut checks = Checks::default();
    let mut parts: Vec<Part> = Vec::new();
    let mut interfaces: Vec<bool> = Vec::new();
    let mut ignored = false;
    let outcome = 'terminals: loop {
        src.tick(1);
        stack.push(act);
        act = tables.t_action(act, token);
        stack.unstacked = act;
        if act == ERROR_ACTION || src.exhausted() {
            break Outcome::Syntax;
        }
        if act <= NUM_RULES {
            stack.top -= 1;
        } else if act == ACCEPT_ACTION {
            break Outcome::Accepted;
        } else {
            let (at, end) = (scanner.start, scanner.end);
            if token == t::VOID {
                checks.void(src, at, end);
            }
            let read = scanner.next(&Running(tables, &stack));
            parts.push(Part {
                start: at,
                end,
                pattern: false,
            });
            if let Some((start, end)) = scanner.jumped.take() {
                bodies.push(Body {
                    start,
                    end,
                    end_name,
                    ignored,
                });
            }
            modifiers.push(modifier(token));
            let Ok(next) = read else {
                break match lexical(src, scanner.start, scanner.end) {
                    Some(problem) => Outcome::Lexical(problem),
                    None => Outcome::Syntax,
                };
            };
            token = next;
            if act < ACCEPT_ACTION {
                continue;
            }
            act -= ERROR_ACTION;
            stack.unstacked = act;
        }
        loop {
            stack.top -= tables.pops(act);
            let rule = act;
            act = tables.nt_action(stack.at(stack.top), tables.lhs(act));
            stack.unstacked = act;
            let kept = modifiers.len() - (tables.pops(rule) + 1) as usize;
            let (below, own) = parts.split_at(kept);
            checks.reduce(src, rule, own, below);
            let part = match &parts[kept..] {
                [] => Part {
                    start: scanner.start,
                    end: scanner.start,
                    pattern: false,
                },
                [only] => Part {
                    pattern: only.pattern || matches!(rule, 456 | 457),
                    ..*only
                },
                [first, .., last] => Part {
                    start: first.start,
                    end: last.end,
                    pattern: rule == 457 || rule == 453 && last.pattern,
                },
            };
            parts.truncate(kept);
            parts.push(part);
            let own = match tables.rule(rule) {
                name if name.starts_with("Modifiers") => {
                    modifiers[kept..].iter().fold(0, |all, m| all | m)
                }
                _ => 0,
            };
            let first = modifiers.get(kept).copied().unwrap_or(0);
            modifiers.truncate(kept);
            modifiers.push(own);
            match actions[rule as usize] {
                Action::Nothing => {}
                Action::Jump => scanner.diet = diet && nested == 0,
                Action::Diet => {
                    scanner.diet = diet && nested == 0;
                    end_name = "end of initializer";
                    ignored = false;
                }
                Action::ForceNoDiet => nested += 1,
                Action::RestoreDiet => nested -= 1,
                Action::MethodHeader => end_name = "end of method",
                Action::ConstructorHeader => {
                    end_name = "end of constructor";
                    ignored = false;
                }
                Action::MethodName => {
                    ignored = bodiless(first, interfaces.last() == Some(&true));
                }
                Action::ClassHeader => interfaces.push(false),
                Action::InterfaceHeader => interfaces.push(true),
                Action::TypeDone => {
                    interfaces.pop();
                }
            }
            if act == ACCEPT_ACTION {
                break 'terminals Outcome::Accepted;
            }
            if act > NUM_RULES {
                break;
            }
        }
    };
    Pass {
        outcome,
        bodies,
        at: scanner.start,
        checks,
    }
}

pub struct Header {
    pub start: u32,
    pub name_end: u32,
    pub parameters: Vec<(u32, u32)>,
    pub closed: u32,
    pub unclosed: Option<u32>,
    pub end: u32,
    pub body: bool,
}

pub struct Stopped {
    pub start: u32,
    pub end: u32,
    pub at: u32,
}

pub struct Found {
    pub headers: Vec<Header>,
    pub regions: Vec<TypeRegion>,
    pub removed: Vec<(u32, u32)>,
    pub unclosed: Vec<u32>,
    bare: Vec<(u32, u32)>,
    pub failed: Vec<(u32, u32)>,
    pub dropped: Vec<(u32, u32)>,
    pub stopped: Vec<Stopped>,
    pub problems: Vec<Problem>,
    pub checked: Vec<Problem>,
    pub adapted: Vec<Repair>,
    pub edits: Vec<Edit>,
    pub ignored: Vec<(u32, u32)>,
    pub untyped: Option<Vec<(u32, u32)>>,
    pub types: Option<Vec<(u32, u32)>>,
    pub bodies: Vec<(u32, u32)>,
}

struct Region {
    start: u32,
    end: u32,
}

impl Found {
    fn diagnose(
        &mut self,
        src: &Source,
        first: Token,
        region: Region,
        skip: Vec<Interval>,
        max: usize,
        end_name: &'static str,
    ) {
        let scanner = Scanner::new(src, region.start, region.end);
        let lex = LexStream::new(scanner, first, region.start, region.end, skip);
        let (problems, edits) = DiagnoseParser::new(src, lex, max, end_name).run();
        self.problems.extend(problems);
        if first == t::TWIDDLE {
            for edit in edits {
                if !self.edits.contains(&edit) {
                    self.edits.push(edit);
                }
            }
        }
    }

    fn check(&mut self, read: &mut Pass) {
        self.checked.append(&mut read.checks.problems);
        self.adapted.append(&mut read.checks.repairs);
    }

    fn body(&mut self, src: &Source, body: &Body, max: usize) {
        let mut read = pass(src, t::TWIDDLE, body.start, body.end, false);
        self.check(&mut read);
        if !matches!(read.outcome, Outcome::Accepted) {
            self.stopped.push(Stopped {
                start: body.start,
                end: body.end,
                at: read.at,
            });
        }
        match read.outcome {
            Outcome::Accepted => {}
            Outcome::Lexical(problem) => {
                self.dropped.push((body.start, body.end));
                self.problems.push(problem);
            }
            Outcome::Syntax => {
                self.failed.push((body.start, body.end));
                let region = Region {
                    start: body.start,
                    end: body.end,
                };
                self.diagnose(src, t::TWIDDLE, region, Vec::new(), max, body.end_name);
            }
        }
    }
}

pub fn unit(src: &Source, max: usize) -> Option<Found> {
    let mut found = Found {
        headers: Vec::new(),
        regions: Vec::new(),
        removed: Vec::new(),
        unclosed: Vec::new(),
        bare: Vec::new(),
        failed: Vec::new(),
        dropped: Vec::new(),
        stopped: Vec::new(),
        problems: Vec::new(),
        checked: Vec::new(),
        adapted: Vec::new(),
        edits: Vec::new(),
        ignored: Vec::new(),
        untyped: None,
        types: None,
        bodies: Vec::new(),
    };
    let mut whole = pass(src, t::PLUS_PLUS, 0, src.end(), true);
    found.check(&mut whole);
    let bodies = match whole.outcome {
        Outcome::Accepted => whole.bodies,
        Outcome::Lexical(problem) => {
            found.problems.push(problem);
            recovered(src, max, false, &mut found)
        }
        Outcome::Syntax => recovered(src, max, true, &mut found),
    };
    found.bodies = bodies.iter().map(|b| (b.start, b.end)).collect();
    for body in &bodies {
        match body.ignored {
            true => found.ignored.push((body.start, body.end)),
            false => found.body(src, body, max),
        }
    }
    for whole in std::mem::take(&mut found.bare) {
        let mut failed = found.failed.iter();
        if failed.any(|f| whole.0 <= f.0 && f.0 < whole.1) {
            found.removed.push(whole);
        } else {
            found.unclosed.extend(src.left_open(whole.1));
        }
    }
    (!src.exhausted()).then_some(found)
}

fn recovered(src: &Source, max: usize, syntax: bool, found: &mut Found) -> Vec<Body> {
    let mut recovery = Recovery::new(src);
    if !src.options.module {
        recovery.run();
    }
    let interval = |start: i32, end: i32| Interval {
        start: start.max(0) as u32,
        end: (end + 1).max(start).max(0) as u32,
    };
    let mut untyped = Vec::new();
    let mut skip = Vec::new();
    let mut broken = Vec::new();
    let mut bodies = Vec::new();
    let mut add = |start: i32, end: i32, end_name: &'static str| {
        let body = interval(start, end);
        bodies.push(Body {
            start: body.start,
            end: body.end,
            end_name,
            ignored: false,
        });
        body
    };
    if syntax {
        let fault = recovery.fault;
        found
            .problems
            .extend(fault.and_then(|(start, end)| lexical(src, start, end)));
        found.regions = recovery.regions();
    }
    for member in recovery.members() {
        match member {
            Member::Method(id) => {
                let m = &recovery.methods[id];
                if m.untyped {
                    let header = interval(m.start, m.end);
                    untyped.push((header.start, header.end));
                    let method = interval(m.declared_start, m.declared_end);
                    found.removed.push((method.start, method.end));
                }
                if m.semicolon {
                    continue;
                }
                let bodyless = m.end + 1 == m.body_start;
                let unclosed = m.body_end == m.declared_end;
                let bare = bodyless || unclosed;
                let after = |end: i32| (end + 1).max(0) as u32;
                let parameters = m.parameters.iter();
                found.headers.push(Header {
                    start: m.declared_start.max(0) as u32,
                    name_end: after(m.name_end),
                    parameters: parameters.map(|p| (p.0 as u32, after(p.1))).collect(),
                    closed: after(m.end),
                    unclosed: (!bodyless && unclosed).then(|| after(m.declared_end)),
                    end: match bodyless {
                        true => after(m.declared_end),
                        false => m.body_start.max(1) as u32 - 1,
                    },
                    body: !bodyless,
                });
                if bare {
                    let whole = interval(m.declared_start, m.declared_end);
                    skip.push(whole);
                    broken.push((if m.annotation { t::QUESTION } else { t::DIVIDE }, whole));
                    if m.constructor {
                        add(m.body_start, m.body_end, "end of constructor");
                    } else {
                        let body = interval(m.body_start, m.body_end);
                        let read = pass(src, t::TWIDDLE, body.start, body.end, false);
                        if let Outcome::Lexical(problem) = read.outcome {
                            found.problems.push(problem);
                        }
                    }
                    continue;
                }
                let end_name = match m.constructor {
                    true => "end of constructor",
                    false => "end of method",
                };
                match m.bodiless() {
                    true => skip.push(interval(m.body_start, m.body_end)),
                    false => skip.push(add(m.body_start, m.body_end, end_name)),
                }
            }
            Member::Initializer(id) => {
                let f = &recovery.fields[id];
                if f.declared_end == f.body_end && f.declared_start != f.declared_end {
                    let whole = interval(f.declared_start, f.declared_end);
                    skip.push(whole);
                    broken.push((t::RIGHT_SHIFT, whole));
                    found.bare.push((whole.start, whole.end));
                    add(f.body_start, f.body_end, "end of initializer");
                    continue;
                }
                skip.push(add(f.body_start, f.body_end, "end of initializer"));
            }
        }
    }
    found.untyped = (!src.options.module).then_some(untyped);
    if !src.options.module {
        let types = recovery.types.iter();
        let types = types.map(|ty| interval(ty.declared_start, ty.declared_end));
        found.types = Some(types.map(|i| (i.start, i.end)).collect());
    }
    if syntax {
        skip.sort_by_key(|i| i.start);
        let region = Region {
            start: 0,
            end: src.end(),
        };
        found.diagnose(src, t::PLUS_PLUS, region, skip, max, "end of file");
        for (first, whole) in broken {
            let region = Region {
                start: whole.start,
                end: whole.end,
            };
            found.diagnose(src, first, region, Vec::new(), max, "end of file");
        }
    }
    bodies
}
