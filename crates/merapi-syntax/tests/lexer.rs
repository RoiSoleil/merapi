use merapi_syntax::SyntaxKind::{self, *};
use merapi_syntax::literals::{
    FloatLiteralError, IntLiteralError, char_literal_value, double_literal_value,
    float_literal_value, int_literal_value, long_literal_value, string_literal_value,
    text_block_value,
};
use merapi_syntax::{messages, tokenize};

fn kinds(text: &str) -> Vec<SyntaxKind> {
    let lexed = tokenize(text);
    (0..lexed.len())
        .map(|i| lexed.kind(i))
        .filter(|k| !k.is_trivia())
        .collect()
}

fn texts(text: &str) -> Vec<String> {
    let lexed = tokenize(text);
    (0..lexed.len())
        .filter(|&i| !lexed.kind(i).is_trivia())
        .map(|i| lexed.text(i).to_string())
        .collect()
}

fn error_keys(text: &str) -> Vec<&'static str> {
    tokenize(text).errors().iter().map(|e| e.key.code).collect()
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn assert_lossless(text: &str) {
    let lexed = tokenize(text);
    let mut rebuilt = String::new();
    for i in 0..lexed.len() {
        rebuilt.push_str(lexed.text(i));
    }
    assert_eq!(rebuilt, text);
}

#[test]
fn keywords_and_identifiers() {
    assert_eq!(
        kinds("class var record _ __ $x x1 non-sealed"),
        vec![
            CLASS_KW, IDENT, IDENT, UNDERSCORE, IDENT, IDENT, IDENT, IDENT, MINUS, IDENT
        ]
    );
    let lexed = tokenize("var yield record sealed permits when module");
    let ckw: Vec<SyntaxKind> = (0..lexed.len())
        .filter(|&i| lexed.kind(i) == IDENT)
        .map(|i| lexed.contextual_kind(i))
        .collect();
    assert_eq!(
        ckw,
        vec![
            VAR_KW, YIELD_KW, RECORD_KW, SEALED_KW, PERMITS_KW, WHEN_KW, MODULE_KW
        ]
    );
}

#[test]
fn unicode_identifiers() {
    assert_eq!(kinds("été π 变量 €uro"), vec![IDENT, IDENT, IDENT, IDENT]);
    assert_eq!(kinds("a\u{200B}b"), vec![IDENT]);
    assert_eq!(kinds("𝔘nicode"), vec![IDENT]);
}

#[test]
fn operators_split_greater_than() {
    assert_eq!(kinds(">>>="), vec![GT, GT, GT, EQ]);
    assert_eq!(kinds(">>"), vec![GT, GT]);
    assert_eq!(
        kinds("<<= << <= -> :: ... @ != == && || ++ -- += -= *= /= %= &= |= ^="),
        vec![
            SHLEQ, SHL, LTEQ, ARROW, COLON2, ELLIPSIS, AT, NEQ, EQ2, AMP2, PIPE2, PLUS2, MINUS2,
            PLUSEQ, MINUSEQ, STAREQ, SLASHEQ, PERCENTEQ, AMPEQ, PIPEEQ, CARETEQ
        ]
    );
}

#[test]
fn numbers() {
    assert_eq!(
        kinds("0 07 0x1F 0b101 1_000 1L 0xFFL 1.0 1. .5 1e10 1f 1d 0x1.8p1 0x1p-2f 1e-3D"),
        vec![
            INT_LITERAL,
            INT_LITERAL,
            INT_LITERAL,
            INT_LITERAL,
            INT_LITERAL,
            LONG_LITERAL,
            LONG_LITERAL,
            DOUBLE_LITERAL,
            DOUBLE_LITERAL,
            DOUBLE_LITERAL,
            DOUBLE_LITERAL,
            FLOAT_LITERAL,
            DOUBLE_LITERAL,
            DOUBLE_LITERAL,
            FLOAT_LITERAL,
            DOUBLE_LITERAL
        ]
    );
    assert_eq!(texts("1.foo"), vec!["1.f", "oo"]);
    assert_eq!(texts("1..2"), vec!["1.", ".2"]);
}

#[test]
fn number_errors() {
    assert_eq!(error_keys("0x"), vec![messages::INVALID_HEX_NUMBER.code]);
    assert_eq!(error_keys("0b"), vec![messages::INVALID_BINARY_NUMBER.code]);
    assert_eq!(error_keys("1_"), vec![messages::ILLEGAL_UNDERSCORE.code]);
    assert_eq!(error_keys("0x_1"), vec![messages::ILLEGAL_UNDERSCORE.code]);
    assert_eq!(error_keys("1e"), vec![messages::MALFORMED_FP_LIT.code]);
    assert_eq!(error_keys("0x1.0"), vec![messages::MALFORMED_FP_LIT.code]);
    assert_eq!(error_keys("1._5"), vec![messages::ILLEGAL_UNDERSCORE.code]);
    assert!(error_keys("0_7 1__2 0x1_F").is_empty());
}

