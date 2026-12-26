#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    Latin1,
    Ascii,
    Utf16,
    Other(&'static encoding_rs::Encoding),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmappable {
    pub byte: u8,
    pub offset: usize,
}

const JAVA_NAMES: &[(&str, Charset)] = &[
    ("utf-8", Charset::Utf8),
    ("utf8", Charset::Utf8),
    ("unicode-1-1-utf-8", Charset::Utf8),
    ("iso-8859-1", Charset::Latin1),
    ("iso8859_1", Charset::Latin1),
    ("iso_8859_1", Charset::Latin1),
    ("iso_8859-1", Charset::Latin1),
    ("iso8859-1", Charset::Latin1),
    ("8859_1", Charset::Latin1),
    ("iso-ir-100", Charset::Latin1),
    ("latin1", Charset::Latin1),
    ("l1", Charset::Latin1),
    ("ibm819", Charset::Latin1),
    ("ibm-819", Charset::Latin1),
    ("cp819", Charset::Latin1),
    ("csisolatin1", Charset::Latin1),
    ("819", Charset::Latin1),
    ("iso_8859-1:1987", Charset::Latin1),
    ("us-ascii", Charset::Ascii),
    ("ascii", Charset::Ascii),
    ("iso646-us", Charset::Ascii),
    ("646", Charset::Ascii),
    ("ascii7", Charset::Ascii),
    ("cp367", Charset::Ascii),
    ("ibm367", Charset::Ascii),
    ("iso_646.irv:1983", Charset::Ascii),
    ("ansi_x3.4-1968", Charset::Ascii),
    ("ansi_x3.4-1986", Charset::Ascii),
    ("csascii", Charset::Ascii),
    ("default", Charset::Ascii),
    ("us", Charset::Ascii),
    ("iso-ir-6", Charset::Ascii),
    ("utf-16", Charset::Utf16),
    ("utf_16", Charset::Utf16),
    ("unicode", Charset::Utf16),
    ("unicodebig", Charset::Utf16),
    ("utf-16be", Charset::Other(encoding_rs::UTF_16BE)),
    ("utf_16be", Charset::Other(encoding_rs::UTF_16BE)),
    ("x-utf-16be", Charset::Other(encoding_rs::UTF_16BE)),
    ("iso-10646-ucs-2", Charset::Other(encoding_rs::UTF_16BE)),
    ("unicodebigunmarked", Charset::Other(encoding_rs::UTF_16BE)),
    ("utf-16le", Charset::Other(encoding_rs::UTF_16LE)),
    ("utf_16le", Charset::Other(encoding_rs::UTF_16LE)),
    ("x-utf-16le", Charset::Other(encoding_rs::UTF_16LE)),
    (
        "unicodelittleunmarked",
        Charset::Other(encoding_rs::UTF_16LE),
    ),
    ("iso-8859-2", Charset::Other(encoding_rs::ISO_8859_2)),
    ("iso8859_2", Charset::Other(encoding_rs::ISO_8859_2)),
    ("iso_8859-2", Charset::Other(encoding_rs::ISO_8859_2)),
    ("iso8859-2", Charset::Other(encoding_rs::ISO_8859_2)),
    ("latin2", Charset::Other(encoding_rs::ISO_8859_2)),
    ("l2", Charset::Other(encoding_rs::ISO_8859_2)),
    ("iso-8859-15", Charset::Other(encoding_rs::ISO_8859_15)),
    ("iso8859_15", Charset::Other(encoding_rs::ISO_8859_15)),
    ("iso_8859-15", Charset::Other(encoding_rs::ISO_8859_15)),
    ("latin9", Charset::Other(encoding_rs::ISO_8859_15)),
    ("l9", Charset::Other(encoding_rs::ISO_8859_15)),
    ("latin0", Charset::Other(encoding_rs::ISO_8859_15)),
    ("koi8-r", Charset::Other(encoding_rs::KOI8_R)),
    ("koi8_r", Charset::Other(encoding_rs::KOI8_R)),
    ("koi8", Charset::Other(encoding_rs::KOI8_R)),
    ("cskoi8r", Charset::Other(encoding_rs::KOI8_R)),
    ("ibm866", Charset::Other(encoding_rs::IBM866)),
    ("ibm-866", Charset::Other(encoding_rs::IBM866)),
    ("cp866", Charset::Other(encoding_rs::IBM866)),
    ("866", Charset::Other(encoding_rs::IBM866)),
    ("csibm866", Charset::Other(encoding_rs::IBM866)),
    ("shift_jis", Charset::Other(encoding_rs::SHIFT_JIS)),
    ("shift-jis", Charset::Other(encoding_rs::SHIFT_JIS)),
    ("sjis", Charset::Other(encoding_rs::SHIFT_JIS)),
    ("ms_kanji", Charset::Other(encoding_rs::SHIFT_JIS)),
    ("x-sjis", Charset::Other(encoding_rs::SHIFT_JIS)),
    ("csshiftjis", Charset::Other(encoding_rs::SHIFT_JIS)),
    ("euc-jp", Charset::Other(encoding_rs::EUC_JP)),
    ("euc_jp", Charset::Other(encoding_rs::EUC_JP)),
    ("eucjis", Charset::Other(encoding_rs::EUC_JP)),
    ("eucjp", Charset::Other(encoding_rs::EUC_JP)),
    ("x-euc-jp", Charset::Other(encoding_rs::EUC_JP)),
    ("cseucpkdfmtjapanese", Charset::Other(encoding_rs::EUC_JP)),
    ("euc-kr", Charset::Other(encoding_rs::EUC_KR)),
    ("euc_kr", Charset::Other(encoding_rs::EUC_KR)),
    ("ksc5601", Charset::Other(encoding_rs::EUC_KR)),
    ("euckr", Charset::Other(encoding_rs::EUC_KR)),
    ("ks_c_5601-1987", Charset::Other(encoding_rs::EUC_KR)),
    ("ksc_5601", Charset::Other(encoding_rs::EUC_KR)),
    ("5601", Charset::Other(encoding_rs::EUC_KR)),
    ("gbk", Charset::Other(encoding_rs::GBK)),
    ("cp936", Charset::Other(encoding_rs::GBK)),
    ("windows-936", Charset::Other(encoding_rs::GBK)),
    ("gb18030", Charset::Other(encoding_rs::GB18030)),
    ("gb18030-2022", Charset::Other(encoding_rs::GB18030)),
    ("big5", Charset::Other(encoding_rs::BIG5)),
    ("csbig5", Charset::Other(encoding_rs::BIG5)),
    ("windows-1250", Charset::Other(encoding_rs::WINDOWS_1250)),
    ("cp1250", Charset::Other(encoding_rs::WINDOWS_1250)),
    ("windows-1251", Charset::Other(encoding_rs::WINDOWS_1251)),
    ("cp1251", Charset::Other(encoding_rs::WINDOWS_1251)),
    ("windows-1252", Charset::Other(encoding_rs::WINDOWS_1252)),
    ("cp1252", Charset::Other(encoding_rs::WINDOWS_1252)),
    ("windows-1253", Charset::Other(encoding_rs::WINDOWS_1253)),
    ("cp1253", Charset::Other(encoding_rs::WINDOWS_1253)),
    ("windows-1254", Charset::Other(encoding_rs::WINDOWS_1254)),
    ("cp1254", Charset::Other(encoding_rs::WINDOWS_1254)),
    ("windows-1257", Charset::Other(encoding_rs::WINDOWS_1257)),
    ("cp1257", Charset::Other(encoding_rs::WINDOWS_1257)),
];

