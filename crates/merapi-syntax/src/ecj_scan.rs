use merapi_diag::MessageKey;

use crate::SyntaxKind::{self, *};
use crate::messages;
use crate::unicode::is_non_ascii_digit;

pub(crate) struct Scanned {
    pub end: usize,
    pub outcome: Result<SyntaxKind, Fault>,
}

pub(crate) struct Fault {
    pub key: MessageKey,
    pub start: usize,
}

enum Stop {
    End,
    Fault(MessageKey),
}

type Step<T = ()> = Result<T, Stop>;

struct Scan<'a> {
    text: &'a str,
    pos: usize,
    cur: char,
    escaped: bool,
}

pub(crate) fn scan(text: &str, start: usize) -> Option<Scanned> {
    let mut scan = Scan {
        text,
        pos: start,
        cur: '\0',
        escaped: false,
    };
    let found = scan.token()?;
    let end = scan.pos.min(text.len()).max(start + 1);
    let outcome = match found {
        Ok(kind) => Ok(kind),
        Err(Stop::End) => Ok(EOF),
        Err(Stop::Fault(key)) => {
            let start = match key == messages::ILLEGAL_UNICODE_ESC {
                true => text[start..end].rfind('\\').map_or(start, |at| start + at),
                false => start,
            };
            Err(Fault { key, start })
        }
    };
    Some(Scanned { end, outcome })
}

