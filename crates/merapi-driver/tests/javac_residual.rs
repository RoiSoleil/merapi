use std::ops::RangeBounds;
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
    assert!(
        jdk::latest().is_some() || std::env::var_os("CI").is_none(),
        "no JDK found on CI"
    );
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
        same_lint_warnings(
            work.path(),
            &files,
            &["-Xmaxwarns", limit],
            21..,
            |jdk, expected| {
                assert_eq!(
                    expected.contains("compiler.warn.dangling.doc.comment"),
                    jdk.feature >= 23
                );
                assert!(expected.contains("compiler.warn.strictfp"));
            },
        );
    }
}

fn same_lint_warnings(
    work: &std::path::Path,
    files: &[impl AsRef<std::ffi::OsStr>],
    args: &[&str],
    features: impl RangeBounds<u32>,
    check: impl Fn(&jdk::Jdk, &str),
) {
    let jdks: Vec<jdk::Jdk> = jdk::discover()
        .into_iter()
        .filter(|jdk| features.contains(&jdk.feature))
        .collect();
    for jdk in jdks {
        let run = |tool: std::path::PathBuf, own: &[&str]| {
            let output = Command::new(tool)
                .args(own)
                .current_dir(work)
                .env("JAVA_HOME", &jdk.home)
                .args(["-XDrawDiagnostics", "-Xlint:all", "-d", "out"])
                .args(args)
                .args(files)
                .output()
                .unwrap();
            assert!(output.status.success());
            String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
        };
        let expected = run(jdk.javac(), &[]);
        check(&jdk, &expected);
        for jobs in ["--jobs=1", "--jobs=4"] {
            let actual = run(env!("CARGO_BIN_EXE_merapi").into(), &["--mode=javac", jobs]);
            assert_eq!(expected, actual, "JDK {} {args:?} {jobs}", jdk.feature);
        }
    }
}

#[test]
fn deferred_lint_warnings_wait_for_their_own_declaration_like_javac_25() {
    let work = tempfile::tempdir().unwrap();
    let old = "@Deprecated public class Old<T> { public static final int C = 1; }\n";
    std::fs::write(work.path().join("Old.java"), old).unwrap();
    std::fs::write(
        work.path().join("Use.java"),
        "@interface V { int value(); }\n\
         @V((int) 1) strictfp class Use<T extends Old> extends Old {\n\
         \x20 @V((int) 2) /** a */ /** b */ Old f = null, /** c */ /** d */ g;\n\
         \x20 final int k = (int) 3L + Old.C, l = 1 / 0;\n\
         \x20 @V((int) 4) strictfp Old m(@V((int) 5) Old p, Old q) {\n\
         \x20   @V((int) 6) Old /** e */ x = null, y;\n\
         \x20   final Old /** f */ z = null;\n\
         \x20   final int /** g */ i = (int) 7L + Old.C;\n\
         \x20   for (final Old e : new Old[0]) {}\n\
         \x20   java.util.function.Function<Object, Object> h = (Object o) -> { Old w; return o; };\n\
         \x20   strictfp class L extends Old { Old r; strictfp void n() {} }\n\
         \x20   new Old() { Old s; };\n\
         \x20   return null;\n\
         \x20 }\n\
         \x20 strictfp enum E { @V((int) 8) P(1 / 0), /** h */ /** i */ Q(2) { Old t; }; E(int i) {} }\n\
         \x20 /** j */ /** k */ strictfp interface I { Old u(); }\n\
         \x20 class J { strictfp void v() {} Object o = new java.util.ArrayList(); }\n\
         \x20 record /** l */ R(@V((int) 9) Old<String> a, Old<String> b) {}\n\
         \x20 record S(@V((int) 9) Old<String> a, Old<String> b) { /** m */ /** n */ @V((int) 10) S { Old c; } }\n\
         \x20 sealed /** o */ interface M permits N {}\n\
         \x20 static non-sealed /** p */ class N implements M {}\n\
         \x20 enum F { X /** q */, Y /** r */ ( /** s */ ); String /** t */ u; }\n\
         \x20 Object c = ( /** u */ int /** v */ ) 1L, d = (Object /** w */ ) null;\n\
         \x20 Object e = (java.util.List< /** x */ ? extends Old>) null, /** y */ j;\n\
         }\n",
    )
    .unwrap();
    for args in [
        &[][..],
        &["-Xmaxwarns", "2"],
        &["-Xmaxwarns", "20"],
        &["-Xlint:-deprecation"],
    ] {
        same_lint_warnings(
            work.path(),
            &["Old.java", "Use.java"],
            args,
            21..=25,
            |_, _| {},
        );
    }
}

