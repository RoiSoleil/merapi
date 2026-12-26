#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    Latin1,
    Ascii,
    Utf16,
    Utf16LittleWithBom,
    Utf32(Utf32),
    Ibm850,
    MacRoman,
    Other(&'static encoding_rs::Encoding),
    Named(&'static str, &'static encoding_rs::Encoding),
    Table(Table),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Utf32 {
    Detected,
    Big,
    Little,
    BigWithBom,
    LittleWithBom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    name: &'static str,
    codes: &'static str,
}

const TABLES: &str = include_str!("charsets.txt");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmappable {
    pub byte: u32,
    pub offset: usize,
}

const IBM850: &str = "\
    \u{c7}\u{fc}\u{e9}\u{e2}\u{e4}\u{e0}\u{e5}\u{e7}\u{ea}\u{eb}\
    \u{e8}\u{ef}\u{ee}\u{ec}\u{c4}\u{c5}\u{c9}\u{e6}\u{c6}\u{f4}\
    \u{f6}\u{f2}\u{fb}\u{f9}\u{ff}\u{d6}\u{dc}\u{f8}\u{a3}\u{d8}\
    \u{d7}\u{192}\u{e1}\u{ed}\u{f3}\u{fa}\u{f1}\u{d1}\u{aa}\u{ba}\
    \u{bf}\u{ae}\u{ac}\u{bd}\u{bc}\u{a1}\u{ab}\u{bb}\u{2591}\u{2592}\
    \u{2593}\u{2502}\u{2524}\u{c1}\u{c2}\u{c0}\u{a9}\u{2563}\u{2551}\u{2557}\
    \u{255d}\u{a2}\u{a5}\u{2510}\u{2514}\u{2534}\u{252c}\u{251c}\u{2500}\u{253c}\
    \u{e3}\u{c3}\u{255a}\u{2554}\u{2569}\u{2566}\u{2560}\u{2550}\u{256c}\u{a4}\
    \u{f0}\u{d0}\u{ca}\u{cb}\u{c8}\u{131}\u{cd}\u{ce}\u{cf}\u{2518}\
    \u{250c}\u{2588}\u{2584}\u{a6}\u{cc}\u{2580}\u{d3}\u{df}\u{d4}\u{d2}\
    \u{f5}\u{d5}\u{b5}\u{fe}\u{de}\u{da}\u{db}\u{d9}\u{fd}\u{dd}\
    \u{af}\u{b4}\u{ad}\u{b1}\u{2017}\u{be}\u{b6}\u{a7}\u{f7}\u{b8}\
    \u{b0}\u{a8}\u{b7}\u{b9}\u{b3}\u{b2}\u{25a0}\u{a0}";

const MAC_ROMAN: &str = "\
    \u{c4}\u{c5}\u{c7}\u{c9}\u{d1}\u{d6}\u{dc}\u{e1}\u{e0}\u{e2}\
    \u{e4}\u{e3}\u{e5}\u{e7}\u{e9}\u{e8}\u{ea}\u{eb}\u{ed}\u{ec}\
    \u{ee}\u{ef}\u{f1}\u{f3}\u{f2}\u{f4}\u{f6}\u{f5}\u{fa}\u{f9}\
    \u{fb}\u{fc}\u{2020}\u{b0}\u{a2}\u{a3}\u{a7}\u{2022}\u{b6}\u{df}\
    \u{ae}\u{a9}\u{2122}\u{b4}\u{a8}\u{2260}\u{c6}\u{d8}\u{221e}\u{b1}\
    \u{2264}\u{2265}\u{a5}\u{b5}\u{2202}\u{2211}\u{220f}\u{3c0}\u{222b}\u{aa}\
    \u{ba}\u{3a9}\u{e6}\u{f8}\u{bf}\u{a1}\u{ac}\u{221a}\u{192}\u{2248}\
    \u{2206}\u{ab}\u{bb}\u{2026}\u{a0}\u{c0}\u{c3}\u{d5}\u{152}\u{153}\
    \u{2013}\u{2014}\u{201c}\u{201d}\u{2018}\u{2019}\u{f7}\u{25ca}\u{ff}\u{178}\
    \u{2044}\u{20ac}\u{2039}\u{203a}\u{fb01}\u{fb02}\u{2021}\u{b7}\u{201a}\u{201e}\
    \u{2030}\u{c2}\u{ca}\u{c1}\u{cb}\u{c8}\u{cd}\u{ce}\u{cf}\u{cc}\
    \u{d3}\u{d4}\u{f8ff}\u{d2}\u{da}\u{db}\u{d9}\u{131}\u{2c6}\u{2dc}\
    \u{af}\u{2d8}\u{2d9}\u{2da}\u{b8}\u{2dd}\u{2db}\u{2c7}";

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
    ("x-utf-16le-bom", Charset::Utf16LittleWithBom),
    ("unicodelittle", Charset::Utf16LittleWithBom),
    ("utf-32", Charset::Utf32(Utf32::Detected)),
    ("utf_32", Charset::Utf32(Utf32::Detected)),
    ("utf32", Charset::Utf32(Utf32::Detected)),
    ("utf-32be", Charset::Utf32(Utf32::Big)),
    ("utf_32be", Charset::Utf32(Utf32::Big)),
    ("x-utf-32be", Charset::Utf32(Utf32::Big)),
    ("utf-32le", Charset::Utf32(Utf32::Little)),
    ("utf_32le", Charset::Utf32(Utf32::Little)),
    ("x-utf-32le", Charset::Utf32(Utf32::Little)),
    ("x-utf-32be-bom", Charset::Utf32(Utf32::BigWithBom)),
    ("utf_32be_bom", Charset::Utf32(Utf32::BigWithBom)),
    ("utf-32be-bom", Charset::Utf32(Utf32::BigWithBom)),
    ("x-utf-32le-bom", Charset::Utf32(Utf32::LittleWithBom)),
    ("utf_32le_bom", Charset::Utf32(Utf32::LittleWithBom)),
    ("utf-32le-bom", Charset::Utf32(Utf32::LittleWithBom)),
    ("ibm850", Charset::Ibm850),
    ("cp850", Charset::Ibm850),
    ("850", Charset::Ibm850),
    ("ibm-850", Charset::Ibm850),
    ("cspc850multilingual", Charset::Ibm850),
    ("x-macroman", Charset::MacRoman),
    ("macroman", Charset::MacRoman),
    ("iso-2022-jp", Charset::Other(encoding_rs::ISO_2022_JP)),
    ("csjisencoding", Charset::Other(encoding_rs::ISO_2022_JP)),
    ("jis", Charset::Other(encoding_rs::ISO_2022_JP)),
    ("jis_encoding", Charset::Other(encoding_rs::ISO_2022_JP)),
    ("csiso2022jp", Charset::Other(encoding_rs::ISO_2022_JP)),
    ("iso2022jp", Charset::Other(encoding_rs::ISO_2022_JP)),
];