#[test]
fn integer_values() {
    assert_eq!(int_literal_value("0", false), Ok(0));
    assert_eq!(int_literal_value("2147483647", false), Ok(i32::MAX));
    assert_eq!(
        int_literal_value("2147483648", false),
        Err(IntLiteralError::TooLarge)
    );
    assert_eq!(int_literal_value("2147483648", true), Ok(i32::MIN));
    assert_eq!(int_literal_value("0xFFFFFFFF", false), Ok(-1));
    assert_eq!(
        int_literal_value("0x1FFFFFFFF", false),
        Err(IntLiteralError::TooLarge)
    );
    assert_eq!(int_literal_value("0b1010", false), Ok(10));
    assert_eq!(int_literal_value("0777", false), Ok(511));
    assert_eq!(int_literal_value("1_000_000", false), Ok(1_000_000));
    assert_eq!(
        int_literal_value("09", false),
        Err(IntLiteralError::IllegalDigit {
            radix: 8,
            offset: 1
        })
    );
    assert_eq!(
        int_literal_value("0b102", false),
        Err(IntLiteralError::IllegalDigit {
            radix: 2,
            offset: 4
        })
    );
    assert_eq!(
        long_literal_value("9223372036854775807L", false),
        Ok(i64::MAX)
    );
    assert_eq!(
        long_literal_value("9223372036854775808L", true),
        Ok(i64::MIN)
    );
    assert_eq!(
        long_literal_value("9223372036854775808L", false),
        Err(IntLiteralError::TooLarge)
    );
    assert_eq!(long_literal_value("0xFFFFFFFFFFFFFFFFL", false), Ok(-1));
    assert_eq!(int_literal_value("\\u0031\\u0032", false), Ok(12));
}

#[test]
fn float_values() {
    assert_eq!(double_literal_value("1.5"), Ok(1.5));
    assert_eq!(double_literal_value("1e3"), Ok(1000.0));
    assert_eq!(double_literal_value(".25d"), Ok(0.25));
    assert_eq!(double_literal_value("1_0.0_1"), Ok(10.01));
    assert_eq!(float_literal_value("3.4028235e38f"), Ok(f32::MAX));
    assert_eq!(double_literal_value("0x1.8p1"), Ok(3.0));
    assert_eq!(double_literal_value("0x1p-1074"), Ok(f64::from_bits(1)));
    assert_eq!(double_literal_value("0x1.fffffffffffffp1023"), Ok(f64::MAX));
    assert_eq!(double_literal_value("0x.8p1"), Ok(1.0));
    assert_eq!(float_literal_value("0x1p-149f"), Ok(f32::from_bits(1)));
    assert_eq!(float_literal_value("0x1.fffffeP+127f"), Ok(f32::MAX));
    assert_eq!(double_literal_value("0x1.00000000000008p0"), Ok(1.0));
    assert_eq!(
        double_literal_value("0x1.00000000000018p0"),
        Ok(f64::from_bits(1.0f64.to_bits() + 2))
    );
    assert_eq!(
        double_literal_value("0x1.000000000000080001p0"),
        Ok(f64::from_bits(1.0f64.to_bits() + 1))
    );
    assert_eq!(
        double_literal_value("1e999"),
        Err(FloatLiteralError::TooLarge)
    );
    assert_eq!(
        double_literal_value("1e-999"),
        Err(FloatLiteralError::TooSmall)
    );
    assert_eq!(
        float_literal_value("1e39f"),
        Err(FloatLiteralError::TooLarge)
    );
    assert_eq!(double_literal_value("0.0e-999"), Ok(0.0));
    assert_eq!(double_literal_value("0x0p0"), Ok(0.0));
    assert_eq!(
        double_literal_value("0x1p1024"),
        Err(FloatLiteralError::TooLarge)
    );
    assert_eq!(
        double_literal_value("0x1p-1080"),
        Err(FloatLiteralError::TooSmall)
    );
}

