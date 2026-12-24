use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

fn error_lines(jdk: &jdk::Jdk, name: &str) -> Vec<usize> {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ecj_poly_targets");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(sources)
        .env("JAVA_HOME", &jdk.home)
        .args(["--mode=ecj", "-21", "-proc:none", "-nowarn"])
        .args(["-maxProblems", "9999", "-d", "none", name])
        .output()
        .unwrap();
    let mut lines: Vec<usize> = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| line.split_once("(at line ")?.1.strip_suffix(')'))
        .map(|line| line.parse().unwrap())
        .collect();
    lines.dedup();
    assert_eq!(output.status.success(), lines.is_empty());
    lines
}

#[test]
fn implicit_lambdas_wait_for_the_target_type_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(error_lines(&jdk, "Accepted.java"), Vec::<usize>::new());
    let expected: Vec<usize> = include_str!("ecj_poly_targets/Rejected.java")
        .lines()
        .enumerate()
        .filter(|(_, line)| line.starts_with("    static void m"))
        .map(|(index, _)| index + 1)
        .collect();
    assert_eq!(error_lines(&jdk, "Rejected.java"), expected);
}
