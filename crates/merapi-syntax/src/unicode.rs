use unicode_general_category::{GeneralCategory, get_general_category};

pub fn is_java_identifier_start(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphabetic() || c == '$' || c == '_';
    }
    matches!(
        get_general_category(c),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
            | GeneralCategory::LetterNumber
            | GeneralCategory::CurrencySymbol
            | GeneralCategory::ConnectorPunctuation
    )
}

pub fn is_java_identifier_part(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric() || c == '$' || c == '_' || is_identifier_ignorable(c);
    }
    matches!(
        get_general_category(c),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
            | GeneralCategory::LetterNumber
            | GeneralCategory::CurrencySymbol
            | GeneralCategory::ConnectorPunctuation
            | GeneralCategory::DecimalNumber
            | GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
    ) || is_identifier_ignorable(c)
}

pub fn is_identifier_ignorable(c: char) -> bool {
    let v = c as u32;
    v <= 0x08
        || (0x0E..=0x1B).contains(&v)
        || (0x7F..=0x9F).contains(&v)
        || (!c.is_ascii() && get_general_category(c) == GeneralCategory::Format)
}

pub fn is_non_ascii_digit(c: char) -> bool {
    !c.is_ascii() && get_general_category(c) == GeneralCategory::DecimalNumber
}

pub fn is_java_whitespace(unit: u16) -> bool {
    matches!(
        unit,
        0x09..=0x0D
            | 0x1C..=0x20
            | 0x1680
            | 0x2000..=0x2006
            | 0x2008..=0x200A
            | 0x2028
            | 0x2029
            | 0x205F
            | 0x3000
    )
}

#[derive(Debug)]
pub struct Translated {
    pub(crate) text: String,
    pub(crate) anchors: Vec<(u32, u32)>,
    pub(crate) errors: Vec<(u32, u32)>,
}

impl Translated {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn raw_offset(&self, decoded: u32) -> u32 {
        let idx = self.anchors.partition_point(|&(d, _)| d <= decoded);
        if idx == 0 {
            decoded
        } else {
            let (d, r) = self.anchors[idx - 1];
            r + (decoded - d)
        }
    }

    pub(crate) fn decoded_offset(&self, raw: u32) -> u32 {
        let idx = self.anchors.partition_point(|&(_, r)| r <= raw);
        let end = match self.anchors.get(idx) {
            Some(&(d, _)) => d,
            None => self.text.len() as u32,
        };
        let (d, r) = idx.checked_sub(1).map_or((0, 0), |i| self.anchors[i]);
        (d + (raw - r)).min(end)
    }
}

pub(crate) fn has_unicode_escape(text: &str) -> bool {
    text.contains("\\u")
}

enum Unit {
    Char(char),
    Escape(u16, usize),
    Broken(usize),
}

struct EscapeReader<'a> {
    bytes: &'a [u8],
    text: &'a str,
    pos: usize,
    was_backslash: bool,
    was_unicode_escape: bool,
}

impl<'a> EscapeReader<'a> {
    fn next_unit(&mut self) -> Option<(usize, Unit)> {
        if self.pos >= self.bytes.len() {
            return None;
        }
        let start = self.pos;
        let b = self.bytes[start];
        if b == b'\\' && (!self.was_backslash || self.was_unicode_escape) {
            let mut idx = start + 1;
            while idx < self.bytes.len() && self.bytes[idx] == b'u' {
                idx += 1;
            }
            if idx == start + 1 {
                self.pos = start + 1;
                self.was_unicode_escape = false;
                self.was_backslash = !self.was_backslash;
                return Some((start, Unit::Char('\\')));
            }
            let mut code: i32 = 0;
            for _ in 0..4 {
                let digit = if idx < self.bytes.len() {
                    (self.bytes[idx] as char).to_digit(16).map(|d| d as i32)
                } else {
                    None
                };
                match digit {
                    Some(d) => {
                        code = (code << 4) | d;
                        idx += 1;
                    }
                    None => {
                        code = -1;
                        break;
                    }
                }
            }
            self.pos = idx;
            if code >= 0 {
                let unit = code as u16;
                self.was_unicode_escape = true;
                self.was_backslash = unit == b'\\' as u16 && !self.was_backslash;
                Some((start, Unit::Escape(unit, idx)))
            } else {
                Some((start, Unit::Broken(idx)))
            }
        } else {
            self.was_backslash = false;
            self.was_unicode_escape = false;
            let c = self.text[start..].chars().next().unwrap_or('\u{FFFD}');
            self.pos = start + c.len_utf8();
            Some((start, Unit::Char(c)))
        }
    }
}

