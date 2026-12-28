use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

const TYPES: &str = r#"
import java.util.*;
import java.util.function.*;
class B<T> { B(T t) { } B() { } }
class F<T> extends B<T> { F(T t) { super(t); } F() { } }
class M {
    static <E> E id(E e) { return e; }
    static <E> void gen(E e, Object a, Object b) { }
    static void non(Object e, Object a, Object b) { }
    static <E> void lam(E e, Supplier<B<Integer>> a, Supplier<B<Integer>> b) { }
    static void nlam(Object e, Supplier<B<Integer>> a, Supplier<B<Integer>> b) { }
    static <E> void lamf(E e, Function<Integer, B<Integer>> a, Function<Integer, B<Integer>> b) { }
    static <E, R> R map(E e, Function<E, R> f) { return null; }
    static <E> void con(E e, Consumer<E> r, Consumer<E> s) { }
}
"#;

const FORMS: &[&str] = &[
    "void m() { List<Function<Integer, B<Integer>>> l = List.of(x -> new F<>(x) { }, x -> new B<Integer>(x) { }); }",
    "void m() { M.gen(1, new F<>(1) { }, new B<Integer>(1) { }); }",
    "void m() { M.non(1, new F<>(1) { }, new B<Integer>(1) { }); }",
    "void m() { M.lam(1, () -> new F<>(1) { }, () -> new B<Integer>(1) { }); }",
    "void m() { M.nlam(1, () -> new F<>(1) { }, () -> new B<Integer>(1) { }); }",
    "void m() { M.lamf(1, x -> { Object o = new F<>(x) { }; return null; }, x -> new B<Integer>(x) { }); }",
    "void m() { M.lamf(1, x -> { return new F<>(x) { }; }, x -> new B<Integer>(x) { }); }",
    "Object o = M.id(new F<>(1) { }), p = new B<Integer>(1) { };",
    "void m() { M.gen(1, new F<>(new B<Integer>(2) { }) { }, new F<>() { }); }",
    "void m() { List<B<Integer>> l = Arrays.asList(new F<>(1) { }, new B<Integer>(1) { }, new F<>(2) { }); }",
    "void m(int q) { M.lam(1, () -> q > 1 ? new F<>() { } : new F<Integer>(1) { }, () -> null); }",
    "void m(int q) { M.lam(1, () -> { class L { } return new F<>() { }; }, () -> { class L { } return new B<Integer>() { }; }); }",
    "void m() { M.con(M.map(1, v -> new F<>(1) { }), v -> { Object w = new B<Integer>(1) { }; }, v -> { }); }",
    "String s = \"C13$1x\"; Object o = (Supplier<Object> & java.io.Serializable) () -> List.of(new F<>(1) { }, new B<Integer>(1) { });",
];

fn classes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| {
            let name = e.file_name().into_string().unwrap();
            (name, fs::read(e.path()).unwrap())
        })
        .collect()
}

#[test]
fn anonymous_classes_are_numbered_like_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let mut source = TYPES.to_string();
    for (i, form) in FORMS.iter().enumerate() {
        source.push_str(&format!("class C{i} {{\n    {form}\n}}\n"));
    }
    fs::write(work.path().join("C.java"), source).unwrap();
    let run = |mut command: Command, out: &str| {
        let output = command
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["-d", out, "C.java"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{text}");
        classes(&work.path().join(out))
    };
    let expected = run(Command::new(jdk.javac()), "javac");
    for jobs in ["1", "4", "16"] {
        let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
        merapi.args(["--mode=javac", &format!("--jobs={jobs}")]);
        let actual = run(merapi, &format!("merapi{jobs}"));
        assert!(actual.keys().eq(expected.keys()));
        for (name, bytes) in &expected {
            assert!(actual[name] == *bytes, "{name} differs with {jobs} jobs");
        }
    }
}

#[test]
fn strings_keep_their_text_when_the_classes_are_renumbered() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let main = "class Main {\n    static <E> void gen(E e, Supplier<B<Integer>> a, Supplier<B<Integer>> b) { System.out.println(a.get().getClass() + \" \" + a.get().getClass().getSuperclass() + b.get().getClass()); }\n    public static void main(String[] args) {\n        gen(1, () -> new F<>(1) { }, () -> new B<Integer>(1) { });\n        System.out.println(\"Main$1\" + args.length + \"Main$2\".length());\n        String s = \"Main$1\";\n        System.out.println(s);\n    }\n}\n";
    fs::write(work.path().join("C.java"), format!("{TYPES}{main}")).unwrap();
    let run = |mut compiler: Command, out: &str| {
        let compiled = compiler
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["-d", out, "C.java"])
            .output()
            .unwrap();
        assert!(compiled.status.success(), "{compiled:?}");
        let output = Command::new(jdk.home.join("bin").join("java"))
            .args(["-Xverify:all", "-cp"])
            .arg(work.path().join(out))
            .arg("Main")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        output.stdout
    };
    let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
    merapi.arg("--mode=javac");
    assert_eq!(
        run(merapi, "merapi"),
        run(Command::new(jdk.javac()), "javac")
    );
}

