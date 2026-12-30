use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

use merapi_testkit::jdk::{self, Jdk};

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn age(path: &Path, seconds: u64) {
    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 - seconds);
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

fn archive(jdk: &Jdk, work: &Path, name: &str, dir: &str) {
    let status = Command::new(jdk.tool("jar"))
        .current_dir(work)
        .args(["cf", name, "-C", dir, "."])
        .status()
        .unwrap();
    assert!(status.success());
}

fn classes(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                found.push((name, fs::read(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

type Outcome = (bool, String, Vec<(String, Vec<u8>)>);

fn compile(mut command: Command, work: &Path, out: &str, args: &[&str]) -> Outcome {
    let out = work.join(out);
    let _ = fs::remove_dir_all(&out);
    fs::create_dir(&out).unwrap();
    let output = command
        .current_dir(work)
        .arg("-d")
        .arg(&out)
        .args(args)
        .arg("Main.java")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.success(), text, classes(&out))
}

#[test]
fn sources_in_archives_are_found_like_javac() {
    let jdks = jdk::discover();
    assert!(!jdks.is_empty() || std::env::var_os("CI").is_none());
    for jdk in jdks.into_iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let work = work.path();
        let source =
            "package j; public class Q { public int x() { return 1; } public class I { } }";
        let changed =
            "package j; public class Q { public long x() { return 1; } public class I { } }";
        write(
            &work.join("Main.java"),
            "import j.*; class Main { Q q; int x = new Q().x(); Q.I i; }",
        );
        write(&work.join("src/j/Q.java"), source);
        write(
            &work.join("bad/j/Q.java"),
            "package j; public class Q { public int x() { return 1 } public class I { } }",
        );
        let status = Command::new(jdk.javac())
            .current_dir(work)
            .args(["-d", "lib", "src/j/Q.java"])
            .status()
            .unwrap();
        assert!(status.success());
        write(&work.join("lib/j/Q.java"), changed);
        archive(&jdk, work, "src.jar", "src");
        archive(&jdk, work, "bad.zip", "bad");
        for (name, class, source) in [("older.jar", 0, 90_000), ("newer.jar", 90_000, 0)] {
            age(&work.join("lib/j/Q.class"), class);
            age(&work.join("lib/j/Q$I.class"), class);
            age(&work.join("lib/j/Q.java"), source);
            archive(&jdk, work, name, "lib");
        }
        let same = ["j/Q.class", "j/Q$I.class", "j/Q.java"];
        for name in same {
            age(&work.join("lib").join(name), 0);
        }
        age(&work.join("src/j/Q.java"), 0);
        archive(&jdk, work, "same-src.jar", "src");
        write(&work.join("MANIFEST"), "Multi-Release: true\n");
        write(
            &work.join("versions/META-INF/versions/17/j/Q.java"),
            "package j; public class Q { public String x() { return null; } class I { } }",
        );
        for (order, names) in [("class", same), ("source", [same[2], same[0], same[1]])] {
            let mut command = Command::new(jdk.tool("jar"));
            command.current_dir(work);
            command.arg("cf").arg(format!("same-{order}.jar"));
            for name in names {
                command.args(["-C", "lib", name]);
            }
            assert!(command.status().unwrap().success());
        }
        for (name, dir) in [("versions.jar", "src"), ("old-versions.jar", "lib")] {
            age(&work.join("lib/j/Q.java"), 90_000);
            let status = Command::new(jdk.tool("jar"))
                .current_dir(work)
                .args(["cfm", name, "MANIFEST", "-C", dir, "."])
                .args(["-C", "versions", "."])
                .status()
                .unwrap();
            assert!(status.success());
        }
        let versioned = "versions/META-INF/versions/17/j";
        for name in ["Q.class", "Q$I.class"] {
            fs::copy(
                work.join("lib/j").join(name),
                work.join(versioned).join(name),
            )
            .unwrap();
            age(&work.join(versioned).join(name), 0);
        }
        age(&work.join("lib/j/Q.java"), 0);
        write(
            &work.join("only/META-INF/versions/17/j/Q.java"),
            "package j; public class Q { public int x() { return 1; } public class I { } }",
        );
        write(&work.join("only/k/K.java"), "package k; public class K { }");
        let class = "META-INF/versions/17/j/Q.class";
        for (name, entries) in [
            (
                "moved-class.jar",
                &[("versions", class), ("lib", same[2]), ("lib", same[0])][..],
            ),
            (
                "moved-source.jar",
                &[("versions", class), ("lib", same[0]), ("lib", same[2])],
            ),
            ("only.jar", &[("only", ".")]),
        ] {
            let mut command = Command::new(jdk.tool("jar"));
            command.current_dir(work).args(["cfm", name, "MANIFEST"]);
            for (dir, entry) in entries {
                command.args(["-C", dir, entry]);
            }
            command.args(["-C", "lib", same[1]]);
            assert!(command.status().unwrap().success());
        }
        for args in [
            &["-sourcepath", "src.jar"][..],
            &["-cp", "moved-class.jar"],
            &["-cp", "moved-class.jar", "--release", "11"],
            &["-cp", "moved-source.jar"],
            &["-cp", "moved-source.jar", "--release", "17"],
            &["-cp", "only.jar"],
            &["-sourcepath", "only.jar"],
            &["-cp", "same-class.jar"],
            &["-cp", "same-source.jar"],
            &["-cp", "same-class.jar", "-sourcepath", "same-src.jar"],
            &["-cp", "same-src.jar:same-source.jar"],
            &["-cp", "same-class.jar:same-src.jar"],
            &["-cp", "versions.jar"],
            &["-sourcepath", "versions.jar"],
            &["-sourcepath", "versions.jar", "--release", "11"],
            &["-cp", "old-versions.jar"],
            &["-cp", "old-versions.jar", "--release", "17"],
            &["-cp", "old-versions.jar", "--release", "11"],
            &["-cp", "old-versions.jar", "-Xprefer:source"],
            &["-cp", "src.jar"],
            &["-sourcepath", "src.jar", "-implicit:none"],
            &["-sourcepath", "absent.jar:src.jar:bad.zip"],
            &["-cp", "bad.zip"],
            &["-cp", "bad.zip", "-XDrawDiagnostics"],
            &["-cp", "older.jar"],
            &["-cp", "newer.jar"],
            &["-cp", "older.jar", "-Xprefer:source"],
            &["-cp", "older.jar", "-sourcepath", "src"],
        ] {
            let separator = if cfg!(windows) { ";" } else { ":" };
            let args: Vec<String> = args
                .iter()
                .map(|arg| match arg.contains(".jar:") {
                    true => arg.replace(':', separator),
                    false => arg.to_string(),
                })
                .collect();
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let expected = compile(Command::new(jdk.javac()), work, "expected", &args);
            let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
            merapi.env("JAVA_HOME", &jdk.home).arg("--mode=javac");
            let found = compile(merapi, work, "found", &args);
            assert_eq!(expected.0, found.0, "{args:?}: {}", found.1);
            assert_eq!(expected.1, found.1, "{args:?}");
            assert!(expected.2 == found.2, "{args:?}: classes differ");
        }
    }
}
