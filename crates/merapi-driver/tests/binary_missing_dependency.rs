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
fn generic_method_descriptor_enters_missing_binary_name() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "old/p/Outer$Inner.java",
        "package p; public class Outer$Inner {}\n",
    );
    write(root, "old/p/Keep.java", "package p; public class Keep {}\n");
    write(
        root,
        "old/a/Api.java",
        "package a; public class Api { public static <T> Object f(p.Outer$Inner x) { return x; } }\n",
    );
    write(
        root,
        "src/Use.java",
        "package probe;\nimport a.Api;\nclass Use { Object f() { return p.Outer.Inner.m(); } }\n",
    );
    let compiled = run(
        javac(&jdk).args([
            "-d",
            "lib",
            "old/p/Outer$Inner.java",
            "old/p/Keep.java",
            "old/a/Api.java",
        ]),
        root,
    );
    assert!(compiled.status.success(), "{}", stderr(&compiled));
    std::fs::remove_file(root.join("lib/p/Outer$Inner.class")).unwrap();
    let api = root.join("lib/a/Api.class");
    let mut bytes = std::fs::read(&api).unwrap();
    let original = b"<T:Ljava/lang/Object;>(Lp/Outer$Inner;)Ljava/lang/Object;";
    let replacement = b"<T:Ljava/lang/Object;>(Ljava/util/Map;)Ljava/lang/Object;";
    let start = bytes
        .windows(original.len())
        .position(|window| window == original)
        .unwrap();
    bytes[start..start + original.len()].copy_from_slice(replacement);
    std::fs::write(api, bytes).unwrap();

    let args = [
        "-XDrawDiagnostics",
        "-XDexpectKeys=compiler.err.cant.access",
        "-cp",
        "lib",
        "-d",
        "out",
        "src/Use.java",
    ];
    let expected = run(javac(&jdk).args(args), root);
    assert!(expected.status.success(), "{}", stderr(&expected));
    for jobs in ["--jobs=1", "--jobs=8"] {
        let actual = run(merapi(&jdk).arg(jobs).args(args), root);
        assert!(actual.status.success(), "{jobs}: {}", stderr(&actual));
        assert!(
            stderr(&actual).contains("(compiler.misc.class.file.not.found: p.Outer$Inner)"),
            "{jobs}: {}",
            stderr(&actual)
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

const CALLS_WITH_MISSING_CLASSES: &[&str] = &[
    "Buf b = null; b.write((byte[]) null);",
    "Buf b = null; b.write(new byte[0], 1);",
    "Buf b = null; b.fill(new int[0]);",
    "Buf.list().stream().map(d -> d.toString()).toList();",
    "Object o = Buf.list().stream().map(d -> d.toString()).toList();",
    "Buf.call(\"a\", System.out::println);",
    "Buf b = null; b.apply(x -> x.size());",
    "Buf b = null; b.apply(\"a\", (x) -> x.size());",
    "Buf b = null; b.take(\"a\", new Object());",
    "Buf b = null; b.take(\"a\", null);",
    "Buf b = null; if (false) b.take(\"a\", null);",
    "Buf.one().size();",
    "Object o = Buf.one().size();",
    "Buf b = new Buf(); b.field.size();",
    "Buf b = new Buf(); b.self().field.size();",
    "Object o = new Buf().field.other;",
    "Object o = new Buf().inner.other;",
    "new Buf().inner.other();",
];

#[test]
fn concrete_binary_overloads_differing_only_in_return_type_are_ambiguous() {
    let Some(jdk) = jdk::latest() else { return };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "Lib.java",
        "class Lib { void first() {} String other() { return null; } }",
    );
    let built = run(javac(&jdk).args(["-d", "lib", "Lib.java"]), root);
    assert!(built.status.success(), "{}", stderr(&built));
    let path = root.join("lib/Lib.class");
    let mut bytes = std::fs::read(&path).unwrap();
    let offset = bytes.windows(5).position(|s| s == b"other").unwrap();
    bytes[offset..offset + 5].copy_from_slice(b"first");
    std::fs::write(path, bytes).unwrap();
    write(
        root,
        "Use.java",
        "class Use { void f(Lib lib) { lib.first(); } }",
    );
    let args = ["-cp", "lib", "-XDrawDiagnostics", "Use.java"];
    let expected = run(javac(&jdk).args(args), root);
    let actual = run(merapi(&jdk).args(args), root);
    assert!(stderr(&expected).contains("compiler.err.ref.ambiguous"));
    assert!(!actual.status.success());
    assert_eq!(
        stderr(&actual).replace("\r\n", "\n"),
        stderr(&expected).replace("\r\n", "\n")
    );
}

#[test]
fn calls_with_missing_classes_match_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "old/lib/Buf.java",
        r#"package lib; import java.util.*; import java.util.function.*;
public class Buf {
public Gone field; public Gone.In inner; public Buf self() { return this; }
public Buf write(byte[] b) { return this; } public Buf write(Gone... b) { return this; } public Buf write(byte[] b, int i) { return this; }
public void fill(int[] a) {} public void fill(Gone[] a) {}
public static List<Gone> list() { return null; } public static Gone one() { return null; }
public static void call(Consumer<String> r) {} public static void call(String s, Consumer<Gone> c) {}
public interface Callback<M> { M get(Gone value); }
public <M> Optional<M> apply(Callback<M> f) { return null; }
public <M> Optional<M> apply(String s, Callback<M> f) { return null; }
public void take(String s, Gone g) {}
}"#,
    );
    write(
        root,
        "old/lib/Gone.java",
        "package lib; public class Gone { public int size() { return 0; } public static class In { } }",
    );
    let sources = ["old/lib/Buf.java", "old/lib/Gone.java"];
    let library = run(
        javac(&jdk).args(["-nowarn", "-d", "lib"]).args(sources),
        root,
    );
    assert!(library.status.success(), "{}", stderr(&library));
    for missing in ["Gone", "Gone$In"] {
        std::fs::remove_file(root.join(format!("lib/lib/{missing}.class"))).unwrap();
    }
    let options = ["-XDrawDiagnostics", "-proc:none", "-cp", "lib", "-d", "out"];
    let errors = |output: &Output| -> Vec<String> {
        let text = stderr(output);
        let lines = text
            .lines()
            .filter(|l| l.contains("compiler.err") || l.starts_with("error"));
        lines.map(str::to_string).collect()
    };
    for (i, body) in CALLS_WITH_MISSING_CLASSES.iter().enumerate() {
        let name = format!("src/Q{i}.java");
        let text = format!("import lib.*;\nclass Q{i} {{ static void t() {{ {body} }} }}\n");
        write(root, &name, &text);
        let expected = run(javac(&jdk).args(options).arg(&name), root);
        let actual = run(merapi(&jdk).args(options).arg(&name), root);
        assert_eq!(errors(&actual), errors(&expected), "{body}");
        assert_eq!(actual.status.success(), expected.status.success(), "{body}");
    }
}