#[test]
fn protected_members_stay_inaccessible_to_method_references_in_anonymous_classes() {
    let work = tempfile::tempdir().unwrap();
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let files = [
        (
            "p/A.java",
            "package p;\npublic class A {\n    protected A() { }\n    protected Object m() { return null; }\n}\n",
        ),
        (
            "q/C.java",
            "package q;\nimport java.util.function.*;\nclass C {\n    Object o = new Object() {\n        Supplier<Object> a = p.A::new;\n        Function<p.A, Object> b = p.A::m;\n    };\n}\n",
        ),
    ];
    for (name, text) in files {
        let path = work.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .args(["--mode=javac", "-XDrawDiagnostics", "-d", "none"])
        .args(files.map(|(name, _)| name))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{text}");
    for at in ["C.java:5:30: ", "C.java:6:35: "] {
        assert!(text.contains(at), "{text}");
    }
}

#[test]
fn string_appends_to_generic_fields_through_access_methods_link() {
    let work = tempfile::tempdir().unwrap();
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let files = [
        (
            "p/B.java",
            "package p;\npublic class B<T> { protected T t; }\n",
        ),
        (
            "q/M.java",
            "package q;\n\
             public class M extends p.B<String> {\n\
             \x20 static class P<T> { private T t; }\n\
             \x20 class N {\n\
             \x20   String f() { return t += \"b\"; }\n\
             \x20   int g() { return (t += \"c\").length(); }\n\
             \x20   String h() { String s = t += (t += \"a\"); return s; }\n\
             \x20   String i() { return (String) (t += \"d\"); }\n\
             \x20   String j(P<String> p) { p.t += \"e\"; return p.t += \"f\" + (p.t += \"g\"); }\n\
             \x20 }\n\
             \x20 public static void main(String[] a) {\n\
             \x20   N n = new M().new N();\n\
             \x20   System.out.print(n.f() + n.g() + n.h() + n.i() + n.j(new P<>()));\n\
             \x20 }\n\
             }\n",
        ),
    ];
    for (name, text) in files {
        let path = work.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    for mode in ["--mode=javac", "--mode=ecj"] {
        for release in ["8", "17"] {
            let out = work.path().join(format!("{mode}{release}"));
            std::fs::create_dir(&out).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args([mode, "-nowarn", "--release", release, "-d"])
                .arg(&out)
                .args(files.map(|(name, _)| name))
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            let run = Command::new(jdk.home.join("bin/java"))
                .args(["-Xverify:all", "-cp"])
                .arg(&out)
                .arg("q.M")
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&run.stdout),
                "nullb6nullbcnullbcanullbcnullbcadnullefnulleg",
                "{run:?}"
            );
        }
    }
}

