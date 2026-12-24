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
        assert_eq!(
            message.contains("resolved to a type"),
            expected_message.contains("resolved to a type"),
            "{text}"
        );
    }
}

fn exact(release: &str, source: &str, expected: &[(usize, usize, &str, &str)]) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let path = work.path().join("C.java");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .arg("--mode=ecj")
        .arg(format!("-{release}"))
        .args(["-nowarn", "-proc:none", "-d"])
        .arg(work.path())
        .arg(&path)
        .env("JAVA_HOME", &jdk.home)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let Some((_, at)) = l.split_once(" (at line ") else {
            continue;
        };
        let caret = lines[i + 2];
        let start = caret.find('^').unwrap();
        let problem = (
            at.trim_end_matches(')').parse::<usize>().unwrap(),
            start,
            &lines[i + 1][start..caret.len()],
            lines[i + 3],
        );
        if !found.contains(&problem) {
            found.push(problem);
        }
    }
    assert_eq!(found, expected, "{source}{text}");
    assert_eq!(
        output.status.success(),
        expected.is_empty(),
        "{source}{text}"
    );
}

#[test]
fn static_member_of_a_parameterized_type_like_ecj() {
    check(
        r#"import java.lang.annotation.*; import java.util.Map;
class C { @Target(ElementType.TYPE_USE) @interface B {}
 String m(Map<String, String>.@B Entry<String, String> e) { return e.getKey(); }
}
"#,
        &[(
            3,
            r#"cannot be qualified with a parameterized type, since it is static. Remove arguments from qualifying type Map<String,String>"#,
        )],
    );
}

#[test]
fn break_out_of_a_switch_expression_like_ecj() {
    check(
        r#"class C { static int m(int i, int j) { switch (i) { case 0:
 int k = switch (j) { case 1: break; default: yield 1; };
 } return 0; }
}
"#,
        &[(2, r#"Breaking out of switch expressions not permitted"#)],
    );
}

#[test]
fn qualified_this_resource_like_ecj() {
    check(
        r#"class C implements AutoCloseable { public void close() {} class I { void m() {
 try (C.this) { }
 } } }
"#,
        &[(2, r#"Syntax error on token "this", Identifier expected"#)],
    );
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

#[test]
fn private_member_in_a_cyclic_header_like_ecj() {
    check(
        "class C implements C.I { private interface I {} }\n",
        &[(
            1,
            "Cycle detected: the type C cannot extend/implement itself",
        )],
    );
}

#[test]
fn missing_qualifier_of_a_constructor_reference_like_ecj() {
    check(
        r#"import java.util.function.Supplier;
class C {
 Supplier<Object> a = Miss.In::new;
 Supplier<Object> b = Miss::new;
}
"#,
        &[
            (3, "Miss cannot be resolved"),
            (4, "Miss cannot be resolved to a type"),
        ],
    );
}

#[test]
fn throws_of_a_compact_constructor_is_reported_once() {
    check(
        "record C() {\n public C throws Exception { }\n}\n",
        &[(2, "")],
    );
}

#[test]
fn overrides_of_generic_methods_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class R1 { interface C<T> { <S extends T> Optional<S> save(S s); <S extends T> S one(S s); <S extends T> List<S> all(List<S> l); }
interface D extends C<String> { Optional<String> save(String a); String one(String s); List<String> all(List l); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class R2 { interface C<T> { <S extends T> Optional<S> save(S s); }
interface D extends C<String> { Optional<Integer> save(String a); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class R3 { interface C<T> { <S extends T> Optional<S> save(S s); }
static class D implements C<String> { public Optional<String> save(String a) { return null; } }
static class E implements C<String> { public Optional save(String a) { return null; } }
interface F { <S> Set<S> f(S s); } static class G implements F { public HashSet<Object> f(Object s) { return null; } }
void m(C<String> c, D d) { Optional<String> o = c.save(""); Optional<String> p = d.save(""); } }
"#,
        &[],
    );
}
