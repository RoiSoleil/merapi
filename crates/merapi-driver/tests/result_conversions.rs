use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk::{self, Jdk};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/basic")
        .join(name)
        .join("src/Main.java")
}

fn compile(mut command: Command, source: &Path, out: &Path) -> Vec<u8> {
    fs::create_dir_all(out).unwrap();
    let status = command
        .args(["-g:none", "-d"])
        .arg(out)
        .arg(source)
        .status()
        .unwrap();
    assert!(status.success());
    fs::read(out.join("Main.class")).unwrap()
}

fn merapi(jdk: &Jdk) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command.arg("--mode=javac").env("JAVA_HOME", &jdk.home);
    command
}

#[test]
fn results_are_converted_in_each_branch_like_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let source = fixture("conditional-switch-conversions");
    let work = tempfile::tempdir().unwrap();
    let expected = compile(
        Command::new(jdk.javac()),
        &source,
        &work.path().join("javac"),
    );
    let actual = compile(merapi(&jdk), &source, &work.path().join("merapi"));
    assert!(actual == expected, "Main.class differs from javac's");
}

#[test]
fn rounding_result_types_are_not_skipped() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let source = fixture("conditional-switch-rounding");
    let work = tempfile::tempdir().unwrap();
    compile(merapi(&jdk), &source, work.path());
    let output = Command::new(jdk.java())
        .args(["-Xverify:all", "-cp"])
        .arg(work.path())
        .arg("Main")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "1.6777216E7",
            "1.6777216E7",
            "1.6777216E7",
            "16777216",
            "9007199254740992",
            "1.6777216E7",
            "1.6777216E7",
            "1.6777216E7",
        ]
    );
}

#[test]
fn null_switch_results_do_not_convert_to_primitives() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let null = "switch (n) { case 0 -> null; default -> null; }";
    for (name, body) in [
        ("Then", format!("long o = p ? {null} : b;")),
        ("Else", format!("double o = p ? b : {null};")),
        ("Condition", format!("boolean o = p ? {null} : p;")),
    ] {
        let source = work.path().join(format!("{name}.java"));
        fs::write(
            &source,
            format!("class {name} {{ void m(boolean p, int n, byte b) {{ {body} }} }}\n"),
        )
        .unwrap();
        for mode in ["--mode=javac", "--mode=ecj"] {
            let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .args([mode, "--release", "21", "-d"])
                .arg(work.path())
                .arg(&source)
                .env("JAVA_HOME", &jdk.home)
                .output()
                .unwrap()
                .status;
            assert_eq!(status.code().map(|c| c != 0), Some(true), "{name} {mode}");
        }
    }
}

#[test]
fn null_switch_results_are_accepted_in_ecj_conditions() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("C.java");
    let null = "switch (n) { case 0 -> null; default -> null; }";
    fs::write(
        &source,
        format!(
            "class C {{ void m(boolean p, int n, Boolean b) {{ if (p ? {null} : p) return; if (switch (n) {{ case 0 -> b; default -> null; }}) return; }} }}\n"
        ),
    )
    .unwrap();
    for (mode, accepted) in [("--mode=javac", false), ("--mode=ecj", true)] {
        let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .args([mode, "--release", "21", "-d"])
            .arg(work.path())
            .arg(&source)
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap()
            .status;
        assert_eq!(status.success(), accepted, "{mode}");
    }
}