#[test]
fn arrays_of_missing_classes_are_reported_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "old/lib/W.java",
        "package lib; public class W { public void y(Dep[] a) {} public void y(Object a) {} }",
    );
    write(root, "old/lib/Dep.java", "package lib; public class Dep {}");
    let sources = ["old/lib/W.java", "old/lib/Dep.java"];
    let library = run(javac(&jdk).args(["-d", "lib"]).args(sources), root);
    assert!(library.status.success(), "{}", stderr(&library));
    std::fs::remove_file(root.join("lib/lib/Dep.class")).unwrap();
    write(
        root,
        "T.java",
        "class T { void m(lib.W w, byte[] b) { w.y(b); } }",
    );
    for (mode, accepted) in [("ecj", false), ("javac", true)] {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .arg(format!("--mode={mode}"))
            .args(["-nowarn", "-cp", "lib", "-d", "out", "T.java"])
            .env("JAVA_HOME", &jdk.home)
            .current_dir(root)
            .output()
            .unwrap();
        let text = stderr(&output);
        assert_eq!(output.status.success(), accepted, "{mode}: {text}");
        assert_eq!(text.contains("missing type Dep"), !accepted, "{text}");
    }
}

const VALUES_OF_MISSING_CLASSES: &[&str] = &[
    "b.one();",
    "raw.one();",
    "Object o = b.one();",
    "var v = b.one();",
    "b.all();",
    "Object o = b.all().get(0);",
    "b.all().size();",
    "b.map().get(\"a\");",
    "Object o = b.field;",
    "Object o = raw.field;",
    "Object o = b.list;",
    "Object o = Buf.shared;",
    "b.count = b.count + 1;",
    "Object o = b.field.other;",
    "Object o = b.one().other;",
    "Buf.fail();",
    "try { Buf.fail(); } catch (Exception e) { }",
    "raw.a(rl);",
    "raw.d(\"a\");",
    "raw.o(\"a\");",
    "raw.put(null);",
    "raw.in((Class) null);",
    "for (Object o : raw.all()) { }",
    "Runnable r = () -> b.one();",
    "java.util.function.Supplier<Object> s = () -> b.one();",
    "String.valueOf(b.one());",
];

