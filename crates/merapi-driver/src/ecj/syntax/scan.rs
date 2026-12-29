use std::cell::{Cell, OnceCell, RefCell};
use std::sync::OnceLock;

use merapi_syntax::{LexError, Lexed, Repair, SyntaxKind as K, lexical};
use rustc_hash::FxHashMap;

use super::tables::{ACCEPT_ACTION, ERROR_ACTION, NUM_RULES, START_STATE, Tables, tables};
use super::token::{self as t, Token};

const WORK_LIMIT: u64 = 60_000_000;
const NESTED_LIMIT: u32 = 100;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub source: u32,
    pub preview: bool,
    pub module: bool,
}

#[derive(Clone, Copy)]
struct Raw {
    comments: u32,
    kind: Token,
    word: Token,
    start: u32,
    end: u32,
    bad: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Lexeme {
    pub kind: Token,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Comment {
    pub start: u32,
    pub end: u32,
    pub line: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Goal {
    LambdaParameters,
    IntersectionCast,
    VarargAnnotation,
    ReferenceExpression,
    Sealed,
    Permits,
    Pattern,
}

pub struct Source<'a> {
    pub text: &'a str,
    faults: Vec<LexError>,
    raws: Vec<Raw>,
    lexemes: OnceCell<Vec<Lexeme>>,
    comments: Vec<Comment>,
    newlines: Vec<u32>,
    pub options: Options,
    pub tables: &'static Tables,
    known: RefCell<FxHashMap<(Goal, usize, u32), bool>>,
    work: Cell<u64>,
    nested: Cell<u32>,
}

fn terminal(kind: K) -> Token {
    match kind {
        K::INT_LITERAL => t::INTEGER_LITERAL,
        K::LONG_LITERAL => t::LONG_LITERAL,
        K::FLOAT_LITERAL => t::FLOATING_POINT_LITERAL,
        K::DOUBLE_LITERAL => t::DOUBLE_LITERAL,
        K::CHAR_LITERAL => t::CHARACTER_LITERAL,
        K::STRING_LITERAL => t::STRING_LITERAL,
        K::TEXT_BLOCK => t::TEXT_BLOCK,
        K::ABSTRACT_KW => t::ABSTRACT,
        K::ASSERT_KW => t::ASSERT,
        K::BOOLEAN_KW => t::BOOLEAN,
        K::BREAK_KW => t::BREAK,
        K::BYTE_KW => t::BYTE,
        K::CASE_KW => t::CASE,
        K::CATCH_KW => t::CATCH,
        K::CHAR_KW => t::CHAR,
        K::CLASS_KW => t::CLASS,
        K::CONST_KW => t::CONST,
        K::CONTINUE_KW => t::CONTINUE,
        K::DEFAULT_KW => t::DEFAULT,
        K::DO_KW => t::DO,
        K::DOUBLE_KW => t::DOUBLE,
        K::ELSE_KW => t::ELSE,
        K::ENUM_KW => t::ENUM,
        K::EXTENDS_KW => t::EXTENDS,
        K::FINAL_KW => t::FINAL,
        K::FINALLY_KW => t::FINALLY,
        K::FLOAT_KW => t::FLOAT,
        K::FOR_KW => t::FOR,
        K::GOTO_KW => t::GOTO,
        K::IF_KW => t::IF,
        K::IMPLEMENTS_KW => t::IMPLEMENTS,
        K::IMPORT_KW => t::IMPORT,
        K::INSTANCEOF_KW => t::INSTANCEOF,
        K::INT_KW => t::INT,
        K::INTERFACE_KW => t::INTERFACE,
        K::LONG_KW => t::LONG,
        K::NATIVE_KW => t::NATIVE,
        K::NEW_KW => t::NEW,
        K::PACKAGE_KW => t::PACKAGE,
        K::PRIVATE_KW => t::PRIVATE,
        K::PROTECTED_KW => t::PROTECTED,
        K::PUBLIC_KW => t::PUBLIC,
        K::RETURN_KW => t::RETURN,
        K::SHORT_KW => t::SHORT,
        K::STATIC_KW => t::STATIC,
        K::STRICTFP_KW => t::STRICTFP,
        K::SUPER_KW => t::SUPER,
        K::SWITCH_KW => t::SWITCH,
        K::SYNCHRONIZED_KW => t::SYNCHRONIZED,
        K::THIS_KW => t::THIS,
        K::THROW_KW => t::THROW,
        K::THROWS_KW => t::THROWS,
        K::TRANSIENT_KW => t::TRANSIENT,
        K::TRY_KW => t::TRY,
        K::VOID_KW => t::VOID,
        K::VOLATILE_KW => t::VOLATILE,
        K::WHILE_KW => t::WHILE,
        K::TRUE_KW => t::TRUE,
        K::FALSE_KW => t::FALSE,
        K::NULL_KW => t::NULL,
        K::UNDERSCORE => t::UNDERSCORE,
        K::L_PAREN => t::LPAREN,
        K::R_PAREN => t::RPAREN,
        K::L_BRACE => t::LBRACE,
        K::R_BRACE => t::RBRACE,
        K::L_BRACK => t::LBRACKET,
        K::R_BRACK => t::RBRACKET,
        K::SEMICOLON => t::SEMICOLON,
        K::COMMA => t::COMMA,
        K::DOT => t::DOT,
        K::ELLIPSIS => t::ELLIPSIS,
        K::AT => t::AT,
        K::COLON2 => t::COLON_COLON,
        K::EQ => t::EQUAL,
        K::GT => t::GREATER,
        K::LT => t::LESS,
        K::BANG => t::NOT,
        K::TILDE => t::TWIDDLE,
        K::QUESTION => t::QUESTION,
        K::COLON => t::COLON,
        K::ARROW => t::ARROW,
        K::EQ2 => t::EQUAL_EQUAL,
        K::LTEQ => t::LESS_EQUAL,
        K::GTEQ => t::GREATER_EQUAL,
        K::NEQ => t::NOT_EQUAL,
        K::AMP2 => t::AND_AND,
        K::PIPE2 => t::OR_OR,
        K::PLUS2 => t::PLUS_PLUS,
        K::MINUS2 => t::MINUS_MINUS,
        K::PLUS => t::PLUS,
        K::MINUS => t::MINUS,
        K::STAR => t::MULTIPLY,
        K::SLASH => t::DIVIDE,
        K::AMP => t::AND,
        K::PIPE => t::OR,
        K::CARET => t::XOR,
        K::PERCENT => t::REMAINDER,
        K::SHL => t::LEFT_SHIFT,
        K::SHR => t::RIGHT_SHIFT,
        K::USHR => t::UNSIGNED_RIGHT_SHIFT,
        K::PLUSEQ => t::PLUS_EQUAL,
        K::MINUSEQ => t::MINUS_EQUAL,
        K::STAREQ => t::MULTIPLY_EQUAL,
        K::SLASHEQ => t::DIVIDE_EQUAL,
        K::AMPEQ => t::AND_EQUAL,
        K::PIPEEQ => t::OR_EQUAL,
        K::CARETEQ => t::XOR_EQUAL,
        K::PERCENTEQ => t::REMAINDER_EQUAL,
        K::SHLEQ => t::LEFT_SHIFT_EQUAL,
        K::SHREQ => t::RIGHT_SHIFT_EQUAL,
        K::USHREQ => t::UNSIGNED_RIGHT_SHIFT_EQUAL,
        K::ERROR_TOKEN => t::ERROR,
        _ => t::IDENTIFIER,
    }
}

pub fn kinds(token: Token) -> &'static [K] {
    static KINDS: OnceLock<Vec<Vec<K>>> = OnceLock::new();
    let kinds = KINDS.get_or_init(|| {
        let mut kinds = vec![Vec::new(); t::ERROR as usize + 1];
        for kind in K::tokens().filter(|&k| terminal(k) != t::IDENTIFIER) {
            kinds[terminal(kind) as usize] = vec![kind];
        }
        kinds[t::IDENTIFIER as usize] = vec![K::IDENT];
        kinds[t::RIGHT_SHIFT as usize] = vec![K::GT; 2];
        kinds[t::UNSIGNED_RIGHT_SHIFT as usize] = vec![K::GT; 3];
        kinds[t::AT308 as usize] = vec![K::AT];
        kinds[t::CASE_ARROW as usize] = vec![K::ARROW];
        kinds
    });
    &kinds[token as usize]
}

fn joined(last: Token, next: K) -> Option<(Token, bool)> {
    let merged = match (last, next) {
        (t::GREATER, K::GT) => t::RIGHT_SHIFT,
        (t::RIGHT_SHIFT, K::GT) => t::UNSIGNED_RIGHT_SHIFT,
        (t::GREATER, K::EQ | K::EQ2) => t::GREATER_EQUAL,
        (t::RIGHT_SHIFT, K::EQ | K::EQ2) => t::RIGHT_SHIFT_EQUAL,
        (t::UNSIGNED_RIGHT_SHIFT, K::EQ | K::EQ2) => t::UNSIGNED_RIGHT_SHIFT_EQUAL,
        _ => return None,
    };
    Some((merged, next != K::EQ2))
}

fn word(text: &str) -> Token {
    match text {
        "yield" => t::RESTRICTED_YIELD,
        "record" => t::RESTRICTED_RECORD,
        "when" => t::RESTRICTED_WHEN,
        "sealed" => t::RESTRICTED_SEALED,
        "permits" => t::RESTRICTED_PERMITS,
        "open" => t::OPEN,
        "module" => t::MODULE,
        "requires" => t::REQUIRES,
        "transitive" => t::TRANSITIVE,
        "exports" => t::EXPORTS,
        "to" => t::TO,
        "opens" => t::OPENS,
        "uses" => t::USES,
        "provides" => t::PROVIDES,
        "with" => t::WITH,
        _ => t::NONE,
    }
}

fn module_word(word: Token) -> bool {
    matches!(
        word,
        t::OPEN
            | t::MODULE
            | t::REQUIRES
            | t::TRANSITIVE
            | t::EXPORTS
            | t::TO
            | t::OPENS
            | t::USES
            | t::PROVIDES
            | t::WITH
    )
}

fn restricted_word(word: Token) -> Token {
    match module_word(word) || word == t::NON_SEALED {
        true => t::NONE,
        false => word,
    }
}

impl Raw {
    fn within(&self, limit: u32) -> bool {
        self.start < limit || self.start == limit && self.end == limit
    }
}

impl<'a> Source<'a> {
    pub fn new(text: &'a str, options: Options) -> Source<'a> {
        Source::read(text, &Lexed::ecj(text, &[]), options)
    }

    pub fn repaired(&self, repairs: &[Repair]) -> Source<'a> {
        Source::read(self.text, &Lexed::ecj(self.text, repairs), self.options)
    }

