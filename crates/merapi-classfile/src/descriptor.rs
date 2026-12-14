use std::fmt;

use crate::error::{Error, ErrorKind, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BaseType {
    Byte,
    Char,
    Double,
    Float,
    Int,
    Long,
    Short,
    Boolean,
}

impl BaseType {
    pub fn from_char(c: u8) -> Option<BaseType> {
        Some(match c {
            b'B' => BaseType::Byte,
            b'C' => BaseType::Char,
            b'D' => BaseType::Double,
            b'F' => BaseType::Float,
            b'I' => BaseType::Int,
            b'J' => BaseType::Long,
            b'S' => BaseType::Short,
            b'Z' => BaseType::Boolean,
            _ => return None,
        })
    }

    pub fn char(self) -> char {
        match self {
            BaseType::Byte => 'B',
            BaseType::Char => 'C',
            BaseType::Double => 'D',
            BaseType::Float => 'F',
            BaseType::Int => 'I',
            BaseType::Long => 'J',
            BaseType::Short => 'S',
            BaseType::Boolean => 'Z',
        }
    }

    pub fn slot_size(self) -> u8 {
        match self {
            BaseType::Double | BaseType::Long => 2,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElementType<'a> {
    Base(BaseType),
    Object(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FieldType<'a> {
    pub dimensions: u8,
    pub element: ElementType<'a>,
}

pub type ReturnType<'a> = Option<FieldType<'a>>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MethodDescriptor<'a> {
    pub parameters: Vec<FieldType<'a>>,
    pub return_type: ReturnType<'a>,
}

pub(crate) fn is_valid_class_name(name: &str, allow_array: bool) -> bool {
    if allow_array && name.starts_with('[') {
        return FieldType::parse(name).is_ok_and(|t| t.dimensions > 0);
    }
    !name.is_empty()
        && name
            .split('/')
            .all(|seg| !seg.is_empty() && !seg.contains(['.', ';', '[']))
}

fn bad(at: usize) -> Error {
    Error::new(ErrorKind::BadDescriptor, at)
}

impl<'a> FieldType<'a> {
    pub fn parse(s: &'a str) -> Result<FieldType<'a>> {
        let (t, rest) = Self::parse_prefix(s, 0)?;
        if rest != s.len() {
            return Err(bad(rest));
        }
        Ok(t)
    }

    pub(crate) fn parse_prefix(s: &'a str, at: usize) -> Result<(FieldType<'a>, usize)> {
        let b = s.as_bytes();
        let mut i = at;
        let mut dims = 0usize;
        while b.get(i) == Some(&b'[') {
            dims += 1;
            i += 1;
        }
        if dims > 255 {
            return Err(bad(at));
        }
        let c = *b.get(i).ok_or_else(|| bad(i))?;
        let (element, end) = if c == b'L' {
            let start = i + 1;
            let semi = s[start..].find(';').ok_or_else(|| bad(i))? + start;
            let name = &s[start..semi];
            if !is_valid_class_name(name, false) {
                return Err(bad(start));
            }
            (ElementType::Object(name), semi + 1)
        } else {
            (
                ElementType::Base(BaseType::from_char(c).ok_or_else(|| bad(i))?),
                i + 1,
            )
        };
        Ok((
            FieldType {
                dimensions: dims as u8,
                element,
            },
            end,
        ))
    }

    pub fn slot_size(&self) -> u8 {
        match (self.dimensions, self.element) {
            (0, ElementType::Base(b)) => b.slot_size(),
            _ => 1,
        }
    }

    pub fn is_reference(&self) -> bool {
        self.dimensions > 0 || matches!(self.element, ElementType::Object(_))
    }
}

impl fmt::Display for FieldType<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for _ in 0..self.dimensions {
            f.write_str("[")?;
        }
        match self.element {
            ElementType::Base(b) => write!(f, "{}", b.char()),
            ElementType::Object(n) => write!(f, "L{n};"),
        }
    }
}

impl<'a> MethodDescriptor<'a> {
    pub fn parse(s: &'a str) -> Result<MethodDescriptor<'a>> {
        let b = s.as_bytes();
        if b.first() != Some(&b'(') {
            return Err(bad(0));
        }
        let mut i = 1;
        let mut parameters = Vec::new();
        let mut slots = 0usize;
        loop {
            match b.get(i) {
                Some(b')') => break,
                Some(_) => {
                    let (t, end) = FieldType::parse_prefix(s, i)?;
                    slots += t.slot_size() as usize;
                    parameters.push(t);
                    i = end;
                }
                None => return Err(bad(i)),
            }
        }
        if slots > 255 {
            return Err(bad(i));
        }
        i += 1;
        let return_type = if b.get(i) == Some(&b'V') {
            i += 1;
            None
        } else {
            let (t, end) = FieldType::parse_prefix(s, i)?;
            i = end;
            Some(t)
        };
        if i != b.len() {
            return Err(bad(i));
        }
        Ok(MethodDescriptor {
            parameters,
            return_type,
        })
    }

    pub fn parameter_slots(&self) -> u16 {
        self.parameters.iter().map(|p| p.slot_size() as u16).sum()
    }

    pub fn return_slots(&self) -> u8 {
        self.return_type.map_or(0, |t| t.slot_size())
    }
}

impl fmt::Display for MethodDescriptor<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(")?;
        for p in &self.parameters {
            write!(f, "{p}")?;
        }
        f.write_str(")")?;
        match &self.return_type {
            Some(t) => write!(f, "{t}"),
            None => f.write_str("V"),
        }
    }
}

pub(crate) fn descriptor_slots(desc: &[u8]) -> Option<(u16, u8)> {
    match ascii_descriptor_slots(desc) {
        Ok(v) => v,
        Err(()) => non_ascii_descriptor_slots(desc),
    }
}

fn ascii_descriptor_slots(b: &[u8]) -> std::result::Result<Option<(u16, u8)>, ()> {
    if b.first() != Some(&b'(') {
        let Some((size, end)) = ascii_field_slots(b, 0)? else {
            return Ok(None);
        };
        return Ok((end == b.len()).then_some((0, size)));
    }
    let mut i = 1;
    let mut slots = 0usize;
    loop {
        match b.get(i) {
            Some(b')') => break,
            Some(_) => {
                let Some((size, end)) = ascii_field_slots(b, i)? else {
                    return Ok(None);
                };
                slots += size as usize;
                if slots > 255 {
                    return Ok(None);
                }
                i = end;
            }
            None => return Ok(None),
        }
    }
    i += 1;
    let ret = if b.get(i) == Some(&b'V') {
        i += 1;
        0
    } else {
        let Some((size, end)) = ascii_field_slots(b, i)? else {
            return Ok(None);
        };
        i = end;
        size
    };
    Ok((i == b.len()).then_some((slots as u16, ret)))
}

fn ascii_field_slots(b: &[u8], at: usize) -> std::result::Result<Option<(u8, usize)>, ()> {
    let mut i = at;
    while b.get(i) == Some(&b'[') {
        i += 1;
    }
    let dims = i - at;
    if dims > 255 {
        return Ok(None);
    }
    let Some(&c) = b.get(i) else {
        return Ok(None);
    };
    if c == b'L' {
        let start = i + 1;
        let mut semi = start;
        let mut segment_empty = true;
        loop {
            let Some(&x) = b.get(semi) else {
                return Ok(None);
            };
            match x {
                b';' => break,
                b'/' => {
                    if segment_empty {
                        return Ok(None);
                    }
                    segment_empty = true;
                }
                b'.' | b'[' | 0 => return Ok(None),
                0x80.. => return Err(()),
                _ => segment_empty = false,
            }
            semi += 1;
        }
        if segment_empty {
            return Ok(None);
        }
        return Ok(Some((1, semi + 1)));
    }
    let size = match c {
        b'J' | b'D' => 2,
        b'B' | b'C' | b'F' | b'I' | b'S' | b'Z' => 1,
        _ => return Ok(None),
    };
    Ok(Some((if dims == 0 { size } else { 1 }, i + 1)))
}

fn non_ascii_descriptor_slots(desc: &[u8]) -> Option<(u16, u8)> {
    let s = crate::mutf8::JavaStr::from_bytes(desc).to_str()?;
    let b = s.as_bytes();
    if b.first() != Some(&b'(') {
        let (size, end) = field_slots(b, 0)?;
        return (end == b.len()).then_some((0, size));
    }
    let mut i = 1;
    let mut slots = 0usize;
    loop {
        match b.get(i) {
            Some(b')') => break,
            Some(_) => {
                let (size, end) = field_slots(b, i)?;
                slots += size as usize;
                i = end;
            }
            None => return None,
        }
    }
    if slots > 255 {
        return None;
    }
    i += 1;
    let ret = if b.get(i) == Some(&b'V') {
        i += 1;
        0
    } else {
        let (size, end) = field_slots(b, i)?;
        i = end;
        size
    };
    (i == b.len()).then_some((slots as u16, ret))
}

fn field_slots(b: &[u8], at: usize) -> Option<(u8, usize)> {
    let mut i = at;
    while b.get(i) == Some(&b'[') {
        i += 1;
    }
    let dims = i - at;
    if dims > 255 {
        return None;
    }
    let c = *b.get(i)?;
    if c == b'L' {
        let start = i + 1;
        let semi = start + b[start..].iter().position(|&x| x == b';')?;
        let name = &b[start..semi];
        let valid = !name.is_empty()
            && name
                .split(|&x| x == b'/')
                .all(|seg| !seg.is_empty() && !seg.iter().any(|&x| matches!(x, b'.' | b'[')));
        return valid.then_some((1, semi + 1));
    }
    let base = BaseType::from_char(c)?;
    Some((if dims == 0 { base.slot_size() } else { 1 }, i + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_descriptors() {
        let m = MethodDescriptor::parse("(I[[Ljava/lang/String;JD)V").unwrap();
        assert_eq!(m.parameters.len(), 4);
        assert_eq!(m.parameter_slots(), 6);
        assert_eq!(m.return_type, None);
        assert_eq!(m.to_string(), "(I[[Ljava/lang/String;JD)V");
        let f = FieldType::parse("[[I").unwrap();
        assert_eq!(f.dimensions, 2);
        assert_eq!(f.slot_size(), 1);
        assert_eq!(descriptor_slots(b"(JLjava/lang/Object;)D"), Some((3, 2)));
        assert_eq!(descriptor_slots(b"J"), Some((0, 2)));
    }

    #[test]
    fn rejects_malformed() {
        for bad in [
            "",
            "L;",
            "Ljava/lang/String",
            "[",
            "X",
            "II",
            "L/a;",
            "La//b;",
            "La.b;",
        ] {
            assert!(FieldType::parse(bad).is_err(), "{bad}");
        }
        for bad in ["", "I", "(I", "()", "(V)V", "()VV", "(I)X", "()[V"] {
            assert!(MethodDescriptor::parse(bad).is_err(), "{bad}");
        }
        let deep = "[".repeat(256) + "I";
        assert!(FieldType::parse(&deep).is_err());
    }

    #[test]
    fn slots_agree_with_the_parsers() {
        let deep = "[".repeat(255) + "I";
        let deeper = "[".repeat(256) + "I";
        let wide = format!("({})V", "J".repeat(128));
        let wider = format!("({})V", "J".repeat(127) + "I");
        for d in [
            "",
            "I",
            "J",
            "D",
            "V",
            "[J",
            "[[D",
            "L;",
            "Ljava/lang/String",
            "Ljava/lang/String;",
            "Ljava/lang/String;I",
            "[",
            "X",
            "II",
            "L/a;",
            "La//b;",
            "La.b;",
            "La[b;",
            "La/b/;",
            "LCaf\u{e9};",
            "(",
            "(I",
            "()",
            "()V",
            "()VV",
            "(V)V",
            "(I)X",
            "()[V",
            "(JLjava/lang/Object;)D",
            "([[Ljava/lang/String;JD)J",
            "(La.b;)V",
            "(L;)V",
            "(I)Ljava/util/List;",
            "(I)Ljava/util/List",
            deep.as_str(),
            deeper.as_str(),
            wide.as_str(),
            wider.as_str(),
        ] {
            let expected = if d.starts_with('(') {
                MethodDescriptor::parse(d)
                    .ok()
                    .map(|m| (m.parameter_slots(), m.return_slots()))
            } else {
                FieldType::parse(d).ok().map(|t| (0, t.slot_size()))
            };
            assert_eq!(descriptor_slots(d.as_bytes()), expected, "{d}");
        }
    }
}
