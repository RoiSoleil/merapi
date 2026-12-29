use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

fn compile(home: &Path, mode: &str, source: &str) -> (Option<i32>, String, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("C.java");
    std::fs::write(&file, source).unwrap();
    let out = dir.path().join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .env("JAVA_HOME", home)
        .arg(format!("--mode={mode}"))
        .args(["-proc:none", "-nowarn", "-d"])
        .arg(&out)
        .arg(&file)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    let mut written: Vec<String> = std::fs::read_dir(&out)
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    written.sort();
    (output.status.code(), text, written)
}

fn errors(text: &str) -> Vec<(String, usize)> {
    let mut found: Vec<(String, usize)> = Vec::new();
    for line in text.lines() {
        if let Some((_, message)) = line.split_once(" error: ") {
            found.push((message.to_string(), usize::MAX));
        } else if line.trim() == "^"
            && let Some(last) = found.last_mut()
        {
            last.1 = line.len() - 1;
        }
    }
    found
}

fn list(n: usize, separator: &str, item: impl Fn(usize) -> String) -> String {
    (0..n).map(item).collect::<Vec<_>>().join(separator)
}

fn check(source: &str, expected: &[(&str, &str)]) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let (code, text, written) = compile(&jdk.home, "javac", source);
    let head: String = text.chars().take(400).collect();
    let line = source.lines().next().unwrap();
    let expected: Vec<(String, usize)> = expected
        .iter()
        .map(|(message, at)| (message.to_string(), line.find(at).unwrap()))
        .collect();
    assert_eq!(errors(&text), expected, "{head}");
    assert_eq!(code, Some(i32::from(!expected.is_empty())), "{head}");
    let written = written.iter().any(|name| name == "C.class");
    assert_eq!(written, expected.is_empty(), "{head}");
}

const LOCALS: &str = "too many local variables";
const DIMENSIONS: &str = "array type has too many dimensions";

fn longs(n: usize) -> String {
    list(n, " ", |i| format!("long a{i};"))
}

#[test]
fn local_variables_fill_65535_slots() {
    check(
        &format!("class C {{ void m() {{ {} }} }}", longs(32_767)),
        &[],
    );
}

#[test]
fn local_variables_of_a_method_stop_at_65535_slots() {
    check(
        &format!("class C {{ void m() {{ {} }} }}", longs(32_768)),
        &[(LOCALS, "m()")],
    );
}

#[test]
fn local_variables_of_an_initializer_stop_at_65535_slots() {
    check(
        &format!("class C {{ static {{ {} }} }}", longs(32_768)),
        &[(LOCALS, "static")],
    );
}

#[test]
fn local_variables_of_a_lambda_stop_at_65535_slots() {
    check(
        &format!("class C {{ Runnable r = () -> {{ {} }}; }}", longs(32_768)),
        &[(LOCALS, "class")],
    );
}

#[test]
fn temporaries_stop_at_65535_slots() {
    check(
        &format!(
            "class C {{ void m() {{ {} int b; try {{ m(); }} finally {{ m(); }} }} }}",
            longs(32_767)
        ),
        &[(LOCALS, "m()")],
    );
}

#[test]
fn every_method_beyond_a_limit_is_reported() {
    let longs = longs(32_768);
    let code = "x++; ".repeat(6_554);
    check(
        &format!("class C {{ int x; void p() {{ {code} }} void m() {{ {longs} }} }}"),
        &[("code too large", "p()"), (LOCALS, "m()")],
    );
}

#[test]
fn ecj_mode_refuses_too_many_local_variables() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let longs = longs(32_768);
    let source = format!("class C {{ void m() {{ {longs} }} }}");
    let (code, text, written) = compile(&jdk.home, "ecj", &source);
    let head: String = text.chars().take(400).collect();
    let expected = if cfg!(windows) { -1 } else { 255 };
    assert_eq!(code, Some(expected), "{head}");
    assert!(text.contains(LOCALS), "{head}");
    assert!(written.is_empty());
}