#[test]
fn char_and_string_values() {
    assert_eq!(char_literal_value("'a'"), Some('a' as u16));
    assert_eq!(char_literal_value("'\\n'"), Some(10));
    assert_eq!(char_literal_value("'\\''"), Some(39));
    assert_eq!(char_literal_value("'\\377'"), Some(255));
    assert_eq!(char_literal_value("'\\0'"), Some(0));
    assert_eq!(char_literal_value("'\\s'"), Some(32));
    assert_eq!(char_literal_value("'\\u0041'"), Some(65));
    assert_eq!(char_literal_value("'\\uuuu0041'"), Some(65));
    assert_eq!(char_literal_value("'\\u005c\\u005c'"), Some(92));
    assert_eq!(string_literal_value("\"a\\tb\""), utf16("a\tb"));
    assert_eq!(string_literal_value("\"\\477\""), utf16("'7"));
    assert_eq!(string_literal_value("\"\\1234\""), utf16("S4"));
    assert_eq!(string_literal_value("\"\\\\u0041\""), utf16("\\u0041"));
    assert_eq!(string_literal_value("\"\\uD83D\\uDE00\""), utf16("😀"));
    assert_eq!(string_literal_value("\"\\uD800\""), vec![0xD800]);
    assert_eq!(string_literal_value("\"\\u0041\""), utf16("A"));
}

#[test]
fn text_blocks() {
    let tb = "\"\"\"\n    hello\n      world\n    \"\"\"";
    assert_eq!(kinds(tb), vec![TEXT_BLOCK]);
    assert_eq!(text_block_value(tb), utf16("hello\n  world\n"));
    let tb = "\"\"\"\n    hello\n    world\"\"\"";
    assert_eq!(text_block_value(tb), utf16("hello\nworld"));
    let tb = "\"\"\"\n  a  \n  b\\s\n  c\\\n  d\n  \"\"\"";
    assert_eq!(text_block_value(tb), utf16("a\nb \ncd\n"));
    let tb = "\"\"\"\r\n  x\r\n  \"\"\"";
    assert_eq!(text_block_value(tb), utf16("x\n"));
    let tb = "\"\"\"   \n\"\"\"";
    assert_eq!(text_block_value(tb), Vec::<u16>::new());
    let tb = "\"\"\"\n    a\n  \"\"\"";
    assert_eq!(text_block_value(tb), utf16("  a\n"));
    let tb = "\"\"\"\n  \\\"\"\"\n  \"\"\"";
    assert_eq!(text_block_value(tb), utf16("\"\"\"\n"));
    let tb = "\"\"\"\n\ttab\n\t\"\"\"";
    assert_eq!(text_block_value(tb), utf16("tab\n"));
}

#[test]
fn text_block_errors() {
    assert_eq!(
        error_keys("\"\"\"abc\"\"\""),
        vec![
            messages::ILLEGAL_TEXT_BLOCK_OPEN.code,
            messages::ILLEGAL_TEXT_BLOCK_OPEN.code
        ]
    );
    assert_eq!(
        usize::from(tokenize("\"\"\" abc").errors()[0].range.start()),
        4
    );
    assert_eq!(
        error_keys("\"\"\"\nabc"),
        vec![messages::UNCLOSED_TEXT_BLOCK.code]
    );
    assert_lossless("\"\"\"\nabc\nmore");
    assert_eq!(kinds("\"\"\"\nabc\nx"), vec![ERROR_TOKEN, IDENT]);
}

#[test]
fn literal_errors() {
    assert_eq!(error_keys("\"abc"), vec![messages::UNCLOSED_STR_LIT.code]);
    assert_eq!(
        error_keys("\"abc\ndef\""),
        vec![
            messages::UNCLOSED_STR_LIT.code,
            messages::UNCLOSED_STR_LIT.code
        ]
    );
    assert_eq!(error_keys("''"), vec![messages::EMPTY_CHAR_LIT.code]);
    assert_eq!(
        error_keys("'ab'"),
        vec![
            messages::UNCLOSED_CHAR_LIT.code,
            messages::UNCLOSED_CHAR_LIT.code
        ]
    );
    assert_eq!(error_keys("'\\q'"), vec![messages::ILLEGAL_ESC_CHAR.code]);
    assert_eq!(error_keys("\"\\q\""), vec![messages::ILLEGAL_ESC_CHAR.code]);
    assert_eq!(
        error_keys("'😀'"),
        vec![messages::CHAR_LITERAL_MULTIPLE_SURROGATES.code]
    );
    assert_eq!(error_keys("/* abc"), vec![messages::UNCLOSED_COMMENT.code]);
    assert_eq!(error_keys("#"), vec![messages::ILLEGAL_CHAR.code]);
    assert_eq!(tokenize("#").errors()[0].args, vec!["#".to_string()]);
    assert_eq!(
        tokenize("\u{7}").errors()[0].args,
        vec!["\\u0007".to_string()]
    );
    assert_eq!(error_keys("a..b"), vec![messages::ILLEGAL_DOT.code]);
}

