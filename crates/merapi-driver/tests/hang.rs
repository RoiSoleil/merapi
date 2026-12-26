use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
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

fn wait(child: &mut Child) -> Option<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Some(status);
        }
        if start.elapsed() > Duration::from_secs(60) {
            child.kill().unwrap();
            child.wait().unwrap();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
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
        let status = wait(&mut child).unwrap_or_else(|| panic!("merapi hung on {name}"));
        assert!(status.success(), "merapi failed on {name}");
    }
}

#[test]
fn imports_that_complete_a_class_of_their_file_do_not_hang() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: hang test skipped");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    for (name, text) in [
        (
            "pa/E.java",
            "package pa;\npublic class E implements E, Out { }\n",
        ),
        (
            "pa/F.java",
            "package pa;\npublic interface F<A extends String<E>> extends Entry<T>, List { }\n",
        ),
        (
            "pa/Out.java",
            "package pa;\nimport static pc.D.F;\npublic class Out { public F m(F<B> p) { } }\n",
        ),
        (
            "pb/E.java",
            "import pa.*;\nclass E2 { static F m() { }\npublic class B implements Entry { } }\n",
        ),
        (
            "pc/D.java",
            "package pc;\nimport pa.E.*;\npublic class D extends Map<List> implements U { }\n",
        ),
    ] {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    for jobs in ["--jobs=1", "--jobs=4"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .env("JAVA_HOME", &jdk.home)
            .current_dir(root)
            .args([jobs, "-sourcepath", ".", "-d", "out", "pb/E.java"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let status = wait(&mut child).unwrap_or_else(|| panic!("merapi hung with {jobs}"));
        assert_eq!(status.code(), Some(1), "{jobs}");
    }
}

#[test]
fn nested_invalid_assignments_do_not_hang() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: hang test skipped");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let mut target = String::from("i");
    for _ in 0..40 {
        target = format!("((b ? {target} : i) = 1)");
    }
    let text = format!("class C {{ void m(boolean b, int i) {{ {target}++; }} }}\n");
    std::fs::write(work.path().join("C.java"), text).unwrap();
    for mode in ["--mode=javac", "--mode=ecj"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .env("JAVA_HOME", &jdk.home)
            .current_dir(work.path())
            .args([mode, "-d", "out", "C.java"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let status = wait(&mut child).unwrap_or_else(|| panic!("merapi hung with {mode}"));
        assert!(!status.success(), "{mode}");
    }
}

#[test]
fn nested_branches_as_arguments_of_overloads_do_not_hang() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let nested = |open: &str, close: &str| format!("{}\"x\"{}", open.repeat(40), close.repeat(40));
    let source = format!(
        "class A {{
    static String f(Object o) {{ return \"O\"; }}
    static String f(String s) {{ return \"S\"; }}
    static String f(Integer i) {{ return \"I\"; }}
    static String a(int n) {{ return {}; }}
    static String b(boolean b) {{ return {}; }}
}}",
        nested("f(switch (n) { case 1 -> 2; default -> ", "; })"),
        nested("f(b ? 1 : ", ")"),
    );
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("A.java"), source).unwrap();
    for mode in ["--mode=javac", "--mode=ecj"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(out.path())
            .env("JAVA_HOME", &jdk.home)
            .args([mode, "--release", "21", "-d", "out", "A.java"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let status = wait(&mut child).unwrap_or_else(|| panic!("merapi hung in {mode}"));
        assert!(status.success(), "merapi failed in {mode}");
    }
}
