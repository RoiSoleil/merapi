use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use merapi_testkit::jdk::{self, Jdk};

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn run(command: &mut Command, root: &Path) -> Output {
    command.current_dir(root).output().unwrap()
}

fn merapi(jdk: &Jdk) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command.arg("--mode=javac").env("JAVA_HOME", &jdk.home);
    command
}

fn javac(jdk: &Jdk) -> Command {
    Command::new(jdk.javac())
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn lib_without_missing(root: &Path, jdk: &Jdk) -> PathBuf {
    write(root, "old/Missing.java", "public class Missing { }\n");
    write(
        root,
        "old/F.java",
        "public interface F { void f(Missing m); }\n",
    );
    write(
        root,
        "old/FL.java",
        "import java.util.List;\npublic interface FL { void f(List<Missing> l); }\n",
    );
    write(
        root,
        "old/G.java",
        "public class G<T extends Missing> { }\n",
    );
    let status = run(
        javac(jdk).args([
            "-d",
            "lib",
            "old/Missing.java",
            "old/F.java",
            "old/FL.java",
            "old/G.java",
        ]),
        root,
    )
    .status;
    assert!(status.success());
    std::fs::remove_file(root.join("lib/Missing.class")).unwrap();
    root.join("lib")
}

fn count_class_files(dir: &Path) -> usize {
    let mut count = 0;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                count += count_class_files(&path);
            } else if path.extension().is_some_and(|e| e == "class") {
                count += 1;
            }
        }
    }
    count
}

#[test]
fn binary_sam_missing_parameter_is_rejected() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    lib_without_missing(root, &jdk);
    let cases = [
        (
            "A.java",
            "class A { F f = (String s) -> { s.length(); }; }\n",
        ),
        (
            "I.java",
            "class I { void g(F f) { } void n() { g((String s) -> { s.length(); }); } }\n",
        ),
        (
            "PL.java",
            "import java.util.List;\nclass PL { FL f = (List<String> l) -> { }; }\n",
        ),
    ];
    for (name, text) in cases {
        write(root, &format!("src/{name}"), text);
        let expected = run(
            javac(&jdk).args(["-cp", "lib", "-d", "javac-out", &format!("src/{name}")]),
            root,
        );
        assert!(!expected.status.success(), "{name}: javac accepted");
        let out = format!("merapi-out-{name}");
        let actual = run(
            merapi(&jdk).args(["-cp", "lib", "-d", &out, &format!("src/{name}")]),
            root,
        );
        assert!(!actual.status.success(), "{name}: merapi accepted");
        assert!(
            stderr(&actual).contains("incompatible parameter types in lambda expression"),
            "{name}: {}",
            stderr(&actual)
        );
        assert_eq!(
            count_class_files(&root.join(&out)),
            0,
            "{name}: class files"
        );
    }
}

#[test]
fn binary_missing_bound_is_rejected() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    lib_without_missing(root, &jdk);
    write(root, "src/B.java", "class B { G<String> g; }\n");
    let expected = run(
        javac(&jdk).args(["-cp", "lib", "-d", "javac-out", "src/B.java"]),
        root,
    );
    assert!(!expected.status.success());
    let actual = run(
        merapi(&jdk).args(["-cp", "lib", "-d", "merapi-out", "src/B.java"]),
        root,
    );
    assert!(!actual.status.success(), "merapi accepted");
    assert!(
        stderr(&actual).contains("is not within bounds"),
        "{}",
        stderr(&actual)
    );
    assert_eq!(count_class_files(&root.join("merapi-out")), 0);
}

#[test]
fn compound_bound_still_checked_after_erroneous_substitution() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "src/K.java",
        "class K {\n    interface I<X> { }\n    class C<X, Y extends Number & I<X>> { }\n    C<Missing, Integer> k;\n}\n",
    );
    let expected = run(javac(&jdk).args(["-d", "javac-out", "src/K.java"]), root);
    assert!(!expected.status.success());
    assert!(stderr(&expected).contains("is not within bounds"));
    let actual = run(merapi(&jdk).args(["-d", "merapi-out", "src/K.java"]), root);
    assert!(!actual.status.success());
    assert!(
        stderr(&actual).contains("type-variable Y"),
        "{}",
        stderr(&actual)
    );
}

#[test]
fn diagnosed_type_variable_bound_chain_is_skipped() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "src/V.java",
        "class V<U extends Missing> {\n    class G<A, X, T extends X> { }\n    G<Missing, ? extends U, ? extends String> g;\n}\n",
    );
    let expected = run(javac(&jdk).args(["-d", "javac-out", "src/V.java"]), root);
    assert!(!expected.status.success());
    assert!(!stderr(&expected).contains("is not within bounds"));
    let actual = run(merapi(&jdk).args(["-d", "merapi-out", "src/V.java"]), root);
    assert!(!actual.status.success());
    assert!(
        !stderr(&actual).contains("is not within bounds"),
        "{}",
        stderr(&actual)
    );
    assert!(stderr(&actual).contains("2 errors"), "{}", stderr(&actual));
}

#[test]
fn source_missing_leaves_keep_structural_lambda_check() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "src/L.java",
        "import java.util.List;\nclass L {\n    interface F { void f(String s); }\n    interface S { void f(List<Missing> l); }\n    void g(S s) { }\n    void n() {\n        F a = (List<Missing> l) -> {};\n        g((List<String> l) -> {});\n    }\n}\n",
    );
    let actual = run(merapi(&jdk).args(["-d", "merapi-out", "src/L.java"]), root);
    assert!(!actual.status.success());
    let text = stderr(&actual);
    assert_eq!(
        text.matches("incompatible parameter types in lambda expression")
            .count(),
        1,
        "{text}"
    );
}

#[test]
fn reread_source_path_file_reports_duplicates_at_command_line_path() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    for (class, sourcepath, files) in [
        ("class C", "src", ["./src/p/A.java", "./src/p/B.java"]),
        ("class C", "./src", ["src/p/A.java", "src/p/B.java"]),
        (
            "public class C",
            "src",
            ["./src/p/A.java", "./src/p/B.java"],
        ),
    ] {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        write(
            root,
            "src/p/A.java",
            "package p;\n\npublic class A {\n    B b;\n}\n",
        );
        write(
            root,
            "src/p/B.java",
            &format!("package p;\n\n{class} {{\n}}\n"),
        );
        let expected = run(
            javac(&jdk)
                .args(["-sourcepath", sourcepath, "-d", "javac-out"])
                .args(files),
            root,
        );
        assert!(!expected.status.success());
        let actual = run(
            merapi(&jdk)
                .args(["-sourcepath", sourcepath, "-d", "merapi-out"])
                .args(files),
            root,
        );
        assert_eq!(stderr(&actual), stderr(&expected), "{class} {sourcepath}");
    }
}