#[test]
fn array_types_in_code_stop_at_255_dimensions() {
    let bodies: [(&str, &str); 7] = [
        ("void m() { int@ x; }", "x;"),
        ("Object m(Object o) { return (int@) o; }", "(int["),
        (
            "boolean m(Object o) { return o instanceof int@; }",
            "instanceof",
        ),
        (
            "boolean m(Object o) { return o instanceof int@ a; }",
            "int[",
        ),
        ("Object o = int@.class;", ".class"),
        ("Object o = new int@ { };", "{ };"),
        (
            "java.util.function.IntFunction<Object> f = int@::new;",
            "int[",
        ),
    ];
    for (body, at) in bodies {
        let source = |n| format!("class C {{ {} }}", body.replace('@', &"[]".repeat(n)));
        check(&source(255), &[]);
        check(&source(256), &[(DIMENSIONS, at)]);
    }
}

#[test]
fn captured_variables_count_as_lambda_parameters() {
    let source = |n| {
        format!(
            "class C {{ interface F {{ void f({}); }} void m() {{ {} F f = ({}) -> {{ int s = {}; }}; }} }}",
            list(200, ", ", |i| format!("int a{i}")),
            list(n, " ", |i| format!("int c{i} = hashCode();")),
            list(200, ", ", |i| format!("b{i}")),
            list(n, " + ", |i| format!("c{i}"))
        )
    };
    check(&source(55), &[]);
    check(&source(56), &[("too many parameters", "class")]);
}

const STRING: &str = "constant string too long";

#[test]
fn string_constants_are_reported_at_their_expression() {
    let long = "a".repeat(65_535);
    let half = "a".repeat(40_000);
    let sources = [
        ("static final String S = \"@\";", "\"a"),
        ("String s = \"@\";", "\"a"),
        ("void m() { final String s = \"@\"; }", "\"a"),
        ("void m(String s) { m(\"@\"); }", "\"a"),
        ("void m(String s) { switch (s) { case \"@\": } }", "switch"),
        (
            "static final String K = \"k\"; String s = \"%\" + \"%\";",
            "\"a",
        ),
        (
            "static final String K = \"k\"; String s = K + \"%\" + \"%\";",
            "\"a",
        ),
        (
            "static final String K = \"k\"; String s = \"%\" + \"%\" + K;",
            "K;",
        ),
        ("String s = (\"%\") + \"%\";", "+"),
    ];
    for (body, at) in sources {
        let body = body.replace('@', &long).replace('%', &half);
        check(&format!("class C {{ {body} }}"), &[(STRING, at)]);
    }
    let shorter = "a".repeat(65_534);
    check(
        &format!(
            "class C {{ static final String S = \"{shorter}\"; void m(String s) {{ switch (s) {{ case S: }} }} }}"
        ),
        &[],
    );
}

#[test]
fn strings_with_too_many_bytes_are_reported_at_the_class() {
    let message = |start: &str| {
        format!("UTF8 representation for string \"{start}...\" is too long for the constant pool")
    };
    let wide = "\u{e9}".repeat(40_000);
    check(
        &format!("final class C {{ String s = \"{wide}\"; }}"),
        &[(&message(&"\u{e9}".repeat(20)), "class")],
    );
    let start = ["\u{fffd}\u{fffd}"; 7].join("a");
    let pairs = "\\uD83D\\uDE00a".repeat(20_000);
    check(
        &format!("final class C {{ String s = \"{pairs}\"; }}"),
        &[(&message(&start), "class")],
    );
}

#[test]
fn too_many_constants_are_reported_at_the_class() {
    let values = list(33_000, ",", |i| format!("{i}.5"));
    check(
        &format!("@A({{{values}}}) final class C {{ }} @interface A {{ double[] value(); }}"),
        &[("too many constants", "class")],
    );
}

#[test]
fn lambda_parameters_stop_at_255_dimensions() {
    let bodies = [
        "java.util.function.Consumer<int@> f = x -> { };",
        "java.util.function.Supplier<int@> f = () -> null;",
        "java.util.function.BiConsumer<int@, int@> f = (x, y) -> { };",
    ];
    for body in bodies {
        let source = |n| format!("final class C {{ {} }}", body.replace('@', &"[]".repeat(n)));
        check(&source(255), &[]);
        check(&source(256), &[(DIMENSIONS, "class")]);
    }
}

