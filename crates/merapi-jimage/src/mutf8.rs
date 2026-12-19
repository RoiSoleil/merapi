use std::borrow::Cow;

pub(crate) fn encode(s: &str) -> Cow<'_, [u8]> {
    let bytes = s.as_bytes();
    if bytes.is_ascii() {
        if !bytes.contains(&0) {
            return Cow::Borrowed(bytes);
        }
    } else if !bytes.iter().any(|&b| b == 0 || b >= 0xF0) {
        return Cow::Borrowed(bytes);
    }
    let mut out = Vec::with_capacity(s.len() + 4);
    for unit in s.encode_utf16() {
        push_unit(&mut out, unit);
    }
    Cow::Owned(out)
}

fn push_unit(out: &mut Vec<u8>, unit: u16) {
    match unit {
        0x0001..=0x007F => out.push(unit as u8),
        0x0000 | 0x0080..=0x07FF => {
            out.push(0xC0 | (unit >> 6) as u8);
            out.push(0x80 | (unit & 0x3F) as u8);
        }
        _ => {
            out.push(0xE0 | (unit >> 12) as u8);
            out.push(0x80 | ((unit >> 6) & 0x3F) as u8);
            out.push(0x80 | (unit & 0x3F) as u8);
        }
    }
}

pub(crate) fn decode(bytes: &[u8]) -> Cow<'_, str> {
    if bytes.is_ascii() {
        return Cow::Borrowed(unsafe { std::str::from_utf8_unchecked(bytes) });
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(s);
    }
    let mut units = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i] as u16;
        let continuation = |k: usize| bytes.get(i + k).map_or(0, |&c| (c & 0x3F) as u16);
        if b < 0x80 {
            units.push(b);
            i += 1;
        } else if b & 0xE0 == 0xC0 {
            units.push(((b & 0x1F) << 6) | continuation(1));
            i += 2;
        } else if b & 0xF0 == 0xE0 {
            units.push(((b & 0x0F) << 12) | (continuation(1) << 6) | continuation(2));
            i += 3;
        } else {
            units.push(0xFFFD);
            i += 1;
        }
    }
    Cow::Owned(String::from_utf16_lossy(&units))
}

pub(crate) const HASH_MULTIPLIER: i32 = 0x0100_0193;

pub(crate) fn hash(bytes: &[u8], seed: i32) -> i32 {
    let mut h = seed;
    for &b in bytes {
        h = h.wrapping_mul(HASH_MULTIPLIER) ^ b as i32;
    }
    h & 0x7FFF_FFFF
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_is_borrowed() {
        assert!(matches!(
            encode("/java.base/java/lang/Object.class"),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn nul_and_supplementary() {
        assert_eq!(&*encode("a\0b"), &[b'a', 0xC0, 0x80, b'b']);
        let s = "\u{1F600}";
        let encoded = encode(s);
        assert_eq!(encoded.len(), 6);
        assert_eq!(decode(&encoded), s);
        assert_eq!(decode(&[b'a', 0xC0, 0x80]), "a\0");
    }

    #[test]
    fn hash_matches_java() {
        assert_eq!(hash(b"", HASH_MULTIPLIER), HASH_MULTIPLIER);
        let expected = ((HASH_MULTIPLIER.wrapping_mul(HASH_MULTIPLIER) ^ b'a' as i32)
            .wrapping_mul(HASH_MULTIPLIER)
            ^ b'b' as i32)
            & 0x7FFF_FFFF;
        assert_eq!(hash(b"ab", HASH_MULTIPLIER), expected);
    }
}
