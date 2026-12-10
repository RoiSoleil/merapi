use std::path::Path;
use std::process::{Command, Output};

use merapi_testkit::jdk;

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn package_named_like_a_class_matches_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "src/a/type/Quantite.java",
        "package a.type;\n\npublic class Quantite {\n  a.type.quantite.Unite unite;\n}\n",
    );
    write(
        root,
        "src/a/type/quantite/Unite.java",
        "package a.type.quantite;\n\npublic class Unite {}\n",
    );
    write(
        root,
        "app/a/type/Usage.java",
        "package a.type;\n\nimport a.type.quantite.Unite;\n\npublic class Usage {\n  Quantite q;\n  Unite u;\n}\n",
    );
    let status = Command::new(jdk.javac())
        .current_dir(root)
        .args([
            "-d",
            "lib",
            "src/a/type/Quantite.java",
            "src/a/type/quantite/Unite.java",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let compare = |name: &str, args: &[&str]| {
        let run = |command: &mut Command, out: &str| -> Output {
            command
                .current_dir(root)
                .args(["-d", &format!("{out}-{name}")])
                .args(args)
                .output()
                .unwrap()
        };
        let expected = run(&mut Command::new(jdk.javac()), "javac");
        let actual = run(
            Command::new(env!("CARGO_BIN_EXE_merapi"))
                .arg("--mode=javac")
                .env("JAVA_HOME", &jdk.home),
            "merapi",
        );
        assert_eq!(expected.status.code(), Some(0), "{name}");
        assert_eq!(expected.status.code(), actual.status.code(), "{name}");
        assert_eq!(
            String::from_utf8_lossy(&expected.stderr),
            String::from_utf8_lossy(&actual.stderr),
            "{name}"
        );
    };
    compare(
        "sourcepath",
        &["-sourcepath", "src", "app/a/type/Usage.java"],
    );
    compare("classpath", &["-cp", "lib", "app/a/type/Usage.java"]);
    compare(
        "both",
        &["-cp", "lib", "-sourcepath", "src", "app/a/type/Usage.java"],
    );
}

#[test]
fn same_package_type_shadows_on_demand_import_without_compiling_it() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "src/p1/CenterLayout.java",
        "package p1;\nclass CenterLayout { int fromP1; }\n",
    );
    write(
        root,
        "src/p1/Other.java",
        "package p1;\nclass Other { int x; }\n",
    );
    write(
        root,
        "src/p2/CenterLayout.java",
        "package p2;\nclass CenterLayout { int fromP2; }\n",
    );
    write(
        root,
        "src/p2/Use.java",
        "package p2;\nimport p1.*;\nclass Use { CenterLayout y; }\n",
    );
    let run = |out: &str, command: &mut Command| {
        let output = command
            .current_dir(root)
            .args([
                "-sourcepath",
                "src",
                "-d",
                out,
                "src/p2/Use.java",
                "src/p1/Other.java",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    run("javac-out", &mut Command::new(jdk.javac()));
    let mut merapi_cmd = Command::new(env!("CARGO_BIN_EXE_merapi"));
    merapi_cmd.arg("--mode=javac").env("JAVA_HOME", &jdk.home);
    run("merapi-out", &mut merapi_cmd);
    fn classes(dir: &Path) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(&d).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    out.push(
                        path.strip_prefix(dir)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        out.sort();
        out
    }
    assert_eq!(
        classes(&root.join("javac-out")),
        classes(&root.join("merapi-out"))
    );
}
