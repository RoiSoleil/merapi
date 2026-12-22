use std::process::Command;

use merapi_testkit::jdk;

fn compile_javac(source: &str, args: &[&str]) -> Option<(bool, String)> {
    compile_javac_file("T.java", source, args)
}

fn compile_javac_file(file: &str, source: &str, args: &[&str]) -> Option<(bool, String)> {
    compile_javac_release_file(file, source, "21", args)
}

fn compile_javac_release(source: &str, release: &str, args: &[&str]) -> Option<(bool, String)> {
    compile_javac_release_file("T.java", source, release, args)
}

fn compile_javac_release_file(
    file: &str,
    source: &str,
    release: &str,
    args: &[&str],
) -> Option<(bool, String)> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join(file), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=javac", "--release", release])
        .args(args)
        .args(["-d", "none", file])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    Some((output.status.success(), text.replace("\r\n", "\n")))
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
fn qualified_erroneous_supertype_orders_qualifier_before_base_check() {
    let source = "class O<T> { final class F<U> {} class C<U> {} }\nclass A<T> extends O<Missing>.F<String> {}\nclass E<T> implements O<Missing>.C<String> {}\n";
    let Some((success, text)) = compile_javac(source, &[]) else {
        return;
    };
    assert!(!success);
    assert_eq!(
        text,
        "T.java:2: error: cannot find symbol\nclass A<T> extends O<Missing>.F<String> {}\n                     ^\n  symbol: class Missing\nT.java:2: error: cannot inherit from final O.F\nclass A<T> extends O<Missing>.F<String> {}\n                             ^\nT.java:3: error: cannot find symbol\nclass E<T> implements O<Missing>.C<String> {}\n                        ^\n  symbol: class Missing\nT.java:3: error: interface expected here\nclass E<T> implements O<Missing>.C<String> {}\n                                ^\nT.java:2: error: an enclosing instance that contains O.F is required\nclass A<T> extends O<Missing>.F<String> {}\n^\n5 errors\n"
    );
}

