use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk;

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "java") {
            out.push(path);
        }
    }
}

fn runs(name: &str, modes: &[&str]) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ecj_execution");
    let case = root.join(name);
    let mut files = Vec::new();
    sources(&case, &mut files);
    files.sort();
    let expected = std::fs::read_to_string(case.join("expected.txt")).unwrap();
    let options = std::fs::read_to_string(case.join("options")).unwrap_or_default();
    for mode in modes {
        let work = tempfile::tempdir().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command.arg(format!("--mode={mode}"));
        if *mode == "ecj" {
            command.arg("-21").args(options.split_whitespace());
        }
        let output = command
            .args(["-nowarn", "-proc:none", "-d"])
            .arg(work.path())
            .args(&files)
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        let proceeds = options.contains("-proceedOnError");
        assert_eq!(output.status.success(), !proceeds, "{name} {mode}: {text}");
        let run = Command::new(jdk.java())
            .arg("-cp")
            .arg(work.path())
            .arg("Main")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
        let errors = String::from_utf8_lossy(&run.stderr);
        assert_eq!(shown, expected, "{name} {mode}: {text}{errors}");
    }
}

#[test]
fn suppressed_optional_errors_do_not_stop_the_compilation() {
    runs("suppressed_errors", &["ecj"]);
}
