use std::fs;
use std::process::Command;

use merapi_testkit::jdk;

const SOURCE: &str = r#"
import java.util.function.Supplier;

public class Main {
    record Box(Object value) { }

    static int one(long value) { return 11; }
    static Long same(Long value) { return value; }
    static int many(Long... values) { return values.length; }
    static <T> T generic(T value) { return value; }
    static String over(Object value) { return "object"; }
    static String over(long value) { return "long"; }
    static String over(double value) { return "double"; }

    static void show(String name, Object value) {
        System.out.println(name + " " + value.getClass().getSimpleName() + " " + value);
    }

    static Object returned(Object v) { return v instanceof Long l ? Math.abs(l) : 2.0; }

    static void all(Object v, Object box) {
        show("return", returned(v));
        Object assigned = v instanceof Long l ? one(l) : 2.0;
        show("assigned", assigned);
        show("argument", v instanceof Long l ? same(l) : 2.0);
        show("negated", !(v instanceof Long l) ? 2.0 : Math.max(l, 3));
        show("or", v == null || !(v instanceof Long l) ? 2.0 : one(l));
        show("and", v instanceof Long l && l != 0 ? (many(l, l)) : 2.0);
        show("record", box instanceof Box(Long l) ? one(l) : 2.0);
        show("valueOf", v instanceof Long l ? Long.valueOf(l) : 2.0);
        show("receiver", v instanceof Long l ? l.intValue() : 2.0);
        show("variable", v instanceof Long l ? l : 2.0);
        show("sum", v instanceof Long l ? l + 1 : 2.0);
        show("inner", v instanceof Long l ? l > 100 ? l : 7 : 2.0);
        show("nested", v instanceof Long l ? (l instanceof Long k ? one(k) : 3) : 2.0);
        var inferred = v instanceof Long l ? one(l) : 2.0;
        show("var", inferred);
        Supplier<Object> lambda = () -> v instanceof Long l ? one(l) : 2.0;
        show("lambda", lambda.get());
        show("generic", v instanceof Long l ? generic(l) : 2.0);
        show("switch", v instanceof Long l ? switch (one(l)) { case 11 -> 4; default -> l; } : 2.0);
        System.out.println(over(v instanceof Long l ? same(l) : 2.0));
        System.out.println("text " + (v instanceof Long l ? one(l) : 2.0));
    }

    public static void main(String[] args) {
        all(-5L, new Box(-6L));
        all("other", new Box("other"));
    }
}
"#;

#[test]
fn conditionals_with_bindings_have_the_type_of_the_reference_compiler() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("Main.java");
    fs::write(&source, SOURCE).unwrap();
    let run = |mut command: Command, name: &str| {
        let classes = work.path().join(name);
        let output = command
            .env("JAVA_HOME", &jdk.home)
            .arg("-d")
            .arg(&classes)
            .arg(&source)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{name}: {errors}");
        let output = Command::new(jdk.java())
            .arg("-cp")
            .arg(&classes)
            .arg("Main")
            .output()
            .unwrap();
        assert!(output.status.success(), "{name}");
        let text = String::from_utf8(output.stdout).unwrap();
        let class = fs::read(classes.join("Main.class")).unwrap();
        (text.replace("\r\n", "\n"), class)
    };
    let merapi = |options: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command.args(options);
        command
    };
    let expected = run(Command::new(jdk.javac()), "javac");
    assert!(expected.0.starts_with("return Double 5.0\n"));
    assert!(expected.0.contains("variable Long -5\n"));
    let actual = run(merapi(&["--mode=javac"]), "merapi");
    assert_eq!(actual.0, expected.0);
    assert!(actual.1 == expected.1, "Main.class differs from javac's");
    let (ecj, _) = run(merapi(&["--mode=ecj", "-21", "-nowarn"]), "ecj");
    let numeric = ecj
        .lines()
        .take(15)
        .filter(|line| line.contains(" Double "));
    assert_eq!(numeric.count(), 15, "{ecj}");
}