#[test]
fn compound_assignment_through_access_methods_reads_the_field_like_each_compiler() {
    let work = tempfile::tempdir().unwrap();
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let files = [
        (
            "p/B.java",
            "package p;\n\
             public class B<T> {\n\
             \x20 protected int f = 1;\n\
             \x20 protected static long s = 1;\n\
             \x20 protected String t = \"a\";\n\
             \x20 protected boolean z = true;\n\
             \x20 protected Integer i = 1;\n\
             \x20 protected T g;\n\
             }\n",
        ),
        (
            "q/M.java",
            "package q;\n\
             public class M extends p.B<String> {\n\
             \x20 static class I extends p.B<Integer> {\n\
             \x20   { g = 1; }\n\
             \x20   int w() { g = 100; return 1; }\n\
             \x20   class N { int g() { return I.super.g += w(); } }\n\
             \x20 }\n\
             \x20 static class R { int v = 1; }\n\
             \x20 private int h = 1;\n\
             \x20 int w() { f = 100; s = 100; t = \"b\"; z = false; i = 100; g = \"b\"; h = 100; return 1; }\n\
             \x20 R r() { w(); return new R(); }\n\
             \x20 class N {\n\
             \x20   int a() { f += w(); return f; }\n\
             \x20   long b() { return s <<= w(); }\n\
             \x20   String c() { return t += w(); }\n\
             \x20   boolean d() { return z &= w() > 0; }\n\
             \x20   int e() { return i += w(); }\n\
             \x20   String f() { g += w(); return g; }\n\
             \x20   int g() { return M.super.f -= w(); }\n\
             \x20   String h() { return M.super.t += w(); }\n\
             \x20   int i() { return f += r().v; }\n\
             \x20   int j() { return h += w(); }\n\
             \x20 }\n\
             \x20 static N n() { s = 1; M m = new M(); m.g = \"a\"; return m.new N(); }\n\
             \x20 public static void main(String[] a) {\n\
             \x20   System.out.print(n().a() + \" \" + n().b() + \" \" + n().c() + \" \" + n().d() + \" \" + n().e());\n\
             \x20   System.out.print(\" \" + n().f() + \" \" + n().g() + \" \" + n().h() + \" \" + n().i() + \" \" + n().j());\n\
             \x20   System.out.print(\" \" + new I().new N().g());\n\
             \x20 }\n\
             }\n",
        ),
    ];
    for (name, text) in files {
        let path = work.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    for (mode, release, expected) in [
        ("--mode=javac", "8", "101 200 b1 false 2 b1 99 b1 101 101 2"),
        ("--mode=javac", "17", "101 200 b1 false 2 b1 99 b1 101 2 2"),
        ("--mode=ecj", "8", "2 2 a1 true 2 a1 0 a1 2 2 2"),
        ("--mode=ecj", "17", "2 2 a1 true 2 a1 0 a1 2 2 2"),
    ] {
        let out = work.path().join(format!("{mode}{release}"));
        std::fs::create_dir(&out).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args([mode, "-nowarn", "--release", release, "-d"])
            .arg(&out)
            .args(files.map(|(name, _)| name))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let run = Command::new(jdk.home.join("bin/java"))
            .args(["-Xverify:all", "-cp"])
            .arg(&out)
            .arg("q.M")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            expected,
            "{mode} {release} {run:?}"
        );
    }
}

#[test]
fn updates_of_boxed_generic_super_fields_read_the_field_first() {
    let work = tempfile::tempdir().unwrap();
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let files = [
        (
            "p/B.java",
            "package p;\n\
             public class B<T> { protected T t; protected Object o = \"o\"; protected B(T t) { this.t = t; } }\n",
        ),
        (
            "q/M.java",
            "package q;\n\
             public class M {\n\
             \x20 static class I extends p.B<Integer> {\n\
             \x20   I() { super(3); }\n\
             \x20   int w() { t = 900; return 2; }\n\
             \x20   int a() { return I.super.t += w(); }\n\
             \x20   class N {\n\
             \x20     int a() { return I.super.t -= w(); }\n\
             \x20     String b() { I.super.t <<= w(); return \"\" + (I.super.t *= w()); }\n\
             \x20     int c() { Number n = I.super.t += w(); return n.intValue(); }\n\
             \x20     int d() { return (I.super.t += w()).hashCode() + ++I.super.t + I.super.t--; }\n\
             \x20   }\n\
             \x20 }\n\
             \x20 static class L extends p.B<Long> {\n\
             \x20   L() { super(5L); }\n\
             \x20   int w() { t = 900L; return 2; }\n\
             \x20   class N { long a() { Long x = L.super.t %= w(); return x + 1; } }\n\
             \x20 }\n\
             \x20 static class Z extends p.B<Boolean> {\n\
             \x20   Z() { super(true); }\n\
             \x20   boolean w() { t = false; return true; }\n\
             \x20   class N { boolean a() { return Z.super.t &= w(); } }\n\
             \x20 }\n\
             \x20 static class Y extends p.B<Byte> {\n\
             \x20   Y() { super((byte) 127); }\n\
             \x20   class N { String a() { return \"\" + ++Y.super.t + Y.super.t++; } }\n\
             \x20 }\n\
             \x20 static class S extends p.B<String> {\n\
             \x20   S() { super(\"a\"); }\n\
             \x20   class N { String a() { S.super.o += \"p\"; S.super.t += \"b\"; S.super.t += (S.super.t += \"c\"); return t + S.super.o; } }\n\
             \x20 }\n\
             \x20 public static void main(String[] a) {\n\
             \x20   System.out.print(new I().a() + \" \" + new I().new N().a() + \" \" + new I().new N().b() + \" \" + new I().new N().c());\n\
             \x20   System.out.print(\" \" + new I().new N().d() + \" \" + new L().new N().a() + \" \" + new Z().new N().a());\n\
             \x20   System.out.print(\" \" + new Y().new N().a() + \" \" + new S().new N().a());\n\
             \x20 }\n\
             }\n",
        ),
    ];
    for (name, text) in files {
        let path = work.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    for mode in ["--mode=javac", "--mode=ecj"] {
        for release in ["8", "17"] {
            let out = work.path().join(format!("{mode}{release}"));
            std::fs::create_dir(&out).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args([mode, "-nowarn", "--release", release, "-d"])
                .arg(&out)
                .args(files.map(|(name, _)| name))
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            if mode == "--mode=javac" && release == "17" {
                let class = std::fs::read(out.join("q/M$S.class")).unwrap();
                let object = b"(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/Object;";
                assert!(class.windows(object.len()).any(|w| w == object));
            }
            let run = Command::new(jdk.home.join("bin/java"))
                .args(["-Xverify:all", "-cp"])
                .arg(&out)
                .arg("q.M")
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&run.stdout),
                "5 1 24 5 17 2 true -128-128 ababcop",
                "{mode} {release} {run:?}"
            );
        }
    }
}

