use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

fn merapi(jdk: &jdk::Jdk, root: &Path, mode: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command
        .current_dir(root)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("JDK_JAVAC_OPTIONS");
    if !mode.is_empty() {
        command.arg(format!("--mode={mode}"));
    }
    command
}

#[test]
fn duplicate_source_argument_compiles_once() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/Duplicate.java"),
        "public class Duplicate { }\n",
    )
    .unwrap();
    let absolute = root.join("src/Duplicate.java");
    let output = merapi(&jdk, root, "javac")
        .args(["-d", "out"])
        .arg("src/Duplicate.java")
        .arg(&absolute)
        .arg("src/../src/Duplicate.java")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.join("out/Duplicate.class").is_file());
    assert_eq!(std::fs::read_dir(root.join("out")).unwrap().count(), 1);
}

#[test]
fn duplicate_source_argument_compiles_once_by_default() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("Duplicate.java"), "public class Duplicate { }\n").unwrap();
    let output = merapi(&jdk, root, "")
        .args(["-d", "out", "Duplicate.java", "./Duplicate.java"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.join("out/Duplicate.class").is_file());
}

#[test]
fn ecj_mode_keeps_duplicate_source_arguments() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("Duplicate.java"), "public class Duplicate { }\n").unwrap();
    let output = merapi(&jdk, root, "ecj")
        .args(["-d", "out", "Duplicate.java", "Duplicate.java"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Duplicate"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