const FAMILY: &str = r#"
import java.util.function.*;

class Main {
    static class Plain { int field = 4; Plain(Object value) { } int number() { return 9; } Plain self() { return this; } }
    static class Generic<T> { Generic(T value) { } int number() { return 7; } }
    static int run(IntSupplier supplier) { return supplier.getAsInt(); }
    static int one(Object value) { return 11; }
    static Long boxed(Object value) { return 12L; }
    static <T> T same(T value) { return value; }

    static void show(Object value) { System.out.println(value.getClass().getSimpleName() + " " + value); }

    static Object reference(Object v) { return v instanceof Long l ? run(l::intValue) : 2.0; }
    static Object qualified(Object v) { return (v instanceof Long l ? run(same(l)::intValue) : 2.0); }
    static Object branches(Object v, boolean b) { return v instanceof Long l ? run(b ? l::intValue : null) : 2.0; }
    static Object diamond(Object v) { return v instanceof Long l ? new Generic<>(l).number() : 2.0; }
    static Object plain(Object v) { return v instanceof Long l ? run(new Plain(l)::number) : 2.0; }

    static class Inexact { int two() { return 3; } int two(int value) { return 4; } int many(Object... values) { return 8; } <T> int typed() { return 9; } int exact() { return 5; } }
    static class Holder { Object held; Holder(Object value) { held = value; } }
    static Object object(Object value) { return value; }
    static Object applied(Function<Object, Object> function) { return function.apply(1); }

    static void inexact(Object v, Object w, boolean b) {
        show(same(v instanceof Long l ? run(l::hashCode) : 2.0));
        show(object(v instanceof Long l ? run((l::hashCode)) : 2.0));
        show(java.util.List.of(v instanceof Long l ? run(l::hashCode) : 2.0).get(0));
        show(java.util.Optional.of(v instanceof Long l ? run(l::hashCode) : 2.0).get());
        show(new Holder(v instanceof Long l ? run(l::hashCode) : 2.0).held);
        show(supplied(() -> v instanceof Long l ? run(l::hashCode) : 2.0));
        show(supplied(() -> { return v instanceof Long l ? run(l::hashCode) : 2.0; }));
        show(same(same(v instanceof Long l ? run(l::hashCode) : 2.0)));
        show(same(switch (1) { case 1 -> v instanceof Long l ? run(l::hashCode) : 2.0; default -> 'a'; }));
        show(same(v instanceof Long l ? run(b ? l::hashCode : null) : 2.0));
        show(same(v instanceof Long l ? run(switch (1) { case 1 -> l::hashCode; default -> null; }) : 2.0));
        show(same(w instanceof Inexact i ? run(i::two) : 2.0));
        show(same(w instanceof Inexact i ? run(i::many) : 2.0));
        show(same(w instanceof Inexact i ? run(i::typed) : 2.0));
        show(new Holder(w instanceof Inexact i ? run(i::many) : 2.0).held);
        show(supplied(() -> w instanceof Inexact i ? run(i::typed) : 2.0));
        show(same(w instanceof Inexact i ? run(i::exact) : 2.0));
        show(new Holder(w instanceof Inexact i ? run(i::exact) : 2.0).held);
        Function<Object, Object> stored = y -> v instanceof Long l ? run(l::intValue) : 2.0;
        show(stored.apply(1));
        show(applied(y -> v instanceof Long l ? run(l::intValue) : 2.0));
        show(applied(y -> v instanceof Long l ? run(l::hashCode) : 2.0));
        show(applied(y -> { return v instanceof Long l ? run(l::intValue) : 2.0; }));
        show(applied(y -> same(v instanceof Long l ? run(l::intValue) : 2.0)));
    }

