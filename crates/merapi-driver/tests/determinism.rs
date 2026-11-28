use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk;

const OUTER: &str = r#"package p;

public class Outer {
    static class Inner {
        Runnable r = () -> System.out.println("inner");

        int pick(Color c) {
            switch (c) {
                case RED: return 1;
                case GREEN: return 2;
                default: return 3;
            }
        }
    }

    Object anon = new Object() {
        public String toString() {
            return "anon";
        }
    };

    int name(Color c) {
        return switch (c) {
            case RED -> 10;
            case GREEN -> 20;
            case BLUE -> 30;
        };
    }
}
"#;

fn compile(root: &Path, sources: &[PathBuf], out: &Path, classpath: &Path) {
    std::fs::create_dir_all(out).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    if let Some(jdk) = jdk::latest() {
        command.env("JAVA_HOME", jdk.home);
    }
    let status = command
        .current_dir(root)
        .arg("--mode=javac")
        .arg("-d")
        .arg(out)
        .arg("-cp")
        .arg(classpath)
        .args(sources)
        .status()
        .unwrap();
    assert!(status.success());
}

fn read_tree(dir: &Path, base: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_tree(&path, base, out);
        } else {
            let name = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(name, std::fs::read(&path).unwrap());
        }
    }
}

#[test]
fn output_is_identical_across_runs_and_ignores_stale_classes() {
    if jdk::latest().is_none() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: determinism test skipped");
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("src/p")).unwrap();
    let color = root.join("src/p/Color.java");
    std::fs::write(
        &color,
        "package p;\n\npublic enum Color { RED, GREEN, BLUE }\n",
    )
    .unwrap();
    let mut sources = vec![root.join("src/p/Outer.java"), color];
    std::fs::write(&sources[0], OUTER).unwrap();
    for i in 0..24 {
        let path = root.join(format!("src/p/Other{i}.java"));
        let body = OUTER.replace("class Outer", &format!("class Other{i}"));
        std::fs::write(&path, body).unwrap();
        sources.push(path);
    }
    let stale = root.join("stale");
    compile(root, &sources, &stale, &stale);
    compile(root, &sources, &stale, &stale);
    let mut first: Option<BTreeMap<String, Vec<u8>>> = None;
    for run in 0..5 {
        let out = root.join(format!("out{run}"));
        compile(root, &sources, &out, &stale);
        let mut files = BTreeMap::new();
        read_tree(&out, &out, &mut files);
        assert!(files.contains_key("p/Outer$1.class"));
        assert!(files.contains_key("p/Outer$2.class"));
        assert!(!files.contains_key("p/Outer$3.class"));
        match &first {
            None => first = Some(files),
            Some(f) => assert!(f == &files, "run {run} differs from run 0"),
        }
    }
}