#[test]
fn comments_are_trivia() {
    let lexed = tokenize("a // line\n/* block */ /** doc */ /**/ /// md\nb");
    let all: Vec<SyntaxKind> = (0..lexed.len()).map(|i| lexed.kind(i)).collect();
    assert_eq!(
        all,
        vec![
            IDENT,
            WHITESPACE,
            LINE_COMMENT,
            WHITESPACE,
            BLOCK_COMMENT,
            WHITESPACE,
            DOC_COMMENT,
            WHITESPACE,
            DOC_COMMENT,
            WHITESPACE,
            DOC_LINE_COMMENT,
            WHITESPACE,
            IDENT
        ]
    );
}

#[test]
fn unicode_escapes_before_lexing() {
    let text = "\\u0063lass A \\u007B\\u007D";
    assert_eq!(kinds(text), vec![CLASS_KW, IDENT, L_BRACE, R_BRACE]);
    assert_eq!(texts(text), vec!["\\u0063lass", "A", "\\u007B", "\\u007D"]);
    assert_lossless(text);
    assert_eq!(kinds("\\uuu0061"), vec![IDENT]);
    assert_eq!(kinds("\"\\\\u0022\""), vec![STRING_LITERAL]);
    assert_eq!(texts("\"\\\\u0022\""), vec!["\"\\\\u0022\""]);
    assert_eq!(kinds("\\u005c\\u0041"), vec![ERROR_TOKEN, IDENT]);
    assert_eq!(kinds("\\u005cu0041"), vec![ERROR_TOKEN, IDENT]);
    let lexed = tokenize("\\u0076ar x");
    assert_eq!(lexed.contextual_kind(0), VAR_KW);
    let text = "\\uD835\\uDD18nicode \\uD835x";
    assert_eq!(kinds(text), vec![IDENT, ERROR_TOKEN, IDENT]);
    assert_eq!(texts(text), vec!["\\uD835\\uDD18nicode", "\\uD835", "x"]);
    assert_lossless(text);
    let text = "// comment \\u000a int x;";
    assert_eq!(kinds(text), vec![INT_KW, IDENT, SEMICOLON]);
    assert_lossless(text);
}

#[test]
fn lexer_errors_follow_javac_emission_order_and_token_kinds() {
    assert_eq!(
        error_keys("'\\u00';"),
        vec![
            messages::ILLEGAL_UNICODE_ESC.code,
            messages::EMPTY_CHAR_LIT.code
        ]
    );
    assert_eq!(kinds("'\\u00';"), vec![ERROR_TOKEN, SEMICOLON]);
    assert_eq!(kinds("0x.p1"), vec![ERROR_TOKEN, IDENT]);
    assert_eq!(kinds("\"a\\qb\" x"), vec![ERROR_TOKEN, IDENT]);
    assert_eq!(kinds("'ab'"), vec![ERROR_TOKEN, IDENT, ERROR_TOKEN]);
    assert_eq!(kinds("\"\"\"abc"), vec![ERROR_TOKEN, IDENT]);
    assert_eq!(kinds("0x1.0 1e"), vec![DOUBLE_LITERAL, DOUBLE_LITERAL]);
    assert_eq!(kinds("٣٤ x٣"), vec![INT_LITERAL, IDENT]);
    let lexed = tokenize("٣٤");
    let starts: Vec<usize> = lexed
        .errors()
        .iter()
        .map(|e| usize::from(e.range.start()))
        .collect();
    assert_eq!(starts, vec![0, 2]);
    assert!(
        lexed
            .errors()
            .iter()
            .all(|e| e.key == messages::ILLEGAL_NONASCII_DIGIT)
    );
}

#[test]
fn broken_unicode_escape() {
    let text = "a\\u00g1b";
    assert_eq!(error_keys(text), vec![messages::ILLEGAL_UNICODE_ESC.code]);
    assert_lossless(text);
    assert_eq!(
        error_keys("\"\\uＡＡＡＡ\""),
        vec![messages::ILLEGAL_UNICODE_ESC.code]
    );
    let lexed = tokenize("\\ud801 x");
    assert_eq!(lexed.errors()[0].key, messages::ILLEGAL_CHAR);
    assert_eq!(lexed.errors()[0].args, vec!["\\ud801".to_string()]);
}

#[test]
fn eoi_at_end_is_trivia() {
    assert_eq!(
        kinds("class A {}\u{1A}"),
        vec![CLASS_KW, IDENT, L_BRACE, R_BRACE]
    );
    assert!(error_keys("class A {}\u{1A}").is_empty());
}

#[test]
fn lexing_is_lossless_on_garbage() {
    for text in [
        "\"\\",
        "'",
        "'\\",
        "0x.p",
        "\\u",
        "\\uXYZW",
        "/*/",
        "\"\"\"",
        "\"\"\"\n\\",
        "1e+",
        "@#$%^&*()",
        "\u{FEFF}class",
    ] {
        assert_lossless(text);
    }
}