#[test]
fn inference_variables_are_shown_as_type_variables() {
    let source = "import java.util.*; import java.util.function.*;\nclass T {\n static class Box<T> {}\n static <T> T first(T a, T b) { return a; }\n static <T> void suppliers(String s, Supplier<T>[] a) {}\n static <T> void suppliers(int i, T[] a) {}\n static <T> void array(T[] a) {}\n static <T> void list(List<? extends T> l) {}\n static <T> void box(Box<T> b) {}\n void m() {\n  suppliers(\"\", () -> 1);\n  array(() -> 1);\n  list(() -> 1);\n  box(first(1, \"s\"));\n }\n}\n";
    let mut outputs = Vec::new();
    for jobs in ["--jobs=1", "--jobs=4"] {
        let Some((ok, text)) = compile_javac(source, &[jobs]) else {
            return;
        };
        assert!(!ok);
        assert!(!text.contains("ivar"), "{text}");
        assert!(text.contains("(argument mismatch; Array is not a functional interface)"));
        assert!(text.contains("T.java:12: error: incompatible types: Array is not a functional interface\n  array(() -> 1);\n  ^\n"), "{text}");
        assert!(
            text.contains(
                "T.java:13: error: incompatible types: List is not a functional interface"
            ),
            "{text}"
        );
        assert!(text.contains("upper bound(s): Box<T>,Object"), "{text}");
        outputs.push(text);
    }
    assert_eq!(outputs[0], outputs[1]);
}

#[test]
fn updates_of_generic_fields_through_access_methods_link() {
    let work = tempfile::tempdir().unwrap();
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let files = [
        (
            "p/B.java",
            "package p;\n\
             public class B<T> {\n\
             \x20 protected T t;\n\
             }\n",
        ),
        (
            "q/M.java",
            "package q;\n\
             public class M extends p.B<String> {\n\
             \x20 static boolean ok() { return true; }\n\
             \x20 static <X> X id(X x) { return x; }\n\
             \x20 M me() { return this; }\n\
             \x20 class N {\n\
             \x20   String a() { return me().t += (t += \"a\"); }\n\
             \x20   String b() { return M.super.t += (ok() ? (t += \"b\") : \"x\"); }\n\
             \x20   String c() { return \"<\" + (me().t += ((t += \"c\"))) + \">\"; }\n\
             \x20   int d() { return (t += (t += \"d\")).length(); }\n\
             \x20   String e() { me().t += (t += \"e\"); return M.<String>id(me().t += (t += \"f\")); }\n\
             \x20   String f() { java.util.function.Supplier<String> s = () -> me().t += (t += \"g\"); return s.get(); }\n\
             \x20 }\n\
             \x20 static class I extends p.B<Integer> {\n\
             \x20   { t = 1; }\n\
             \x20   I me() { return this; }\n\
             \x20   class N {\n\
             \x20     int a() { Integer r = t += 3; return r; }\n\
             \x20     int b() { Integer r = me().t += (t += 2); return r; }\n\
             \x20     int c() { Integer r = ++me().t; return r; }\n\
             \x20     int d() { return (I.super.t *= t++).intValue(); }\n\
             \x20     Integer e() { return ok() ? (t -= 4) : null; }\n\
             \x20     Integer f() { java.util.function.Supplier<Integer> s = () -> --t; return s.get(); }\n\
             \x20   }\n\
             \x20 }\n\
             \x20 public static void main(String[] a) {\n\
             \x20   System.out.print(new M().new N().a() + \" \" + new M().new N().b() + \" \" + new M().new N().c());\n\
             \x20   System.out.print(\" \" + new M().new N().d() + \" \" + new M().new N().e() + \" \" + new M().new N().f());\n\
             \x20   I.N n = new I().new N();\n\
             \x20   System.out.print(\" \" + n.a() + \" \" + n.b() + \" \" + n.c() + \" \" + n.d() + \" \" + n.e() + \" \" + n.f());\n\
             \x20 }\n\
             }\n",
        ),
    ];
    for (name, text) in files {
        let path = work.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    for mode in ["--mode=javac", "--mode=ecj"] {
        for release in ["8", "17"] {
            let out = work.path().join(format!("{mode}{release}"));
            std::fs::create_dir(&out).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args([mode, "-nowarn", "--release", release, "-d"])
                .arg(&out)
                .args(files.map(|(name, _)| name))
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            let run = Command::new(jdk.home.join("bin/java"))
                .args(["-Xverify:all", "-cp"])
                .arg(&out)
                .arg("q.M")
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&run.stdout),
                "nullnulla nullnullb <nullnullc> 9 nullnullenullnullef nullnullg 4 10 11 121 117 116",
                "{run:?}"
            );
        }
    }
}

