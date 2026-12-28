use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

const TYPES: &str = r#"
import java.util.*;
import java.util.function.*;
class Base { int bf = 1; static int BS = 2; private int priv; int hid; }
interface I { int IK = 7; Integer IO = Integer.valueOf(8); int AMB = 1; }
interface J { Integer JO = 10; int AMB = 2; }
interface Sup { Integer SO = 6; }
interface A1 extends Sup { }
interface A2 extends Sup { }
interface Hid { int hid = 3; }
interface Im { void im(); }
interface S { Integer d = 1; }
interface X extends S { String d = "x"; }
interface Y extends S, X { }
class P extends Base implements I, J { }
class Q extends Base implements I, J { }
class Box<T extends Base & I> { T g; T h() { return g; } }
"#;

const ACCEPTED: &[&str] = &[
    "<T extends Base & I> Object m(T t) { return t.IK; }",
    "<T extends Base & I> Object m(T t) { return t.IO; }",
    "<T extends Base & I> Object m(T t) { return (t).IO.hashCode() + t.bf + t.BS; }",
    "<T extends Base & I & J> Object m(T t) { return t.JO + t.IO; }",
    "<T extends I & J> Object m(T t) { return t.JO + t.IO; }",
    "<T extends Base & A1 & A2> Object m(T t) { return t.SO; }",
    "<T extends Base & I, U extends T> Object m(U u) { return u.IO; }",
    "<T extends Base & I> Object m(T t) { return (Supplier<Object>) () -> t.IO; }",
    "<T extends Base & I> int m(T t) { switch (t.IK) { case 7: return 1; } return 2; }",
    "Object m(Object o) { return ((Base & I) o).IO; }",
    "Object m(Object o) { return ((((Base & I) (o)))).IO + ((I & J) o).JO; }",
    "void m(Object o) { ((((Base & Im) (o)))).im(); ((Base & Im) o).im(); }",
    "Object m(P p, Q q, boolean b) { var v = b ? p : q; return v.JO + (b ? p : q).IO + v.bf; }",
    "Object m(Box<?> b) { var v = b.g; return v.IO + b.g.IO + b.h().IO; }",
];

const REFUSED: &[&str] = &[
    "<T extends Base & I & J> Object m(T t) { return t.AMB; }",
    "<T extends I & J> Object m(T t) { return t.AMB; }",
    "<T extends Base & Hid> Object m(T t) { return t.hid; }",
    "<T extends Base & I> Object m(T t) { return t.priv; }",
    "<T extends Base & I> Object m(T t) { return t.nope; }",
    "<T extends Base & I> Object m(T t) { return t.IO.nope; }",
    "<T extends Base & I> void m(T t) { t.IK = 4; t.IO++; }",
    "<T extends Base & I> int m(T t, int i) { switch (i) { case 1: return t.IK; } byte b = t.IK; return b; }",
    "Object m(Object o) { return ((I & J) o).nope; }",
    "Object m(Object o) { return ((I & J) o).AMB; }",
    "Object m(Object o) { return ((Base & S & Y) o).d; }",
    "<T extends Base & S & Y> Object m(T t) { return t.d; }",
    "<T extends X & S> Object m(T t) { return t.d; }",
    REDUNDANT_CASTS[0],
    REDUNDANT_CASTS[1],
];

const REDUNDANT_CASTS: &[&str] = &[
    "Object m(Object o) { return ((X & S) o).d; }",
    "Object m(Object o) { var v = (S & X) o; return v.d; }",
];

fn classes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let Ok(entries) = fs::read_dir(dir) else {
        return BTreeMap::new();
    };
    entries
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_file())
        .map(|e| {
            let name = e.file_name().into_string().unwrap();
            (name, fs::read(e.path()).unwrap())
        })
        .collect()
}

#[test]
fn fields_are_found_in_every_bound_like_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let forms = ACCEPTED
        .iter()
        .map(|f| (f, true))
        .chain(REFUSED.iter().map(|f| (f, false)));
    for (form, accepted) in forms {
        fs::write(
            work.path().join("C.java"),
            format!("{TYPES}class C {{\n    {form}\n}}\n"),
        )
        .unwrap();
        let run = |mut command: Command, out: &str| {
            let _ = fs::remove_dir_all(work.path().join(out));
            let output = command
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args(["-Xlint:static", "-d", out, "C.java"])
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
            (
                output.status.success(),
                text,
                classes(&work.path().join(out)),
            )
        };
        let expected = run(Command::new(jdk.javac()), "javac");
        assert_eq!(expected.0, accepted, "{form}: {}", expected.1);
        let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
        merapi.arg("--mode=javac");
        let actual = run(merapi, "merapi");
        assert_eq!(actual.0, expected.0, "{form}: {}", actual.1);
        assert_eq!(actual.1, expected.1, "{form}");
        if accepted {
            assert!(actual.2 == expected.2, "{form}: the classes differ");
        }
    }
}