#[test]
fn values_of_missing_classes_match_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(
        root,
        "old/lib/Buf.java",
        r#"package lib; import java.util.*; import java.util.function.*;
public class Buf<T> {
public Gone field; public Gone[] array; public List<Gone> list; public static Gone shared; public int count;
public Gone one() { return null; } public Gone[] many() { return null; } public List<Gone> all() { return null; } public Map<String, ? extends Gone> map() { return null; }
public static void fail() throws GoneEx {} public void set(Gone g) {} public void put(List<Gone> g) {} public void in(Class<? extends Gone> g) {}
public void a(List<Gone> l) {} public void d(List<Supplier<Gone>> l) {} public void d(String s) {} public void o(Object o) {} public void o(List<Supplier<T>> o) {}
}"#,
    );
    write(
        root,
        "old/lib/Gone.java",
        "package lib; public class Gone { public int size() { return 0; } }",
    );
    write(
        root,
        "old/lib/GoneEx.java",
        "package lib; public class GoneEx extends Exception {}",
    );
    let sources = [
        "old/lib/Buf.java",
        "old/lib/Gone.java",
        "old/lib/GoneEx.java",
    ];
    let library = run(
        javac(&jdk).args(["-nowarn", "-d", "lib"]).args(sources),
        root,
    );
    assert!(library.status.success(), "{}", stderr(&library));
    for missing in ["Gone", "GoneEx"] {
        std::fs::remove_file(root.join(format!("lib/lib/{missing}.class"))).unwrap();
    }
    let options = ["-XDrawDiagnostics", "-proc:none", "-cp", "lib", "-d", "out"];
    let errors = |output: &Output| -> Vec<String> {
        let text = stderr(output);
        let lines = text
            .lines()
            .filter(|l| l.contains("compiler.err") || l.starts_with("error"));
        lines.map(str::to_string).collect()
    };
    for (i, body) in VALUES_OF_MISSING_CLASSES.iter().enumerate() {
        let name = format!("src/Q{i}.java");
        let text = format!(
            "import lib.*;\nclass Q{i} {{ static void t(Buf raw, Buf<String> b, java.util.List rl) throws Exception {{ {body} }} }}\n"
        );
        write(root, &name, &text);
        let expected = run(javac(&jdk).args(options).arg(&name), root);
        let actual = run(merapi(&jdk).args(options).arg(&name), root);
        assert_eq!(errors(&actual), errors(&expected), "{body}");
        assert_eq!(actual.status.success(), expected.status.success(), "{body}");
    }
}

#[test]
fn missing_enums_of_annotations_are_not_required() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let library = [
        ("opt/Mode", "package opt; public enum Mode { X }"),
        ("opt/Used", "package opt; public enum Used { X }"),
        ("opt/Free", "package opt; public enum Free { X }"),
        (
            "opt/Out",
            "package opt; public class Out { public enum In { X } }",
        ),
        (
            "lib/Def",
            "package lib; public @interface Def { opt.Mode mode() default opt.Mode.X; }",
        ),
        (
            "lib/Req",
            "package lib; public @interface Req { opt.Used mode(); opt.Out.In[] in() default {}; }",
        ),
        (
            "lib/On",
            "package lib; public class On { static class N { @Req(mode = opt.Used.X, in = opt.Out.In.X) int i; } public opt.Used used() { return null; } public opt.Out.In in() { return null; } }",
        ),
        (
            "lib/Plain",
            "package lib; public class Plain { public opt.Mode mode() { return null; } public opt.Free free() { return null; } public opt.Free field; }",
        ),
    ];
    let mut sources = Vec::new();
    for (name, text) in library {
        write(root, &format!("old/{name}.java"), text);
        sources.push(format!("old/{name}.java"));
    }
    let compiled = run(javac(&jdk).args(["-d", "lib"]).args(&sources), root);
    assert!(compiled.status.success(), "{}", stderr(&compiled));
    std::fs::remove_dir_all(root.join("lib/opt")).unwrap();
    for (i, (body, accepted)) in [
        ("void m(lib.Def d) { d.mode(); }", true),
        (
            "void m(lib.Def d, lib.Plain p) { Object o = p.mode(); }",
            true,
        ),
        ("void m(lib.On o) { o.used(); }", true),
        ("void m(lib.On o) { o.in(); }", true),
        ("void m(lib.Plain p) { p.free(); }", false),
        ("void m(lib.Plain p) { Object o = p.field; }", false),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("src/Q{i}.java");
        write(root, &name, &format!("class Q{i} {{ {body} }}"));
        let options = ["-proc:none", "-cp", "lib", "-d", "out"];
        let actual = run(merapi(&jdk).args(options).arg(&name), root);
        let text = stderr(&actual);
        assert_eq!(actual.status.success(), accepted, "{body}: {text}");
        if !accepted {
            let expected = run(javac(&jdk).args(options).arg(&name), root);
            assert_eq!(text, stderr(&expected), "{body}");
        }
    }
}