struct TranslationOut {
    text: String,
    anchors: Vec<(u32, u32)>,
    pending_high: Option<(u16, usize)>,
}

impl TranslationOut {
    fn mark(&mut self, raw: usize) {
        self.anchors.push((self.text.len() as u32, raw as u32));
    }

    fn flush_lone_high(&mut self, resume: usize) {
        if let Some((_, start)) = self.pending_high.take() {
            self.mark(start);
            self.text.push('\u{FFFD}');
            self.mark(resume);
        }
    }

    fn escaped(&mut self, c: char, start: usize, end: usize) {
        self.mark(start);
        self.text.push(c);
        self.mark(end);
    }
}

pub fn translate(text: &str) -> Translated {
    let mut reader = EscapeReader {
        bytes: text.as_bytes(),
        text,
        pos: 0,
        was_backslash: false,
        was_unicode_escape: false,
    };
    let mut out = TranslationOut {
        text: String::with_capacity(text.len()),
        anchors: Vec::new(),
        pending_high: None,
    };
    let mut errors = Vec::new();
    loop {
        let rest = &text[reader.pos..];
        let len = rest.find('\\').unwrap_or(rest.len());
        if len != 0 {
            out.flush_lone_high(reader.pos);
            out.text.push_str(&rest[..len]);
            reader.pos += len;
            reader.was_backslash = false;
            reader.was_unicode_escape = false;
        }
        let Some((start, unit)) = reader.next_unit() else {
            break;
        };
        match unit {
            Unit::Char(c) => {
                out.flush_lone_high(start);
                out.text.push(c);
            }
            Unit::Escape(unit, _) if (0xD800..0xDC00).contains(&unit) => {
                out.flush_lone_high(start);
                out.pending_high = Some((unit, start));
            }
            Unit::Escape(unit, end)
                if (0xDC00..0xE000).contains(&unit) && out.pending_high.is_some() =>
            {
                if let Some((high, high_start)) = out.pending_high.take() {
                    let cp = 0x10000 + (((high as u32) - 0xD800) << 10) + ((unit as u32) - 0xDC00);
                    out.escaped(char::from_u32(cp).unwrap_or('\u{FFFD}'), high_start, end);
                }
            }
            Unit::Escape(unit, end) => {
                out.flush_lone_high(start);
                out.escaped(
                    char::from_u32(unit as u32).unwrap_or('\u{FFFD}'),
                    start,
                    end,
                );
            }
            Unit::Broken(end) => {
                out.flush_lone_high(start);
                errors.push((end as u32, out.text.len() as u32));
                out.mark(end);
            }
        }
    }
    out.flush_lone_high(reader.pos);
    Translated {
        text: out.text,
        anchors: out.anchors,
        errors,
    }
}

pub fn decode_unicode_escapes_utf16(text: &str) -> Vec<u16> {
    let mut reader = EscapeReader {
        bytes: text.as_bytes(),
        text,
        pos: 0,
        was_backslash: false,
        was_unicode_escape: false,
    };
    let mut out = Vec::with_capacity(text.len());
    while let Some((_, unit)) = reader.next_unit() {
        match unit {
            Unit::Char(c) => {
                let mut buf = [0u16; 2];
                out.extend_from_slice(c.encode_utf16(&mut buf));
            }
            Unit::Escape(u, _) => out.push(u),
            Unit::Broken(_) => {}
        }
    }
    out
}

pub fn decode_unicode_escapes(text: &str) -> std::borrow::Cow<'_, str> {
    if !has_unicode_escape(text) {
        return std::borrow::Cow::Borrowed(text);
    }
    std::borrow::Cow::Owned(translate(text).text)
}
