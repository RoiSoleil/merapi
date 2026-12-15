use std::process::Command;

use merapi_testkit::jdk;

#[test]
fn deeply_nested_expressions_compile_through_every_phase() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let depth = 20_000;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("T.java");
    std::fs::write(
        &source,
        format!(
            "class T {{ int m(int a) {{ int x = {}; String s = {}; return x + s.length(); }} }}",
            vec!["a"; depth].join(" + "),
            vec!["\"a\" + a"; depth].join(" + ")
        ),
    )
    .unwrap();
    let out = dir.path().join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .env("JAVA_HOME", jdk.home)
        .arg("-d")
        .arg(&out)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(out.join("T.class").is_file());
}

#[test]
fn long_constant_concatenations_with_field_operands_compile() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let terms = 4_000;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("C.java");
    std::fs::write(
        &source,
        format!(
            "class C {{ static final String K = \"k\"; static final String S = {}; \
             static class I {{ String s() {{ return {}; }} }} }}",
            vec!["K + \"abcdefghijklm\""; terms].join(" + "),
            ["S.length() + K + \"abcdefghijklm\""; 2].join(" + ")
        ),
    )
    .unwrap();
    let out = dir.path().join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .env("JAVA_HOME", jdk.home)
        .arg("-d")
        .arg(&out)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let class = std::fs::read(out.join("C.class")).unwrap();
    let value = "kabcdefghijklm".repeat(terms);
    assert!(class.windows(value.len()).any(|w| w == value.as_bytes()));
}