impl Charset {
    pub fn for_java_name(name: &str) -> Option<Charset> {
        let lowered = name.to_lowercase();
        JAVA_NAMES
            .iter()
            .find(|(java, _)| *java == lowered)
            .map(|(_, charset)| *charset)
            .or_else(|| Self::in_tables(&lowered))
    }

    fn in_tables(lowered: &str) -> Option<Charset> {
        TABLES.lines().find_map(|line| {
            let (name, rest) = line.split_once('\t')?;
            let (names, codes) = rest.split_once('\t')?;
            if !names.split(',').any(|known| known == lowered) {
                return None;
            }
            match codes.strip_prefix('=') {
                Some(same) => match Self::for_java_name(same)? {
                    Charset::Other(encoding) if !encoding.name().eq_ignore_ascii_case(name) => {
                        Some(Charset::Named(name, encoding))
                    }
                    charset => Some(charset),
                },
                None => Some(Charset::Table(Table { name, codes })),
            }
        })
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
            Charset::Utf16 | Charset::Utf16LittleWithBom => {
                let (encoding, bom) = self.utf16_encoding(bytes);
                Charset::Other(encoding).decode_lossy(&bytes[bom..])
            }
            Charset::Utf32(form) => decode_utf32(form, bytes).0,
            Charset::Ibm850 => decode_table(IBM850, bytes),
            Charset::MacRoman => decode_table(MAC_ROMAN, bytes),
            Charset::Other(encoding) | Charset::Named(_, encoding) => {
                encoding.decode_without_bom_handling(bytes).0.into_owned()
            }
            Charset::Table(table) => table.decode(bytes),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Charset::Utf8 => "UTF-8",
            Charset::Latin1 => "ISO-8859-1",
            Charset::Ascii => "US-ASCII",
            Charset::Utf16 => "UTF-16",
            Charset::Utf16LittleWithBom => "x-UTF-16LE-BOM",
            Charset::Utf32(Utf32::Detected) => "UTF-32",
            Charset::Utf32(Utf32::Big) => "UTF-32BE",
            Charset::Utf32(Utf32::Little) => "UTF-32LE",
            Charset::Utf32(Utf32::BigWithBom) => "X-UTF-32BE-BOM",
            Charset::Utf32(Utf32::LittleWithBom) => "X-UTF-32LE-BOM",
            Charset::Ibm850 => "IBM850",
            Charset::MacRoman => "x-MacRoman",
            Charset::Other(encoding) => encoding.name(),
            Charset::Named(name, _) => name,
            Charset::Table(table) => table.name,
        }
    }

    fn utf16_encoding(self, bytes: &[u8]) -> (&'static encoding_rs::Encoding, usize) {
        match bytes {
            [0xFF, 0xFE, ..] => (encoding_rs::UTF_16LE, 2),
            [0xFE, 0xFF, ..] => (encoding_rs::UTF_16BE, 2),
            _ if self == Charset::Utf16LittleWithBom => (encoding_rs::UTF_16LE, 0),
            _ => (encoding_rs::UTF_16BE, 0),
        }
    }

    fn utf8(bytes: &[u8]) -> Result<&str, Unmappable> {
        std::str::from_utf8(bytes).map_err(|error| Unmappable {
            byte: bytes[error.valid_up_to()].into(),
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
                    byte: bytes[offset].into(),
                    offset,
                }),
                None => Ok(bytes.iter().map(|b| char::from(*b)).collect()),
            },
            Charset::Utf8 => Self::utf8(bytes).map(str::to_owned),
            Charset::Utf16 | Charset::Utf16LittleWithBom => {
                let (encoding, bom) = self.utf16_encoding(bytes);
                Charset::Other(encoding)
                    .decode(&bytes[bom..])
                    .map_err(|error| Unmappable {
                        byte: error.byte,
                        offset: error.offset + bom,
                    })
            }
            Charset::Utf32(form) => match decode_utf32(form, bytes) {
                (text, None) => Ok(text),
                (_, Some(error)) => Err(error),
            },
            Charset::Ibm850 | Charset::MacRoman => Ok(self.decode_lossy(bytes)),
            Charset::Table(table) => {
                let text = table.decode(bytes);
                let unmapped = text.chars().position(|c| c == char::REPLACEMENT_CHARACTER);
                match unmapped {
                    Some(offset) => Err(Unmappable {
                        byte: u32::from(bytes[offset]),
                        offset,
                    }),
                    None => Ok(text),
                }
            }
            Charset::Other(encoding) | Charset::Named(_, encoding) => {
                let mut decoder = encoding.new_decoder_without_bom_handling();
                let mut text = String::with_capacity(
                    decoder
                        .max_utf8_buffer_length_without_replacement(bytes.len())
                        .unwrap_or(bytes.len() * 3),
                );
                let (result, read) =
                    decoder.decode_to_string_without_replacement(bytes, &mut text, true);
                match result {
                    encoding_rs::DecoderResult::InputEmpty => {
                        match lone_shift_jis_control(encoding, bytes) {
                            Some(offset) => Err(Unmappable { byte: 0x80, offset }),
                            None => Ok(text),
                        }
                    }
                    encoding_rs::DecoderResult::Malformed(length, extra) => {
                        let offset = read - usize::from(length) - usize::from(extra);
                        Err(Unmappable {
                            byte: bytes[offset].into(),
                            offset,
                        })
                    }
                    encoding_rs::DecoderResult::OutputFull => Err(Unmappable {
                        byte: bytes.get(read).copied().unwrap_or(0).into(),
                        offset: read,
                    }),
                }
            }
        }
    }
}