    static void passes(Object v, Object w, boolean b, int x) {
        show(applied(y -> switch (x) { case 1 -> v instanceof Long l ? run(l::intValue) : 2.0; default -> 1L; }));
        show(applied(y -> switch (x) { case 1: yield (v instanceof Long l ? run(l::intValue) : 2.0); default: yield 1L; }));
        show(applied(y -> { return switch (x) { case 1 -> v instanceof Long l ? run(l::intValue) : 2.0; default -> 1L; }; }));
        show(applied((Object y) -> switch (x) { case 1 -> v instanceof Long l ? run(l::intValue) : 2.0; default -> 1L; }));
        show(applied(y -> v instanceof Long l ? run(b ? l::intValue : null) : 2.0));
        show(object(object(applied(y -> v instanceof Long l ? run(l::intValue) : 2.0))));
        show(same((Object) applied(y -> v instanceof Long l ? run(l::intValue) : 2.0)));
        show(((Supplier<Object>) () -> v instanceof Long l ? run(l::intValue) : 2.0).get());
        Object classified = b ? object(applied(y -> v instanceof Long l ? run(l::intValue) : 2.0)) : null;
        show(classified);
        show(same(w instanceof Integer i ? switch (x) { case 1 -> run(b ? i::hashCode : null); default -> run(same(i)::intValue); } : (short) 3));
        show(same(v instanceof String s ? (w instanceof Integer i ? run(same(s)::length) : 2.0) : run(w::hashCode)));
        Object inner = v instanceof Long l ? switch (x) { case 1 -> run(b ? l::intValue : null); default -> same(b ? run(l::intValue) : 'a'); } : 2.0;
        show(inner);
        double target = same(v instanceof Long l ? run(b ? l::intValue : null) : 1f);
        show(target);
        double returned = mapped(1, (Object y) -> v instanceof Long l ? run(l::intValue) : 1f);
        show(returned);
    }

    static <T, R> R mapped(T value, Function<T, R> function) { return function.apply(value); }
    static <T> java.util.List<T> listed(T value) { return java.util.List.of(value); }
    static <T> T supplied(Supplier<T> supplier) { return supplier.get(); }
    static Object inferred(Object v, Boolean b) { return supplied(() -> v instanceof Long l ? listed(l.intValue()).get(0) : b); }

    static void all(Object v, boolean b) {
        show(reference(v));
        show(inferred(v, b));
        show(qualified(v));
        show(branches(v, b));
        show(diamond(v));
        show(plain(v));
        Object assigned = v instanceof Long l ? run(l::intValue) : 2.0;
        show(assigned);
        Supplier<Object> lambda = () -> v instanceof Long l ? run(l::intValue) : 2.0;
        show(lambda.get());
        show(same(v instanceof Long l ? run(l::intValue) : 2.0));
        show(v instanceof Long l ? run(l::intValue) : 2.0);
        show(v instanceof Long l ? run((l::intValue)) : 2.0);
        show(v instanceof Long l ? run(same(l)::intValue) : 2.0);
        show(v instanceof Long l ? run(b ? l::intValue : null) : 2.0);
        show(v instanceof Long l ? run(switch (l.intValue()) { case 1 -> null; default -> l::intValue; }) : 2.0);
        show(v instanceof Long l ? run(() -> l.intValue()) : 2.0);
        show(v instanceof Long l ? run(new Plain(l)::number) : 2.0);
        show(v instanceof Long l ? new Generic<>(l).number() : 2.0);
        show(v instanceof Long l ? (new Generic<>(l)).number() : 2.0);
        show(v instanceof Long l ? new Generic<Long>(l).number() : 2.0);
        show(v instanceof Long l ? one(new Generic<>(l)) : 2.0);
        show(v instanceof Long l ? new Plain(l).number() : 2.0);
        show(v instanceof Long l ? new Plain(l) { }.number() : 2.0);
        show(v instanceof Long l ? new Plain(l).field : 2.0);
        show(v instanceof Long l ? new Plain(one(l)).self().number() : 2.0);
        show(v instanceof Long l ? same(new Plain(l)).number() : 2.0);
        show(v instanceof Long l ? boxed(l).intValue() : 2.0);
        show(v instanceof Long l ? boxed(one(l)).intValue() : 2.0);
        show(v instanceof Long l ? one(boxed(l)) : 2.0);
        show(v instanceof Long l ? one(b ? l : 1) : 2.0);
        show(v instanceof Long l ? one(new Object[] { l }) : 2.0);
        show(v instanceof Long l ? (int) one(l) : 2.0);
        show(v instanceof Long l ? one(v instanceof Long k ? one(k) : 3) : 2.0);
    }

