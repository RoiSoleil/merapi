use std::borrow::Cow;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JavaStr<'a>(&'a [u8]);

impl<'a> JavaStr<'a> {
    #[inline]
    pub fn from_bytes(bytes: &'a [u8]) -> JavaStr<'a> {
        JavaStr(bytes)
    }

    #[inline]
    pub fn as_bytes(&self) -> &'a [u8] {
        self.0
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn to_utf16(&self) -> Option<Vec<u16>> {
        let b = self.0;
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            if c & 0x80 == 0 {
                out.push(c as u16);
                i += 1;
            } else if c & 0xE0 == 0xC0 {
                let c2 = *b.get(i + 1)?;
                if c2 & 0xC0 != 0x80 {
                    return None;
                }
                out.push((((c & 0x1F) as u16) << 6) | (c2 & 0x3F) as u16);
                i += 2;
            } else if c & 0xF0 == 0xE0 {
                let c2 = *b.get(i + 1)?;
                let c3 = *b.get(i + 2)?;
                if c2 & 0xC0 != 0x80 || c3 & 0xC0 != 0x80 {
                    return None;
                }
                out.push(
                    (((c & 0x0F) as u16) << 12) | (((c2 & 0x3F) as u16) << 6) | (c3 & 0x3F) as u16,
                );
                i += 3;
            } else {
                return None;
            }
        }
        Some(out)
    }

    pub fn to_str(&self) -> Option<Cow<'a, str>> {
        if let Ok(s) = std::str::from_utf8(self.0) {
            return Some(Cow::Borrowed(s));
        }
        let units = self.to_utf16()?;
        String::from_utf16(&units).ok().map(Cow::Owned)
    }

    pub fn to_str_lossy(&self) -> Cow<'a, str> {
        if let Ok(s) = std::str::from_utf8(self.0) {
            return Cow::Borrowed(s);
        }
        match self.to_utf16() {
            Some(units) => Cow::Owned(String::from_utf16_lossy(&units)),
            None => String::from_utf8_lossy(self.0),
        }
    }

    pub fn as_ascii_str(&self) -> Option<&'a str> {
        std::str::from_utf8(self.0).ok()
    }
}

impl PartialEq<str> for JavaStr<'_> {
    fn eq(&self, other: &str) -> bool {
        self.0 == other.as_bytes()
    }
}

impl PartialEq<&str> for JavaStr<'_> {
    fn eq(&self, other: &&str) -> bool {
        self.0 == other.as_bytes()
    }
}

impl fmt::Debug for JavaStr<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.to_str_lossy(), f)
    }
}

impl fmt::Display for JavaStr<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_str_lossy())
    }
}

pub fn encode_mutf8(s: &str, out: &mut Vec<u8>) {
    if !s.bytes().any(|b| b == 0 || b >= 0xF0) {
        out.extend_from_slice(s.as_bytes());
        return;
    }
    let units: Vec<u16> = s.encode_utf16().collect();
    encode_mutf8_utf16(&units, out);
}

pub fn encode_mutf8_utf16(units: &[u16], out: &mut Vec<u8>) {
    for &u in units {
        if u != 0 && u < 0x80 {
            out.push(u as u8);
        } else if u < 0x800 {
            out.push(0xC0 | (u >> 6) as u8);
            out.push(0x80 | (u & 0x3F) as u8);
        } else {
            out.push(0xE0 | (u >> 12) as u8);
            out.push(0x80 | ((u >> 6) & 0x3F) as u8);
            out.push(0x80 | (u & 0x3F) as u8);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_special_characters() {
        let s = "a\0b\u{e9}\u{20ac}\u{1F600}";
        let mut out = Vec::new();
        encode_mutf8(s, &mut out);
        assert_eq!(out[1..3], [0xC0, 0x80]);
        assert_eq!(JavaStr::from_bytes(&out).to_str().unwrap(), s);
        let ascii = JavaStr::from_bytes(b"java/lang/Object");
        assert!(matches!(ascii.to_str(), Some(Cow::Borrowed(_))));
    }

    #[test]
    fn rejects_truncated_sequences() {
        assert!(JavaStr::from_bytes(&[0xE0, 0x80]).to_str().is_none());
        assert!(JavaStr::from_bytes(&[0xFF]).to_str().is_none());
        let lone = [0xED, 0xA0, 0x80];
        assert!(JavaStr::from_bytes(&lone).to_str().is_none());
        assert_eq!(JavaStr::from_bytes(&lone).to_utf16().unwrap(), vec![0xD800]);
    }
}