#[test]
fn methods_of_object_called_on_updates_of_generic_fields_link() {
    let work = tempfile::tempdir().unwrap();
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let files = [
        (
            "p/B.java",
            "package p;\n\
             public class B<T> {\n\
             \x20 public T t;\n\
             \x20 protected T u;\n\
             }\n",
        ),
        (
            "q/M.java",
            "package q;\n\
             public class M {\n\
             \x20 static class A extends p.B<CharSequence> {\n\
             \x20   Object[] direct() { return new Object[] { (t += \"a\").hashCode(), (t += \"b\").equals(\"nullab\"), (t += \"c\").toString() }; }\n\
             \x20   class N {\n\
             \x20     Object[] access() { return new Object[] { (u += \"a\").hashCode(), (u += \"b\").equals(\"nullab\"), (u += \"c\").toString() }; }\n\
             \x20   }\n\
             \x20 }\n\
             \x20 static class C extends p.B<Comparable<String>> {\n\
             \x20   Object[] direct() { return new Object[] { (t += \"a\").hashCode(), (t += \"b\").equals(\"nullab\"), (t += \"c\").toString() }; }\n\
             \x20   class N {\n\
             \x20     Object[] access() { return new Object[] { (u += \"a\").hashCode(), (u += \"b\").equals(\"nullab\"), (u += \"c\").toString() }; }\n\
             \x20   }\n\
             \x20 }\n\
             \x20 static class D extends p.B<java.io.Serializable> {\n\
             \x20   Object[] direct() { return new Object[] { (t += \"a\").hashCode(), (t += \"b\").equals(\"nullab\"), (t += \"c\").toString() }; }\n\
             \x20   class N {\n\
             \x20     Object[] access() { return new Object[] { (u += \"a\").hashCode(), (u += \"b\").equals(\"nullab\"), (u += \"c\").toString() }; }\n\
             \x20   }\n\
             \x20 }\n\
             \x20 static class E extends p.B<String> {\n\
             \x20   Object[] direct() { return new Object[] { (t += \"a\").hashCode(), (t += \"b\").equals(\"nullab\"), (t += \"c\").toString() }; }\n\
             \x20   class N {\n\
             \x20     Object[] access() { return new Object[] { (u += \"a\").hashCode(), (u += \"b\").equals(\"nullab\"), (u += \"c\").toString() }; }\n\
             \x20   }\n\
             \x20 }\n\
             \x20 static class I extends p.B<Integer> {\n\
             \x20   { t = u = 1; }\n\
             \x20   Object[] direct() { return new Object[] { (++t).hashCode(), (t += 2).equals(4), (--t).toString() }; }\n\
             \x20   class N {\n\
             \x20     Object[] access() { return new Object[] { (++u).hashCode(), (I.super.u += 2).equals(4), (--u).toString() }; }\n\
             \x20   }\n\
             \x20 }\n\
             \x20 static void print(Object... o) {\n\
             \x20   for (Object x : o) System.out.print(x + \" \");\n\
             \x20 }\n\
             \x20 public static void main(String[] a) {\n\
             \x20   print(new A().direct());\n\
             \x20   print(new A().new N().access());\n\
             \x20   print(new C().direct());\n\
             \x20   print(new C().new N().access());\n\
             \x20   print(new D().direct());\n\
             \x20   print(new D().new N().access());\n\
             \x20   print(new E().direct());\n\
             \x20   print(new E().new N().access());\n\
             \x20   print(new I().direct());\n\
             \x20   print(new I().new N().access());\n\
             \x20 }\n\
             }\n",
        ),
    ];
    for (name, text) in files {
        let path = work.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    for release in ["8", "17"] {
        let out = work.path().join(release);
        std::fs::create_dir(&out).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-nowarn", "--release", release, "-d"])
            .arg(&out)
            .args(files.map(|(name, _)| name))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let run = Command::new(jdk.home.join("bin/java"))
            .args(["-Xverify:all", "-cp"])
            .arg(&out)
            .arg("q.M")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            "105180090 true nullabc 105180090 true nullabc 105180090 true nullabc 105180090 true nullabc 105180090 true nullabc 105180090 true nullabc 105180090 true nullabc 105180090 true nullabc 2 true 3 2 true 3 ",
            "{run:?}"
        );
    }
}

