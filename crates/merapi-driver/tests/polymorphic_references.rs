use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk::{self, Jdk};

fn source(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/polymorphic_references")
        .join(format!("{name}.java"))
}

fn run(jdk: &Jdk, classes: &Path, name: &str) -> String {
    let output = Command::new(jdk.java())
        .arg("-cp")
        .arg(classes)
        .arg(name)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{name}: {errors}");
    String::from_utf8(output.stdout).unwrap()
}

fn merapi(jdk: &Jdk, options: &[&str], name: &str, classes: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .env("JAVA_HOME", &jdk.home)
        .args(options)
        .args(["-nowarn", "-d"])
        .arg(classes)
        .arg(source(name))
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{name} {options:?}: {errors}");
}

fn javac(jdk: &Jdk, name: &str, classes: &Path) {
    let status = Command::new(jdk.javac())
        .args(["-nowarn", "-d"])
        .arg(classes)
        .arg(source(name))
        .status()
        .unwrap();
    assert!(status.success(), "{name}");
}

#[test]
fn references_to_signature_polymorphic_methods_have_the_type_of_the_descriptor() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    for name in ["Main", "Handles", "Shared"] {
        let expected = work.path().join(format!("{name}-javac"));
        let classes = work.path().join(name);
        javac(&jdk, name, &expected);
        merapi(&jdk, &["--mode=javac"], name, &classes);
        let output = run(&jdk, &expected, name);
        assert_eq!(run(&jdk, &classes, name), output, "{name}");
        if name == "Main" {
            let file = format!("{name}.class");
            let same =
                fs::read(classes.join(&file)).unwrap() == fs::read(expected.join(&file)).unwrap();
            assert!(same, "{file} differs from javac");
        }
        if name == "Shared" {
            let classes = work.path().join("ecj");
            merapi(&jdk, &["--mode=ecj", "-21"], name, &classes);
            assert_eq!(run(&jdk, &classes, name), output, "ECJ mode");
        }
    }
}

#[test]
fn method_handles_compiled_from_source_keep_their_polymorphic_signatures() {
    let jdks: Vec<Jdk> = jdk::discover()
        .into_iter()
        .filter(|jdk| [21, 25, 27].contains(&jdk.feature))
        .collect();
    if jdks.is_empty() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/polymorphic_references/patch");
    let package = "java/lang/invoke";
    for jdk in jdks {
        let work = tempfile::tempdir().unwrap();
        let sources = ["MethodHandle", "VarHandle", "Caller"]
            .map(|name| root.join(package).join(format!("{name}.java")));
        let patch = format!("java.base={}", root.display());
        let compile = |mut command: Command, out: &Path| {
            let output = command
                .env("JAVA_HOME", &jdk.home)
                .args(["-nowarn", "--patch-module", &patch, "-d"])
                .arg(out)
                .args(&sources)
                .output()
                .unwrap();
            let errors = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "JDK {}: {errors}", jdk.feature);
        };
        let (expected, classes) = (work.path().join("javac"), work.path().join("merapi"));
        compile(Command::new(jdk.javac()), &expected);
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command.arg("--mode=javac");
        compile(command, &classes);
        for name in ["MethodHandle", "VarHandle", "Caller"] {
            let file = Path::new(package).join(format!("{name}.class"));
            assert!(
                fs::read(expected.join(&file)).unwrap() == fs::read(classes.join(&file)).unwrap(),
                "JDK {}: {name}",
                jdk.feature
            );
        }
        for name in ["MethodHandle", "VarHandle"] {
            fs::remove_file(classes.join(package).join(format!("{name}.class"))).unwrap();
        }
        let main = work.path().join("main");
        let patched = format!("java.base={}", classes.display());
        let status = Command::new(jdk.javac())
            .args(["-nowarn", "--patch-module", &patched, "-d"])
            .arg(&main)
            .arg(source("Patched"))
            .status()
            .unwrap();
        assert!(status.success(), "JDK {}", jdk.feature);
        let output = Command::new(jdk.java())
            .args(["--patch-module", &patched, "-cp"])
            .arg(&main)
            .arg("Patched")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "JDK {}: {errors}", jdk.feature);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).replace('\r', ""),
            "3 4\ntrue\n"
        );
    }
}
