use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use merapi_testkit::Jdk;

const CHAIN: &[(&str, &str)] = &[
    ("N.java", "interface N { N d(); }\n"),
    (
        "I.java",
        "abstract class I implements N { public I d() { return null; } }\n",
    ),
    ("C.java", "abstract class C extends I { }\n"),
    ("D.java", "abstract class D extends C { }\n"),
    ("E.java", "class E extends C { }\n"),
    (
        "F.java",
        "class F { static class G extends D { } Object o = new D() { }; Object p() { class L extends C { } return new L(); } }\n",
    ),
];

fn run(jdk: &Jdk, mut command: Command, dir: &Path, out: &str, sources: &[&str]) {
    let output = command
        .current_dir(dir)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args(["-nowarn", "-implicit:none", "-cp", "all", "-d", out])
        .args(sources)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{out} {sources:?}: {errors}");
}

fn classes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| {
            let name = e.file_name().into_string().unwrap();
            (name, fs::read(e.path()).unwrap())
        })
        .collect()
}

#[test]
fn bridges_follow_superclasses_known_by_their_class_files() {
    let Some(jdk) = merapi_testkit::jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let dir = work.path();
    for (name, text) in CHAIN {
        fs::write(dir.join(name), text).unwrap();
    }
    let all: Vec<&str> = CHAIN.iter().map(|(name, _)| *name).collect();
    run(&jdk, Command::new(jdk.javac()), dir, "all", &all);
    let complete = classes(&dir.join("all"));
    for (index, sources) in [
        &["E.java", "I.java"][..],
        &["I.java", "E.java"],
        &["F.java", "I.java"],
        &["F.java", "E.java", "I.java", "N.java"],
        &["E.java", "D.java", "I.java"],
    ]
    .into_iter()
    .enumerate()
    {
        let expected = format!("javac{index}");
        let actual = format!("merapi{index}");
        run(&jdk, Command::new(jdk.javac()), dir, &expected, sources);
        let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
        merapi.arg("--mode=javac");
        run(&jdk, merapi, dir, &actual, sources);
        let expected = classes(&dir.join(expected));
        let actual = classes(&dir.join(actual));
        assert!(
            expected.keys().eq(actual.keys()),
            "{sources:?}: {:?} {:?}",
            expected.keys(),
            actual.keys()
        );
        for (name, bytes) in &expected {
            assert!(actual[name] == *bytes, "{sources:?}: {name}");
            assert!(complete[name] == *bytes, "{sources:?}: {name}");
        }
    }
}
