use merapi_diag::{Diagnostic, Emitter, Format, MessageKey, Mode};
use merapi_span::{SourceMap, Span, TextRange, TextSize};

const SIMPLE: MessageKey = MessageKey {
    code: "E0001",
    merapi: "bad",
    javac: "bad",
    ecj: "bad",
    raw: "",
};

const CANNOT_FIND_METHOD: MessageKey = MessageKey {
    code: "E0100",
    merapi: "cannot find method `{0}` in class `{1}`",
    javac: "cannot find symbol\n  symbol:   method {0}()\n  location: class {1}",
    ecj: "The method {0}() is undefined for the type {1}",
    raw: "compiler.err.cant.resolve.location.args: kindname.method, {0}, , , (compiler.misc.location: kindname.class, {1}, null)",
};

fn fixture() -> (SourceMap, Diagnostic) {
    let sources = SourceMap::new();
    let text = "public class A {\n\tvoid m() {\n\t\tfoo();\n    }\n}\n";
    let file = sources.add("A.java", text);
    let start = text.find("foo").unwrap() as u32;
    let span = Span::new(
        file,
        TextRange::at(TextSize::from(start), TextSize::from(3)),
    );
    let diagnostic = Diagnostic::error(CANNOT_FIND_METHOD)
        .arg("foo")
        .arg("A")
        .label(span, "not found in this scope");
    (sources, diagnostic)
}

#[test]
fn javac_format_matches_javac() {
    let (sources, diagnostic) = fixture();
    let mut emitter = Emitter::new(Mode::Javac, Format::Javac);
    let out = emitter.emit(&diagnostic, &sources) + &emitter.summary();
    assert_eq!(
        out,
        "A.java:3: error: cannot find symbol\n\t\tfoo();\n\t\t^\n  symbol:   method foo()\n  location: class A\n1 error\n"
    );
}

#[test]
fn raw_format_matches_raw_diagnostic_formatter() {
    let (sources, diagnostic) = fixture();
    let mut emitter = Emitter::new(Mode::Javac, Format::Raw);
    let out = emitter.emit(&diagnostic, &sources) + &emitter.summary();
    assert_eq!(
        out,
        "A.java:3:17: compiler.err.cant.resolve.location.args: kindname.method, foo, , , \
         (compiler.misc.location: kindname.class, A, null)\n1 error\n"
    );
}

#[test]
fn ecj_format_matches_ecj() {
    let (sources, diagnostic) = fixture();
    let mut emitter = Emitter::new(Mode::Ecj, Format::Ecj);
    let out = emitter.emit(&diagnostic, &sources) + &emitter.summary();
    let path = std::path::absolute("A.java").unwrap();
    assert_eq!(
        out,
        format!(
            "----------\n1. ERROR in {} (at line 3)\n\tfoo();\n\t^^^\nThe method foo() is undefined for the type A\n----------\n1 problem (1 error)\n",
            path.display()
        )
    );
}

#[test]
fn human_format() {
    let (sources, diagnostic) = fixture();
    let mut emitter = Emitter::new(Mode::Merapi, Format::Human { color: false });
    let out = emitter.emit(&diagnostic, &sources) + &emitter.summary();
    assert_eq!(
        out,
        "error[E0100]: cannot find method `foo` in class `A`\n --> A.java:3:3\n  |\n3 |         foo();\n  |         ^^^ not found in this scope\n\nerror: aborting due to 1 previous error\n"
    );
}

#[test]
fn ecj_numbering_and_separators() {
    let (sources, diagnostic) = fixture();
    let mut emitter = Emitter::new(Mode::Ecj, Format::Ecj);
    let first = emitter.emit(&diagnostic, &sources);
    let second = emitter.emit(&diagnostic, &sources);
    assert!(first.starts_with("----------\n1. ERROR"));
    assert!(second.starts_with("2. ERROR"));
    assert_eq!(emitter.summary(), "2 problems (2 errors)\n");
}

#[test]
fn ecj_mixed_summary() {
    let (sources, diagnostic) = fixture();
    let mut emitter = Emitter::new(Mode::Ecj, Format::Ecj);
    emitter.emit(&diagnostic, &sources);
    let mut warning = diagnostic.clone();
    warning.severity = merapi_diag::Severity::Warning;
    emitter.emit(&warning, &sources);
    emitter.emit(&warning, &sources);
    assert_eq!(emitter.summary(), "3 problems (1 error, 2 warnings)\n");
}

#[test]
fn empty_span_on_multibyte_char_and_crlf() {
    let sources = SourceMap::new();
    let text = "int \u{e9};\r\nint b;\r\n";
    let file = sources.add("B.java", text);
    let at_e = TextSize::from(text.find('\u{e9}').unwrap() as u32);
    let at_lf = TextSize::from(text.find('\n').unwrap() as u32);
    for offset in [at_e, at_lf] {
        let diagnostic =
            Diagnostic::error(CANNOT_FIND_METHOD).at(Span::new(file, TextRange::empty(offset)));
        for (mode, format) in [
            (Mode::Merapi, Format::Human { color: false }),
            (Mode::Javac, Format::Javac),
            (Mode::Ecj, Format::Ecj),
        ] {
            let mut emitter = Emitter::new(mode, format);
            assert!(!emitter.emit(&diagnostic, &sources).is_empty());
        }
    }
}

#[test]
fn ecj_counts_notes_as_infos() {
    let (sources, diagnostic) = fixture();
    let mut emitter = Emitter::new(Mode::Ecj, Format::Ecj);
    emitter.emit(&diagnostic, &sources);
    let mut note = diagnostic.clone();
    note.severity = merapi_diag::Severity::Note;
    assert!(emitter.emit(&note, &sources).starts_with("2. INFO"));
    assert_eq!(
        emitter.summary(),
        "2 problems (1 error, 0 warnings, 1 info)\n"
    );
}

#[test]
fn javac_layout_offsets_are_utf16() {
    let sources = SourceMap::new();
    let text = "String \u{e9} = 1;\n";
    let file = sources.add("A.java", text);
    let start = TextSize::from(text.find('1').unwrap() as u32);
    let end = start + TextSize::from(1);
    let diagnostic = Diagnostic::error(SIMPLE).at(Span::new(file, TextRange::new(start, end)));
    let mut emitter = Emitter::new(Mode::Javac, Format::Javac);
    emitter.set_layout(merapi_diag::Layout {
        pos: "%o:%s:%e:%l:%c:%_%p%m".to_string(),
        nopos: "%p%m".to_string(),
        class: "%b:%_%p%L%m".to_string(),
    });
    assert_eq!(
        emitter.emit(&diagnostic, &sources),
        format!(
            "11:11:12:1:12: error: bad\nString \u{e9} = 1;\n{}^\n",
            " ".repeat(11)
        )
    );
}

#[test]
fn javac_layout_uses_class_format_for_class_source() {
    let sources = SourceMap::new();
    let file = sources.add("lib/Foo.class", "");
    let diagnostic = Diagnostic::warning(merapi_diag::messages::NO_SOURCE_FILES).in_file(file);
    let mut emitter = Emitter::new(Mode::Javac, Format::Javac);
    emitter.set_layout(merapi_diag::Layout {
        pos: "%p%m".to_string(),
        nopos: "%p%m".to_string(),
        class: "%b:%_%p%L%m".to_string(),
    });
    assert_eq!(
        emitter.emit(&diagnostic, &sources),
        "Foo.class: warning: no source files\n"
    );
}