fn runs_like_javac(sources: &[(&str, String)]) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    for (name, text) in sources {
        fs::write(work.path().join(name), text).unwrap();
    }
    let run = |mut compiler: Command, out: &str| {
        let compiled = compiler
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["-d", out])
            .args(sources.iter().map(|(name, _)| name))
            .output()
            .unwrap();
        assert!(compiled.status.success(), "{compiled:?}");
        let output = Command::new(jdk.home.join("bin").join("java"))
            .args(["-Xverify:all", "-cp"])
            .arg(work.path().join(out))
            .arg("C")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let names: Vec<String> = classes(&work.path().join(out)).into_keys().collect();
        (names, String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
    merapi.arg("--mode=javac");
    let expected = run(Command::new(jdk.javac()), "javac");
    assert_eq!(run(merapi, "merapi"), expected);
}

const RENUMBERED: &str = r#"
    static <E> void gen(E e, Supplier<B<Integer>> a, Supplier<B<Integer>> b) {
        System.out.println(a.get().getClass() + " " + b.get().getClass());
    }
    static void go() { gen(1, () -> new F<>(1) { }, () -> new B<Integer>(2) { }); }
"#;

#[test]
fn texts_equal_to_the_name_of_a_renumbered_class_do_not_change() {
    let text = r#"
import java.io.*;
import java.lang.annotation.*;
@Retention(RetentionPolicy.RUNTIME) @interface An { String value(); }
@An("C$1") class D {
    static String f = "C$2";
    static void C$1() { System.out.println(D.class.getAnnotation(An.class).value() + f); }
}
@An("LC$2;") class C {
RENUMBERED
    interface S<T> extends Supplier<T>, Serializable { }
    static <E> E first(E a, E b) { return a; }
    int C$1;
    void C$2() { }
    static Object copy(Object o) throws Exception {
        var bytes = new ByteArrayOutputStream();
        new ObjectOutputStream(bytes).writeObject(o);
        return new ObjectInputStream(new ByteArrayInputStream(bytes.toByteArray())).readObject();
    }
    public static void main(String[] args) throws Exception {
        go();
        D.C$1();
        System.out.println("C$1");
        System.out.println(C.class.getAnnotation(An.class).value());
        System.out.println(C.class.getDeclaredField("C$1") + " " + C.class.getDeclaredMethod("C$2"));
        var x = first(new B<Integer>(3) { int j = 4; }, null);
        gen(1, () -> new F<>(1) { }, () -> { var y = new B<Integer>(2) { int k = 5; }; S<Object> s = () -> y == null ? 0 : y.k; return new B<Integer>(s.get().hashCode()) { }; });
        S<Object> s = () -> x == null ? "C$1" : x.j;
        S<Object> t = () -> "C$2";
        try { copy(s); } catch (NotSerializableException e) { System.out.println(e.getMessage()); }
        System.out.println(((S<?>) copy(t)).get());
    }
}
"#;
    let main = TYPES.to_string() + &text.replace("RENUMBERED", RENUMBERED);
    let main = main.replace("import java.io.*;\nimport java.lang.annotation.*;\n", "");
    let imports = "import java.io.*;\nimport java.lang.annotation.*;\n";
    runs_like_javac(&[("C.java", imports.to_string() + &main)]);
}

#[test]
fn serializable_lambdas_find_the_renumbered_class_they_capture() {
    let text = r#"
class V<T> implements java.io.Serializable { V(T t) { } }
class W<T> extends V<T> { W(T t) { super(t); } }
class C {
    interface S<T> extends Supplier<T>, java.io.Serializable { }
    static <E> void gen(E e, Supplier<V<Integer>> a, Supplier<V<Integer>> b) {
        System.out.println(a.get().getClass() + " " + b.get().getClass());
    }
    public static void main(String[] args) {
        gen(1, () -> new W<>(1) { }, () -> { var y = new V<Integer>(2) { int k = 5; }; S<Object> s = () -> y.k; copy(s); return y; });
    }
    static void copy(S<Object> s) {
        try {
            var bytes = new java.io.ByteArrayOutputStream();
            new java.io.ObjectOutputStream(bytes).writeObject(s);
            var in = new java.io.ObjectInputStream(new java.io.ByteArrayInputStream(bytes.toByteArray()));
            System.out.println(((S<?>) in.readObject()).get());
        } catch (Exception e) {
            System.out.println(e);
        }
    }
}
"#;
    runs_like_javac(&[("C.java", TYPES.to_string() + text)]);
}

#[test]
fn a_renumbered_class_avoids_the_names_of_the_other_files() {
    let main = "class C {\nRENUMBERED\n    public static void main(String[] args) { go(); }\n}\n";
    let main = TYPES.to_string() + &main.replace("RENUMBERED", RENUMBERED);
    let other = "class C$1 { }\n".to_string();
    runs_like_javac(&[("C.java", main.clone()), ("Other.java", other.clone())]);
    runs_like_javac(&[("Other.java", other.clone()), ("C.java", main.clone())]);
    runs_like_javac(&[("C.java", main + &other)]);
}
