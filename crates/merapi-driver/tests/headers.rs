use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk;

const SOURCE: &str = r#"package p;

import java.lang.annotation.Native;

public class Nat extends Base {
    public static final int I = 42;
    static final long L = -7L;
    static final char C = 0x41;
    static final boolean B = true;
    static final float F = 1.5f;
    static final float FI = 1f / 0;
    static final double D = 1e10;
    static final double DN = -1.0 / 0;
    static final byte BY = -3;
    static final short SH = 300;
    static final String S = "s";
    static final int my_$x = 1;

    public native int add(int a, int b);

    public native int add(long a);

    static native String[] names(Object o, Throwable t, Class<?> c, String s, int[][] m, Inner i, Exception e);

    native void _under$score(boolean[] z, byte b, char c, short s, float f, double d);

    public static class Inner {
        native void x();

        @Native
        static final int K = 3;
    }

    public static class Plain {
        void y() {
        }
    }

    public static class OnlyNative {
        @Native
        static final long Q = 9;
    }

    void loc() {
        class L {
            native void z();
        }
    }
}

class Base {
    static final int BASE = 1;
}
"#;

fn headers(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        out.insert(
            entry.file_name().to_string_lossy().into_owned(),
            std::fs::read_to_string(entry.path()).unwrap(),
        );
    }
    out
}

#[test]
fn native_headers_match_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("src/p/Nat.java");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, SOURCE).unwrap();
    let run = |command: &mut Command, out: &str, options: &[&str]| -> PathBuf {
        let _ = std::fs::remove_dir_all(work.path().join(out));
        let h = work.path().join(out).join("h");
        let status = command
            .args(options)
            .arg("-d")
            .arg(work.path().join(out).join("classes"))
            .arg("-h")
            .arg(&h)
            .arg(&source)
            .status()
            .unwrap();
        assert!(status.success(), "{command:?}");
        h
    };
    for (options, count) in [(&[][..], 3), (&["-XDjavah:full"], 4)] {
        let expected = run(&mut Command::new(jdk.javac()), "javac", options);
        let actual = run(
            Command::new(env!("CARGO_BIN_EXE_merapi"))
                .arg("--mode=javac")
                .env("JAVA_HOME", &jdk.home),
            "merapi",
            options,
        );
        let expected = headers(&expected);
        assert_eq!(expected.len(), count, "{:?}", expected.keys());
        assert_eq!(expected, headers(&actual));
    }
}

#[test]
fn native_header_collision_is_an_error() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("p/H.java");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(
        &source,
        "package p;\nclass A { static class B { native void y(); } }\nclass A_B { native void z(); }\n",
    )
    .unwrap();
    let run = |command: &mut Command, out: &str| {
        command
            .current_dir(work.path())
            .arg("-d")
            .arg(work.path().join(out).join("classes"))
            .arg("-h")
            .arg(work.path().join(out).join("h"))
            .arg("p/H.java")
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
    assert_eq!(expected.status.code(), actual.status.code());
    assert_eq!(
        String::from_utf8_lossy(&expected.stderr),
        String::from_utf8_lossy(&actual.stderr)
    );
    let classes = |out: &str| {
        let mut names: Vec<String> = std::fs::read_dir(work.path().join(out).join("classes/p"))
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    };
    assert_eq!(classes("javac"), classes("merapi"));
}