    pub fn holds_more(&self, start: u32, end: u32) -> bool {
        let raws = &self.raws[self.index(start)..self.index(end)];
        let generic = raws.first().is_some_and(|r| r.kind == t::LESS);
        raws.iter().any(|r| r.kind != t::SEMICOLON)
            && !(generic && self.end_of(t::AT, end).is_some())
    }

    pub fn emptily_closed(&self, start: u32) -> bool {
        self.left_open(start).is_some() && self.end_of(t::RBRACE, start).is_some()
    }

    pub fn past_arguments(&self, from: u32) -> u32 {
        if self.end_of(t::LESS, from).is_none() {
            return from;
        }
        let mut depth = 0;
        for raw in &self.raws[self.index(from)..] {
            match raw.kind {
                t::LESS => depth += 1,
                t::GREATER => depth -= 1,
                t::RIGHT_SHIFT => depth -= 2,
                t::UNSIGNED_RIGHT_SHIFT => depth -= 3,
                t::SEMICOLON | t::LBRACE | t::RBRACE => return from,
                _ => {}
            }
            if depth == 0 {
                return raw.end;
            }
        }
        from
    }

    pub fn opened_between(&self, start: u32, end: u32) -> Option<u32> {
        let raws = &self.raws[self.index(start)..self.index(end)];
        raws.iter().find(|r| r.kind == t::LBRACE).map(|r| r.end)
    }