impl Table {
    fn decode(self, bytes: &[u8]) -> String {
        let codes = self.codes.as_bytes().as_chunks::<4>().0;
        let first = 0x100 - codes.len();
        let high: Vec<char> = codes
            .iter()
            .map(|code| {
                let code = std::str::from_utf8(code).unwrap_or_default();
                let code = u32::from_str_radix(code, 16).ok();
                code.and_then(char::from_u32)
                    .unwrap_or(char::REPLACEMENT_CHARACTER)
            })
            .collect();
        bytes
            .iter()
            .map(|&byte| match usize::from(byte).checked_sub(first) {
                Some(index) => high[index],
                None => char::from(byte),
            })
            .collect()
    }
}

fn lone_shift_jis_control(encoding: &encoding_rs::Encoding, bytes: &[u8]) -> Option<usize> {
    if encoding != encoding_rs::SHIFT_JIS {
        return None;
    }
    let mut offset = 0;
    loop {
        offset += match bytes.get(offset)? {
            0x80 => return Some(offset),
            0x81..=0x9F | 0xE0..=0xFC => 2,
            _ => 1,
        };
    }
}

fn decode_table(table: &str, bytes: &[u8]) -> String {
    let high: Vec<char> = table.chars().collect();
    bytes
        .iter()
        .map(|b| match b.checked_sub(0x80) {
            Some(index) => high[usize::from(index)],
            None => char::from(*b),
        })
        .collect()
}

