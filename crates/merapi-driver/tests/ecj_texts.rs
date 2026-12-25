use std::fs;
use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

#[test]
fn outputs_match_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ecj_texts");
    let mut cases: Vec<_> = fs::read_dir(root).unwrap().flatten().collect();
    cases.sort_by_key(|c| c.file_name());
    let mut failures = Vec::new();
    for case in cases {
        let read = |name| fs::read_to_string(case.path().join(name)).unwrap_or_default();
        let expected = read("expected").replace("\r\n", "\n");
        let work = tempfile::tempdir().unwrap();
        let mut sources = Vec::new();
        for file in fs::read_dir(case.path()).unwrap().flatten() {
            let name = file.file_name().into_string().unwrap();
            if name.ends_with(".java") || name.ends_with(".prefs") {
                let text = fs::read_to_string(file.path()).unwrap();
                fs::write(work.path().join(&name), text.replace("\r\n", "\n")).unwrap();
            }
            if name.ends_with(".java") {
                sources.push(name);
            }
        }
        sources.sort();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .args(["--mode=ecj", "-proc:none", "-cp", ".", "-d", "out"])
            .args(read("options").split_whitespace())
            .args(sources)
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stderr).unwrap();
        let mut found = format!("{}\n", output.status.success());
        for line in text.lines() {
            match line.split_once(" in ").zip(line.rsplit_once(['/', '\\'])) {
                Some(((kind, _), (_, file))) if line.contains(".java (at line ") => {
                    found += &format!("{kind} in {file}\n");
                }
                _ => found += &format!("{line}\n"),
            }
        }
        if found != expected {
            failures.push(format!(
                "{:?}\n{found}--- expected\n{expected}",
                case.file_name()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn incomplete_module_names_are_reported() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    for body in [
        "uses ;",
        "provides p.S with p.A, ",
        "provides p.S with ",
        "provides , with p.A;",
        "requires ;",
        "exports ;",
        "opens p to ;",
    ] {
        let work = tempfile::tempdir().unwrap();
        let text = format!("module m {{ {body} }}");
        fs::write(work.path().join("module-info.java"), text).unwrap();
        for mode in ["ecj", "javac"] {
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .arg(format!("--mode={mode}"))
                .args(["--release", "21", "-d", "out", "module-info.java"])
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stderr);
            assert!(text.contains(" error"), "{body}: {output:?}");
            assert!(!text.contains("panicked"), "{body}: {text}");
            assert!(!output.status.success(), "{body}: {text}");
        }
    }
}