#[test]
fn array_parameters_are_reported_with_their_method() {
    let deep = "[]".repeat(256);
    check(
        &format!("class C {{ void h(int{deep} z) {{ }} }}"),
        &[(DIMENSIONS, "h("), (DIMENSIONS, "z)")],
    );
    check(
        &format!("interface C {{ void h(int{deep} z); }}"),
        &[(DIMENSIONS, "h(")],
    );
    check(
        &format!("final record C(int{deep} z) {{ }}"),
        &[(DIMENSIONS, "z)"), (DIMENSIONS, "record")],
    );
}

#[test]
fn captured_variables_count_as_constructor_parameters() {
    let source = |n| {
        format!(
            "class C {{ void m() {{ {} class L {{ int s = {}; }} new L(); }} }}",
            list(n, " ", |i| format!("int c{i} = hashCode();")),
            list(n, " + ", |i| format!("c{i}"))
        )
    };
    check(&source(253), &[]);
    for n in [254, 255] {
        check(&source(n), &[("too many parameters", "class L")]);
    }
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let (code, text, written) = compile(&jdk.home, "ecj", &source(255));
    let expected = if cfg!(windows) { -1 } else { 255 };
    assert_eq!(code, Some(expected));
    assert!(text.contains("emulated parameter val$c253 is exceeding"));
    assert!(!text.contains("constant pool reference"));
    assert!(written.is_empty());
}

#[test]
fn the_first_long_string_of_a_class_is_reported_before_the_other_limits() {
    let long = "a".repeat(65_535);
    let deep = "[]".repeat(256);
    let string = format!("void s() {{ String s = \"{long}\"; String t = \"{long}\"; }}");
    let array = format!("void a() {{ int{deep} b; }}");
    check(
        &format!("class C {{ {string} {array} }}"),
        &[(STRING, "\"a"), (DIMENSIONS, "b;")],
    );
    check(
        &format!("class C {{ {array} {string} }}"),
        &[(DIMENSIONS, "b;")],
    );
    check(
        &format!("class C {{ {array} static final String S = \"{long}\"; }}"),
        &[(STRING, "\"a"), (DIMENSIONS, "b;")],
    );
    check(
        &format!("class C {{ void m(java.util.List<int{deep}> l) {{ var v = l.get(0); }} }}"),
        &[(DIMENSIONS, "(0)"), (DIMENSIONS, "v =")],
    );
}

#[test]
fn the_generation_stops_after_a_class_beyond_a_limit() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let method = |name: &str| format!("void m() {{ int{} {name}; }}", "[]".repeat(256));
    let source = format!(
        "class A {{ }}\nclass C {{ {}\n class I {{ {}\n class J {{ {} }} }} class K {{ }} }}\nclass D {{ {} }}\nclass E {{ }}",
        method("c"),
        method("i"),
        method("j"),
        method("d")
    );
    let (code, text, written) = compile(&jdk.home, "javac", &source);
    assert_eq!(code, Some(1));
    let lines: Vec<&str> = text
        .lines()
        .filter_map(|line| line.split_once("C.java:")?.1.split_once(": error"))
        .map(|(line, _)| line)
        .collect();
    assert_eq!(lines, ["4", "3", "2"], "{}", errors(&text).len());
    assert_eq!(written, ["A.class"]);
    let (_, _, written) = compile(&jdk.home, "ecj", &source);
    assert_eq!(written, ["A.class", "C$K.class", "E.class"]);
}

#[test]
fn a_pool_filled_by_the_code_is_reported_like_javac() {
    let arrays = list(7, " ", |a| {
        let values = list(5000, ",", |i| format!("{}.5", a * 5000 + i));
        format!("double[] m{a}() {{ return new double[] {{{values}}}; }}")
    });
    check(
        &format!("class C {{ {arrays} }}"),
        &[("too many constants", "class")],
    );
}
