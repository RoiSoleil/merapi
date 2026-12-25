use super::scan::{Diagnosing, Scanner};
use super::tables::EOFT_SYMBOL;
use super::token::{self as t, Token};

const CACHE: i64 = 32;

#[derive(Clone, Copy, Debug)]
pub struct Interval {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Copy)]
struct Read {
    kind: Token,
    start: u32,
    end: u32,
    line: usize,
    named: bool,
}

pub struct LexStream<'s> {
    scanner: Scanner<'s>,
    skip: Vec<Interval>,
    interval: usize,
    active: Diagnosing,
    tokens: Vec<Read>,
    eof: usize,
    current: i64,
    limit: u32,
}

impl<'s> LexStream<'s> {
    pub fn new(
        mut scanner: Scanner<'s>,
        first: Token,
        start: u32,
        limit: u32,
        skip: Vec<Interval>,
    ) -> LexStream<'s> {
        scanner.reset(start, limit);
        LexStream {
            scanner,
            skip,
            interval: 0,
            active: Diagnosing {
                awaiting_colon_colon: false,
            },
            tokens: vec![Read {
                kind: first,
                start,
                end: start,
                line: 0,
                named: false,
            }],
            eof: usize::MAX,
            current: -1,
            limit,
        }
    }

    fn read(&mut self) {
        loop {
            let Ok(kind) = self.scanner.next(&self.active) else {
                continue;
            };
            match kind {
                t::BEGIN_TYPE_ARGUMENTS => self.active.awaiting_colon_colon = true,
                t::COLON_COLON => self.active.awaiting_colon_colon = false,
                _ => {}
            }
            let (start, end) = (self.scanner.start, self.scanner.end);
            let src = self.scanner.src;
            if kind != t::EOF
                && let Some(skipped) = self.skip.get(self.interval)
                && start >= skipped.start
            {
                self.interval += 1;
                self.scanner.reset(skipped.end, self.limit);
                continue;
            }
            if kind == t::EOF {
                self.eof = self.tokens.len();
            }
            self.tokens.push(Read {
                kind,
                start,
                end,
                line: src.line(end.saturating_sub(1)) + 1,
                named: kind != t::EOF,
            });
            return;
        }
    }

    fn token(&mut self, index: i32) -> Read {
        let index = (index.max(0) as usize).min(self.eof);
        while index >= self.tokens.len() && self.eof == usize::MAX {
            self.read();
        }
        self.tokens[index.min(self.eof)]
    }

    pub fn get(&mut self) -> i32 {
        self.current = match self.current {
            -1 => 0,
            current => i64::from(self.next(current as i32)),
        };
        self.token(self.current as i32);
        self.current as i32
    }

    pub fn previous(&self, index: i32) -> i32 {
        (index - 1).max(0)
    }

    pub fn next(&self, index: i32) -> i32 {
        match self.eof {
            usize::MAX => index + 1,
            eof => (index + 1).min(eof as i32),
        }
    }

    pub fn after_eol(&mut self, index: i32) -> bool {
        index < 1 || self.token(index - 1).line < self.token(index).line
    }

    pub fn rewind(&mut self) {
        self.current = -1;
    }

    pub fn reset(&mut self, index: i32) {
        self.current = i64::from(self.previous(index));
    }

    pub fn kind(&mut self, index: i32) -> Token {
        self.token(index).kind
    }

    pub fn at_end(&mut self, index: i32) -> bool {
        self.kind(index) == EOFT_SYMBOL
    }

    pub fn name(&mut self, index: i32) -> &'s str {
        let read = self.token(index);
        match read.named {
            true => &self.scanner.src.text[read.start as usize..read.end as usize],
            false => "",
        }
    }

    pub fn holds(&self, index: i32) -> bool {
        let read = self.tokens.len() as i64 - 1;
        let index = i64::from(index);
        (self.eof == usize::MAX || index <= self.eof as i64) && read - CACHE < index
    }

    pub fn start(&mut self, index: i32) -> u32 {
        self.token(index).start
    }

    pub fn end(&mut self, index: i32) -> u32 {
        self.token(index).end
    }
}