#[test]
fn lambda_bodies_complete_missing_classes() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(root, "old/lib/Dep.java", "package lib; public class Dep {}");
    write(
        root,
        "old/lib/W.java",
        "package lib; public class W { public Dep d; public void w(Dep[] a) {} public void w(Dep a) {} public void x(Dep[] a) {} public void x(Object a) {} }",
    );
    let sources = ["old/lib/W.java", "old/lib/Dep.java"];
    let library = run(javac(&jdk).args(["-d", "lib"]).args(sources), root);
    assert!(library.status.success(), "{}", stderr(&library));
    std::fs::remove_file(root.join("lib/lib/Dep.class")).unwrap();
    for (i, body) in ["Runnable r = () -> (w.d);", "Runnable r = () -> w.d;"]
        .into_iter()
        .enumerate()
    {
        let name = format!("Q{i}.java");
        let text = format!("class Q{i} {{ void m(lib.W w, byte[] b, String[] s) {{ {body} }} }}");
        write(root, &name, &text);
        let options = ["-cp", "lib", "-d", "out", &name];
        let expected = run(javac(&jdk).args(options), root);
        let actual = run(merapi(&jdk).args(options), root);
        assert_eq!(stderr(&actual), stderr(&expected), "{body}");
        assert_eq!(actual.status.success(), expected.status.success(), "{body}");
    }
}

#[test]
fn uses_of_a_class_without_its_supertype_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    for (name, text) in [
        ("Z", "public class Z { }"),
        ("IZ", "public interface IZ { }"),
        (
            "Y",
            "public class Y extends Z {\n    public Z f;\n    public static void s() { }\n    public void y() { }\n    public void p(Z z) { }\n    public void p(String s) { }\n    public Z r() { return null; }\n}",
        ),
        ("IY", "public interface IY extends IZ { void y(); }"),
        ("W", "public class W implements IZ { }"),
    ] {
        write(
            root,
            &format!("l/{name}.java"),
            &format!("package l;\n{text}\n"),
        );
    }
    let sources = ["l/Z.java", "l/IZ.java", "l/Y.java", "l/IY.java", "l/W.java"];
    let output = run(javac(&jdk).args(["-d", "lib"]).args(sources), root);
    assert!(output.status.success(), "{}", stderr(&output));
    for missing in ["lib/l/Z.class", "lib/l/IZ.class"] {
        std::fs::remove_file(root.join(missing)).unwrap();
    }
    const Z: &str =
        "The type l.Z cannot be resolved. It is indirectly referenced from required type l.Y";
    const IZ: &str =
        "The type l.IZ cannot be resolved. It is indirectly referenced from required type l.IY";
    let cases: &[(&str, &[&str])] = &[
        ("import l.*;\nclass A { void m(Y y) { y.p(\"a\"); } }", &[]),
        (
            "import l.*;\nclass A { void m(Y y) { y.p(\"a\" + 1); java.util.function.Consumer<String> c = y::p; } }",
            &[],
        ),
        (
            "import l.*;\nclass A { void m(Y y) { y.p(null); } }",
            &["The method p(Z) from the type Y refers to the missing type Z"],
        ),
        (
            "import l.*;\nclass A { void m(Y y) { y.p(1); } }",
            &["The method p(Z) from the type Y refers to the missing type Z"],
        ),
        ("import l.*;\nclass A { void m(Y y) { y.r(); } }", &[]),
        (
            "import l.*;\nclass A { void m(Y y) { Object o = y.f; } }",
            &[Z, "Z cannot be resolved to a type"],
        ),
        (
            "import l.*;\nclass A { IY m() { return () -> { }; } }",
            &[
                IZ,
                "The target type of this expression must be a functional interface",
            ],
        ),
        (
            "import l.*;\nclass A { IY m() { return A::new; } }",
            &[
                IZ,
                "The target type of this expression must be a functional interface",
            ],
        ),
        (
            "import l.*;\nclass A { Object m(Object o) { return (Y) o; } }",
            &[Z],
        ),
        (
            "import l.*;\nclass A { boolean m(Object o) { return o instanceof W; } }",
            &[],
        ),
        (
            "import l.*;\nclass A { boolean m(Object o) { return o instanceof Y; } }",
            &[Z],
        ),
        (
            "import l.*;\nclass A { int m(Object o) { return switch (o) { case Y y -> 1; default -> 2; }; } }",
            &[Z],
        ),
        (
            "import l.*;\nclass A { void m(boolean b, Y y, W w) { var v = b ? y : w; } }",
            &[Z],
        ),
        ("import l.*;\nclass A { Object m(Y y) { return y; } }", &[]),
        (
            "import l.*;\nclass A { Runnable m(Y y) { return y; } }",
            &[Z, "Type mismatch: cannot convert from Y to Runnable"],
        ),
        (
            "import l.*;\nclass A { Runnable m(Y y) { return (Runnable) y; } }",
            &[Z],
        ),
        (
            "import l.*;\nclass A { boolean m(Y y, W w) { return y == w; } }",
            &[Z, "Incompatible operand types Y and W"],
        ),
        (
            "import l.*;\nclass A { boolean m(Y y) { return y == null; } }",
            &[],
        ),
        (
            "import l.*;\nclass A { void m(Y y) { System.out.println(y); } }",
            &[Z],
        ),
        (
            "import l.*;\nclass A { <T extends Y> void m(T t) { t.y(); } }",
            &[Z],
        ),
        (
            "import l.*;\nclass A { static void f(IY y) { } static void f(Object o) { } void m(Y y) { f(y); } }",
            &[Z],
        ),
        ("import l.*;\nclass A { Y m() { return new Y(); } }", &[]),
        ("import static l.Y.s;\nclass A { void m() { s(); } }", &[Z]),
    ];
    for (source, expected) in cases {
        write(root, "A.java", source);
        let output = run(
            Command::new(env!("CARGO_BIN_EXE_merapi"))
                .args(["--mode=ecj", "--release", "21", "-nowarn", "-proc:none"])
                .args(["-cp", "lib", "-d", "out", "A.java"])
                .env("JAVA_HOME", &jdk.home),
            root,
        );
        let text = stderr(&output);
        let found: Vec<&str> = text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with(['\t', '-']))
            .filter(|l| !l.starts_with(|c: char| c.is_ascii_digit()))
            .collect();
        assert_eq!(found, *expected, "{source}\n{text}");
        assert_eq!(output.status.success(), expected.is_empty(), "{source}");
    }
}