    public static void main(String[] args) {
        all(5L, true);
        inexact(5L, new Inexact(), true);
        passes(5L, 6, true, 1);
    }
}
"#;

const REFUSED: &str = r#"
import java.util.function.IntSupplier;

class Main {
    static class Generic<T> { Generic(T value) { } int number() { return 7; } }
    static int run(IntSupplier supplier) { return supplier.getAsInt(); }
    static int one(Object value) { return 11; }
    Integer reference(Object v) { Integer q = v instanceof Integer i ? run(i::intValue) : 'a'; return q; }
    Integer branches(Object v, boolean b) { Integer q = v instanceof Integer i ? run(b ? i::intValue : null) : 'a'; return q; }
    Long diamond(Object v) { Long q = v instanceof Integer i ? new Generic<>(i).number() : 1; return q; }
    byte narrow(Object v) { byte q = v instanceof Integer i ? run(i::intValue) : 1; return q; }
    float missing(Object v) { float q = v instanceof Long l ? run(l::intValue) : null; return q; }
    static String over(float value) { return "float"; }
    static String over(Object value) { return "object"; }
    String chosen(Object v, Character c, boolean b) { return over(b ? 'a' : v instanceof Number n ? run(n::intValue) : c); }
    String selected(Object v, Character c) { return over(v instanceof Number n ? run(n::intValue) : c); }
    static String wide(float value) { return "float"; }
    static String wide(int value) { return "int"; }
    static String wide(Object value) { return "object"; }
    String ambiguous(Object v, int x) { return wide(v instanceof Long l ? switch (x) { case 1 -> run(switch (x) { case 0 -> l::hashCode; default -> l::hashCode; }); default -> run(l::hashCode); } : 70000); }
    Long numeric(Object v) { Long q = v instanceof Integer i ? one(i) : 1; return q; }
}
"#;

#[test]
fn calls_with_unknown_variables_are_classified_like_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let run = |mut command: Command, out: &str| {
        let output = command
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["-nowarn", "-d", out, "Main.java"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
        (output.status.success(), text)
    };
    let merapi = |mode: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command.arg(mode);
        command
    };
    fs::write(work.path().join("Main.java"), FAMILY).unwrap();
    let programs = [
        ("javac", Command::new(jdk.javac())),
        ("merapi", merapi("--mode=javac")),
        ("ecj", merapi("--mode=ecj")),
    ];
    let mut shown = Vec::new();
    for (out, mut command) in programs {
        if out == "ecj" {
            command.arg("-21");
        }
        let (success, errors) = run(command, out);
        assert!(success, "{out}: {errors}");
        let output = Command::new(jdk.java())
            .arg("-cp")
            .arg(work.path().join(out))
            .arg("Main")
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        shown.push(text.replace("\r\n", "\n"));
    }
    assert!(shown[0].starts_with("Integer 5\n"), "{}", shown[0]);
    assert_eq!(shown[1], shown[0]);
    let class = |out: &str| fs::read(work.path().join(out).join("Main.class")).unwrap();
    assert!(class("merapi") == class("javac"), "Main.class differs");
    let numeric = shown[2].lines().filter(|line| line.starts_with("Double "));
    assert_eq!(numeric.count(), 66, "{}", shown[2]);

    fs::write(work.path().join("Main.java"), REFUSED).unwrap();
    let expected = run(Command::new(jdk.javac()), "javac");
    assert!(!expected.0);
    assert_eq!(run(merapi("--mode=javac"), "merapi"), expected);
}

