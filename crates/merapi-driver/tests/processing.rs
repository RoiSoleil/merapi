use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn setup() -> Option<(tempfile::TempDir, PathBuf, merapi_testkit::Jdk)> {
    let jdk = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21)?;
    let dir = tempfile::tempdir().unwrap();
    let processors = merapi_testkit::processors::build(&jdk, dir.path());
    let src = dir.path().join("src").join("p");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("A.java"),
        "package p;\n@org.merapi.testproc.Gen\npublic class A { String s = AGen.hello(); }\n",
    )
    .unwrap();
    Some((dir, processors, jdk))
}

fn merapi(dir: &Path, jdk: &merapi_testkit::Jdk, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command
        .current_dir(dir)
        .env("JAVA_HOME", &jdk.home)
        .env("MERAPI_CACHE_DIR", dir.join("cache"))
        .env_remove("CLASSPATH")
        .args(args);
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn check(output: &Output) {
    assert!(
        output.status.success(),
        "{}{}",
        text(&output.stdout),
        text(&output.stderr)
    );
}

#[test]
fn xprint_goes_to_stdout() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let output = merapi(dir.path(), &jdk, &["--mode=javac", "-Xprint", "-d", "out"])
        .arg("-cp")
        .arg(&processors)
        .arg("src/p/A.java")
        .output()
        .unwrap();
    assert!(
        text(&output.stdout).contains("java.lang.String s;"),
        "{}",
        text(&output.stderr)
    );
    assert!(!text(&output.stderr).contains("java.lang.String s;"));
}

#[test]
fn class_path_from_the_environment() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let output = merapi(dir.path(), &jdk, &["--mode=javac", "-d", "out"])
        .env("CLASSPATH", &processors)
        .arg("-processorpath")
        .arg(&processors)
        .arg("src/p/A.java")
        .output()
        .unwrap();
    check(&output);
    assert!(dir.path().join("out/p/AGen.class").is_file());
}

#[test]
fn ecj_options_stay_out_of_the_host() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let output = merapi(
        dir.path(),
        &jdk,
        &[
            "--mode=ecj",
            "-1.8",
            "-warn:+unused",
            "-log",
            "build.log",
            "-d",
            "out",
        ],
    )
    .arg("-cp")
    .arg(&processors)
    .arg("-processorpath")
    .arg(&processors)
    .arg("src/p/A.java")
    .output()
    .unwrap();
    check(&output);
    assert!(dir.path().join("out/p/AGen.class").is_file());
}

#[test]
fn processor_exception_exit_code() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let output = merapi(
        dir.path(),
        &jdk,
        &["--mode=javac", "-Agen.throw", "-d", "out"],
    )
    .arg("-cp")
    .arg(&processors)
    .arg("-processorpath")
    .arg(&processors)
    .arg("src/p/A.java")
    .output()
    .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(text(&output.stderr).contains("An annotation processor threw an uncaught exception."));
}

#[test]
fn plugin_listener_exception() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    std::fs::write(dir.path().join("src/p/B.java"), "package p;\nclass B {}\n").unwrap();
    let output = merapi(
        dir.path(),
        &jdk,
        &["--mode=javac", "-Xplugin:Throw", "-d", "out"],
    )
    .arg("-processorpath")
    .arg(&processors)
    .arg("src/p/B.java")
    .output()
    .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(
        stderr.starts_with("Exception in thread \"main\" java.lang.RuntimeException"),
        "{stderr}"
    );
    assert!(stderr.contains("listener failed"));
    assert!(!dir.path().join("out/p/B.class").exists());
}

#[test]
fn shared_archive_of_the_host() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let run = || {
        merapi(dir.path(), &jdk, &["--mode=javac", "-d", "out"])
            .arg("-cp")
            .arg(&processors)
            .arg("-processorpath")
            .arg(&processors)
            .arg("src/p/A.java")
            .output()
            .unwrap()
    };
    let first = run();
    check(&first);
    let archives = std::fs::read_dir(dir.path().join("cache"))
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsa"))
        .count();
    assert_eq!(archives, 1);
    let second = run();
    check(&second);
    assert_eq!(text(&first.stderr), text(&second.stderr));
    assert!(dir.path().join("out/p/AGen.class").is_file());
}

