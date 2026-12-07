use merapi_diag::MessageKey;
use merapi_span::{TextRange, TextSize};

use crate::SyntaxKind::{self, *};
use crate::messages;
use crate::unicode::{self, is_java_identifier_part, is_java_identifier_start};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LexError {
    pub range: TextRange,
    pub key: MessageKey,
    pub args: Vec<String>,
}

#[derive(Debug)]
pub struct Lexed<'a> {
    text: &'a str,
    kinds: Vec<SyntaxKind>,
    contextual: Vec<SyntaxKind>,
    starts: Vec<u32>,
    errors: Vec<LexError>,
}

impl<'a> Lexed<'a> {
    pub fn new(text: &'a str) -> Lexed<'a> {
        Lexed::with_templates(text, false)
    }

    pub fn with_templates(text: &'a str, templates: bool) -> Lexed<'a> {
        assert!(text.len() < u32::MAX as usize);
        if unicode::has_unicode_escape(text) {
            let translated = unicode::translate(text);
            let mut lexed = Lexer::new(&translated.text, templates).run();
            for start in lexed.starts.iter_mut() {
                *start = translated.raw_offset(*start);
            }
            if lexed.kinds.is_empty() && !text.is_empty() {
                lexed.kinds.push(ERROR_TOKEN);
                lexed.contextual.push(EOF);
                lexed.starts.insert(0, 0);
            }
            if let Some(first) = lexed.starts.first_mut() {
                *first = 0;
            }
            for error in lexed.errors.iter_mut() {
                let start = translated.raw_offset(error.range.start().into());
                let end = translated.raw_offset(error.range.end().into()).max(start);
                error.range = TextRange::new(start.into(), end.into());
                if error.key == messages::ILLEGAL_CHAR
                    && error.args.first().is_some_and(|a| a == "\\ufffd")
                {
                    let raw = &text[start as usize..end as usize];
                    if raw.starts_with("\\u") {
                        let units = unicode::decode_unicode_escapes_utf16(raw);
                        error.args = vec![units.iter().map(|u| format!("\\u{:04x}", u)).collect()];
                    }
                }
            }
            let mut ordered: Vec<(u32, u8, LexError)> = translated
                .errors
                .iter()
                .map(|&(raw, decoded)| {
                    (
                        decoded,
                        0,
                        LexError {
                            range: TextRange::empty(raw.into()),
                            key: messages::ILLEGAL_UNICODE_ESC,
                            args: Vec::new(),
                        },
                    )
                })
                .collect();
            ordered.extend(
                lexed
                    .emitted
                    .iter()
                    .zip(lexed.errors.drain(..))
                    .map(|(&emitted, error)| (emitted, 1, error)),
            );
            ordered.sort_by_key(|(emitted, source, _)| (*emitted, *source));
            lexed.errors = ordered.into_iter().map(|(_, _, error)| error).collect();
            Lexed {
                text,
                kinds: lexed.kinds,
                contextual: lexed.contextual,
                starts: lexed.starts,
                errors: lexed.errors,
            }
        } else {
            let lexed = Lexer::new(text, templates).run();
            Lexed {
                text,
                kinds: lexed.kinds,
                contextual: lexed.contextual,
                starts: lexed.starts,
                errors: lexed.errors,
            }
        }
    }

    pub fn as_str(&self) -> &'a str {
        self.text
    }

    pub fn len(&self) -> usize {
        self.kinds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    pub fn kind(&self, i: usize) -> SyntaxKind {
        self.kinds.get(i).copied().unwrap_or(EOF)
    }

    pub fn contextual_kind(&self, i: usize) -> SyntaxKind {
        self.contextual.get(i).copied().unwrap_or(EOF)
    }

    pub fn text(&self, i: usize) -> &'a str {
        let r = self.text_range(i);
        &self.text[r]
    }

    pub fn text_start(&self, i: usize) -> usize {
        self.starts[i.min(self.kinds.len())] as usize
    }

    pub fn text_range(&self, i: usize) -> std::ops::Range<usize> {
        self.starts[i] as usize..self.starts[i + 1] as usize
    }

    pub fn range(&self, i: usize) -> TextRange {
        TextRange::new(
            TextSize::from(self.starts[i]),
            TextSize::from(self.starts[i + 1]),
        )
    }

    pub fn errors(&self) -> &[LexError] {
        &self.errors
    }

    pub(crate) fn take_errors(&mut self) -> Vec<LexError> {
        std::mem::take(&mut self.errors)
    }

    pub fn kinds(&self) -> &[SyntaxKind] {
        &self.kinds
    }
}

pub fn tokenize(text: &str) -> Lexed<'_> {
    Lexed::new(text)
}

