use std::borrow::Cow;

use crate::unicode::{decode_unicode_escapes, decode_unicode_escapes_utf16, is_java_whitespace};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IntLiteralError {
    TooLarge,
    IllegalDigit { radix: u32, offset: usize },
    Malformed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatLiteralError {
    TooLarge,
    TooSmall,
    Malformed,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IntDigits {
    pub radix: u32,
    pub digits: String,
    pub digit_offsets: Vec<usize>,
}

pub fn int_literal_digits(text: &str) -> IntDigits {
    let text = decode_unicode_escapes(text);
    let bytes = text.as_bytes();
    let mut end = bytes.len();
    if end > 0 && matches!(bytes[end - 1], b'l' | b'L') {
        end -= 1;
    }
    let (radix, start) = if end >= 2 && bytes[0] == b'0' && matches!(bytes[1], b'x' | b'X') {
        (16, 2)
    } else if end >= 2 && bytes[0] == b'0' && matches!(bytes[1], b'b' | b'B') {
        (2, 2)
    } else if end >= 2 && bytes[0] == b'0' {
        (8, 0)
    } else {
        (10, 0)
    };
    let mut digits = String::with_capacity(end - start);
    let mut digit_offsets = Vec::with_capacity(end - start);
    for (i, &b) in bytes[start..end].iter().enumerate() {
        if b != b'_' {
            digits.push(b as char);
            digit_offsets.push(start + i);
        }
    }
    IntDigits {
        radix,
        digits,
        digit_offsets,
    }
}

fn integral_value(text: &str, negated: bool, bits: u32) -> Result<u64, IntLiteralError> {
    let decoded = decode_unicode_escapes(text);
    let bytes = decoded.as_bytes();
    let mut end = bytes.len();
    if end > 0 && matches!(bytes[end - 1], b'l' | b'L') {
        end -= 1;
    }
    let (radix, start) = if end >= 2 && bytes[0] == b'0' && matches!(bytes[1], b'x' | b'X') {
        (16, 2)
    } else if end >= 2 && bytes[0] == b'0' && matches!(bytes[1], b'b' | b'B') {
        (2, 2)
    } else if end >= 2 && bytes[0] == b'0' {
        (8, 0)
    } else {
        (10, 0)
    };
    let unsigned_max: u128 = (1u128 << bits) - 1;
    let signed_max: u128 = (1u128 << (bits - 1)) - 1;
    let mut value: u128 = 0;
    let mut overflow = false;
    let mut any = false;
    for (i, &b) in bytes[start..end].iter().enumerate() {
        if b == b'_' {
            continue;
        }
        any = true;
        let Some(d) = (b as char).to_digit(radix) else {
            if radix == 2 || radix == 8 {
                return Err(IntLiteralError::IllegalDigit {
                    radix,
                    offset: start + i,
                });
            }
            return Err(IntLiteralError::Malformed);
        };
        if !overflow {
            value = value * radix as u128 + d as u128;
            if value > unsigned_max {
                overflow = true;
            }
        }
    }
    if !any {
        return Err(IntLiteralError::Malformed);
    }
    if overflow {
        return Err(IntLiteralError::TooLarge);
    }
    if radix == 10 {
        let limit = if negated { signed_max + 1 } else { signed_max };
        if value > limit {
            return Err(IntLiteralError::TooLarge);
        }
    }
    Ok(value as u64)
}

pub fn int_literal_value(text: &str, negated: bool) -> Result<i32, IntLiteralError> {
    integral_value(text, negated, 32).map(|v| v as u32 as i32)
}

pub fn long_literal_value(text: &str, negated: bool) -> Result<i64, IntLiteralError> {
    integral_value(text, negated, 64).map(|v| v as i64)
}

fn float_body(text: &str) -> (Cow<'_, str>, bool) {
    if !text.as_bytes().contains(&b'_') && !crate::unicode::has_unicode_escape(text) {
        let bytes = text.as_bytes();
        let mut end = bytes.len();
        if end > 0 && matches!(bytes[end - 1], b'f' | b'F' | b'd' | b'D') {
            end -= 1;
        }
        let body = &text[..end];
        return (Cow::Borrowed(body), is_hex_prefix(body));
    }
    let decoded = decode_unicode_escapes(text);
    let mut s: String = decoded.chars().filter(|&c| c != '_').collect();
    if matches!(s.as_bytes().last(), Some(b'f' | b'F' | b'd' | b'D')) {
        s.pop();
    }
    let hex = is_hex_prefix(&s);
    (Cow::Owned(s), hex)
}

fn is_hex_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0] == b'0' && matches!(b[1], b'x' | b'X')
}