#[test]
fn monitors_in_switch_expressions_keep_the_stack_with_every_jdk() {
    let source = r#"public class S {
    static int f(int x) { return x + switch (x) { case 1: synchronized (S.class) { yield 5; } default: yield 7; }; }
    public static void main(String[] a) { System.out.println(f(1) + " " + f(2)); }
}
"#;
    for jdk in jdk::discover().into_iter().filter(|j| j.feature >= 17) {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("S.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["-d", ".", "S.java"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let run = Command::new(jdk.java())
            .arg("-XX:-UsePerfData")
            .args(["-Xverify:all", "-cp", ".", "S"])
            .current_dir(work.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&run.stdout);
        assert_eq!(stdout.trim(), "6 9", "{run:?}");
    }
}

#[test]
fn decimal_constants_are_printed_like_java() {
    let source = r#"public class S {
    static final float F = 2147483648f;
    static final String A = "" + F + ' ' + 2e23 + ' ' + 1.0E23 + ' ' + 2.0E-3 + ' ' + 1.0 / (1 << 25);
    static String f(int x) { return "a" + F + x + 2e23; }
    public static void main(String[] a) {
        double d = 2e23, e = 1.0E23, m = 2.0E-3, t = 1.0 / Integer.parseInt("33554432");
        float g = Float.parseFloat("2147483648");
        System.out.print(A.equals("" + g + ' ' + Double.valueOf(d) + ' ' + Double.valueOf(e) + ' ' + Double.valueOf(m) + ' ' + t));
        System.out.print(f(1).equals("a" + g + 1 + Double.valueOf(d)));
    }
}
"#;
    for jdk in jdk::discover().into_iter().filter(|j| j.feature >= 21) {
        for mode in ["javac", "ecj"] {
            let work = tempfile::tempdir().unwrap();
            std::fs::write(work.path().join("S.java"), source).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .arg(format!("--mode={mode}"))
                .args(["--release", "17", "-d", ".", "S.java"])
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            let run = Command::new(jdk.java())
                .arg("-XX:-UsePerfData")
                .args(["-cp", ".", "S"])
                .current_dir(work.path())
                .output()
                .unwrap();
            assert_eq!(String::from_utf8_lossy(&run.stdout), "truetrue", "{run:?}");
        }
    }
}