struct RawLexed {
    kinds: Vec<SyntaxKind>,
    contextual: Vec<SyntaxKind>,
    starts: Vec<u32>,
    errors: Vec<LexError>,
    emitted: Vec<u32>,
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    out: RawLexed,
    contextual: SyntaxKind,
    failed: bool,
    nonascii_digit_reported: Option<usize>,
    templates: bool,
    frames: Vec<TemplateFrame>,
}

#[derive(Clone, Copy)]
struct TemplateFrame {
    start: usize,
    text_block: bool,
    depth: u32,
}

const EOI: u8 = 0x1A;

impl<'a> Lexer<'a> {
    fn new(src: &'a str, templates: bool) -> Lexer<'a> {
        let estimate = src.len() / 4 + 16;
        Lexer {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            out: RawLexed {
                kinds: Vec::with_capacity(estimate),
                contextual: Vec::with_capacity(estimate),
                starts: Vec::with_capacity(estimate + 1),
                errors: Vec::new(),
                emitted: Vec::new(),
            },
            contextual: EOF,
            failed: false,
            nonascii_digit_reported: None,
            templates,
            frames: Vec::new(),
        }
    }

    fn run(mut self) -> RawLexed {
        while self.pos < self.bytes.len() {
            let start = self.pos;
            self.contextual = EOF;
            let kind = self.token();
            debug_assert!(self.pos > start);
            self.out.kinds.push(kind);
            self.out.contextual.push(self.contextual);
            self.out.starts.push(start as u32);
        }
        if let Some(frame) = self.frames.first().copied() {
            self.template_error(frame);
        }
        self.out.starts.push(self.bytes.len() as u32);
        self.out
    }

    fn peek(&self) -> u8 {
        self.bytes.get(self.pos).copied().unwrap_or(0)
    }

    fn peek_at(&self, n: usize) -> u8 {
        self.bytes.get(self.pos + n).copied().unwrap_or(0)
    }

    fn at_end(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn is(&self, b: u8) -> bool {
        !self.at_end() && self.bytes[self.pos] == b
    }

    fn accept(&mut self, b: u8) -> bool {
        if self.is(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn current_char(&self) -> char {
        self.src[self.pos..].chars().next().unwrap_or('\0')
    }

    fn error(&mut self, start: usize, end: usize, key: MessageKey) {
        self.error_args(start, end, key, Vec::new());
    }

    fn error_args(&mut self, start: usize, end: usize, key: MessageKey, args: Vec<String>) {
        self.failed = true;
        self.out.emitted.push(self.pos as u32);
        self.out.errors.push(LexError {
            range: TextRange::new((start as u32).into(), (end as u32).into()),
            key,
            args,
        });
    }

    fn token(&mut self) -> SyntaxKind {
        let start = self.pos;
        let b = self.bytes[self.pos];
        match b {
            b' ' | b'\t' | 0x0C | b'\n' | b'\r' => {
                self.pos += 1;
                while matches!(self.peek(), b' ' | b'\t' | 0x0C | b'\n' | b'\r') && !self.at_end() {
                    self.pos += 1;
                }
                WHITESPACE
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'$' | b'_' => self.ident(start),
            b'0'..=b'9' => self.number(start),
            b'.' => {
                if self.peek_at(1) == b'.' && self.peek_at(2) == b'.' {
                    self.pos += 3;
                    ELLIPSIS
                } else if self.peek_at(1) == b'.' {
                    self.pos += 2;
                    self.error(start + 1, start + 2, messages::ILLEGAL_DOT);
                    ERROR_TOKEN
                } else if self.peek_at(1).is_ascii_digit() {
                    self.pos += 1;
                    self.scan_fraction_and_suffix(start)
                } else {
                    self.pos += 1;
                    DOT
                }
            }
            b',' => self.single(COMMA),
            b';' => self.single(SEMICOLON),
            b'(' => self.single(L_PAREN),
            b')' => self.single(R_PAREN),
            b'[' => self.single(L_BRACK),
            b']' => self.single(R_BRACK),
            b'{' => {
                if let Some(frame) = self.frames.last_mut() {
                    frame.depth += 1;
                }
                self.single(L_BRACE)
            }
            b'}' => match self.frames.last_mut() {
                Some(frame) if frame.depth == 0 => {
                    self.pos += 1;
                    self.template_rest()
                }
                Some(frame) => {
                    frame.depth -= 1;
                    self.single(R_BRACE)
                }
                None => self.single(R_BRACE),
            },
            b'@' => self.single(AT),
            b'~' => self.single(TILDE),
            b'?' => self.single(QUESTION),
            b'>' => self.single(GT),
            b'/' => self.slash(start),
            b'\'' => {
                let kind = self.char_literal(start);
                if self.failed { ERROR_TOKEN } else { kind }
            }
            b'"' => {
                self.failed = false;
                let kind = self.string(start);
                if self.failed && matches!(kind, STRING_LITERAL | TEXT_BLOCK) {
                    ERROR_TOKEN
                } else {
                    kind
                }
            }
            b'=' => self.op2(EQ, b'=', EQ2),
            b'!' => self.op2(BANG, b'=', NEQ),
            b'*' => self.op2(STAR, b'=', STAREQ),
            b'^' => self.op2(CARET, b'=', CARETEQ),
            b'%' => self.op2(PERCENT, b'=', PERCENTEQ),
            b':' => self.op2(COLON, b':', COLON2),
            b'&' => {
                self.pos += 1;
                if self.accept(b'&') {
                    AMP2
                } else if self.accept(b'=') {
                    AMPEQ
                } else {
                    AMP
                }
            }
            b'|' => {
                self.pos += 1;
                if self.accept(b'|') {
                    PIPE2
                } else if self.accept(b'=') {
                    PIPEEQ
                } else {
                    PIPE
                }
            }
            b'+' => {
                self.pos += 1;
                if self.accept(b'+') {
                    PLUS2
                } else if self.accept(b'=') {
                    PLUSEQ
                } else {
                    PLUS
                }
            }
            b'-' => {
                self.pos += 1;
                if self.accept(b'-') {
                    MINUS2
                } else if self.accept(b'=') {
                    MINUSEQ
                } else if self.accept(b'>') {
                    ARROW
                } else {
                    MINUS
                }
            }
            b'<' => {
                self.pos += 1;
                if self.accept(b'<') {
                    if self.accept(b'=') { SHLEQ } else { SHL }
                } else if self.accept(b'=') {
                    LTEQ
                } else {
                    LT
                }
            }
            EOI if self.pos + 1 == self.bytes.len() => {
                self.pos += 1;
                WHITESPACE
            }
            _ => {
                let c = self.current_char();
                if !c.is_ascii() && is_java_identifier_start(c) {
                    self.ident(start)
                } else if unicode::is_non_ascii_digit(c) {
                    self.scan_number(start, 10)
                } else {
                    self.pos += c.len_utf8();
                    let arg = illegal_char_arg(c);
                    self.error_args(start, self.pos, messages::ILLEGAL_CHAR, vec![arg]);
                    ERROR_TOKEN
                }
            }
        }
    }

    fn single(&mut self, kind: SyntaxKind) -> SyntaxKind {
        self.pos += 1;
        kind
    }

    fn op2(&mut self, one: SyntaxKind, next: u8, two: SyntaxKind) -> SyntaxKind {
        self.pos += 1;
        if self.accept(next) { two } else { one }
    }

    fn ident(&mut self, start: usize) -> SyntaxKind {
        let mut plain = true;
        let first = self.current_char();
        self.pos += first.len_utf8();
        loop {
            if self.at_end() {
                break;
            }
            let b = self.bytes[self.pos];
            if b.is_ascii_alphanumeric() || b == b'$' || b == b'_' {
                self.pos += 1;
                continue;
            }
            if b < 0x80 {
                if b == EOI {
                    if self.pos + 1 < self.bytes.len() {
                        plain = false;
                        self.pos += 1;
                        continue;
                    }
                    break;
                }
                if unicode::is_identifier_ignorable(b as char) {
                    plain = false;
                    self.pos += 1;
                    continue;
                }
                break;
            }
            let c = self.current_char();
            if is_java_identifier_part(c) {
                if unicode::is_identifier_ignorable(c) {
                    plain = false;
                }
                self.pos += c.len_utf8();
                continue;
            }
            break;
        }
        let raw = &self.src[start..self.pos];
        let name: std::borrow::Cow<'_, str> = if plain {
            std::borrow::Cow::Borrowed(raw)
        } else {
            std::borrow::Cow::Owned(
                raw.chars()
                    .filter(|&c| c != EOI as char && !unicode::is_identifier_ignorable(c))
                    .collect(),
            )
        };
        if let Some(kw) = SyntaxKind::from_keyword(&name) {
            return kw;
        }
        if let Some(ckw) = SyntaxKind::from_contextual_keyword(&name) {
            self.contextual = ckw;
        }
        IDENT
    }

    fn digit(&mut self, radix: u32) -> bool {
        if self.at_end() {
            return false;
        }
        let b = self.bytes[self.pos];
        if b < 0x80 {
            return (b as char).is_digit(radix);
        }
        let c = self.current_char();
        if !unicode::is_non_ascii_digit(c) {
            return false;
        }
        if self.nonascii_digit_reported != Some(self.pos) {
            self.nonascii_digit_reported = Some(self.pos);
            let p = self.pos;
            self.out.emitted.push(p as u32);
            self.out.errors.push(LexError {
                range: TextRange::new((p as u32).into(), ((p + c.len_utf8()) as u32).into()),
                key: messages::ILLEGAL_NONASCII_DIGIT,
                args: Vec::new(),
            });
        }
        true
    }

    fn advance_char(&mut self) {
        if self.at_end() {
            return;
        }
        let b = self.bytes[self.pos];
        self.pos += if b < 0x80 {
            1
        } else {
            self.current_char().len_utf8()
        };
    }

    fn scan_digits(&mut self, radix: u32) {
        let leading = if self.is(b'_') { Some(self.pos) } else { None };
        let mut trailing;
        loop {
            trailing = if self.is(b'_') { Some(self.pos) } else { None };
            self.advance_char();
            if !(self.digit(radix) || self.is(b'_')) {
                break;
            }
        }
        if let Some(p) = leading {
            self.error(p, p + 1, messages::ILLEGAL_UNDERSCORE);
        } else if let Some(p) = trailing {
            self.error(p, p + 1, messages::ILLEGAL_UNDERSCORE);
        }
    }

    fn skip_illegal_underscores(&mut self) {
        if self.is(b'_') {
            let p = self.pos;
            self.error(p, p + 1, messages::ILLEGAL_UNDERSCORE);
            while self.is(b'_') {
                self.pos += 1;
            }
        }
    }

    fn number(&mut self, start: usize) -> SyntaxKind {
        if self.bytes[self.pos] == b'0' {
            self.pos += 1;
            if self.is(b'x') || self.is(b'X') {
                self.pos += 1;
                self.skip_illegal_underscores();
                return self.scan_number(start, 16);
            }
            if self.is(b'b') || self.is(b'B') {
                self.pos += 1;
                self.skip_illegal_underscores();
                return self.scan_number(start, 2);
            }
            if self.is(b'_') {
                let save = self.pos;
                while self.is(b'_') {
                    self.pos += 1;
                }
                if !self.digit(10) {
                    self.error(save, save + 1, messages::ILLEGAL_UNDERSCORE);
                }
            }
            return self.scan_number(start, 8);
        }
        self.scan_number(start, 10)
    }

    fn scan_number(&mut self, start: usize, radix: u32) -> SyntaxKind {
        let permit_fp = radix == 8 || radix == 10;
        let digit_radix = radix.max(10);
        let seen_digit = self.digit(digit_radix);
        if seen_digit {
            self.scan_digits(digit_radix);
        }
        if radix == 16 && self.is(b'.') {
            return self.scan_hex_fraction_and_suffix(start, seen_digit);
        }
        if seen_digit && radix == 16 && (self.is(b'p') || self.is(b'P')) {
            return self.scan_hex_exponent_and_suffix(start);
        }
        if permit_fp && self.is(b'.') {
            self.pos += 1;
            return self.scan_fraction_and_suffix(start);
        }
        if permit_fp
            && matches!(self.peek(), b'e' | b'E' | b'f' | b'F' | b'd' | b'D')
            && !self.at_end()
        {
            return self.scan_fraction_and_suffix(start);
        }
        if !seen_digit {
            match radix {
                2 => self.error(start, self.pos, messages::INVALID_BINARY_NUMBER),
                16 => self.error(start, self.pos, messages::INVALID_HEX_NUMBER),
                _ => {}
            }
        }
        if self.accept(b'l') || self.accept(b'L') {
            LONG_LITERAL
        } else {
            INT_LITERAL
        }
    }

    fn scan_fraction(&mut self, start: usize) {
        self.skip_illegal_underscores();
        if self.digit(10) {
            self.scan_digits(10);
        }
        if self.accept(b'e') || self.accept(b'E') {
            self.skip_illegal_underscores();
            if !self.accept(b'+') {
                self.accept(b'-');
            }
            self.skip_illegal_underscores();
            if self.digit(10) {
                self.scan_digits(10);
                return;
            }
            self.error(start, self.pos, messages::MALFORMED_FP_LIT);
        }
    }

    fn scan_fraction_and_suffix(&mut self, start: usize) -> SyntaxKind {
        self.scan_fraction(start);
        if self.accept(b'f') || self.accept(b'F') {
            FLOAT_LITERAL
        } else {
            if !self.accept(b'd') {
                self.accept(b'D');
            }
            DOUBLE_LITERAL
        }
    }

    fn scan_hex_fraction_and_suffix(&mut self, start: usize, mut seen_digit: bool) -> SyntaxKind {
        self.pos += 1;
        self.skip_illegal_underscores();
        if self.digit(16) {
            seen_digit = true;
            self.scan_digits(16);
        }
        if !seen_digit {
            self.error(start, self.pos, messages::INVALID_HEX_NUMBER);
            return ERROR_TOKEN;
        }
        self.scan_hex_exponent_and_suffix(start)
    }

    fn scan_hex_exponent_and_suffix(&mut self, start: usize) -> SyntaxKind {
        if self.accept(b'p') || self.accept(b'P') {
            self.skip_illegal_underscores();
            if !self.accept(b'+') {
                self.accept(b'-');
            }
            self.skip_illegal_underscores();
            if self.digit(10) {
                self.scan_digits(10);
            } else {
                self.error(start, self.pos, messages::MALFORMED_FP_LIT);
            }
        } else {
            self.error(start, self.pos, messages::MALFORMED_FP_LIT);
        }
        if self.accept(b'f') || self.accept(b'F') {
            FLOAT_LITERAL
        } else {
            if !self.accept(b'd') {
                self.accept(b'D');
            }
            DOUBLE_LITERAL
        }
    }

    fn slash(&mut self, start: usize) -> SyntaxKind {
        self.pos += 1;
        if self.accept(b'/') {
            let doc = self.is(b'/');
            while !self.at_end() && !matches!(self.bytes[self.pos], b'\n' | b'\r') {
                self.pos += 1;
            }
            return if doc { DOC_LINE_COMMENT } else { LINE_COMMENT };
        }
        if self.accept(b'*') {
            let doc = self.accept(b'*');
            let empty = doc && self.is(b'/');
            if !empty {
                while !self.at_end() {
                    if self.accept(b'*') {
                        if self.is(b'/') {
                            break;
                        }
                    } else {
                        self.pos += 1;
                    }
                }
            }
            if !self.accept(b'/') {
                self.error(start, start + 2, messages::UNCLOSED_COMMENT);
            }
            return if doc { DOC_COMMENT } else { BLOCK_COMMENT };
        }
        if self.accept(b'=') { SLASHEQ } else { SLASH }
    }

    fn is_eoln(&self) -> bool {
        matches!(self.peek(), b'\n' | b'\r') && !self.at_end()
    }

    fn skip_line_terminator(&mut self) {
        self.accept(b'\r');
        self.accept(b'\n');
    }

    fn scan_lit_char(&mut self, lit_start: usize, is_string: bool, is_text_block: bool) {
        if self.accept(b'\\') {
            match self.peek() {
                b'0'..=b'7' if !self.at_end() => {
                    let lead = self.bytes[self.pos];
                    self.pos += 1;
                    if matches!(self.peek(), b'0'..=b'7') && !self.at_end() {
                        self.pos += 1;
                        if lead <= b'3' && matches!(self.peek(), b'0'..=b'7') && !self.at_end() {
                            self.pos += 1;
                        }
                    }
                }
                b'b' | b't' | b'n' | b'f' | b'r' | b'\'' | b'"' | b'\\' | b's'
                    if !self.at_end() =>
                {
                    self.pos += 1;
                }
                b'\n' | b'\r' if is_text_block && !self.at_end() => {
                    self.skip_line_terminator();
                }
                _ => {
                    let p = self.pos;
                    let end = if self.at_end() {
                        p
                    } else {
                        p + self.current_char().len_utf8()
                    };
                    self.error(p, end, messages::ILLEGAL_ESC_CHAR);
                }
            }
        } else {
            let c = self.current_char();
            if !is_string && (c as u32) > 0xFFFF {
                self.error(
                    lit_start,
                    self.pos + c.len_utf8(),
                    messages::CHAR_LITERAL_MULTIPLE_SURROGATES,
                );
            }
            self.pos += c.len_utf8();
        }
    }

    fn char_literal(&mut self, start: usize) -> SyntaxKind {
        self.pos += 1;
        self.failed = false;
        if self.accept(b'\'') {
            self.error(start, self.pos, messages::EMPTY_CHAR_LIT);
            return CHAR_LITERAL;
        }
        if self.is_eoln() {
            self.error(start, self.pos, messages::ILLEGAL_LINE_END_IN_CHAR_LIT);
        }
        if self.at_end() {
            self.error(start, self.pos, messages::UNCLOSED_CHAR_LIT);
            return CHAR_LITERAL;
        }
        self.scan_lit_char(start, false, false);
        if self.failed {
            while !self.at_end() && !self.is(b'\'') {
                if self.is(b'\\') {
                    self.pos += 1;
                }
                if !self.at_end() {
                    self.pos += self.current_char().len_utf8();
                }
            }
            self.accept(b'\'');
        } else if !self.accept(b'\'') {
            self.error(start, self.pos, messages::UNCLOSED_CHAR_LIT);
        }
        CHAR_LITERAL
    }

    fn string(&mut self, start: usize) -> SyntaxKind {
        if self.peek_at(1) == b'"' && self.peek_at(2) == b'"' {
            return self.text_block(start);
        }
        self.pos += 1;
        while !self.at_end() {
            if self.accept(b'"') {
                return STRING_LITERAL;
            }
            if self.is_eoln() {
                break;
            }
            if self.embedded_start(start, false) {
                return TEMPLATE_BEGIN;
            }
            self.scan_lit_char(start, true, false);
        }
        self.error(start, start + 1, messages::UNCLOSED_STR_LIT);
        STRING_LITERAL
    }

    fn text_block(&mut self, start: usize) -> SyntaxKind {
        self.pos += 3;
        while matches!(self.peek(), b' ' | b'\t' | 0x0C) && !self.at_end() {
            self.pos += 1;
        }
        if self.is_eoln() {
            self.skip_line_terminator();
        } else {
            let p = self.pos;
            self.error(p, p, messages::ILLEGAL_TEXT_BLOCK_OPEN);
            return TEXT_BLOCK;
        }
        let mut first_eoln = None;
        while !self.at_end() {
            if self.bytes[self.pos..].starts_with(b"\"\"\"") {
                self.pos += 3;
                return TEXT_BLOCK;
            }
            if self.is_eoln() {
                self.skip_line_terminator();
                if first_eoln.is_none() {
                    first_eoln = Some(self.pos);
                }
            } else if self.embedded_start(start, true) {
                return TEMPLATE_BEGIN;
            } else {
                self.scan_lit_char(start, true, true);
            }
        }
        self.error(start, start + 3, messages::UNCLOSED_TEXT_BLOCK);
        if let Some(p) = first_eoln {
            self.pos = p;
        }
        TEXT_BLOCK
    }
}

impl Lexer<'_> {
    fn embedded_start(&mut self, start: usize, text_block: bool) -> bool {
        if !self.templates || !self.is(b'\\') || self.peek_at(1) != b'{' {
            return false;
        }
        self.pos += 2;
        self.frames.push(TemplateFrame {
            start,
            text_block,
            depth: 0,
        });
        true
    }

    fn template_rest(&mut self) -> SyntaxKind {
        let Some(frame) = self.frames.last().copied() else {
            return R_BRACE;
        };
        while !self.at_end() {
            if frame.text_block {
                if self.bytes[self.pos..].starts_with(b"\"\"\"") {
                    self.pos += 3;
                    self.frames.pop();
                    return TEMPLATE_END;
                }
                if self.is_eoln() {
                    self.skip_line_terminator();
                    continue;
                }
            } else {
                if self.accept(b'"') {
                    self.frames.pop();
                    return TEMPLATE_END;
                }
                if self.is_eoln() {
                    break;
                }
            }
            if self.is(b'\\') && self.peek_at(1) == b'{' {
                self.pos += 2;
                return TEMPLATE_MID;
            }
            self.scan_lit_char(frame.start, true, frame.text_block);
        }
        self.frames.pop();
        self.template_error(frame);
        TEMPLATE_END
    }

    fn template_error(&mut self, frame: TemplateFrame) {
        let key = if frame.text_block {
            messages::TEXT_BLOCK_TEMPLATE_NOT_WELL_FORMED
        } else {
            messages::STRING_TEMPLATE_NOT_WELL_FORMED
        };
        self.error(frame.start, frame.start + 1, key);
    }
}

fn illegal_char_arg(c: char) -> String {
    let v = c as u32;
    if v > 0xFFFF {
        let mut buf = [0u16; 2];
        let units = c.encode_utf16(&mut buf);
        format!("\\u{:04x}\\u{:04x}", units[0], units[1])
    } else if 32 < v && v < 127 {
        c.to_string()
    } else {
        format!("\\u{:04x}", v)
    }
}
