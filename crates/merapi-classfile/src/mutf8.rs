use std::borrow::Cow;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JavaStr<'a>(&'a [u8]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validation {
    None,
    PreJdk14,
    Strict,
}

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

    fn decode_utf16_strict(&self) -> Result<Vec<u16>, usize> {
        let b = self.0;
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            let start = i;
            let c = b[i];
            if c == 0 {
                return Err(start);
            } else if c & 0x80 == 0 {
                out.push(c as u16);
                i += 1;
            } else if c & 0xE0 == 0xC0 {
                let c2 = *b.get(i + 1).ok_or(start)?;
                if c2 & 0xC0 != 0x80 {
                    return Err(start);
                }
                let u = (((c & 0x1F) as u16) << 6) | (c2 & 0x3F) as u16;
                if u != 0 && u < 0x80 {
                    return Err(start);
                }
                out.push(u);
                i += 2;
            } else if c & 0xF0 == 0xE0 {
                let c2 = *b.get(i + 1).ok_or(start)?;
                let c3 = *b.get(i + 2).ok_or(start)?;
                if c2 & 0xC0 != 0x80 || c3 & 0xC0 != 0x80 {
                    return Err(start);
                }
                let u =
                    (((c & 0x0F) as u16) << 12) | (((c2 & 0x3F) as u16) << 6) | (c3 & 0x3F) as u16;
                if u < 0x800 {
                    return Err(start);
                }
                out.push(u);
                i += 3;
            } else {
                return Err(start);
            }
        }
        Ok(out)
    }

    fn decode_utf16_prejdk14(&self) -> Result<Vec<u16>, usize> {
        let b = self.0;
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            let start = i;
            let c = b[i];
            if c == 0 {
                out.push(0);
                i += 1;
            } else if c & 0x80 == 0 {
                out.push(c as u16);
                i += 1;
            } else if c & 0xE0 == 0xC0 {
                let c2 = *b.get(i + 1).ok_or(start)?;
                if c2 & 0xC0 != 0x80 {
                    return Err(start);
                }
                out.push((((c & 0x1F) as u16) << 6) | (c2 & 0x3F) as u16);
                i += 2;
            } else if c & 0xF0 == 0xE0 {
                let c2 = *b.get(i + 1).ok_or(start)?;
                let c3 = *b.get(i + 2).ok_or(start)?;
                if c2 & 0xC0 != 0x80 || c3 & 0xC0 != 0x80 {
                    return Err(start);
                }
                out.push(
                    (((c & 0x0F) as u16) << 12) | (((c2 & 0x3F) as u16) << 6) | (c3 & 0x3F) as u16,
                );
                i += 3;
            } else {
                return Err(start);
            }
        }
        Ok(out)
    }

    fn decode_utf16_none(&self) -> Vec<u16> {
        let b = self.0;
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            let mut value = b[i] as i8 as i32;
            i += 1;
            if value < 0 {
                if value & 0xE0 == 0xC0 {
                    let value2 = if i < b.len() {
                        let v = b[i] as i8 as i32;
                        i += 1;
                        v
                    } else {
                        0
                    };
                    value = ((value & 0x1F) << 6) | (value2 & 0x3F);
                } else if value & 0xF0 == 0xE0 {
                    if i + 1 < b.len() {
                        let value2 = b[i] as i8 as i32;
                        let value3 = b[i + 1] as i8 as i32;
                        i += 2;
                        value = ((value & 0x0F) << 12) | ((value2 & 0x3F) << 6) | (value3 & 0x3F);
                    } else {
                        value = (value & 0x0F) << 12;
                    }
                } else {
                    value &= 0xFF;
                }
            }
            out.push(value as u16);
        }
        out
    }

    pub fn decode_utf16_with(&self, validation: Validation) -> Result<Vec<u16>, usize> {
        match validation {
            Validation::None => Ok(self.decode_utf16_none()),
            Validation::PreJdk14 => self.decode_utf16_prejdk14(),
            Validation::Strict => self.decode_utf16_strict(),
        }
    }

    pub fn invalid_utf8_offset(&self) -> Option<usize> {
        if self.fast_str().is_some() {
            return None;
        }
        self.decode_utf16_strict().err()
    }

    pub fn to_utf16(&self) -> Option<Vec<u16>> {
        self.decode_utf16_strict().ok()
    }

    fn fast_str(&self) -> Option<&'a str> {
        if self.0.iter().any(|&b| b == 0 || b >= 0xF0) {
            return None;
        }
        std::str::from_utf8(self.0).ok()
    }

    pub fn to_str(&self) -> Option<Cow<'a, str>> {
        if let Some(s) = self.fast_str() {
            return Some(Cow::Borrowed(s));
        }
        let units = self.to_utf16()?;
        String::from_utf16(&units).ok().map(Cow::Owned)
    }

    pub fn is_valid(&self) -> bool {
        self.fast_str().is_some() || self.to_utf16().is_some()
    }

    pub fn to_str_lossy(&self) -> Cow<'a, str> {
        if let Some(s) = self.fast_str() {
            return Cow::Borrowed(s);
        }
        match self.to_utf16() {
            Some(units) => Cow::Owned(String::from_utf16_lossy(&units)),
            None => String::from_utf8_lossy(self.0),
        }
    }

    pub fn as_ascii_str(&self) -> Option<&'a str> {
        self.fast_str()
    }
}