#[test]
fn erroneous_qualifier_keeps_qualified_supertype_base_checks() {
    let source =
        "class O<T> { final class F<U> {} }\nclass B<T> extends O<T.Missing>.F<String> {}\n";
    let Some((success, text)) = compile_javac(source, &[]) else {
        return;
    };
    assert!(!success);
    assert_eq!(
        text,
        "T.java:2: error: cannot select from a type variable\nclass B<T> extends O<T.Missing>.F<String> {}\n                      ^\nT.java:2: error: cannot inherit from final O.F\nclass B<T> extends O<T.Missing>.F<String> {}\n                               ^\nT.java:2: error: an enclosing instance that contains O.F is required\nclass B<T> extends O<T.Missing>.F<String> {}\n^\n3 errors\n"
    );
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

#[test]
fn parameterized_supertype_static_members_check_base_before_static_selection() {
    let cases = [
        (
            "class O<T> { static final class FS<U> {} }\nclass A extends O<String>.FS<String> {}\n",
            "C.java:2: error: cannot inherit from final FS\nclass A extends O<String>.FS<String> {}\n                         ^\n1 error\n",
        ),
        (
            "class O<T> { static class I<U> {} }\nclass B implements O<String>.I<String> {}\n",
            "C.java:2: error: interface expected here\nclass B implements O<String>.I<String> {}\n                            ^\n1 error\n",
        ),
        (
            "class O<T> { static interface II<U> {} }\nclass C extends O<String>.II<String> {}\n",
            "C.java:2: error: no interface expected here\nclass C extends O<String>.II<String> {}\n                         ^\n1 error\n",
        ),
        (
            "class O<T> { static interface II<U> {} }\nclass D implements O<String>.II<String> {}\n",
            "C.java:2: error: cannot select a static class from a parameterized type\nclass D implements O<String>.II<String> {}\n                            ^\n1 error\n",
        ),
        (
            "class O<T> { static class I<U> {} }\nclass E extends O<String>.I<String> {}\n",
            "C.java:2: error: cannot select a static class from a parameterized type\nclass E extends O<String>.I<String> {}\n                         ^\n1 error\n",
        ),
        (
            "class O<T> { static class I<U> {} }\nclass F extends O<String>.I<Missing> {}\n",
            "C.java:2: error: cannot find symbol\nclass F extends O<String>.I<Missing> {}\n                            ^\n  symbol: class Missing\nC.java:2: error: cannot select a static class from a parameterized type\nclass F extends O<String>.I<Missing> {}\n                         ^\n2 errors\n",
        ),
        (
            "class O<T> { static class I<U> {} }\nclass G<T> implements O<String>.I<T.Missing> {}\n",
            "C.java:2: error: interface expected here\nclass G<T> implements O<String>.I<T.Missing> {}\n                               ^\nC.java:2: error: cannot select from a type variable\nclass G<T> implements O<String>.I<T.Missing> {}\n                                   ^\n2 errors\n",
        ),
        (
            "class X<T> { static class Y {} }\nfinal class F<T> {}\nclass A extends F<X<String>.Y> {}\n",
            "C.java:3: error: cannot inherit from final F\nclass A extends F<X<String>.Y> {}\n                ^\nC.java:3: error: cannot select a static class from a parameterized type\nclass A extends F<X<String>.Y> {}\n                           ^\n2 errors\n",
        ),
        (
            "class O<T> { static final class F<U> {} }\nclass X<T> { static class Y {} }\nclass A extends O<String>.F<X<String>.Y> {}\n",
            "C.java:3: error: cannot inherit from final F\nclass A extends O<String>.F<X<String>.Y> {}\n                         ^\nC.java:3: error: cannot select a static class from a parameterized type\nclass A extends O<String>.F<X<String>.Y> {}\n                                     ^\n2 errors\n",
        ),
        (
            "class O<T> { static interface II<U> {} }\nclass C implements O<String>.II<String>, MissingIface {}\n",
            "C.java:2: error: cannot find symbol\nclass C implements O<String>.II<String>, MissingIface {}\n                                         ^\n  symbol: class MissingIface\nC.java:2: error: cannot select a static class from a parameterized type\nclass C implements O<String>.II<String>, MissingIface {}\n                            ^\n2 errors\n",
        ),
        (
            "class Base {}\nclass O<T> { static interface II<U> {} }\nclass C extends Base implements O<String>.II<String>, MissingIface {}\n",
            "C.java:3: error: cannot find symbol\nclass C extends Base implements O<String>.II<String>, MissingIface {}\n                                                      ^\n  symbol: class MissingIface\nC.java:3: error: cannot select a static class from a parameterized type\nclass C extends Base implements O<String>.II<String>, MissingIface {}\n                                         ^\n2 errors\n",
        ),
    ];
    for (source, expected) in cases {
        let Some((success, text)) = compile_javac_file("C.java", source, &[]) else {
            return;
        };
        assert!(!success, "{source}: {text}");
        assert_eq!(text, expected, "{source}");
    }
}

#[test]
fn erroneous_head_type_still_resolves_type_arguments() {
    let cases = [
        (
            "class C implements Missing<T.Missing> {}\n",
            "C.java:1: error: cannot find symbol\nclass C implements Missing<T.Missing> {}\n                   ^\n  symbol: class Missing\nC.java:1: error: package T does not exist\nclass C implements Missing<T.Missing> {}\n                            ^\n2 errors\n",
        ),
        (
            "class O<T> { interface I<U> {} }\nclass D<T> implements O<T>.I<T.Missing> {}\n",
            "C.java:2: error: cannot select from a type variable\nclass D<T> implements O<T>.I<T.Missing> {}\n                              ^\nC.java:2: error: cannot select a static class from a parameterized type\nclass D<T> implements O<T>.I<T.Missing> {}\n                          ^\n2 errors\n",
        ),
        (
            "class E { Missing<A.P<Missing2>> f; }\n",
            "C.java:1: error: cannot find symbol\nclass E { Missing<A.P<Missing2>> f; }\n          ^\n  symbol:   class Missing\n  location: class E\nC.java:1: error: package A does not exist\nclass E { Missing<A.P<Missing2>> f; }\n                   ^\nC.java:1: error: cannot find symbol\nclass E { Missing<A.P<Missing2>> f; }\n                      ^\n  symbol:   class Missing2\n  location: class E\n3 errors\n",
        ),
        (
            "class C implements Missing<Missing2> {}\n",
            "C.java:1: error: cannot find symbol\nclass C implements Missing<Missing2> {}\n                   ^\n  symbol: class Missing\nC.java:1: error: cannot find symbol\nclass C implements Missing<Missing2> {}\n                           ^\n  symbol: class Missing2\n2 errors\n",
        ),
        (
            "class C { A.P<Missing2> f; }\n",
            "C.java:1: error: package A does not exist\nclass C { A.P<Missing2> f; }\n           ^\nC.java:1: error: cannot find symbol\nclass C { A.P<Missing2> f; }\n              ^\n  symbol:   class Missing2\n  location: class C\n2 errors\n",
        ),
        (
            "class O {}\nclass C { O.Missing<Missing2> f; }\n",
            "C.java:2: error: cannot find symbol\nclass C { O.Missing<Missing2> f; }\n           ^\n  symbol:   class Missing\n  location: class O\nC.java:2: error: cannot find symbol\nclass C { O.Missing<Missing2> f; }\n                    ^\n  symbol:   class Missing2\n  location: class C\n2 errors\n",
        ),
        (
            "class O<T> { static class I<U> {} }\nclass E { O<String>.I<Missing> f; }\n",
            "C.java:2: error: cannot find symbol\nclass E { O<String>.I<Missing> f; }\n                      ^\n  symbol:   class Missing\n  location: class E\nC.java:2: error: cannot select a static class from a parameterized type\nclass E { O<String>.I<Missing> f; }\n                   ^\n2 errors\n",
        ),
        (
            "class A { private static class P<T> {} }\nclass B { A.P<Missing> f; }\n",
            "C.java:2: error: P has private access in A\nclass B { A.P<Missing> f; }\n           ^\nC.java:2: error: cannot find symbol\nclass B { A.P<Missing> f; }\n              ^\n  symbol:   class Missing\n  location: class B\n2 errors\n",
        ),
    ];
    for (source, expected) in cases {
        let Some((success, text)) = compile_javac_file("C.java", source, &[]) else {
            return;
        };
        assert!(!success, "{source}: {text}");
        assert_eq!(text, expected, "{source}");
    }
}

#[test]
fn sealed_identifiers_compile_on_release_11() {
    let source = "class sealed {}\nclass T {\n    sealed x;\n}\n";
    let Some((success, text)) = compile_javac_release(source, "11", &[]) else {
        return;
    };
    assert!(success, "{text}");
    assert!(!text.contains("sealed classes are not supported"), "{text}");
}

#[test]
fn sealed_generic_casts_accept_both_modes_like_javac() {
    let source = "interface I<T> {}\nsealed interface S<T> permits P {}\nnon-sealed class P<N extends Number> implements S<N>, I<N> {}\nclass T {\n    void f(S<? extends Integer> s) { I<? extends Integer> i = (I<? extends Integer>) s; }\n    void g(S<? super Object> s) { I<? super Object> i = (I<? super Object>) s; }\n}\n";
    let Some((success, text)) = compile_javac(source, &[]) else {
        return;
    };
    assert!(success, "{text}");
}

#[test]
fn sealed_parameterized_instanceof_requires_reifiable_type_like_javac() {
    let source = "interface I<T> {}\nsealed interface S<T> permits P {}\nnon-sealed class P<N extends Number> implements S<N>, I<N> {}\nclass T {\n    boolean h(Object o) {\n        return o instanceof S<? extends Integer> && o instanceof I<? extends Integer>;\n    }\n}\n";
    let Some((success, text)) = compile_javac(source, &[]) else {
        return;
    };
    assert!(!success, "{text}");
    assert!(
        text.contains("error: Object cannot be safely cast to S<? extends Integer>"),
        "{text}"
    );
    assert!(
        text.contains("error: Object cannot be safely cast to I<? extends Integer>"),
        "{text}"
    );
}

#[test]
fn deferred_lint_warnings_follow_declaration_attribution_like_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let files = ["A", "B"].map(|name| {
        let mut source = String::new();
        for i in 0..30 {
            if i % 4 == 0 {
                source += "@SuppressWarnings(\"dangling-doc-comments\")\n";
            }
            let members = if i % 3 == 1 {
                "strictfp void s() {}\n  strictfp void t() {}"
            } else {
                "/** a */ /** b */ int f;\n  /** c */ /** d */ void m() {}"
            };
            source += &format!(
                "class {name}{i} {{\n  Object o = new java.util.ArrayList();\n  {members}\n}}\n"
            );
        }
        let file = format!("{name}.java");
        std::fs::write(work.path().join(&file), source).unwrap();
        file
    });
    for limit in ["7", "50", "1000"] {
        let [expected, actual] = [
            (jdk.javac(), None),
            (env!("CARGO_BIN_EXE_merapi").into(), Some("--mode=javac")),
        ]
        .map(|(tool, mode)| {
            let output = Command::new(tool)
                .args(mode)
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args(["-XDrawDiagnostics", "-Xlint:all", "-Xmaxwarns", limit])
                .args(["-d", "out"])
                .args(&files)
                .output()
                .unwrap();
            assert!(output.status.success());
            String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
        });
        assert_eq!(
            expected.contains("compiler.warn.dangling.doc.comment"),
            jdk.feature >= 23
        );
        assert!(expected.contains("compiler.warn.strictfp"));
        if jdk.feature >= 26 {
            assert_eq!(expected, actual, "-Xmaxwarns {limit}");
        } else if limit == "1000" {
            let [expected, actual] = [&expected, &actual].map(|text| {
                let mut lines: Vec<&str> = text.lines().collect();
                lines.sort_unstable();
                lines
            });
            assert_eq!(expected, actual);
        }
    }
}
