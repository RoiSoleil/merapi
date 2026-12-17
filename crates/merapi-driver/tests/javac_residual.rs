use std::process::Command;

use merapi_testkit::jdk;

fn compile_javac(source: &str, args: &[&str]) -> Option<(bool, String)> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("T.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=javac", "--release", "21"])
        .args(args)
        .args(["-d", "none", "T.java"])
        .output()
        .unwrap();
    Some((
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned()
            + &String::from_utf8_lossy(&output.stdout),
    ))
}

#[test]
fn erased_generic_return_overrides_compile_like_javac() {
    let sources = [
        "interface I { <T extends Number> T m(T t); }\nclass M implements I { public Number m(Number n) { return n; } }\n",
        "interface I { <T extends Object & Comparable<T>> T m(T t); }\nclass M implements I { public Object m(Object n) { return n; } }\n",
        "interface I<U, V> { Z<U> foo(Object o, V v); }\nclass M<U, V> implements I<U, V> { public Z<Object> foo(Object o, Object v) { return null; } }\nclass Z<W> {}\n",
    ];
    for source in sources {
        let Some((success, text)) = compile_javac(source, &["-Xlint:unchecked"]) else {
            return;
        };
        assert!(success, "{source}: {text}");
        assert!(text.contains("warning: [unchecked]"), "{source}: {text}");
        assert!(!text.contains("incompatible"), "{source}: {text}");
    }
}

#[test]
fn functional_interface_sealed_reports_javac_annotation_error() {
    let source = "@FunctionalInterface\nsealed interface S permits Impl { void a(); }\nfinal class Impl implements S { public void a() {} }\n";
    let Some((success, text)) = compile_javac(source, &["-XDrawDiagnostics"]) else {
        return;
    };
    assert!(!success, "{text}");
    assert!(
        text.contains(
            "compiler.err.bad.functional.intf.anno.1: (compiler.misc.not.a.functional.intf: S)"
        ),
        "{text}"
    );
    assert!(!text.contains("may not be declared sealed"), "{text}");
}