fn decode_utf32(form: Utf32, bytes: &[u8]) -> (String, Option<Unmappable>) {
    const BIG: [u8; 4] = [0, 0, 0xFE, 0xFF];
    const LITTLE: [u8; 4] = [0xFF, 0xFE, 0, 0];
    let mut little = matches!(form, Utf32::Little | Utf32::LittleWithBom);
    let detected = form == Utf32::Detected;
    let mut start = 0;
    if bytes.starts_with(&BIG) && (detected || !little) {
        start = 4;
    } else if bytes.starts_with(&LITTLE) && (detected || little) {
        little = true;
        start = 4;
    }
    let mut text = String::with_capacity(bytes.len() / 4);
    let mut error = None;
    for (index, unit) in bytes[start..].chunks(4).enumerate() {
        let decoded = <[u8; 4]>::try_from(unit).ok().and_then(|unit| {
            char::from_u32(match little {
                true => u32::from_le_bytes(unit),
                false => u32::from_be_bytes(unit),
            })
        });
        if decoded.is_none() && error.is_none() {
            error = Some(Unmappable {
                byte: unit.iter().fold(0, |n, b| n << 8 | u32::from(*b)),
                offset: start + index * 4,
            });
        }
        text.push(decoded.unwrap_or(char::REPLACEMENT_CHARACTER));
    }
    (text, error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_of_single_byte_charsets() {
        for line in TABLES.lines() {
            let [name, names, codes] = line.split('\t').collect::<Vec<_>>()[..] else {
                panic!("{line}");
            };
            assert!(!names.is_empty() && !codes.is_empty(), "{name}");
            for known in names.split(',') {
                let charset = Charset::for_java_name(known).expect(known);
                if let Charset::Table(table) = charset {
                    assert_eq!(table.name, name);
                    assert!(matches!(codes.len(), 512 | 1024), "{name}");
                }
            }
        }
        let charset = Charset::for_java_name("Cp437").unwrap();
        assert_eq!(charset.name(), "IBM437");
        assert_eq!(charset.decode(b"a\x82"), Ok("a\u{e9}".to_string()));
        let hebrew = Charset::for_java_name("windows-1255").unwrap();
        let unmapped = Unmappable {
            byte: 0xd9,
            offset: 1,
        };
        assert_eq!(hebrew.decode(b"a\xd9"), Err(unmapped));
        let japanese = Charset::for_java_name("windows-31j").unwrap();
        assert_eq!(japanese.decode(b"\x83\x80"), Ok("\u{30e0}".to_string()));
        let unmapped = Unmappable {
            byte: 0x80,
            offset: 2,
        };
        assert_eq!(japanese.decode(b"\x83\x80\x80a"), Err(unmapped));
        let ebcdic = Charset::for_java_name("Cp1047").unwrap();
        assert_eq!(ebcdic.decode(b"\x81\x15"), Ok("a\n".to_string()));
    }

    #[test]
    fn java_names() {
        assert_eq!(Charset::for_java_name("ISO8859_1"), Some(Charset::Latin1));
        assert_eq!(Charset::for_java_name("latin1"), Some(Charset::Latin1));
        assert_eq!(Charset::for_java_name("utf8"), Some(Charset::Utf8));
        assert_eq!(
            Charset::for_java_name("Cp1252"),
            Some(Charset::Other(encoding_rs::WINDOWS_1252))
        );
        assert_eq!(
            Charset::for_java_name("windows-31j"),
            Some(Charset::Named("windows-31j", encoding_rs::SHIFT_JIS))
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
