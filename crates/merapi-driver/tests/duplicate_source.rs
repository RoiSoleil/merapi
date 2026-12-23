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

#[test]
fn hard_linked_sources_stay_distinct() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("A.java"), "class A { }\n").unwrap();
    std::fs::hard_link(root.join("A.java"), root.join("B.java")).unwrap();
    let output = merapi(&jdk, root, "javac")
        .args(["-d", "out", "A.java", "B.java", "./A.java"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        stderr.contains("B.java:1: error: duplicate class: A"),
        "{stderr}"
    );
    assert!(stderr.contains("\n1 error"), "{stderr}");
}

#[test]
fn duplicate_missing_source_is_reported_once() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("A.java"), "class A { }\n").unwrap();
    let output = merapi(&jdk, root, "javac")
        .args(["-d", "out", "A.java", "Missing.java", "./Missing.java"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert_eq!(stderr.matches("file not found").count(), 1, "{stderr}");
}

#[cfg(unix)]
#[test]
fn symbolic_link_to_a_source_compiles_once() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("A.java"), "class A { }\n").unwrap();
    std::os::unix::fs::symlink("A.java", root.join("Link.java")).unwrap();
    let output = merapi(&jdk, root, "javac")
        .args(["-d", "out", "A.java", "Link.java"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
#[test]
fn piped_source_given_twice_is_read_once() {
    use std::io::Write;
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::os::unix::fs::symlink("/dev/stdin", root.join("In.java")).unwrap();
    let mut child = merapi(&jdk, root, "")
        .args(["-d", "out", "--jobs=4", "In.java", "./In.java"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for i in 0..5 {
        writeln!(stdin, "class C{i} {{ }}").unwrap();
        stdin.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert_eq!(std::fs::read_dir(root.join("out")).unwrap().count(), 5);
}

#[cfg(windows)]
#[test]
fn source_names_differing_in_case_compile_once() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("Duplicate.java"), "public class Duplicate { }\n").unwrap();
    let output = merapi(&jdk, root, "javac")
        .args(["-d", "out", "Duplicate.java", "DUPLICATE.java"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