#[test]
fn default_methods_limit_the_exceptions_of_an_abstract_class_like_javac() {
    let accepted = r#"import java.io.*;
import java.util.*;
class C {
  static abstract class I { public abstract void m(String a) throws Exception; }
  interface J { default void m(String a) { System.out.print("J" + a); } }
  static class K extends I implements J { public void m(String a) { System.out.print("K" + a); } }
  static abstract class S extends I implements J { }
  static class V extends S { public void m(String a) { System.out.print("V" + a); } }
  static abstract class E { public abstract void m(String a) throws IOException, InterruptedException; }
  interface F { default void m(String a) throws IOException { } }
  static <T extends I & J> void a(T t) { t.m("a"); }
  static <T extends I & J, U extends T> void b(U t) { Runnable r = () -> t.m("b"); r.run(); }
  static void c(S s) { s.m("c"); }
  static <T extends E & F> void d(T t) { try { t.m("d"); } catch (IOException e) { } }
  public static void main(String[] x) { a(new K()); b(new K()); c(new V()); }
}
"#;
    let refused = r#"import java.io.*;
import java.util.*;
class C {
  static abstract class I { public abstract void m(String a) throws Exception; }
  interface J { default void m(String a) { } }
  interface N { default void m(Object a) { } }
  static abstract class E { public abstract void m(String a) throws IOException, InterruptedException; }
  interface F { default void m(String a) throws IOException { } }
  static abstract class R<X> { public abstract void m(List<String> a) throws IOException; }
  interface Q { default void m(List<String> a) throws InterruptedException { } }
  static abstract class A { public abstract void m(String... a) throws Exception; }
  interface B { default void m(String[] a) { } }
  static <T extends I> void a(T t) { t.m("a"); }
  static <T extends I & N> void b(T t) { t.m("b"); }
  static <T extends E & F> void c(T t) { t.m("c"); }
  static <T extends R & Q> void d(T t) { t.m(null); }
  static <T extends A & B> void e(T t) { t.m("e"); }
  static void f(I t) { t.m("f"); }
  static abstract class O { public abstract void m(List a) throws Exception; }
  interface P { default void m(List a) { } }
  interface Z { void m(List<String> a) throws IOException; }
  static <T extends O & P & Z> void g(T t) { t.m(null); }
}
"#;
    for jdk in jdk::discover().into_iter().filter(|j| j.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let compile = |source: &str| {
            std::fs::write(work.path().join("C.java"), source).unwrap();
            Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args(["--mode=javac", "--release", "21", "-d", ".", "C.java"])
                .output()
                .unwrap()
        };
        let output = compile(accepted);
        assert!(output.status.success(), "{output:?}");
        let run = Command::new(jdk.java())
            .args(["-XX:-UsePerfData", "-cp", ".", "C"])
            .current_dir(work.path())
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&run.stdout), "KaKbVc", "{run:?}");
        let output = compile(refused);
        assert!(!output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        let lines: Vec<&str> = text
            .lines()
            .filter_map(|l| {
                l.strip_prefix("C.java:")?
                    .split_once(": error: ")
                    .map(|(n, _)| n)
            })
            .collect();
        assert_eq!(lines, ["13", "14", "15", "16", "17", "18", "22"], "{text}");
    }
}

#[test]
fn explicit_type_arguments_do_not_decide_the_most_specific_method() {
    let source = r#"import java.util.*;
class C {
  static void r(String s) { System.out.print(s); }
  static void m(String s) { r("a"); }
  static <T> void m(T t) { r("b"); }
  static <T> void n(T t) { r("c"); }
  static <T> void n(String t) { r("d"); }
  static void v(CharSequence... s) { r("e"); }
  static <T> void v(T... t) { r("f"); }
  static void i(int x) { r("g"); }
  static <T> void i(T x) { r("h"); }
  static <T extends Number> void p(T x) { r("i"); }
  static <T, U> void p(Integer x) { r("j"); }
  interface D { default void k(String s) { r("k"); } default <T> void k(T t) { r("l"); } }
  static class A implements D {
    A(String s) { r("m"); }
    <T> A(T t) { r("n"); }
    A() { <String>this("b"); }
    void q() { this.<String>k("b"); }
  }
  static class B extends A {
    B() { <String>super("b"); }
    void q() { super.<String>k("b"); }
  }
  static <V extends A> void w(V v) { v.<String>k("b"); }
  interface I { void y(CharSequence a); }
  interface J { <Q extends CharSequence> void y(Q a); }
  interface K extends I, J { }
  static class L implements K { public void y(CharSequence a) { r("o"); } }
  static <V extends I & J> void s(V v) { v.<String>y("b"); }
  static void z(K k) { k.<String>y("b"); }
  public static void main(String[] x) {
    C.<String>m("b"); C.<Object>m("b"); C.<Integer>m(1); C.<String>n("b"); C.<String>v("b", "c");
    C.<Integer>i(1); C.<Integer>p(1);
    new <String>A("b"); new <String>A("b") { }; new A().q(); new B().q(); w(new B());
    java.util.function.Consumer<String> f = C::<String>m; f.accept("b");
    s(new L()); z(new L());
  }
}
"#;
    let exact = r#"class C {
  static class E {
    <A, B> E(String s) { }
    <A> E(A a) { }
  }
  Object o = new <String>E("b");
}
"#;
    let two = r#"class C {
  static void m(String s) { System.out.print("a"); }
  static <T> void m(T t) { System.out.print("b"); }
  public static void main(String[] x) { C.<String>m("b"); }
}
"#;
    for jdk in jdk::discover().into_iter().filter(|j| j.feature >= 21) {
        for (mode, source, expected) in [("javac", source, "aabdegimmmkmkmkaoo"), ("ecj", two, "a")]
        {
            let work = tempfile::tempdir().unwrap();
            let compile = |source: &str| {
                std::fs::write(work.path().join("C.java"), source).unwrap();
                Command::new(env!("CARGO_BIN_EXE_merapi"))
                    .current_dir(work.path())
                    .env("JAVA_HOME", &jdk.home)
                    .arg(format!("--mode={mode}"))
                    .args(["-nowarn", "--release", "21", "-d", ".", "C.java"])
                    .output()
                    .unwrap()
            };
            let output = compile(source);
            assert!(output.status.success(), "{mode} {output:?}");
            let run = Command::new(jdk.java())
                .args(["-XX:-UsePerfData", "-cp", ".", "C"])
                .current_dir(work.path())
                .output()
                .unwrap();
            let called = String::from_utf8_lossy(&run.stdout);
            assert_eq!(called, expected, "{mode} {run:?}");
            if mode == "javac" {
                assert!(compile(exact).status.success());
            }
        }
    }
}