const AMBIGUOUS: &str = r#"
class Main {
    static class Plain { }
    static long length(Object value) { return 12L; }
    static String two(Object first, Object second) { return "objects"; }
    static String two(double first, Object second) { return "double"; }
    static String two(Object first, double second) { return "second"; }
    static Integer empty;
    String nested(Object v, Object w, boolean b) { return two(w instanceof Plain p && b ? (v instanceof Integer i ? length(i) : true) : true, empty); }
}
"#;

#[test]
fn nested_conditionals_of_boolean_and_number_stay_poly_expressions_in_ecj_mode() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("Main.java");
    fs::write(&source, AMBIGUOUS).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .env("JAVA_HOME", &jdk.home)
        .args(["--mode=ecj", "-21", "-nowarn", "-d"])
        .arg(work.path())
        .arg(&source)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        errors.contains("The method two(Object, Object) is ambiguous for the type Main"),
        "{errors}"
    );
}

const RECEIVERS: &str = r#"
import java.util.*;
import java.util.function.*;
class Faux {
 static int nv(IntSupplier s) { return s.getAsInt(); }
 static <T> T id(T t) { return t; }
 static String w(Object x) { return x.getClass().getSimpleName() + " " + x; }
 static String t1(Object v, boolean b) { return w(v instanceof Long u ? Optional.of(id(id(v instanceof Long l ? nv(b ? l::intValue : null) : 2.0))).get() : 1L); }
 static String t2(Object v, boolean b) { return w(v instanceof Long u ? Optional.of(id(id(v instanceof Long l ? nv(l::intValue) : 2.0))).get() : 1L); }
 static Object t3(Object v, boolean b) { return v instanceof Long u ? Optional.of(id(id(v instanceof Long l ? nv(b ? l::intValue : null) : 2.0))).get() : 1L; }
 static String t4(Object v, boolean b) { return w(b ? Optional.of(id(id(v instanceof Long l ? nv(b ? l::intValue : null) : 2.0))).get() : 1L); }
 static String t5(Object v, boolean b) { return w(v instanceof Long u ? Optional.of(id(v instanceof Long l ? nv(b ? l::intValue : null) : 2.0)).get() : 1L); }
 static String t6(Object v, boolean b) { return w(v instanceof Long u ? id(id(v instanceof Long l ? nv(b ? l::intValue : null) : 2.0)) : 1L); }
 static String t7(Object v, boolean b) { return w(v instanceof Long u ? Optional.of(id(id(v instanceof Long l ? Math.abs(l) : 2.0))).get() : 1L); }
 public static void main(String[] a) { Object v = "s"; System.out.println(String.join(" | ", t1(v, false), t2(v, false), w(t3(v, false)), t4(v, false), t5(v, false), t6(v, false), t7(v, false))); }
}
"#;

#[test]
fn nested_generic_receivers_are_inferred_with_the_final_type_of_the_conditional() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("Faux.java");
    fs::write(&source, RECEIVERS).unwrap();
    let run = |mut command: Command, name: &str| {
        let classes = work.path().join(name);
        let output = command
            .env("JAVA_HOME", &jdk.home)
            .args(["-nowarn", "-d"])
            .arg(&classes)
            .arg(&source)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{name}: {errors}");
        let output = Command::new(jdk.java())
            .arg("-cp")
            .arg(&classes)
            .arg("Faux")
            .output()
            .unwrap();
        let class = fs::read(classes.join("Faux.class")).unwrap();
        (String::from_utf8(output.stdout).unwrap(), class)
    };
    let expected = run(Command::new(jdk.javac()), "javac");
    assert!(expected.0.starts_with("Double 1.0 | "), "{}", expected.0);
    let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
    merapi.arg("--mode=javac");
    let actual = run(merapi, "merapi");
    assert_eq!(actual.0, expected.0);
    assert!(actual.1 == expected.1, "Faux.class differs from javac's");
}