fn is_zero(s: &str) -> bool {
    let cs = s.as_bytes();
    let base = if cs.len() > 1 && (cs[1] == b'x' || cs[1] == b'X') {
        16
    } else {
        10
    };
    let mut i = if base == 16 { 2 } else { 0 };
    while i < cs.len() && (cs[i] == b'0' || cs[i] == b'.') {
        i += 1;
    }
    !(i < cs.len() && (cs[i] as char).to_digit(base).is_some_and(|d| d > 0))
}

struct HexFloat {
    mantissa: u64,
    sticky: bool,
    exp2: i64,
}

fn parse_hex_float(s: &str) -> Option<HexFloat> {
    let b = s.as_bytes();
    let mut i = 2;
    let mut mantissa: u64 = 0;
    let mut sticky = false;
    let mut exp_adjust: i64 = 0;
    let mut seen_point = false;
    let mut any_digit = false;
    while i < b.len() {
        let c = b[i];
        if c == b'.' {
            if seen_point {
                return None;
            }
            seen_point = true;
            i += 1;
            continue;
        }
        let Some(d) = (c as char).to_digit(16) else {
            break;
        };
        any_digit = true;
        if mantissa >> 60 == 0 {
            mantissa = (mantissa << 4) | d as u64;
            if seen_point {
                exp_adjust -= 4;
            }
        } else {
            if d != 0 {
                sticky = true;
            }
            if !seen_point {
                exp_adjust += 4;
            }
        }
        i += 1;
    }
    if !any_digit || i >= b.len() || !matches!(b[i], b'p' | b'P') {
        return None;
    }
    i += 1;
    let mut negative = false;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        negative = b[i] == b'-';
        i += 1;
    }
    if i >= b.len() {
        return None;
    }
    let mut exp: i64 = 0;
    while i < b.len() {
        let d = (b[i] as char).to_digit(10)? as i64;
        exp = (exp * 10 + d).min(1 << 40);
        i += 1;
    }
    if negative {
        exp = -exp;
    }
    Some(HexFloat {
        mantissa,
        sticky,
        exp2: exp + exp_adjust,
    })
}

fn hex_float_bits(h: &HexFloat, precision: i64, emin: i64, emax: i64) -> u64 {
    let m = h.mantissa;
    if m == 0 {
        return 0;
    }
    let n = 64 - m.leading_zeros() as i64;
    let mut e = h.exp2 + n - 1;
    let keep = if e >= emin {
        precision
    } else {
        precision - (emin - e)
    };
    let shift = n - keep;
    let mut r: u128;
    if shift <= 0 {
        r = (m as u128) << (-shift);
    } else if shift > 64 {
        r = 0;
    } else {
        let mm = m as u128;
        r = mm >> shift;
        let rem = mm & ((1u128 << shift) - 1);
        let half = 1u128 << (shift - 1);
        if rem > half || (rem == half && (h.sticky || r & 1 == 1)) {
            r += 1;
        }
    }
    let frac_bits = precision - 1;
    let inf = ((2 * emax + 1) as u64) << frac_bits;
    if keep == precision {
        if r >= (1u128 << precision) {
            r >>= 1;
            e += 1;
        }
        if e > emax {
            return inf;
        }
        (((e + emax) as u64) << frac_bits) | (r as u64 & ((1u64 << frac_bits) - 1))
    } else {
        r as u64
    }
}

pub fn double_literal_value(text: &str) -> Result<f64, FloatLiteralError> {
    let (s, hex) = float_body(text);
    let value = if hex {
        let h = parse_hex_float(&s).ok_or(FloatLiteralError::Malformed)?;
        f64::from_bits(hex_float_bits(&h, 53, -1022, 1023))
    } else {
        s.parse::<f64>().map_err(|_| FloatLiteralError::Malformed)?
    };
    check_float(value == 0.0, value.is_infinite(), s.as_ref()).map(|_| value)
}