impl Scan<'_> {
    fn token(&mut self) -> Option<Step<SyntaxKind>> {
        if let Err(stop) = self.next() {
            return Some(Err(stop));
        }
        Some(match self.cur {
            '\'' => self.character(),
            '"' => self.string(),
            '.' => {
                if !self.digit(10) {
                    return None;
                }
                self.number(true)
            }
            '/' => {
                if self.accept(&['/']) {
                    self.line_comment()
                } else if self.accept(&['*']) {
                    self.block_comment()
                } else {
                    return None;
                }
            }
            c if c.is_ascii_digit() || is_non_ascii_digit(c) => self.number(false),
            _ => return None,
        })
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.text.as_bytes().get(at).copied()
    }

    fn raw(&mut self) -> Step {
        let c = self.text[self.pos..].chars().next().ok_or(Stop::End)?;
        self.cur = c;
        self.pos += c.len_utf8();
        Ok(())
    }

    fn next(&mut self) -> Step {
        self.escaped = false;
        self.raw()?;
        if self.cur == '\\' && self.byte(self.pos) == Some(b'u') {
            self.unicode()?;
        }
        Ok(())
    }

    fn unicode(&mut self) -> Step {
        let broken = || Stop::Fault(messages::ILLEGAL_UNICODE_ESC);
        while self.byte(self.pos) == Some(b'u') {
            self.pos += 1;
        }
        if self.text[self.pos..].encode_utf16().take(4).count() < 4 {
            self.pos = self.text.len();
            return Err(broken());
        }
        let mut code = 0;
        for _ in 0..4 {
            self.raw()?;
            code = code * 16 + self.cur.to_digit(16).ok_or_else(broken)?;
        }
        self.cur = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
        self.escaped = self.cur == '\\';
        Ok(())
    }

    fn take(&mut self, accepted: impl Fn(char) -> bool) -> bool {
        let before = (self.pos, self.cur, self.escaped);
        if self.next().is_ok() && accepted(self.cur) {
            return true;
        }
        (self.pos, self.cur, self.escaped) = before;
        false
    }

    fn accept(&mut self, any: &[char]) -> bool {
        self.take(|c| any.contains(&c))
    }

    fn digit(&mut self, radix: u32) -> bool {
        self.take(|c| c.is_digit(radix) || is_non_ascii_digit(c))
    }

    fn digits(&mut self, radix: u32, digit_first: bool) -> Step {
        let mut digit_first = digit_first;
        loop {
            let mut separated = false;
            while self.accept(&['_']) {
                if digit_first {
                    return Err(Stop::Fault(messages::ILLEGAL_UNDERSCORE));
                }
                separated = true;
            }
            if !self.digit(radix) {
                return match separated {
                    true => Err(Stop::Fault(messages::ILLEGAL_UNDERSCORE)),
                    false => Ok(()),
                };
            }
            while self.digit(radix) {}
            digit_first = false;
        }
    }

    fn exponent(&mut self, fault: MessageKey) -> Step {
        self.next()?;
        if matches!(self.cur, '-' | '+') {
            self.next()?;
        }
        if self.cur.is_ascii_digit() || is_non_ascii_digit(self.cur) {
            return self.digits(10, false);
        }
        if self.cur == '_' {
            self.digits(10, false)?;
            return Err(Stop::Fault(messages::ILLEGAL_UNDERSCORE));
        }
        Err(Stop::Fault(fault))
    }

    fn hexadecimal(&mut self) -> Step<SyntaxKind> {
        let invalid = || Err(Stop::Fault(messages::INVALID_HEX_NUMBER));
        let start = self.pos;
        self.digits(16, true)?;
        let mut empty = self.pos == start;
        if self.accept(&['l', 'L']) {
            return if empty { invalid() } else { Ok(LONG_LITERAL) };
        }
        if self.accept(&['.']) {
            let start = self.pos;
            self.digits(16, true)?;
            empty &= self.pos == start;
            if empty || !self.accept(&['p', 'P']) {
                return invalid();
            }
            self.exponent(messages::INVALID_HEX_NUMBER)?;
        } else if self.accept(&['p', 'P']) {
            if empty {
                return invalid();
            }
            self.exponent(messages::MALFORMED_FP_LIT)?;
        } else {
            return if empty { invalid() } else { Ok(INT_LITERAL) };
        }
        if self.accept(&['f', 'F']) {
            return Ok(FLOAT_LITERAL);
        }
        if !self.accept(&['d', 'D']) && self.accept(&['l', 'L']) {
            return invalid();
        }
        Ok(DOUBLE_LITERAL)
    }

    fn number(&mut self, dotted: bool) -> Step<SyntaxKind> {
        let mut digit_first = true;
        if !dotted && self.cur == '0' {
            if self.accept(&['x', 'X']) {
                return self.hexadecimal();
            }
            if self.accept(&['b', 'B']) {
                let start = self.pos;
                self.digits(2, true)?;
                if self.pos == start {
                    return Err(Stop::Fault(messages::INVALID_BINARY_NUMBER));
                }
                return Ok(match self.accept(&['l', 'L']) {
                    true => LONG_LITERAL,
                    false => INT_LITERAL,
                });
            }
            digit_first = !self.digit(10);
        }
        self.digits(10, false)?;
        if !dotted && self.accept(&['l', 'L']) {
            return Ok(LONG_LITERAL);
        }
        let mut floating = dotted;
        if !dotted && self.accept(&['.']) {
            self.digits(10, digit_first)?;
            floating = true;
        }
        if self.accept(&['e', 'E']) {
            floating = true;
            self.exponent(messages::MALFORMED_FP_LIT)?;
        }
        if self.accept(&['f', 'F']) {
            return Ok(FLOAT_LITERAL);
        }
        Ok(match self.accept(&['d', 'D']) || floating {
            true => DOUBLE_LITERAL,
            false => INT_LITERAL,
        })
    }

    fn escape(&mut self) -> Step {
        let invalid = || Stop::Fault(messages::ILLEGAL_ESC_CHAR);
        let lead = match self.cur {
            'b' | 't' | 'n' | 'f' | 'r' | '"' | '\'' | 's' | '\\' => return Ok(()),
            c => c.to_digit(8).ok_or_else(invalid)?,
        };
        let more = if lead > 3 { 1 } else { 2 };
        for _ in 0..more {
            match self.byte(self.pos) {
                Some(b'0'..=b'7') => self.pos += 1,
                _ => break,
            }
        }
        Ok(())
    }

    fn escaped_character(&mut self) -> Step {
        match self.escaped {
            true => self.next()?,
            false => self.raw()?,
        }
        self.escape()
    }

    fn relocate(&mut self, quote: char, limit: usize) {
        let ahead = self.text[self.pos..].char_indices().take(limit);
        for (at, c) in ahead {
            if c == '\n' {
                return;
            }
            if c == quote {
                self.pos += at + 1;
                return;
            }
        }
    }

    fn character(&mut self) -> Step<SyntaxKind> {
        let invalid = Err(Stop::Fault(messages::UNCLOSED_CHAR_LIT));
        if self.accept(&['\n']) {
            return invalid;
        }
        if self.accept(&['\r', '\'']) {
            self.relocate('\'', 3);
            return invalid;
        }
        if self.accept(&['\\']) {
            self.escaped_character()?;
        } else if let Err(stop) = self.next() {
            return match stop {
                Stop::End => invalid,
                fault => Err(fault),
            };
        }
        if self.accept(&['\'']) {
            return Ok(CHAR_LITERAL);
        }
        self.relocate('\'', 20);
        invalid
    }

    fn text_block_start(&mut self) -> bool {
        let before = (self.pos, self.cur);
        if self.accept(&['"']) && self.accept(&['"']) {
            while self.take(|c| matches!(c, ' ' | '\t' | '\x0c')) {}
            if self.accept(&['\n']) {
                return true;
            }
            if self.accept(&['\r']) {
                self.accept(&['\n']);
                return true;
            }
        }
        (self.pos, self.cur) = before;
        false
    }

    fn string(&mut self) -> Step<SyntaxKind> {
        if self.text_block_start() {
            return self.text_block();
        }
        let read = self.string_rest();
        match read {
            Err(Stop::End) => Err(Stop::Fault(messages::UNCLOSED_STR_LIT)),
            Err(Stop::Fault(key)) if key == messages::ILLEGAL_ESC_CHAR => {
                self.relocate('"', 50);
                read
            }
            _ => read,
        }
    }

    fn string_rest(&mut self) -> Step<SyntaxKind> {
        let unclosed = Err(Stop::Fault(messages::UNCLOSED_STR_LIT));
        loop {
            let before = self.pos;
            self.next()?;
            if self.cur == '"' {
                return Ok(STRING_LITERAL);
            }
            if self.pos >= self.text.len() {
                return unclosed;
            }
            if matches!(self.cur, '\n' | '\r') {
                if self.pos - before == 1 {
                    self.pos = before;
                    return unclosed;
                }
                self.after_escaped_line_end()?;
                return unclosed;
            }
            if self.cur == '\\' {
                self.escaped_character()?;
            }
        }
    }

    fn after_escaped_line_end(&mut self) -> Step {
        let start = self.pos;
        for _ in 0..50 {
            let before = self.pos;
            if before >= self.text.len() {
                self.pos = start;
                return Ok(());
            }
            self.next()?;
            if self.cur == '\n' && self.pos - before == 1 {
                self.pos = before;
                return Ok(());
            }
            if self.cur == '"' {
                return Ok(());
            }
        }
        Ok(())
    }

    fn text_block(&mut self) -> Step<SyntaxKind> {
        let start = self.pos;
        let mut last_quote = None;
        let mut quotes = 0;
        loop {
            let read = match self.next() {
                Ok(()) if self.cur == '\\' => match self.raw() {
                    Ok(()) if matches!(self.cur, '\n' | '\r') => Ok(()),
                    Ok(()) => self.escape(),
                    stop => stop,
                },
                Ok(()) if self.cur == '"' => {
                    last_quote = Some(self.pos);
                    quotes += 1;
                    if quotes == 3 {
                        return Ok(TEXT_BLOCK);
                    }
                    continue;
                }
                read => read,
            };
            quotes = 0;
            match read {
                Ok(()) => {}
                Err(Stop::End) => {
                    self.pos = last_quote.unwrap_or(start);
                    return Err(Stop::Fault(messages::UNCLOSED_TEXT_BLOCK));
                }
                Err(fault) => return Err(fault),
            }
        }
    }

    fn comment_character(&mut self) -> Step {
        self.next()?;
        if self.cur == '\\' && self.byte(self.pos) == Some(b'\\') {
            self.pos += 1;
        }
        Ok(())
    }

    fn line_comment(&mut self) -> Step<SyntaxKind> {
        let doc = self.byte(self.pos) == Some(b'/');
        let kind = if doc { DOC_LINE_COMMENT } else { LINE_COMMENT };
        loop {
            match self.comment_character() {
                Ok(()) if matches!(self.cur, '\n' | '\r') => return Ok(kind),
                Ok(()) => {}
                Err(Stop::End) => return Ok(kind),
                Err(fault) => return Err(fault),
            }
        }
    }

    fn block_comment(&mut self) -> Step<SyntaxKind> {
        let unclosed = || Err(Stop::Fault(messages::UNCLOSED_COMMENT));
        let mut star = false;
        let mut kind = BLOCK_COMMENT;
        let start = self.pos;
        loop {
            match self.comment_character() {
                Ok(()) => {}
                Err(Stop::End) => return unclosed(),
                Err(fault) => return Err(fault),
            }
            if self.cur == '/' && star {
                return Ok(kind);
            }
            star = self.cur == '*';
            if star && self.pos == start + 1 && self.byte(self.pos) != Some(b'/') {
                kind = DOC_COMMENT;
            }
        }
    }
}