    pub fn last_end(&self, end: u32) -> u32 {
        self.raws[..self.index(end)].last().map_or(end, |r| r.end)
    }

    pub fn left_open(&self, end: u32) -> Option<u32> {
        let last = self.raws[..self.index(end)].last();
        last.filter(|r| r.kind == t::LBRACE).map(|r| r.end)
    }

    pub fn ended(&self, end: u32) -> bool {
        let next = self.index(end);
        let ends = |r: &Raw| matches!(r.kind, t::SEMICOLON | t::COMMA);
        self.raws[..next].last().is_some_and(ends) || self.raws.get(next).is_some_and(ends)
    }

    pub fn unfinished_value(&self, start: u32, end: u32) -> Option<u32> {
        let mut depth = 0;
        let mut value = None;
        for raw in &self.raws[self.index(start)..self.index(end)] {
            match raw.kind {
                t::LPAREN => depth += 1,
                t::RPAREN => depth -= 1,
                t::EQUAL if depth == 0 && value.is_none() => value = Some(raw.start),
                _ => {}
            }
        }
        value.filter(|_| depth > 0)
    }

    pub fn end_of(&self, kind: Token, from: u32) -> Option<u32> {
        let next = self.raws.get(self.index(from));
        next.filter(|r| r.kind == kind).map(|r| r.end)
    }

    pub fn empty(&self, start: u32, end: u32) -> bool {
        let next = self.raws.get(self.index(start));
        next.is_none_or(|r| r.start >= end)
    }

    pub fn lone_name(&self, end: u32) -> bool {
        let mut before = self.raws[..self.index(end)].iter().rev();
        while before.next().is_some_and(|r| r.kind == t::IDENTIFIER) {
            match before.next().map(|r| r.kind) {
                Some(t::DOT) => {}
                Some(t::SEMICOLON | t::LBRACE | t::RBRACE | t::RPAREN | t::ELSE | t::DO) => {
                    return true;
                }
                None => return true,
                _ => return false,
            }
        }
        false
    }

    fn read(text: &'a str, lexed: &Lexed<'a>, options: Options) -> Source<'a> {
        let mut errors = lexed
            .errors()
            .iter()
            .filter(|e| lexical(e.key))
            .cloned()
            .collect::<Vec<_>>();
        errors.sort_by_key(|e| e.range.start());
        let starts = errors.iter().map(|e| u32::from(e.range.start()));
        let mut starts = starts.peekable();
        let mut raws: Vec<Raw> = Vec::with_capacity(lexed.len());
        let mut comments: Vec<Comment> = Vec::new();
        for i in 0..lexed.len() {
            let kind = lexed.kind(i);
            let range = lexed.text_range(i);
            let (start, end) = (range.start as u32, range.end as u32);
            let mut bad = false;
            while let Some(at) = starts.next_if(|&at| at < end) {
                bad |= at >= start;
            }
            if kind.is_comment() {
                comments.push(Comment {
                    start,
                    end,
                    line: matches!(kind, K::LINE_COMMENT | K::DOC_LINE_COMMENT),
                });
            }
            if kind == K::EOF || kind.is_trivia() && !bad {
                continue;
            }
            let mut found = terminal(kind);
            let unnamed = options.source >= 22 || options.source == 21 && options.preview;
            if found == t::UNDERSCORE && !unnamed {
                found = t::IDENTIFIER;
            }
            let own = match found {
                t::IDENTIFIER => word(lexed.text(i)),
                _ => t::NONE,
            };
            if kind == K::ERROR_TOKEN && lexed.text(i) == ".." {
                for at in [start, start + 1] {
                    raws.push(Raw {
                        comments: comments.len() as u32,
                        kind: t::DOT,
                        word: t::NONE,
                        start: at,
                        end: at + 1,
                        bad: false,
                    });
                }
                continue;
            }
            if let Some(last) = raws.last_mut().filter(|r| r.end == start)
                && let Some((merged, taken)) = joined(last.kind, kind)
            {
                last.kind = merged;
                last.end += 1;
                if taken {
                    continue;
                }
                raws.push(Raw {
                    comments: comments.len() as u32,
                    kind: t::EQUAL,
                    word: t::NONE,
                    start: start + 1,
                    end,
                    bad: false,
                });
                continue;
            }
            raws.push(Raw {
                comments: comments.len() as u32,
                kind: found,
                word: own,
                start,
                end,
                bad,
            });
        }
        for i in 0..raws.len().saturating_sub(2) {
            let (first, last) = (raws[i], raws[i + 2]);
            let whole = &text[first.start as usize..last.end as usize];
            if first.kind == t::IDENTIFIER && whole == "non-sealed" {
                raws[i].word = t::NON_SEALED;
            }
        }
        let newlines = text.bytes().enumerate();
        let newlines = newlines.filter(|(i, b)| {
            *b == b'\n' || *b == b'\r' && text.as_bytes().get(i + 1) != Some(&b'\n')
        });
        drop(starts);
        Source {
            text,
            faults: errors,
            raws,
            lexemes: OnceCell::new(),
            comments,
            newlines: newlines.map(|(i, _)| i as u32).collect(),
            options,
            tables: tables(),
            known: RefCell::default(),
            work: Cell::new(0),
            nested: Cell::new(0),
        }
    }