#[test]
fn plugins_reach_javac_internals() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    std::fs::write(dir.path().join("src/p/B.java"), "package p;\nclass B {}\n").unwrap();
    let output = merapi(
        dir.path(),
        &jdk,
        &["--mode=javac", "-Xplugin:Internal", "-d", "out"],
    )
    .arg("-processorpath")
    .arg(&processors)
    .arg("src/p/B.java")
    .output()
    .unwrap();
    check(&output);
    assert!(
        text(&output.stderr).contains("Note: internal FLOW"),
        "{}",
        text(&output.stderr)
    );
    assert!(dir.path().join("out/p/B.class").is_file());
}

#[test]
fn edited_units_replace_relative_sources_while_the_host_starts() {
    edited_relative_sources(60, 3);
}

#[test]
#[ignore = "stress variant of edited_units_replace_relative_sources_while_the_host_starts"]
fn edited_units_replace_relative_sources_while_the_host_starts_stress() {
    edited_relative_sources(400, 40);
}

fn edited_relative_sources(count: usize, runs: usize) {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let src = dir.path().join("src").join("q");
    std::fs::create_dir_all(&src).unwrap();
    let mut uses = String::from("package q;\npublic class Use {\n    int all() {\n");
    let mut sum = String::from("        return 0");
    for i in 0..count {
        std::fs::write(
            src.join(format!("C{i}.java")),
            format!(
                "package q;\n@org.merapi.testproc.Edit\npublic class C{i} {{\n    int v{i};\n}}\n"
            ),
        )
        .unwrap();
        sum.push_str(&format!(" + new C{i}().getV{i}()"));
    }
    uses.push_str(&sum);
    uses.push_str(";\n    }\n}\n");
    std::fs::write(src.join("Use.java"), uses).unwrap();
    let mut files: Vec<String> = (0..count).map(|i| format!("src/q/C{i}.java")).collect();
    files.push("src/q/Use.java".to_string());
    for _ in 0..runs {
        let out = dir.path().join("out-edit");
        let _ = std::fs::remove_dir_all(&out);
        let output = merapi(
            dir.path(),
            &jdk,
            &["--mode=javac", "-proc:full", "-d", "out-edit"],
        )
        .arg("-cp")
        .arg(&processors)
        .arg("-processorpath")
        .arg(&processors)
        .args(&files)
        .output()
        .unwrap();
        check(&output);
        assert!(out.join("q/Use.class").is_file());
    }
}

#[test]
fn generated_sources_join_the_patched_module() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    let main = root.join("main");
    std::fs::create_dir_all(main.join("q")).unwrap();
    std::fs::write(
        main.join("module-info.java"),
        "module m {\n    exports q;\n}\n",
    )
    .unwrap();
    std::fs::write(
        main.join("q/Api.java"),
        "package q;\npublic interface Api {}\n",
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-d", "main-out", "main/module-info.java", "main/q/Api.java"])
        .status()
        .unwrap();
    assert!(status.success());
    let args = |out: &str, generated: &str| -> Vec<String> {
        vec![
            "-d".into(),
            out.into(),
            "-s".into(),
            generated.into(),
            "--module-path".into(),
            "main-out".into(),
            "-cp".into(),
            processors.display().to_string(),
            "-processorpath".into(),
            processors.display().to_string(),
            "--patch-module".into(),
            "m=main-out:src".into(),
            "--add-reads".into(),
            "m=ALL-UNNAMED".into(),
            "src/p/A.java".into(),
        ]
    };
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .args(args("javac-out", "javac-gen"))
        .output()
        .unwrap();
    check(&expected);
    let actual = merapi(root, &jdk, &["--mode=javac"])
        .args(args("merapi-out", "merapi-gen"))
        .output()
        .unwrap();
    check(&actual);
    assert!(root.join("merapi-out/p/AGen.class").is_file());
}