pub fn float_literal_value(text: &str) -> Result<f32, FloatLiteralError> {
    let (s, hex) = float_body(text);
    let value = if hex {
        let h = parse_hex_float(&s).ok_or(FloatLiteralError::Malformed)?;
        f32::from_bits(hex_float_bits(&h, 24, -126, 127) as u32)
    } else {
        s.parse::<f32>().map_err(|_| FloatLiteralError::Malformed)?
    };
    check_float(value == 0.0, value.is_infinite(), s.as_ref()).map(|_| value)
}

fn check_float(zero: bool, infinite: bool, s: &str) -> Result<(), FloatLiteralError> {
    if zero && !is_zero(s) {
        Err(FloatLiteralError::TooSmall)
    } else if infinite {
        Err(FloatLiteralError::TooLarge)
    } else {
        Ok(())
    }
}

pub fn translate_escapes(units: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        if u != b'\\' as u16 || i + 1 >= units.len() {
            out.push(u);
            i += 1;
            continue;
        }
        let next = units[i + 1];
        i += 2;
        match next {
            0x62 => out.push(0x08),
            0x74 => out.push(0x09),
            0x6E => out.push(0x0A),
            0x66 => out.push(0x0C),
            0x72 => out.push(0x0D),
            0x73 => out.push(0x20),
            0x22 | 0x27 | 0x5C => out.push(next),
            0x30..=0x37 => {
                let lead = next;
                let mut code = (next - 0x30) as u32;
                let limit = if lead <= 0x33 { 2 } else { 1 };
                let mut count = 0;
                while count < limit && i < units.len() && (0x30..=0x37).contains(&units[i]) {
                    code = code * 8 + (units[i] - 0x30) as u32;
                    i += 1;
                    count += 1;
                }
                out.push(code as u16);
            }
            0x0A => {}
            0x0D => {
                if i < units.len() && units[i] == 0x0A {
                    i += 1;
                }
            }
            _ => {
                out.push(u);
                out.push(next);
            }
        }
    }
    out
}

pub fn char_literal_value(text: &str) -> Option<u16> {
    if !text.as_bytes().contains(&b'\\') {
        let bytes = text.as_bytes();
        if bytes.len() < 2 || bytes[0] != b'\'' || bytes[bytes.len() - 1] != b'\'' {
            return None;
        }
        let body = &text[1..text.len() - 1];
        let mut chars = body.chars();
        let c = chars.next()?;
        if chars.next().is_some() || c.len_utf16() != 1 {
            return None;
        }
        return Some(c as u16);
    }
    let mut units = decode_unicode_escapes_utf16(text);
    if units.len() < 3 || units[0] != b'\'' as u16 || *units.last()? != b'\'' as u16 {
        return None;
    }
    let end = units.len() - 1;
    let len = translate_escapes_in_place(&mut units, 1, end);
    if len == 1 { Some(units[0]) } else { None }
}

pub fn string_literal_value(text: &str) -> Vec<u16> {
    if !text.as_bytes().contains(&b'\\') {
        let bytes = text.as_bytes();
        let mut start = 0;
        let mut end = bytes.len();
        if start < end && bytes[start] == b'"' {
            start += 1;
        }
        if end > start && bytes[end - 1] == b'"' {
            end -= 1;
        }
        let body = &text[start..end];
        let mut out = Vec::with_capacity(body.len());
        if body.is_ascii() {
            out.extend(body.bytes().map(u16::from));
        } else {
            for c in body.chars() {
                let mut buf = [0u16; 2];
                out.extend_from_slice(c.encode_utf16(&mut buf));
            }
        }
        return out;
    }
    let mut units = decode_unicode_escapes_utf16(text);
    let mut start = 0;
    let mut end = units.len();
    if start < end && units[start] == b'"' as u16 {
        start += 1;
    }
    if end > start && units[end - 1] == b'"' as u16 && !ends_with_escaped_quote(&units[start..end])
    {
        end -= 1;
    }
    let len = translate_escapes_in_place(&mut units, start, end);
    units.truncate(len);
    units
}

