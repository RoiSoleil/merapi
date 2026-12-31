use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::{Compiler, Fixture, Jdk, jdk, oracle};

fn write(root: &Path, relative: &str, text: &str) -> PathBuf {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

fn run(command: &mut Command) {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn libraries(jdk: &Jdk, root: &Path) {
    let a_info = write(
        root,
        "lib-src/a/module-info.java",
        "module a { exports a.api; }\n",
    );
    let a_api = write(
        root,
        "lib-src/a/a/api/Api.java",
        "package a.api;\npublic class Api { public static int answer() { return 42; } }\n",
    );
    let a_internal = write(
        root,
        "lib-src/a/a/internal/Secret.java",
        "package a.internal;\npublic class Secret { public static int value() { return 7; } }\n",
    );
    run(Command::new(jdk.javac())
        .arg("-d")
        .arg(root.join("mods/a"))
        .args([&a_info, &a_api, &a_internal]));
    let automatic = write(
        root,
        "lib-src/foo/foo/Foo.java",
        "package foo;\npublic class Foo { public static int f() { return 3; } }\n",
    );
    run(Command::new(jdk.javac())
        .arg("-d")
        .arg(root.join("foo-classes"))
        .arg(&automatic));
    std::fs::create_dir_all(root.join("lib")).unwrap();
    run(Command::new(jdk.tool("jar"))
        .arg("--create")
        .arg("--file")
        .arg(root.join("lib/foo-lib-1.0.jar"))
        .arg("-C")
        .arg(root.join("foo-classes"))
        .arg("."));
    let base = write(
        root,
        "lib-src/mr8/mr/V.java",
        "package mr;\npublic class V { public static final int X = 8; }\n",
    );
    let versioned = write(
        root,
        "lib-src/mr11/mr/V.java",
        "package mr;\npublic class V { public static final int X = 11; }\n",
    );
    run(Command::new(jdk.javac())
        .args(["--release", "11", "-d"])
        .arg(root.join("mr8"))
        .arg(&base));
    run(Command::new(jdk.javac())
        .args(["--release", "11", "-d"])
        .arg(root.join("mr11"))
        .arg(&versioned));
    run(Command::new(jdk.tool("jar"))
        .arg("--create")
        .arg("--file")
        .arg(root.join("lib-mr/mr.jar"))
        .arg("-C")
        .arg(root.join("mr8"))
        .arg(".")
        .args(["--release", "11", "-C"])
        .arg(root.join("mr11"))
        .arg("."));
    let e = write(root, "lib-src/e/module-info.java", "module e { }\n");
    run(Command::new(jdk.javac())
        .arg("-d")
        .arg(root.join("indirect/e"))
        .arg(&e));
    for (name, text) in [
        ("d", "module d { requires e; }\n"),
        ("t", "module t { requires transitive e; }\n"),
    ] {
        let source = write(root, &format!("lib-src/{name}/module-info.java"), text);
        run(Command::new(jdk.javac())
            .arg("-p")
            .arg(root.join("indirect"))
            .arg("-d")
            .arg(root.join("indirect").join(name))
            .arg(&source));
    }
    std::fs::remove_dir_all(root.join("indirect/e")).unwrap();
    let m_info = write(
        root,
        "lib-src/m/module-info.java",
        "module m { exports p; }\n",
    );
    let m_p = write(
        root,
        "lib-src/m/p/P.java",
        "package p;\npublic class P { }\n",
    );
    run(Command::new(jdk.javac())
        .arg("-d")
        .arg(root.join("patched/m"))
        .args([&m_info, &m_p]));
    let y_info = write(
        root,
        "lib-src/y/module-info.java",
        "module y { exports y; }\n",
    );
    let y_c = write(
        root,
        "lib-src/y/y/Y.java",
        "package y;\npublic class Y { }\n",
    );
    run(Command::new(jdk.javac())
        .arg("-d")
        .arg(root.join("graph/y"))
        .args([&y_info, &y_c]));
    let x_info = write(
        root,
        "lib-src/x/module-info.java",
        "module x { requires static y; exports x; }\n",
    );
    let x_c = write(
        root,
        "lib-src/x/x/X.java",
        "package x;\npublic class X { }\n",
    );
    run(Command::new(jdk.javac())
        .arg("-p")
        .arg(root.join("graph"))
        .arg("-d")
        .arg(root.join("graph/x"))
        .args([&x_info, &x_c]));
    let g_info = write(
        root,
        "lib-src/g/module-info.java",
        "module g { requires static x; exports g; }\n",
    );
    let g_c = write(
        root,
        "lib-src/g/g/G.java",
        "package g;\npublic class G { }\n",
    );
    run(Command::new(jdk.javac())
        .arg("-p")
        .arg(root.join("graph"))
        .arg("-d")
        .arg(root.join("graph/g"))
        .args([&g_info, &g_c]));
    let lib = write(
        root,
        "lib-src/q/q/Lib.java",
        "package q;\npublic class Lib { }\n",
    );
    run(Command::new(jdk.javac())
        .arg("-d")
        .arg(root.join("unnamed-lib"))
        .arg(&lib));
}

fn fixture(root: &Path, name: &str, files: &[(&str, &str)], options: &[&str]) -> Fixture {
    let dir = root.join(name);
    let sources = files
        .iter()
        .map(|(relative, text)| write(&dir, relative, text))
        .collect();
    Fixture {
        name: name.to_string(),
        dir,
        sources,
        options: options.iter().map(|o| o.to_string()).collect(),
        main: None,
        program_args: Vec::new(),
        min_jdk: None,
        max_jdk: None,
        exact_stderr: false,
    }
}

fn module_command(root: &Path) -> Command {
    write(root, "src/a/module-info.java", "module a {}\n");
    write(
        root,
        "src/a/a/api/Api.java",
        "package a.api; public class Api {}\n",
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command
        .current_dir(root)
        .env_remove("JDK_JAVAC_OPTIONS")
        .args(["-d", "out", "--module-source-path", "src", "--module", "a"]);
    command
}

#[test]
fn module_expansion_does_not_hide_missing_explicit_sources() {
    let work = tempfile::tempdir().unwrap();
    let output = module_command(work.path())
        .args(["--mode=javac", "src/a/missing/../module-info.java"])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    let expected = if cfg!(windows) { 0 } else { 2 };
    assert_eq!(output.status.code(), Some(expected), "{stderr}");
    if !cfg!(windows) {
        assert!(
            stderr.contains("file not found:") && stderr.contains("module-info.java"),
            "{stderr}"
        );
    }
}

#[cfg(unix)]
#[test]
fn module_expansion_checks_the_name_of_a_discovered_symlink() {
    let work = tempfile::tempdir().unwrap();
    let mut command = module_command(work.path());
    std::os::unix::fs::symlink("Api.java", work.path().join("src/a/a/api/Other.java")).unwrap();
    let output = command
        .args(["--mode=javac", "-XDrawDiagnostics"])
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("Other.java:1:23: compiler.err.class.public.should.be.in.file"),
        "{stderr}"
    );
}

#[test]
fn ecj_module_expansion_keeps_explicit_sources() {
    let work = tempfile::tempdir().unwrap();
    let output = module_command(work.path())
        .env("JDK_JAVAC_OPTIONS", "--mode=ecj")
        .arg("src/a/a/api/Api.java")
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    let expected = if cfg!(windows) { -1 } else { 255 };
    assert_eq!(output.status.code(), Some(expected), "{stderr}");
    assert!(stderr.contains("already defined"), "{stderr}");
}

#[test]
fn module_expansion_keeps_distinct_sources_with_the_same_class() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let info = write(root, "src/d/module-info.java", "module d {}\n");
    let a = write(root, "src/d/app/A.java", "package app; class D {}\n");
    let b = write(root, "src/d/app/B.java", "package app; class D {}\n");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(root)
        .args(["--mode=javac", "-XDrawDiagnostics", "-d", "out"])
        .args(["--module-source-path", "src", "--module", "d"])
        .args([info, a, b])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    let errors = oracle::raw_diagnostic_lines(&stderr);
    assert_eq!(errors.len(), 1, "{stderr}");
    assert!(
        errors[0].ends_with("compiler.err.duplicate.class: app.D"),
        "{stderr}"
    );
}

#[test]
fn module_path_matches_javac() {
    let Some(jdk) = jdk::latest() else {
        eprintln!("no JDK found: module path tests skipped");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("lib-mr")).unwrap();
    libraries(&jdk, root);
    let mods = format!(
        "{}{}{}",
        root.join("mods").display(),
        if cfg!(windows) { ";" } else { ":" },
        root.join("lib").display()
    );
    let indirect = root.join("indirect").display().to_string();
    let patched = root.join("patched").display().to_string();
    let graph = root.join("graph").display().to_string();
    let graph_test = "package g;\npublic class GTest {\n    x.X x;\n    y.Y y;\n    G g;\n}\n";
    let unnamed_lib = root.join("unnamed-lib").display().to_string();
    let patched_test = "package p;\npublic class PTest {\n    q.Lib lib;\n    P p;\n}\n";
    let mr = root.join("lib-mr/mr.jar").display().to_string();
    let user = "public class U {\n    int f() {\n        return a.api.Api.answer() + foo.Foo.f();\n    }\n    int g() {\n        return a.internal.Secret.value();\n    }\n}\n";
    let mut cases = vec![
        fixture(
            root,
            "named",
            &[
                (
                    "src/module-info.java",
                    "module c {\n    requires a;\n    requires foo.lib;\n}\n",
                ),
                (
                    "src/c/C.java",
                    "package c;\npublic class C {\n    int f() {\n        return a.api.Api.answer() + foo.Foo.f();\n    }\n}\n",
                ),
            ],
            &["--module-path", &mods],
        ),
        fixture(
            root,
            "named-internal",
            &[
                ("src/module-info.java", "module c {\n    requires a;\n}\n"),
                (
                    "src/c/C.java",
                    "package c;\npublic class C {\n    int f() {\n        return a.internal.Secret.value() + foo.Foo.f();\n    }\n}\n",
                ),
            ],
            &["--module-path", &mods],
        ),
        fixture(
            root,
            "unnamed",
            &[("src/U.java", user)],
            &["--module-path", &mods],
        ),
        fixture(
            root,
            "unnamed-all",
            &[("src/U.java", user)],
            &["--module-path", &mods, "--add-modules", "ALL-MODULE-PATH"],
        ),
        fixture(
            root,
            "unnamed-exports",
            &[("src/U.java", user)],
            &[
                "--module-path",
                &mods,
                "--add-modules",
                "a,foo.lib",
                "--add-exports",
                "a/a.internal=ALL-UNNAMED",
            ],
        ),
        fixture(
            root,
            "requires-missing",
            &[(
                "src/module-info.java",
                "module c {\n    requires b;\n    requires a;\n}\n",
            )],
            &["--module-path", &mods],
        ),
        fixture(
            root,
            "indirect-missing",
            &[(
                "src/module-info.java",
                "module c {\n    requires transitive d;\n}\n",
            )],
            &["--module-path", &indirect],
        ),
        fixture(
            root,
            "indirect-transitive-missing",
            &[(
                "src/module-info.java",
                "module c {\n    requires transitive t;\n}\n",
            )],
            &["--module-path", &indirect],
        ),
        fixture(
            root,
            "patch-add-reads",
            &[("test/p/PTest.java", patched_test)],
            &[
                "--module-path",
                &patched,
                "-classpath",
                &unnamed_lib,
                "--patch-module",
                "m=test",
                "--add-reads",
                "m=ALL-UNNAMED",
            ],
        ),
        fixture(
            root,
            "patch-without-add-reads",
            &[("test/p/PTest.java", patched_test)],
            &[
                "--module-path",
                &patched,
                "-classpath",
                &unnamed_lib,
                "--patch-module",
                "m=test",
            ],
        ),
        fixture(
            root,
            "patch-reads-whole-graph",
            &[("test/g/GTest.java", graph_test)],
            &[
                "--module-path",
                &graph,
                "--patch-module",
                "g=test",
                "--add-reads",
                "g=ALL-UNNAMED",
            ],
        ),
        fixture(
            root,
            "patch-reads-requires-only",
            &[("test/g/GTest.java", graph_test)],
            &["--module-path", &graph, "--patch-module", "g=test"],
        ),
        fixture(
            root,
            "patch-and-unnamed",
            &[
                (
                    "test/p/PTest.java",
                    "package p;\npublic class PTest { P p; }\n",
                ),
                ("other/O.java", "public class O { p.P p; }\n"),
            ],
            &["--module-path", &patched, "--patch-module", "m=test"],
        ),
    ];
    for release in ["8", "11", "17"] {
        let mut case = fixture(
            root,
            &format!("multi-release-{release}"),
            &[(
                "src/M.java",
                "public class M {\n    public static void main(String[] args) {\n        System.out.println(mr.V.X);\n    }\n}\n",
            )],
            &["--release", release, "-cp", &mr],
        );
        case.main = Some("M".to_string());
        cases.push(case);
    }
    let patch_dir = root.join("patch-info");
    write(
        root,
        "patch-info/module-info.java",
        "module java.prefs { requires java.xml; exports java.util.prefs; }\n",
    );
    let patch_source = write(
        root,
        "patch-info/java/util/prefs/Patchy.java",
        "package java.util.prefs;\npublic class Patchy { public static int answer() { return 42; } }\n",
    );
    cases.push(Fixture {
        name: "patch-module-info".to_string(),
        dir: patch_dir.clone(),
        sources: vec![patch_source],
        options: vec![
            "--patch-module".to_string(),
            format!("java.prefs={}", patch_dir.display()),
        ],
        main: None,
        program_args: Vec::new(),
        min_jdk: None,
        max_jdk: None,
        exact_stderr: false,
    });
    let javac = Compiler::Javac(jdk.clone());
    let merapi = Compiler::Merapi {
        exe: PathBuf::from(env!("CARGO_BIN_EXE_merapi")),
        mode: "javac",
    };
    let mut failures = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let comparison =
            oracle::compare(&jdk, &javac, &merapi, case, &root.join(format!("out{i}"))).unwrap();
        if !comparison.passed() {
            failures.push(format!(
                "{}:\n{}",
                case.name,
                comparison.mismatches.join("\n")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
            let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
            std::fs::File::options()
                .write(true)
                .open(&target)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
    }
}

fn prebuild(jdk: &Jdk, root: &Path, name: &str, files: &[(&str, &str)]) {
    let sources: Vec<PathBuf> = files
        .iter()
        .map(|(relative, text)| write(root, &format!("prebuilt-src/{name}/{relative}"), text))
        .collect();
    run(Command::new(jdk.javac())
        .arg("-d")
        .arg(root.join("prebuilt").join(name))
        .args(&sources));
}

fn compare_all(jdk: &Jdk, root: &Path, cases: &[(Fixture, Option<&str>)]) {
    let javac = Compiler::Javac(jdk.clone());
    let merapi = Compiler::Merapi {
        exe: PathBuf::from(env!("CARGO_BIN_EXE_merapi")),
        mode: "javac",
    };
    let mut failures = Vec::new();
    for (i, (case, prebuilt)) in cases.iter().enumerate() {
        let out = root.join(format!("out{i}"));
        if let Some(prebuilt) = prebuilt {
            for side in ["oracle", "candidate"] {
                copy_tree(&root.join("prebuilt").join(prebuilt), &out.join(side));
            }
        }
        let comparison = oracle::compare(jdk, &javac, &merapi, case, &out).unwrap();
        if !comparison.passed() {
            failures.push(format!(
                "{}:\n{}",
                case.name,
                comparison.mismatches.join("\n")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn single_module_matches_javac() {
    let Some(jdk) = jdk::latest() else {
        eprintln!("no JDK found: single module tests skipped");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let helper = "package app;\npublic class Helper { public static int v() { return 1; } }\n";
    let main = "package app;\npublic class Main {\n    java.sql.Connection c;\n    int x = Helper.v();\n}\n";
    let reads = "module app {\n    requires java.sql;\n    exports app;\n}\n";
    let plain = "module app {\n    exports app;\n}\n";
    prebuild(
        &jdk,
        root,
        "reads",
        &[("module-info.java", reads), ("app/Helper.java", helper)],
    );
    prebuild(
        &jdk,
        root,
        "plain",
        &[("module-info.java", plain), ("app/Helper.java", helper)],
    );
    prebuild(
        &jdk,
        root,
        "lib/m",
        &[
            ("module-info.java", "module m {\n    exports q;\n}\n"),
            ("q/X.java", "package q;\npublic class X { }\n"),
        ],
    );
    prebuild(
        &jdk,
        root,
        "stale",
        &[
            ("module-info.java", plain),
            ("app/Helper.java", helper),
            ("q/Old.java", "package q;\npublic class Old { }\n"),
        ],
    );
    let nested = |method: &str| {
        format!(
            "package app;\npublic class B {{\n    public static class I {{\n        public static int {method}() {{ return 1; }}\n    }}\n}}\n"
        )
    };
    let old_nested = nested("x");
    prebuild(
        &jdk,
        root,
        "nested",
        &[("module-info.java", plain), ("app/B.java", &old_nested)],
    );
    prebuild(
        &jdk,
        root,
        "patch-output",
        &[(
            "q/K.java",
            "package q;\npublic class K { public static int k() { return 1; } }\n",
        )],
    );
    let lib_modules = root.join("prebuilt/lib").display().to_string();
    std::fs::create_dir_all(root.join("prebuilt/bad")).unwrap();
    std::fs::write(root.join("prebuilt/bad/module-info.class"), b"not a class").unwrap();
    write(
        &root.join("class-output-wins"),
        "msrc/module-info.java",
        plain,
    );
    write(
        &root.join("class-output-wins"),
        "msrc/app/B.java",
        &nested("y"),
    );
    write(&root.join("empty-source"), "msrc/module-info.java", "\n");
    write(
        &root.join("source-path-release-17"),
        "msrc/module-info.java",
        "import java.lang.*;;\nmodule app {\n    requires java.sql;\n    exports app;\n}\n",
    );
    write(
        &root.join("source-path-release-17"),
        "msrc/app/Helper.java",
        helper,
    );
    prebuild(
        &jdk,
        root,
        "multi-stale/a",
        &[
            ("module-info.java", "module a {\n    exports a;\n}\n"),
            ("a/A.java", "package a;\npublic class A { }\n"),
            (
                "a/internal/X.java",
                "package a.internal;\npublic class X { }\n",
            ),
        ],
    );
    let msp_a = [
        ("msp/a/module-info.java", "module a {\n    exports a;\n}\n"),
        ("msp/a/a/A.java", "package a;\npublic class A { }\n"),
    ];
    let uses_internal = "package b;\npublic class B {\n    a.internal.X x;\n}\n";
    let latin1 = root.join("source-path-latin1/msrc/module-info.java");
    std::fs::create_dir_all(latin1.parent().unwrap()).unwrap();
    let mut bytes = b"/* caf".to_vec();
    bytes.push(0xE9);
    bytes.extend_from_slice(b" */\nmodule app {\n    requires java.sql;\n    exports app;\n}\n");
    std::fs::write(&latin1, bytes).unwrap();
    write(
        &root.join("source-path-latin1"),
        "msrc/app/Helper.java",
        helper,
    );
    let exports_gen = "module a {\n    exports a;\n    exports a.gen;\n}\n";
    prebuild(
        &jdk,
        root,
        "multi-gen/a",
        &[
            ("module-info.java", exports_gen),
            ("a/A.java", "package a;\npublic class A { }\n"),
            ("a/gen/G.java", "package a.gen;\npublic class G { }\n"),
        ],
    );
    for (name, major) in [("newer", (45 + jdk.feature) as u16), ("anachronistic", 52)] {
        let dir = root.join("prebuilt").join(name);
        copy_tree(&root.join("prebuilt/plain"), &dir);
        let info_class = dir.join("module-info.class");
        let mut class = std::fs::read(&info_class).unwrap();
        class[6..8].copy_from_slice(&major.to_be_bytes());
        std::fs::write(&info_class, class).unwrap();
    }
    let unmappable = root.join("source-path-unmappable/msrc");
    copy_tree(&root.join("source-path-latin1/msrc"), &unmappable);
    let mods = root.join("prebuilt/lib").display().to_string();
    let uses_x =
        "package app;\npublic class U {\n    int f() {\n        return B.I.x();\n    }\n}\n";
    let uses_q = "package app;\npublic class Main {\n    q.X x;\n}\n";
    for (name, info) in [
        ("source-path", reads),
        ("source-path-not-read", plain),
        ("source-path-outside", plain),
    ] {
        write(&root.join(name), "msrc/module-info.java", info);
        write(&root.join(name), "msrc/app/Helper.java", helper);
    }
    let explicit = "module app {\n    requires java.sql;\n}\n";
    let cases = [
        (
            fixture(
                root,
                "source-path",
                &[("msrc/app/Main.java", main)],
                &["-sourcepath", "msrc"],
            ),
            None,
        ),
        (
            fixture(
                root,
                "source-path-not-read",
                &[("msrc/app/Main.java", main)],
                &["-sourcepath", "msrc"],
            ),
            None,
        ),
        (
            fixture(
                root,
                "source-path-outside",
                &[("src/app/Main.java", main)],
                &["-sourcepath", "msrc"],
            ),
            None,
        ),
        (
            fixture(
                root,
                "explicit-outside",
                &[
                    ("src/module-info.java", explicit),
                    ("other/app/Main.java", main),
                ],
                &["-sourcepath", "src"],
            ),
            Some("reads"),
        ),
        (
            fixture(root, "class-output", &[("src/app/Main.java", main)], &[]),
            Some("reads"),
        ),
        (
            fixture(
                root,
                "class-output-not-read",
                &[("src/app/Main.java", main)],
                &[],
            ),
            Some("plain"),
        ),
        (
            fixture(
                root,
                "explicit-class-output",
                &[
                    ("src/module-info.java", explicit),
                    ("src/app/Main.java", main),
                ],
                &[],
            ),
            Some("plain"),
        ),
        (
            fixture(
                root,
                "class-output-wins",
                &[("msrc/app/U.java", uses_x)],
                &["-sourcepath", "msrc"],
            ),
            Some("nested"),
        ),
        (
            fixture(
                root,
                "stale-package",
                &[
                    ("src/module-info.java", "module app {\n    requires m;\n}\n"),
                    ("src/app/Main.java", uses_q),
                ],
                &["--module-path", &mods],
            ),
            Some("stale"),
        ),
        (
            fixture(
                root,
                "stale-package-clean",
                &[
                    ("src/module-info.java", "module app {\n    requires m;\n}\n"),
                    ("src/app/Main.java", uses_q),
                ],
                &["--module-path", &mods],
            ),
            None,
        ),
        (
            fixture(root, "bad-class", &[("src/app/Main.java", main)], &[]),
            Some("bad"),
        ),
        (
            fixture(
                root,
                "empty-source",
                &[("msrc/app/Main.java", main)],
                &["-sourcepath", "msrc"],
            ),
            None,
        ),
        (
            fixture(
                root,
                "empty-source-path",
                &[
                    ("src/module-info.java", explicit),
                    ("src/app/Main.java", main),
                ],
                &["-sourcepath", ""],
            ),
            None,
        ),
        (
            fixture(
                root,
                "other-patch",
                &[
                    ("src/module-info.java", explicit),
                    ("src/app/Main.java", main),
                    (
                        "extra/java/util/Extra.java",
                        "package java.util;\npublic class Extra { }\n",
                    ),
                ],
                &["-sourcepath", "src", "--patch-module", "java.base=extra"],
            ),
            None,
        ),
        (
            fixture(
                root,
                "source-path-release-17",
                &[("msrc/app/Main.java", main)],
                &["-sourcepath", "msrc", "--release", "17"],
            ),
            None,
        ),
        (
            fixture(
                root,
                "empty-source-path-incremental",
                &[
                    ("src/module-info.java", explicit),
                    ("src/app/Main.java", main),
                ],
                &["-sourcepath", ""],
            ),
            Some("reads"),
        ),
        (
            fixture(
                root,
                "multi-stale-not-exported",
                &[
                    msp_a[0],
                    msp_a[1],
                    ("msp/b/module-info.java", "module b {\n    requires a;\n}\n"),
                    ("msp/b/b/B.java", uses_internal),
                ],
                &["--module-source-path", "msp"],
            ),
            Some("multi-stale"),
        ),
        (
            fixture(
                root,
                "multi-stale-not-read",
                &[
                    msp_a[0],
                    msp_a[1],
                    ("msp/b/module-info.java", "module b {\n}\n"),
                    ("msp/b/b/B.java", uses_internal),
                ],
                &["--module-source-path", "msp"],
            ),
            Some("multi-stale"),
        ),
        (
            fixture(
                root,
                "source-path-latin1",
                &[("msrc/app/Main.java", main)],
                &["-sourcepath", "msrc", "-encoding", "ISO-8859-1"],
            ),
            None,
        ),
        (
            fixture(
                root,
                "multi-output-exported",
                &[
                    ("msp/a/module-info.java", exports_gen),
                    msp_a[1],
                    ("msp/b/module-info.java", "module b {\n    requires a;\n}\n"),
                    (
                        "msp/b/b/B.java",
                        "package b;\npublic class B {\n    a.gen.G g;\n}\n",
                    ),
                ],
                &["--module-source-path", "msp"],
            ),
            Some("multi-gen"),
        ),
        (
            fixture(
                root,
                "source-path-unmappable",
                &[("msrc/app/Main.java", main)],
                &["-sourcepath", "msrc", "-encoding", "US-ASCII"],
            ),
            None,
        ),
        (
            fixture(
                root,
                "class-output-anachronistic",
                &[("src/app/Main.java", main)],
                &[],
            ),
            Some("anachronistic"),
        ),
        (
            fixture(
                root,
                "class-output-newer-major",
                &[("src/app/Main.java", main)],
                &[],
            ),
            Some("newer"),
        ),
        (
            fixture(
                root,
                "patched-and-msp",
                &[
                    msp_a[0],
                    msp_a[1],
                    ("msp/b/module-info.java", "module b {\n}\n"),
                    ("msp/b/b/B.java", "package b;\npublic class B { }\n"),
                ],
                &["--module-source-path", "msp", "--patch-module", "a=msp/b"],
            ),
            None,
        ),
        (
            fixture(
                root,
                "patched-class-output",
                &[(
                    "test/q/T.java",
                    "package q;\npublic class T {\n    int v = K.k();\n}\n",
                )],
                &["--module-path", &lib_modules, "--patch-module", "m=test"],
            ),
            Some("patch-output"),
        ),
    ];
    compare_all(&jdk, root, &cases);
}

#[test]
fn unparsable_single_module_is_reported() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(root, "msrc/module-info.java", "module app { requires ; }\n");
    let main = write(
        root,
        "msrc/app/Main.java",
        "package app;\npublic class Main { }\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .env("JAVA_HOME", &jdk.home)
        .current_dir(root)
        .args(["-sourcepath", "msrc", "-d", "out"])
        .arg(&main)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("module-info.java:1: error"), "{stderr}");
}

#[test]
fn upgrade_module_path_and_system_match_javac() {
    let Some(jdk) = jdk::latest() else {
        eprintln!("no JDK found: system module tests skipped");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    prebuild(
        &jdk,
        root,
        "upgrade/java.compiler",
        &[
            (
                "module-info.java",
                "module java.compiler {\n    exports javax.lang.model;\n    exports extra;\n}\n",
            ),
            (
                "javax/lang/model/Fake.java",
                "package javax.lang.model;\npublic class Fake { }\n",
            ),
            (
                "extra/Extra.java",
                "package extra;\npublic class Extra { }\n",
            ),
        ],
    );
    let upgrade = root.join("prebuilt/upgrade").display().to_string();
    let upgraded = "public class U {\n    javax.lang.model.Fake f;\n    extra.Extra e;\n}\n";
    let sequenced = "public class S {\n    java.util.SequencedCollection<String> s;\n}\n";
    let home = jdk.home.display().to_string();
    let mut cases: Vec<(Fixture, Option<&str>)> = vec![
        (
            fixture(
                root,
                "upgrade",
                &[("src/U.java", upgraded)],
                &["--upgrade-module-path", &upgrade],
            ),
            None,
        ),
        (
            fixture(
                root,
                "upgrade-replaces",
                &[(
                    "src/V.java",
                    "public class V {\n    javax.lang.model.SourceVersion v;\n}\n",
                )],
                &["--upgrade-module-path", &upgrade],
            ),
            None,
        ),
        (
            fixture(
                root,
                "upgrade-limit",
                &[("src/U.java", upgraded)],
                &[
                    "--upgrade-module-path",
                    &upgrade,
                    "--limit-modules",
                    "java.base",
                ],
            ),
            None,
        ),
        (
            fixture(
                root,
                "upgrade-not-module-path",
                &[("src/U.java", upgraded)],
                &[
                    "--upgrade-module-path",
                    &upgrade,
                    "--add-modules",
                    "ALL-MODULE-PATH",
                ],
            ),
            None,
        ),
        (
            fixture(
                root,
                "upgrade-named",
                &[
                    (
                        "src/module-info.java",
                        "module m {\n    requires java.compiler;\n}\n",
                    ),
                    (
                        "src/m/W.java",
                        "package m;\npublic class W {\n    extra.Extra e;\n    javax.lang.model.Fake f;\n    java.sql.Connection c;\n}\n",
                    ),
                ],
                &["--upgrade-module-path", &upgrade],
            ),
            None,
        ),
        (
            fixture(
                root,
                "system-current",
                &[("src/S.java", sequenced)],
                &["--system", &home],
            ),
            None,
        ),
        (
            fixture(
                root,
                "system-not-a-jdk",
                &[("src/S.java", sequenced)],
                &["--system", &upgrade],
            ),
            None,
        ),
    ];
    let others: Vec<String> = jdk::discover()
        .into_iter()
        .filter(|j| j.feature >= 9 && j.feature != jdk.feature)
        .map(|j| j.home.display().to_string())
        .collect();
    for (i, other) in others.iter().enumerate() {
        cases.push((
            fixture(
                root,
                &format!("system-other-{i}"),
                &[("src/S.java", sequenced)],
                &["--system", other],
            ),
            None,
        ));
    }
    compare_all(&jdk, root, &cases);
}

#[test]
fn bad_source_file_is_scoped_to_its_module() {
    let Some(jdk) = jdk::latest() else {
        eprintln!("no JDK found: bad source module test skipped");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let dir = root.join("bad-source-module");
    let msrc = dir.join("msrc");
    write(&msrc, "ma/module-info.java", "module ma {}\n");
    write(&msrc, "ma/p/A.java", "package p;\nclass Other {}\n");
    write(&msrc, "mb/module-info.java", "module mb { exports p; }\n");
    write(&msrc, "mb/p/A.java", "package p;\npublic class A {}\n");
    write(&msrc, "mc/module-info.java", "module mc { requires mb; }\n");
    let z = write(
        &msrc,
        "mc/r/Z.java",
        "package r;\nclass Z { p.A a; Object o = new p.A(); }\n",
    );
    let u = write(&msrc, "ma/p/U.java", "package p;\nclass U { A a; }\n");
    let module_path = msrc.display().to_string();
    let case = Fixture {
        name: "bad-source-module".to_string(),
        dir,
        sources: vec![z, u],
        options: vec!["--module-source-path".to_string(), module_path],
        main: None,
        program_args: Vec::new(),
        min_jdk: None,
        max_jdk: None,
        exact_stderr: false,
    };
    let dir = root.join("bad-source-required-module");
    let msrc = dir.join("msrc");
    write(&msrc, "n/module-info.java", "module n { exports p; }\n");
    write(&msrc, "n/p/A.java", "package p;\nclass Other {}\n");
    write(&msrc, "n/p/B.java", "package p;\npublic class B {}\n");
    write(&msrc, "m/module-info.java", "module m { requires n; }\n");
    let imports = write(
        &msrc,
        "m/q/U.java",
        "package q;\nimport p.A;\nclass U { p.B b; }\n",
    );
    let qualified = write(&msrc, "m/q/V.java", "package q;\nclass V { p.A a; }\n");
    let module_path = msrc.display().to_string();
    let required = Fixture {
        name: "bad-source-required-module".to_string(),
        dir,
        sources: vec![imports, qualified],
        options: vec![
            "-XDrawDiagnostics".to_string(),
            "--module-source-path".to_string(),
            module_path,
        ],
        main: None,
        program_args: Vec::new(),
        min_jdk: None,
        max_jdk: None,
        exact_stderr: false,
    };
    compare_all(&jdk, root, &[(case, None), (required, None)]);
}

#[test]
fn inherited_static_members_of_inaccessible_classes_link() {
    let Some(jdk) = jdk::latest() else {
        eprintln!("no JDK found: inherited static member test skipped");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let src = work.path().join("src");
    let sources = [
        ("ma/module-info.java", "module ma { exports x; }\n"),
        (
            "ma/internal/Hidden.java",
            "package internal;\npublic class Hidden {\n    public static String field = \"field\";\n    public static String method() { return \"method\"; }\n}\n",
        ),
        (
            "ma/x/Unexported.java",
            "package x;\npublic class Unexported extends internal.Hidden { }\n",
        ),
        (
            "ma/x/PackagePrivate.java",
            "package x;\npublic class PackagePrivate extends Base { }\nclass Base {\n    public static String field = \"field\";\n    public static String method() { return \"method\"; }\n}\n",
        ),
        ("mb/module-info.java", "module mb { requires ma; }\n"),
        (
            "mb/y/First.java",
            "package y;\npublic class First extends x.Unexported {\n    static class Nested { String read() { return field + method(); } }\n    public static void main(String[] args) {\n        System.out.println(new Nested().read() + new Second.Nested().read());\n    }\n}\n",
        ),
        (
            "mb/y/Second.java",
            "package y;\nclass Second extends x.PackagePrivate {\n    static class Nested { String read() { return field + method(); } }\n}\n",
        ),
    ]
    .map(|(path, text)| write(&src, path, text));
    let out = work.path().join("out");
    run(Command::new(env!("CARGO_BIN_EXE_merapi"))
        .env("JAVA_HOME", &jdk.home)
        .arg("--module-source-path")
        .arg(&src)
        .arg("-d")
        .arg(&out)
        .args(&sources));
    let output = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("--module-path")
        .arg(&out)
        .args(["-m", "mb/y.First"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "fieldmethodfieldmethod",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn ecj_reads_the_versions_of_a_jar_only_with_a_release() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let info = write(root, "lib/module-info.java", "module named.lib { }\n");
    let library = write(root, "lib/l/L.java", "package l;\npublic class L { }\n");
    for (output, source) in [("base", &library), ("versions", &info)] {
        run(Command::new(jdk.javac())
            .args(["--release", "11", "-d"])
            .arg(root.join(output))
            .arg(source));
    }
    run(Command::new(jdk.tool("jar"))
        .current_dir(root)
        .args(["--create", "--file", "plain-lib-1.0.jar", "-C", "base", "."])
        .args(["--release", "11", "-C", "versions", "."]));
    write(
        root,
        "m/module-info.java",
        "module m { requires named.lib; }\n",
    );
    write(
        root,
        "p/module-info.java",
        "module p { requires plain.lib; }\n",
    );
    write(root, "Old.java", "class Old { int x = new l.L().old; }\n");
    write(
        root,
        "New.java",
        "class New { int x = new l.L().recent; }\n",
    );
    let compile = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=ecj", "-d", "none"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    };
    let jar = "plain-lib-1.0.jar";
    for (level, plain) in [("-21", true), ("--release=21", false)] {
        let level: Vec<&str> = level.split('=').collect();
        for (source, expected) in [
            ("p/module-info.java", plain),
            ("m/module-info.java", !plain),
        ] {
            let mut args = level.clone();
            args.extend(["-p", jar, source]);
            assert_eq!(compile(&args), expected, "{args:?}");
        }
    }
}

#[test]
fn reads_the_modules_of_jmod_files() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    if !jdk.tool("jmod").is_file() {
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let info = write(root, "lib/module-info.java", "module lib { exports l; }\n");
    let library = write(root, "lib/l/L.java", "package l;\npublic class L { }\n");
    run(Command::new(jdk.javac())
        .arg("-d")
        .arg(root.join("classes"))
        .args([&info, &library]));
    std::fs::create_dir(root.join("mods")).unwrap();
    run(Command::new(jdk.tool("jmod")).current_dir(root).args([
        "create",
        "--class-path",
        "classes",
        "mods/lib.jmod",
    ]));
    std::fs::write(root.join("bad.jmod"), b"JM\x01\x01").unwrap();
    write(root, "module-info.java", "module m { requires lib; }\n");
    write(root, "p/P.java", "package p;\nclass P { l.L l; }\n");
    write(root, "U.java", "class U { l.L l; }\n");
    let compile = |mode: &str, args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .args([mode, "-source", "21", "-target", "21", "-d", "out"])
            .args(args)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.success(), text)
    };
    for mode in ["--mode=javac", "--mode=ecj"] {
        for path in ["mods/lib.jmod", "mods"] {
            let (success, text) = compile(mode, &["-p", path, "module-info.java", "p/P.java"]);
            assert!(success, "{mode} {path}\n{text}");
        }
        let (success, text) = compile(mode, &["-cp", "mods/lib.jmod", "U.java"]);
        assert_eq!(success, mode == "--mode=ecj", "{mode}\n{text}");
    }
    let (success, text) = compile("--mode=javac", &["-p", "bad.jmod", "U.java"]);
    assert!(!success);
    assert!(text.contains("error: cannot read file bad.jmod"), "{text}");
}

fn java_base_requires_version(bytes: &[u8]) -> String {
    let cf = merapi_classfile::ClassFile::parse(bytes).unwrap();
    let raw = cf
        .attributes
        .find(&cf.constant_pool, "Module")
        .expect("Module attribute");
    let merapi_classfile::Attribute::Module(module) = raw.decode(&cf.constant_pool).unwrap() else {
        panic!("expected Module attribute");
    };
    let require = module
        .requires
        .iter()
        .find(|r| cf.constant_pool.module_name(r.module).unwrap() == "java.base")
        .expect("java.base requirement");
    cf.constant_pool.str(require.version).unwrap().into_owned()
}

#[test]
fn release_sets_platform_module_requires_version() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let info = write(root, "src/module-info.java", "module test {}\n");
    let class = write(
        root,
        "src/test/Test.java",
        "package test;\npublic class Test {}\n",
    );
    let mut targets = vec!["21".to_string()];
    let current = jdk.feature.to_string();
    if !targets.contains(&current) {
        targets.push(current);
    }
    for target in targets {
        let expected = root.join(format!("expected-{target}"));
        let actual = root.join(format!("actual-{target}"));
        let mut javac = Command::new(jdk.javac());
        javac
            .current_dir(root)
            .env_remove("JDK_JAVAC_OPTIONS")
            .args(["--release", &target, "-d"])
            .arg(&expected)
            .args([&info, &class]);
        run(&mut javac);
        let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
        merapi
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .env_remove("JDK_JAVAC_OPTIONS")
            .args(["--mode=javac", "--release", &target, "-d"])
            .arg(&actual)
            .args([&info, &class]);
        run(&mut merapi);
        let expected_version =
            java_base_requires_version(&std::fs::read(expected.join("module-info.class")).unwrap());
        let actual_version =
            java_base_requires_version(&std::fs::read(actual.join("module-info.class")).unwrap());
        assert!(expected_version.starts_with(&target), "{expected_version}");
        assert_eq!(actual_version, expected_version);
    }
}

#[test]
fn module_compile_preserves_up_to_date_class_files() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let info = write(root, "src/m1x/module-info.java", "module m1x {}\n");
    let class = write(
        root,
        "src/m1x/test/Test.java",
        "package test;\npublic class Test {}\n",
    );
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(100);
    for source in [&info, &class] {
        std::fs::File::options()
            .write(true)
            .open(source)
            .unwrap()
            .set_modified(old)
            .unwrap();
    }
    let compile = |merapi: bool, out: &Path| {
        let mut command = match merapi {
            true => Command::new(env!("CARGO_BIN_EXE_merapi")),
            false => Command::new(jdk.javac()),
        };
        if merapi {
            command.arg("--mode=javac").env("JAVA_HOME", &jdk.home);
        }
        command
            .current_dir(root)
            .env_remove("JDK_JAVAC_OPTIONS")
            .args(["-m", "m1x", "--module-source-path", "src", "-d"])
            .arg(out);
        run(&mut command);
    };
    for merapi in [false, true] {
        let out = root.join(if merapi { "actual" } else { "expected" });
        let classes = [
            out.join("m1x/module-info.class"),
            out.join("m1x/test/Test.class"),
        ];
        compile(merapi, &out);
        let times = |paths: &[PathBuf]| -> Vec<std::time::SystemTime> {
            paths
                .iter()
                .map(|path| std::fs::metadata(path).unwrap().modified().unwrap())
                .collect()
        };
        let before = times(&classes);
        compile(merapi, &out);
        assert_eq!(before, times(&classes), "merapi={merapi}");
    }
}