impl Charset {
    pub fn for_java_name(name: &str) -> Option<Charset> {
        let lowered = name.to_lowercase();
        JAVA_NAMES
            .iter()
            .find(|(java, _)| *java == lowered)
            .map(|(_, charset)| *charset)
    }

    pub(crate) fn decode_ecj(self, bytes: &[u8]) -> std::sync::Arc<str> {
        let bytes = match self {
            Charset::Utf8 => bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes),
            _ => bytes,
        };
        self.decode_source(bytes)
            .unwrap_or_else(|_| self.decode_lossy(bytes).into())
    }

    pub fn decode_lossy(self, bytes: &[u8]) -> String {
        match self {
            Charset::Latin1 => bytes.iter().map(|b| char::from(*b)).collect(),
            Charset::Ascii => bytes
                .iter()
                .map(|b| {
                    if *b < 0x80 {
                        char::from(*b)
                    } else {
                        char::REPLACEMENT_CHARACTER
                    }
                })
                .collect(),
            Charset::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Charset::Utf16 => {
                let (encoding, bom) = utf16_encoding(bytes);
                Charset::Other(encoding).decode_lossy(&bytes[bom..])
            }
            Charset::Other(encoding) => encoding.decode_without_bom_handling(bytes).0.into_owned(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Charset::Utf8 => "UTF-8",
            Charset::Latin1 => "ISO-8859-1",
            Charset::Ascii => "US-ASCII",
            Charset::Utf16 => "UTF-16",
            Charset::Other(encoding) => encoding.name(),
        }
    }

    fn utf8(bytes: &[u8]) -> Result<&str, Unmappable> {
        std::str::from_utf8(bytes).map_err(|error| Unmappable {
            byte: bytes[error.valid_up_to()],
            offset: error.valid_up_to(),
        })
    }

    pub(crate) fn decode_source(self, bytes: &[u8]) -> Result<std::sync::Arc<str>, Unmappable> {
        match self {
            Charset::Utf8 => Self::utf8(bytes).map(Into::into),
            _ => self.decode(bytes).map(Into::into),
        }
    }

    pub fn decode(self, bytes: &[u8]) -> Result<String, Unmappable> {
        match self {
            Charset::Latin1 => Ok(bytes.iter().map(|b| char::from(*b)).collect()),
            Charset::Ascii => match bytes.iter().position(|b| *b >= 0x80) {
                Some(offset) => Err(Unmappable {
                    byte: bytes[offset],
                    offset,
                }),
                None => Ok(bytes.iter().map(|b| char::from(*b)).collect()),
            },
            Charset::Utf8 => Self::utf8(bytes).map(str::to_owned),
            Charset::Utf16 => {
                let (encoding, bom) = utf16_encoding(bytes);
                Charset::Other(encoding)
                    .decode(&bytes[bom..])
                    .map_err(|error| Unmappable {
                        byte: error.byte,
                        offset: error.offset + bom,
                    })
            }
            Charset::Other(encoding) => {
                let mut decoder = encoding.new_decoder_without_bom_handling();
                let mut text = String::with_capacity(
                    decoder
                        .max_utf8_buffer_length_without_replacement(bytes.len())
                        .unwrap_or(bytes.len() * 3),
                );
                let (result, read) =
                    decoder.decode_to_string_without_replacement(bytes, &mut text, true);
                match result {
                    encoding_rs::DecoderResult::InputEmpty => Ok(text),
                    encoding_rs::DecoderResult::Malformed(length, extra) => {
                        let offset = read - usize::from(length) - usize::from(extra);
                        Err(Unmappable {
                            byte: bytes[offset],
                            offset,
                        })
                    }
                    encoding_rs::DecoderResult::OutputFull => Err(Unmappable {
                        byte: bytes.get(read).copied().unwrap_or(0),
                        offset: read,
                    }),
                }
            }
        }
    }
}