fn translate_escapes_in_place(units: &mut [u16], start: usize, end: usize) -> usize {
    let mut i = start;
    let mut out = 0usize;
    while i < end {
        let u = units[i];
        if u != b'\\' as u16 || i + 1 >= end {
            units[out] = u;
            out += 1;
            i += 1;
            continue;
        }
        let next = units[i + 1];
        i += 2;
        match next {
            0x62 => {
                units[out] = 0x08;
                out += 1;
            }
            0x74 => {
                units[out] = 0x09;
                out += 1;
            }
            0x6E => {
                units[out] = 0x0A;
                out += 1;
            }
            0x66 => {
                units[out] = 0x0C;
                out += 1;
            }
            0x72 => {
                units[out] = 0x0D;
                out += 1;
            }
            0x73 => {
                units[out] = 0x20;
                out += 1;
            }
            0x22 | 0x27 | 0x5C => {
                units[out] = next;
                out += 1;
            }
            0x30..=0x37 => {
                let lead = next;
                let mut code = (next - 0x30) as u32;
                let limit = if lead <= 0x33 { 2 } else { 1 };
                let mut count = 0;
                while count < limit && i < end && (0x30..=0x37).contains(&units[i]) {
                    code = code * 8 + (units[i] - 0x30) as u32;
                    i += 1;
                    count += 1;
                }
                units[out] = code as u16;
                out += 1;
            }
            0x0A => {}
            0x0D => {
                if i < end && units[i] == 0x0A {
                    i += 1;
                }
            }
            _ => {
                units[out] = u;
                out += 1;
                units[out] = next;
                out += 1;
            }
        }
    }
    out
}

fn ends_with_escaped_quote(body: &[u16]) -> bool {
    let mut backslashes = 0;
    let mut i = body.len() - 1;
    while i > 0 && body[i - 1] == b'\\' as u16 {
        backslashes += 1;
        i -= 1;
    }
    backslashes % 2 == 1
}

pub fn text_block_value(text: &str) -> Vec<u16> {
    let units = decode_unicode_escapes_utf16(text);
    let mut i = 0;
    if units.len() >= 3 && units[..3] == [0x22, 0x22, 0x22] {
        i = 3;
    }
    while i < units.len() && matches!(units[i], 0x20 | 0x09 | 0x0C) {
        i += 1;
    }
    if i < units.len() && units[i] == 0x0D {
        i += 1;
    }
    if i < units.len() && units[i] == 0x0A {
        i += 1;
    }
    let mut end = units.len();
    if end >= i + 3 && units[end - 3..end] == [0x22, 0x22, 0x22] {
        end -= 3;
    }
    let mut content = Vec::with_capacity(end - i);
    let mut j = i;
    while j < end {
        let u = units[j];
        if u == 0x0D {
            content.push(0x0A);
            if j + 1 < end && units[j + 1] == 0x0A {
                j += 1;
            }
        } else {
            content.push(u);
        }
        j += 1;
    }
    translate_escapes(&strip_indent(&content))
}

fn text_block_open_end(units: &[u16]) -> usize {
    let mut i = 0;
    if units.len() >= 3 && units[..3] == [0x22, 0x22, 0x22] {
        i = 3;
    }
    while i < units.len() && matches!(units[i], 0x20 | 0x09 | 0x0C) {
        i += 1;
    }
    if i < units.len() && units[i] == 0x0D {
        i += 1;
    }
    if i < units.len() && units[i] == 0x0A {
        i += 1;
    }
    i
}

fn normalize_line_ends(units: &[u16]) -> Vec<u16> {
    let mut content = Vec::with_capacity(units.len());
    let mut j = 0;
    while j < units.len() {
        let u = units[j];
        if u == 0x0D {
            content.push(0x0A);
            if j + 1 < units.len() && units[j + 1] == 0x0A {
                j += 1;
            }
        } else {
            content.push(u);
        }
        j += 1;
    }
    content
}