    pub fn lexemes(&self, start: u32, end: u32) -> &[Lexeme] {
        let all = self.lexemes.get_or_init(|| {
            let raws = self.raws.iter();
            raws.map(|r| Lexeme {
                kind: r.kind,
                start: r.start,
                end: r.end,
            })
            .collect()
        });
        let from = self.index(start);
        &all[from..self.index(end).max(from)]
    }

    pub fn slice(&self, start: u32, end: u32) -> &'a str {
        &self.text[start as usize..end as usize]
    }

    pub fn left(&self, at: u32) -> Option<Token> {
        self.raws[..self.index(at)].last().map(|r| r.kind)
    }

    pub fn before(&self, at: u32) -> u32 {
        self.raws[..self.index(at)].last().map_or(at, |r| r.start)
    }

    pub fn fault(&self, start: u32, end: u32) -> Option<&LexError> {
        let next = self
            .faults
            .partition_point(|e| u32::from(e.range.start()) < start);
        self.faults
            .get(next)
            .filter(|e| u32::from(e.range.start()) < end)
    }

    pub fn tick(&self, steps: u64) {
        self.work.set(self.work.get() + steps);
    }

    pub fn exhausted(&self) -> bool {
        self.work.get() > WORK_LIMIT
    }

    pub fn end(&self) -> u32 {
        self.text.len() as u32
    }

    pub fn line(&self, pos: u32) -> usize {
        self.newlines.partition_point(|&n| n < pos)
    }

    pub fn newline(&self, line: usize) -> Option<u32> {
        self.newlines.get(line).copied()
    }

    fn index(&self, pos: u32) -> usize {
        self.raws.partition_point(|r| r.start < pos)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    Unset,
    Inactive,
    Keyword,
    Identifier,
    AfterRequires,
    AfterImport,
}

pub struct Stack {
    pub states: Vec<i32>,
    pub top: i32,
    pub unstacked: i32,
}

impl Stack {
    pub fn new() -> Stack {
        Stack {
            states: Vec::new(),
            top: -1,
            unstacked: ERROR_ACTION,
        }
    }

    pub fn push(&mut self, state: i32) {
        self.top += 1;
        let top = self.top as usize;
        match top < self.states.len() {
            true => self.states[top] = state,
            false => self.states.push(state),
        }
    }

    pub fn at(&self, index: i32) -> i32 {
        self.states[index as usize]
    }
}

pub trait Active {
    fn conflict(&self, token: Token) -> bool;
    fn will_shift(&self, token: Token) -> bool;
}

pub struct Running<'t, 's>(pub &'t Tables, pub &'s Stack);

impl Running<'_, '_> {
    fn shifts(&self, token: Token) -> bool {
        let Running(tables, stack) = self;
        let mut last = stack.unstacked;
        if last == ERROR_ACTION {
            return false;
        }
        let mut top = stack.top;
        let mut state = stack.at(top);
        let mut low = top;
        if last <= NUM_RULES {
            top -= 1;
            last += ERROR_ACTION;
        }
        loop {
            if last > ERROR_ACTION {
                last -= ERROR_ACTION;
                loop {
                    top -= tables.pops(last);
                    if top < low {
                        low = top;
                        state = stack.at(top);
                    }
                    last = tables.nt_action(state, tables.lhs(last));
                    if last > NUM_RULES {
                        break;
                    }
                }
            }
            top += 1;
            low = top;
            state = last;
            last = tables.t_action(last, token);
            if last <= NUM_RULES {
                top -= 1;
                last += ERROR_ACTION;
                continue;
            }
            return last != ERROR_ACTION;
        }
    }
}

impl Active for Running<'_, '_> {
    fn conflict(&self, token: Token) -> bool {
        match token {
            t::LPAREN => self.shifts(t::BEGIN_LAMBDA) || self.shifts(t::BEGIN_INTERSECTION_CAST),
            t::LESS => self.shifts(t::BEGIN_TYPE_ARGUMENTS),
            _ => self.shifts(token),
        }
    }

    fn will_shift(&self, token: Token) -> bool {
        self.shifts(token)
    }
}

pub struct Diagnosing {
    pub awaiting_colon_colon: bool,
}

