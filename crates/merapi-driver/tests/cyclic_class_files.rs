use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn cycle_through_a_class_file_matches_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(root, "old/p/A.java", "package p;\npublic class A {}\n");
    write(
        root,
        "old/q/B.java",
        "package q;\npublic class B extends p.A {}\n",
    );
    let status = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-d", "lib", "old/p/A.java", "old/q/B.java"])
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::remove_file(root.join("lib/p/A.class")).unwrap();
    write(
        root,
        "src/p/A.java",
        "package p;\npublic class A extends q.B {}\n",
    );
    let run = |command: &mut Command, out: &str| {
        command
            .current_dir(root)
            .args(["-d", out, "-cp", "lib", "src/p/A.java"])
            .output()
            .unwrap()
    };
    let expected = run(&mut Command::new(jdk.javac()), "javac-out");
    let actual = run(
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .arg("--mode=javac")
            .env("JAVA_HOME", &jdk.home),
        "merapi-out",
    );
    assert_eq!(expected.status.code(), actual.status.code());
    assert_eq!(
        String::from_utf8_lossy(&expected.stderr),
        String::from_utf8_lossy(&actual.stderr)
    );
}