#[test]
fn annotated_expression_illegal_start_position_matches_javac() {
    let source = "class T { Object x = @Ann m(); }\n";
    let jdks: Vec<jdk::Jdk> = jdk::discover()
        .into_iter()
        .filter(|jdk| jdk.feature >= 21)
        .collect();
    if jdks.is_empty() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    }
    for jdk in jdks {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("T.java"), source).unwrap();
        let run = |program: std::path::PathBuf, own: &[&str]| {
            let output = Command::new(program)
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .env("CLASSPATH", ".")
                .args(own)
                .args([
                    "--release",
                    "21",
                    "-XDrawDiagnostics",
                    "-proc:none",
                    "-d",
                    "none",
                    "T.java",
                ])
                .output()
                .unwrap();
            String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
        };
        let expected = run(jdk.javac(), &[]);
        let actual = run(env!("CARGO_BIN_EXE_merapi").into(), &["--mode=javac"]);
        assert_eq!(
            expected.lines().next(),
            actual.lines().next(),
            "JDK {} {actual}",
            jdk.feature
        );
        assert_eq!(
            actual.lines().next(),
            Some("T.java:1:22: compiler.err.illegal.start.of.expr"),
            "JDK {} {actual}",
            jdk.feature
        );
    }
}

fn compare_raw_across_jdks(source: &str) {
    let jdks: Vec<jdk::Jdk> = jdk::discover()
        .into_iter()
        .filter(|jdk| jdk.feature >= 21)
        .collect();
    if jdks.is_empty() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    }
    for jdk in jdks {
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("T.java"), source).unwrap();
        let run = |program: std::path::PathBuf, own: &[&str]| {
            let output = Command::new(program)
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .env("CLASSPATH", ".")
                .args(own)
                .args([
                    "--release",
                    "21",
                    "-XDrawDiagnostics",
                    "-proc:none",
                    "-d",
                    "none",
                    "T.java",
                ])
                .output()
                .unwrap();
            (
                output.status.success(),
                String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n"),
            )
        };
        let expected = run(jdk.javac(), &[]);
        let actual = run(env!("CARGO_BIN_EXE_merapi").into(), &["--mode=javac"]);
        assert_eq!(expected, actual, "JDK {} {source}", jdk.feature);
    }
}

#[test]
fn parenthesized_qualifier_diagnostics_match_javac() {
    compare_raw_across_jdks(
        "class T<U> { void f() { ((String)).toString(); ((U)).hashCode(); } }\n",
    );
}

#[test]
fn character_literal_recovery_matches_javac_across_versions() {
    compare_raw_across_jdks("class T { int x = #'ab'; }\n");
}

#[test]
fn non_ascii_digit_after_dot_matches_javac() {
    compare_raw_across_jdks("class T { double d = .\u{0661}; }\n");
}

#[test]
fn qualified_implicit_lambda_parameters_match_javac() {
    compare_raw_across_jdks("interface F { int m(); }\nclass T { Object f = (a.b) -> 1; }\n");
}
