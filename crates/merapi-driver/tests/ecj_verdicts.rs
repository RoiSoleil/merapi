use std::fs;
use std::process::Command;

use merapi_testkit::jdk;

fn check(source: &str, expected: &[(usize, &str)]) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let path = work.path().join("C.java");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .args(["--mode=ecj", "-21", "-nowarn", "-proc:none", "-d"])
        .arg(work.path())
        .arg(&path)
        .env("JAVA_HOME", &jdk.home)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let found: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let (_, at) = l.split_once(" (at line ")?;
            Some((at.trim_end_matches(')').parse().ok()?, *lines.get(i + 3)?))
        })
        .collect();
    assert_eq!(found.len(), expected.len(), "{text}");
    for ((line, message), (expected_line, expected_message)) in found.iter().zip(expected) {
        assert_eq!(line, expected_line, "{text}");
        assert!(message.contains(expected_message), "{text}");
    }
}

#[test]
fn var_as_a_return_type_like_ecj() {
    check(
        r#"class V { static var os() { return 1; } }
class C { int a =
 V.os();
}
"#,
        &[
            (1, r#"'var' is not allowed here"#),
            (
                3,
                r#"The method os() from the type V refers to the missing type var"#,
            ),
        ],
    );
}
