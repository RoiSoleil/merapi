use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use merapi_testkit::jdk;

fn java_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            java_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "java") {
            out.push(path);
        }
    }
}

#[test]
fn header_reentrant_inner_classes_compile_without_hanging() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: hang test skipped");
        return;
    };
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/basic");
    for name in [
        "header-reentrant-inner-supertype",
        "header-reentrant-inner-type-arg",
        "header-reentrant-inner-self",
        "header-reentrant-tagcloud",
    ] {
        let mut sources = Vec::new();
        java_sources(&fixtures.join(name).join("src"), &mut sources);
        let out = tempfile::tempdir().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .env("JAVA_HOME", &jdk.home)
            .arg("-d")
            .arg(out.path())
            .args(&sources)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if start.elapsed() > Duration::from_secs(60) {
                child.kill().unwrap();
                child.wait().unwrap();
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let status = status.unwrap_or_else(|| panic!("merapi hung on {name}"));
        assert!(status.success(), "merapi failed on {name}");
    }
}