fn utf16_encoding(bytes: &[u8]) -> (&'static encoding_rs::Encoding, usize) {
    match bytes {
        [0xFF, 0xFE, ..] => (encoding_rs::UTF_16LE, 2),
        [0xFE, 0xFF, ..] => (encoding_rs::UTF_16BE, 2),
        _ => (encoding_rs::UTF_16BE, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_names() {
        assert_eq!(Charset::for_java_name("ISO8859_1"), Some(Charset::Latin1));
        assert_eq!(Charset::for_java_name("latin1"), Some(Charset::Latin1));
        assert_eq!(Charset::for_java_name("utf8"), Some(Charset::Utf8));
        assert_eq!(
            Charset::for_java_name("Cp1252"),
            Some(Charset::Other(encoding_rs::WINDOWS_1252))
        );
        assert_eq!(Charset::for_java_name("FOO"), None);
        assert_eq!(Charset::for_java_name("latin-1"), None);
        assert_eq!(Charset::for_java_name("U_T_F_8"), None);
        assert_eq!(Charset::for_java_name("UTF-8"), Some(Charset::Utf8));
        assert_eq!(Charset::for_java_name("iso-ir-100"), Some(Charset::Latin1));
        assert_eq!(
            Charset::for_java_name("x-UTF-16LE"),
            Some(Charset::Other(encoding_rs::UTF_16LE))
        );
        assert_eq!(
            Charset::for_java_name("Cp866"),
            Some(Charset::Other(encoding_rs::IBM866))
        );
    }

    #[test]
    fn latin1_is_not_windows_1252() {
        assert_eq!(Charset::Latin1.decode(&[0x80]).unwrap(), "\u{80}");
    }

    #[test]
    fn malformed_utf8_is_reported() {
        assert_eq!(
            Charset::Utf8.decode(b"ab\xe9c"),
            Err(Unmappable {
                byte: 0xe9,
                offset: 2
            })
        );
    }

    #[test]
    fn malformed_offset_in_raw_bytes() {
        assert_eq!(
            Charset::Other(encoding_rs::UTF_16LE)
                .decode(&[0x41, 0, 0x42, 0, 0, 0xD8])
                .unwrap_err()
                .offset,
            4
        );
    }

    #[test]
    fn utf16_bom_offset_is_raw() {
        assert_eq!(
            Charset::Utf16
                .decode(&[0xFF, 0xFE, 0x41, 0, 0x42, 0, 0, 0xD8])
                .unwrap_err()
                .offset,
            6
        );
    }

    #[test]
    fn utf16_is_big_endian_with_bom_detection() {
        assert_eq!(Charset::Utf16.decode(&[0, 0x41]).unwrap(), "A");
        assert_eq!(Charset::Utf16.decode(&[0xFF, 0xFE, 0x41, 0]).unwrap(), "A");
    }
}