pub fn template_fragments(texts: &[&str]) -> Vec<Vec<u16>> {
    let Some(first) = texts.first() else {
        return Vec::new();
    };
    if texts.len() == 1 {
        let value = if first.starts_with("\"\"\"") {
            text_block_value(first)
        } else {
            string_literal_value(first)
        };
        return vec![value];
    }
    let decoded: Vec<Vec<u16>> = texts
        .iter()
        .map(|t| decode_unicode_escapes_utf16(t))
        .collect();
    let text_block = decoded[0].starts_with(&[0x22, 0x22, 0x22]);
    let mut joined: Vec<u16> = Vec::new();
    let last = decoded.len() - 1;
    for (n, units) in decoded.iter().enumerate() {
        let start = if n == 0 {
            if text_block {
                text_block_open_end(units)
            } else {
                1
            }
        } else {
            1
        };
        let end = if n == last {
            let close = if text_block { 3 } else { 1 };
            let closed = if text_block {
                units.ends_with(&[0x22, 0x22, 0x22])
            } else {
                units.last() == Some(&0x22) && !ends_with_escaped_quote(units)
            };
            if closed {
                units.len() - close
            } else {
                units.len()
            }
        } else {
            units.len().saturating_sub(2)
        };
        if n > 0 {
            joined.extend_from_slice(&[0x5C, 0x7B, 0x7D]);
        }
        joined.extend_from_slice(&units[start.min(end)..end]);
    }
    let content = if text_block {
        strip_indent(&normalize_line_ends(&joined))
    } else {
        joined
    };
    let mut fragments = Vec::new();
    let mut current = Vec::new();
    let mut i = 0;
    while i < content.len() {
        let u = content[i];
        if u != 0x5C {
            current.push(u);
            i += 1;
        } else if i + 2 < content.len() && content[i + 1] == 0x7B && content[i + 2] == 0x7D {
            fragments.push(translate_escapes(&std::mem::take(&mut current)));
            i += 3;
        } else if i + 1 < content.len() {
            current.push(u);
            current.push(content[i + 1]);
            i += 2;
        } else {
            i += 1;
        }
    }
    fragments.push(translate_escapes(&current));
    fragments
}

fn first_non_ws(line: &[u16]) -> usize {
    line.iter()
        .position(|&u| !is_java_whitespace(u))
        .unwrap_or(line.len())
}

fn last_non_ws(line: &[u16]) -> usize {
    line.iter()
        .rposition(|&u| !is_java_whitespace(u))
        .map_or(0, |p| p + 1)
}

pub fn strip_indent(s: &[u16]) -> Vec<u16> {
    if s.is_empty() {
        return Vec::new();
    }
    let last = s[s.len() - 1];
    let opt_out = last == 0x0A || last == 0x0D;
    let mut lines: Vec<&[u16]> = s.split(|&u| u == 0x0A).collect();
    if opt_out {
        lines.pop();
    }
    let outdent = if opt_out {
        0
    } else {
        let mut outdent = usize::MAX;
        for line in &lines {
            let lead = first_non_ws(line);
            if lead != line.len() {
                outdent = outdent.min(lead);
            }
        }
        if let Some(last_line) = lines.last()
            && first_non_ws(last_line) == last_line.len()
        {
            outdent = outdent.min(last_line.len());
        }
        outdent
    };
    let mut out = Vec::with_capacity(s.len());
    for (n, line) in lines.iter().enumerate() {
        if n > 0 {
            out.push(0x0A);
        }
        let first = first_non_ws(line);
        let last = last_non_ws(line);
        if first > last {
            continue;
        }
        out.extend_from_slice(&line[outdent.min(first)..last]);
    }
    if opt_out {
        out.push(0x0A);
    }
    out
}

pub fn identifier_text(text: &str) -> Cow<'_, str> {
    if text.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return Cow::Borrowed(text);
    }
    let decoded = decode_unicode_escapes(text);
    if decoded
        .chars()
        .any(|c| c == '\u{1A}' || crate::unicode::is_identifier_ignorable(c))
    {
        Cow::Owned(
            decoded
                .chars()
                .filter(|&c| c != '\u{1A}' && !crate::unicode::is_identifier_ignorable(c))
                .collect(),
        )
    } else {
        decoded
    }
}

pub fn utf16_to_string_lossy(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}
