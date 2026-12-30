use std::fs;
use std::path::Path;
use std::process::Command;

use merapi_testkit::{Jdk, jdk};

#[test]
fn outputs_match_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    compare(&jdk, "tests/ecj_texts");
}

#[test]
fn preview_apis_match_ecj() {
    if let Some(jdk) = jdk::latest().filter(|j| j.feature == 27) {
        compare(&jdk, "tests/ecj_preview");
    }
}

fn compare(jdk: &Jdk, directory: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(directory);
    let mut cases: Vec<_> = fs::read_dir(root).unwrap().flatten().collect();
    cases.sort_by_key(|c| c.file_name());
    let mut failures = Vec::new();
    for case in cases {
        let read = |name| fs::read_to_string(case.path().join(name)).unwrap_or_default();
        let expected = read("expected").replace("\r\n", "\n");
        let work = tempfile::tempdir().unwrap();
        let mut sources = Vec::new();
        for file in fs::read_dir(case.path()).unwrap().flatten() {
            let name = file.file_name().into_string().unwrap();
            if name.ends_with(".java") || name.ends_with(".prefs") {
                let text = fs::read_to_string(file.path()).unwrap();
                fs::write(work.path().join(&name), text.replace("\r\n", "\n")).unwrap();
            }
            if name.ends_with(".class") {
                fs::copy(file.path(), work.path().join(&name)).unwrap();
            }
            if name.ends_with(".java") {
                sources.push(name);
            }
        }
        sources.sort();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .args(["--mode=ecj", "-proc:none", "-cp", ".", "-d", "out"])
            .args(read("options").split_whitespace())
            .args(sources)
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stderr).unwrap();
        let mut found = format!("{}\n", output.status.success());
        for line in text.lines() {
            match line.split_once(" in ").zip(line.rsplit_once(['/', '\\'])) {
                Some(((kind, _), (_, file))) if line.contains(".java (at line ") => {
                    found += &format!("{kind} in {file}\n");
                }
                _ => found += &format!("{line}\n"),
            }
        }
        if found != expected {
            failures.push(format!(
                "{:?}\n{found}--- expected\n{expected}",
                case.file_name()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn incomplete_module_names_are_reported() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    for body in [
        "uses ;",
        "provides p.S with p.A, ",
        "provides p.S with ",
        "provides , with p.A;",
        "requires ;",
        "exports ;",
        "opens p to ;",
    ] {
        let work = tempfile::tempdir().unwrap();
        let text = format!("module m {{ {body} }}");
        fs::write(work.path().join("module-info.java"), text).unwrap();
        for mode in ["ecj", "javac"] {
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .arg(format!("--mode={mode}"))
                .args(["--release", "21", "-d", "out", "module-info.java"])
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stderr);
            assert!(text.contains(" error"), "{body}: {output:?}");
            assert!(!text.contains("panicked"), "{body}: {text}");
            assert!(!output.status.success(), "{body}: {text}");
        }
    }
}

#[test]
fn required_modules_are_checked_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let run = |program: &Path, args: &[&str]| {
        let mut command = Command::new(program);
        command.args(args).current_dir(work.path());
        command.env("JAVA_HOME", &jdk.home).output().unwrap()
    };
    let write = |name: &str, text: &str| {
        let path = work.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write("lb/lb/L.java", "package lb; public class L { }");
    write("mf", "Automatic-Module-Name: named\n");
    for (name, annotation) in [
        ("d1", "@Deprecated"),
        ("d2", "@Deprecated(since=\"2\")"),
        ("d3", "@Deprecated(forRemoval=true)"),
        ("d4", "@Deprecated(since=\"4\", forRemoval=true)"),
    ] {
        let source = format!("{name}/module-info.java");
        write(&source, &format!("{annotation} module {name} {{ }}"));
        let output = run(&jdk.javac(), &["-d", &format!("mods/{name}"), &source]);
        assert!(output.status.success(), "{output:?}");
    }
    let jar = jdk.tool("jar");
    assert!(
        run(&jdk.javac(), &["-d", "classes", "lb/lb/L.java"])
            .status
            .success()
    );
    for args in [
        ["cf", "mods/lib-1.0.jar", "-C", "classes", "."].as_slice(),
        &["cfm", "mods/other-2.jar", "mf", "-C", "lb", "."],
    ] {
        assert!(run(&jar, args).status.success());
    }
    write(
        "module-info.java",
        "module m { requires lib; requires named; requires d1; requires transitive d2; requires d3; requires static d4; opens none; }",
    );
    let output = run(
        Path::new(env!("CARGO_BIN_EXE_merapi")),
        &[
            "--mode=ecj",
            "--release",
            "21",
            "-p",
            "mods",
            "-d",
            "out",
            "module-info.java",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    let mut found = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.contains(" in ") {
            assert!(line.contains("WARNING in "), "{text}");
            found.push(lines.nth(2).unwrap());
        }
    }
    let expected = [
        "Name of automatic module 'lib' is unstable, it is derived from the module's file name.",
        "The module d1 is deprecated",
        "The module d2 is deprecated since version 2",
        "The module d3 has been deprecated and marked for removal",
        "The module d4 has been deprecated since version 4 and marked for removal",
        "The package none does not exist or is empty",
    ];
    assert_eq!(found, expected, "{text}");
}

#[cfg(unix)]
#[test]
fn access_rules_match_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ecj_access");
    let work = tempfile::tempdir().unwrap();
    let copy = |from: &Path, to: &Path| {
        fs::create_dir_all(to).unwrap();
        for file in fs::read_dir(from).unwrap().flatten() {
            fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
    };
    copy(&root.join("src"), work.path());
    copy(&root.join("lib/a"), &work.path().join("lib/a"));
    copy(&root.join("lib/b"), &work.path().join("lib/b"));
    copy(&root.join("lib/s"), &work.path().join("lib/s"));
    let run = |program: &Path, args: &[&str]| {
        let mut command = Command::new(program);
        command.args(args).current_dir(work.path());
        command.env("JAVA_HOME", &jdk.home).output().unwrap()
    };
    let library = ["-sourcepath", "lib", "-d", "classes", "--release", "8"];
    let sources = ["Sub", "E", "An", "Ex", "I", "P"].map(|n| format!("lib/a/{n}.java"));
    let mut args = library.to_vec();
    args.extend(sources.iter().map(String::as_str));
    args.push("lib/b/Q.java");
    let output = run(&jdk.javac(), &args);
    assert!(output.status.success(), "{output:?}");
    let output = run(&jdk.tool("jar"), &["cf", "lib.jar", "-C", "classes", "."]);
    assert!(output.status.success(), "{output:?}");
    let mut cases: Vec<_> = fs::read_dir(&root).unwrap().flatten().collect();
    cases.retain(|c| c.path().extension().is_some_and(|e| e == "args"));
    assert!(!cases.is_empty());
    for case in cases {
        let options = fs::read_to_string(case.path()).unwrap();
        let mut args = vec!["--mode=ecj", "-proc:none", "-d", "none"];
        args.extend(options.split_whitespace());
        let output = run(Path::new(env!("CARGO_BIN_EXE_merapi")), &args);
        let mut found = format!("{}\n", output.status.success());
        for line in String::from_utf8(output.stderr).unwrap().lines() {
            let shown = line
                .split_once(" in /")
                .map(|(kind, path)| format!("{kind} in {}", path.rsplit_once('/').unwrap().1));
            found += &shown.unwrap_or_else(|| line.to_string());
            found.push('\n');
        }
        let expected = fs::read_to_string(case.path().with_extension("expected")).unwrap();
        assert_eq!(found, expected, "{:?}", case.file_name());
    }
}