#[test]
fn casts_of_a_sealed_binary_class_read_its_permitted_classes() {
    let uses = [
        "Object m(En v) { return (K) v; }",
        "Object m(K v) { return (En) v; }",
        "boolean m(En v, K w) { return v == w; }",
        "boolean m(En v) { return v instanceof K; }",
        "boolean m(En v) { return v instanceof K k; }",
        "Object m(S v) { return (K) v; }",
        "<T extends En> Object m(T v) { return (K) v; }",
        "Object m(En v) { return (Runnable) v; }",
        "Object m(En v) { return (S) v; }",
        "void m(En v) { switch (v) { case K k: break; case Runnable r: break; default: } }",
    ];
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write(root, "old/K.java", "public interface K { }\n");
        write(
            root,
            "old/S.java",
            "public sealed interface S permits En, P { }\n",
        );
        write(
            root,
            "old/P.java",
            "public final class P implements S { }\n",
        );
        write(
            root,
            "old/En.java",
            "public enum En implements S { A { }, B }\n",
        );
        let sources = ["old/K.java", "old/S.java", "old/P.java", "old/En.java"];
        let output = run(javac(jdk).args(["-d", "lib"]).args(sources), root);
        assert!(output.status.success(), "{}", stderr(&output));
        std::fs::remove_file(root.join("lib/En$1.class")).unwrap();
        let count = uses.len() - usize::from(jdk.feature < 21);
        for (index, text) in uses[..count].iter().enumerate() {
            let file = format!("Use{index}.java");
            write(root, &file, &format!("class Use{index} {{ {text} }}\n"));
            let args = ["-XDrawDiagnostics", "-cp", "lib", "-d", "out", &file];
            let expected = run(javac(jdk).args(args), root);
            let actual = run(merapi(jdk).args(args), root);
            assert_eq!(
                (actual.status.code(), stderr(&actual)),
                (expected.status.code(), stderr(&expected)),
                "{text} {}",
                jdk.feature
            );
        }
    }
}