impl Active for Diagnosing {
    fn conflict(&self, token: Token) -> bool {
        token == t::LPAREN || token == t::AT || token == t::LESS && !self.awaiting_colon_colon
    }

    fn will_shift(&self, _: Token) -> bool {
        false
    }
}

struct Idle;

impl Active for Idle {
    fn conflict(&self, _: Token) -> bool {
        false
    }

    fn will_shift(&self, _: Token) -> bool {
        false
    }
}

#[derive(Clone)]
pub struct Scanner<'s> {
    pub src: &'s Source<'s>,
    current: usize,
    next: usize,
    limit: u32,
    pub start: u32,
    pub end: u32,
    word: Token,
    look_back: [Token; 2],
    pending: Token,
    in_ellipsis: bool,
    in_label: bool,
    context: Context,
    pub diet: bool,
    pub jumped: Option<(u32, u32)>,
    floor: u32,
}

impl<'s> Scanner<'s> {
    pub fn new(src: &'s Source<'s>, start: u32, limit: u32) -> Scanner<'s> {
        let mut scanner = Scanner {
            src,
            current: 0,
            next: 0,
            limit,
            start,
            end: start,
            word: t::NONE,
            look_back: [t::NONE; 2],
            pending: t::NONE,
            in_ellipsis: false,
            in_label: false,
            context: Context::Unset,
            diet: false,
            jumped: None,
            floor: 0,
        };
        scanner.reset(start, limit);
        scanner
    }

    pub fn reset(&mut self, start: u32, limit: u32) {
        self.next = self.src.index(start);
        self.current = self.next;
        self.limit = limit;
        self.start = start;
        self.end = start;
        self.look_back = [t::NONE; 2];
        self.pending = t::NONE;
        self.in_ellipsis = false;
        self.in_label = false;
        self.diet = false;
        self.context = self.context_at(start);
    }

    fn context_at(&self, start: u32) -> Context {
        if !self.src.options.module {
            return Context::Inactive;
        }
        if start == 0 {
            return Context::Keyword;
        }
        let mut before = self.clone();
        before.context = Context::Keyword;
        before.next = 0;
        before.limit = start;
        loop {
            match before.advance(&Idle) {
                Ok(t::EOF) => return before.context,
                _ if self.src.exhausted() => return before.context,
                _ => {}
            }
        }
    }

    pub fn seek(&mut self, pos: u32) {
        self.next = self.src.index(pos);
        self.current = self.next;
        self.start = pos;
        self.end = pos;
        self.floor = pos;
    }

    pub fn forget(&mut self) {
        self.look_back = [t::NONE; 2];
    }

    pub fn without_context(&mut self) {
        self.context = Context::Unset;
    }

    pub fn comments(&self) -> &'s [Comment] {
        let raws = &self.src.raws;
        let from = match self.current {
            0 => 0,
            current => raws.get(current - 1).map_or(0, |r| r.comments as usize),
        };
        let to = raws.get(self.current).map(|r| r.comments as usize);
        let all = &self.src.comments[from..to.unwrap_or(self.src.comments.len())];
        &all[all.partition_point(|c| c.start < self.floor)..]
    }

    fn fork(&self, next: usize) -> Scanner<'s> {
        let mut fork = self.clone();
        fork.next = next;
        fork.current = next;
        fork.look_back = [t::NONE; 2];
        fork.pending = t::NONE;
        fork.in_ellipsis = false;
        fork.in_label = false;
        fork.diet = false;
        fork
    }

    fn active_words(&self) -> bool {
        !matches!(self.context, Context::Unset | Context::Inactive)
    }

    fn jump(&mut self) -> Token {
        let from = self.end;
        let mut depth = 1;
        while let Some(raw) = self.src.raws.get(self.next) {
            if raw.start >= self.limit {
                break;
            }
            self.src.tick(1);
            self.current = self.next;
            self.next += 1;
            (self.start, self.end) = (raw.start, raw.end);
            match raw.kind {
                t::LBRACE => depth += 1,
                t::RBRACE => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                self.jumped = Some((from, raw.start));
                return t::RBRACE;
            }
        }
        self.start = self.limit;
        self.end = self.limit;
        self.jumped = Some((from, self.limit));
        t::EOF
    }

    fn raw(&mut self, active: &dyn Active) -> Result<Token, ()> {
        if self.diet {
            self.diet = false;
            return Ok(self.jump());
        }
        self.src.tick(1);
        if self.context == Context::Unset {
            self.context = match self.src.options.module {
                true => Context::Keyword,
                false => Context::Inactive,
            };
        }
        let raw = self.src.raws.get(self.next).copied();
        let Some(raw) = raw.filter(|r| r.within(self.limit) && !self.src.exhausted()) else {
            self.current = self.next;
            self.start = self.limit;
            self.end = self.limit;
            self.word = t::NONE;
            return Ok(t::EOF);
        };
        self.current = self.next;
        self.next += 1;
        self.start = raw.start;
        self.end = raw.end;
        self.word = restricted_word(raw.word);
        if raw.bad {
            return Err(());
        }
        if raw.kind == t::IMPORT && !self.active_words() {
            self.context = Context::Identifier;
        }
        if raw.word == t::NONE {
            return Ok(raw.kind);
        }
        let options = self.src.options;
        let recent = options.source >= 17 && !options.module;
        Ok(match raw.word {
            t::RESTRICTED_RECORD if options.source >= 16 && !options.module => self.record(),
            t::RESTRICTED_YIELD if options.source >= 14 => self.yields(active),
            t::RESTRICTED_WHEN if active.will_shift(t::RESTRICTED_WHEN) => t::RESTRICTED_WHEN,
            t::RESTRICTED_SEALED if recent && self.reaches(Goal::Sealed, self.next) => {
                t::RESTRICTED_SEALED
            }
            t::RESTRICTED_PERMITS if recent && self.reaches(Goal::Permits, self.next) => {
                t::RESTRICTED_PERMITS
            }
            t::NON_SEALED if recent && self.reaches(Goal::Sealed, self.next + 2) => {
                self.next += 2;
                self.end = self.src.raws[self.next - 1].end;
                t::NON_SEALED
            }
            word if module_word(word) && self.active_words() => word,
            _ => t::IDENTIFIER,
        })
    }

    fn record(&self) -> Token {
        let mut ahead = self.fork(self.next);
        if ahead.next(&Idle) != Ok(t::IDENTIFIER) {
            return t::IDENTIFIER;
        }
        let mut after = ahead.next(&Idle);
        if after == Ok(t::LESS) {
            let mut depth = 1;
            loop {
                let found = ahead.next(&Idle);
                match found {
                    Err(()) | Ok(t::EOF) => return t::IDENTIFIER,
                    Ok(t::LESS) => depth += 1,
                    Ok(t::GREATER) => depth -= 1,
                    Ok(t::RIGHT_SHIFT) => depth -= 2,
                    Ok(t::UNSIGNED_RIGHT_SHIFT) => depth -= 3,
                    _ => {}
                }
                if depth <= 0 {
                    after = ahead.next(&Idle);
                    break;
                }
            }
        }
        match after {
            Ok(t::LPAREN | t::LBRACE) => t::RESTRICTED_RECORD,
            _ => t::IDENTIFIER,
        }
    }

    fn yields(&self, active: &dyn Active) -> Token {
        let statement = !self.src.options.module
            && match self.look_back[1] {
                t::LBRACE | t::RBRACE | t::RPAREN | t::SEMICOLON | t::ELSE | t::DO => true,
                t::COLON => {
                    self.look_back[0] == t::DEFAULT || self.in_label && active.will_shift(t::CASE)
                }
                _ => false,
            };
        if !statement {
            return t::IDENTIFIER;
        }
        let mut ahead = self.fork(self.next);
        match ahead.next(&Idle) {
            Ok(
                t::EQUAL_EQUAL
                | t::LESS_EQUAL
                | t::GREATER_EQUAL
                | t::NOT_EQUAL
                | t::LEFT_SHIFT
                | t::RIGHT_SHIFT
                | t::UNSIGNED_RIGHT_SHIFT
                | t::PLUS_EQUAL
                | t::MINUS_EQUAL
                | t::MULTIPLY_EQUAL
                | t::DIVIDE_EQUAL
                | t::AND_EQUAL
                | t::OR_EQUAL
                | t::XOR_EQUAL
                | t::REMAINDER_EQUAL
                | t::LEFT_SHIFT_EQUAL
                | t::RIGHT_SHIFT_EQUAL
                | t::UNSIGNED_RIGHT_SHIFT_EQUAL
                | t::OR_OR
                | t::AND_AND
                | t::REMAINDER
                | t::XOR
                | t::AND
                | t::MULTIPLY
                | t::OR
                | t::DIVIDE
                | t::GREATER
                | t::LESS
                | t::LBRACE
                | t::RBRACE
                | t::LBRACKET
                | t::RBRACKET
                | t::SEMICOLON
                | t::QUESTION
                | t::COLON
                | t::COMMA
                | t::DOT
                | t::EQUAL
                | t::AT
                | t::ELLIPSIS
                | t::ARROW
                | t::COLON_COLON,
            )
            | Err(()) => t::IDENTIFIER,
            Ok(t::MINUS_MINUS | t::PLUS_PLUS) => match ahead.next(&Idle) {
                Ok(t::IDENTIFIER) => t::RESTRICTED_YIELD,
                _ => t::IDENTIFIER,
            },
            Ok(_) => t::RESTRICTED_YIELD,
        }
    }

    fn module_token(&self, found: Token) -> Token {
        if self.context == Context::Identifier {
            return t::IDENTIFIER;
        }
        let ahead = || {
            let mut ahead = self.fork(self.next);
            ahead.context = Context::Identifier;
            ahead.next(&Idle)
        };
        let keep = match found {
            t::TRANSITIVE => self.context == Context::AfterRequires && ahead() != Ok(t::SEMICOLON),
            t::MODULE => match self.context {
                Context::Keyword => true,
                Context::AfterImport => ahead() != Ok(t::DOT),
                _ => false,
            },
            _ => self.context == Context::Keyword,
        };
        match keep {
            true => found,
            false => t::IDENTIFIER,
        }
    }

    fn update_context(&mut self, token: Token) {
        if self.context == Context::AfterImport && !self.src.options.module {
            self.context = Context::Inactive;
            return;
        }
        self.context = match token {
            t::SEMICOLON | t::RBRACE | t::RPAREN | t::OPEN | t::IDENTIFIER | t::LBRACE => {
                Context::Keyword
            }
            t::REQUIRES => Context::AfterRequires,
            t::MODULE
            | t::EXPORTS
            | t::OPENS
            | t::USES
            | t::PROVIDES
            | t::TO
            | t::WITH
            | t::TRANSITIVE
            | t::DOT
            | t::AT
            | t::AT308
            | t::COMMA => Context::Identifier,
            t::IMPORT => Context::AfterImport,
            _ => self.context,
        };
    }

    fn remember(&mut self, token: Token, active: &dyn Active) {
        if token == t::CASE {
            self.in_label = true;
        } else if token == t::CASE_ARROW
            || self.in_label && self.look_back[1] == t::COLON && active.will_shift(t::CASE)
        {
            self.in_label = false;
        }
        self.look_back = [self.look_back[1], token];
    }

    fn at_case_pattern(&self, token: Token, active: &dyn Active) -> bool {
        token == t::CASE
            || self.in_label
                && self.look_back[1] == t::COMMA
                && active.will_shift(t::BEGIN_CASE_PATTERN)
    }

    fn case_pattern(&mut self, token: Token) -> Token {
        let from = match token {
            t::CASE => self.next,
            _ => self.current,
        };
        if !self.reaches(Goal::Pattern, from) {
            return token;
        }
        match token {
            t::CASE => {
                self.pending = t::BEGIN_CASE_PATTERN;
                t::CASE
            }
            _ => {
                self.pending = token;
                t::BEGIN_CASE_PATTERN
            }
        }
    }

    pub fn next(&mut self, active: &dyn Active) -> Result<Token, ()> {
        if self.pending != t::NONE {
            return Ok(std::mem::take(&mut self.pending));
        }
        let mut token = self.raw(active)?;
        if self.active_words() {
            if module_word(token) {
                token = self.module_token(token);
            }
            self.update_context(token);
        }
        if matches!(token, t::LPAREN | t::LESS | t::AT | t::ARROW) {
            token = self.disambiguate(token, active);
        } else if token == t::ELLIPSIS {
            self.in_ellipsis = false;
        } else if self.at_case_pattern(token, active) {
            token = self.case_pattern(token);
        }
        self.remember(token, active);
        Ok(token)
    }

    fn advance(&mut self, active: &dyn Active) -> Result<Token, ()> {
        let mut token = self.raw(active)?;
        if module_word(token) {
            token = self.module_token(token);
        }
        if token != t::EOF {
            self.update_context(token);
        }
        Ok(token)
    }

    fn next_ahead(&mut self, active: &dyn Active, goal: Goal) -> Result<Token, ()> {
        if self.pending != t::NONE {
            return Ok(std::mem::take(&mut self.pending));
        }
        let mut token = self.raw(active)?;
        if self.active_words() {
            if module_word(token) {
                token = self.module_token(token);
            }
            self.update_context(token);
        } else if self.at_case_pattern(token, active) {
            token = self.case_pattern(token);
        } else if token == t::ARROW {
            token = self.disambiguate(token, active);
        } else if token == t::AT && !active.conflict(t::AT) {
            token = match goal {
                Goal::LambdaParameters => self.disambiguate(token, active),
                _ => t::AT308,
            };
        }
        self.remember(token, active);
        Ok(match token {
            t::EOF => t::NONE,
            token => token,
        })
    }

    fn maybe_cast(&self, active: &dyn Active) -> bool {
        !self.src.options.module
            && !matches!(
                self.look_back[1],
                t::IDENTIFIER
                    | t::CATCH
                    | t::THIS
                    | t::SUPER
                    | t::IF
                    | t::SWITCH
                    | t::WHILE
                    | t::FOR
                    | t::CASE
                    | t::SYNCHRONIZED
                    | t::TRY
            )
            && active.conflict(t::LPAREN)
    }

    fn maybe_reference(&self, active: &dyn Active) -> bool {
        if self.src.options.module {
            return false;
        }
        let possible = match self.look_back[1] {
            t::NONE => true,
            t::IDENTIFIER => !matches!(
                self.look_back[0],
                t::SEMICOLON
                    | t::RBRACE
                    | t::CLASS
                    | t::INTERFACE
                    | t::ENUM
                    | t::FINAL
                    | t::LESS
                    | t::GREATER
                    | t::RIGHT_SHIFT
                    | t::NEW
                    | t::NON_SEALED
                    | t::RESTRICTED_SEALED
                    | t::PUBLIC
                    | t::ABSTRACT
                    | t::PRIVATE
                    | t::PROTECTED
                    | t::STATIC
                    | t::EXTENDS
                    | t::SUPER
                    | t::AND
                    | t::IMPLEMENTS
                    | t::RESTRICTED_PERMITS
                    | t::THROWS
                    | t::AT
                    | t::INSTANCEOF
                    | t::DEFAULT
            ),
            _ => false,
        };
        possible && active.conflict(t::LESS)
    }

    fn maybe_ellipsis(&self) -> bool {
        !self.in_ellipsis
            && !matches!(
                self.look_back[1],
                t::NEW
                    | t::COMMA
                    | t::EXTENDS
                    | t::SUPER
                    | t::IMPLEMENTS
                    | t::RESTRICTED_PERMITS
                    | t::DOT
                    | t::LBRACE
                    | t::INSTANCEOF
                    | t::LESS
                    | t::AND
                    | t::THROWS
            )
    }

    fn disambiguate(&mut self, token: Token, active: &dyn Active) -> Token {
        match token {
            t::ARROW => {
                let case = self.look_back[1] == t::DEFAULT || active.will_shift(t::CASE_ARROW);
                return if case { t::CASE_ARROW } else { t::ARROW };
            }
            t::LPAREN if self.maybe_cast(active) => {
                if self.reaches(Goal::LambdaParameters, self.current) {
                    self.pending = t::LPAREN;
                    return t::BEGIN_LAMBDA;
                }
                if self.reaches(Goal::IntersectionCast, self.current) {
                    self.pending = t::LPAREN;
                    return t::BEGIN_INTERSECTION_CAST;
                }
            }
            t::LESS if self.maybe_reference(active) => {
                if self.reaches(Goal::ReferenceExpression, self.current) {
                    self.pending = t::LESS;
                    return t::BEGIN_TYPE_ARGUMENTS;
                }
            }
            t::AT if !active.conflict(t::AT) => {
                if self.maybe_ellipsis() && self.reaches(Goal::VarargAnnotation, self.current) {
                    self.in_ellipsis = true;
                    self.pending = t::AT308;
                    return t::AT308_DOTDOTDOT;
                }
                return t::AT308;
            }
            _ => {}
        }
        token
    }

    fn reaches(&self, goal: Goal, from: usize) -> bool {
        let key = (goal, from, self.limit);
        if let Some(&known) = self.src.known.borrow().get(&key) {
            return known;
        }
        let nested = self.src.nested.get();
        if nested > NESTED_LIMIT {
            return false;
        }
        self.src.nested.set(nested + 1);
        let found = self.fork(from).parse_goal(goal);
        self.src.nested.set(nested);
        self.src.known.borrow_mut().insert(key, found);
        found
    }

    fn parse_goal(mut self, goal: Goal) -> bool {
        let tables = self.src.tables;
        let (first, follow): (Token, &[Token]) = match goal {
            Goal::LambdaParameters => (t::ARROW, &[t::ARROW]),
            Goal::IntersectionCast => (
                t::LPAREN,
                &[
                    t::IDENTIFIER,
                    t::NEW,
                    t::SUPER,
                    t::THIS,
                    t::FALSE,
                    t::TRUE,
                    t::NULL,
                    t::INTEGER_LITERAL,
                    t::LONG_LITERAL,
                    t::FLOATING_POINT_LITERAL,
                    t::DOUBLE_LITERAL,
                    t::CHARACTER_LITERAL,
                    t::STRING_LITERAL,
                    t::TEXT_BLOCK,
                    t::NOT,
                    t::TWIDDLE,
                    t::LPAREN,
                ],
            ),
            Goal::VarargAnnotation => (t::AT, &[t::ELLIPSIS]),
            Goal::ReferenceExpression => (t::LESS, &[t::COLON_COLON]),
            Goal::Sealed => (
                t::RESTRICTED_SEALED,
                &[t::CLASS, t::INTERFACE, t::ENUM, t::RESTRICTED_RECORD],
            ),
            Goal::Permits => (t::RESTRICTED_PERMITS, &[t::LBRACE]),
            Goal::Pattern => (
                t::BEGIN_CASE_PATTERN,
                &[
                    t::COLON,
                    t::ARROW,
                    t::COMMA,
                    t::CASE_ARROW,
                    t::RESTRICTED_WHEN,
                ],
            ),
        };
        let rules = goal_rules(tables, goal);
        let mut stack = Stack::new();
        let mut act = START_STATE;
        let mut token = first;
        loop {
            self.src.tick(1);
            stack.push(act);
            act = tables.t_action(act, token);
            if act == ERROR_ACTION || self.src.exhausted() {
                return false;
            }
            if act <= NUM_RULES {
                stack.top -= 1;
            } else if act == ACCEPT_ACTION {
                return false;
            } else {
                stack.unstacked = act;
                let read = self.next_ahead(&Running(tables, &stack), goal);
                stack.unstacked = ERROR_ACTION;
                let Ok(next) = read else {
                    return false;
                };
                token = next;
                if act < ACCEPT_ACTION {
                    continue;
                }
                act -= ERROR_ACTION;
            }
            loop {
                if rules.contains(&act)
                    && (follow.contains(&token)
                        || token == t::IDENTIFIER
                            && self.word != t::NONE
                            && follow.contains(&self.word))
                {
                    return true;
                }
                stack.top -= tables.pops(act);
                act = tables.nt_action(stack.at(stack.top), tables.lhs(act));
                if act > NUM_RULES {
                    break;
                }
            }
        }
    }
}

fn goal_rules(tables: &'static Tables, goal: Goal) -> &'static [i32] {
    use std::sync::OnceLock;
    static RULES: OnceLock<[Vec<i32>; 7]> = OnceLock::new();
    let all = RULES.get_or_init(|| {
        let named = |names: &[&str]| -> Vec<i32> {
            let rules = 1..=NUM_RULES;
            rules.filter(|&r| names.contains(&tables.rule(r))).collect()
        };
        let last = |name: &str| -> Vec<i32> { named(&[name]).split_off(named(&[name]).len() - 1) };
        [
            last("ParenthesizedLambdaParameterList"),
            last("ParenthesizedCastNameAndBounds"),
            last("TypeAnnotations"),
            last("ReferenceExpressionTypeArgumentsAndTrunk"),
            named(&["Modifiersopt"]),
            last("PermittedTypes"),
            named(&["TypePattern", "Pattern", "RecordPattern"]),
        ]
    });
    &all[match goal {
        Goal::LambdaParameters => 0,
        Goal::IntersectionCast => 1,
        Goal::VarargAnnotation => 2,
        Goal::ReferenceExpression => 3,
        Goal::Sealed => 4,
        Goal::Permits => 5,
        Goal::Pattern => 6,
    }]
}