fn needs_encoding(s: &str) -> bool {
    s.bytes().any(|b| b == 0 || b >= 0xF0)
}

impl PartialEq<str> for JavaStr<'_> {
    fn eq(&self, other: &str) -> bool {
        if !needs_encoding(other) {
            return self.0 == other.as_bytes();
        }
        let mut encoded = Vec::with_capacity(other.len() + 8);
        encode_mutf8(other, &mut encoded);
        self.0 == encoded.as_slice()
    }
}

impl PartialEq<&str> for JavaStr<'_> {
    fn eq(&self, other: &&str) -> bool {
        *self == **other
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
    if !needs_encoding(s) {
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
    fn rejects_forms_forbidden_by_jvms_4_4_7() {
        for bad in [
            &b"a\0b"[..],
            &[0xF0, 0x9F, 0x98, 0x80],
            &[0xC1, 0x81],
            &[0xE0, 0x81, 0x81],
            &[0x80],
        ] {
            let s = JavaStr::from_bytes(bad);
            assert!(s.to_str().is_none(), "{bad:?}");
            assert!(!s.is_valid(), "{bad:?}");
            assert!(s.as_ascii_str().is_none(), "{bad:?}");
        }
        assert_eq!(JavaStr::from_bytes(&[0xC0, 0x80]).to_str().unwrap(), "\0");
    }

    #[test]
    fn compares_with_str_through_the_encoding() {
        let s = "x\0y\u{1F600}";
        let mut enc = Vec::new();
        encode_mutf8(s, &mut enc);
        assert!(JavaStr::from_bytes(&enc) == s);
        assert!(JavaStr::from_bytes(s.as_bytes()) != s);
        assert!(JavaStr::from_bytes(b"java/lang/Object") == "java/lang/Object");
    }

    #[test]
    fn validates_like_javac_convert() {
        let lax = JavaStr::from_bytes(&[b'A', b'B', 0xC3, 0xE8]);
        assert_eq!(
            lax.decode_utf16_with(Validation::None).unwrap(),
            vec![0x41, 0x42, 0xE8]
        );
        assert_eq!(lax.decode_utf16_with(Validation::Strict), Err(2));
        assert_eq!(
            JavaStr::from_bytes(&[0xC3])
                .decode_utf16_with(Validation::None)
                .unwrap(),
            vec![0xC0]
        );
        let pre = JavaStr::from_bytes(&[0, 0xC1, 0x81]);
        assert_eq!(
            pre.decode_utf16_with(Validation::PreJdk14).unwrap(),
            vec![0, 0x41]
        );
        assert!(pre.decode_utf16_with(Validation::Strict).is_err());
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