#[test]
fn fields_are_found_in_every_bound_in_ecj_mode() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    for (form, problem) in [
        (ACCEPTED[1], None),
        (ACCEPTED[3], None),
        (REFUSED[0], Some("The field t.AMB is ambiguous")),
        (REFUSED[1], Some("The field t.AMB is ambiguous")),
        (
            "Object m(Object o) { return ((Base & S & Y) o).d; }",
            Some("The field d is ambiguous"),
        ),
        (
            "<T extends X & S> Object m(T t) { return t.d; }",
            Some("The field t.d is ambiguous"),
        ),
        (REDUNDANT_CASTS[0], None),
        (REDUNDANT_CASTS[1], None),
    ] {
        let source = work.path().join("C.java");
        fs::write(&source, format!("{TYPES}class C {{\n    {form}\n}}\n")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=ecj", "-21", "-d"])
            .arg(work.path().join("ecj"))
            .arg(&source)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.success(), problem.is_none(), "{form}: {text}");
        if let Some(problem) = problem {
            assert!(text.contains(problem), "{form}: {text}");
        }
    }
}

const HIDING: &[&str] = &[
    "private Object b = 1;",
    "private final int b = 1;",
    "private static int b = 1;",
    "Object b = 1;",
    "protected Object b = 1;",
    "protected static int b = 1;",
];

const HIDDEN_WRITES: &[&str] = &[
    "<T extends B & I> void m(T t) { t.b = 4; }",
    "<T extends B & I> void m(T t) { t.b++; }",
    "<T extends B & I> void m(T t) { t.b += 2; }",
    "<T extends B & I> void m(T t) { t.b = t.b; }",
    "<T extends B & I> void m(T t) { Runnable r = () -> { t.b = 3; }; }",
    "<T extends B & I> C(T t) { t.b = 4; }",
    "<T extends B & I, U extends T> void m(U u) { u.b = 4; }",
    "void m(Object o) { ((B & I) o).b = 4; }",
    "void m(Object o) { var v = (B & I) o; v.b = 4; }",
    "void m(Box<?> x) { x.g.b = 4; }",
    "void m(Z z) { z.b = 4; }",
];

const HIDDEN_READS: &[&str] = &[
    "<T extends B & I> static Object m(T t) { return t.b; }",
    "<T extends B & I> static Object m(T t) { switch (9) { case 9: return t.b + t.b; } return 0; }",
    "static Object m(Z t) { try (t.r) { return ((B & I) t).b; } catch (Exception e) { return 0; } }",
    "<T extends B & I> static Object m(T t) { try (t.r) { return t.b; } catch (Exception e) { return 0; } }",
];

fn write_hidden(work: &Path, field: &str, form: &str) {
    let form = match form.strip_prefix("<T extends B & I> static ") {
        Some(rest) => format!("static <T extends B & I> {rest}"),
        None => form.to_string(),
    };
    let main = match form.starts_with("static") {
        true => {
            "public static void main(String[] a) { System.out.println(m(new Z())); }".to_string()
        }
        false => String::new(),
    };
    fs::create_dir_all(work.join("p")).unwrap();
    fs::write(
        work.join("p/I.java"),
        "package p;\npublic interface I { int b = 9; AutoCloseable r = () -> { }; }\n",
    )
    .unwrap();
    fs::write(
        work.join("p/B.java"),
        format!("package p;\npublic class B implements I {{ {field} }}\n"),
    )
    .unwrap();
    fs::write(
        work.join("C.java"),
        format!(
            "import p.*;\nclass Z extends B implements I {{ }}\nclass Box<T extends B & I> {{ T g; }}\nclass C {{\n    {form}\n    {main}\n}}\n"
        ),
    )
    .unwrap();
}

#[test]
fn a_hidden_field_does_not_replace_the_constant_of_a_bound() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let forms = HIDDEN_WRITES
        .iter()
        .map(|f| (f, false))
        .chain(HIDDEN_READS.iter().map(|f| (f, true)));
    for (i, (form, accepted)) in forms.enumerate() {
        let field = HIDING[i % HIDING.len()];
        write_hidden(work.path(), field, form);
        let run = |mut command: Command, out: &str, args: &[&str]| {
            let _ = fs::remove_dir_all(work.path().join(out));
            let output = command
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args(args)
                .args(["-d", out, "C.java", "p/B.java", "p/I.java"])
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
            (output.status.success(), text)
        };
        let expected = run(Command::new(jdk.javac()), "javac", &["-Xlint:static"]);
        assert_eq!(expected.0, accepted, "{field} {form}: {}", expected.1);
        let merapi = || Command::new(env!("CARGO_BIN_EXE_merapi"));
        let actual = run(merapi(), "merapi", &["--mode=javac", "-Xlint:static"]);
        assert_eq!(actual, expected, "{field} {form}");
        let ecj = run(merapi(), "ecj", &["--mode=ecj", "-21"]);
        assert_eq!(ecj.0, accepted, "{field} {form}: {}", ecj.1);
        if !accepted {
            let refused = "The final field I.b cannot be assigned";
            assert!(ecj.1.contains(refused), "{field} {form}: {}", ecj.1);
            continue;
        }
        for out in ["", "p"] {
            let classes = |mode: &str| classes(&work.path().join(mode).join(out));
            assert!(
                classes("merapi") == classes("javac"),
                "{field} {form}: the classes differ"
            );
        }
        for mode in ["merapi", "ecj"] {
            let output = Command::new(jdk.java())
                .arg("-cp")
                .arg(work.path().join(mode))
                .arg("C")
                .output()
                .unwrap();
            let errors = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{mode} {field} {form}: {errors}");
        }
    }
}
