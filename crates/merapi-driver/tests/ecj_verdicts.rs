use std::fs;
use std::process::Command;

use merapi_testkit::jdk;

fn check(source: &str, expected: &[(usize, &str)]) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let path = work.path().join("C.java");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .args(["--mode=ecj", "-21", "-nowarn", "-proc:none", "-d"])
        .arg(work.path())
        .arg(&path)
        .env("JAVA_HOME", &jdk.home)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let found: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let (_, at) = l.split_once(" (at line ")?;
            Some((at.trim_end_matches(')').parse().ok()?, *lines.get(i + 3)?))
        })
        .collect();
    assert_eq!(found.len(), expected.len(), "{text}");
    for ((line, message), (expected_line, expected_message)) in found.iter().zip(expected) {
        assert_eq!(line, expected_line, "{text}");
        assert!(message.contains(expected_message), "{text}");
    }
}

#[test]
fn array_access_in_a_lambda_like_ecj() {
    check(
        r#"import java.util.function.Supplier;
class C<E> { void one(E e) {} static <E> C<E> of(Supplier<E> s) { return null; } static Class<?>[] a;
 static void m() {
 of(() -> a[0]).one(String.class);
 } }
"#,
        &[(
            4,
            r#"The method one(Class<capture#1-of ?>) in the type C<Class<capture#1-of ?>> is not applicable for the arguments (Class<String>)"#,
        )],
    );
}

#[test]
fn captured_parameters_like_ecj() {
    check(
        r#"class C<T> { void m(T t) {} void m(Number n) {}
 static void a(C<? super Integer> c) {
 c.m(1);
 }
 static void b(C<?> c) {
 c.m(null);
 }
 static void c(C<? extends Integer> c, C<Integer> d) { c.m(null); d.m(1); }
}
"#,
        &[
            (3, r#"is ambiguous for the type C<"#),
            (6, r#"is ambiguous for the type C<"#),
        ],
    );
}

#[test]
fn wildcard_type_arguments_like_ecj() {
    check(
        r#"import java.util.List;
class C { interface B<E extends Enum<?>> {}
 static List<Enum<? extends Enum<?>>> a(List<Enum<?>> l) {
 return l;
 }
 static List<B<? extends Enum<?>>> b(List<B<?>> l) { return l; }
 static List<List<?>> c(List<List<? extends Object>> l) { return l; }
 static Enum<? extends Enum<?>> d(Enum<?> e) { return e; }
}
"#,
        &[(
            4,
            r#"Type mismatch: cannot convert from List<Enum<?>> to List<Enum<? extends Enum<?>>>"#,
        )],
    );
}

#[test]
fn static_methods_of_interface_bounds_like_ecj() {
    check(
        r#"interface I { static void m() {} } interface J { void m(); }
class C { static <T extends I & J> void a(T t) { t.m(); Runnable r = t::m; }
 static void b() { var x = (I & J) null; x.m(); }
 static <T extends I> void c(T t) {
 t.m();
 }
}
"#,
        &[(5, r#"The method m() is undefined for the type T"#)],
    );
}

#[test]
fn var_as_a_return_type_like_ecj() {
    check(
        r#"class V { static var os() { return 1; } }
class C { int a =
 V.os();
}
"#,
        &[
            (1, r#"'var' is not allowed here"#),
            (
                3,
                r#"The method os() from the type V refers to the missing type var"#,
            ),
        ],
    );
}
