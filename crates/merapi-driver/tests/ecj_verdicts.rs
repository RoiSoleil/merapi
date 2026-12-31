use std::fs;
use std::process::Command;

use merapi_testkit::jdk;

fn check(source: &str, expected: &[(usize, &str)]) {
    check_with(&["-21"], source, expected);
}

fn check_with(options: &[&str], source: &str, expected: &[(usize, &str)]) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let path = work.path().join("C.java");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .arg("--mode=ecj")
        .args(options)
        .args(["-nowarn", "-proc:none", "-d"])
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
    exact_in(&[], release, source, expected);
}

fn exact_in(
    types: &[(&str, &str)],
    release: &str,
    source: &str,
    expected: &[(usize, usize, &str, &str)],
) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let path = work.path().join("C.java");
    fs::write(&path, source).unwrap();
    for (name, text) in types {
        let path = work.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .arg("--mode=ecj")
        .arg(format!("-{release}"))
        .args(["-nowarn", "-proc:none", "-sourcepath"])
        .arg(work.path())
        .arg("-d")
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
        if !l.contains(". ERROR in ") {
            continue;
        }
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

fn verdict(release: &str, source: &str, accepted: bool) {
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
    assert_eq!(output.status.success(), accepted, "{source}{text}");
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
fn annotations_in_local_scopes_like_ecj() {
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; public class C { @interface An { int v() default 0; String s() default ""; Class<?> c() default Object.class; } static <T> void m(T t){ final int X = 1; final String S = "a"; @An(v = X) record R(int q){} } }
"#,
        &[(
            1,
            233,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; public class C { @interface An { int v() default 0; String s() default ""; Class<?> c() default Object.class; } static <T> void m(T t){ final int X = 1; final String S = "a"; @SuppressWarnings(S) record R(int q){} } }
"#,
        &[(
            1,
            243,
            r#"S"#,
            r#"Cannot make a static reference to the non-static variable S"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; public class C { @interface An { int v() default 0; String s() default ""; Class<?> c() default Object.class; } static <T> void m(T t){ final int X = 1; final String S = "a"; class L { @An(v = X) static class M {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; public class C { @interface An { int v() default 0; String s() default ""; Class<?> c() default Object.class; } static <T> void m(T t){ final int X = 1; final String S = "a"; Runnable r = () -> { @An(v = X) record R(int q){} }; } }
"#,
        &[(
            1,
            254,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; public class C { @interface An { int v() default 0; String s() default ""; Class<?> c() default Object.class; } static <T> void m(T t){ final int X = 1; final String S = "a"; switch (1) { case X: @SuppressWarnings(S) record R(int q){} break; default: } } }
"#,
        &[(
            1,
            264,
            r#"S"#,
            r#"Cannot make a static reference to the non-static variable S"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; record R(@An(v = X) int q) {} } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            319,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; record R<@Tp(v = X) A>(int q) {} } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            319,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; record R(int q) { @An(v = X) int z() { return 1; } } } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            328,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; record R(@Tp(v = X) int q) {} } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            319,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; enum E { @An(v = X) A } } public static void main(String[] a) { m(4); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; interface I { @An(v = X) int z(); } } public static void main(String[] a) { m(4); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; interface I<@Tp(v = X) A> {} } public static void main(String[] a) { m(4); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; class L { @An(v = X) static int z; @An(v = X) static void f() {} @An(v = X) int y; static void g(@An(v = X) int k) { @An(v = X) int j; } } } public static void main(String[] a) { m(4); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; class L<@Tp(v = X) A> { static class M<@Tp(v = X) B> {} } } public static void main(String[] a) { m(4); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; record R(int q) { @An(v = X) record S(int k) {} } } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            328,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; record R(int q) { @An(v = X) class S {} } } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            328,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; @An(v = Y) record R(int q) { static final int Y = 2; } } public static void main(String[] a) { m(4); } }
"#,
        &[(2, 310, r#"Y"#, r#"Y cannot be resolved to a variable"#)],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; @An(v = N) record R(int q) {} } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            310,
            r#"N"#,
            r#"Cannot make a static reference to the non-static variable N"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; enum E { A { @An(v = X) class Z {} } } } public static void main(String[] a) { m(4); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; record R(int q) implements Comparable<@Tp(v = X) R> { public int compareTo(R r) { return 0; } } } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            348,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; @An(v = X) @Tp(v = X) enum E { A; static final int X = 3; } } public static void main(String[] a) { m(4); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; class L { static int z() { @An(v = X) record Q(int i) {} @An(v = X) class P {} return 1; } } } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            337,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; Object o = new Object() { @An(v = X) record Q(int i) {} static void f() { @An(v = X) interface G {} } }; } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            336,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; Class<?> c() default Object.class; } @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_PARAMETER,ElementType.TYPE_USE}) @interface Tp { int v() default 0; } static <T> void m(int N) { final int X = 1; @An(v = X) @Deprecated record R(int q) {} @An(v = X) class C2 { } System.out.println(R.class.getAnnotation(An.class).v()); } public static void main(String[] a) { m(4); } }
"#,
        &[(
            2,
            310,
            r#"X"#,
            r#"Cannot make a static reference to the non-static variable X"#,
        )],
    );
    exact(
        "25",
        r#"class C { @interface An { int v() default 0; } final int c = 1; static final int s = 2; @An(v = c) static void f() {} }
"#,
        &[(
            1,
            97,
            r#"c"#,
            r#"Cannot make a static reference to the non-static field c"#,
        )],
    );
    exact(
        "25",
        r#"class C { @interface An { int v() default 0; } final int c = 1; static final int s = 2; @An(v = c) static int k; }
"#,
        &[(
            1,
            97,
            r#"c"#,
            r#"Cannot make a static reference to the non-static field c"#,
        )],
    );
    exact(
        "25",
        r#"class C { @interface An { int v() default 0; } final int c = 1; static final int s = 2; @An(v = c) static class M {} }
"#,
        &[(
            1,
            97,
            r#"c"#,
            r#"Cannot make a static reference to the non-static field c"#,
        )],
    );
    exact(
        "25",
        r#"class C { @interface An { int v() default 0; } final int c = 1; static final int s = 2; @An(v = c) class M {} }
"#,
        &[(
            1,
            97,
            r#"c"#,
            r#"Cannot make a static reference to the non-static field c"#,
        )],
    );
    exact(
        "25",
        r#"class C { @interface An { int v() default 0; } final int c = 1; static final int s = 2; @An(v = c) enum E { A } }
"#,
        &[(
            1,
            97,
            r#"c"#,
            r#"Cannot make a static reference to the non-static field c"#,
        )],
    );
    exact(
        "25",
        r#"class C { @interface An { int v() default 0; } final int c = 1; class M { @An(v = c) static class N {} @An(v = c) record P(int i) {} } }
"#,
        &[
            (
                1,
                83,
                r#"c"#,
                r#"Cannot make a static reference to the non-static field c"#,
            ),
            (
                1,
                112,
                r#"c"#,
                r#"Cannot make a static reference to the non-static field c"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class C { @interface An { int v() default 0; } final int c = 1; void f() { @An(v = c) record P(int i) {} } }
"#,
        &[(
            1,
            84,
            r#"c"#,
            r#"Cannot make a static reference to the non-static field c"#,
        )],
    );
    exact(
        "25",
        r#"class C { @interface An { int v() default 0; } final int c = 1; static void f() { @An(v = c) record P(int i) {} } }
"#,
        &[(
            1,
            91,
            r#"c"#,
            r#"Cannot make a static reference to the non-static field c"#,
        )],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
public class C { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; } static class S { static final int X = 7; } static class U extends S { int m() { final int X = 1; @An(v = X) enum R { A } return R.class.getAnnotation(An.class).v(); } } public static void main(String[] a) { System.out.println(new U().m()); } }
"#,
        &[],
    );
}

#[test]
fn annotations_of_type_parameters_see_the_class_like_ecj() {
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { final int X = 1; class R<@An(X) T> { static final int X = 7; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { final int X = 1; static class R<@An(X) T> { static final int X = 7; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { final int X = 1; void m(){ class R<@An(X) T> { static final int X = 7; } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { int X = 1; static class R<@An(X) T> { static final int X = 7; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { static class R<@An(X) T> extends @An(X) Object { static final int X = 7; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { void m(int X){ class R<@An(X) T> extends @An(X) Object { static final int X = 7; } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { void m(){ int X = 1; class R<@An(X) T> { static final int X = 7; } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { void m(){ int X = 1; record R<@An(X) T>(T t) { static final int X = 7; } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { void m(){ int X = 1; interface R<@An(X) T> { int X = 7; } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { int X = 1; interface R<@An(X) T> { int X = 7; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER}) @interface An { int value() default 0; } public class C { static class B { static final int X = 7; } int X = 1; static class R<@An(X) T> extends B {} }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER,ElementType.FIELD,ElementType.METHOD,ElementType.PARAMETER,ElementType.CONSTRUCTOR,ElementType.LOCAL_VARIABLE,ElementType.ANNOTATION_TYPE,ElementType.RECORD_COMPONENT}) @interface An { int value() default 0; String s() default ""; Class<?> c() default Object.class; int[] r() default {}; ElementType e() default ElementType.TYPE; An2[] n() default {}; } @interface An2 { int value(); } public class C {  static void m() { final int X = 1; record O(int q) { void z(){ class R<@An(X) T> extends @An(X) Object { static final int X = 77; } } } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*; @Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE,ElementType.TYPE_USE,ElementType.TYPE_PARAMETER,ElementType.FIELD,ElementType.METHOD,ElementType.PARAMETER,ElementType.CONSTRUCTOR,ElementType.LOCAL_VARIABLE,ElementType.ANNOTATION_TYPE,ElementType.RECORD_COMPONENT}) @interface An { int value() default 0; String s() default ""; Class<?> c() default Object.class; int[] r() default {}; ElementType e() default ElementType.TYPE; An2[] n() default {}; } @interface An2 { int value(); } public class C {  void m() { final int X = 1; class O { final int X = 8; void z(){ class R<@An(X) T> extends @An(X) Object { static final int X = 77; } } } } }
"#,
        &[],
    );
}

#[test]
fn annotation_value_of_a_type_parameter_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let path = work.path().join("C.java");
    fs::write(
        &path,
        r#"import java.lang.annotation.*;
class C { @Target(ElementType.TYPE_PARAMETER) @interface An { int value(); }
 final int X = 11111111; class R<@An(X) T> { static final int X = 77777777; } }
"#,
    )
    .unwrap();
    for (mode, outer) in [("ecj", false), ("javac", true)] {
        let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .arg(format!("--mode={mode}"))
            .arg("-d")
            .arg(work.path())
            .arg(&path)
            .env("JAVA_HOME", &jdk.home)
            .status()
            .unwrap();
        assert!(status.success(), "{mode}");
        let class = fs::read(work.path().join("C$R.class")).unwrap();
        let value = 11111111i32.to_be_bytes();
        assert_eq!(class.windows(4).any(|w| w == value), outer, "{mode}");
    }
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
fn cyclic_interfaces_keep_their_other_supertypes_like_ecj() {
    check(
        "interface A extends J { void m(); }\ninterface J extends A, Runnable { }\nclass Z implements J { }\n",
        &[
            (1, "The hierarchy of the type A is inconsistent"),
            (
                2,
                "Cycle detected: a cycle exists in the type hierarchy between J and A",
            ),
            (3, "The hierarchy of the type Z is inconsistent"),
            (
                3,
                "The type Z must implement the inherited abstract method Runnable.run()",
            ),
        ],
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

#[test]
fn exceptions_of_nested_calls_in_lambdas_like_ecj() {
    exact(
        "25",
        r#"import java.util.function.*; import java.io.*;
class T1 { interface CS<O, T extends Throwable> { O get() throws T; }
 static <R, T extends Throwable> R attempt(CS<R, T> s) throws T { return s.get(); }
 static <R, X extends Throwable> R re(R r, Supplier<X> s) throws X { return r; }
 static String a() { return attempt(() -> { try { return re("a", IOException::new); } catch (Exception e) { return "c"; } }); }
}
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.io.*;
class T4 { interface CS<O, T extends Throwable> { O get() throws T; } static <R, T extends Throwable> R attempt(CS<R, T> s) throws T { return s.get(); } static <R, X extends Throwable> R re(R r, Supplier<X> s) throws X { return r; } static <X extends Throwable> void vo(Supplier<X> s) throws X { }
 static String a() { return attempt(() -> { try { return re("a", () -> new IOException()); } catch (Exception e) { return "c"; } }); }
 static String b() { return attempt(() -> { try { String s = re("a", IOException::new); return s; } catch (Exception e) { return "c"; } }); }
 static String c() { return attempt(() -> { try { vo(IOException::new); return "x"; } catch (Exception e) { return "c"; } }); }
 static Object d() { return attempt(() -> { try { return re("a", IOException::new); } catch (IOException e) { return "c"; } }); }
}
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.io.*;
class T5 { interface CS<O, T extends Throwable> { O get() throws T; } static <R, T extends Throwable> R attempt(CS<R, T> s) throws T { return s.get(); } static <R, X extends Throwable> R re(R r, Supplier<X> s) throws X { return r; } static <X extends Throwable> void vo(Supplier<X> s) throws X { }
 static String a() { return attempt(() -> { try { return re("a", IOException::new); } catch (FileNotFoundException e) { return "c"; } }); }
 static String b() { return attempt(() -> re("a", IOException::new)); }
 static String c() { return attempt(() -> { return re("a", IOException::new); }); }
 static String d() { return attempt(() -> { try { return re("a", IOException::new); } finally { } }); }
}
"#,
        &[
            (
                3,
                28,
                r#"attempt(() -> { try { return re("a", IOException::new); } catch (FileNotFoundException e) { return "c"; } })"#,
                r#"Unhandled exception type IOException"#,
            ),
            (
                4,
                28,
                r#"attempt(() -> re("a", IOException::new))"#,
                r#"Unhandled exception type IOException"#,
            ),
            (
                5,
                28,
                r#"attempt(() -> { return re("a", IOException::new); })"#,
                r#"Unhandled exception type IOException"#,
            ),
            (
                6,
                28,
                r#"attempt(() -> { try { return re("a", IOException::new); } finally { } })"#,
                r#"Unhandled exception type IOException"#,
            ),
        ],
    );
}

#[test]
fn nested_calls_without_their_target_like_ecj() {
    exact(
        "25",
        r#"import java.util.function.*;
class T { interface X<R,E extends Exception>{ R get() throws E; }
static <R,E extends Exception> R run(X<R,E> x) throws E { return x.get(); }
static <R> R s(Supplier<R> x){ return x.get(); }
public static void main(String[] a){ Function<String,Integer> f = s(() -> run(() -> x -> x.length())); System.out.println(f.apply("abc")); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*;
class T { interface X<R,E extends Exception>{ R get() throws E; }
static <R,E extends Exception> R run(X<R,E> x) throws E { return x.get(); }
static <R> R s(Supplier<R> x){ return x.get(); }
public static void main(String[] a){ Function<String,Integer> f = s(() -> run(() -> String::length)); System.out.println(f.apply("abc")); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*;
class T { interface X<R,E extends Exception>{ R get() throws E; }
static <R,E extends Exception> R run(X<R,E> x) throws E { return x.get(); }
static <R> R s(Supplier<R> x){ return x.get(); }
public static void main(String[] a){ Runnable f = s(() -> { return run(() -> { return () -> System.out.println("r"); }); }); f.run(); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*;
class T { static <R,E extends Exception> R id(R x, Supplier<E> e) throws E { return x; }
static <R> R s(java.util.concurrent.Callable<R> x) throws Exception { return x.call(); }
public static void main(String[] a) throws Exception { Runnable f = s(() -> id(() -> System.out.println("r"), java.io.IOException::new)); f.run(); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*;
class T { static <R,E extends Exception> R id(R x, Class<E> e) throws E { return x; }
static <R> R s(java.util.concurrent.Callable<R> x) throws Exception { return x.call(); }
public static void main(String[] a) throws Exception { Runnable f = s(() -> id(() -> System.out.println("r"), java.io.IOException.class)); f.run(); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class T { interface X<R,E extends Exception>{ R get() throws E; }
static <R,E extends Exception> R run(X<R,E> x) throws E { return x.get(); }
static void s(java.util.concurrent.Callable<?> x){ }
static <R> R s2(java.util.concurrent.Callable<? extends R> x){ return null; }
void m(){ Runnable r = s2(() -> run(() -> () -> {})); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*;import java.util.*;
class T { static <R,E extends Exception> R id(R x, Class<E> e) throws E { return x; }
static <R> R s(java.util.concurrent.Callable<R> x) throws Exception { return x.call(); }
public static void main(String[] a) throws Exception { Comparator<String> f = s(() -> id((p, q) -> p.length() - q.length(), java.io.IOException.class)); System.out.println(f.compare("a","bbb")); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;import java.util.concurrent.*;
class T { static <R,E extends Exception> R id(R x, Class<E> e) throws E { return x; }
public static void main(String[] a) throws Exception { ExecutorService x=Executors.newSingleThreadExecutor(); Future<Runnable> f = x.submit(() -> id(() -> System.out.println("r"), java.io.IOException.class)); f.get().run(); x.shutdown(); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;import java.util.concurrent.*;
class T { static <R,E extends Exception> R id(R x, Class<E> e) throws E { return x; }
static <R> R s(Callable<R> x) throws Exception { return x.call(); } static <R> R s(Runnable x) { return null; }
public static void main(String[] a) throws Exception { Runnable f = s(() -> id(() -> System.out.println("r"), java.io.IOException.class)); f.run(); } }
"#,
        &[],
    );
}

#[test]
fn anonymous_members_of_wildcard_types_like_ecj() {
    exact(
        "25",
        r#"class N1<X> { class Inner {} class G<Y> {}
 void t(N1<?> o, N1<String> p, N1<? extends Number> q, N1 r) { o.new Inner() {}; p.new Inner() {}; id(o).new Inner() {}; q.new Inner() {}; r.new Inner() {}; o.new G<String>() {}; o.new Inner(); }
 static <Z> Z id(Z z) { return z; } }
"#,
        &[],
    );
}

#[test]
fn annotations_on_record_patterns_like_ecj() {
    exact(
        "25",
        r#"import java.lang.annotation.*;
class P1 { @Target(ElementType.TYPE_USE) @interface A {} @interface B {} record R(Object o) {} record Q(R r) {}
 void m(Object o) { if (o instanceof @A R(@A Object x)) {} switch (o) { case @A R(var y) -> {} default -> {} } }
 void n(Object o) { if (o instanceof Q(@A R(var z))) {} if (o instanceof @B R(var z)) {} } }
"#,
        &[(
            4,
            73,
            r#"@B"#,
            r#"Annotation types that do not specify explicit target element types cannot be applied here"#,
        )],
    );
    exact(
        "25",
        r#"class P { record R(Object o) {} void m(Object o) { if (o instanceof @Missing R(var x)) {} } }
"#,
        &[(
            1,
            70,
            r#"Missing"#,
            r#"Missing cannot be resolved to a type"#,
        )],
    );
    exact(
        "25",
        r#"class P { record R(Object o) {} void m(Object o) { if (o instanceof final R(var x)) {} } }
"#,
        &[(
            1,
            69,
            r#"final"#,
            r#"Syntax error, modifiers are not allowed here"#,
        )],
    );
}

#[test]
fn underscore_as_a_name_like_ecj() {
    exact(
        "25",
        r#"class _ { }
"#,
        &[(
            1,
            7,
            r#"_"#,
            r#"Syntax error on token "_", Identifier expected"#,
        )],
    );
    exact(
        "25",
        r#"interface _ { }
"#,
        &[(
            1,
            11,
            r#"_"#,
            r#"Syntax error on token "_", Identifier expected"#,
        )],
    );
    exact(
        "25",
        r#"enum _ { A }
"#,
        &[(
            1,
            6,
            r#"_"#,
            r#"Syntax error on token "_", Identifier expected"#,
        )],
    );
    exact(
        "25",
        r#"record _(int a) { }
"#,
        &[(
            1,
            8,
            r#"_"#,
            r#"Syntax error on token "_", Identifier expected"#,
        )],
    );
    exact(
        "25",
        r#"@interface _ { }
"#,
        &[(
            1,
            12,
            r#"_"#,
            r#"Syntax error on token "_", Identifier expected"#,
        )],
    );
    exact(
        "25",
        r#"class U6 { class _ { } void m() { class _ { } } }
"#,
        &[
            (
                1,
                18,
                r#"_"#,
                r#"Syntax error on token "_", Identifier expected"#,
            ),
            (
                1,
                41,
                r#"_"#,
                r#"Syntax error on token "_", Identifier expected"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class U7<_> { <_> void m() { } }
"#,
        &[
            (
                1,
                10,
                r#"_"#,
                r#"Syntax error on token "_", Identifier expected"#,
            ),
            (
                1,
                16,
                r#"_"#,
                r#"Syntax error on token "_", Identifier expected"#,
            ),
        ],
    );
    exact(
        "25",
        r#"package a._; class UB { }
"#,
        &[(
            1,
            11,
            r#"_"#,
            r#"Syntax error on token "_", Identifier expected"#,
        )],
    );
    exact(
        "25",
        r#"enum UD { _ }
"#,
        &[(
            1,
            11,
            r#"_"#,
            r#"Syntax error on token "_", delete this token"#,
        )],
    );
    exact(
        "25",
        r#"record V2(int _) { }
"#,
        &[(
            1,
            15,
            r#"_"#,
            r#"As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters"#,
        )],
    );
    exact(
        "25",
        r#"class V6 { void _() { } }
"#,
        &[
            (
                1,
                17,
                r#"_"#,
                r#"Syntax error on token "_", Identifier expected"#,
            ),
            (
                1,
                17,
                r#"_"#,
                r#"void is an invalid type for the variable _"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface V8 { int _(); }
"#,
        &[
            (
                1,
                20,
                r#"_"#,
                r#"Syntax error on token "_", Identifier expected"#,
            ),
            (
                1,
                20,
                r#"_"#,
                r#"As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters"#,
            ),
        ],
    );
    exact(
        "25",
        r#"@interface V9 { int _(); }
"#,
        &[
            (
                1,
                21,
                r#"_"#,
                r#"Syntax error on token "_", Identifier expected"#,
            ),
            (
                1,
                21,
                r#"_"#,
                r#"As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters"#,
            ),
        ],
    );
    exact(
        "21",
        r#"class _ { }
"#,
        &[(
            1,
            7,
            r#"_"#,
            r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
        )],
    );
    exact(
        "21",
        r#"class U7<_> { <_> void m() { } }
"#,
        &[
            (
                1,
                10,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
            (
                1,
                16,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
        ],
    );
    exact(
        "21",
        r#"record V2(int _) { }
"#,
        &[(
            1,
            15,
            r#"_"#,
            r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
        )],
    );
    exact(
        "21",
        r#"class V6 { void _() { } }
"#,
        &[(
            1,
            17,
            r#"_"#,
            r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
        )],
    );
    exact(
        "21",
        r#"interface V8 { int _(); }
"#,
        &[(
            1,
            20,
            r#"_"#,
            r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
        )],
    );
    exact(
        "25",
        r#"class V { int _; V(int _) { } void m(String _, int... _) { } interface I { int _ = 1; } }
"#,
        &[
            (
                1,
                15,
                r#"_"#,
                r#"As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters"#,
            ),
            (
                1,
                24,
                r#"_"#,
                r#"As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters"#,
            ),
            (
                1,
                45,
                r#"_"#,
                r#"As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters"#,
            ),
            (
                1,
                55,
                r#"_"#,
                r#"As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters"#,
            ),
            (
                1,
                80,
                r#"_"#,
                r#"As of release 22, '_' is only allowed to declare unnamed patterns, local variables, exception parameters or lambda parameters"#,
            ),
        ],
    );
}

#[test]
fn underscore_variables_before_22_like_ecj() {
    exact(
        "21",
        r#"class V3 { void m(java.util.List<String> l) { int _ = 1; for (String _ : l) { } for (int _ = 0;;) { break; } } void n() { try { } catch (RuntimeException _) { } } }
"#,
        &[
            (
                1,
                51,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
            (
                1,
                70,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
            (1, 70, r#"_"#, r#"Duplicate local variable _"#),
            (
                1,
                90,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
            (1, 90, r#"_"#, r#"Duplicate local variable _"#),
            (
                1,
                155,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
        ],
    );
    exact(
        "8",
        r#"class V3 { void m(java.util.List<String> l) { int _ = 1; for (String _ : l) { } for (int _ = 0;;) { break; } } void n() { try { } catch (RuntimeException _) { } } }
"#,
        &[
            (1, 70, r#"_"#, r#"Duplicate local variable _"#),
            (1, 90, r#"_"#, r#"Duplicate local variable _"#),
        ],
    );
    exact(
        "8",
        r#"class V { int m(int _) { int a = _ + 1; { int b = _; } return _ + a; } }
"#,
        &[],
    );
}

#[test]
fn underscore_lambda_parameters_in_8_like_ecj() {
    exact(
        "8",
        r#"import java.util.function.*; class u1 { IntUnaryOperator o = _ -> _ + 1; IntUnaryOperator p = (int _) -> _ + 1; IntUnaryOperator q = (_) -> 1; IntBinaryOperator r = (_, b) -> b; IntBinaryOperator s = (int a, int _) -> a; void m(int _) { int x = _; } }
"#,
        &[
            (
                1,
                62,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
            (
                1,
                100,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
            (
                1,
                135,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
            (
                1,
                167,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
            (
                1,
                213,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
        ],
    );
}

#[test]
fn typed_and_elided_lambda_parameters_like_ecj() {
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { F y = (var a, b) -> { }; }
"#,
        &[
            (
                1,
                62,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (1, 62, r#"var"#, r#"'var' is not allowed here"#),
            (
                1,
                70,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                77,
                r#"}"#,
                r#"Syntax error, insert ")" to complete MethodInvocation"#,
            ),
            (
                1,
                77,
                r#"}"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { F y = (var a, b) -> { }; } }
"#,
        &[
            (
                1,
                73,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                81,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                88,
                r#"}"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { F y = (var a, b) -> null; } }
"#,
        &[
            (
                1,
                72,
                r#"(var a, b)"#,
                r#"Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead"#,
            ),
            (
                1,
                73,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { F y = (var a, b) -> { }; int z = 1; } }
"#,
        &[
            (
                1,
                73,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                81,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                88,
                r#"}"#,
                r#"Syntax error, insert ")" to complete MethodInvocation"#,
            ),
            (
                1,
                88,
                r#"}"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { g((var a, b) -> { }); } }
"#,
        &[
            (
                1,
                69,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                77,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                85,
                r#")"#,
                r#"Syntax error, insert ")" to complete ArgumentList"#,
            ),
            (
                1,
                85,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { g((var a, b) -> null); } }
"#,
        &[
            (
                1,
                69,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                79,
                r#"->"#,
                r#"Syntax error on token "->", invalid AssignmentOperator"#,
            ),
            (
                1,
                86,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { g((var a, b) -> null, 1); } }
"#,
        &[
            (
                1,
                69,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                77,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                89,
                r#")"#,
                r#"Syntax error, insert ")" to complete ArgumentList"#,
            ),
            (
                1,
                89,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { g(1, (var a, b) -> { }); } }
"#,
        &[
            (
                1,
                72,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                80,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                88,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { F m() { return (String a, b) -> { }; } }
"#,
        &[
            (
                1,
                71,
                r#"String"#,
                r#"Syntax error on token "String", ( expected after this token"#,
            ),
            (
                1,
                82,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                89,
                r#"}"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { Object o = (F) (String a, b) -> { }; } }
"#,
        &[
            (
                1,
                82,
                r#"String"#,
                r#"Syntax error on token "String", ( expected after this token"#,
            ),
            (
                1,
                93,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                100,
                r#"}"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { F y = (a, var b) -> { }; }
"#,
        &[
            (
                1,
                63,
                r#","#,
                r#"Syntax error on token ",", instanceof expected"#,
            ),
            (1, 65, r#"var"#, r#"'var' is not allowed here"#),
            (1, 72, r#"->"#, r#"Syntax error on token "->", ; expected"#),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { F y = (a, var b) -> null; } }
"#,
        &[
            (
                1,
                74,
                r#","#,
                r#"Syntax error on token ",", instanceof expected"#,
            ),
            (
                1,
                83,
                r#"->"#,
                r#"Syntax error on token "->", invalid AssignmentOperator"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { g((a, var b) -> { }); } }
"#,
        &[
            (
                1,
                68,
                r#"(a, var b)"#,
                r#"Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead"#,
            ),
            (
                1,
                70,
                r#","#,
                r#"Syntax error on token ",", instanceof expected"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { g((a, var b) -> null); } }
"#,
        &[
            (
                1,
                70,
                r#","#,
                r#"Syntax error on token ",", instanceof expected"#,
            ),
            (
                1,
                79,
                r#"->"#,
                r#"Syntax error on token "->", invalid AssignmentOperator"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class X { void m() { Object o = (F) (a, var b) -> null; } }
"#,
        &[
            (
                1,
                83,
                r#","#,
                r#"Syntax error on token ",", instanceof expected"#,
            ),
            (1, 92, r#"->"#, r#"Syntax error on token "->", - expected"#),
        ],
    );
}

#[test]
fn lambdas_of_several_calls_like_ecj() {
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class k1 { void k(F f) { } void m() { k((var a, b) -> { }); k((a, var b) -> { }); } }
"#,
        &[
            (
                1,
                86,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                94,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                102,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
            (
                1,
                107,
                r#"(a, var b)"#,
                r#"Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead"#,
            ),
            (
                1,
                109,
                r#","#,
                r#"Syntax error on token ",", instanceof expected"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class k2 { void k(F f) { } void m() { k((var a, b) -> { }); k((var a, b) -> { }); int i; k((a, var b) -> null); } }
"#,
        &[
            (
                1,
                86,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                94,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                102,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
            (
                1,
                108,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                116,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                124,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
            (
                1,
                138,
                r#","#,
                r#"Syntax error on token ",", instanceof expected"#,
            ),
            (
                1,
                147,
                r#"->"#,
                r#"Syntax error on token "->", invalid AssignmentOperator"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class k3 { void k(F f) { } void m() { k((a, var b) -> { }); k((var a, b) -> { }); } }
"#,
        &[
            (
                1,
                85,
                r#"(a, var b)"#,
                r#"Syntax error on tokens, TypeElidedUnnamedFormalParameter expected instead"#,
            ),
            (
                1,
                87,
                r#","#,
                r#"Syntax error on token ",", instanceof expected"#,
            ),
            (
                1,
                108,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                116,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                124,
                r#")"#,
                r#"Syntax error, insert ")" to complete ArgumentList"#,
            ),
            (
                1,
                124,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class k4 { void k(F f) { } void m() { k((var a, b) -> null); k((a, var b) -> null); } }
"#,
        &[
            (
                1,
                86,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                96,
                r#"->"#,
                r#"Syntax error on token "->", invalid AssignmentOperator"#,
            ),
            (
                1,
                103,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
            (
                1,
                110,
                r#","#,
                r#"Syntax error on token ",", instanceof expected"#,
            ),
            (
                1,
                119,
                r#"->"#,
                r#"Syntax error on token "->", invalid AssignmentOperator"#,
            ),
        ],
    );
    exact(
        "25",
        r#"interface F { void m(String a, String b); } class z1 { z1 x; void k(F f) { } void m() { x.k((var a, b) -> { }); } }
"#,
        &[
            (
                1,
                94,
                r#"var"#,
                r#"Syntax error on token "var", ( expected after this token"#,
            ),
            (
                1,
                102,
                r#")"#,
                r#"Syntax error on token ")", delete this token"#,
            ),
            (
                1,
                110,
                r#")"#,
                r#"Syntax error, insert ")" to complete ArgumentList"#,
            ),
            (
                1,
                110,
                r#")"#,
                r#"Syntax error, insert ")" to complete Expression"#,
            ),
        ],
    );
}

#[test]
fn arrays_of_var_like_ecj() {
    exact(
        "25",
        r#"class M2 { void m() { var[] a = null; var b[] = null; for (var[] c : new int[0][0]) { } Object o = (var[]) null; java.util.List<var[]> l; var[] q; } }
"#,
        &[
            (
                1,
                23,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (
                1,
                29,
                r#"a"#,
                r#"Cannot infer type for local variable initialized to 'null'"#,
            ),
            (
                1,
                39,
                r#"var"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (
                1,
                43,
                r#"b"#,
                r#"Cannot infer type for local variable initialized to 'null'"#,
            ),
            (
                1,
                60,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (
                1,
                101,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 101, r#"var[]"#, r#"'var' is not allowed here"#),
            (
                1,
                129,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 129, r#"var[]"#, r#"'var' is not allowed here"#),
            (
                1,
                139,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (
                1,
                145,
                r#"q"#,
                r#"Cannot use 'var' on variable without initializer"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class M4 { static var[] os() { return null; } static void p(var[] a) { } void m() { os(); p(null); Object o = f; var x = f; } var[] f; }
"#,
        &[
            (
                1,
                19,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 19, r#"var[]"#, r#"'var' is not allowed here"#),
            (
                1,
                61,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 61, r#"var[]"#, r#"'var' is not allowed here"#),
            (
                1,
                91,
                r#"p"#,
                r#"The method p(var[]) from the type M4 refers to the missing type var"#,
            ),
            (1, 111, r#"f"#, r#"var cannot be resolved to a type"#),
            (1, 122, r#"f"#, r#"var cannot be resolved to a type"#),
            (
                1,
                127,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 127, r#"var[]"#, r#"'var' is not allowed here"#),
        ],
    );
    exact(
        "25",
        r#"class M { var[] a; var b[]; var[][] c; var[] m() { return null; } void p(var[] x, var z[], var... y) { } var n()[] { return null; } }
"#,
        &[
            (
                1,
                11,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 11, r#"var[]"#, r#"'var' is not allowed here"#),
            (
                1,
                20,
                r#"var"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 20, r#"var"#, r#"'var' is not allowed here"#),
            (
                1,
                29,
                r#"var[][]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 29, r#"var[][]"#, r#"'var' is not allowed here"#),
            (
                1,
                40,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 40, r#"var[]"#, r#"'var' is not allowed here"#),
            (
                1,
                74,
                r#"var[]"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 74, r#"var[]"#, r#"'var' is not allowed here"#),
            (
                1,
                83,
                r#"var"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 83, r#"var z[]"#, r#"'var' is not allowed here"#),
            (
                1,
                92,
                r#"var"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 92, r#"var..."#, r#"'var' is not allowed here"#),
            (
                1,
                106,
                r#"var"#,
                r#"'var' is not allowed as an element type of an array"#,
            ),
            (1, 106, r#"var"#, r#"'var' is not allowed here"#),
        ],
    );
}

#[test]
fn compound_assignments_like_ecj() {
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(CharSequence a, CharSequence[] r) { a += "b"; r[0] += "b"; } }
"#,
        &[
            (
                1,
                119,
                r#"a += "b""#,
                r#"The operator += is undefined for the argument type(s) CharSequence, String"#,
            ),
            (
                1,
                129,
                r#"r[0] += "b""#,
                r#"The operator += is undefined for the argument type(s) CharSequence, String"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(CharSequence a, CharSequence[] r) { a += cs(); r[0] += cs(); } }
"#,
        &[
            (
                1,
                119,
                r#"a += cs()"#,
                r#"The operator += is undefined for the argument type(s) java.lang.CharSequence, java.lang.CharSequence"#,
            ),
            (
                1,
                130,
                r#"r[0] += cs()"#,
                r#"The operator += is undefined for the argument type(s) java.lang.CharSequence, java.lang.CharSequence"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(Object a, Object[] r) { a += "b"; r[0] += "b"; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(Object a, Object[] r) { a += new Object(); r[0] += new Object(); } }
"#,
        &[
            (
                1,
                107,
                r#"a += new Object()"#,
                r#"The operator += is undefined for the argument type(s) java.lang.Object, java.lang.Object"#,
            ),
            (
                1,
                126,
                r#"r[0] += new Object()"#,
                r#"The operator += is undefined for the argument type(s) java.lang.Object, java.lang.Object"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(T a, T[] r) { a += "b"; r[0] += "b"; } }
"#,
        &[
            (
                1,
                97,
                r#"a += "b""#,
                r#"The operator += is undefined for the argument type(s) T, String"#,
            ),
            (
                1,
                107,
                r#"r[0] += "b""#,
                r#"The operator += is undefined for the argument type(s) T, String"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(Comparable<String> a, Comparable<String>[] r) { a += "b"; r[0] += "b"; } }
"#,
        &[
            (
                1,
                131,
                r#"a += "b""#,
                r#"The operator += is undefined for the argument type(s) Comparable<String>, String"#,
            ),
            (
                1,
                141,
                r#"r[0] += "b""#,
                r#"The operator += is undefined for the argument type(s) Comparable<String>, String"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(Character a, Character[] r) { a += 1; r[0] += 1; } }
"#,
        &[
            (
                1,
                113,
                r#"a += 1"#,
                r#"The operator += is undefined for the argument type(s) Character, int"#,
            ),
            (
                1,
                121,
                r#"r[0] += 1"#,
                r#"The operator += is undefined for the argument type(s) Character, int"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(Character a, Character[] r) { a += 'c'; r[0] += 'c'; } }
"#,
        &[
            (
                1,
                113,
                r#"a += 'c'"#,
                r#"The operator += is undefined for the argument type(s) Character, char"#,
            ),
            (
                1,
                123,
                r#"r[0] += 'c'"#,
                r#"The operator += is undefined for the argument type(s) Character, char"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(Integer a, Integer[] r) { a += "b"; r[0] += "b"; } }
"#,
        &[
            (
                1,
                109,
                r#"a += "b""#,
                r#"The operator += is undefined for the argument type(s) Integer, String"#,
            ),
            (
                1,
                119,
                r#"r[0] += "b""#,
                r#"The operator += is undefined for the argument type(s) Integer, String"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(Integer a, Integer[] r) { a += Integer.valueOf(1); r[0] += Integer.valueOf(1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(Integer a, Integer[] r) { a += null; r[0] += null; } }
"#,
        &[
            (
                1,
                109,
                r#"a += null"#,
                r#"The operator += is undefined for the argument type(s) Integer, null"#,
            ),
            (
                1,
                120,
                r#"r[0] += null"#,
                r#"The operator += is undefined for the argument type(s) Integer, null"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(String a, String[] r) { a += new Object(); r[0] += new Object(); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class X { static CharSequence cs() { return ""; } <T extends CharSequence> void m(int a, int[] r) { a += true; r[0] += true; } }
"#,
        &[
            (
                1,
                101,
                r#"a += true"#,
                r#"The operator += is undefined for the argument type(s) int, boolean"#,
            ),
            (
                1,
                112,
                r#"r[0] += true"#,
                r#"The operator += is undefined for the argument type(s) int, boolean"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { void m(CharSequence a, Object b, Integer c) { a |= "x"; b |= 1; c |= 1; } }
"#,
        &[
            (
                1,
                57,
                r#"a |= "x""#,
                r#"The operator |= is undefined for the argument type(s) CharSequence, String"#,
            ),
            (
                1,
                67,
                r#"b |= 1"#,
                r#"The operator |= is undefined for the argument type(s) Object, int"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { CharSequence f = "a"; static Object g = ""; void m(X x) { f += "b"; x.f += 1; this.f += null; X.g += "b"; g += 1; Object o = (f += "c"); m2(g += "d"); } void m2(Object o) { } }
"#,
        &[
            (
                1,
                69,
                r#"f += "b""#,
                r#"The operator += is undefined for the argument type(s) CharSequence, String"#,
            ),
            (
                1,
                79,
                r#"x.f += 1"#,
                r#"The operator += is undefined for the argument type(s) CharSequence, int"#,
            ),
            (
                1,
                89,
                r#"this.f += null"#,
                r#"The operator += is undefined for the argument type(s) CharSequence, null"#,
            ),
            (
                1,
                117,
                r#"g += 1"#,
                r#"The operator += is undefined for the argument type(s) Object, int"#,
            ),
            (
                1,
                136,
                r#"(f += "c")"#,
                r#"The operator += is undefined for the argument type(s) CharSequence, String"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { Object o; void m() { Runnable r = () -> o += "a"; for (o = ""; ; o += "x") { break; } } <T extends String> void n(T t) { t += "a"; } }
"#,
        &[(
            1,
            132,
            r#"t += "a""#,
            r#"The operator += is undefined for the argument type(s) T, String"#,
        )],
    );
}

#[test]
fn members_of_captured_arrays_like_ecj() {
    exact(
        "25",
        r#"class X { interface B<T extends int[]> { T get(); } void m(java.util.List<? extends int[]> l) throws Throwable { Object o = l.get(0).clone(); } }
"#,
        &[
            (
                1,
                33,
                r#"int[]"#,
                r#"The array type int[] cannot be used as a type parameter bound"#,
            ),
            (
                1,
                134,
                r#"clone"#,
                r#"The method clone() from the type Object is not visible"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { interface B<T extends int[]> { T get(); } void m(java.util.List<? extends int[]> l) throws Throwable { Object o = l.get(0).length; } }
"#,
        &[(
            1,
            33,
            r#"int[]"#,
            r#"The array type int[] cannot be used as a type parameter bound"#,
        )],
    );
    exact(
        "25",
        r#"class X { interface B<T extends int[]> { T get(); } void m(java.util.List<? extends int[]> l) throws Throwable { Object o = l.get(0).hashCode(); } }
"#,
        &[(
            1,
            33,
            r#"int[]"#,
            r#"The array type int[] cannot be used as a type parameter bound"#,
        )],
    );
    exact(
        "25",
        r#"class X { interface B<T extends String[]> { T get(); } void m(B<?> l) throws Throwable { Object o = l.get().clone(); } }
"#,
        &[
            (
                1,
                33,
                r#"String[]"#,
                r#"The array type String[] cannot be used as a type parameter bound"#,
            ),
            (
                1,
                109,
                r#"clone"#,
                r#"The method clone() from the type Object is not visible"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { interface B<T extends int[]> { T get(); } void m(java.util.List<? extends int[]> l) throws Throwable { for (var v : l) { Object o = v.length; } } }
"#,
        &[
            (
                1,
                33,
                r#"int[]"#,
                r#"The array type int[] cannot be used as a type parameter bound"#,
            ),
            (
                1,
                145,
                r#"length"#,
                r#"length cannot be resolved or is not a field"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { interface B<T extends String[]> { T get(); } void m(java.util.List<? extends String[]> l) throws Throwable { var v = l.get(0); Object o = v.clone(); } }
"#,
        &[
            (
                1,
                33,
                r#"String[]"#,
                r#"The array type String[] cannot be used as a type parameter bound"#,
            ),
            (
                1,
                151,
                r#"clone"#,
                r#"The method clone() from the type Object is not visible"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class X { void m(java.util.List<? extends int[]> l) { java.util.function.Supplier<Object> s = l.get(0)::clone; java.util.function.Supplier<Object> t = l.get(0)::hashCode; } }
"#,
        &[(
            1,
            95,
            r#"l.get(0)::clone"#,
            r#"The type capture#1-of ? extends int[] does not define clone() that is applicable here"#,
        )],
    );
    exact(
        "25",
        r#"class X { void m(java.util.List<? extends int[]> l) { for (int e : l.get(0)) { } int[] a = l.get(0); a.clone(); l.stream().map(int[]::clone).count(); } }
"#,
        &[],
    );
}

#[test]
fn record_patterns_of_captured_arrays_are_accepted() {
    exact(
        "25",
        r#"class T { record G<X>(X x){} static int m(G<? extends int[]> g){ if(g instanceof G(var y)) { for(int i:y) return i; } return 0; } public static void main(String[] a){ System.out.println(m(new G<>(new int[]{7}))); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class T { record G<X>(X x){} static int m(G<? extends int[]> g){ return switch(g){ case G(var y)->y.length; }; } public static void main(String[] a){ System.out.println(m(new G<>(new int[]{7}))); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class T { record G<X>(X x){} static <Q> int m(G<? extends Q[]> g){ return switch(g){ case G(var y)->y.length; }; } public static void main(String[] a){ System.out.println(m(new G<>(new String[]{"7"}))); } }
"#,
        &[],
    );
}

#[test]
fn most_specific_lambda_results_like_ecj() {
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> id(4L)); } }
"#,
        &[(
            1,
            273,
            r#"r"#,
            r#"The method r(Supplier<Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> 4L); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> { if (c()) return 4L; return id(4L); }); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> { if (c()) return 4L; return Long.valueOf(1); }); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> { throw new RuntimeException(); }); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } void r(LongSupplier s) { } <T> void r(Supplier<T> s) { } void m() { r(() -> Long.valueOf(4)); } }
"#,
        &[(
            1,
            273,
            r#"r"#,
            r#"The method r(LongSupplier) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } void r(Supplier<Long> s) { } void r(LongSupplier s) { } void m() { r(() -> id(4L)); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T extends Number> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> id(4L)); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T extends Number> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> 4L); } }
"#,
        &[(
            1,
            288,
            r#"r"#,
            r#"The method r(Supplier<Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Supplier<T> s) { } <U> void r(LongSupplier s) { } void m() { r(() -> (Long) id(4L)); } }
"#,
        &[(
            1,
            277,
            r#"r"#,
            r#"The method r(Supplier<Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Supplier<T>... s) { } void r(LongSupplier... s) { } void m() { r(() -> id(4L)); } }
"#,
        &[(
            1,
            279,
            r#"r"#,
            r#"The method r(Supplier<Long>[]) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Callable<T> s) { } void r(LongSupplier s) { } void m() { r(X::bl); } }
"#,
        &[(
            1,
            273,
            r#"r"#,
            r#"The method r(Callable<Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(X::pl); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> X(Supplier<T> s) { } X(LongSupplier s) { } void m() { new X(() -> id(4L)); } }
"#,
        &[(
            1,
            263,
            r#"new X(() -> id(4L))"#,
            r#"The constructor X(Supplier<Long>) is ambiguous"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Supplier<T> s, Object o) { } void r(LongSupplier s, String t) { } void m() { r(() -> id(4L), "a"); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Function<String, T> s) { } void r(ToLongFunction<String> s) { } void m() { r((String x) -> id(4L)); } }
"#,
        &[(
            1,
            291,
            r#"r"#,
            r#"The method r(Function<String,Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T> void r(Function<String, T> s) { } void r(ToLongFunction<String> s) { } void m() { r((String x) -> 4L); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; import java.util.concurrent.*; class X { static <T> T id(T t) { return t; } static boolean c() { return true; } static long pl() { return 1; } static Long bl() { return 1L; } <T, U> void r(Function<U, T> s) { } <U> void r(ToLongFunction<U> s) { } void m() { r((String x) -> 4L); } }
"#,
        &[(
            1,
            288,
            r#"r"#,
            r#"The method r(Function<String,Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; class X { static <T> T id(T t) { return t; } static long pl(Object o) { return 1; } <T> void r(Function<String, T> s) { } <U> void r(ToLongFunction<U> s) { } void m() { r((String x) -> id(4L)); } }
"#,
        &[(
            1,
            199,
            r#"r"#,
            r#"The method r(Function<String,Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; class X { static <T> T id(T t) { return t; } static long pl(Object o) { return 1; } <T, U> void r(Function<U, T> s) { } void r(ToLongFunction<String> s) { } void m() { r((String x) -> 4L); } }
"#,
        &[(
            1,
            198,
            r#"r"#,
            r#"The method r(Function<String,Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; class X { static <T> T id(T t) { return t; } static long pl(Object o) { return 1; } <U> void r(Function<U, Long> s) { } <U> void r(ToLongFunction<U> s) { } void m() { r((String x) -> id(4L)); } }
"#,
        &[(
            1,
            197,
            r#"r"#,
            r#"The method r(Function<String,Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; class X { static <T> T id(T t) { return t; } static long pl(Object o) { return 1; } <T> void r(Supplier<T> s, T t) { } void r(LongSupplier s, Long t) { } void m() { r(() -> 4L, 5L); } }
"#,
        &[(
            1,
            195,
            r#"r"#,
            r#"The method r(Supplier<Long>, Long) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; class X { static <T> T id(T t) { return t; } static long pl(Object o) { return 1; } <T, U> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> 4L); } }
"#,
        &[(
            1,
            185,
            r#"r"#,
            r#"The method r(Supplier<Long>) is ambiguous for the type X"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.function.*; class X { static <T> T id(T t) { return t; } static long pl(Object o) { return 1; } <T, U> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> id(4L)); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; class X { static <T> T id(T t) { return t; } static long pl(Object o) { return 1; } <T extends Object> void r(Supplier<T> s) { } void r(LongSupplier s) { } void m() { r(() -> 4L); } }
"#,
        &[],
    );
}

#[test]
fn members_of_hidden_intersections_like_ecj() {
    let types = [
        (
            "p/H.java",
            r#"package p; class H { public String hi() { return ""; } public int f; public void one() { } }
"#,
        ),
        (
            "p/I.java",
            r#"package p; public interface I { default void i() { } int K = 1; }
"#,
        ),
        (
            "p/A.java",
            r#"package p; public class A extends H implements I { }
"#,
        ),
        (
            "p/B.java",
            r#"package p; public class B extends H implements I { }
"#,
        ),
    ];
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; } void g(p.I i) { } void m(boolean f) { var x = f ? new p.A() : new p.B(); x.hi(); } }
"#,
        &[(1, 126, r#"x"#, r#"The type H & I is not visible"#)],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; } void g(p.I i) { } void m(boolean f) { var x = f ? new p.A() : new p.B(); x.i(); } }
"#,
        &[(1, 126, r#"x"#, r#"The type H & I is not visible"#)],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; } void g(p.I i) { } void m(boolean f) { var x = f ? new p.A() : new p.B(); int k = x.f; } }
"#,
        &[(1, 134, r#"x"#, r#"The type H & I is not visible"#)],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; } void g(p.I i) { } void m(boolean f) { var x = f ? new p.A() : new p.B(); (x).hi(); } }
"#,
        &[(1, 126, r#"(x)"#, r#"The type H & I is not visible"#)],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; } void g(p.I i) { } void m(boolean f) { var x = f ? new p.A() : new p.B(); ((p.A) x).hi(); } }
"#,
        &[],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; } void g(p.I i) { } void m(boolean f) { var x = f ? new p.A() : new p.B(); p.I i = x; Object o = x; } }
"#,
        &[],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; } void g(p.I i) { } void m(boolean f) { var x = f ? new p.A() : new p.B(); var y = x; Object o = y; } }
"#,
        &[],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; }  void m(boolean f) { var a = f ? new p.A[0] : new p.B[0]; int n = a.length;  } }
"#,
        &[(1, 119, r#"a"#, r#"The type H & I is not visible"#)],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; }  void m(boolean f) { var a = f ? new p.A[0] : new p.B[0]; a[0].hi(); } }
"#,
        &[(1, 111, r#"a[0]"#, r#"The type H & I is not visible"#)],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; }  void m(boolean f) { (f ? new p.A() : new p.B()).hi(); } }
"#,
        &[(
            1,
            74,
            r#"(f ? new p.A() : new p.B())"#,
            r#"The type H & I is not visible"#,
        )],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; }  void m(boolean f) { pick(new p.A(), new p.B()).hi(); } }
"#,
        &[(
            1,
            74,
            r#"pick(new p.A(), new p.B())"#,
            r#"The type H & I is not visible"#,
        )],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; }  void m(boolean f) { java.util.List.of(new p.A(), new p.B()).get(0).i(); } }
"#,
        &[(
            1,
            74,
            r#"java.util.List.of(new p.A(), new p.B()).get(0)"#,
            r#"The type H & I is not visible"#,
        )],
    );
    exact_in(
        &types,
        "25",
        r#"class X { static <T> T pick(T a, T b) { return a; } void g(p.I i) { } void m(boolean f) { var x = f ? new p.A() : new p.B(); Runnable r = x::one; } }
"#,
        &[(
            1,
            139,
            r#"x::one"#,
            r#"The type H & I does not define one() that is applicable here"#,
        )],
    );
}

#[test]
fn constructor_references_of_obscured_types_like_ecj() {
    exact(
        "25",
        r#"import java.util.function.*; class C { static class S { S() { } } int S; Supplier<Object> a = S::new; static Supplier<Object> b = S::new; Supplier<Object> c = C.S::new; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; class C { static class S { static class T { } } String S; Supplier<Object> a = S.T::new; void m(int S) { Supplier<Object> c = S.T::new; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; class C { class I { } int I; Supplier<I> a = I::new; Supplier<Object> b = this.I::new; }
"#,
        &[(
            1,
            112,
            r#"new"#,
            r#"Syntax error on token "new", Identifier expected"#,
        )],
    );
}

#[test]
fn constructor_references_of_types_obscured_by_captures_like_ecj() {
    exact(
        "25",
        r#"import java.util.function.*;
class T { static class H{ static class W<X>{ X x; W(X x){this.x=x;} } }
public static void main(String[] a){ int H=1; Function<String,H.W<String>> f=H.W::new; System.out.println(f.apply("k").x); Supplier<Object> u; { int java=3; u=java.util.ArrayList::new; } System.out.println(u.get()); p(H.W::new); new Object(){ int q=H; Object m(){ Function<String,Object> g=H.W::new; return g.apply(""); } }.m(); } static void p(Function<String,Object> f){System.out.println(f.apply("4")!=null);} static void p(Runnable f){} }
"#,
        &[],
    );
}

#[test]
fn references_to_methods_of_intersections_like_ecj() {
    exact(
        "25",
        r#"import java.util.function.*; interface I { static void o(int i) { } static int p() { return 1; } } interface J { void o(int i); int p(); } class C { <T extends I & J> void b(T t) { IntConsumer q = t::o; IntSupplier s = t::p; r(t::o); } static void r(IntConsumer c) { } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; interface I { static void o(int i) { } static int p() { return 1; } } interface J { void o(int i); int p(); } class C { <T extends J & I> void b(T t) { IntConsumer q = t::o; ToIntFunction<T> f = T::p; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*; interface I { static void o(int i) { } static int p() { return 1; } } interface J { void o(int i); int p(); } class C { <T extends I & J> void b(T t) { var x = (I & J) t; IntConsumer q = x::o; IntConsumer z = ((I & J) t)::o; } }
"#,
        &[],
    );
}

#[test]
fn annotated_type_parameters_before_14_like_ecj() {
    exact(
        "8",
        r#"import java.lang.annotation.*; @interface A { } class C<@A T> { <@A U> void m() { } }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.lang.annotation.*; @Target(ElementType.TYPE) @interface A { } class C<@A T> { }
"#,
        &[(
            1,
            83,
            r#"@A"#,
            r#"The annotation @A is disallowed for this location"#,
        )],
    );
    exact(
        "8",
        r#"import java.lang.annotation.*; @interface A { } class C<T> { C<@A String> c; <U> void m() { Object o = (@A String) null; } }
"#,
        &[
            (
                1,
                64,
                r#"@A"#,
                r#"Annotation types that do not specify explicit target element types cannot be applied here"#,
            ),
            (
                1,
                105,
                r#"@A"#,
                r#"Annotation types that do not specify explicit target element types cannot be applied here"#,
            ),
        ],
    );
}

#[test]
fn most_specific_varargs_like_ecj() {
    exact(
        "25",
        r#"class C { void m(Object o, String... s) { } void m(Integer a, int... s) { } void x() { m(1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { void m(Object o, String... s) { } void m(Integer a, int... s) { } void m(String a, String b) { } void x() { m(1); m("a"); m("a", "b", "c"); m(1, 2); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { void m(Object... s) { } void m(int... s) { } void x() { m(); m(1); } }
"#,
        &[
            (
                1,
                67,
                r#"m"#,
                r#"The method m(Object[]) is ambiguous for the type C"#,
            ),
            (
                1,
                72,
                r#"m"#,
                r#"The method m(Object[]) is ambiguous for the type C"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class C { void m(String... s) { } void m(Integer... s) { } void x() { m(); } }
"#,
        &[(
            1,
            71,
            r#"m"#,
            r#"The method m(String[]) is ambiguous for the type C"#,
        )],
    );
    exact(
        "25",
        r#"class C { void m(int a, String... s) { } void m(long a, int... s) { } void x() { m(1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { void m(int a, Object... s) { } void m(int a, int... s) { } void x() { m(1); m(1, 2); } }
"#,
        &[
            (
                1,
                81,
                r#"m"#,
                r#"The method m(int, Object[]) is ambiguous for the type C"#,
            ),
            (
                1,
                87,
                r#"m"#,
                r#"The method m(int, Object[]) is ambiguous for the type C"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class C { void m(int a, String... s) { } void m(int a, Integer... s) { } void x() { m(1); } }
"#,
        &[(
            1,
            85,
            r#"m"#,
            r#"The method m(int, String[]) is ambiguous for the type C"#,
        )],
    );
    exact(
        "25",
        r#"class C { void m(Object a, Number... s) { } void m(String a, Object... s) { } void x() { m("a"); } }
"#,
        &[(
            1,
            90,
            r#"m"#,
            r#"The method m(Object, Number[]) is ambiguous for the type C"#,
        )],
    );
    exact(
        "25",
        r#"class C { void m(Object a, String... s) { } void m(String a, Object... s) { } void m(String a, Integer... s) { } void x() { m("a"); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { void m(int a, byte... s) { } void m(int a, long... s) { } void m(char a, int... s) { } void x() { m(1); m('c'); } }
"#,
        &[(
            1,
            115,
            r#"m"#,
            r#"The method m(int, byte[]) is ambiguous for the type C"#,
        )],
    );
}

#[test]
fn outer_locals_from_static_contexts_like_ecj() {
    exact(
        "25",
        r#"class T { static int m() { final int p = 1; record R(int k) { int z() { return p; } } return 1; } }
"#,
        &[(
            1,
            80,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { final int p; p = 1; record R(int k) { java.util.function.IntSupplier z() { return () -> p; } } return 1; } }
"#,
        &[(
            1,
            116,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { int p = 1; record R(int k) { class I { int y() { return p; } } } return 1; } }
"#,
        &[(
            1,
            84,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { final int p = 1; record R(int k) { int z(int d) { return switch (d) { case p -> 1; default -> 2; }; } } return 1; } }
"#,
        &[(
            1,
            103,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { final int p = 1; enum R { X; int z() { return p; } } return 1; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class T { static int m() { final int p; p = 1; enum R { X; int z() { return p; } } return 1; } }
"#,
        &[(
            1,
            77,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { int p = 1; enum R { X; Object z() { return new Object() { int y() { return p; } }; } } return 1; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class T { static int m() { int p = 1; enum R { X; int z(int d) { return switch (d) { case p -> 1; default -> 2; }; } } return 1; } }
"#,
        &[
            (
                1,
                91,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
            (
                1,
                91,
                r#"p"#,
                r#"case expressions must be constant expressions"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class T { static int m() { int p = 1; interface R { default int z() { return p; } } return 1; } }
"#,
        &[(
            1,
            78,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { int p = 1; interface R { class I { int y() { return p; } } } return 1; } }
"#,
        &[(
            1,
            80,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { int p = 1; class R { static int z() { return p; } } return 1; } }
"#,
        &[(
            1,
            73,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { final int p = 1; class R { static int F = p; } return 1; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class T { static int m() { final int p; p = 1; class R { static int F = p; } return 1; } }
"#,
        &[(
            1,
            73,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { int p = 1; class R { java.util.function.IntSupplier z() { return () -> p; } } return 1; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class T { static int m() { int p = 1; class R { static void z() { p = 3; } } return 1; } }
"#,
        &[(
            1,
            67,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m() { int p = 1; class R { static Object z() { return new Object() { int y() { return p; } }; } } return 1; } }
"#,
        &[(
            1,
            76,
            r#"new Object() { int y() { return p; } }"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { static int m(int p) { record R(int k) { int z() { return p; } } return 1; } }
"#,
        &[(
            1,
            68,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { int m() { int p = 1; record R(int k) { R { int q = p; } R() { this(p); } } return 1; } }
"#,
        &[
            (
                1,
                62,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
            (
                1,
                78,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class T { int m() { for (int p = 0; ; ) { enum E { A(p); E(int i) { } } } } void n(Object o) { if (o instanceof String s) { record R(int k) { int l() { return s.length(); } } } } }
"#,
        &[
            (
                1,
                54,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
            (
                1,
                160,
                r#"s"#,
                r#"Cannot make a static reference to the non-static variable s"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class T { int m() { int p = 1; Runnable r = () -> { record R(int k) { int z() { return p; } } }; return 1; } }
"#,
        &[(
            1,
            88,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { int m() { record R(int k) { int z() { int p = 1; class I { int y() { return p + k; } } return new I().y(); } } return 1; } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"class T { int m() { int p = 1; record R(int k) { int z() { return p.x + q; } } return 1; } }
"#,
        false,
    );
    exact(
        "25",
        r#"class T { int m() { int p = 1; record R(int k) { @SuppressWarnings("" + p) int z() { return 1; } } return 1; } }
"#,
        &[(
            1,
            73,
            r#"p"#,
            r#"Cannot make a static reference to the non-static variable p"#,
        )],
    );
    exact(
        "25",
        r#"class T { int m() { final String p = "a"; record R(int k) { boolean z(String s) { switch (s) { case p: return true; } return s.equals(p); } } return 1; } }
"#,
        &[
            (
                1,
                101,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
            (
                1,
                135,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class T { <X> int m(int p) { Object o = new Object() { static int z() { return p; } static class Q { int k() { return p; } } int y = p; }; return 1; } }
"#,
        &[
            (
                1,
                80,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
            (
                1,
                119,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class T { static int m(int p) { class A { int a() { return p; } static class B { int b() { return p; } } class C { int c() { return p; } } record D(int d) { class E { int e() { return p; } } } } return 1; } }
"#,
        &[
            (
                1,
                99,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
            (
                1,
                185,
                r#"p"#,
                r#"Cannot make a static reference to the non-static variable p"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class T { static <X> void m(X x) { enum E { A { Object z() { X q; return x; } } } } }
"#,
        &[
            (
                1,
                62,
                r#"X"#,
                r#"Cannot make a static reference to the non-static type X"#,
            ),
            (
                1,
                74,
                r#"x"#,
                r#"Cannot make a static reference to the non-static variable x"#,
            ),
        ],
    );
}

#[test]
fn type_variables_from_static_contexts_like_ecj() {
    exact(
        "25",
        r#"class T { static <X> int m() { record R(int k) { X z() { return null; } } return 1; } }
"#,
        &[(
            1,
            50,
            r#"X"#,
            r#"Cannot make a static reference to the non-static type X"#,
        )],
    );
    exact(
        "25",
        r#"class T { static <X> int m() { enum R { A; X z() { return null; } } return 1; } }
"#,
        &[(
            1,
            44,
            r#"X"#,
            r#"Cannot make a static reference to the non-static type X"#,
        )],
    );
    exact(
        "25",
        r#"class T { static <X> int m() { interface R { X z(); } return 1; } }
"#,
        &[(
            1,
            46,
            r#"X"#,
            r#"Cannot make a static reference to the non-static type X"#,
        )],
    );
    exact(
        "25",
        r#"class T { static <X> int m() { class R { static X z() { return null; } X y; static X f; static { X q = null; } } return 1; } }
"#,
        &[
            (
                1,
                49,
                r#"X"#,
                r#"Cannot make a static reference to the non-static type X"#,
            ),
            (
                1,
                84,
                r#"X"#,
                r#"Cannot make a static reference to the non-static type X"#,
            ),
            (
                1,
                98,
                r#"X"#,
                r#"Cannot make a static reference to the non-static type X"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class T { static <X> int m(X p) { class R { X y = p; Object z() { return new Object() { X k = p; }; } } return 1; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class T { static <X> int m() { record R(X x) { } return 1; } }
"#,
        &[(
            1,
            41,
            r#"X"#,
            r#"Cannot make a static reference to the non-static type X"#,
        )],
    );
    exact(
        "25",
        r#"class T { <X> int m() { record R(int x) { Object z() { return new Object() { X k; }; } } return 1; } }
"#,
        &[(
            1,
            78,
            r#"X"#,
            r#"Cannot make a static reference to the non-static type X"#,
        )],
    );
    exact(
        "25",
        r#"class T { <X> int m() { interface I<Y> { } record R(int x) implements I<X> { } return 1; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class T { <X> int m() { class A { static class B { X x; } } return 1; } }
"#,
        &[(
            1,
            52,
            r#"X"#,
            r#"Cannot make a static reference to the non-static type X"#,
        )],
    );
    exact(
        "25",
        r#"class T { <X> int m() { Object o = new Object() { static X z() { return null; } X y; }; return 1; } }
"#,
        &[],
    );
}

#[test]
fn switch_labels_and_intersections_like_ecj() {
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(pick(a,b)) { case A.P -> 1; case A.Q -> 2; case B.R -> 3; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(pick(a,b)) { case A x -> 1; case B x -> 2; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(pick(a,b)) { case A.P, A.Q -> 1; case B x -> 2; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(pick(c,d)) { case C x -> 1; case D x -> 2; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { var v=pick(c,d); return switch(v) { case C() -> 1; case D() -> 2; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { S s=a; return switch(s) { case A.P -> 1; case A.Q -> 2; case B.R -> 3; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { switch(pick(a,b)) { case A.P: return 1; case A.Q: return 2; case B.R: return 3; } } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { switch(pick(a,b)) { case A x: return 1; case B x: return 2; } } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(pick(a,b)) { case S x -> 1; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(pick(a,b)) { case Enum<?> x -> 1; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(t) { case A x -> 1; case B x -> 2; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(t) { case A.P -> 1; case A.Q -> 2; case B.R -> 3; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(u) { case C x -> 1; case D x -> 2; }; } }
"#,
        false,
    );
    verdict(
        "25",
        r#"class C { sealed interface S permits A, B {} enum A implements S { P, Q } enum B implements S { R } sealed interface U permits C, D {} record C() implements S1, U {} record D() implements S1, U {} interface S1 {} static <T> T pick(T a, T b) { return a; }  <T extends Enum<?> & S, V extends S1 & U> int u(A a, B b, C c, D d, T t, V u) { return switch(pick(a,b)) { case A.P -> 1; case A.Q -> 2; case B x -> 3; }; } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { List<? super String> l=null; switch(l.get(0)) { case CS -> {} default -> {} } } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { List<? super String> l=null; switch(l.get(0)) { case "a" -> {} default -> {} } } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { Object o=1; switch(o) { case CS -> {} default -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { List<? super String> l=null; switch(l.get(0)) { case String s -> {} default -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { case null, default -> {} case Loc.LA -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { case null, default -> {} case CS -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { case null, default -> {} case "a" -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { case null, default: break; case Loc.LA: } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { Integer o=1; switch(o) { case null, default -> {} case Loc.LI -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { Integer o=1; switch(o) { case null, default -> {} case 1 -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { E o=E.LB; switch(o) { case null, default -> {} case LB -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { E o=E.LB; switch(o) { case null, default -> {} case E.LB -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { CharSequence o=""; switch(o) { case null, default -> {} case CS -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { Object o=""; switch(o) { case null, default -> {} case E.LB -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { default -> {} case Loc.LA -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { case Loc.LA -> {} case null, default -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; int k=switch(o) { case null, default -> 1; case Loc.LA -> 2; }; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { case null, default -> {} case zz.LA -> {} } } }
"#,
        &[(2, 196, r#"zz"#, r#"zz cannot be resolved to a variable"#)],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { case null, default -> {} case (Loc.LA) -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { case null, default -> {} case Loc.LA+"b" -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { String o=""; switch(o) { case null -> {} default -> {} case Loc.LA -> {} } } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { List<? super Integer> l=null; switch(l.get(0)) { case 1 -> {} default -> {} } } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { List<? super E> l=null; switch(l.get(0)) { case E.LB -> {} default -> {} } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { List<? super CharSequence> l=null; switch(l.get(0)) { case CS -> {} default -> {} } } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { List<? extends CharSequence> l=null; switch(l.get(0)) { case CS -> {} default -> {} } } }
"#,
        false,
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { static final String CS="a"; static class Loc { static final String LA="a"; static final int LI=1; } enum E { LB, LC }  void u() { List<? extends String> l=null; switch(l.get(0)) { case CS -> {} default -> {} } } }
"#,
        false,
    );
}

#[test]
fn varargs_of_generic_methods_like_ecj() {
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { f(2L); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { f(2); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { f(2,3); } }
"#,
        &[(
            1,
            229,
            r#"f"#,
            r#"The method f(Integer[]) is ambiguous for the type C"#,
        )],
    );
    verdict(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { f(2L,3); } }
"#,
        false,
    );
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { g(2L); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { g(2L,""); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { h(2L); } }
"#,
        &[(
            1,
            229,
            r#"h"#,
            r#"The method h(Long, Long[]) is ambiguous for the type C"#,
        )],
    );
    verdict(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { h(2L,1); } }
"#,
        false,
    );
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { f(""); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { f(); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { f(new Integer[0]); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { static <X> void f(X... x) {} static void f(Number n, int... i) {} static <X> void g(X... x) {} static void g(Number n, Object... i) {} static <X> void h(X x, X... y) {} static void h(Number n, int... i) {}  void u() { f((Number)null); } }
"#,
        &[],
    );
}

#[test]
fn underscore_labels_and_var_types_like_ecj() {
    exact(
        "8",
        r#"class C { void m(){ _:for(;;){ break _; } } }
"#,
        &[],
    );
    exact(
        "8",
        r#"class C { void m(){ _:for(;;){ continue _; } } }
"#,
        &[],
    );
    exact(
        "8",
        r#"class C { void m(){ _:{ break _; } } }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C {  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { BiFunction<Integer, Integer, Integer> a = (var x, var y) -> x + y; } }
"#,
        &[
            (2, 131, r#"var"#, r#"var cannot be resolved to a type"#),
            (2, 138, r#"var"#, r#"var cannot be resolved to a type"#),
        ],
    );
    exact(
        "8",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C {  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { Function<Integer, Integer> d = (var x) -> x; } }
"#,
        &[(2, 120, r#"var"#, r#"var cannot be resolved to a type"#)],
    );
    exact(
        "8",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C {  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { Function<Integer[], Integer> d = (var x[]) -> 1; } }
"#,
        &[(2, 122, r#"var"#, r#"var cannot be resolved to a type"#)],
    );
    exact(
        "8",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C {  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { Function<Integer[], Integer> d = (var... x) -> 1; } }
"#,
        &[(2, 122, r#"var"#, r#"var cannot be resolved to a type"#)],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} Function<L,Integer> f = (var x) -> x.z; }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} BiFunction<L,L,Integer> f = (var x, L y) -> x.z; }
"#,
        &[(
            2,
            90,
            r#"x"#,
            r#"'var' cannot be mixed with non-var parameters"#,
        )],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} BiFunction<L,L,Integer> f = (var x, var y) -> x.z + y.z; }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} BiFunction<L,L,Integer> f = (L x, var y) -> x.z; }
"#,
        &[(
            2,
            95,
            r#"y"#,
            r#"'var' cannot be mixed with non-var parameters"#,
        )],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } BiFunction<L,L,Integer> f = (var x, L y) -> x.z; }
"#,
        &[
            (2, 66, r#"var"#, r#"var cannot be resolved to a type"#),
            (
                2,
                70,
                r#"x"#,
                r#"'var' cannot be mixed with non-var parameters"#,
            ),
        ],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } Function<L,Integer> f = (var x) -> x.z; }
"#,
        &[(2, 62, r#"var"#, r#"var cannot be resolved to a type"#)],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var { int k; } Function<var,Integer> f = (var x) -> x.k; }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} Function<L[],Integer> f = (var... x) -> 1; }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} Function<L[],Integer> f = (var x[]) -> 1; }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} Function<L,Integer> f = (final var x) -> x.z; }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} static <A> void g(A a, Function<A,Integer> f) {} void m() { g(new L(), (var x) -> x.z); } }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} Runnable r = () -> { var v = new var(); }; }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} static void g(Function<L,Integer> f) {} static void g(Runnable r) {} void m() { g((var x) -> x.z); } }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} Function<L,Integer> f = (var x) -> x.q; }
"#,
        &[(2, 94, r#"q"#, r#"q cannot be resolved or is not a field"#)],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } void m() { Function<L,Integer> f = (var x) -> x.z; Function<L,Integer> g = (var x) -> { return x.z; }; } }
"#,
        &[
            (2, 73, r#"var"#, r#"var cannot be resolved to a type"#),
            (2, 113, r#"var"#, r#"var cannot be resolved to a type"#),
        ],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } <var> Function<L,Integer> m() { return (var x) -> x.z; } }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} Object o = (Function<L,Integer>) (var x) -> x.z; }
"#,
        &[],
    );
    exact(
        "8",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} static <A,B> B g(Function<A,B> f, A a) { return null; } void m() { int i = g((var x) -> x.z, new L()); } }
"#,
        &[],
    );
    exact(
        "9",
        r#"class C { void m(){ _:for(;;){ break _; } } }
"#,
        &[
            (
                1,
                21,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
            (
                1,
                38,
                r#"_"#,
                r#"'_' is a keyword from source level 9 onwards, cannot be used as identifier"#,
            ),
        ],
    );
    exact(
        "9",
        r#"class C { static class var{ int k=2;} void m(){ var[] x=null; } }
"#,
        &[],
    );
    exact(
        "9",
        r#"class C { static class var{ int k=2;} void m(){ var[] x=new var[]{new var()}; } }
"#,
        &[],
    );
    exact(
        "9",
        r#"class C { static class var{} void m(){ var y[]={new var()}; } }
"#,
        &[],
    );
    exact(
        "9",
        r#"class C { static class var{} void m(var[] z){ for(var[] q:new var[][]{z}) {} } }
"#,
        &[],
    );
    exact(
        "9",
        r#"class C { static class var{} var[] m(var... q){return q;} }
"#,
        &[],
    );
    exact(
        "9",
        r#"class C { static class var{} var f; var[] g; }
"#,
        &[],
    );
    exact(
        "9",
        r#"class C { static class var{} void m(){ for(var[] q=null;;) {} } }
"#,
        &[],
    );
    exact(
        "9",
        r#"class C { static class var{} void m(){ var x[][]=null; var[] y[]=null; } }
"#,
        &[],
    );
    exact(
        "9",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} Function<L,Integer> f = (var x) -> x.z; }
"#,
        &[],
    );
    exact(
        "9",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} BiFunction<L,L,Integer> f = (var x, L y) -> x.z; }
"#,
        &[(
            2,
            90,
            r#"x"#,
            r#"'var' cannot be mixed with non-var parameters"#,
        )],
    );
    exact(
        "9",
        r#"import java.util.function.*;
class C { static class L { int z; } Function<L,Integer> f = (var x) -> x.z; }
"#,
        &[(2, 62, r#"var"#, r#"var cannot be resolved to a type"#)],
    );
    verdict(
        "25",
        r#"class C { void m(){ _:for(;;){ break _; } } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} Function<L,Integer> f = (var x) -> x.z; }
"#,
        &[(2, 50, r#"var"#, r#"'var' is not a valid type name"#)],
    );
    exact(
        "25",
        r#"import java.util.function.*;
class C { static class L { int z; } static class var {} BiFunction<L,L,Integer> f = (var x, L y) -> x.z; }
"#,
        &[
            (2, 50, r#"var"#, r#"'var' is not a valid type name"#),
            (
                2,
                90,
                r#"x"#,
                r#"'var' cannot be mixed with non-var parameters"#,
            ),
        ],
    );
}

#[test]
fn ill_formed_lambda_targets_like_ecj() {
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 F<?, ?> f = (Number n, List<Number> l) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 F<? extends Integer, ?> f2 = (Integer n, List<Integer> l) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 G<?> g = (String s) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 G<? super String> g2 = (String s) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 H<?, ?> h = (Object o) -> null; }
"#,
        &[(
            3,
            13,
            r#"(Object o) -> null"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 H<? super String, ? extends String> h2 = (String s) -> s; }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 K<?> k = (Object[] t, List<? super Object> l) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 K<? extends String> k2 = (String[] t, List<? super String> l) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 N<?> n = (String s) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 N<? extends Number> n2 = (String s) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 N<? super Integer> n3 = (String s) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 Q<?> q = (Number n) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 Q<?> q2 = (Integer n) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 Q<?> q3 = (String n) -> {}; }
"#,
        &[(
            3,
            11,
            r#"(String n) ->"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 Q<?> q4 = (Object n) -> {}; }
"#,
        &[(
            3,
            11,
            r#"(Object n) ->"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 Q<? extends Integer> q5 = (Number n) -> {}; }
"#,
        &[(
            3,
            27,
            r#"(Number n) -> {}"#,
            r#"Type mismatch: cannot convert from C.Q<Number> to C.Q<? extends Integer>"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 Q<? super Integer> q6 = (Number n) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 Q<? extends Comparable<?>> q7 = (Integer n) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 S<?> s = () -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 G<?> g3 = (Integer s) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 G<? extends Integer> g4 = (Integer s) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 G<?> g5 = (Object s) -> {}; }
"#,
        &[(
            3,
            11,
            r#"(Object s) ->"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 G<?> g6 = s -> {}; }
"#,
        &[(
            3,
            11,
            r#"s ->"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 F<?, ?> f3 = (a, b) -> {}; }
"#,
        &[(
            3,
            14,
            r#"(a, b) ->"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 F<? extends Integer, ?> f4 = (Integer n, List<? extends Integer> l) -> {}; }
"#,
        &[(
            3,
            30,
            r#"(Integer n, List<? extends Integer> l) ->"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 F<Integer, ?> f5 = (Integer n, List<Integer> l) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 F<Integer, ? extends ArrayList<Integer>> f6 = (Integer n, ArrayList<Integer> l) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 F<?, ? extends ArrayList<Integer>> f7 = (Integer n, ArrayList<Integer> l) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 F<?, ? extends ArrayList<Integer>> f8 = (Number n, ArrayList<Integer> l) -> {}; }
"#,
        &[(
            3,
            41,
            r#"(Number n, ArrayList<Integer> l) ->"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 H<? extends Number, ?> h3 = (Number o) -> null; }
"#,
        &[(
            3,
            29,
            r#"(Number o) -> null"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 H<?, ? extends Integer> h4 = (Integer o) -> null; }
"#,
        &[
            (
                3,
                6,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <B extends A> of the type C.H<A,B>"#,
            ),
            (
                3,
                30,
                r#"(Integer o) -> null"#,
                r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { interface F<A extends Number, B extends List<A>> { void m(A a, B b); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface K<T> { void m(T[] t, List<? super T> l); } interface N<T> { void m(String s); } interface Q<A extends Number> { void m(A a); } interface S<A extends Number> { void m(); }
 H<?, ? extends Integer> h5 = (Object o) -> null; }
"#,
        &[
            (
                3,
                6,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <B extends A> of the type C.H<A,B>"#,
            ),
            (
                3,
                30,
                r#"(Object o) -> null"#,
                r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 G<?> g = C::t; }
"#,
        &[(
            3,
            10,
            r#"C::t"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 G<? extends Integer> g = C::t; }
"#,
        &[(
            3,
            26,
            r#"C::t"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 G<? extends Integer> g = x -> {}; }
"#,
        &[(
            3,
            26,
            r#"x ->"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 G<? super String> g = x -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 A1<?> a = x -> {}; }
"#,
        &[(
            3,
            11,
            r#"x ->"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 A1<?> a = (Integer x) -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 P<? extends ArrayList<String>> p = x -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 W<String, ? extends List<String>> w = () -> null; }
"#,
        &[(
            3,
            39,
            r#"() -> null"#,
            r#"The target type of this expression is not a well formed parameterized type due to bound(s) mismatch"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 Object o = (Runnable & java.io.Serializable) () -> {}; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { interface A1<A extends Number & Comparable<?>> { void m(A a); } interface G<A extends Comparable<A>> { void m(A a); } interface H<A, B extends A> { B m(A a); } interface P<A extends List<?>> { void m(A a); } interface Q<A extends Number> { void m(A a); } interface E<T extends Enum<T>> { T m(); } interface W<X, T extends Collection<X>> { T m(); } static void t(Object o) {} static <T extends Comparable<T>> void u(G<? super T> g, T t) {} static <T> void v(H<? super T, ? extends T> g, T t) {}
 Function<?, ? extends Number> f = x -> 1; Supplier<? extends List<?>> s = ArrayList::new; Comparator<? super String> c = Comparator.naturalOrder(); Comparator<? super String> d = String::compareTo; }
"#,
        &[],
    );
}

#[test]
fn explicit_lambdas_sharing_a_wildcard_like_ecj() {
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Integer x = g1(List.of("a"), (Object s) -> 1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g1(List.of("a"), (Object s) -> 1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Integer x = g1(ls, (Object s) -> 1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Integer x = g2("a", (Object s) -> 1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g2("a", (Object s) -> 1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g3("a", (Object s) -> {}); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g4(List.of("a"), (Object s) -> {}); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g5("a", (Object s) -> 1); } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g6("a", (String s) -> true, (Object s) -> true); } }
"#,
        false,
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g7("a", (String s) -> 1, (Object s) -> 1); } }
"#,
        false,
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g8(ls, (String s) -> 1, (Object s) -> 1); } }
"#,
        false,
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Map<Integer, Integer> m = g8(ls, (String s) -> 1, (Object s) -> 1); } }
"#,
        false,
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Map<Integer, Integer> m = g8(List.of("a"), (String s) -> 1, (Object s) -> 1); } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Map<Integer, Integer> m = g8(List.of("a"), (String s) -> 1, (String s) -> 1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Map<Integer, Integer> m = g8(List.of("a"), (Object s) -> 1, (Object s) -> 1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Integer x = g1(List.of("a"), (String s) -> 1); } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g8(List.of("a"), (String s) -> 1, (Object s) -> 1); } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { g6("a", (Object s) -> true, (Object s) -> true); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Map<Integer, Integer> m = g8(List.of("a"), s -> 1, (Object s) -> 1); } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Map<Integer, Integer> m = g8(new ArrayList<>(ls), (String s) -> 1, (Object s) -> 1); } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { ls.stream().filter((Object o) -> true).map((CharSequence o) -> 1).sorted(Comparator.comparing((Object o) -> 1)); } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Object m = ls.stream().collect(java.util.stream.Collectors.toMap((String s) -> 1, (Object s) -> 2)); } }
"#,
        false,
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Map<Integer,Integer> m = ls.stream().collect(java.util.stream.Collectors.toMap((String s) -> 1, (Object s) -> 2)); } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T, K> K g1(List<T> l, Function<? super T, ? extends K> k) { return null; } static <T, K> K g2(T l, Function<? super T, ? extends K> k) { return null; } static <T> void g3(T l, Consumer<? super T> k) { } static <T> void g4(List<T> l, Consumer<? super T> k) { } static <T,K> void g5(T l, Function<? super T, K> k) { } static <T> void g6(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T, K, V> void g7(T l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { } static <T, K, V> Map<K, V> g8(List<T> l, Function<? super T, ? extends K> k, Function<? super T, ? extends V> v) { return null; } List<String> ls; void u() { Map<Integer,List<String>> m = ls.stream().collect(java.util.stream.Collectors.groupingBy((Object s) -> 1)); } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { a("a", (Object s) -> true, (String s) -> true); } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { c("a", (String s) -> true, (Object s) -> 1); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { d("a", (String s) -> true, (Object s) -> true); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { e((String s) -> true, (Object s) -> true); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { f((String s) -> true, (Object s) -> true); } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { g((String s) -> true, 1, (Object s) -> true, "a"); } }
"#,
        false,
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { h("a", (String s) -> true, (Object s) -> true); } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { k("a", (Object s) -> true, (String s) -> true); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { a("a", (Object s) -> true, n((String s) -> true)); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { o("a", (String s) -> s, (Object s) -> "b"); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { q("a", (String s) -> true, (Object s) -> true); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { r("a", (String s) -> (Object z) -> true); } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { s("a", (String s, Object x) -> 1, (Object s, Integer x) -> 2, 3); } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { s("a", (Object s, Object x) -> 1, (Object s, Object x) -> 2, 3); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { a("a", s -> true, (Object s) -> true); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { a("a", (Object s) -> true, String::isEmpty); } }
"#,
        &[],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { s("a", (String s, Object x) -> 1, (Object s, Object x) -> 2, 3); } }
"#,
        false,
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <T> void a(T t, Predicate<? super T> a, Predicate<? super T> b) {} static <T> void c(T t, Predicate<? super T> a, Function<? super T, ?> b) {} static <T> void d(T t, U<? super T> a, Predicate<? super T> b) {} static <T,V> void e(Predicate<? super T> a, Predicate<? super V> b) {} static <T,V> void f(Predicate<T> a, Predicate<V> b) {} static <T> void g(Predicate<? super T> a, int i, Predicate<? super T> b, T t) {} static <T> void h(T t, Predicate<? super T>... p) {} static <T> void k(T t, Predicate<? super T> a, Predicate<T> b) {} static <T> Predicate<T> n(Predicate<? super T> p) { return null; } static <T> void o(T t, UnaryOperator<T> a, Function<? super T, ? extends T> b) {} interface U<T> { boolean t(T t); } static <T> void q(T t, Predicate<? super String> a, Predicate<? super T> b) {} static <T> void r(T t, Function<? super T, ? extends Predicate<? super T>> a) {} static <T, X, Y> void s(T t, BiFunction<? super T, ? super X, ? extends Y> a, BiFunction<? super T, ? super X, ? extends Y> b, X x) {} void u() { a(List.of("a"), (Collection<String> s) -> true, (List<String> s) -> true); } }
"#,
        false,
    );
}

#[test]
fn annotations_of_local_variables_like_ecj() {
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { for (@T var s : List.of(1)) {} } }
"#,
        &[(
            2,
            254,
            r#"@T"#,
            r#"The annotation @C.T is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { if (new Object() instanceof @T @L ArrayList<?> a) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { @T var x=1; } }
"#,
        &[(
            2,
            249,
            r#"@T"#,
            r#"The annotation @C.T is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { try (@T var i = new java.io.StringReader("")) {} } }
"#,
        &[(
            2,
            254,
            r#"@T"#,
            r#"The annotation @C.T is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { Consumer<String> c=(@T var s)->{}; } }
"#,
        &[(
            2,
            269,
            r#"@T"#,
            r#"The annotation @C.T is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { if (new Object() instanceof @L String a) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { if (new Object() instanceof @P String a) {} } }
"#,
        &[(
            2,
            277,
            r#"@P"#,
            r#"The annotation @C.P is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { for (@T String s : List.of("")) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { if (new Object() instanceof @A String a) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { for (@T var i=0;;) {} } }
"#,
        &[(
            2,
            254,
            r#"@T"#,
            r#"The annotation @C.T is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { record R(Object o){} if (new Object() instanceof R(@T var q)) {} } }
"#,
        &[
            (
                2,
                300,
                r#"@T"#,
                r#"The annotation @C.T is disallowed for this location"#,
            ),
            (2, 307, r#"q"#, r#"Duplicate local variable q"#),
        ],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { record R(Object o){} if (new Object() instanceof R(@P var q)) {} } }
"#,
        &[
            (
                2,
                300,
                r#"@P"#,
                r#"The annotation @C.P is disallowed for this location"#,
            ),
            (2, 307, r#"q"#, r#"Duplicate local variable q"#),
        ],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { if (new Object() instanceof @T String a) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { @T java.lang.String s; } }
"#,
        &[(
            2,
            249,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { @T int[] s; @T List<String> t; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { @P String s; } }
"#,
        &[(
            2,
            249,
            r#"@P"#,
            r#"The annotation @C.P is disallowed for this location"#,
        )],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { final @T var x=1, y; } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { try {} catch (@L RuntimeException e) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { try {} catch (@P RuntimeException e) {} } }
"#,
        &[(
            2,
            263,
            r#"@P"#,
            r#"The annotation @C.P is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { for (@P String s : List.of("")) {} } }
"#,
        &[(
            2,
            254,
            r#"@P"#,
            r#"The annotation @C.P is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { @T java.lang.String a, b; } }
"#,
        &[(
            2,
            454,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { @T @T2 java.lang.String a; } }
"#,
        &[
            (
                2,
                454,
                r#"@T"#,
                r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
            ),
            (
                2,
                457,
                r#"@T2"#,
                r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { @TL java.lang.String a; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { @TP java.lang.String a; } }
"#,
        &[(
            2,
            454,
            r#"@TP"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    verdict(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { @T java.util.Map.Entry<?, ?> a; } }
"#,
        false,
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { @T Map.Entry<?, ?> a; } }
"#,
        &[(
            2,
            454,
            r#"@T"#,
            r#"Type annotations are not allowed on type names used to access static members"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { @T java.lang.String[] a; } }
"#,
        &[(
            2,
            454,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { java.lang.@T String a; int @T [] b; } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { for (@T java.lang.String s : List.of("")) {} } }
"#,
        &[(
            2,
            459,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { try (@T java.io.StringReader r = null) {} } }
"#,
        &[(
            2,
            459,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { try {} catch (@T java.lang.RuntimeException e) {} } }
"#,
        &[(
            2,
            468,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { if (z instanceof @T java.lang.String s) {} } }
"#,
        &[(
            2,
            471,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { if (z instanceof R(@T java.lang.String s)) {} } }
"#,
        &[(
            2,
            473,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { Consumer<String> c = (@T java.lang.String s) -> {}; } }
"#,
        &[(
            2,
            476,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { for (@T java.lang.String s = ""; ; ) {} } }
"#,
        &[(
            2,
            459,
            r#"@T"#,
            r#"Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { if (z instanceof R(@T var q)) {} } }
"#,
        &[(
            2,
            473,
            r#"@T"#,
            r#"The annotation @C.T is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { if (z instanceof R(@P var q)) {} } }
"#,
        &[(
            2,
            473,
            r#"@P"#,
            r#"The annotation @C.P is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { if (z instanceof R(@L String q)) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { if (z instanceof R(@A var q)) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { switch (z) { case @P String s -> {} case @T Integer i -> {} case @L Long i -> {} default -> {} } } }
"#,
        &[(
            2,
            472,
            r#"@P"#,
            r#"The annotation @C.P is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { try {} catch (@TL IllegalStateException | IllegalArgumentException e) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { try {} catch (@N IllegalStateException e) {} } }
"#,
        &[(
            2,
            468,
            r#"@N"#,
            r#"The annotation @C.N is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { for (@N String s : List.of("")) {} } }
"#,
        &[(
            2,
            459,
            r#"@N"#,
            r#"The annotation @C.N is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { try (@P var i = new java.io.StringReader("")) {} } }
"#,
        &[(
            2,
            459,
            r#"@P"#,
            r#"The annotation @C.P is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { try (@TP var i = new java.io.StringReader("")) {} } }
"#,
        &[(
            2,
            459,
            r#"@TP"#,
            r#"The annotation @C.TP is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { for (@TP var s : List.of("")) {} } }
"#,
        &[(
            2,
            459,
            r#"@TP"#,
            r#"The annotation @C.TP is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { for (@A @TL var s : List.of("")) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { for (@SuppressWarnings("x") @Deprecated var s : List.of("")) {} } }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { if (z instanceof @Override String s) {} } }
"#,
        &[(
            2,
            471,
            r#"@Override"#,
            r#"The annotation @Override is disallowed for this location"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { if (z instanceof @Zork String s) {} } }
"#,
        &[(2, 472, r#"Zork"#, r#"Zork cannot be resolved to a type"#)],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class C { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.TYPE_USE) @interface T2 {} @Target(ElementType.PARAMETER) @interface P {} @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface TL {} @Target({}) @interface N {} @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface TP {} record R(Object o){}  void u(Object z) throws Exception { for (@Zork String s : List.of("")) {} } }
"#,
        &[(2, 460, r#"Zork"#, r#"Zork cannot be resolved to a type"#)],
    );
}

#[test]
fn method_type_variables_and_local_classes_like_ecj() {
    for (members, accepted) in [
        (
            "static <T> void m(T p) { Supplier<Object> s = () -> { class L { T t; } return new L(); }; }",
            false,
        ),
        (
            "<T> void m(T p) { Supplier<Object> s = () -> { class L { T t; } return new L(); }; }",
            true,
        ),
        ("static <T> void m(T p) { class L { T t; } }", true),
        (
            "static <T> void m(T p) { Supplier<Object> s = () -> new Object() { T t; }; }",
            true,
        ),
        (
            "<T> void m(T p) { class T { int own; } record R(T t) { } }",
            false,
        ),
        (
            "static <T> void m(T p) { class T { int own; } record R(T t) { } }",
            false,
        ),
        (
            "<T> void m() { class T { int loc; } class L extends T { } }",
            false,
        ),
        (
            "<T> void m() { class T { int loc; } { class L extends T { } } }",
            false,
        ),
        (
            "<T> void m() { { class T { int loc; } class L extends T { } } }",
            true,
        ),
        (
            "<T> void m() { class T { int loc; } record L<X extends T>(X x) { } }",
            true,
        ),
        (
            "<T> void m() { class T { int loc; } interface L extends Supplier<T> { } }",
            true,
        ),
        (
            "<T> void m() { class T { int loc; } class L implements Supplier<T> { public T get() { return null; } } }",
            true,
        ),
        (
            "<T> void m() { class T { int loc; } class T extends ArrayList<T> { T t; } }",
            true,
        ),
        (
            "<T> void m() { class T { int loc; } { class T extends ArrayList<T> { T t; } } }",
            true,
        ),
        (
            "<T> void m() { class T { int loc; } class T<X extends T<X>> { X x; } }",
            true,
        ),
        (
            "<T> void m() { { class T { int loc; } class T { } } }",
            false,
        ),
        ("void m() { class T { int loc; } class T { } }", false),
        (
            "void m() { class T { int loc; } class L extends T { } }",
            true,
        ),
        (
            "<T> void m() { class T { int loc; } T t = new T(); }",
            false,
        ),
        (
            "class In<T> { void m() { class T { int loc; } class L extends T { } } }",
            true,
        ),
    ] {
        let source =
            format!("import java.util.*; import java.util.function.*;\nclass C {{ {members} }}\n");
        verdict("25", &source, accepted);
    }
}

#[test]
fn null_and_constant_case_labels_like_ecj() {
    exact(
        "25",
        r#"class C {
enum E { A, B }
static final String CS = "x";
void m(String s, Integer i, E e, Object o) {
switch (s) { case "a", null -> { } default -> { } }
switch (s) { case null, "a" -> { } default -> { } }
switch (s) { case null, "a", CS -> { } default -> { } }
switch (s) { case "a", null, "b" -> { } default -> { } }
switch (s) { case "a", null: default: }
switch (i) { case 1, null -> { } default -> { } }
switch (e) { case A, null -> { } default -> { } }
switch (e) { case E.A, null, B -> { } default -> { } }
switch (s) { case null, null -> { } default -> { } }
switch (o) { case null, String t -> { } default -> { } }
switch (o) { case String t, null -> { } default -> { } }
switch (s) { case null, default, "a" -> { } }
}
}
"#,
        &[
            (
                5,
                24,
                r#"null"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                6,
                25,
                r#""a""#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                7,
                25,
                r#""a""#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                7,
                30,
                r#"CS"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                8,
                24,
                r#"null"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                8,
                30,
                r#""b""#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                9,
                24,
                r#"null"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                10,
                22,
                r#"null"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                11,
                22,
                r#"null"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                12,
                24,
                r#"null"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                12,
                30,
                r#"B"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (13, 25, r#"null"#, r#"Duplicate case"#),
            (
                14,
                25,
                r#"String t"#,
                r#"Cannot mix pattern with other case labels"#,
            ),
            (
                15,
                29,
                r#"null"#,
                r#"Cannot mix pattern with other case labels"#,
            ),
            (
                15,
                29,
                r#"null"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                16,
                34,
                r#""a""#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C {
static List<? super String> s(int i) { return null; }
void a(List<? super String> l) { switch (l.get(0)) { case "x": default: } }
void b(List<? super String> l) { switch (((l.get(0)))) { case "x": default: } }
void c() { switch (s(1).get(0)) { case "x": default: } }
void d(List<List<? super String>> l) { switch (l.get(0).get(0)) { case "x": default: } }
void e(List<? super String> l) { var v = l.get(0); switch (v) { case "x": default: } }
void f(List<? super String> l) { l.get(0); l.get(1); switch (l.get(0)) { case "x": case "y": default: } }
void g(List<?> l) { switch (l.get(l.size())) { case 1: default: } }
void i(Iterator<? extends Number>[] l) { switch (l[0].next()) { case 1: default: } }
}
"#,
        &[
            (
                4,
                59,
                r#""x""#,
                r#"Case constant of type String is incompatible with switch selector type capture#1-of ? super String"#,
            ),
            (
                5,
                63,
                r#""x""#,
                r#"Case constant of type String is incompatible with switch selector type capture#2-of ? super String"#,
            ),
            (
                6,
                40,
                r#""x""#,
                r#"Case constant of type String is incompatible with switch selector type capture#3-of ? super String"#,
            ),
            (
                7,
                72,
                r#""x""#,
                r#"Case constant of type String is incompatible with switch selector type capture#4-of ? super String"#,
            ),
            (
                8,
                70,
                r#""x""#,
                r#"Case constant of type String is incompatible with switch selector type Object"#,
            ),
            (
                9,
                79,
                r#""x""#,
                r#"Case constant of type String is incompatible with switch selector type capture#8-of ? super String"#,
            ),
            (
                9,
                89,
                r#""y""#,
                r#"Case constant of type String is incompatible with switch selector type capture#8-of ? super String"#,
            ),
            (
                10,
                53,
                r#"1"#,
                r#"Case constant of type int is incompatible with switch selector type capture#9-of ?"#,
            ),
            (
                11,
                70,
                r#"1"#,
                r#"Case constant of type int is incompatible with switch selector type capture#11-of ? extends Number"#,
            ),
        ],
    );
}

#[test]
fn anonymous_diamond_before_9_like_ecj() {
    let source = r#"import java.util.*;
class C { interface V<R> { R n(int i); } static <R> R go(V<R> v) { return null; }
Iterator<Integer> a() { return new Iterator<>() { public boolean hasNext() { return false; } public Integer next() { return null; } }; }
void b() { String s = go(new V<>() { public String n(int i) { return null; } }); }
void c() { String s = go(new V<String>() { public String n(int i) { return null; } }); } }
"#;
    let message = "'<>' cannot be used with anonymous classes";
    exact(
        "8",
        source,
        &[(3, 36, "Iterator", message), (4, 30, "V", message)],
    );
    exact("9", source, &[]);
}

#[test]
fn default_in_case_labels_like_ecj() {
    exact(
        "25",
        r#"class C {
void m(String s, Object o) {
switch (s) { case null, "a", default -> { } }
switch (s) { case "a", null, default -> { } }
switch (s) { case "a", default -> { } }
switch (s) { case default -> { } }
switch (s) { case null, default, "a" -> { } }
switch (s) { case "a", default: break; }
switch (s) { case default: break; }
int i = switch (s) { case "a", default -> 1; };
switch (s) { case null, default -> { } case "a", default -> { } }
switch (s) { case "b" -> { } case default -> { } }
}
}
"#,
        &[
            (
                3,
                25,
                r#""a""#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                3,
                30,
                r#"default"#,
                r#"A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' "#,
            ),
            (
                4,
                24,
                r#"null"#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                4,
                30,
                r#"default"#,
                r#"A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' "#,
            ),
            (
                5,
                24,
                r#"default"#,
                r#"A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' "#,
            ),
            (
                6,
                19,
                r#"default"#,
                r#"A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' "#,
            ),
            (
                7,
                34,
                r#""a""#,
                r#"A null case label has to be either the only expression in a case label or the first expression followed only by a default"#,
            ),
            (
                8,
                24,
                r#"default"#,
                r#"A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' "#,
            ),
            (
                9,
                19,
                r#"default"#,
                r#"A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' "#,
            ),
            (
                10,
                32,
                r#"default"#,
                r#"A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' "#,
            ),
            (
                11,
                50,
                r#"default"#,
                r#"The default case is already defined"#,
            ),
            (
                11,
                50,
                r#"default"#,
                r#"A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' "#,
            ),
            (
                12,
                35,
                r#"default"#,
                r#"A 'default' can occur after 'case' only as a second case label expression and that too only if 'null' precedes  in 'case null, default' "#,
            ),
        ],
    );
}

#[test]
fn misplaced_methods_and_local_creations_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
interface C {
    default String toString() { return ""; }
    default int hashCode() { return 1; }
    default boolean equals(Object o) { return true; }
    default boolean equals(C o) { return true; }
    default void finalize() { }
    default Object clone() { return null; }
    default void wait(int i) { }
}
interface O2 { default Class<?> getClass() { return null; } }
interface O3 extends Comparator<String> { default boolean equals(Object x) { return false; } }
"#,
        &[
            (
                3,
                16,
                r#"toString()"#,
                r#"A default method cannot override a method from java.lang.Object "#,
            ),
            (
                4,
                13,
                r#"hashCode()"#,
                r#"A default method cannot override a method from java.lang.Object "#,
            ),
            (
                5,
                17,
                r#"equals(Object o)"#,
                r#"A default method cannot override a method from java.lang.Object "#,
            ),
            (
                11,
                33,
                r#"getClass()"#,
                r#"Cannot override the final method from Object"#,
            ),
            (
                12,
                59,
                r#"equals(Object x)"#,
                r#"A default method cannot override a method from java.lang.Object "#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C<T> {
    @SafeVarargs static void a(String[] x) { }
    @SafeVarargs void b(List<String>... x) { }
    @SafeVarargs final void c(List<String>... x) { }
    @SafeVarargs private void d(List<String>... x) { }
    @SafeVarargs C(T... x) { }
    @SafeVarargs static void e(String... x) { }
    @SafeVarargs static <Q> void f(Q... x) { }
    @SafeVarargs static void g() { }
    @SafeVarargs public void h(int... x) { }
    @SafeVarargs C(int i) { }
}
interface S2 { @SafeVarargs void a(List<String>... x); @SafeVarargs default void b(List<String>... x) { } @SafeVarargs static void c(List<String>... x) { } @SafeVarargs private void d(List<String>... x) { } }
record S3(List<String>... x) { @SafeVarargs S3 { } }
record S4(List<String>... x) { @SafeVarargs S4(List<String>... x) { this.x = x; } @SafeVarargs public List<String>[] x() { return x; } }
"#,
        &[
            (
                3,
                26,
                r#"a(String[] x)"#,
                r#"@SafeVarargs annotation cannot be applied to fixed arity method a"#,
            ),
            (
                4,
                19,
                r#"b(List<String>... x)"#,
                r#"@SafeVarargs annotation cannot be applied to non-final instance method b"#,
            ),
            (
                10,
                26,
                r#"g()"#,
                r#"@SafeVarargs annotation cannot be applied to fixed arity method g"#,
            ),
            (
                11,
                26,
                r#"h(int... x)"#,
                r#"@SafeVarargs annotation cannot be applied to non-final instance method h"#,
            ),
            (
                12,
                14,
                r#"C(int i)"#,
                r#"@SafeVarargs annotation cannot be applied to fixed arity method C<T>"#,
            ),
            (
                14,
                34,
                r#"a(List<String>... x)"#,
                r#"@SafeVarargs annotation cannot be applied to non-final instance method a"#,
            ),
            (
                14,
                82,
                r#"b(List<String>... x)"#,
                r#"@SafeVarargs annotation cannot be applied to non-final instance method b"#,
            ),
            (
                16,
                118,
                r#"x()"#,
                r#"@SafeVarargs annotation cannot be applied to fixed arity method x"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class C {
    static void a() { class A { static { new A(); } static A f() { return new A(); } static A g = new A(); } }
    void b() { class A { static { new A(); } static A f() { return new A(); } } }
    void c() { int k = 1; class A { int z = k; static { new A(); } } record R(int i) { static Object o = new A(); } }
}
"#,
        &[
            (
                2,
                38,
                r#"new A()"#,
                r#"Cannot instantiate local class 'A' in a static context"#,
            ),
            (
                2,
                71,
                r#"new A()"#,
                r#"Cannot instantiate local class 'A' in a static context"#,
            ),
            (
                2,
                95,
                r#"new A()"#,
                r#"Cannot instantiate local class 'A' in a static context"#,
            ),
            (
                3,
                31,
                r#"new A()"#,
                r#"Cannot instantiate local class 'A' in a static context"#,
            ),
            (
                3,
                64,
                r#"new A()"#,
                r#"Cannot instantiate local class 'A' in a static context"#,
            ),
            (
                4,
                53,
                r#"new A()"#,
                r#"Cannot instantiate local class 'A' in a static context"#,
            ),
            (
                4,
                102,
                r#"new A()"#,
                r#"Cannot instantiate local class 'A' in a static context"#,
            ),
        ],
    );
}

#[test]
fn void_class_literals_like_ecj() {
    exact(
        "25",
        r#"class C {
    Class<?> a = void.class;
    static final Class<Void> B = void.class;
    Object[] c = { void.class, int.class };
    void m() { Class<?> x = void.class; System.out.println(void.class.getName()); Object o = true ? void.class : int[].class; take(void.class, int.class); x = void.class; }
    static void take(Class<?>... c) { }
    Class<?> r() { return void.class; }
    boolean s(Class<?> c) { return c == void.class || void.class.equals(c); }
}
"#,
        &[],
    );
}

#[test]
fn repeatable_containers_like_ecj() {
    exact(
        "25",
        r#"import java.lang.annotation.*;
@Repeatable(R1s.class) @interface R1 { }
@interface R1s { R1[] value(); }
@Repeatable(R2s.class) @Target(ElementType.METHOD) @interface R2 { }
@interface R2s { R2[] value(); }
@Repeatable(R3s.class) @interface R3 { }
@Target(ElementType.TYPE_PARAMETER) @interface R3s { R3[] value(); }
@Repeatable(R4s.class) @interface R4 { }
@Target(ElementType.TYPE_USE) @interface R4s { R4[] value(); }
@Repeatable(R5s.class) @Target({ElementType.TYPE_USE}) @interface R5 { }
@Target({ElementType.TYPE, ElementType.TYPE_PARAMETER}) @interface R5s { R5[] value(); }
@Repeatable(R6s.class) @Target(ElementType.TYPE) @interface R6 { }
@Target({ElementType.ANNOTATION_TYPE}) @interface R6s { R6[] value(); }
@Repeatable(R7s.class) @Target({ElementType.TYPE_USE}) @interface R7 { }
@interface R7s { R7[] value(); }
@Repeatable(R8s.class) @Target({ElementType.TYPE}) @interface R8 { }
@Target({ElementType.TYPE_USE}) @interface R8s { R8[] value(); }
@Repeatable(R9s.class) @interface R9 { }
@Target({}) @interface R9s { R9[] value(); }
@Repeatable(RAs.class) @interface RA { }
@Target({ElementType.METHOD, ElementType.RECORD_COMPONENT, ElementType.MODULE}) @interface RAs { RA[] value(); }
"#,
        &[
            (
                4,
                13,
                r#"R2s.class"#,
                r#"The container annotation type @R2s is allowed at targets where the repeatable annotation type @R2 is not: TYPE, FIELD, PARAMETER, CONSTRUCTOR, LOCAL_VARIABLE, ANNOTATION_TYPE, PACKAGE, TYPE_PARAMETER, MODULE, RECORD_COMPONENT"#,
            ),
            (
                8,
                13,
                r#"R4s.class"#,
                r#"The container annotation type @R4s is allowed at targets where the repeatable annotation type @R4 is not: TYPE_USE"#,
            ),
            (
                14,
                13,
                r#"R7s.class"#,
                r#"The container annotation type @R7s is allowed at targets where the repeatable annotation type @R7 is not: FIELD, METHOD, PARAMETER, CONSTRUCTOR, LOCAL_VARIABLE, PACKAGE, MODULE, RECORD_COMPONENT"#,
            ),
            (
                16,
                13,
                r#"R8s.class"#,
                r#"The container annotation type @R8s is allowed at targets where the repeatable annotation type @R8 is not: TYPE_USE"#,
            ),
        ],
    );
}

#[test]
fn functional_targets_and_references_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
import java.lang.annotation.*;
import java.io.*;
class C {
    interface A { void a(); default void b() { } }
    Object a = (Object & Runnable) () -> { };
    Object b = (Runnable & Serializable) () -> { };
    Object c = (Serializable & Runnable) () -> { };
    Object d = (Runnable & Cloneable & Serializable) () -> { };
    Object e = (Comparator<String> & Serializable) (x, y) -> 0;
    Object f = (Object & Runnable) System::gc;
    Object g = (Object & Serializable & A) () -> { };
}
"#,
        &[
            (
                6,
                32,
                r#"() ->"#,
                r#"The target type of this expression must be a functional interface"#,
            ),
            (
                11,
                32,
                r#"System::gc"#,
                r#"The target type of this expression must be a functional interface"#,
            ),
            (
                12,
                40,
                r#"() ->"#,
                r#"The target type of this expression must be a functional interface"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
import java.util.function.*;
class C {
    interface F1 { <X> Object apply(Object arg); }
    interface F2 { String apply(Object arg); }
    interface F3 { Object apply(Object arg); }
    interface F4 { <X> String apply(Object arg); }
    static String m(F1 f) { return "1"; } static String m(F2 f) { return "2"; }
    static String n(F3 f) { return "3"; } static String n(F2 f) { return "2"; }
    static String o(F1 f) { return "1"; } static String o(F4 f) { return "4"; }
    static String p(F3 f) { return "3"; } static String p(F4 f) { return "4"; }
    static String q(Supplier<Object> f) { return "O"; } static String q(IntSupplier f) { return "I"; }
    static String r(Function<String, Integer> f) { return "O"; } static String r(ToIntFunction<String> f) { return "I"; }
    static String s(Supplier<int[]> f, int[] a) { return "O"; } static <T> String s(Supplier<T[]> f, T[] a) { return "I"; }
    static String foo(Object in) { return "a"; }
    static int len(String s) { return 1; }
    static Integer box(String s) { return 1; }
    void t() { m(C::foo); }
    void t2() { n(C::foo); }
    void t3() { o(C::foo); }
    void t4() { p(C::foo); }
    void t5() { q(() -> 1); q(() -> new Object()); q("a"::length); }
    void t6() { r(C::len); r(C::box); r(String::length); }
    void t7(int[] a, String[] b) { s(a::clone, a); s(b::clone, b); }
}
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*;
import java.io.*;
class C {
    Object a = (String & Runnable) () -> { };
    Object b = (Object & Runnable) () -> { };
    Object c = (Runnable & Serializable) () -> { };
    Object d = (Runnable & Supplier<String>) () -> { };
    Object e = (Runnable & Deprecated) () -> { };
    Object f = (Number & Runnable) C::m;
    static void m() { }
    static class Foo<X> { Foo() { } <Z> Foo(Z z) { } }
    Supplier<Foo<String>> s1 = Foo::<Number>new;
    Supplier<Foo<String>> s2 = Foo::new;
    Supplier<Foo<String>> s3 = Foo<String>::<Number>new;
    Function<Integer, Foo<String>> s4 = Foo::<Integer>new;
}
"#,
        &[
            (
                4,
                32,
                r#"() ->"#,
                r#"The target type of this expression must be a functional interface"#,
            ),
            (
                5,
                32,
                r#"() ->"#,
                r#"The target type of this expression must be a functional interface"#,
            ),
            (
                7,
                42,
                r#"() ->"#,
                r#"The target type of this expression must be a functional interface"#,
            ),
            (
                8,
                36,
                r#"() ->"#,
                r#"The target type of this expression must be a functional interface"#,
            ),
            (
                9,
                32,
                r#"C::m"#,
                r#"The target type of this expression must be a functional interface"#,
            ),
            (
                12,
                34,
                r#"Number"#,
                r#"Explicit type arguments cannot be specified in raw constructor reference expression"#,
            ),
            (
                15,
                43,
                r#"Integer"#,
                r#"Explicit type arguments cannot be specified in raw constructor reference expression"#,
            ),
        ],
    );
}

#[test]
fn generic_functional_interfaces_are_ambiguous_like_ecj() {
    exact(
        "25",
        r#"class C {
    public static void main(String[] args) {
        new C().test();
    }

    interface F1 { <X> Object apply(X arg); }
    interface F2 { <Y> String apply(Y arg); }

    static void m1(F1 f) {
        throw new AssertionError("Less-specific method invocation.");
    }
    static void m1(F2 f) {}

    static String foo(Object in) { return "a"; }

    void test() {
        m1(C::foo);
    }
}
"#,
        &[(
            17,
            1,
            r#"m1"#,
            r#"The method m1(C.F1) is ambiguous for the type C"#,
        )],
    );
    exact(
        "25",
        r#"class C {

    public static void main(String[] args) {
        new C().test();
    }

    interface A<T> {}
    interface B<T> extends A<T> {}

    interface F1 { <X> A<? super X> apply(Object arg); }
    interface F2 { <Y> B<? super Y> apply(Object arg); }

    static void m1(F1 f) {
        throw new AssertionError("Less-specific method invocation.");
    }
    static void m1(F2 f) {}

    static B<Object> foo(Object in) { return null; }

    void test() {
        m1(C::foo);
    }
}
"#,
        &[(
            21,
            1,
            r#"m1"#,
            r#"The method m1(C.F1) is ambiguous for the type C"#,
        )],
    );
    exact(
        "25",
        r#"class C {
    public static void main(String[] args) {
        new C().test();
    }

    interface F1 { <X extends Number> Object apply(X arg); }
    interface F2 { <Y extends Number> String apply(Y arg); }

    static void m1(F1 f) {
        throw new AssertionError("Less-specific method invocation.");
    }
    static void m1(F2 f) {}

    static String foo(Object in) { return "a"; }

    void test() {
        m1(C::foo);
    }
}
"#,
        &[(
            17,
            1,
            r#"m1"#,
            r#"The method m1(C.F1) is ambiguous for the type C"#,
        )],
    );
    exact(
        "25",
        r#"class C {
    public static void main(String[] args) {
        new C().test();
    }

    interface F1 { <X extends Iterable<X>> Object apply(X arg); }
    interface F2 { <Y extends Iterable<Y>> String apply(Y arg); }

    static void m1(F1 f) {
        throw new AssertionError("Less-specific method invocation.");
    }
    static void m1(F2 f) {}

    static String foo(Object in) { return "a"; }

    void test() {
        m1(C::foo);
    }
}
"#,
        &[(
            17,
            1,
            r#"m1"#,
            r#"The method m1(C.F1) is ambiguous for the type C"#,
        )],
    );
}

#[test]
fn duplicate_enum_constants_like_ecj() {
    exact(
        "25",
        r#"enum C { A, B, A; }
enum X2 { A, B; int A; }
enum X3 { A { }, B { }, A { } }
enum X4 { A, A, A }
enum X5 { A; static void A() { } class A { } }
class X6 { int a; String a; static int b; int b; }
enum X7 { A(1), B(2), B(3); X7(int i) { } static final X7 C = A; int C; }
"#,
        &[
            (1, 10, r#"A"#, r#"Duplicate field C.A"#),
            (1, 16, r#"A"#, r#"Duplicate field C.A"#),
            (2, 11, r#"A"#, r#"Duplicate field X2.A"#),
            (2, 21, r#"A"#, r#"Duplicate field X2.A"#),
            (3, 11, r#"A"#, r#"Duplicate field X3.A"#),
            (3, 25, r#"A"#, r#"Duplicate field X3.A"#),
            (4, 11, r#"A"#, r#"Duplicate field X4.A"#),
            (4, 14, r#"A"#, r#"Duplicate field X4.A"#),
            (4, 17, r#"A"#, r#"Duplicate field X4.A"#),
            (6, 16, r#"a"#, r#"Duplicate field X6.a"#),
            (6, 26, r#"a"#, r#"Duplicate field X6.a"#),
            (6, 40, r#"b"#, r#"Duplicate field X6.b"#),
            (6, 47, r#"b"#, r#"Duplicate field X6.b"#),
            (7, 17, r#"B"#, r#"Duplicate field X7.B"#),
            (7, 23, r#"B"#, r#"Duplicate field X7.B"#),
            (7, 59, r#"C"#, r#"Duplicate field X7.C"#),
            (7, 70, r#"C"#, r#"Duplicate field X7.C"#),
        ],
    );
    exact(
        "25",
        r#"class C { int a; String a; static int b; int b; }
"#,
        &[
            (1, 15, r#"a"#, r#"Duplicate field C.a"#),
            (1, 25, r#"a"#, r#"Duplicate field C.a"#),
            (1, 39, r#"b"#, r#"Duplicate field C.b"#),
            (1, 46, r#"b"#, r#"Duplicate field C.b"#),
        ],
    );
}

#[test]
fn variable_modifiers_like_ecj() {
    exact(
        "25",
        r#"class C { java.util.function.IntUnaryOperator f = (final static int i) -> 1; }
"#,
        &[(
            1,
            69,
            r#"i"#,
            r#"Illegal modifier for parameter i; only final is permitted"#,
        )],
    );
    exact(
        "25",
        r#"class C { void m() { final static class A { } strictfp class B { } final private class C { } abstract static class D { } final strictfp class E { } final synchronized class F { } } }
"#,
        &[
            (
                1,
                41,
                r#"A"#,
                r#"Illegal modifier for the local class A; only abstract or final is permitted"#,
            ),
            (
                1,
                88,
                r#"C"#,
                r#"The nested type C cannot hide an enclosing type"#,
            ),
            (
                1,
                88,
                r#"C"#,
                r#"Illegal modifier for the local class C; only abstract or final is permitted"#,
            ),
            (
                1,
                116,
                r#"D"#,
                r#"Illegal modifier for the local class D; only abstract or final is permitted"#,
            ),
            (
                1,
                174,
                r#"F"#,
                r#"Illegal modifier for the local class F; only abstract or final is permitted"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class C { void m() { for (final static int i = 0; ; ) { } } }
"#,
        &[(
            1,
            44,
            r#"i"#,
            r#"Illegal modifier for the variable i; only final is permitted"#,
        )],
    );
    exact(
        "25",
        r#"class C { void m() { for (final private int i : new int[0]) { } } }
"#,
        &[(
            1,
            45,
            r#"i"#,
            r#"Illegal modifier for the variable i; only final is permitted"#,
        )],
    );
    exact(
        "25",
        r#"class C { void m() throws Exception { try (final static java.io.StringReader r = null) { } } }
"#,
        &[(
            1,
            78,
            r#"r"#,
            r#"Illegal modifier for the variable r; only final is permitted"#,
        )],
    );
    exact(
        "25",
        r#"class C { void m() { try { } catch (final static Exception e) { } } }
"#,
        &[(
            1,
            60,
            r#"e"#,
            r#"Illegal modifier for the variable e; only final is permitted"#,
        )],
    );
}

#[test]
fn imports_after_types_like_ecj() {
    let message = "Syntax error on token(s), misplaced construct(s)";
    exact(
        "25",
        "class A { }\nimport java.util.*;\nclass B { }\nimport java.io.*;\nclass C { }\n",
        &[
            (1, 1, "class A { }", message),
            (3, 1, "class B { }", message),
        ],
    );
}

#[test]
fn class_methods_beat_default_methods_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
interface A { default int m() { return 1; } default Object o(List<String> l) { return l; } }
interface A2 { default int m() { return 2; } }
class B { public int m() { return 0; } public String o(List<String> l) { return "b"; } }
class C extends B implements A {
    <T extends B & A> int t(T t) { return t.m() + t.o(null).length(); }
    <T extends A & A2> int u(T t) { return t.m(); }
    String v() { java.util.function.Function<List<String>, String> f = this::o; return o(null) + f.apply(null) + super.o(null); }
    public static void main(String[] a) { System.out.println(new C().m() + new C().v() + new C().t(new C())); }
}
abstract class G<T> { public T g(T t) { return t; } }
interface GI<T> { default T g(T t) { return null; } }
class GG extends G<String> implements GI<String> { String z() { return g("a") + this.g("b"); } }
class GR extends G implements GI { Object z() { return g("a"); } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C {
    interface A { default int m() { return C.m(this); } }
    static abstract class B { public int m() { return 0; } }
    static class D extends B implements A { void test() { D.this.m(); m(); this.m(); A.super.m(); new D().m(); Runnable r = this::m; Runnable s = D.this::m; class In { int z() { return D.this.m() + m(); } } } }
    static int m(A a) { return 0; }
}
"#,
        &[],
    );
}

#[test]
fn super_calls_find_object_methods_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
abstract class C extends AbstractCollection<String> {
    boolean a(Object x) { return super.equals(x); }
    int b() { return super.hashCode(); }
    String c() { return super.toString(); }
}
abstract class T2 implements Collection<String> { boolean a(Object x) { return super.equals(x); } int h() { return super.hashCode(); } }
interface TI { boolean equals(Object o); String toString(); }
class T3 implements TI { boolean a(Object x) { return super.equals(x); } String s() { return super.toString(); } }
abstract class T4 extends AbstractSet<String> { boolean a(Object x) { return super.equals(x); } }
class T5 extends T3 { boolean b(Object x) { return super.equals(x); } public String toString() { return super.toString() + "!"; } }
class T6 implements Comparator<String> { public int compare(String a, String b) { return 0; } public boolean equals(Object o) { return super.equals(o); } }
class T7 extends T6 { public boolean equals(Object o) { return super.equals(o) && super.hashCode() == 1; } }
abstract class T8 { public abstract String toString(); }
"#,
        &[],
    );
}

#[test]
fn inferred_generic_descriptors_like_ecj() {
    exact(
        "25",
        r#"public class C {
    public static void main(String[] args) {
        new C().test();
    }

    interface F1<T> { <X extends T> Object apply(T arg); }
    interface F2 { <Y extends Number> String apply(Number arg); }

    static <T> T m1(F1<T> f) {
        throw new AssertionError("Less-specific method invocation.");
    }
    static Object m1(F2 f) { return null; }

    static String foo(Object in) { return "a"; }

    void test() {
        m1(C::foo);
    }

}
"#,
        &[],
    );
    exact(
        "25",
        r#"public class C {
    public static void main(String[] args) {
        new C().test();
    }

    interface F1<T> { <X extends Iterable<T> & Runnable> Object apply(T arg); }
    interface F2 { <Y extends Iterable<Number> & Runnable> String apply(Number arg); }

    static <T> T m1(F1<T> f) {
        throw new AssertionError("Less-specific method invocation.");
    }
    static Object m1(F2 f) { return null; }

    static String foo(Object in) { return "a"; }

    void test() {
        m1(C::foo);
    }

}
"#,
        &[],
    );
}

#[test]
fn inner_classes_of_generics_need_an_instance_like_ecj() {
    exact(
        "25",
        r#"class C<T> {
    @interface A { Class<?> value(); Class<?>[] x() default { }; }
    class Inner { }
    @A(Inner.class) static class N1 { }
    @A(Inner.class) class N2 { }
    @A(Inner.class) static int f;
    @A(Inner.class) static void m() { }
    @A(Inner.class) void n() { Object o = Inner.class; }
    static class P { Object o = Inner.class; Inner i; @A(Inner.class) int z; }
    static Object s = Inner.class;
    static Inner t;
    static void q() { Inner u = null; Object v = Inner.class; }
    @A(value = String.class, x = { Inner.class, C.Inner.class }) static class N3 { }
    @A(Inner.class) interface I { }
    @A(Inner.class) record R(@A(Inner.class) int z) { }
    @A(Inner.class) enum E { @A(Inner.class) X }
}
"#,
        &[
            (
                4,
                4,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                5,
                4,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                6,
                4,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                7,
                4,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                9,
                29,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                9,
                42,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                9,
                54,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                10,
                19,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                11,
                8,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                12,
                19,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                12,
                46,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                13,
                32,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                14,
                4,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                15,
                4,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                15,
                29,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                16,
                4,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                16,
                29,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class C<T> {
    class Inner { }
    static Inner a;
    static Inner m(Inner p) throws RuntimeException { return null; }
    static C<String>.Inner b;
    static C.Inner c;
    static Inner[] d;
    static java.util.List<Inner> e;
    static java.util.function.Supplier<Inner> f() { return null; }
    interface I { Inner g(); Inner H = null; }
    static class S extends Inner { }
    enum E { X; Inner j; }
    record R(Inner k) { }
    static final Inner l = null, n = null;
    static @Deprecated Inner o;
}
"#,
        &[
            (
                3,
                8,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                4,
                8,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                4,
                16,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                7,
                8,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                8,
                23,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                9,
                36,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                10,
                15,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                10,
                26,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                11,
                24,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                12,
                13,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                13,
                10,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                14,
                14,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
            (
                15,
                20,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
        ],
    );
}

#[test]
fn qualified_diamonds_like_ecj() {
    exact(
        "25",
        r#"class C<U> {
    class Foo<V> { Foo(V x) { } }
    class Bar { }
    static class SN<V> { }
    void a() {
        Foo<Integer> f1 = new C<U>.Foo<>(1);
        Foo<Integer> f2 = new C<U>.Foo<>(1) { };
        C<String>.Foo<Integer> f3 = new C<String>.Foo<>(1);
        C<?>.Foo<String> f4 = new C.Foo<>("");
        C.Foo f5 = new C.Foo("");
        C.SN<String> f6 = new C.SN<>();
        var f7 = new C.Foo<>("") { };
        Object f8 = new C<U>.Bar();
    }
}
"#,
        &[
            (
                6,
                23,
                r#"C<U>.Foo"#,
                r#"Cannot allocate the member type C<U>.Foo using a parameterized compound name; use its simple name and an enclosing instance of type C<U>"#,
            ),
            (
                7,
                23,
                r#"C<U>.Foo"#,
                r#"Cannot allocate the member type C<U>.Foo using a parameterized compound name; use its simple name and an enclosing instance of type C<U>"#,
            ),
            (
                8,
                33,
                r#"C<String>.Foo"#,
                r#"Cannot allocate the member type C<String>.Foo using a parameterized compound name; use its simple name and an enclosing instance of type C<String>"#,
            ),
            (
                9,
                27,
                r#"C.Foo"#,
                r#"The member type C.Foo<> must be qualified with a parameterized type, since it is not static"#,
            ),
            (
                12,
                14,
                r#"C.Foo"#,
                r#"The member type C.Foo<> must be qualified with a parameterized type, since it is not static"#,
            ),
            (
                13,
                17,
                r#"C<U>.Bar"#,
                r#"Cannot allocate the member type C<U>.Bar using a parameterized compound name; use its simple name and an enclosing instance of type C<U>"#,
            ),
        ],
    );
}

#[test]
fn annotations_after_type_parameters_like_ecj() {
    exact(
        "25",
        r#"import java.lang.annotation.*;
@Target(ElementType.TYPE_USE) @interface A { }
@Target(ElementType.METHOD) @interface M { }
@Target({ElementType.METHOD, ElementType.TYPE_USE}) @interface AM { }
@interface Decl { int value() default 0; }
abstract class C<U> {
    <K> @Decl String a(K k) { return null; }
    <K> @M String b(K k) { return null; }
    <K> @A String b2(K k) { return null; }
    <K> @AM String b3(K k) { return null; }
    @Decl <K> String c(K k) { return null; }
    @M <K> String c2(K k) { return null; }
    abstract <K> @Decl(1) String[] d();
    @Decl String e() { return null; }
    @Override public String toString() { return null; }
}
"#,
        &[
            (
                7,
                5,
                r#"@Decl"#,
                r#"Annotation types that do not specify explicit target element types cannot be applied here"#,
            ),
            (
                8,
                5,
                r#"@M"#,
                r#"The annotation @M is disallowed for this location"#,
            ),
            (
                13,
                14,
                r#"@Decl"#,
                r#"Annotation types that do not specify explicit target element types cannot be applied here"#,
            ),
        ],
    );
}

#[test]
fn merged_abstract_return_types_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class C {
    interface J { List<Number> getAll(String s); }
    interface K { Collection<Integer> getAll(String s); }
    interface L { List getAll(String s); }
    interface M { Collection getAll(String s); }
    static abstract class E1 implements J, L { void t() { List<String> l = getAll(""); } }
    static abstract class E2 implements L, J { void t() { List<String> l = getAll(""); } }
    static abstract class E3 implements J, K, L, M { void t() { List<String> l = getAll(""); } }
    static abstract class E4 implements J, K, L { void t() { List<String> l = getAll(""); } }
    static abstract class E5 implements J, M { void t() { List<String> l = getAll(""); } }
    static abstract class E6 implements M, L { void t() { List<String> l = getAll(""); } }
}
"#,
        &[
            (
                7,
                72,
                r#"getAll("")"#,
                r#"Type mismatch: cannot convert from List<Number> to List<String>"#,
            ),
            (
                11,
                72,
                r#"getAll("")"#,
                r#"Type mismatch: cannot convert from List<Number> to List<String>"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C {
    interface J { List<Number> g(String s); }
    interface K { Collection<Integer> g(String s); }
    interface L { List g(String s); }
    interface M { Collection g(String s); }
    interface JKL extends J, K, L { }
    interface KJL extends K, J, L { }
    interface LKJ extends L, K, J { }
    interface JKLM extends J, K, L, M { }
    interface MLKJ extends M, L, K, J { }
    interface KLJ extends K, L, J { }
    interface LJ extends L, J { }
    interface ML extends M, L { }
    interface LM extends L, M { }
    interface MJ extends M, J { }
    static void t(JKL a, KJL b, LKJ c, JKLM d, MLKJ e, KLJ f, LJ g, ML h, LM i, MJ j) {
        int x1 = a.g("").get(0);
        int x2 = b.g("").get(0);
        int x3 = c.g("").get(0);
        int x4 = d.g("").get(0);
        int x5 = e.g("").get(0);
        int x6 = f.g("").get(0);
        int x7 = g.g("").get(0);
        int x8 = h.g("").get(0);
        int x9 = i.g("").get(0);
        int x10 = j.g("").get(0);
        java.util.function.Function<String, Object> z = d::g;
    }
}
"#,
        &[
            (
                18,
                10,
                r#"a.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Object to int"#,
            ),
            (
                19,
                10,
                r#"b.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Object to int"#,
            ),
            (
                20,
                10,
                r#"c.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Object to int"#,
            ),
            (
                21,
                10,
                r#"d.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Object to int"#,
            ),
            (
                22,
                10,
                r#"e.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Object to int"#,
            ),
            (
                23,
                10,
                r#"f.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Object to int"#,
            ),
            (
                24,
                10,
                r#"g.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Object to int"#,
            ),
            (
                25,
                10,
                r#"h.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Object to int"#,
            ),
            (
                26,
                10,
                r#"i.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Object to int"#,
            ),
            (
                27,
                11,
                r#"j.g("").get(0)"#,
                r#"Type mismatch: cannot convert from Number to int"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
import java.util.function.*;
class C {
    static class R4 { interface A { List<String> g(); } interface B { List g(); } interface D { Collection<String> g(); } interface ZC extends A, B, D { } static String u(ZC c) { String s = c.g().get(0); return s; } }
    static class M173 { interface I0 { Collection g(String s); } interface I1 { Collection<String> g(String s); } interface I2<X> { Iterable<X> g(String s); } interface D extends I0, I1 { } }
    static class H { interface D { Object g(); } interface E { CharSequence g(); } interface ZC { String g(); } static <Z extends D & E & ZC> int t(Z z) { Supplier<String> s = z::g; return z.g().length() + s.get().length(); } }
    static class I { interface I0<X> { Iterable<X> g(String s); } interface I1 { List<String> g(String s); } interface I2 { Object g(String s); } static <Z extends I0 & I1 & I2> List<String> u(Z c) { Function<String, List<String>> f = c::g; return f.apply("a"); } }
    static class KK implements H.D, H.E, H.ZC { public String g() { return "kk"; } }
    static class LL implements I.I0<String>, I.I1, I.I2 { public List<String> g(String s) { return List.of(s, "b"); } }
    static class CC implements R4.ZC { public List<String> g() { return List.of("c"); } }
    public static void main(String[] args) { System.out.println(R4.u(new CC()) + H.t(new KK()) + I.u(new LL())); }
}
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class C {
    interface R5A { Collection<String> g(); } interface R5B { List g(); } interface R5D { List<String> g(); } interface R5C extends R5A, R5B, R5D { } static void r5(R5C c) { String s = c.g().get(0); }
    interface J0 { Collection g(String s); } interface J1 { Collection<String> g(String s); } interface J2<X> { Iterable<X> g(String s); } interface JD extends J0, J1 { } interface JC extends JD, J2 { } static void mr173(JC c) { c.g("a").iterator().next().length(); }
}
"#,
        &[
            (
                3,
                182,
                r#"c.g().get(0)"#,
                r#"Type mismatch: cannot convert from Object to String"#,
            ),
            (
                4,
                253,
                r#"length"#,
                r#"The method length() is undefined for the type Object"#,
            ),
        ],
    );
}

#[test]
fn superclass_qualifiers_like_ecj() {
    exact(
        "25",
        r#"class C<T> { class Inner { } static class S extends C<String>.Inner { S(C<Integer> f) { f.super(); } } class V extends Inner { V(C<String> f, C<T> g) { f.super(); } }
 static class W extends Inner { W(C f) { f.super(); } W(String s) { s.super(); } } }
"#,
        &[
            (
                1,
                89,
                r#"f"#,
                r#"Type mismatch: cannot convert from C<Integer> to C<String>"#,
            ),
            (
                1,
                153,
                r#"f"#,
                r#"Type mismatch: cannot convert from C<String> to C<T>"#,
            ),
            (
                2,
                24,
                r#"Inner"#,
                r#"Cannot make a static reference to the non-static type Inner"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class C<T> { class Inner { } static class S extends Inner { S(C<String> f) { f.super(); } } }
"#,
        &[(
            1,
            53,
            r#"Inner"#,
            r#"Cannot make a static reference to the non-static type Inner"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*;
class C<T> { class Inner { Inner() { } } class Deep { class D2 { } } }
class R1 extends C.Inner { R1(C<String> f) { f.super(); } R1(C f, int a) { f.super(); } }
class R2 extends C<String>.Inner { R2(C<String> f) { f.super(); } R2(C f, int a) { f.super(); } <Q extends C<String>> R2(Q q, long b) { q.super(); } R2(List<? extends C<String>> l) { l.get(0).super(); } }
class R3<X> extends C<X>.Inner { R3(C<X> f) { f.super(); } }
class R4 extends C<String>.Deep.D2 { R4(C<String>.Deep d) { d.super(); } }
class R5 extends C<String> { class Z extends Inner { Z(R5 r) { r.super(); } Z(C<String> r) { r.super(); } Z() { new R5().super(); } } }
class R6 { class I { } static class J extends I { J(R6 r) { (r).super(); } J(boolean b, R6 x) { (b ? x : null).super(); } J(K k) { k.super(); } } }
class K extends R6 { class L extends I { L() { K.this.super(); } } }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C<K> { class In<Z> {}
class S extends In{ S(C<?> q){ q.super(); } }
}
"#,
        &[],
    );
}

#[test]
fn inherited_parameters_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;import java.util.function.*;
class C { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { Object get(V k); }
interface I1<V> { ArrayList<V> get(String k); }
interface I2<V> { Collection<V> get(V k); }
interface I3<V> { Object get(V k); }
interface ZC extends I3<String>, I2<String>, I1<String>, I0<String> {}
static void u(ZC c) throws Exception {
for (String s : c.get("k")) {}
} }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;import java.util.function.*;
class C { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { V get(V k); }
interface I1<V> { V get(V k); }
interface I2<V> { V get(String k); }
interface I3<V> { V get(V k) throws Exception; }
interface ZC extends I2<String>, I1<String>, I0<String>, I3<String> {}
static void u(ZC c) throws Exception {
c.get("k").length();
} }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;import java.util.function.*;
class C { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { V get(String k); }
interface I1<V> extends I0<V> { V get(V k); }
interface I2<V> { V get(V k) throws java.io.IOException; }
static abstract class ZC implements I0<String>, I1<String>, I2<String> {}
static void u(ZC c) throws Exception {
var v = c.get("k"); System.out.println(v);
} }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;import java.util.function.*;
class C { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { int get(V k); }
interface I1<V> { <Q> int get(V k) throws java.io.IOException; }
interface I2 { int get(String k); }
static abstract class ZC implements I0<String>, I1<String>, I2 {}
static void u(ZC c) throws Exception {
Fn<String> s = c::get;
} }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0 { List g(String s); } interface I1<X> { Collection<String> g(X s); } interface I2 { ArrayList<String> g(String s); }
interface ZC extends I0, I1<String>, I2 {} static void u(ZC c){ c.g("a").size(); }
}
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0<X> { Iterable<X> g(X s); } interface I1<X> { Collection<String> g(X s); } interface I2 { List g(String s); }
interface ZC extends I0<String>, I1<String>, I2 {} static void u(ZC c){ java.util.function.Function<String,List<String>> f=c::g; }
}
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0<X> { ArrayList<String> g(String s); } interface I1<X> { List<X> g(X s); }
interface ZC extends I0<String>, I1<String> {} static void u(ZC c){ List<String> l=c.g("a"); }
}
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0 { List<?> g(String s); } interface I1<X> { Iterable<? extends String> g(X s); } interface I2<X> { List<X> g(String s); }
interface ZC extends I0, I1<String>, I2<String> {} static void u(ZC c){ java.util.function.Function<String,List<String>> f=c::g; }
}
"#,
        &[],
    );
}

#[test]
fn thrown_types_of_parameterized_functions_like_ecj() {
    exact(
        "25",
        r#"public class C<X extends Throwable> {
    interface A {
        Integer m() throws Throwable;
    }

    interface B<X extends Throwable> {
        Object m() throws X;
    }

    interface E<T extends Throwable> extends A, B<T> { }

    void test() {
        E<X> ex = () -> { throw new Throwable(); };
    }
}
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.function.*;
class C { interface I0<V> { Integer get(String k); } interface I1<V> { Integer get(V k) throws Exception; } interface ZC extends I1<String>, I0<String> { }
 interface J0 { void m() throws Exception; } interface J1 { void m() throws java.io.IOException; } interface J extends J0, J1 { } interface K0 { void m() throws Exception; } interface K1 { void m(); } interface K extends K0, K1 { }
 interface G0<X extends Throwable> { void m() throws X; } interface G extends G0<Exception>, K1 { }
 void u() { ZC q = p -> 1; J j = () -> { }; K k = () -> { }; G g = () -> { }; k.m(); g.m(); } }
"#,
        &[],
    );
}

#[test]
fn wildcard_bounds_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class C {
    interface O { } interface P extends Comparable<String> { }
    static final class F { } static class G { } static class H extends G implements O { }
    interface I<R extends String> { } interface J<R extends F> { } interface K<R extends G> { } interface L<R extends Number & O> { } interface M<R extends O> { }
    I<? extends O> a; I<? extends Comparable<String>> b; I<? extends Runnable> c; I<? extends P> d;
    J<? extends O> e; J<? extends G> f; K<? extends O> g; K<? extends F> h; L<? extends Runnable> i; L<? extends Integer> j; L<? extends String> k;
    M<? extends F> l; M<? extends G> m; M<? extends Runnable> n; M<? extends H> o; I<? extends List<String>> p; K<? extends H> q; K<? extends String> r;
}
class W2 { interface O { } static final class F { } static class G { } interface J<R extends F> { } interface K<R extends G> { } interface M<R extends O> { } J<? super O> a; K<? super F> b; K<? super G> c; M<? super F> d; K<? super Object> e; M<? super O> f; interface N<R extends Comparable<R>> { } N<? extends Number> g; N<? extends F> h; N<? extends O> i; N<? super String> j; N<? super F> k; }
"#,
        &[
            (
                7,
                21,
                r#"? extends G"#,
                r#"Bound mismatch: The type ? extends C.G is not a valid substitute for the bounded parameter <R extends C.F> of the type C.J<R>"#,
            ),
            (
                7,
                57,
                r#"? extends F"#,
                r#"Bound mismatch: The type ? extends C.F is not a valid substitute for the bounded parameter <R extends C.G> of the type C.K<R>"#,
            ),
            (
                7,
                100,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <R extends Number & C.O> of the type C.L<R>"#,
            ),
            (
                7,
                124,
                r#"? extends String"#,
                r#"Bound mismatch: The type ? extends String is not a valid substitute for the bounded parameter <R extends Number & C.O> of the type C.L<R>"#,
            ),
            (
                8,
                3,
                r#"? extends F"#,
                r#"Bound mismatch: The type ? extends C.F is not a valid substitute for the bounded parameter <R extends C.O> of the type C.M<R>"#,
            ),
            (
                8,
                129,
                r#"? extends String"#,
                r#"Bound mismatch: The type ? extends String is not a valid substitute for the bounded parameter <R extends C.G> of the type C.K<R>"#,
            ),
            (
                10,
                161,
                r#"? super O"#,
                r#"Bound mismatch: The type ? super W2.O is not a valid substitute for the bounded parameter <R extends W2.F> of the type W2.J<R>"#,
            ),
            (
                10,
                177,
                r#"? super F"#,
                r#"Bound mismatch: The type ? super W2.F is not a valid substitute for the bounded parameter <R extends W2.G> of the type W2.K<R>"#,
            ),
            (
                10,
                209,
                r#"? super F"#,
                r#"Bound mismatch: The type ? super W2.F is not a valid substitute for the bounded parameter <R extends W2.O> of the type W2.M<R>"#,
            ),
            (
                10,
                225,
                r#"? super Object"#,
                r#"Bound mismatch: The type ? super Object is not a valid substitute for the bounded parameter <R extends W2.G> of the type W2.K<R>"#,
            ),
            (
                10,
                326,
                r#"? extends F"#,
                r#"Bound mismatch: The type ? extends W2.F is not a valid substitute for the bounded parameter <R extends Comparable<R>> of the type W2.N<R>"#,
            ),
            (
                10,
                383,
                r#"? super F"#,
                r#"Bound mismatch: The type ? super W2.F is not a valid substitute for the bounded parameter <R extends Comparable<R>> of the type W2.N<R>"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C<A, B extends Number, ZC extends Comparable<ZC>, D extends Enum<D>> { interface N<R extends Comparable<R>> { } interface K<R extends Number> { } interface E<R extends Enum<R>> { } interface S<R extends Collection<? super Integer>> { }
 N<? super ZC> a; K<? super B> b; K<? super Integer> c; E<? super D> d; N<? super A> e; K<? super A> f; K<? super ZC> g; S<? super List<Number>> h; S<? super List<Integer>> i; S<? super ArrayList> j; EnumMap<? super D, A> k; N<? super Date> l; N<? super Integer> m; <T extends Comparable<? super T>> void z(N<? super T> q) { }
}
"#,
        &[(
            3,
            178,
            r#"? super ArrayList"#,
            r#"Bound mismatch: The type ? super ArrayList is not a valid substitute for the bounded parameter <R extends Collection<? super Integer>> of the type C.S<R>"#,
        )],
    );
}

#[test]
fn inherited_inner_classes_in_static_context_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class Kao { class M { class N {} } class G<Z> { class H {} } static class St<Z> { class SI {} } }
class C<K> extends Kao { static class X<K> extends G { X(Kao q) { q.super(); } X(Kao q, int i) { (i > 0 ? q : q).super(); } }  }
"#,
        &[(
            3,
            52,
            r#"G"#,
            r#"Cannot make a static reference to the non-static type G"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*;
class Kbo { class M { class N {} } class G<Z> { class H {} } static class St<Z> { class SI {} } }
class C<K> extends Kbo { static class X<K> extends M.N { X(Kbo.M q) { q.super(); } X(Kbo.M q, int i) { (i > 0 ? q : q).super(); } }  }
"#,
        &[(
            3,
            52,
            r#"M"#,
            r#"Cannot make a static reference to the non-static type M"#,
        )],
    );
}

#[test]
fn nested_call_mismatch_like_ecj() {
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <X> X s(Supplier<X> s) { return s.get(); } static <X> X id(X x) { return x; }
 void u(List<String> l) { String r = s(() -> l == null ? null : id(s(() -> l == null ? null : id(s(() -> l == null ? null : id(l)))))); } }
"#,
        &[(
            3,
            37,
            r#"s(() -> l == null ? null : id(s(() -> l == null ? null : id(s(() -> l == null ? null : id(l))))))"#,
            r#"Type mismatch: cannot convert from List<String> to String"#,
        )],
    );
}

#[test]
fn generic_and_plain_methods_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0<X> { <Q> List<Q> g(String s); } interface I1<X> { X g(String s); } interface I2<X> { <Q> List<Q> g(X s); }
static <Z extends I0<String>&I1&I2<List<String>>> void u(Z c){ c.g("a").toString(); }
}
"#,
        &[(
            3,
            66,
            r#"g"#,
            r#"The method g(String) is ambiguous for the type Z"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0<X> { <Q> List<Q> g(X s); } interface I1<X> { Object g(String s); } interface I2<X> { <Q> List<Q> g(X s); }
interface ZC extends I0<String>, I1<String>, I2<String> {} static void u(ZC c){ List<String> l=c.g("a"); }
}
"#,
        &[(
            3,
            98,
            r#"g"#,
            r#"The method g(String) is ambiguous for the type C.ZC"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0 { Object g(); } interface I1 { Object g(); } interface I2 { <Q> List<Q> g(); }
interface ZC extends I0, I1, I2 {} static void u(ZC c){ c.g().toString(); }
}
"#,
        &[(
            3,
            59,
            r#"g"#,
            r#"The method g() is ambiguous for the type C.ZC"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0 { Object g(String s); } interface I1 { <Q> List<Q> g(String s); }
interface ZC extends I0, I1 {} static void u(ZC c){ c.g("a").size(); }
}
"#,
        &[(
            3,
            55,
            r#"g"#,
            r#"The method g(String) is ambiguous for the type C.ZC"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0 { Collection g(String s); } interface I1 { Collection g(String s); } interface I2 { <Q> List<Q> g(String s); }
interface ZC extends I0, I1, I2 {} static void u(ZC c){ c.g("a").toString(); }
}
"#,
        &[(
            3,
            59,
            r#"g"#,
            r#"The method g(String) is ambiguous for the type C.ZC"#,
        )],
    );
}

#[test]
fn nested_call_with_implicit_lambda_like_ecj() {
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <X> X s(Supplier<X> s) { return s.get(); } static <X> X id(X x) { return x; } static <X> List<X> f(X x, Predicate<X> p) { return null; } static <A, B> B ap(A a, Function<A, B> f) { return f.apply(a); }
 void u(List<String> l) { String r = s(() -> l == null ? null : id(s(() -> l == null ? null : id(l.stream().filter(x -> x.isEmpty()))))); } }
"#,
        &[(
            3,
            37,
            r#"s(() -> l == null ? null : id(s(() -> l == null ? null : id(l.stream().filter(x -> x.isEmpty())))))"#,
            r#"Type mismatch: cannot convert from Stream<String> to String"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*;
class C { static <X> X s(Supplier<X> s) { return s.get(); } static <X> X id(X x) { return x; } static <X> List<X> f(X x, Predicate<X> p) { return null; } static <A, B> B ap(A a, Function<A, B> f) { return f.apply(a); }
 void u(List<String> l) { String r = id(f("a", x -> x.isEmpty())); } }
"#,
        &[(
            3,
            37,
            r#"id(f("a", x -> x.isEmpty()))"#,
            r#"Type mismatch: cannot convert from List<String> to String"#,
        )],
    );
}

#[test]
fn abstract_methods_merged_by_override_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;import java.util.function.*;
class C { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { V get(String k); }
interface I1<V> extends I0<V> { V get(V k); }
interface I2<V> { V get(V k) throws java.io.IOException; }
static abstract class ZC implements I0<String>, I1<String>, I2<String> {}
static void u(ZC c) throws Exception {
var v = c.get("k"); System.out.println(v);
} }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;import java.util.function.*;
class C { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { int get(V k); }
interface I1<V> { <Q> int get(V k) throws java.io.IOException; }
interface I2 { int get(String k); }
static abstract class ZC implements I0<String>, I1<String>, I2 {}
static void u(ZC c) throws Exception {
Fn<String> s = c::get;
} }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0 { <Q> List<Q> g(String s); } interface I1 { <Q> List<Q> g(String s); } interface I2 { Iterable<? extends String> g(String s); }
static abstract class ZC implements I0, I1, I2 {} static void u(ZC c){ c.g("a").toString(); }
}
"#,
        &[
            (
                3,
                23,
                r#"ZC"#,
                r#"The return types are incompatible for the inherited methods C.I0.g(String), C.I1.g(String), C.I2.g(String)"#,
            ),
            (
                3,
                74,
                r#"g"#,
                r#"The method g(String) is ambiguous for the type C.ZC"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0<X> { <Q> List<Q> g(); } interface I1<X> { <Q> List<Q> g(); } interface I2<X> { Iterable<X> g(); }
static abstract class ZC implements I0<String>, I1<List<String>>, I2<String> {} static void u(ZC c){ List<String> l=c.g(); }
}
"#,
        &[
            (
                3,
                23,
                r#"ZC"#,
                r#"The return types are incompatible for the inherited methods C.I0<String>.g(), C.I1<List<String>>.g(), C.I2<String>.g()"#,
            ),
            (
                3,
                119,
                r#"g"#,
                r#"The method g() is ambiguous for the type C.ZC"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0<X> { <Q> List<Q> g(X s); } interface I1<X> { List<String> g(X s); } interface I2 { Object g(String s); }
static <Z extends I0<String>&I1<String>&I2> void u(Z c){ c.g("a").toString(); }
}
"#,
        &[(
            3,
            60,
            r#"g"#,
            r#"The method g(String) is ambiguous for the type Z"#,
        )],
    );
}

#[test]
fn type_variable_members_keep_declared_returns_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;import java.util.function.*;
class C { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { <Q> V get(); }
interface I1<V> { V get(); }

static <Z extends I0<String> & I1<String>> void u(Z c) throws Exception {
String s = c.get();
} }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class C {
 interface A0<V> { V get(); } interface B0<V> { V get(); }
 <Z extends A0<String> & B0<String>> void t0_0(Z c) { String s = c.get(); }
 static abstract class C0_0 implements A0<String>, B0<String> { static void u(C0_0 c) { String s = c.get(); } }
 <Z extends A0<String> & B0<String>> void t0_1(Z c) { c.get(); }
 static abstract class C0_1 implements A0<String>, B0<String> { static void u(C0_1 c) { c.get(); } }
 <Z extends A0<String> & B0<String>> void t0_2(Z c) { Object o = c.get(); }
 static abstract class C0_2 implements A0<String>, B0<String> { static void u(C0_2 c) { Object o = c.get(); } }
 interface A3<V> { V get(); } interface B3<V> { <Q> String get(); }
 <Z extends A3<String> & B3<String>> void t3_0(Z c) { String s = c.get(); }
 static abstract class C3_0 implements A3<String>, B3<String> { static void u(C3_0 c) { String s = c.get(); } }
 <Z extends A3<String> & B3<String>> void t3_1(Z c) { c.get(); }
 static abstract class C3_1 implements A3<String>, B3<String> { static void u(C3_1 c) { c.get(); } }
 <Z extends A3<String> & B3<String>> void t3_2(Z c) { Object o = c.get(); }
 static abstract class C3_2 implements A3<String>, B3<String> { static void u(C3_2 c) { Object o = c.get(); } }
 interface A20<V> { <Q> V get(); } interface B20<V> { V get(); }
 <Z extends A20<String> & B20<String>> void t20_0(Z c) { String s = c.get(); }
 static abstract class C20_0 implements A20<String>, B20<String> { static void u(C20_0 c) { String s = c.get(); } }
 <Z extends A20<String> & B20<String>> void t20_1(Z c) { c.get(); }
 static abstract class C20_1 implements A20<String>, B20<String> { static void u(C20_1 c) { c.get(); } }
 <Z extends A20<String> & B20<String>> void t20_2(Z c) { Object o = c.get(); }
 static abstract class C20_2 implements A20<String>, B20<String> { static void u(C20_2 c) { Object o = c.get(); } }
 interface A26<V> { <Q> V get(); } interface B26<V> { Object get(); }
 <Z extends A26<String> & B26<String>> void t26_0(Z c) { String s = c.get(); }
 static abstract class C26_0 implements A26<String>, B26<String> { static void u(C26_0 c) { String s = c.get(); } }
 <Z extends A26<String> & B26<String>> void t26_1(Z c) { c.get(); }
 static abstract class C26_1 implements A26<String>, B26<String> { static void u(C26_1 c) { c.get(); } }
 <Z extends A26<String> & B26<String>> void t26_2(Z c) { Object o = c.get(); }
 static abstract class C26_2 implements A26<String>, B26<String> { static void u(C26_2 c) { Object o = c.get(); } }
 interface A27<V> { <Q> V get(); } interface B27<V> { List<String> get(); }
 <Z extends A27<String> & B27<String>> void t27_0(Z c) { String s = c.get(); }
 static abstract class C27_0 implements A27<String>, B27<String> { static void u(C27_0 c) { String s = c.get(); } }
 <Z extends A27<String> & B27<String>> void t27_1(Z c) { c.get(); }
 static abstract class C27_1 implements A27<String>, B27<String> { static void u(C27_1 c) { c.get(); } }
 <Z extends A27<String> & B27<String>> void t27_2(Z c) { Object o = c.get(); }
 static abstract class C27_2 implements A27<String>, B27<String> { static void u(C27_2 c) { Object o = c.get(); } }
 interface A28<V> { <Q> V get(); } interface B28<V> { <Q> List<V> get(); }
 <Z extends A28<String> & B28<String>> void t28_0(Z c) { String s = c.get(); }
 static abstract class C28_0 implements A28<String>, B28<String> { static void u(C28_0 c) { String s = c.get(); } }
 <Z extends A28<String> & B28<String>> void t28_1(Z c) { c.get(); }
 static abstract class C28_1 implements A28<String>, B28<String> { static void u(C28_1 c) { c.get(); } }
 <Z extends A28<String> & B28<String>> void t28_2(Z c) { Object o = c.get(); }
 static abstract class C28_2 implements A28<String>, B28<String> { static void u(C28_2 c) { Object o = c.get(); } }
 interface A30<V> { <Q> String get(); } interface B30<V> { V get(); }
 <Z extends A30<String> & B30<String>> void t30_0(Z c) { String s = c.get(); }
 static abstract class C30_0 implements A30<String>, B30<String> { static void u(C30_0 c) { String s = c.get(); } }
 <Z extends A30<String> & B30<String>> void t30_1(Z c) { c.get(); }
 static abstract class C30_1 implements A30<String>, B30<String> { static void u(C30_1 c) { c.get(); } }
 <Z extends A30<String> & B30<String>> void t30_2(Z c) { Object o = c.get(); }
 static abstract class C30_2 implements A30<String>, B30<String> { static void u(C30_2 c) { Object o = c.get(); } }
 interface A33<V> { <Q> String get(); } interface B33<V> { <Q> String get(); }
 <Z extends A33<String> & B33<String>> void t33_0(Z c) { String s = c.get(); }
 static abstract class C33_0 implements A33<String>, B33<String> { static void u(C33_0 c) { String s = c.get(); } }
 <Z extends A33<String> & B33<String>> void t33_1(Z c) { c.get(); }
 static abstract class C33_1 implements A33<String>, B33<String> { static void u(C33_1 c) { c.get(); } }
 <Z extends A33<String> & B33<String>> void t33_2(Z c) { Object o = c.get(); }
 static abstract class C33_2 implements A33<String>, B33<String> { static void u(C33_2 c) { Object o = c.get(); } }
}
"#,
        &[
            (
                11,
                67,
                r#"get"#,
                r#"The method get() is ambiguous for the type Z"#,
            ),
            (
                13,
                56,
                r#"get"#,
                r#"The method get() is ambiguous for the type Z"#,
            ),
            (
                15,
                67,
                r#"get"#,
                r#"The method get() is ambiguous for the type Z"#,
            ),
            (
                25,
                68,
                r#"c.get()"#,
                r#"Type mismatch: cannot convert from Object to String"#,
            ),
            (
                26,
                105,
                r#"get"#,
                r#"The method get() is ambiguous for the type C.C26_0"#,
            ),
            (
                28,
                94,
                r#"get"#,
                r#"The method get() is ambiguous for the type C.C26_1"#,
            ),
            (
                30,
                105,
                r#"get"#,
                r#"The method get() is ambiguous for the type C.C26_2"#,
            ),
            (
                32,
                68,
                r#"c.get()"#,
                r#"Type mismatch: cannot convert from List<String> to String"#,
            ),
            (
                33,
                23,
                r#"C27_0"#,
                r#"The return types are incompatible for the inherited methods C.A27<String>.get(), C.B27<String>.get()"#,
            ),
            (
                33,
                105,
                r#"get"#,
                r#"The method get() is ambiguous for the type C.C27_0"#,
            ),
            (
                35,
                23,
                r#"C27_1"#,
                r#"The return types are incompatible for the inherited methods C.A27<String>.get(), C.B27<String>.get()"#,
            ),
            (
                35,
                94,
                r#"get"#,
                r#"The method get() is ambiguous for the type C.C27_1"#,
            ),
            (
                37,
                23,
                r#"C27_2"#,
                r#"The return types are incompatible for the inherited methods C.A27<String>.get(), C.B27<String>.get()"#,
            ),
            (
                37,
                105,
                r#"get"#,
                r#"The method get() is ambiguous for the type C.C27_2"#,
            ),
            (
                39,
                68,
                r#"c.get()"#,
                r#"Type mismatch: cannot convert from List<String> to String"#,
            ),
            (
                40,
                23,
                r#"C28_0"#,
                r#"The return types are incompatible for the inherited methods C.A28<String>.get(), C.B28<String>.get()"#,
            ),
            (
                40,
                105,
                r#"get"#,
                r#"The method get() is ambiguous for the type C.C28_0"#,
            ),
            (
                42,
                23,
                r#"C28_1"#,
                r#"The return types are incompatible for the inherited methods C.A28<String>.get(), C.B28<String>.get()"#,
            ),
            (
                42,
                94,
                r#"get"#,
                r#"The method get() is ambiguous for the type C.C28_1"#,
            ),
            (
                44,
                23,
                r#"C28_2"#,
                r#"The return types are incompatible for the inherited methods C.A28<String>.get(), C.B28<String>.get()"#,
            ),
            (
                44,
                105,
                r#"get"#,
                r#"The method get() is ambiguous for the type C.C28_2"#,
            ),
            (
                46,
                70,
                r#"get"#,
                r#"The method get() is ambiguous for the type Z"#,
            ),
            (
                48,
                59,
                r#"get"#,
                r#"The method get() is ambiguous for the type Z"#,
            ),
            (
                50,
                70,
                r#"get"#,
                r#"The method get() is ambiguous for the type Z"#,
            ),
        ],
    );
}

#[test]
fn operand_and_functional_interface_positions_like_ecj() {
    exact(
        "25",
        r#"import java.util.*; import java.util.function.*; import java.lang.annotation.*;
@FunctionalInterface
interface C<T, U> { }
@Documented @FunctionalInterface interface Eb { void a(); void b(); }
/** x */
@FunctionalInterface
@Documented
abstract class Ec<T> { @FunctionalInterface interface In<X extends Number> { } @FunctionalInterface public interface Io<Z> { int a(); int b(); default int c() { return 1; } } }
class Ed<K, V> {
  K<V> a; K<K, V> b; List<K<V>> c; void m(K<V> p) { K<V> l; }
  @K int d; @String int e; @Ed int f; @K void n() { @K int z; }
  void o(int i, boolean b, String s, long l) {
    if (b & i) { } if (b == b & i) { } if ((b == b) & i) { } if (!b & (i)) { } if (i < 1 & i & b) { } boolean q = (i) && b; q = b || i > 1 || i; q = (i + 1) || (b); q = s * 2 > 1; q = (s) < i; q = s == i; q = i + 1 != s; int r = (i) * s; r = -(b); r = i * (s + 1) * l; r = (b & (i)); q = i == 1 && i; r = 1 + (s) * 2; q = (s.length() & b); q = foo() & i; q = (foo()) & (i); }
  boolean foo() { return true; }
  void p(List<? extends K> a, List<? super K> b, Map<? extends K, ? super V> m, Function<K, ? super V> f) {
    List<? super K> x = a; Iterator<? super K> i = a.iterator(); for (Map.Entry<? extends K, ? extends V> e : m.entrySet()) { } String s = m.entrySet(); s = a.iterator(); Function<K, ? extends V> g = f; List<K> k = a; for (String t : a) { } for (List<K> t : m.keySet()) { } String u = a; K v = b.get(0); s = a.get(0); s = b; }
  Iterator<? super K> r(List<? extends K> a) { if (a == null) return a; return a.iterator(); }
  K s1(List<? extends K> a) { return new ArrayList<>(a); } String s2(List<? extends K> a) { return new ArrayList<>(a); } String s3() { return new ArrayList<>(); } Set<K> s4() { return new ArrayList<>(); } int s5() { return new HashMap<>(); }
}
"#,
        &[
            (
                3,
                11,
                r#"C"#,
                r#"Invalid '@FunctionalInterface' annotation; C<T,U> is not a functional interface"#,
            ),
            (
                4,
                1,
                r#"@Documented"#,
                r#"The annotation @Documented is disallowed for this location"#,
            ),
            (
                4,
                44,
                r#"Eb"#,
                r#"Invalid '@FunctionalInterface' annotation; Eb is not a functional interface"#,
            ),
            (
                7,
                1,
                r#"@Documented"#,
                r#"The annotation @Documented is disallowed for this location"#,
            ),
            (
                8,
                16,
                r#"Ec"#,
                r#"Invalid '@FunctionalInterface' annotation; Ec<T> is not a functional interface"#,
            ),
            (
                8,
                55,
                r#"In"#,
                r#"Invalid '@FunctionalInterface' annotation; Ec.In<X> is not a functional interface"#,
            ),
            (
                8,
                118,
                r#"Io"#,
                r#"Invalid '@FunctionalInterface' annotation; Ec.Io<Z> is not a functional interface"#,
            ),
            (
                10,
                1,
                r#"K"#,
                r#"The type K is not generic; it cannot be parameterized with arguments <V>"#,
            ),
            (
                10,
                9,
                r#"K"#,
                r#"The type K is not generic; it cannot be parameterized with arguments <K, V>"#,
            ),
            (
                10,
                25,
                r#"K"#,
                r#"The type K is not generic; it cannot be parameterized with arguments <V>"#,
            ),
            (
                10,
                41,
                r#"K"#,
                r#"The type K is not generic; it cannot be parameterized with arguments <V>"#,
            ),
            (
                10,
                51,
                r#"K"#,
                r#"The type K is not generic; it cannot be parameterized with arguments <V>"#,
            ),
            (11, 2, r#"K"#, r#"K is not an annotation type"#),
            (11, 12, r#"String"#, r#"String is not an annotation type"#),
            (11, 27, r#"Ed"#, r#"Ed is not an annotation type"#),
            (11, 38, r#"K"#, r#"K is not an annotation type"#),
            (11, 52, r#"K"#, r#"K is not an annotation type"#),
            (
                13,
                5,
                r#"b & i"#,
                r#"The operator & is undefined for the argument type(s) boolean, int"#,
            ),
            (
                13,
                20,
                r#"b == b & i"#,
                r#"The operator & is undefined for the argument type(s) boolean, int"#,
            ),
            (
                13,
                40,
                r#"(b == b) & i"#,
                r#"The operator & is undefined for the argument type(s) boolean, int"#,
            ),
            (
                13,
                62,
                r#"!b & (i)"#,
                r#"The operator & is undefined for the argument type(s) boolean, int"#,
            ),
            (
                13,
                80,
                r#"i < 1 & i"#,
                r#"The operator & is undefined for the argument type(s) boolean, int"#,
            ),
            (
                13,
                111,
                r#"(i) && b"#,
                r#"The operator && is undefined for the argument type(s) int, boolean"#,
            ),
            (
                13,
                125,
                r#"b || i > 1 || i"#,
                r#"The operator || is undefined for the argument type(s) boolean, int"#,
            ),
            (
                13,
                146,
                r#"(i + 1) || (b)"#,
                r#"The operator || is undefined for the argument type(s) int, boolean"#,
            ),
            (
                13,
                166,
                r#"s * 2"#,
                r#"The operator * is undefined for the argument type(s) String, int"#,
            ),
            (
                13,
                181,
                r#"(s) < i"#,
                r#"The operator < is undefined for the argument type(s) String, int"#,
            ),
            (
                13,
                194,
                r#"s == i"#,
                r#"Incompatible operand types String and int"#,
            ),
            (
                13,
                206,
                r#"i + 1 != s"#,
                r#"Incompatible operand types int and String"#,
            ),
            (
                13,
                226,
                r#"(i) * s"#,
                r#"The operator * is undefined for the argument type(s) int, String"#,
            ),
            (
                13,
                239,
                r#"-(b)"#,
                r#"The operator - is undefined for the argument type(s) boolean"#,
            ),
            (
                13,
                249,
                r#"i * (s + 1)"#,
                r#"The operator * is undefined for the argument type(s) int, String"#,
            ),
            (
                13,
                270,
                r#"(b & (i))"#,
                r#"The operator & is undefined for the argument type(s) boolean, int"#,
            ),
            (
                13,
                285,
                r#"i == 1 && i"#,
                r#"The operator && is undefined for the argument type(s) boolean, int"#,
            ),
            (
                13,
                306,
                r#"(s) * 2"#,
                r#"The operator * is undefined for the argument type(s) String, int"#,
            ),
            (
                13,
                319,
                r#"(s.length() & b)"#,
                r#"The operator & is undefined for the argument type(s) int, boolean"#,
            ),
            (
                13,
                341,
                r#"foo() & i"#,
                r#"The operator & is undefined for the argument type(s) boolean, int"#,
            ),
            (
                13,
                356,
                r#"(foo()) & (i)"#,
                r#"The operator & is undefined for the argument type(s) boolean, int"#,
            ),
            (
                16,
                21,
                r#"a"#,
                r#"Type mismatch: cannot convert from List<capture#1-of ? extends K> to List<? super K>"#,
            ),
            (
                16,
                48,
                r#"a.iterator()"#,
                r#"Type mismatch: cannot convert from Iterator<capture#2-of ? extends K> to Iterator<? super K>"#,
            ),
            (
                16,
                107,
                r#"m.entrySet()"#,
                r#"Type mismatch: cannot convert from element type Map.Entry<capture#3-of ? extends K,capture#4-of ? super V> to Map.Entry<? extends K,? extends V>"#,
            ),
            (
                16,
                136,
                r#"m.entrySet()"#,
                r#"Type mismatch: cannot convert from Set<Map.Entry<capture#5-of ? extends K,capture#6-of ? super V>> to String"#,
            ),
            (
                16,
                154,
                r#"a.iterator()"#,
                r#"Type mismatch: cannot convert from Iterator<capture#7-of ? extends K> to String"#,
            ),
            (
                16,
                197,
                r#"f"#,
                r#"Type mismatch: cannot convert from Function<K,capture#8-of ? super V> to Function<K,? extends V>"#,
            ),
            (
                16,
                212,
                r#"a"#,
                r#"Type mismatch: cannot convert from List<capture#9-of ? extends K> to List<K>"#,
            ),
            (
                16,
                231,
                r#"a"#,
                r#"Type mismatch: cannot convert from element type capture#10-of ? extends K to String"#,
            ),
            (
                16,
                255,
                r#"m.keySet()"#,
                r#"Type mismatch: cannot convert from element type capture#11-of ? extends K to List<K>"#,
            ),
            (
                16,
                282,
                r#"a"#,
                r#"Type mismatch: cannot convert from List<capture#13-of ? extends K> to String"#,
            ),
            (
                16,
                291,
                r#"b.get(0)"#,
                r#"Type mismatch: cannot convert from capture#14-of ? super K to K"#,
            ),
            (
                16,
                305,
                r#"a.get(0)"#,
                r#"Type mismatch: cannot convert from capture#15-of ? extends K to String"#,
            ),
            (
                16,
                319,
                r#"b"#,
                r#"Type mismatch: cannot convert from List<capture#16-of ? super K> to String"#,
            ),
            (
                17,
                68,
                r#"a"#,
                r#"Type mismatch: cannot convert from List<capture#18-of ? extends K> to Iterator<? super K>"#,
            ),
            (
                17,
                78,
                r#"a.iterator()"#,
                r#"Type mismatch: cannot convert from Iterator<capture#19-of ? extends K> to Iterator<? super K>"#,
            ),
            (
                18,
                36,
                r#"new ArrayList<>(a)"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                18,
                98,
                r#"new ArrayList<>(a)"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                18,
                141,
                r#"new ArrayList<>()"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                18,
                183,
                r#"new ArrayList<>()"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                18,
                222,
                r#"new HashMap<>()"#,
                r#"Cannot infer type arguments for HashMap<>"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C<K> { static void f(List<String> s) { } static void g(String s) { } static <T> void h(T t, List<T> u) { } static <T> T id(T t) { return t; }
  void a(List<? extends K> a, boolean b) { String s = new ArrayList<>(); s = new ArrayList<>(a); K k = new ArrayList<>(a); List<K> l = b ? new HashMap<>() : null; g(b ? new ArrayList<>() : null); String t = (new ArrayList<>()); String u = (String) new ArrayList<>(); int i = new ArrayList<>(1); String[] w = { new ArrayList<>() }; List<String> x = new ArrayList<>(a); String y = id(new ArrayList<>()); java.util.function.Supplier<String> z = () -> new ArrayList<>(); String s2 = new ArrayList<>() { }; Set<String> v = new HashSet<>(l); }
  String b() { return new ArrayList<>() { }; } Set<K> c(boolean b) { return b ? new ArrayList<>() : null; } K d(int i) { return switch (i) { default -> new ArrayList<>(); }; }
}
"#,
        &[
            (
                3,
                53,
                r#"new ArrayList<>()"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                76,
                r#"new ArrayList<>(a)"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                102,
                r#"new ArrayList<>(a)"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                138,
                r#"new HashMap<>()"#,
                r#"Cannot infer type arguments for HashMap<>"#,
            ),
            (
                3,
                162,
                r#"g"#,
                r#"The method g(String) in the type C<K> is not applicable for the arguments ((b ? new ArrayList<>() : null))"#,
            ),
            (
                3,
                168,
                r#"new ArrayList<>()"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                206,
                r#"(new ArrayList<>())"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                238,
                r#"(String) new ArrayList<>()"#,
                r#"Cannot cast from ArrayList<Object> to String"#,
            ),
            (
                3,
                274,
                r#"new ArrayList<>(1)"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                309,
                r#"new ArrayList<>()"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                347,
                r#"new ArrayList<>(a)"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                378,
                r#"id(new ArrayList<>())"#,
                r#"Type mismatch: cannot convert from ArrayList<Object> to String"#,
            ),
            (
                3,
                447,
                r#"new ArrayList<>()"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                478,
                r#"new ArrayList<>() { }"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                3,
                517,
                r#"new HashSet<>(l)"#,
                r#"Cannot infer type arguments for HashSet<>"#,
            ),
            (
                4,
                21,
                r#"new ArrayList<>() { }"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                4,
                79,
                r#"new ArrayList<>()"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                4,
                151,
                r#"new ArrayList<>()"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.lang.annotation.*;
class C<Q> { @Q int w; @Q static int y; <T> void m() { @T int d; } @String int s; }
"#,
        &[
            (2, 15, r#"Q"#, r#"Q is not an annotation type"#),
            (
                2,
                25,
                r#"Q"#,
                r#"Cannot make a static reference to the non-static type Q"#,
            ),
            (2, 57, r#"T"#, r#"T is not an annotation type"#),
            (2, 69, r#"String"#, r#"String is not an annotation type"#),
        ],
    );
}

#[test]
fn abstract_methods_chosen_with_the_target_type_like_ecj() {
    exact(
        "25",
        r#"class C {
 static class P { <Q extends Number> Q g(String s) { return null; } String g(Object s) { return "o"; } }
 interface I { <Q extends Number> Q g(String s); String g(Object s); }
 interface A { String h(String s); } interface B { <Q extends Number> Q h(String s); }
 static abstract class ZC implements A, B { }
 static <X> X id(X x) { return x; } static void st(String s) { }
 void a(P p) { String s = p.g("a"); }
 void b(I p) { String s = p.g("a"); }
 void c(ZC p) { String s = id(p.h("a")); }
 void d(ZC p) { st(p.h("a")); }
 String e(ZC p) { return p.h("a"); }
 void f(ZC p) { String s = true ? p.h("a") : ""; }
 void g(ZC p) { String s = (p.h("a")); }
 void h(ZC p) { String s; s = p.h("a"); }
 void i(ZC p) { java.util.function.Supplier<String> s = () -> p.h("a"); }
 void k(ZC p) { String s = "" + p.h("a"); }
 void l(ZC p) { String s = (String) p.h("a"); }
 void m(ZC p) { String[] s = { p.h("a") }; }
 <Z extends A & B> void n(Z p) { String s = p.h("a"); }
 void o(ZC p) { int s = p.h("a"); }
 void q(ZC p) { CharSequence s = p.h("a"); }
 void r(ZC p) { Thread s = p.h("a"); }
 <Z extends B & A> String t(Z p) { return switch (1) { default -> p.h("a"); }; }
}
"#,
        &[
            (
                7,
                26,
                r#"p.g("a")"#,
                r#"Type mismatch: cannot convert from Number to String"#,
            ),
            (
                8,
                26,
                r#"p.g("a")"#,
                r#"Type mismatch: cannot convert from Number to String"#,
            ),
            (
                9,
                32,
                r#"h"#,
                r#"The method h(String) is ambiguous for the type C.ZC"#,
            ),
            (
                10,
                21,
                r#"h"#,
                r#"The method h(String) is ambiguous for the type C.ZC"#,
            ),
            (
                16,
                34,
                r#"h"#,
                r#"The method h(String) is ambiguous for the type C.ZC"#,
            ),
            (
                17,
                38,
                r#"h"#,
                r#"The method h(String) is ambiguous for the type C.ZC"#,
            ),
            (
                20,
                26,
                r#"h"#,
                r#"The method h(String) is ambiguous for the type C.ZC"#,
            ),
            (
                21,
                35,
                r#"h"#,
                r#"The method h(String) is ambiguous for the type C.ZC"#,
            ),
            (
                22,
                27,
                r#"p.h("a")"#,
                r#"Type mismatch: cannot convert from String to Thread"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface I0 { <Q> List<Q> g(String s); } interface I1<X> { X g(String s); } interface I2 { <Q> List<Q> g(String s); }
static <Z extends I0&I1<List<String>>&I2> void u(Z c){ c.g("a").size(); }
}
"#,
        &[(
            3,
            58,
            r#"g"#,
            r#"The method g(String) is ambiguous for the type Z"#,
        )],
    );
}

#[test]
fn nested_wildcards_in_bounds_like_ecj() {
    exact(
        "25",
        r#"class C { static class G<X extends Comparable<? super X>> {} G<? extends Integer> a; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class C { interface Range<ZC extends Comparable<? super ZC>> { ZC lo(); } static int w(Range<? extends String> r){ return r.lo().length(); } static Map<String, Range<? extends java.time.LocalDate>> m; }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { static class G<X extends Object & Comparable<? super X>> {} G<? extends Thread.State> a; }
"#,
        &[],
    );
    exact(
        "25",
        r#"class C { static class G<X extends Comparable<? super X>> {} G<? extends java.sql.Timestamp> a; G<? extends java.util.Date> b; }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*;
class C<N extends Number, M extends N, V extends Runnable, ZC extends Comparable<ZC>, E extends Enum<E>> {
  static class G<Y extends Comparable<Y>, X extends Comparable<? super Y>> { } static class H<X extends List<?>> { } static class I<X extends List<String>> { } static class J<Y, X extends Y> { } static class K<X extends Comparable<Y>, Y> { } static class L<X extends Y, Y extends Enum<Y>> { }
  G<? extends V, ? extends ZC> g1; G<? extends N, ? extends ZC> g2; H<? super List> h1; H<? super M> h2; I<? super List> i1; I<? extends List<N>> i2; I<? super M> i3; J<Thread.State, ? extends M> j1; L<? extends ZC, Thread.State> l1; K<? extends E, Integer> k1; K<? extends E, ? extends Thread.State> k2; K<? super M, ?> k3;
}
"#,
        &[
            (
                4,
                89,
                r#"? super M"#,
                r#"Bound mismatch: The type ? super M is not a valid substitute for the bounded parameter <X extends List<?>> of the type C.H<X>"#,
            ),
            (
                4,
                106,
                r#"? super List"#,
                r#"Bound mismatch: The type ? super List is not a valid substitute for the bounded parameter <X extends List<String>> of the type C.I<X>"#,
            ),
            (
                4,
                126,
                r#"? extends List"#,
                r#"Bound mismatch: The type ? extends List<N> is not a valid substitute for the bounded parameter <X extends List<String>> of the type C.I<X>"#,
            ),
            (
                4,
                151,
                r#"? super M"#,
                r#"Bound mismatch: The type ? super M is not a valid substitute for the bounded parameter <X extends List<String>> of the type C.I<X>"#,
            ),
            (
                4,
                235,
                r#"? extends E"#,
                r#"Bound mismatch: The type ? extends E is not a valid substitute for the bounded parameter <X extends Comparable<Y>> of the type C.K<X,Y>"#,
            ),
            (
                4,
                306,
                r#"? super M"#,
                r#"Bound mismatch: The type ? super M is not a valid substitute for the bounded parameter <X extends Comparable<Y>> of the type C.K<X,Y>"#,
            ),
        ],
    );
}

#[test]
fn wildcards_against_wildcard_bounds_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class C<ZC extends Comparable<ZC>, V extends Number> {
 static class Base { } interface Itf { } static final class Fin { } interface E<X extends Y, Y> { }
 E<? extends Number, ?> f0;
 E<? extends Number, ? super Integer> f1;
 E<? extends Number, ? extends Number> f2;
 E<? extends Number, ? extends Itf> f3;
 E<? extends Number, ? extends Base> f4;
 E<? extends Number, ? super Fin> f5;
 E<? extends Number, ? extends ZC> f6;
 E<? extends Number, ? super List<String>> f7;
 E<? extends Number, ? super Object> f8;
 E<? extends Integer, ?> f9;
 E<? extends Integer, ? super Integer> f10;
 E<? extends Integer, ? extends Number> f11;
 E<? extends Integer, ? extends Itf> f12;
 E<? extends Integer, ? extends Base> f13;
 E<? extends Integer, ? super Fin> f14;
 E<? extends Integer, ? extends ZC> f15;
 E<? extends Integer, ? super List<String>> f16;
 E<? extends Integer, ? super Object> f17;
 E<? extends Itf, ?> f18;
 E<? extends Itf, ? super Integer> f19;
 E<? extends Itf, ? extends Number> f20;
 E<? extends Itf, ? extends Itf> f21;
 E<? extends Itf, ? extends Base> f22;
 E<? extends Itf, ? super Fin> f23;
 E<? extends Itf, ? extends ZC> f24;
 E<? extends Itf, ? super List<String>> f25;
 E<? extends Itf, ? super Object> f26;
 E<? extends Base, ?> f27;
 E<? extends Base, ? super Integer> f28;
 E<? extends Base, ? extends Number> f29;
 E<? extends Base, ? extends Itf> f30;
 E<? extends Base, ? extends Base> f31;
 E<? extends Base, ? super Fin> f32;
 E<? extends Base, ? extends ZC> f33;
 E<? extends Base, ? super List<String>> f34;
 E<? extends Base, ? super Object> f35;
 E<? extends Fin, ?> f36;
 E<? extends Fin, ? super Integer> f37;
 E<? extends Fin, ? extends Number> f38;
 E<? extends Fin, ? extends Itf> f39;
 E<? extends Fin, ? extends Base> f40;
 E<? extends Fin, ? super Fin> f41;
 E<? extends Fin, ? extends ZC> f42;
 E<? extends Fin, ? super List<String>> f43;
 E<? extends Fin, ? super Object> f44;
 E<? extends ZC, ?> f45;
 E<? extends ZC, ? super Integer> f46;
 E<? extends ZC, ? extends Number> f47;
 E<? extends ZC, ? extends Itf> f48;
 E<? extends ZC, ? extends Base> f49;
 E<? extends ZC, ? super Fin> f50;
 E<? extends ZC, ? extends ZC> f51;
 E<? extends ZC, ? super List<String>> f52;
 E<? extends ZC, ? super Object> f53;
 E<? extends V, ?> f54;
 E<? extends V, ? super Integer> f55;
 E<? extends V, ? extends Number> f56;
 E<? extends V, ? extends Itf> f57;
 E<? extends V, ? extends Base> f58;
 E<? extends V, ? super Fin> f59;
 E<? extends V, ? extends ZC> f60;
 E<? extends V, ? super List<String>> f61;
 E<? extends V, ? super Object> f62;
 E<? extends List<String>, ?> f63;
 E<? extends List<String>, ? super Integer> f64;
 E<? extends List<String>, ? extends Number> f65;
 E<? extends List<String>, ? extends Itf> f66;
 E<? extends List<String>, ? extends Base> f67;
 E<? extends List<String>, ? super Fin> f68;
 E<? extends List<String>, ? extends ZC> f69;
 E<? extends List<String>, ? super List<String>> f70;
 E<? extends List<String>, ? super Object> f71;
 E<? extends Object, ?> f72;
 E<? extends Object, ? super Integer> f73;
 E<? extends Object, ? extends Number> f74;
 E<? extends Object, ? extends Itf> f75;
 E<? extends Object, ? extends Base> f76;
 E<? extends Object, ? super Fin> f77;
 E<? extends Object, ? extends ZC> f78;
 E<? extends Object, ? super List<String>> f79;
 E<? extends Object, ? super Object> f80;
}
"#,
        &[
            (
                4,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                5,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                7,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                8,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                9,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                10,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                11,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                12,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                13,
                3,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                14,
                3,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                15,
                3,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                16,
                3,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                17,
                3,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                18,
                3,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                19,
                3,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                20,
                3,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                21,
                3,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                31,
                3,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                32,
                3,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                33,
                3,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                34,
                3,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                36,
                3,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                37,
                3,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                38,
                3,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                39,
                3,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                40,
                3,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                41,
                3,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                42,
                3,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                43,
                3,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                44,
                3,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                45,
                3,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                46,
                3,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                47,
                3,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                48,
                3,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                51,
                3,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                52,
                3,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                53,
                3,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                58,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                59,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                60,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                61,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                62,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                63,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                64,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                65,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                66,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C<ZC extends Comparable<ZC>, V extends Number> {
 static class Base { } interface Itf { } static final class Fin { } interface E<Y, X extends Y> { }
 E<?, ? extends Number> f0;
 E<? super Integer, ? extends Number> f1;
 E<? extends Number, ? extends Number> f2;
 E<? extends Itf, ? extends Number> f3;
 E<? extends Base, ? extends Number> f4;
 E<? super Fin, ? extends Number> f5;
 E<? extends ZC, ? extends Number> f6;
 E<? super List<String>, ? extends Number> f7;
 E<? super Object, ? extends Number> f8;
 E<?, ? extends Integer> f9;
 E<? super Integer, ? extends Integer> f10;
 E<? extends Number, ? extends Integer> f11;
 E<? extends Itf, ? extends Integer> f12;
 E<? extends Base, ? extends Integer> f13;
 E<? super Fin, ? extends Integer> f14;
 E<? extends ZC, ? extends Integer> f15;
 E<? super List<String>, ? extends Integer> f16;
 E<? super Object, ? extends Integer> f17;
 E<?, ? extends Itf> f18;
 E<? super Integer, ? extends Itf> f19;
 E<? extends Number, ? extends Itf> f20;
 E<? extends Itf, ? extends Itf> f21;
 E<? extends Base, ? extends Itf> f22;
 E<? super Fin, ? extends Itf> f23;
 E<? extends ZC, ? extends Itf> f24;
 E<? super List<String>, ? extends Itf> f25;
 E<? super Object, ? extends Itf> f26;
 E<?, ? extends Base> f27;
 E<? super Integer, ? extends Base> f28;
 E<? extends Number, ? extends Base> f29;
 E<? extends Itf, ? extends Base> f30;
 E<? extends Base, ? extends Base> f31;
 E<? super Fin, ? extends Base> f32;
 E<? extends ZC, ? extends Base> f33;
 E<? super List<String>, ? extends Base> f34;
 E<? super Object, ? extends Base> f35;
 E<?, ? extends Fin> f36;
 E<? super Integer, ? extends Fin> f37;
 E<? extends Number, ? extends Fin> f38;
 E<? extends Itf, ? extends Fin> f39;
 E<? extends Base, ? extends Fin> f40;
 E<? super Fin, ? extends Fin> f41;
 E<? extends ZC, ? extends Fin> f42;
 E<? super List<String>, ? extends Fin> f43;
 E<? super Object, ? extends Fin> f44;
 E<?, ? extends ZC> f45;
 E<? super Integer, ? extends ZC> f46;
 E<? extends Number, ? extends ZC> f47;
 E<? extends Itf, ? extends ZC> f48;
 E<? extends Base, ? extends ZC> f49;
 E<? super Fin, ? extends ZC> f50;
 E<? extends ZC, ? extends ZC> f51;
 E<? super List<String>, ? extends ZC> f52;
 E<? super Object, ? extends ZC> f53;
 E<?, ? extends V> f54;
 E<? super Integer, ? extends V> f55;
 E<? extends Number, ? extends V> f56;
 E<? extends Itf, ? extends V> f57;
 E<? extends Base, ? extends V> f58;
 E<? super Fin, ? extends V> f59;
 E<? extends ZC, ? extends V> f60;
 E<? super List<String>, ? extends V> f61;
 E<? super Object, ? extends V> f62;
 E<?, ? extends List<String>> f63;
 E<? super Integer, ? extends List<String>> f64;
 E<? extends Number, ? extends List<String>> f65;
 E<? extends Itf, ? extends List<String>> f66;
 E<? extends Base, ? extends List<String>> f67;
 E<? super Fin, ? extends List<String>> f68;
 E<? extends ZC, ? extends List<String>> f69;
 E<? super List<String>, ? extends List<String>> f70;
 E<? super Object, ? extends List<String>> f71;
 E<?, ? extends Object> f72;
 E<? super Integer, ? extends Object> f73;
 E<? extends Number, ? extends Object> f74;
 E<? extends Itf, ? extends Object> f75;
 E<? extends Base, ? extends Object> f76;
 E<? super Fin, ? extends Object> f77;
 E<? extends ZC, ? extends Object> f78;
 E<? super List<String>, ? extends Object> f79;
 E<? super Object, ? extends Object> f80;
}
"#,
        &[
            (
                4,
                6,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                5,
                20,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                7,
                18,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                8,
                19,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                9,
                16,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                10,
                17,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                11,
                25,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                12,
                19,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                13,
                6,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                14,
                20,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                15,
                21,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                16,
                18,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                17,
                19,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                18,
                16,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                19,
                17,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                20,
                25,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                21,
                19,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                31,
                6,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                32,
                20,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                33,
                21,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                34,
                18,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                36,
                16,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                37,
                17,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                38,
                25,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                39,
                19,
                r#"? extends Base"#,
                r#"Bound mismatch: The type ? extends C.Base is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                40,
                6,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                41,
                20,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                42,
                21,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                43,
                18,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                44,
                19,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                45,
                16,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                46,
                17,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                47,
                25,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                48,
                19,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                51,
                21,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                52,
                18,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                53,
                19,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                58,
                6,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                59,
                20,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                60,
                21,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                61,
                18,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                62,
                19,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                63,
                16,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                64,
                17,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                65,
                25,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                66,
                19,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C<T, ZC extends Comparable<ZC>, V extends Number, W extends V> {
 interface Itf { } interface E<Y, X extends Y> { }
 E<? super T, ? extends T> f0;
 E<? super ZC, ? extends T> f1;
 E<? super V, ? extends T> f2;
 E<? super W, ? extends T> f3;
 E<? super Number, ? extends T> f4;
 E<? super List<T>, ? extends T> f5;
 E<? super Itf, ? extends T> f6;
 E<? super T[], ? extends T> f7;
 E<? super Integer[], ? extends T> f8;
 E<? super T, ? extends ZC> f9;
 E<? super ZC, ? extends ZC> f10;
 E<? super V, ? extends ZC> f11;
 E<? super W, ? extends ZC> f12;
 E<? super Number, ? extends ZC> f13;
 E<? super List<T>, ? extends ZC> f14;
 E<? super Itf, ? extends ZC> f15;
 E<? super T[], ? extends ZC> f16;
 E<? super Integer[], ? extends ZC> f17;
 E<? super T, ? extends V> f18;
 E<? super ZC, ? extends V> f19;
 E<? super V, ? extends V> f20;
 E<? super W, ? extends V> f21;
 E<? super Number, ? extends V> f22;
 E<? super List<T>, ? extends V> f23;
 E<? super Itf, ? extends V> f24;
 E<? super T[], ? extends V> f25;
 E<? super Integer[], ? extends V> f26;
 E<? super T, ? extends W> f27;
 E<? super ZC, ? extends W> f28;
 E<? super V, ? extends W> f29;
 E<? super W, ? extends W> f30;
 E<? super Number, ? extends W> f31;
 E<? super List<T>, ? extends W> f32;
 E<? super Itf, ? extends W> f33;
 E<? super T[], ? extends W> f34;
 E<? super Integer[], ? extends W> f35;
 E<? super T, ? extends Number> f36;
 E<? super ZC, ? extends Number> f37;
 E<? super V, ? extends Number> f38;
 E<? super W, ? extends Number> f39;
 E<? super Number, ? extends Number> f40;
 E<? super List<T>, ? extends Number> f41;
 E<? super Itf, ? extends Number> f42;
 E<? super T[], ? extends Number> f43;
 E<? super Integer[], ? extends Number> f44;
 E<? super T, ? extends List<T>> f45;
 E<? super ZC, ? extends List<T>> f46;
 E<? super V, ? extends List<T>> f47;
 E<? super W, ? extends List<T>> f48;
 E<? super Number, ? extends List<T>> f49;
 E<? super List<T>, ? extends List<T>> f50;
 E<? super Itf, ? extends List<T>> f51;
 E<? super T[], ? extends List<T>> f52;
 E<? super Integer[], ? extends List<T>> f53;
 E<? super T, ? extends Itf> f54;
 E<? super ZC, ? extends Itf> f55;
 E<? super V, ? extends Itf> f56;
 E<? super W, ? extends Itf> f57;
 E<? super Number, ? extends Itf> f58;
 E<? super List<T>, ? extends Itf> f59;
 E<? super Itf, ? extends Itf> f60;
 E<? super T[], ? extends Itf> f61;
 E<? super Integer[], ? extends Itf> f62;
 E<? super T, ? extends T[]> f63;
 E<? super ZC, ? extends T[]> f64;
 E<? super V, ? extends T[]> f65;
 E<? super W, ? extends T[]> f66;
 E<? super Number, ? extends T[]> f67;
 E<? super List<T>, ? extends T[]> f68;
 E<? super Itf, ? extends T[]> f69;
 E<? super T[], ? extends T[]> f70;
 E<? super Integer[], ? extends T[]> f71;
 E<? super T, ? extends Integer[]> f72;
 E<? super ZC, ? extends Integer[]> f73;
 E<? super V, ? extends Integer[]> f74;
 E<? super W, ? extends Integer[]> f75;
 E<? super Number, ? extends Integer[]> f76;
 E<? super List<T>, ? extends Integer[]> f77;
 E<? super Itf, ? extends Integer[]> f78;
 E<? super T[], ? extends Integer[]> f79;
 E<? super Integer[], ? extends Integer[]> f80;
}
"#,
        &[
            (
                22,
                14,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                23,
                15,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                24,
                14,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                25,
                14,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                26,
                19,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                27,
                20,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                28,
                16,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                29,
                16,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                30,
                22,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                40,
                14,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                41,
                15,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                42,
                14,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                43,
                14,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                44,
                19,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                45,
                20,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                46,
                16,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                47,
                16,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                48,
                22,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                67,
                14,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                68,
                15,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                69,
                14,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                70,
                14,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                71,
                19,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                72,
                20,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                73,
                16,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                75,
                22,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                76,
                14,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                77,
                15,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                78,
                14,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                79,
                14,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                80,
                19,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                81,
                20,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                82,
                16,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
            (
                83,
                16,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<Y,X>"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*;
class C<T, ZC extends Comparable<ZC>, V extends Number, W extends V> {
 interface Itf { } interface E<X extends Y, Y> { }
 E<? extends T, ? super T> f0;
 E<? extends T, ? super ZC> f1;
 E<? extends T, ? super V> f2;
 E<? extends T, ? super W> f3;
 E<? extends T, ? super Number> f4;
 E<? extends T, ? super List<T>> f5;
 E<? extends T, ? super Itf> f6;
 E<? extends T, ? super T[]> f7;
 E<? extends T, ? super Integer[]> f8;
 E<? extends ZC, ? super T> f9;
 E<? extends ZC, ? super ZC> f10;
 E<? extends ZC, ? super V> f11;
 E<? extends ZC, ? super W> f12;
 E<? extends ZC, ? super Number> f13;
 E<? extends ZC, ? super List<T>> f14;
 E<? extends ZC, ? super Itf> f15;
 E<? extends ZC, ? super T[]> f16;
 E<? extends ZC, ? super Integer[]> f17;
 E<? extends V, ? super T> f18;
 E<? extends V, ? super ZC> f19;
 E<? extends V, ? super V> f20;
 E<? extends V, ? super W> f21;
 E<? extends V, ? super Number> f22;
 E<? extends V, ? super List<T>> f23;
 E<? extends V, ? super Itf> f24;
 E<? extends V, ? super T[]> f25;
 E<? extends V, ? super Integer[]> f26;
 E<? extends W, ? super T> f27;
 E<? extends W, ? super ZC> f28;
 E<? extends W, ? super V> f29;
 E<? extends W, ? super W> f30;
 E<? extends W, ? super Number> f31;
 E<? extends W, ? super List<T>> f32;
 E<? extends W, ? super Itf> f33;
 E<? extends W, ? super T[]> f34;
 E<? extends W, ? super Integer[]> f35;
 E<? extends Number, ? super T> f36;
 E<? extends Number, ? super ZC> f37;
 E<? extends Number, ? super V> f38;
 E<? extends Number, ? super W> f39;
 E<? extends Number, ? super Number> f40;
 E<? extends Number, ? super List<T>> f41;
 E<? extends Number, ? super Itf> f42;
 E<? extends Number, ? super T[]> f43;
 E<? extends Number, ? super Integer[]> f44;
 E<? extends List<T>, ? super T> f45;
 E<? extends List<T>, ? super ZC> f46;
 E<? extends List<T>, ? super V> f47;
 E<? extends List<T>, ? super W> f48;
 E<? extends List<T>, ? super Number> f49;
 E<? extends List<T>, ? super List<T>> f50;
 E<? extends List<T>, ? super Itf> f51;
 E<? extends List<T>, ? super T[]> f52;
 E<? extends List<T>, ? super Integer[]> f53;
 E<? extends Itf, ? super T> f54;
 E<? extends Itf, ? super ZC> f55;
 E<? extends Itf, ? super V> f56;
 E<? extends Itf, ? super W> f57;
 E<? extends Itf, ? super Number> f58;
 E<? extends Itf, ? super List<T>> f59;
 E<? extends Itf, ? super Itf> f60;
 E<? extends Itf, ? super T[]> f61;
 E<? extends Itf, ? super Integer[]> f62;
 E<? extends T[], ? super T> f63;
 E<? extends T[], ? super ZC> f64;
 E<? extends T[], ? super V> f65;
 E<? extends T[], ? super W> f66;
 E<? extends T[], ? super Number> f67;
 E<? extends T[], ? super List<T>> f68;
 E<? extends T[], ? super Itf> f69;
 E<? extends T[], ? super T[]> f70;
 E<? extends T[], ? super Integer[]> f71;
 E<? extends Integer[], ? super T> f72;
 E<? extends Integer[], ? super ZC> f73;
 E<? extends Integer[], ? super V> f74;
 E<? extends Integer[], ? super W> f75;
 E<? extends Integer[], ? super Number> f76;
 E<? extends Integer[], ? super List<T>> f77;
 E<? extends Integer[], ? super Itf> f78;
 E<? extends Integer[], ? super T[]> f79;
 E<? extends Integer[], ? super Integer[]> f80;
}
"#,
        &[
            (
                22,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                23,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                24,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                25,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                26,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                27,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                28,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                29,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                30,
                3,
                r#"? extends V"#,
                r#"Bound mismatch: The type ? extends V is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                40,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                41,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                42,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                43,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                44,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                45,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                46,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                47,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                48,
                3,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                67,
                3,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                68,
                3,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                69,
                3,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                70,
                3,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                71,
                3,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                72,
                3,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                73,
                3,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                75,
                3,
                r#"? extends T[]"#,
                r#"Bound mismatch: The type ? extends T[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                76,
                3,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                77,
                3,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                78,
                3,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                79,
                3,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                80,
                3,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                81,
                3,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                82,
                3,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                83,
                3,
                r#"? extends Integer[]"#,
                r#"Bound mismatch: The type ? extends Integer[] is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
        ],
    );
    exact(
        "25",
        r#"import java.util.*; import java.io.Serializable;
class C<T, N extends Number, ZC extends Comparable<ZC>> {
    static class Base { } interface Itf { } static class Sub extends Base implements Itf { } static final class Fin { }
    interface A<R extends Number> { } interface B<R extends Comparable<R>> { } interface D<R extends Base & Itf> { } interface E<X extends Y, Y> { } interface F<S extends F<S>> { } interface H<K extends Enum<K>, L extends Collection<? super K>> { }
    A<? super Integer> a1; A<? super Number> a2; A<? super N> a3; B<? super String> b1; B<? super ZC> b2; D<? super Sub> d1; D<? extends Itf> d2; D<? extends Base> d3; E<? super Integer, Number> e1; E<? super Integer, ?> e2; E<? extends Number, ? super Integer> e3; F<?> f1; H<? super Thread.State, ?> h1; A<? extends Comparable<?>> a4; A<? extends Serializable> a5; B<? extends Number> b3; EnumMap<? super Thread.State, T> m1; A<? super T> t1;
}
"#,
        &[(
            5,
            224,
            r#"? extends Number"#,
            r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*;
class C<N extends Number, S extends Runnable, ZC extends Comparable<ZC>, L extends List<String>, M extends HashMap<String, ZC>> {
  static class A<X extends Number, Y extends X> { } static class B<X extends Number & Comparable<X>> { } static class D<X extends List<String>> { } static class F<X extends HashMap<String, ?>> { } static class G<X extends Comparable<X>> { } static class H<X extends Enum<X>> { } static class I<X, Y extends List<X>> { } static class J<X extends HashMap<String, Integer>> { }
  A<?, ? extends Number> a1; A<?, Number> a2; A<?, N> a3; A<? super Integer, Number> a4; A<? extends Integer, Number> a5; A<?, ?> a6;
  B<? extends ZC> b1; B<? extends N> b2; B<? extends Integer> b3; B<? super Integer> b4; B<?> b5;
  G<? extends ZC> g1; G<? extends N> g2; G<? super ZC> g3; H<? extends Thread.State> h1; H<? extends ZC> h2; H<?> h3; H<? extends Enum<?>> h4; H<? extends Enum<Thread.State>> h5;
}
"#,
        &[
            (
                4,
                76,
                r#"Number"#,
                r#"Bound mismatch: The type Number is not a valid substitute for the bounded parameter <Y extends X> of the type C.A<X,Y>"#,
            ),
            (
                4,
                109,
                r#"Number"#,
                r#"Bound mismatch: The type Number is not a valid substitute for the bounded parameter <Y extends X> of the type C.A<X,Y>"#,
            ),
            (
                5,
                3,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Number & Comparable<X>> of the type C.B<X>"#,
            ),
            (
                6,
                90,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Enum<X>> of the type C.H<X>"#,
            ),
        ],
    );
    exact(
        "25",
        r#"class C<N extends Number, S extends Runnable, P> {
  static class G<X extends Number, Y extends X> { } static class A<X, Y extends X> { }
  G<?, ? extends Number> a; G<?, Number> b; G<?, N> c; G<? extends Integer, Number> d; A<N, ? extends S> e; A<N, ? extends P> f; A<?, ? extends S> g; A<? super Integer, ? extends Number> h;
}
"#,
        &[
            (
                3,
                75,
                r#"Number"#,
                r#"Bound mismatch: The type Number is not a valid substitute for the bounded parameter <Y extends X> of the type C.G<X,Y>"#,
            ),
            (
                3,
                91,
                r#"? extends S"#,
                r#"Bound mismatch: The type ? extends S is not a valid substitute for the bounded parameter <Y extends X> of the type C.A<X,Y>"#,
            ),
            (
                3,
                112,
                r#"? extends P"#,
                r#"Bound mismatch: The type ? extends P is not a valid substitute for the bounded parameter <Y extends X> of the type C.A<X,Y>"#,
            ),
            (
                3,
                168,
                r#"? extends Number"#,
                r#"Bound mismatch: The type ? extends Number is not a valid substitute for the bounded parameter <Y extends X> of the type C.A<X,Y>"#,
            ),
        ],
    );
}

#[test]
fn wildcard_arguments_and_malformed_bounds_like_ecj() {
    exact(
        "25",
        r#"import java.util.*; class Bs {} interface Itf {} class Sub extends Bs implements Itf {} final class Fin {} class Node<S extends Node<S>> {} class SNode extends Node<SNode> {}
class G<X extends Number & Comparable<X>> {}
class C<T, N extends Number, ZC extends Comparable<ZC>, V extends Bs & Itf> { void m() { G<? extends ZC> v = null; } }
"#,
        &[(
            3,
            92,
            r#"? extends ZC"#,
            r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Number & Comparable<X>> of the type G<X>"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; class Bs {} interface Itf {} class Sub extends Bs implements Itf {} final class Fin {} class Node<S extends Node<S>> {} class SNode extends Node<SNode> {}
class G<X extends Comparable<? super X>> {}
class C<T, N extends Number, ZC extends Comparable<ZC>, V extends Bs & Itf> { G<? super Thread.State> m() { return null; } }
"#,
        &[(
            3,
            81,
            r#"? super Thread.State"#,
            r#"Bound mismatch: The type ? super Thread.State is not a valid substitute for the bounded parameter <X extends Comparable<? super X>> of the type G<X>"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; class Bs {} interface Itf {} class Sub extends Bs implements Itf {} final class Fin {} class Node<S extends Node<S>> {} class SNode extends Node<SNode> {}
class G<X extends Y, Y> {}
class C<T, N extends Number, ZC extends Comparable<ZC>, V extends Bs & Itf> { void m(G<? extends ZC, ? super Integer> p) {} }
"#,
        &[],
    );
    exact(
        "25",
        r#"import java.util.*; import java.io.Serializable;
class C<T, N extends Number, ZC extends Comparable<ZC>> {
    static class Base { } interface Itf { } static class Sub extends Base implements Itf { } static final class Fin { }
    interface A<R extends Number> { } interface B<R extends Comparable<R>> { } interface D<R extends Base & Itf> { } interface E<X extends Y, Y> { } interface F<S extends F<S>> { } interface H<K extends Enum<K>, L extends Collection<? super K>> { }
    A<? super String> a1; A<? super Object> a2; A<? super Fin> a3; B<? super Object> b1; B<? super Base> b2; D<? super Base> d1; D<? extends Fin> d2; D<? super Itf> d3; E<? super Integer, String> e1; F<? super String> f1; A<? extends Fin> a4; A<? extends String> a5; B<? super Thread> b3; EnumMap<? super String, T> m1; H<Thread.State, ? super String> h1; H<Thread.State, ? extends List<Integer>> h2;
}
"#,
        &[
            (
                5,
                3,
                r#"? super String"#,
                r#"Bound mismatch: The type ? super String is not a valid substitute for the bounded parameter <R extends Number> of the type C.A<R>"#,
            ),
            (
                5,
                25,
                r#"? super Object"#,
                r#"Bound mismatch: The type ? super Object is not a valid substitute for the bounded parameter <R extends Number> of the type C.A<R>"#,
            ),
            (
                5,
                47,
                r#"? super Fin"#,
                r#"Bound mismatch: The type ? super C.Fin is not a valid substitute for the bounded parameter <R extends Number> of the type C.A<R>"#,
            ),
            (
                5,
                66,
                r#"? super Object"#,
                r#"Bound mismatch: The type ? super Object is not a valid substitute for the bounded parameter <R extends Comparable<R>> of the type C.B<R>"#,
            ),
            (
                5,
                88,
                r#"? super Base"#,
                r#"Bound mismatch: The type ? super C.Base is not a valid substitute for the bounded parameter <R extends Comparable<R>> of the type C.B<R>"#,
            ),
            (
                5,
                108,
                r#"? super Base"#,
                r#"Bound mismatch: The type ? super C.Base is not a valid substitute for the bounded parameter <R extends C.Base & C.Itf> of the type C.D<R>"#,
            ),
            (
                5,
                128,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <R extends C.Base & C.Itf> of the type C.D<R>"#,
            ),
            (
                5,
                149,
                r#"? super Itf"#,
                r#"Bound mismatch: The type ? super C.Itf is not a valid substitute for the bounded parameter <R extends C.Base & C.Itf> of the type C.D<R>"#,
            ),
            (
                5,
                168,
                r#"? super Integer"#,
                r#"Bound mismatch: The type ? super Integer is not a valid substitute for the bounded parameter <X extends Y> of the type C.E<X,Y>"#,
            ),
            (
                5,
                199,
                r#"? super String"#,
                r#"Bound mismatch: The type ? super String is not a valid substitute for the bounded parameter <S extends C.F<S>> of the type C.F<S>"#,
            ),
            (
                5,
                221,
                r#"? extends Fin"#,
                r#"Bound mismatch: The type ? extends C.Fin is not a valid substitute for the bounded parameter <R extends Number> of the type C.A<R>"#,
            ),
            (
                5,
                242,
                r#"? extends String"#,
                r#"Bound mismatch: The type ? extends String is not a valid substitute for the bounded parameter <R extends Number> of the type C.A<R>"#,
            ),
            (
                5,
                266,
                r#"? super Thread"#,
                r#"Bound mismatch: The type ? super Thread is not a valid substitute for the bounded parameter <R extends Comparable<R>> of the type C.B<R>"#,
            ),
            (
                5,
                294,
                r#"? super String"#,
                r#"Bound mismatch: The type ? super String is not a valid substitute for the bounded parameter <K extends Enum<K>> of the type EnumMap<K,V>"#,
            ),
            (
                5,
                333,
                r#"? super String"#,
                r#"Bound mismatch: The type ? super String is not a valid substitute for the bounded parameter <L extends Collection<? super K>> of the type C.H<K,L>"#,
            ),
            (
                5,
                369,
                r#"? extends List"#,
                r#"Bound mismatch: The type ? extends List<Integer> is not a valid substitute for the bounded parameter <L extends Collection<? super K>> of the type C.H<K,L>"#,
            ),
        ],
    );
}

#[test]
fn merged_abstract_thrown_types_like_ecj() {
    exact(
        "25",
        r#"import java.io.*; import java.util.*; import java.util.function.*; import java.util.concurrent.Callable;
interface G1 { <T> T read() throws IOException, InterruptedException; <T> T read(int i); }
interface G2 { Object read() throws FileNotFoundException, Other; }
class Other extends Exception { }
interface GA extends G1, G2 { } interface GB extends G2, G1 { }
interface P1<X extends Exception> { <T> List<T> all(T t) throws X; void all(String a, int b); }
interface P2 { <U> Collection<U> all(U t) throws IOException; }
interface PA extends P1<FileNotFoundException>, P2 { } interface PB<E extends Exception> extends P2, P1<E> { }
interface Q1 { <X extends Exception> void run(Supplier<X> s) throws X; <X extends Exception> void run(int i); }
interface Q2 { <Y extends Exception> void run(Supplier<Y> s) throws Y; }
interface QA extends Q1, Q2 { }
class Main {
    void a(GA g) { Object o = g.read(); }
    void b(GB g) throws FileNotFoundException { Object o = g.read(); }
    void c(PA p) { List<String> l = p.all("x"); }
    void d(PB<FileNotFoundException> p) throws FileNotFoundException { Object l = p.all("x"); }
    void d2(PB<Other> p) { Object l = p.all("x"); }
    void e(QA q) { q.run(() -> new IOException()); }
    void f(QA q) throws IOException { q.run(() -> new IOException()); }
    void g(QA q) { q.run(() -> new RuntimeException()); }
    <Z extends G1 & G2> void h(Z z) { Object o = z.read(); }
    <Z extends G1 & G2> void i(Z z) throws FileNotFoundException { Object o = z.read(); }
    void j(GA g) { Callable<Object> k = g::read; }
    void k(G1 g) { Object o = g.read(); }
}
"#,
        &[
            (
                13,
                27,
                r#"g.read()"#,
                r#"Unhandled exception type FileNotFoundException"#,
            ),
            (
                15,
                33,
                r#"p.all("x")"#,
                r#"Unhandled exception type FileNotFoundException"#,
            ),
            (
                18,
                16,
                r#"q.run(() -> new IOException())"#,
                r#"Unhandled exception type IOException"#,
            ),
            (
                21,
                46,
                r#"z.read()"#,
                r#"Unhandled exception type FileNotFoundException"#,
            ),
            (
                24,
                27,
                r#"g.read()"#,
                r#"Unhandled exception type IOException"#,
            ),
            (
                24,
                27,
                r#"g.read()"#,
                r#"Unhandled exception type InterruptedException"#,
            ),
        ],
    );
}

#[test]
fn exceptions_of_merged_generic_methods_like_ecj() {
    exact(
        "25",
        r#"import java.util.List;
class E1 extends Exception { }
class E2 extends Exception { }
interface A { void m() throws E1; }
interface B { void m() throws E2; }
interface C1 extends A, B { }
interface Fx<F extends Exception> { void r() throws F; }
interface D1 { <E extends E1> void m(List<Class<E>> c) throws E; }
interface D2 { <E extends E1> void m(List<Class<E>> c); }
interface D extends D1, D2 { }
interface F1 { <E extends Exception> void m(Class<E> c) throws E1; }
interface F2 { <E extends Exception> void m(Class<E> c) throws E; }
interface F extends F1, F2 { }
interface G1 { <E extends Exception, F extends Exception> void m(Class<E> c, Class<F> d) throws E; }
interface G2 { <F extends Exception, E extends Exception> void m(Class<F> c, Class<E> d) throws E; }
interface G extends G1, G2 { }
class T {
    static <F extends Exception> void ex(Fx<F> f) throws F { }
    void a(C1 c) { ex(c::m); }
    void b(C1 c) { try { ex(c::m); } catch (E1 e) { } }
    void c(C1 c) { c.m(); }
    void d(D c, List r) { c.m(r); }
    void e(F c) { c.m(E1.class); }
    <Z extends F1 & F2> void f(Z c) { c.m(E1.class); }
    void g(G c) { c.m(E1.class, E1.class); }
    <Z extends H1 & H2> void h(Z c) { c.m(RuntimeException.class); }
    <Z extends H2 & H1> void i(Z c) { c.m(RuntimeException.class); }
}
interface N0 { void m() throws E1; }
interface N1 { void m() throws E1; }
interface N2 extends N1 { void m(); }
interface N extends N1, N0, N2 { }
class U { void a(N n) { n.m(); } }
interface H1 { <E extends Exception> String m(Class<E> c) throws E; }
interface H2 { <E extends Exception> Object m(Class<E> c) throws E1, E; }
"#,
        &[
            (19, 16, r#"ex(c::m)"#, r#"Unhandled exception type E1"#),
            (22, 23, r#"c.m(r)"#, r#"Unhandled exception type E1"#),
            (23, 15, r#"c.m(E1.class)"#, r#"Unhandled exception type E1"#),
            (24, 35, r#"c.m(E1.class)"#, r#"Unhandled exception type E1"#),
            (
                25,
                15,
                r#"c.m(E1.class, E1.class)"#,
                r#"Unhandled exception type E1"#,
            ),
        ],
    );
}

#[test]
fn primitive_patterns_without_preview_like_ecj() {
    exact(
        "27",
        r#"class C { record R(int a) { } record B(Integer a) { }
static int box(int v) { return switch (v) { case Integer i -> 1; default -> 2; }; }
static int any(char v) { return switch (v) { case Object o -> 1; }; }
static int prim(Integer v) { return switch (v) { case int i -> 1; default -> 2; }; }
static int wide(long v) { return switch (v) { case Long l -> 1; default -> 2; }; }
static boolean test(int v) { return v instanceof Integer i; }
static boolean type(Object v) { return v instanceof int; }
static int comp(Object o) { return switch (o) { case R(Integer a) -> 1; case B(int a) -> 2; default -> 3; }; }
}
"#,
        &[
            (
                2,
                50,
                r#"Integer i"#,
                r#"Type mismatch: cannot convert from int to Integer"#,
            ),
            (
                3,
                51,
                r#"Object o"#,
                r#"Type mismatch: cannot convert from char to Object"#,
            ),
            (
                4,
                55,
                r#"int i"#,
                r#"Unexpected type int, expected class or array type"#,
            ),
            (
                5,
                42,
                r#"v"#,
                r#"Cannot switch on a value of type long. Only convertible int values, strings or enum variables are permitted"#,
            ),
            (
                6,
                37,
                r#"v instanceof Integer i"#,
                r#"Incompatible conditional operand types int and Integer"#,
            ),
            (
                7,
                40,
                r#"v instanceof int"#,
                r#"Incompatible conditional operand types Object and int"#,
            ),
            (
                8,
                56,
                r#"Integer a"#,
                r#"Record component with type int is not compatible with type Integer"#,
            ),
            (
                8,
                80,
                r#"int a"#,
                r#"Record component with type Integer is not compatible with type int"#,
            ),
        ],
    );
}

#[test]
fn replaced_tokens_like_ecj() {
    exact(
        "25",
        r#"class C { int a(boolean b) { return b Object 1 : 2; } }
"#,
        &[(
            1,
            39,
            r#"Object"#,
            r#"Syntax error on token "Object", ? expected"#,
        )],
    );
    exact(
        "25",
        r#"import java.util.*; class C { List<Object extends Number> a; int b; }
"#,
        &[(
            1,
            43,
            r#"extends"#,
            r#"Syntax error on token "extends", , expected"#,
        )],
    );
    exact(
        "25",
        r#"class C { void a(boolean b, int c) { int x = b == true foo c : 2; c = 1; } }
"#,
        &[(
            1,
            56,
            r#"foo"#,
            r#"Syntax error on token "foo", ? expected"#,
        )],
    );
    exact(
        "25",
        r#"class C { String a(boolean b) { b = b Object true : false; f(b x 1 : 2); return b Object g(1) : null; } void f(int i) { } String g(int i) { return ""; } }
"#,
        &[
            (
                1,
                39,
                r#"Object"#,
                r#"Syntax error on token "Object", ? expected"#,
            ),
            (1, 64, r#"x"#, r#"Syntax error on token "x", ? expected"#),
            (
                1,
                83,
                r#"Object"#,
                r#"Syntax error on token "Object", ? expected"#,
            ),
        ],
    );
}

#[test]
fn hidden_constructors_and_members_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;import java.util.function.*;
class C { static void a(Object o) { } static void ov(String s) { } static void ov(Integer s) { } static <Q> Q id(Q q) { return q; } static <Q> Q sup(Supplier<Q> s) { return null; }
 <T0> Object m350(boolean b, int i) { new Optional("a"); return null; }
 <T0> Object m356(boolean b, int i) { ov(new Optional("a")); return null; }
 <T0> Object m366(boolean b, int i) { if (b) return new Optional("a"); return null; }
 <T0> Object m373(boolean b, int i) { Object o = switch (i) { default -> new Optional("a"); }; return null; }
 <T0> Object m380(boolean b, int i) { a(new Optional<String>("a")); return null; }
 <T0> Object m388(boolean b, int i) { id(b ? new Optional<String>("a") : null); return null; }
 <T0> Object m397(boolean b, int i) { boolean o = new Optional<String>("a") == null; return null; }
 <T0> Object m404(boolean b, int i) { int o = new System(); return null; }
 <T0> Object m412(boolean b, int i) { Object o = b ? new System() : null; return null; }
 <T0> Object m421(boolean b, int i) { throw new System(); return null; }
 <T0> Object m428(boolean b, int i) { String o = new Math(); return null; }
 <T0> Object m436(boolean b, int i) { Runnable o = () -> { Object z = new Math(); }; return null; }
 <T0> Object m445(boolean b, int i) { String o = "" + new Math(); return null; }
 <T0> Object m452(boolean b, int i) { var o = new Collections(); return null; }
 <T0> Object m460(boolean b, int i) { sup(() -> new Collections()); return null; }
 <T0> Object m469(boolean b, int i) { Object[] o = { new Collections() }; return null; }
 <T0> Object m1296(boolean b, int i) { Object o = new Optional<String>() { }; return null; }
 <T0> Object m1302(boolean b, int i) { id(new Optional<String>() { }); return null; }
 <T0> Object m1308(boolean b, int i) { id(b ? new Optional<String>() { } : null); return null; }
 <T0> Object m1314(boolean b, int i) { Object[] o = { new Optional<String>() { } }; return null; }
 <T0> Object m1320(boolean b, int i) { new Object().clone(); return null; }
 <T0> Object m1326(boolean b, int i) { ov(new Object().clone()); return null; }
 <T0> Object m1332(boolean b, int i) { Object o = b ? new Object().clone() : null; return null; }
 <T0> Object m1338(boolean b, int i) { Object o = new ArrayList<>(Arrays.asList(new Object().clone())); return null; }
 <T0> Object m1346(boolean b, int i) { Object o = "a".finalize(); return null; }
 <T0> Object m1371(boolean b, int i) { Object o = new Runnable(); return null; }
 <T0> Object m1379(boolean b, int i) { Supplier<Object> o = () -> new Runnable(); return null; }
 <T0> Object m1385(boolean b, int i) { (new Runnable()).nope(); return null; }
 <T0> Object m1392(boolean b, int i) { boolean o = new Runnable() == null; return null; }
 <T0> Object m1399(boolean b, int i) { int o = new Override(); return null; }
 <T0> Object m1407(boolean b, int i) { Object o = b ? new Override() : null; return null; }
 <T0> Object m1414(boolean b, int i) { Object[] o = { new Override() }; return null; }
 <T0> Object m1421(boolean b, int i) { Object o = new T0(); return null; }
 <T0> Object m1429(boolean b, int i) { Supplier<Object> o = () -> new T0(); return null; }
 <T0> Object m1435(boolean b, int i) { (new T0()).nope(); return null; }
 <T0> Object m1442(boolean b, int i) { boolean o = new T0() == null; return null; }
 <T0> Object m1473(boolean b, int i) { int o = "a".isLatin1(); return null; }
 <T0> Object m1479(boolean b, int i) { sup(() -> "a".isLatin1()); return null; }
 <T0> Object m1485(boolean b, int i) { if (b) return "a".isLatin1(); return null; }
 <T0> Object m1494(boolean b, int i) { new String("a", null, 1, 2); return null; }
 <T0> Object m1500(boolean b, int i) { ov(new String("a", null, 1, 2)); return null; }
 <T0> Object m1510(boolean b, int i) { if (b) return new String("a", null, 1, 2); return null; }
 <T0> Object m1517(boolean b, int i) { Object o = switch (i) { default -> new String("a", null, 1, 2); }; return null; }
 <T0> Object m1524(boolean b, int i) { a(new ArrayList<>("a", 1)); return null; }
 <T0> Object m1530(boolean b, int i) { Runnable o = () -> { Object z = new ArrayList<>("a", 1); }; return null; }
 <T0> Object m1538(boolean b, int i) { Object[] o = { new ArrayList<>("a", 1) }; return null; }
 <T0> Object m1594(boolean b, int i) { new Thread().exit(); return null; }
 <T0> Object m1619(boolean b, int i) { new String<>("a"); return null; }
 <T0> Object m1625(boolean b, int i) { ov(new String<>("a")); return null; }
 <T0> Object m1631(boolean b, int i) { Object o = b ? new String<>("a") : null; return null; }
 <T0> Object m1637(boolean b, int i) { Object o = new ArrayList<>(Arrays.asList(new String<>("a"))); return null; }
 <T0> Object m1643(boolean b, int i) { for (Object o : id(new String<>("a"))) { } return null; }
}
"#,
        &[
            (
                3,
                38,
                r#"new Optional("a")"#,
                r#"The constructor Optional(T) is not visible"#,
            ),
            (
                4,
                38,
                r#"ov"#,
                r#"The method ov(String) in the type C is not applicable for the arguments (Optional)"#,
            ),
            (
                4,
                41,
                r#"new Optional("a")"#,
                r#"The constructor Optional(T) is not visible"#,
            ),
            (
                5,
                52,
                r#"new Optional("a")"#,
                r#"The constructor Optional(T) is not visible"#,
            ),
            (
                6,
                73,
                r#"new Optional("a")"#,
                r#"The constructor Optional(T) is not visible"#,
            ),
            (
                7,
                40,
                r#"new Optional<String>("a")"#,
                r#"The constructor Optional<String>(T) is not visible"#,
            ),
            (
                8,
                45,
                r#"new Optional<String>("a")"#,
                r#"The constructor Optional<String>(T) is not visible"#,
            ),
            (
                9,
                50,
                r#"new Optional<String>("a")"#,
                r#"The constructor Optional<String>(T) is not visible"#,
            ),
            (
                10,
                46,
                r#"new System()"#,
                r#"The constructor System() is not visible"#,
            ),
            (
                10,
                46,
                r#"new System()"#,
                r#"Type mismatch: cannot convert from System to int"#,
            ),
            (
                11,
                53,
                r#"new System()"#,
                r#"The constructor System() is not visible"#,
            ),
            (
                12,
                44,
                r#"new System()"#,
                r#"The constructor System() is not visible"#,
            ),
            (
                12,
                44,
                r#"new System()"#,
                r#"No exception of type System can be thrown; an exception type must be a subclass of Throwable"#,
            ),
            (
                13,
                49,
                r#"new Math()"#,
                r#"The constructor Math() is not visible"#,
            ),
            (
                13,
                49,
                r#"new Math()"#,
                r#"Type mismatch: cannot convert from Math to String"#,
            ),
            (
                14,
                70,
                r#"new Math()"#,
                r#"The constructor Math() is not visible"#,
            ),
            (
                15,
                54,
                r#"new Math()"#,
                r#"The constructor Math() is not visible"#,
            ),
            (
                16,
                46,
                r#"new Collections()"#,
                r#"The constructor Collections() is not visible"#,
            ),
            (
                17,
                48,
                r#"new Collections()"#,
                r#"The constructor Collections() is not visible"#,
            ),
            (
                18,
                53,
                r#"new Collections()"#,
                r#"The constructor Collections() is not visible"#,
            ),
            (
                19,
                54,
                r#"Optional"#,
                r#"An anonymous class cannot subclass the final class Optional<String>"#,
            ),
            (
                20,
                46,
                r#"Optional"#,
                r#"An anonymous class cannot subclass the final class Optional<String>"#,
            ),
            (
                21,
                50,
                r#"Optional"#,
                r#"An anonymous class cannot subclass the final class Optional<String>"#,
            ),
            (
                22,
                58,
                r#"Optional"#,
                r#"An anonymous class cannot subclass the final class Optional<String>"#,
            ),
            (
                23,
                52,
                r#"clone"#,
                r#"The method clone() from the type Object is not visible"#,
            ),
            (
                24,
                39,
                r#"ov"#,
                r#"The method ov(String) in the type C is not applicable for the arguments (Object)"#,
            ),
            (
                24,
                55,
                r#"clone"#,
                r#"The method clone() from the type Object is not visible"#,
            ),
            (
                25,
                67,
                r#"clone"#,
                r#"The method clone() from the type Object is not visible"#,
            ),
            (
                26,
                93,
                r#"clone"#,
                r#"The method clone() from the type Object is not visible"#,
            ),
            (
                27,
                50,
                r#""a".finalize()"#,
                r#"Type mismatch: cannot convert from void to Object"#,
            ),
            (
                27,
                54,
                r#"finalize"#,
                r#"The method finalize() from the type Object is not visible"#,
            ),
            (
                28,
                54,
                r#"Runnable"#,
                r#"Cannot instantiate the type Runnable"#,
            ),
            (
                29,
                70,
                r#"Runnable"#,
                r#"Cannot instantiate the type Runnable"#,
            ),
            (
                30,
                44,
                r#"Runnable"#,
                r#"Cannot instantiate the type Runnable"#,
            ),
            (
                30,
                56,
                r#"nope"#,
                r#"The method nope() is undefined for the type Runnable"#,
            ),
            (
                31,
                55,
                r#"Runnable"#,
                r#"Cannot instantiate the type Runnable"#,
            ),
            (
                32,
                47,
                r#"new Override()"#,
                r#"Type mismatch: cannot convert from Override to int"#,
            ),
            (
                32,
                51,
                r#"Override"#,
                r#"Cannot instantiate the type Override"#,
            ),
            (
                33,
                58,
                r#"Override"#,
                r#"Cannot instantiate the type Override"#,
            ),
            (
                34,
                58,
                r#"Override"#,
                r#"Cannot instantiate the type Override"#,
            ),
            (35, 54, r#"T0"#, r#"Cannot instantiate the type T0"#),
            (36, 70, r#"T0"#, r#"Cannot instantiate the type T0"#),
            (37, 44, r#"T0"#, r#"Cannot instantiate the type T0"#),
            (
                37,
                50,
                r#"nope"#,
                r#"The method nope() is undefined for the type T0"#,
            ),
            (38, 55, r#"T0"#, r#"Cannot instantiate the type T0"#),
            (
                39,
                47,
                r#""a".isLatin1()"#,
                r#"Type mismatch: cannot convert from boolean to int"#,
            ),
            (
                39,
                51,
                r#"isLatin1"#,
                r#"The method isLatin1() from the type String is not visible"#,
            ),
            (
                40,
                53,
                r#"isLatin1"#,
                r#"The method isLatin1() from the type String is not visible"#,
            ),
            (
                41,
                57,
                r#"isLatin1"#,
                r#"The method isLatin1() from the type String is not visible"#,
            ),
            (
                42,
                39,
                r#"new String("a", null, 1, 2)"#,
                r#"The constructor String(String, null, int, int) is undefined"#,
            ),
            (
                43,
                42,
                r#"new String("a", null, 1, 2)"#,
                r#"The constructor String(String, null, int, int) is undefined"#,
            ),
            (
                44,
                53,
                r#"new String("a", null, 1, 2)"#,
                r#"The constructor String(String, null, int, int) is undefined"#,
            ),
            (
                45,
                74,
                r#"new String("a", null, 1, 2)"#,
                r#"The constructor String(String, null, int, int) is undefined"#,
            ),
            (
                46,
                41,
                r#"new ArrayList<>("a", 1)"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                47,
                71,
                r#"new ArrayList<>("a", 1)"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                48,
                54,
                r#"new ArrayList<>("a", 1)"#,
                r#"Cannot infer type arguments for ArrayList<>"#,
            ),
            (
                49,
                52,
                r#"exit"#,
                r#"The method exit() from the type Thread is not visible"#,
            ),
            (
                50,
                43,
                r#"String"#,
                r#"The type String is not generic; it cannot be parameterized with arguments <>"#,
            ),
            (
                51,
                46,
                r#"String"#,
                r#"The type String is not generic; it cannot be parameterized with arguments <>"#,
            ),
            (
                52,
                58,
                r#"String"#,
                r#"The type String is not generic; it cannot be parameterized with arguments <>"#,
            ),
            (
                53,
                84,
                r#"String"#,
                r#"The type String is not generic; it cannot be parameterized with arguments <>"#,
            ),
            (
                54,
                62,
                r#"String"#,
                r#"The type String is not generic; it cannot be parameterized with arguments <>"#,
            ),
        ],
    );
}

#[test]
fn nested_wildcard_arguments_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class C<N extends Number, ZC extends Comparable<ZC>, V extends Runnable> {
  static class PB<P> { } static class PS extends PB<String> { }
  static class A<X extends PB<? super Y>, Y> { } static class B<X extends PB<? extends Y>, Y> { } static class D<X extends List<? extends Y>, Y> { } static class E<Y extends Comparable<Y>, X extends Comparable<? super Y>> { } static class F<X, Y extends Comparable<? super X>> { }
  A<PS, ?> a1; A<PS, ? extends V> a2; A<? extends PB<String>, ? super Object> a3; A<PB<Object>, ?> a4;
  B<PB<String>, ? super N> b1; B<PS, ? extends CharSequence> b2; B<PB<Integer>, ? super Integer> b3; B<? extends PS, ?> b4;
  D<? super ArrayList<String>, ? super CharSequence> d1; D<? super ArrayList<Integer>, ? super Integer> d2; E<? extends List<?>, String> e1; E<? extends Integer, Integer> e2; F<?, ? extends Integer> f1; F<? extends Integer, ? extends Integer> f2;
}
"#,
        &[
            (
                5,
                3,
                r#"PS"#,
                r#"Bound mismatch: The type C.PS is not a valid substitute for the bounded parameter <X extends C.PB<? super Y>> of the type C.A<X,Y>"#,
            ),
            (
                5,
                16,
                r#"PS"#,
                r#"Bound mismatch: The type C.PS is not a valid substitute for the bounded parameter <X extends C.PB<? super Y>> of the type C.A<X,Y>"#,
            ),
            (
                5,
                39,
                r#"? extends PB"#,
                r#"Bound mismatch: The type ? extends C.PB<String> is not a valid substitute for the bounded parameter <X extends C.PB<? super Y>> of the type C.A<X,Y>"#,
            ),
            (
                6,
                3,
                r#"PB"#,
                r#"Bound mismatch: The type C.PB<String> is not a valid substitute for the bounded parameter <X extends C.PB<? extends Y>> of the type C.B<X,Y>"#,
            ),
            (
                7,
                128,
                r#"String"#,
                r#"Bound mismatch: The type String is not a valid substitute for the bounded parameter <X extends Comparable<? super Y>> of the type C.E<Y,X>"#,
            ),
            (
                7,
                179,
                r#"? extends Integer"#,
                r#"Bound mismatch: The type ? extends Integer is not a valid substitute for the bounded parameter <Y extends Comparable<? super X>> of the type C.F<X,Y>"#,
            ),
        ],
    );
}

#[test]
fn final_classes_in_constructor_call_arguments_like_ecj() {
    exact(
        "25",
        r#"class C {
  static final class Cache<K, V> { Cache(String s, Object o) { } }
  static class Manual<K, V> { Manual(Cache<K, V> c) { } Manual(String s) { this(new Cache<>(s, null)); } Manual(int i) { this(new Cache<K, V>("", null)); } }
  static class Loading<K, V> extends Manual<K, V> { Loading(String s) { super(new Cache<>(s, "")); } Loading() { super(new Cache<K, V>("", 1)); } }
  static final class Fin { Fin(int i) { } Fin(Fin f) { } }
  static class Sub extends Fin { Sub() { super(1); } }
  static class Bad extends Manual<String, String> { Bad() { super(new Fin("a")); } }
}
"#,
        &[
            (
                6,
                26,
                r#"Fin"#,
                r#"The type Sub cannot subclass the final class C.Fin"#,
            ),
            (
                6,
                40,
                r#"super(1);"#,
                r#"The constructor Object(int) is undefined"#,
            ),
            (
                7,
                59,
                r#"super(new Fin("a"));"#,
                r#"The constructor C.Manual<String,String>(C.Fin) is undefined"#,
            ),
            (
                7,
                65,
                r#"new Fin("a")"#,
                r#"The constructor C.Fin(String) is undefined"#,
            ),
        ],
    );
}

#[test]
fn object_wildcards_against_their_bounds_like_ecj() {
    exact(
        "25",
        r#"interface Itf {}
class C<ZC extends Comparable<ZC>, A, R extends Itf> {
  static class C1 {} static final class F1 {}
  static class G<X extends Y, Y extends Itf> {} static class H<X extends Y, Y extends C1> {} static class J<X extends Y, Y> {}
  G<? extends ZC, ? extends Object> g1; G<? extends A, ? extends Object> g2; G<? extends R, ? extends Object> g3; G<? extends F1, Itf> g4;
  H<? extends ZC, ? extends Object> h1; H<? extends R, ? extends Object> h2; H<? extends C1, ? extends Object> h3;
  J<? extends ZC, ? extends Object> j1; J<? extends F1, Itf> j2; J<? extends String, Itf> j3;
}
"#,
        &[
            (
                5,
                3,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Y> of the type C.G<X,Y>"#,
            ),
            (
                5,
                41,
                r#"? extends A"#,
                r#"Bound mismatch: The type ? extends A is not a valid substitute for the bounded parameter <X extends Y> of the type C.G<X,Y>"#,
            ),
            (
                6,
                3,
                r#"? extends ZC"#,
                r#"Bound mismatch: The type ? extends ZC is not a valid substitute for the bounded parameter <X extends Y> of the type C.H<X,Y>"#,
            ),
            (
                6,
                41,
                r#"? extends R"#,
                r#"Bound mismatch: The type ? extends R is not a valid substitute for the bounded parameter <X extends Y> of the type C.H<X,Y>"#,
            ),
        ],
    );
}

#[test]
fn exceptions_of_references_to_merged_methods_like_ecj() {
    exact(
        "25",
        r#"import java.io.*;
import java.util.*;
import java.util.function.*;

class Unchecked extends RuntimeException { }
interface Named { void writeObject(String n, Object o) throws Unchecked; }
interface Plain { void writeObject(Object o) throws Unchecked; Object readObject() throws Unchecked; }
interface Both extends Named, Plain, ObjectOutput, ObjectInput { }
interface Reversed extends ObjectOutput, ObjectInput, Plain, Named { }
class Main {
    void a(Both w, List<Object> l) { l.forEach(w::writeObject); Supplier<Object> s = w::readObject; Function<Both, Object> f = Both::readObject; }
    void b(Reversed w, List<Object> l) { l.forEach(w::writeObject); Supplier<Object> s = w::readObject; }
    <Z extends Plain & ObjectOutput> void c(Z w, List<Object> l) { l.forEach(w::writeObject); }
    void d(Both w, Optional<Object> o) { o.map(x -> 1).ifPresent(w::writeObject); Object r = o.orElseGet(w::readObject); }
    void e(ObjectOutput w, List<Object> l) { l.forEach(w::writeObject); }
}
class E1 extends Exception { }
class E2 extends Exception { }
interface A { void m() throws E1; }
interface B { void m() throws E2; }
interface C1 extends A, B { }
interface Fx<F extends Exception> { void r() throws F; }
class T {
    static <F extends Exception> void ex(Fx<F> f) throws F { }
    void a(C1 c) { ex(c::m); }
    void b(C1 c) { try { ex(c::m); } catch (E1 e) { } }
    void c(C1 c) { Runnable r = c::m; }
    void d(A c) { Runnable r = c::m; }
}
"#,
        &[
            (
                15,
                52,
                r#"w::writeObject"#,
                r#"Unhandled exception type IOException"#,
            ),
            (25, 16, r#"ex(c::m)"#, r#"Unhandled exception type E1"#),
            (28, 28, r#"c::m"#, r#"Unhandled exception type E1"#),
        ],
    );
}

#[test]
fn classes_in_intersection_casts_like_ecj() {
    exact(
        "25",
        r#"interface I1 {} class K1 {} class K2 extends K1 {} final class F1 {} interface A1 {} class A2 implements A1 {}
class C { void t(Object v, K1 k, A1 a, K2 k2) {
  Object a1 = (A1 & K1) v;
  Object a2 = (A1 & I1) v;
  Object a3 = (K1 & A1) v;
  Object a4 = (K1 & K2) v;
  Object a5 = (A1 & I1 & K1) v;
  Object a6 = (A1 & K1) k;
  Object a7 = (A1 & F1) v;
  Object a8 = (A1 & Object) v;
  Object a9 = (A1 & K1 & I1) null;
  Object b1 = (A1 & Comparable<String> & Comparable<Integer>) v;
  Object b2 = (A1 & A1) v;
  Object b4 = (A1 & K1[]) v;
  Object b5 = (A1 & K1) a;
} }
"#,
        &[
            (
                3,
                19,
                r#"K1"#,
                r#"The type K1 is not an interface; it cannot be specified as a bounded parameter"#,
            ),
            (
                6,
                19,
                r#"K2"#,
                r#"The type K2 is not an interface; it cannot be specified as a bounded parameter"#,
            ),
            (
                7,
                24,
                r#"K1"#,
                r#"The type K1 is not an interface; it cannot be specified as a bounded parameter"#,
            ),
            (
                8,
                19,
                r#"K1"#,
                r#"The type K1 is not an interface; it cannot be specified as a bounded parameter"#,
            ),
            (
                9,
                19,
                r#"F1"#,
                r#"The type F1 is not an interface; it cannot be specified as a bounded parameter"#,
            ),
            (
                10,
                19,
                r#"Object"#,
                r#"The type Object is not an interface; it cannot be specified as a bounded parameter"#,
            ),
            (
                11,
                19,
                r#"K1"#,
                r#"The type K1 is not an interface; it cannot be specified as a bounded parameter"#,
            ),
            (
                12,
                14,
                r#"A1 & Comparable<String> & Comparable"#,
                r#"The interface Comparable cannot be implemented more than once with different arguments: Comparable<String> and Comparable<Integer>"#,
            ),
            (
                13,
                19,
                r#"A1"#,
                r#"Duplicate type in intersection cast operator"#,
            ),
            (
                14,
                19,
                r#"K1[]"#,
                r#"The type K1[] is not an interface; it cannot be specified as a bounded parameter"#,
            ),
            (
                15,
                19,
                r#"K1"#,
                r#"The type K1 is not an interface; it cannot be specified as a bounded parameter"#,
            ),
        ],
    );
}

#[test]
fn primitive_instanceof_generic_types_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class V { <T, N extends Number, Q extends Comparable<Integer>, S extends Comparable<String>> void t(int i, long l, boolean b, char c, T t, byte y) {
boolean x1 = i instanceof Comparable<Integer>;
boolean x2 = i instanceof Comparable<String>;
boolean x3 = i instanceof Comparable<?>;
boolean x4 = i instanceof Comparable<? extends Number>;
boolean x5 = i instanceof Comparable<Long>;
boolean x6 = i instanceof Comparable;
boolean x7 = i instanceof Integer;
boolean x8 = i instanceof Long;
boolean x9 = i instanceof Boolean;
boolean x10 = i instanceof Character;
boolean x11 = i instanceof Number;
boolean x12 = i instanceof Object;
boolean x13 = i instanceof java.io.Serializable;
boolean x14 = i instanceof String;
boolean x15 = i instanceof CharSequence;
boolean x16 = i instanceof T;
boolean x17 = i instanceof N;
boolean x18 = i instanceof Q;
boolean x19 = i instanceof S;
boolean x20 = i instanceof List<String>;
boolean x21 = i instanceof List<?>;
boolean x22 = i instanceof int;
boolean x23 = i instanceof long;
boolean x24 = i instanceof Runnable;
boolean x25 = i instanceof Comparable<? super Integer>;
boolean x26 = i instanceof java.lang.constant.Constable;
boolean x27 = l instanceof Comparable<Integer>;
boolean x28 = l instanceof Comparable<String>;
boolean x29 = l instanceof Comparable<?>;
boolean x30 = l instanceof Comparable<? extends Number>;
boolean x31 = l instanceof Comparable<Long>;
boolean x32 = l instanceof Comparable;
boolean x33 = l instanceof Integer;
boolean x34 = l instanceof Long;
boolean x35 = l instanceof Boolean;
boolean x36 = l instanceof Character;
boolean x37 = l instanceof Number;
boolean x38 = l instanceof Object;
boolean x39 = l instanceof java.io.Serializable;
boolean x40 = l instanceof String;
boolean x41 = l instanceof CharSequence;
boolean x42 = l instanceof T;
boolean x43 = l instanceof N;
boolean x44 = l instanceof Q;
boolean x45 = l instanceof S;
boolean x46 = l instanceof List<String>;
boolean x47 = l instanceof List<?>;
boolean x48 = l instanceof int;
boolean x49 = l instanceof long;
boolean x50 = l instanceof Runnable;
boolean x51 = l instanceof Comparable<? super Integer>;
boolean x52 = l instanceof java.lang.constant.Constable;
boolean x53 = b instanceof Comparable<Integer>;
boolean x54 = b instanceof Comparable<String>;
boolean x55 = b instanceof Comparable<?>;
boolean x56 = b instanceof Comparable<? extends Number>;
boolean x57 = b instanceof Comparable<Long>;
boolean x58 = b instanceof Comparable;
boolean x59 = b instanceof Integer;
boolean x60 = b instanceof Long;
boolean x61 = b instanceof Boolean;
boolean x62 = b instanceof Character;
boolean x63 = b instanceof Number;
boolean x64 = b instanceof Object;
boolean x65 = b instanceof java.io.Serializable;
boolean x66 = b instanceof String;
boolean x67 = b instanceof CharSequence;
boolean x68 = b instanceof T;
boolean x69 = b instanceof N;
boolean x70 = b instanceof Q;
boolean x71 = b instanceof S;
boolean x72 = b instanceof List<String>;
boolean x73 = b instanceof List<?>;
boolean x74 = b instanceof int;
boolean x75 = b instanceof long;
boolean x76 = b instanceof Runnable;
boolean x77 = b instanceof Comparable<? super Integer>;
boolean x78 = b instanceof java.lang.constant.Constable;
boolean x79 = c instanceof Comparable<Integer>;
boolean x80 = c instanceof Comparable<String>;
boolean x81 = c instanceof Comparable<?>;
boolean x82 = c instanceof Comparable<? extends Number>;
boolean x83 = c instanceof Comparable<Long>;
boolean x84 = c instanceof Comparable;
boolean x85 = c instanceof Integer;
boolean x86 = c instanceof Long;
boolean x87 = c instanceof Boolean;
boolean x88 = c instanceof Character;
boolean x89 = c instanceof Number;
boolean x90 = c instanceof Object;
boolean x91 = c instanceof java.io.Serializable;
boolean x92 = c instanceof String;
boolean x93 = c instanceof CharSequence;
boolean x94 = c instanceof T;
boolean x95 = c instanceof N;
boolean x96 = c instanceof Q;
boolean x97 = c instanceof S;
boolean x98 = c instanceof List<String>;
boolean x99 = c instanceof List<?>;
boolean x100 = c instanceof int;
boolean x101 = c instanceof long;
boolean x102 = c instanceof Runnable;
boolean x103 = c instanceof Comparable<? super Integer>;
boolean x104 = c instanceof java.lang.constant.Constable;
boolean x105 = y instanceof Comparable<Integer>;
boolean x106 = y instanceof Comparable<String>;
boolean x107 = y instanceof Comparable<?>;
boolean x108 = y instanceof Comparable<? extends Number>;
boolean x109 = y instanceof Comparable<Long>;
boolean x110 = y instanceof Comparable;
boolean x111 = y instanceof Integer;
boolean x112 = y instanceof Long;
boolean x113 = y instanceof Boolean;
boolean x114 = y instanceof Character;
boolean x115 = y instanceof Number;
boolean x116 = y instanceof Object;
boolean x117 = y instanceof java.io.Serializable;
boolean x118 = y instanceof String;
boolean x119 = y instanceof CharSequence;
boolean x120 = y instanceof T;
boolean x121 = y instanceof N;
boolean x122 = y instanceof Q;
boolean x123 = y instanceof S;
boolean x124 = y instanceof List<String>;
boolean x125 = y instanceof List<?>;
boolean x126 = y instanceof int;
boolean x127 = y instanceof long;
boolean x128 = y instanceof Runnable;
boolean x129 = y instanceof Comparable<? super Integer>;
boolean x130 = y instanceof java.lang.constant.Constable;
} }
"#,
        &[
            (
                4,
                14,
                r#"i"#,
                r#"Type int cannot be safely cast to Comparable<String>"#,
            ),
            (
                5,
                14,
                r#"i instanceof Comparable"#,
                r#"Incompatible conditional operand types int and Comparable<?>"#,
            ),
            (
                7,
                14,
                r#"i"#,
                r#"Type int cannot be safely cast to Comparable<Long>"#,
            ),
            (
                8,
                14,
                r#"i instanceof Comparable"#,
                r#"Incompatible conditional operand types int and Comparable"#,
            ),
            (
                9,
                14,
                r#"i instanceof Integer"#,
                r#"Incompatible conditional operand types int and Integer"#,
            ),
            (
                10,
                14,
                r#"i instanceof Long"#,
                r#"Incompatible conditional operand types int and Long"#,
            ),
            (
                11,
                14,
                r#"i instanceof Boolean"#,
                r#"Incompatible conditional operand types int and Boolean"#,
            ),
            (
                12,
                15,
                r#"i instanceof Character"#,
                r#"Incompatible conditional operand types int and Character"#,
            ),
            (
                13,
                15,
                r#"i instanceof Number"#,
                r#"Incompatible conditional operand types int and Number"#,
            ),
            (
                14,
                15,
                r#"i instanceof Object"#,
                r#"Incompatible conditional operand types int and Object"#,
            ),
            (
                15,
                15,
                r#"i instanceof java.io.Serializable"#,
                r#"Incompatible conditional operand types int and Serializable"#,
            ),
            (
                16,
                15,
                r#"i instanceof String"#,
                r#"Incompatible conditional operand types int and String"#,
            ),
            (
                17,
                15,
                r#"i instanceof CharSequence"#,
                r#"Incompatible conditional operand types int and CharSequence"#,
            ),
            (18, 15, r#"i"#, r#"Type int cannot be safely cast to T"#),
            (19, 15, r#"i"#, r#"Type int cannot be safely cast to N"#),
            (20, 15, r#"i"#, r#"Type int cannot be safely cast to Q"#),
            (21, 15, r#"i"#, r#"Type int cannot be safely cast to S"#),
            (
                22,
                15,
                r#"i"#,
                r#"Type int cannot be safely cast to List<String>"#,
            ),
            (
                23,
                15,
                r#"i instanceof List"#,
                r#"Incompatible conditional operand types int and List<?>"#,
            ),
            (
                24,
                15,
                r#"i instanceof int"#,
                r#"Incompatible conditional operand types int and int"#,
            ),
            (
                25,
                15,
                r#"i instanceof long"#,
                r#"Incompatible conditional operand types int and long"#,
            ),
            (
                26,
                15,
                r#"i instanceof Runnable"#,
                r#"Incompatible conditional operand types int and Runnable"#,
            ),
            (
                28,
                15,
                r#"i instanceof java.lang.constant.Constable"#,
                r#"Incompatible conditional operand types int and Constable"#,
            ),
            (
                29,
                15,
                r#"l"#,
                r#"Type long cannot be safely cast to Comparable<Integer>"#,
            ),
            (
                30,
                15,
                r#"l"#,
                r#"Type long cannot be safely cast to Comparable<String>"#,
            ),
            (
                31,
                15,
                r#"l instanceof Comparable"#,
                r#"Incompatible conditional operand types long and Comparable<?>"#,
            ),
            (
                34,
                15,
                r#"l instanceof Comparable"#,
                r#"Incompatible conditional operand types long and Comparable"#,
            ),
            (
                35,
                15,
                r#"l instanceof Integer"#,
                r#"Incompatible conditional operand types long and Integer"#,
            ),
            (
                36,
                15,
                r#"l instanceof Long"#,
                r#"Incompatible conditional operand types long and Long"#,
            ),
            (
                37,
                15,
                r#"l instanceof Boolean"#,
                r#"Incompatible conditional operand types long and Boolean"#,
            ),
            (
                38,
                15,
                r#"l instanceof Character"#,
                r#"Incompatible conditional operand types long and Character"#,
            ),
            (
                39,
                15,
                r#"l instanceof Number"#,
                r#"Incompatible conditional operand types long and Number"#,
            ),
            (
                40,
                15,
                r#"l instanceof Object"#,
                r#"Incompatible conditional operand types long and Object"#,
            ),
            (
                41,
                15,
                r#"l instanceof java.io.Serializable"#,
                r#"Incompatible conditional operand types long and Serializable"#,
            ),
            (
                42,
                15,
                r#"l instanceof String"#,
                r#"Incompatible conditional operand types long and String"#,
            ),
            (
                43,
                15,
                r#"l instanceof CharSequence"#,
                r#"Incompatible conditional operand types long and CharSequence"#,
            ),
            (44, 15, r#"l"#, r#"Type long cannot be safely cast to T"#),
            (45, 15, r#"l"#, r#"Type long cannot be safely cast to N"#),
            (46, 15, r#"l"#, r#"Type long cannot be safely cast to Q"#),
            (47, 15, r#"l"#, r#"Type long cannot be safely cast to S"#),
            (
                48,
                15,
                r#"l"#,
                r#"Type long cannot be safely cast to List<String>"#,
            ),
            (
                49,
                15,
                r#"l instanceof List"#,
                r#"Incompatible conditional operand types long and List<?>"#,
            ),
            (
                50,
                15,
                r#"l instanceof int"#,
                r#"Incompatible conditional operand types long and int"#,
            ),
            (
                51,
                15,
                r#"l instanceof long"#,
                r#"Incompatible conditional operand types long and long"#,
            ),
            (
                52,
                15,
                r#"l instanceof Runnable"#,
                r#"Incompatible conditional operand types long and Runnable"#,
            ),
            (
                53,
                15,
                r#"l"#,
                r#"Type long cannot be safely cast to Comparable<? super Integer>"#,
            ),
            (
                54,
                15,
                r#"l instanceof java.lang.constant.Constable"#,
                r#"Incompatible conditional operand types long and Constable"#,
            ),
            (
                55,
                15,
                r#"b"#,
                r#"Type boolean cannot be safely cast to Comparable<Integer>"#,
            ),
            (
                56,
                15,
                r#"b"#,
                r#"Type boolean cannot be safely cast to Comparable<String>"#,
            ),
            (
                57,
                15,
                r#"b instanceof Comparable"#,
                r#"Incompatible conditional operand types boolean and Comparable<?>"#,
            ),
            (
                58,
                15,
                r#"b"#,
                r#"Type boolean cannot be safely cast to Comparable<? extends Number>"#,
            ),
            (
                59,
                15,
                r#"b"#,
                r#"Type boolean cannot be safely cast to Comparable<Long>"#,
            ),
            (
                60,
                15,
                r#"b instanceof Comparable"#,
                r#"Incompatible conditional operand types boolean and Comparable"#,
            ),
            (
                61,
                15,
                r#"b instanceof Integer"#,
                r#"Incompatible conditional operand types boolean and Integer"#,
            ),
            (
                62,
                15,
                r#"b instanceof Long"#,
                r#"Incompatible conditional operand types boolean and Long"#,
            ),
            (
                63,
                15,
                r#"b instanceof Boolean"#,
                r#"Incompatible conditional operand types boolean and Boolean"#,
            ),
            (
                64,
                15,
                r#"b instanceof Character"#,
                r#"Incompatible conditional operand types boolean and Character"#,
            ),
            (
                65,
                15,
                r#"b instanceof Number"#,
                r#"Incompatible conditional operand types boolean and Number"#,
            ),
            (
                66,
                15,
                r#"b instanceof Object"#,
                r#"Incompatible conditional operand types boolean and Object"#,
            ),
            (
                67,
                15,
                r#"b instanceof java.io.Serializable"#,
                r#"Incompatible conditional operand types boolean and Serializable"#,
            ),
            (
                68,
                15,
                r#"b instanceof String"#,
                r#"Incompatible conditional operand types boolean and String"#,
            ),
            (
                69,
                15,
                r#"b instanceof CharSequence"#,
                r#"Incompatible conditional operand types boolean and CharSequence"#,
            ),
            (70, 15, r#"b"#, r#"Type boolean cannot be safely cast to T"#),
            (71, 15, r#"b"#, r#"Type boolean cannot be safely cast to N"#),
            (72, 15, r#"b"#, r#"Type boolean cannot be safely cast to Q"#),
            (73, 15, r#"b"#, r#"Type boolean cannot be safely cast to S"#),
            (
                74,
                15,
                r#"b"#,
                r#"Type boolean cannot be safely cast to List<String>"#,
            ),
            (
                75,
                15,
                r#"b instanceof List"#,
                r#"Incompatible conditional operand types boolean and List<?>"#,
            ),
            (
                76,
                15,
                r#"b instanceof int"#,
                r#"Incompatible conditional operand types boolean and int"#,
            ),
            (
                77,
                15,
                r#"b instanceof long"#,
                r#"Incompatible conditional operand types boolean and long"#,
            ),
            (
                78,
                15,
                r#"b instanceof Runnable"#,
                r#"Incompatible conditional operand types boolean and Runnable"#,
            ),
            (
                79,
                15,
                r#"b"#,
                r#"Type boolean cannot be safely cast to Comparable<? super Integer>"#,
            ),
            (
                80,
                15,
                r#"b instanceof java.lang.constant.Constable"#,
                r#"Incompatible conditional operand types boolean and Constable"#,
            ),
            (
                81,
                15,
                r#"c"#,
                r#"Type char cannot be safely cast to Comparable<Integer>"#,
            ),
            (
                82,
                15,
                r#"c"#,
                r#"Type char cannot be safely cast to Comparable<String>"#,
            ),
            (
                83,
                15,
                r#"c instanceof Comparable"#,
                r#"Incompatible conditional operand types char and Comparable<?>"#,
            ),
            (
                84,
                15,
                r#"c"#,
                r#"Type char cannot be safely cast to Comparable<? extends Number>"#,
            ),
            (
                85,
                15,
                r#"c"#,
                r#"Type char cannot be safely cast to Comparable<Long>"#,
            ),
            (
                86,
                15,
                r#"c instanceof Comparable"#,
                r#"Incompatible conditional operand types char and Comparable"#,
            ),
            (
                87,
                15,
                r#"c instanceof Integer"#,
                r#"Incompatible conditional operand types char and Integer"#,
            ),
            (
                88,
                15,
                r#"c instanceof Long"#,
                r#"Incompatible conditional operand types char and Long"#,
            ),
            (
                89,
                15,
                r#"c instanceof Boolean"#,
                r#"Incompatible conditional operand types char and Boolean"#,
            ),
            (
                90,
                15,
                r#"c instanceof Character"#,
                r#"Incompatible conditional operand types char and Character"#,
            ),
            (
                91,
                15,
                r#"c instanceof Number"#,
                r#"Incompatible conditional operand types char and Number"#,
            ),
            (
                92,
                15,
                r#"c instanceof Object"#,
                r#"Incompatible conditional operand types char and Object"#,
            ),
            (
                93,
                15,
                r#"c instanceof java.io.Serializable"#,
                r#"Incompatible conditional operand types char and Serializable"#,
            ),
            (
                94,
                15,
                r#"c instanceof String"#,
                r#"Incompatible conditional operand types char and String"#,
            ),
            (
                95,
                15,
                r#"c instanceof CharSequence"#,
                r#"Incompatible conditional operand types char and CharSequence"#,
            ),
            (96, 15, r#"c"#, r#"Type char cannot be safely cast to T"#),
            (97, 15, r#"c"#, r#"Type char cannot be safely cast to N"#),
            (98, 15, r#"c"#, r#"Type char cannot be safely cast to Q"#),
            (99, 15, r#"c"#, r#"Type char cannot be safely cast to S"#),
            (
                100,
                15,
                r#"c"#,
                r#"Type char cannot be safely cast to List<String>"#,
            ),
            (
                101,
                15,
                r#"c instanceof List"#,
                r#"Incompatible conditional operand types char and List<?>"#,
            ),
            (
                102,
                16,
                r#"c instanceof int"#,
                r#"Incompatible conditional operand types char and int"#,
            ),
            (
                103,
                16,
                r#"c instanceof long"#,
                r#"Incompatible conditional operand types char and long"#,
            ),
            (
                104,
                16,
                r#"c instanceof Runnable"#,
                r#"Incompatible conditional operand types char and Runnable"#,
            ),
            (
                105,
                16,
                r#"c"#,
                r#"Type char cannot be safely cast to Comparable<? super Integer>"#,
            ),
            (
                106,
                16,
                r#"c instanceof java.lang.constant.Constable"#,
                r#"Incompatible conditional operand types char and Constable"#,
            ),
            (
                107,
                16,
                r#"y"#,
                r#"Type byte cannot be safely cast to Comparable<Integer>"#,
            ),
        ],
    );
}

#[test]
fn colliding_interfaces_in_casts_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class C { void t(Object l, List<String> s) { Object a = (ArrayList<String> & Iterable<Integer>) l; Object b = (Iterable<Integer> & Collection<String>) l; Object c = (ArrayList<String> & Collection<String>) l; Object d = (ArrayList<String> & Runnable & Iterable<Integer>) s; Object e = (Comparable<String> & Comparable<Integer>) l; } }
"#,
        &[
            (
                2,
                58,
                r#"ArrayList<String> & Iterable<Integer>"#,
                r#"The interface Iterable cannot be implemented more than once with different arguments: Iterable<String> and Iterable<Integer>"#,
            ),
            (
                2,
                112,
                r#"Iterable<Integer> & Collection<String>"#,
                r#"The interface Iterable cannot be implemented more than once with different arguments: Iterable<String> and Iterable<Integer>"#,
            ),
            (
                2,
                222,
                r#"ArrayList<String> & Runnable & Iterable<Integer>"#,
                r#"The interface Iterable cannot be implemented more than once with different arguments: Iterable<String> and Iterable<Integer>"#,
            ),
            (
                2,
                287,
                r#"Comparable<String> & Comparable<Integer>"#,
                r#"The interface Comparable cannot be implemented more than once with different arguments: Comparable<String> and Comparable<Integer>"#,
            ),
        ],
    );
}

#[test]
fn primitive_types_after_the_first_cast_bound_like_ecj() {
    exact(
        "25",
        r#"interface A1 {}
class C { void t(Object v) { Object b3 = (A1 & int) v; } }
"#,
        &[(
            2,
            46,
            r#"& int"#,
            r#"Syntax error on token(s), misplaced construct(s)"#,
        )],
    );
}

#[test]
fn casts_from_intersections_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class C {
interface I1 { void m(); } interface I2<T> { } static class K1 { } static final class F1 { } static class K2<T> { } enum E1 { A }
record R1(int a) { }
interface I3 extends I2<String> { }
void a(Object o) { Runnable r = (Runnable) ((E1 & I2<String>) o); }
void b(Object o) { Runnable r = (Runnable) ((String & Comparable<?>) o); }
void c(Object o) { Runnable r = (Runnable) ((F1 & I1) o); }
void d(Object o) { I2<Integer> r = (I2<Integer>) ((K1 & I2<String>) o); }
void e(Object o) { K1 r = (K1) ((F1 & I1) o); }
void f(Object o) { String r = (String) ((I1 & I2<String>) o); }
void g(Object o) { Runnable r = (Runnable) ((R1 & I1) o); }
void h(Object o) { boolean r = ((F1 & I1) o) instanceof Runnable; }
void i(Object o) { K1 r = (K1) ((K2<String> & I1) o); }
void j(Object o) { F1 r = (F1) ((I1 & Runnable) o); }
void k(Object o) { Integer r = (Integer) ((String & I1) o); }
void l(Object o) { int r = (int) ((Integer & I1) o); }
void m(Object o) { int[] r = (int[]) ((Cloneable & I1) o); }
void n(Object o) { I1 r = (I1) ((F1 & Runnable) o); Object q = (Runnable) (F1) o; }
void p(Object o) { boolean r = ((Runnable & I3) o) instanceof I2<String>; boolean q = ((String & Runnable & List<String>) o) instanceof List<String>; }
<U extends K1 & I1> void q(U u) { Runnable r = (Runnable) u; String s = (String) u; F1 f = (F1) (I1) u; }
}
"#,
        &[
            (
                11,
                31,
                r#"(String) ((I1 & I2<String>) o)"#,
                r#"Cannot cast from C.I1 & C.I2<String> to String"#,
            ),
            (
                15,
                27,
                r#"(F1) ((I1 & Runnable) o)"#,
                r#"Cannot cast from C.I1 & Runnable to C.F1"#,
            ),
            (
                16,
                32,
                r#"(Integer) ((String & I1) o)"#,
                r#"Cannot cast from String & C.I1 to Integer"#,
            ),
            (
                19,
                64,
                r#"(Runnable) (F1) o"#,
                r#"Cannot cast from C.F1 to Runnable"#,
            ),
            (
                20,
                87,
                r#"((String & Runnable & List<String>) o)"#,
                r#"Type String & Runnable & List<String> cannot be safely cast to List<String>"#,
            ),
            (21, 73, r#"(String) u"#, r#"Cannot cast from U to String"#),
            (21, 92, r#"(F1) (I1) u"#, r#"Cannot cast from C.I1 to C.F1"#),
        ],
    );
}

#[test]
fn misplaced_primitive_types_in_casts_like_ecj() {
    exact(
        "25",
        r#"class C { interface I { } static <X> X id(X x) { return x; }
void a(Object o) { var v = (Miss & int) o; }
void c(Object o) { Object v = (int & I) o; }
void d(Object o) { Object v = (I & int) nope; }
void e(Object o) { Object v = (I & Miss) o; }
}
"#,
        &[
            (
                2,
                34,
                r#"& int"#,
                r#"Syntax error on token(s), misplaced construct(s)"#,
            ),
            (
                3,
                32,
                r#"int"#,
                r#"Base types are not allowed in intersection cast operator"#,
            ),
            (
                4,
                34,
                r#"& int"#,
                r#"Syntax error on token(s), misplaced construct(s)"#,
            ),
            (5, 36, r#"Miss"#, r#"Miss cannot be resolved to a type"#),
        ],
    );
}

#[test]
fn order_of_colliding_interfaces_in_casts_like_ecj() {
    exact(
        "25",
        r#"import java.util.*;
class C { interface I2<T> { } interface I3 extends I2<String> { } enum E { A } static class K implements I2<Long> { } interface Z extends I2<Integer> { }
void a(Object o) { Object v = (I2<Integer> & I2<String>) o; }
void b(Object o) { Object v = (I2 & I2<Integer>) o; }
void c(Object o) { Object v = (I2 & List<String> & I3) o; }
void d(Object o) { Object v = (Comparable<?> & Comparable<String>) o; }
void e(Object o) { Object v = (I2<Integer> & I3) o; }
void f(Object o) { Object v = (Z & I3) o; }
void g(Object o) { Object v = (K & I3 & Z) o; }
void h(Object o) { Object v = (E & I3 & Z) o; }
void i(Object o) { Object v = (I2<String> & Runnable & I2<Integer> & Comparable<E>) o; }
}
interface Top<T> { } class Ct implements Top<String> { } class Cu extends Ct implements Cw { } interface Cw extends Top<Integer> { }
"#,
        &[
            (
                3,
                32,
                r#"I2<Integer> & I2<String>"#,
                r#"The interface I2 cannot be implemented more than once with different arguments: C.I2<String> and C.I2<Integer>"#,
            ),
            (
                4,
                32,
                r#"I2 & I2"#,
                r#"The interface I2 cannot be implemented more than once with different arguments: C.I2<Integer> and C.I2"#,
            ),
            (
                5,
                32,
                r#"I2 & List<String> & I3"#,
                r#"The interface I2 cannot be implemented more than once with different arguments: C.I2<String> and C.I2"#,
            ),
            (
                6,
                32,
                r#"Comparable<?> & Comparable<String>"#,
                r#"The interface Comparable cannot be implemented more than once with different arguments: Comparable<String> and Comparable<?>"#,
            ),
            (
                7,
                32,
                r#"I2<Integer> & I3"#,
                r#"The interface I2 cannot be implemented more than once with different arguments: C.I2<String> and C.I2<Integer>"#,
            ),
            (
                8,
                32,
                r#"Z & I3"#,
                r#"The interface I2 cannot be implemented more than once with different arguments: C.I2<Integer> and C.I2<String>"#,
            ),
            (
                9,
                32,
                r#"K & I3 & Z"#,
                r#"The interface I2 cannot be implemented more than once with different arguments: C.I2<Integer> and C.I2<String>"#,
            ),
            (
                10,
                32,
                r#"E & I3 & Z"#,
                r#"The interface I2 cannot be implemented more than once with different arguments: C.I2<Integer> and C.I2<String>"#,
            ),
            (
                11,
                32,
                r#"I2<String> & Runnable & I2<Integer> & Comparable<E>"#,
                r#"The interface I2 cannot be implemented more than once with different arguments: C.I2<String> and C.I2<Integer>"#,
            ),
            (
                13,
                64,
                r#"Cu"#,
                r#"The interface Top cannot be implemented more than once with different arguments: Top<String> and Top<Integer>"#,
            ),
        ],
    );
}

#[test]
fn varargs_methods_without_variable_arguments_are_compared_like_ecj() {
    check(
        r#"import java.util.List;
class C {
 interface Run { void run() throws Throwable; }
 static Object cut(Object a, int... i) { return null; }
 static int[] cut(int[] a, int... i) { return null; }
 static <T> T[] cut(T[] a, int... i) { return null; }
 static <T> T cut(List<T> a, int... i) { return null; }
 static byte max(byte... a) { return 0; }
 static byte max(byte a, byte b, byte c) { return 0; }
 static double max(double... a) { return 0; }
 static short max(short... a) { return 0; }
 static void call(Run r) { }
 static void two(int... a) { }
 static void two(String... a) { }
 static <T> void two(T a, T b) { }
 void m(int[] a, String[] s) {
  int[] x = cut(a);
  int[] y = cut(a, 1);
  String[] z = cut(s);
  call(C::max);
  byte b = max();
  two();
 }
}
"#,
        &[(22, "The method two(int[]) is ambiguous for the type C")],
    );
}

#[test]
fn varargs_methods_without_arguments_beat_all_the_others_like_ecj() {
    check(
        r#"import java.util.List;
class C {
 static <T extends Number> void f(T... p) { }
 static void f(Integer... p) { }
 static <T> void f(Comparable<T>... p) { }
 static void g(int... p) { }
 static <T> void g(T... p) { }
 static void h(String a, long... p) { }
 static <T> void h(String a, T... p) { }
 static <T> void k(List<T>... p) { }
 static void k(int... p) { }
 static <T> void k(double... p) { }
 void m() {
  f();
  g();
  h("a");
  k();
 }
}
"#,
        &[
            (15, "The method g(int[]) is ambiguous for the type C"),
            (
                16,
                "The method h(String, long[]) is ambiguous for the type C",
            ),
            (
                17,
                "The method k(List<Object>[]) is ambiguous for the type C",
            ),
        ],
    );
}

#[test]
fn raw_collections_keep_their_type_in_inferred_calls_like_ecj() {
    check(
        r#"import java.util.*;
import java.util.function.Supplier;
import java.util.stream.*;
class C {
 static <T> Supplier<Set> sets() { return null; }
 static <E, L extends Collection<E>> Collector<E, ?, L> to(Supplier<L> s) { return null; }
 static Supplier<Set> raws() { return null; }
 static <T> List<T> with(List<T> l, T t) { return null; }
 void m(Stream<String> s, List raw) {
  Set<String> a = s.collect(Collectors.toCollection(sets()));
  Collector<String, ?, Set<String>> b = to(raws());
  Set d = s.collect(to(raws()));
  String c = with(raw, "").get(0);
 }
}
"#,
        &[(13, "Type mismatch: cannot convert from Object to String")],
    );
}

#[test]
fn method_references_keep_their_result_like_ecj() {
    check(
        r#"import java.util.*;
import java.util.function.*;
class C {
 static class B { }
 List<String> names(Class<B> c) { return null; }
 static <T> List<T> copy(List<T> l) { return null; }
 static <T, R> R apply(Function<T, R> f, T t) { return null; }
 void m(Class c, List l) {
  List<String> a = apply(this::names, c);
  Function<Class, List<String>> b = this::names;
  String d = apply(C::copy, l).get(0);
  String e = names(c).get(0);
 }
}
"#,
        &[
            (11, "Type mismatch: cannot convert from Object to String"),
            (12, "Type mismatch: cannot convert from Object to String"),
        ],
    );
}

#[test]
fn generic_method_references_with_raw_arguments_keep_their_casts_like_ecj() {
    check(
        r#"import java.util.*;
import java.util.function.*;
class C {
 static class P<E, L extends Collection<E>> { P(L l) { } }
 static <T> List<T> copy(List<T> l) { return l; }
 static <T, R> R apply(Function<T, R> f, T t) { return null; }
 static <T> List<T> list(T t) { return null; }
 static <E, L extends Collection<E>> E first(L l) { return null; }
 void m(List raw) {
  Object a = (P<String, Set<String>>) new P<>(apply(C::copy, raw)) { };
  Object b = (List<String>) list(first(apply(C::copy, raw)));
 }
}
"#,
        &[],
    );
}

#[test]
fn raw_bounds_keep_the_inferred_result_when_it_fits_like_ecj() {
    check(
        r#"import java.util.*;
import java.util.function.*;
class C {
 static class P<A, B> { }
 static <E, L extends Collection<E>> P<E, L> pair(Supplier<L> s) { return null; }
 static <E, L extends Collection<E>> E first(L s) { return null; }
 static <T> T id(T t) { return t; }
 void m(Supplier<Set> s, Set r) {
  P<String, Set<String>> a = pair(s);
  P<String, List<String>> b = pair(s);
  String c = first(r);
  P<String, List<String>> d = (P<String, List<String>>) pair(s);
  Supplier<P<String, Set<String>>> e = () -> pair(s);
  P<String, Set<String>> f = id(pair(s));
  P<String, Set> g = (P<String, Set>) id(pair(s));
  P<String, Set<String>> h = (P<String, Set<String>>) id(pair(() -> r));
 }
}
"#,
        &[],
    );
}

#[test]
fn raw_bounds_of_mapped_functions_erase_only_their_result_like_ecj() {
    check(
        r#"import java.util.*;
import java.util.stream.*;
class C {
 static <T, L extends Collection<T>> L same(L l) { return l; }
 static <K, V, M extends Map<K, V>> M map(M m) { return m; }
 void m(List raw, Map rawMap) {
  int a = Optional.of(raw).map(C::same).get().size();
  int b = Optional.of(raw).map(x -> same(x)).get().size();
  int c = Stream.of(rawMap).map(C::map).findFirst().get().size();
  List<List> d = List.of(raw).stream().map(C::same).toList();
  List<String> e = List.of(raw).stream().map(C::same).toList();
 }
}
"#,
        &[(
            11,
            "Type mismatch: cannot convert from List<List> to List<String>",
        )],
    );
}

#[test]
fn inner_classes_inherited_by_generic_classes_like_ecj() {
    check(
        r#"import java.util.List;
class Base<T> { class Inner { T value; } }
class S1<X extends S1.Inner> extends Base<String> { String get(X x) { return x.value; } }
class S2<X> extends Base<List<String>> { }
class S3<X> extends S2<X> { }
class S4 extends Base { }
class C {
 void a(S2.Inner x) { String s = x.value.get(0); }
 void b(S3.Inner x) { String s = x.value.get(0); }
 void c(S4.Inner x) { String s = x.value; }
}
"#,
        &[(10, "Type mismatch: cannot convert from Object to String")],
    );
}

#[test]
fn anonymous_classes_skip_the_instance_being_constructed_like_ecj() {
    check(
        r#"class C {
 C() { }
 C(In i) { }
 C(Object o, int k) { }
 class In { }
 static class D extends C {
  class E extends C { E() { super(new In() { }); } }
  class F extends C { F() { super(new Object() { In z = new In(); }, 1); } }
  class G extends C { G() { this(new In() { }); } G(In i) { } }
 }
}
"#,
        &[],
    );
}

#[test]
fn inner_classes_inferred_for_anonymous_diamonds_like_ecj() {
    check(
        r#"class C {
 void m() {
  new Box<C>().inner(new Box<>() { });
  new Box<C>().nested(new Box<>() { });
 }
}
class Box<T> {
 private class In { }
 private static class St { }
 void inner(Box<In> p) { }
 void nested(Box<St> p) { }
}
"#,
        &[(4, "The type Box$St is not visible")],
    );
}

#[test]
fn qualified_types_of_record_components_like_ecj() {
    check(
        r#"import java.lang.annotation.*;
@Target(ElementType.TYPE_USE) @interface T { }
record C(@T java.util.Date a, @T java.util.List<String> b, @T java.util.Date[] c) { }
class D { @T java.util.Date a; }
record E(@T Thread.State a) { }
"#,
        &[
            (
                4,
                "Illegally placed annotation: type annotations must directly precede the simple name of the type they are meant to affect (or the [] for arrays)",
            ),
            (
                5,
                "Type annotations are not allowed on type names used to access static members",
            ),
        ],
    );
}

#[test]
fn qualified_record_components_keep_their_annotations_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let path = work.path().join("C.java");
    let source = r#"import java.lang.annotation.*;
class C {
 @Target(ElementType.TYPE_USE) @Retention(RetentionPolicy.RUNTIME) @interface A { }
 @Target({ElementType.METHOD, ElementType.TYPE_USE}) @Retention(RetentionPolicy.RUNTIME) @interface M { }
 record R(@A java.util.Date a, @M java.lang.@A String b, @M Thread.State c) { }
 public static void main(String[] args) throws Exception {
  for (int i = 0; i < 3; i++) {
   var c = R.class.getRecordComponents()[i];
   System.out.println(c.getAnnotatedType());
   System.out.println(c.getAccessor().getAnnotatedReturnType());
   System.out.println(R.class.getDeclaredFields()[i].getAnnotatedType());
   System.out.println(R.class.getDeclaredConstructors()[0].getAnnotatedParameterTypes()[i]);
  }
 }
}
"#;
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .args(["--mode=ecj", "-21", "-nowarn", "-proc:none", "-d"])
        .arg(work.path())
        .arg(&path)
        .env("JAVA_HOME", &jdk.home)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{text}");
    let output = Command::new(jdk.home.join("bin/java"))
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path())
        .arg("C")
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 12, "{text}");
    let types = [
        "@C.A() java.util.Date",
        "@C.M() @C.A() java.lang.String",
        "@C.M() java.lang.Thread$State",
    ];
    for (shown, expected) in lines.chunks(4).zip(types) {
        assert!(shown.iter().all(|l| *l == expected), "{text}");
    }
}

#[test]
fn inherited_varargs_methods_without_arguments_lose_like_ecj() {
    check(
        r#"class C {
 interface Get { int get(); }
 static class P {
  <T> String f(T... p) { return null; }
  static <T> String s(T... p) { return null; }
  <T> String x(String a, T... p) { return null; }
 }
 static class K extends P {
  int f(String... p) { return 0; }
  static int s(String... p) { return 0; }
  int x(String a, String... p) { return 0; }
  int own() { return f(); }
  String up() { return super.f(); }
 }
 interface J { default <T> String f(T... p) { return null; } }
 interface I { default <T> String f(T... p) { return null; } }
 static class D implements J { public int f(String... p) { return 0; } }
 static class Two implements J, I {
  public <T> String f(T... p) { return null; }
  public int f(String... p) { return 0; }
 }
 static class N { N(String... p) { } <T> N(T... p) { } }
 void m() {
  int a = new K().f();
  int b = K.s();
  int c = new K().x("a");
  int d = new D().f();
  Get g = new K()::f;
  new Two().f();
  new N();
  raw();
 }
 static void raw(Comparable... p) { }
 static <T extends Object & Comparable<? super T>> void raw(T... p) { }
}
"#,
        &[
            (29, "The method f(Object[]) is ambiguous for the type C.Two"),
            (30, "The constructor C.N(String[]) is ambiguous"),
            (
                31,
                "The method raw(Comparable[]) is ambiguous for the type C",
            ),
        ],
    );
}

#[test]
fn nested_calls_with_raw_arguments_keep_the_outer_result_like_ecj() {
    check(
        r#"import java.util.*;
import java.util.stream.*;
class A {
 static <T extends Comparable<? super T>> T max(Collection<? extends T> c) { return null; }
 static <T, C extends Collection<T>> C into(C c, T t) { return c; }
 static <T> T id(T t) { return t; }
 static <T> List<T> copy(Collection<T> c) { return null; }
 static List raw() { return null; }
 static Stream stream() { return null; }
 void m() {
  String a = max(into(raw(), raw().get(0)));
  CharSequence b = max(id(stream().toList()));
  String c = max(copy(raw()));
  List<String> d = List.of(max(id(raw())));
  Object e = max(id(raw()));
  String f = max(raw());
 }
}
"#,
        &[(
            16,
            "Type mismatch: cannot convert from Comparable to String",
        )],
    );
}

#[test]
fn sealed_members_of_local_classes_need_no_subclass_like_ecj() {
    check(
        r#"class Y {
 void m() {
  class C {
   sealed class S { }
   sealed interface I { }
   class D { sealed class T { } }
  }
  Object o = new Object() { sealed interface J { } };
  Runnable r = () -> { record R() { sealed interface K { } } };
 }
 void n() {
  class C {
   sealed class S { }
   final class A extends S { }
  }
 }
 sealed class M { }
}
"#,
        &[
            (14, "The local type A may not have a sealed supertype C.S"),
            (
                17,
                "Sealed type M lacks a permits clause and no type from the same compilation unit declares M as its direct supertype",
            ),
        ],
    );
}

#[test]
fn exceptions_of_anonymous_initializers_reach_the_inference_like_ecj() {
    check(
        r#"import java.io.*;
class A {
 interface Run<X extends Throwable> { void run() throws X; }
 interface Get<T, X extends Throwable> { T get() throws X; }
 static <X extends Throwable> void run(Run<X> r) throws X { r.run(); }
 static <T, X extends Throwable> T get(Get<T, X> g) throws X { return g.get(); }
 void m(boolean b) throws IOException {
  run(() -> { new Object() { { if (b) throw new IOException(); } }; });
  Object o = get(() -> new Object() { Reader r = new FileReader("f"); });
  run(() -> { new Object() { { new Object() { { if (b) throw new IOException(); } }; } }; });
 }
 void n(boolean b) {
  run(() -> { new Object() { { if (b) throw new IOException(); } }; });
  run(() -> { new Object() { void f() throws IOException { throw new IOException(); } }; });
 }
}
"#,
        &[(13, "Unhandled exception type IOException")],
    );
}

#[test]
fn inherited_varargs_methods_which_are_not_generic_lose_like_ecj() {
    check(
        r#"import java.util.List;
class C {
 static class P {
  String f(double... p) { return null; }
  static String s(List... p) { return null; }
  String x(String a, Integer... p) { return null; }
 }
 static class K extends P {
  int f(List... p) { return 0; }
  static int s(int... p) { return 0; }
  int x(String a, List<?>... p) { return 0; }
  int own() { return f(); }
  String up() { return super.f(); }
 }
 interface J {
  default String f(double... p) { return null; }
  default int g(List<?>... p) { return 0; }
 }
 static class D implements J {
  public int f(List... p) { return 0; }
  public int g(List... p) { return 0; }
  public int g(Object[]... p) { return 0; }
 }
 static class G<X> { String f(CharSequence... p) { return null; } }
 static class H<X> extends G<X> { int f(Class<?>... p) { return 0; } }
 void m() {
  int a = new K().f();
  int b = K.s();
  int c = new K().x("a");
  int d = new D().f();
  int e = new H<String>().f();
  new D().g();
 }
}
"#,
        &[(32, "The method g(List[]) is ambiguous for the type C.D")],
    );
}

#[test]
fn yield_before_a_parenthesis_with_a_body_is_a_statement_like_ecj() {
    check(
        r#"class Y {
 static int g(int i) { return i; }
 static int m(int i) {
  return switch (i) {
   case 1 -> { yield (switch (i) { case 1, 2 -> 3; default -> 4; }); }
   case 2 -> { yield (new int[] { 1, 2 })[0]; }
   case 3 -> { yield (new Object() { int a = 1, b; }.a); }
   case 4 -> { yield (g(1)); }
   default -> 0;
  };
 }
}
"#,
        &[],
    );
}

#[test]
fn a_method_erases_its_result_around_a_raw_generic_call_like_ecj() {
    check(
        r#"import java.util.*;
class C { static class P<T> { P<T> self(P<T> p) { return this; } String str(P<T> p) { return null; } List<T> l(List<T> x) { return null; } }
 static List raw() { return null; } static <T> T id(T t) { return t; } static <T> T max(Collection<? extends T> c) { return null; } static P rp() { return null; } static List<String> k(List<String> x) { return null; }
 void m(P<?> w, P<String> s, P<Integer> i) {
  List<String> a = w.l(id(raw())) ;
  P<String> b = w.self(id(rp()));
  P<Integer> c = s.self(id(rp()));
  String d = id(s.str(id(rp())));
  List<Integer> e = k(id(raw()));
  List<Integer> f = id(k(id(raw())));
  String g = max(id(raw()));
  String h = max(raw());
  String j = max(k(id(raw())));
  List<Integer> q = k(raw());
 }
}
"#,
        &[(12, "Type mismatch"), (13, "Type mismatch")],
    );
}

#[test]
fn branches_with_method_references_are_inferred_together_like_ecj() {
    check(
        r#"import java.util.*;
import java.util.stream.*;
class B {
 static class Box<T> { T t; Box(T t) { this.t = t; } T get() { return t; } }
 static <Z> Box<Z> box(Z z) { return new Box<>(z); }
 static <T> T id(T t) { return t; }
 static Stream<String> s() { return Stream.of("a"); }
 int m(boolean b, int i) {
  List<String> x = id(b ? s().collect(ArrayList::new, ArrayList::add, ArrayList::addAll) : List.of("a"));
  Object o = id(b ? s().collect(() -> new ArrayList<>(), (l, e) -> l.add(e), (l, e) -> l.addAll(e)) : List.of("a"));
  return box(switch (i) {
   case 1 -> s().collect(ArrayList::new, ArrayList::add, ArrayList::addAll);
   case 2 -> (List.of("a"));
   default -> b ? s().collect(ArrayList::new, ArrayList::add, ArrayList::addAll) : List.of("b");
  }).get().size();
 }
}
"#,
        &[],
    );
}

#[test]
fn only_a_poly_call_keeps_its_result_around_a_raw_generic_call_like_ecj() {
    check(
        r#"import java.util.*; import java.util.function.*;
class C { static class P<T> { P<T> self(P<T> p) { return p; } <U> P<T> gs(P<T> p, U u) { return p; } static <X> P<X> of(List<X> l) { return new P<>(); } <U> U gu(P<T> p, U u) { return u; } }
 static List raw() { return new ArrayList(List.of("b")); } static P rp() { return new P(); } static <T> T id(T t) { return t; } static <U> P<String> g(P<String> p, U u) { return p; } static <U> P<U> gg(P<String> p, U u) { return null; } static <U> List<String> gl(List<String> p, U u) { return p; } static <U> void gv(P<String> p, U u) { } static <U> int gi(P<String> p, U u) { return 1; }
 static List rawf;
 void m(P<?> w, P<String> ps, boolean b, int n) {
  P<Integer> a1 = g(id(rp()), 1);
  P<Integer> a2 = g(rp(), 1);
  P<Integer> a3 = id(g(id(rp()), 1));
  P<Integer> a4 = ps.gs(id(rp()), 1);
  P<Integer> a5 = gg(id(rp()), 1);
  P<Integer> a6 = gg(rp(), 1);
  List<Integer> a7 = gl(id(raw()), 1);
  P<Integer> a9 = C.<Integer>g(id(rp()), 1);
  P<String> b1 = w.self(P.of(id(raw())));
  P<String> b2 = w.self(P.of(raw()));
  P<String> b3 = w.self(id(P.of(id(raw()))));
  P<String> b4 = w.gs(P.of(id(raw())), 1);
  P<Integer> b5 = ps.self(P.of(id(raw())));
  P<Integer> b6 = ps.self(P.of(raw()));
  P<Integer> b7 = g(P.of(id(raw())), 1);
  P<Integer> e6 = ps.self((id(rp())));
 }
}
"#,
        &[],
    );
}

#[test]
fn a_conditional_argument_does_not_erase_the_result_like_ecj() {
    check(
        r#"import java.util.*; import java.util.function.*;
class C { static class P<T> { P<T> self(P<T> p) { return p; } T get(P<T> p) { return null; } <U> P<T> gs(P<T> p, U u) { return p; } P<T> two(P<T> p, P<T> q) { return p; } P<T> vs(P<T>... p) { return null; } List<T> l(List<T> p) { return p; } P<T> sp(Supplier<P<T>> p) { return null; } P() { } P(P<T> p) { } }
 static List raw() { return null; } static P rp() { return new P(); } static <T> T id(T t) { return t; } static List<String> k(List<String> l) { return l; } static P<String> st(P<String> p) { return p; }
 static class R { P pf; }
 void m(P<?> w, P<String> ps, boolean b, int n, P r, R rr) {
  P<Integer> a1 = ps.self(b ? r : r);
  P<Integer> a2 = ps.self(b ? r : null);
  P<Integer> a3 = ps.self(b ? (P) r : ps);
  P<Integer> a4 = ps.self(b ? rr.pf : ps);
  P<Integer> a5 = ps.self(b ? new P() : ps);
  P<Integer> a6 = ps.self((b ? r : ps));
  P<Integer> a7 = ps.self(b ? b ? r : ps : ps);
  P<Integer> a8 = ps.self(switch (n) { case 1 -> r; default -> ps; });
  P<Integer> a9 = ps.self(switch (n) { case 1: yield r; default: yield ps; });
  P<Integer> b1 = ps.two(b ? r : ps, r);
  P<Integer> b2 = ps.two(b ? r : ps, ps);
  P<Integer> b3 = ps.vs(b ? r : ps);
  P<Integer> b4 = ps.vs(b ? r : ps, ps);
  P<Integer> b5 = st(b ? r : ps);
  List<Integer> b6 = k(b ? raw() : null);
  P<Integer> b7 = id(st(b ? r : ps));
  P<Integer> b9 = ps.sp(() -> b ? r : ps);
  P<Integer> c1 = ps.sp(() -> r);
  String c2 = ps.get(b ? r : ps);
  P<String> c3 = w.self(b ? r : r);
  Object c4 = ps.self(b ? r : ps).get(null).length();
  P<Integer> c5 = ps.self(b ? r : ps).self(null);
  P<Integer> c6 = ps.sp(b ? () -> r : () -> r);
  P<Integer> c7 = ps.self(b ? id(r) : id(ps));
  P<Integer> c8 = ps.self(id(b ? r : ps));
  P<Integer> c9 = ps.self(id(b ? r : r));
 }
}
"#,
        &[
            (6, "Type mismatch"),
            (7, "Type mismatch"),
            (8, "Type mismatch"),
            (9, "Type mismatch"),
            (10, "Type mismatch"),
            (11, "Type mismatch"),
            (12, "Type mismatch"),
            (13, "Type mismatch"),
            (14, "Type mismatch"),
            (16, "Type mismatch"),
            (17, "Type mismatch"),
            (18, "Type mismatch"),
            (19, "Type mismatch"),
            (20, "Type mismatch"),
            (21, "Type mismatch"),
            (22, "Type mismatch"),
            (23, "Type mismatch"),
            (25, "Type mismatch"),
            (27, "Type mismatch"),
            (28, "Type mismatch"),
            (29, "Type mismatch"),
        ],
    );
}

#[test]
fn permits_cycles_end_like_ecj() {
    check(
        r#"class A {
 sealed interface Q permits R { }
 sealed interface R extends Q permits S { }
 sealed interface S extends R permits Q { }
 int q(Q q) { return switch (q) { case R r -> 1; }; }
}
"#,
        &[(4, "Permitted type")],
    );
}

#[test]
fn record_members_reject_the_modifiers_of_ecj() {
    check(
        r#"class A {
 record B(int a) { native void m(); }
 record C(int a) { static C { } }
 record D(int a) { public private D { } }
 record E(int a) { <T> E(int a) { this.a = a; } }
 record F(int a, String a) { }
 record G(int a) { public G { } }
 class H extends G { H() { super(1); } }
}
"#,
        &[
            (2, "Illegal modifier native for method m"),
            (3, "Illegal modifier for the constructor in type C"),
            (4, "can only set one of public / protected / private"),
            (5, "Canonical constructor E"),
            (6, "Duplicate component a in record"),
            (6, "Duplicate component a in record"),
            (8, "The record A.G cannot be the superclass of H"),
            (8, "The constructor Object(int) is undefined"),
        ],
    );
}

#[test]
fn constructor_references_check_their_type_like_ecj() {
    check(
        r#"import java.util.*;
import java.util.function.*;
class A<T> {
 static abstract class B { }
 static class G<X> { }
 Supplier<B> a = B::new;
 Supplier<G<?>> b = G<?>::new;
 IntFunction<Object> c = List<String>[]::new;
 IntFunction<T[]> d = T[]::new;
 Supplier<G<G<?>>> e = G<G<?>>::new;
 IntFunction<Object> f = List<?>[]::new;
}
"#,
        &[
            (6, "Cannot instantiate the type A.B"),
            (7, "Cannot instantiate the type A.G<?>"),
            (8, "Cannot create a generic array of List<String>"),
            (9, "Cannot create a generic array of T"),
        ],
    );
}

#[test]
fn groups_do_not_fall_through_to_a_pattern_like_ecj() {
    check(
        r#"class A {
 void f() { }
 void a(Object v) { switch (v) { case null: f(); case Object o: } }
 void b(Object v) { switch (v) { case null: case Object o: } }
 void c(Object v) { switch (v) { case String s: case Object o: } }
 void d(Object v) { switch (v) { case null: f(); break; case Object o: } }
}
"#,
        &[
            (3, "Illegal fall-through to a pattern"),
            (4, "Illegal fall-through to a pattern"),
            (5, "Illegal fall-through from a case label pattern"),
            (5, "Illegal fall-through to a pattern"),
        ],
    );
}

#[test]
fn casts_ignore_the_final_class_behind_a_bounding_variable_like_ecj() {
    check(
        r#"import java.util.*;
class O<T> { class Q { } }
final class Fin { }
class X {
 <A extends Fin, B extends A> Object a(O<Runnable>.Q v) { return (O<? extends B>.Q) v; }
 <A extends Fin, B extends A> boolean b(O<Runnable>.Q v, O<? extends B>.Q w) { return v == w; }
 <A extends Fin, B extends A> Object c(List<Runnable> v) { return (List<? extends B>) v; }
 <A extends Fin> Object d(List<Runnable> v) { return (List<? extends A>) v; }
}
"#,
        &[(8, "Cannot cast from List<Runnable>")],
    );
}

#[test]
fn casts_compare_the_enclosing_type_arguments_like_ecj() {
    check(
        r#"class Outer<T> { class Maybe<U> { } class Sub<V> extends Maybe<V> { } }
class A {
 Object a(Outer<Integer>.Maybe<?> m) { return (Outer<String>.Maybe<?>) m; }
 Object b(Outer<?>.Maybe<?> m) { return (Outer<String>.Sub<Long>) m; }
 boolean c(Outer<Integer>.Sub<?> m, Outer<String>.Maybe<?> n) { return m == n; }
 boolean d(Outer<Integer>.Sub<?> m, Outer<?>.Maybe<?> n) { return m == n; }
}
"#,
        &[
            (3, "Cannot cast from Outer<Integer>.Maybe<"),
            (5, "Incompatible operand types"),
        ],
    );
}

#[test]
fn casts_compare_the_type_arguments_like_ecj() {
    check(
        r#"import java.util.*;
class A {
 Object a(List<Object> x) { return (Collection<? extends CharSequence>) x; }
 boolean b(List<Object> x, Collection<? extends CharSequence> y) { return x == y; }
 Object c(List<List<Object>> x) { return (Collection<? extends List<String>>) x; }
 Object d(List<Integer> x) { return (Collection<? extends CharSequence>) x; }
}
"#,
        &[(6, "Cannot cast from List<Integer>")],
    );
}

#[test]
fn the_grammar_of_ecj_rejects_what_javac_reads() {
    let refused = [
        (
            "class A { int m(int n) { return switch (n) { default -> \"b\"; }.length(); } }",
            1,
        ),
        ("class A { Object o = (Comparable<Integer>) -1; }", 1),
        (
            "class A { java.util.function.Supplier<Object> s = this::new; }",
            1,
        ),
        (
            "class A { java.util.function.Supplier<Object> s = super::new; }",
            1,
        ),
        (
            "class A { void m() { final default record R(int a) { } } }",
            1,
        ),
        ("enum A { <T> X }", 4),
        ("record A(int a) { <T> A { } }", 2),
    ];
    for (source, count) in refused {
        check(source, &vec![(1, "Syntax error"); count]);
    }
    check(
        "class A { java.util.function.IntConsumer c = (final default int i) -> { }; }",
        &[(1, "misplaced construct"), (1, "delete these tokens")],
    );
    let accepted = [
        "class A { int m(int n) { return (switch (n) { default -> \"b\"; }).length(); } }",
        "class A { Object o = (Comparable<Integer>) (-1); long l = (long) -1; }",
        "class A { java.util.function.IntFunction<int[]> s = int[]::new; }",
    ];
    for source in accepted {
        check(source, &[]);
    }
}

#[test]
fn type_annotations_are_placed_like_ecj() {
    check(
        r#"import java.lang.annotation.*;
class A {
 @Target(ElementType.TYPE_USE) @interface T { }
 @Target(ElementType.METHOD) @interface M { }
 @Target({ElementType.TYPE_USE, ElementType.FIELD}) @interface F { }
 void a(@T java.util.Date... d) { }
 enum E { @T X }
 enum G { @F X }
 java.util.function.Supplier<Object> b = @M Object::new;
 java.util.function.Supplier<Object> c = @T java.lang.Object::new;
 <X> @T void m() { }
}
"#,
        &[
            (6, "Illegally placed annotation"),
            (7, "Syntax error, type annotations are illegal here"),
            (9, "The annotation @A.M is disallowed for this location"),
            (10, "Illegally placed annotation"),
        ],
    );
}

#[test]
fn standalone_conditionals_capture_their_branches_like_ecj() {
    check(
        r#"import java.util.*;
class C {
  interface A<T extends Comparable<T>> { }
  static int f(List<? super Integer> l) { return 0; }
  static String f(Collection<?> l) { return ""; }
  void a(boolean b, List<? super Integer> x, List<? super Integer> y) { var z = b ? x : y; String s = f(z); }
  void b(int i, List<? super Integer> x, List<? super Integer> y) { var z = switch (i) { case 0 -> x; default -> y; }; String s = f(z); }
  void c(boolean b, List<? super Integer> x) { var z = b ? x : null; int s = f(z); }
  void d(boolean b, List<? super Integer>[] x) { var z = b ? x[0] : x[1]; String s = f(z); }
  void e(boolean b, List<? super Integer> x, List<? super Integer> y) { (b ? x : y).add(1); }
  void f(boolean b, List<? super Integer> x, List<? super Integer> y) { List<? super Integer> z = b ? x : y; int s = f(b ? x : y); }
}
"#,
        &[(10, "is not applicable for the arguments (int)")],
    );
}

#[test]
fn a_raw_branch_erases_the_result_of_a_nested_call_like_ecj() {
    check(
        r#"import java.util.*;
class A {
 static int o(Object a) { return 0; }
 static String o(String a) { return null; }
 static String o(char[] a) { return null; }
 static <T> T head(List<T> l) { return null; }
 static <T> List<T> copy(List<? extends T> l) { return null; }
 static <T> T id(T t) { return t; }
 static List raw() { return null; }
 static <T> List gen(T t) { return null; }
 static class Box<T> { Box(List<T> l) { } T get() { return null; } }
 static int q(Object a) { return 0; }
 static String q(Comparable<?> a) { return null; }
 static <T> T first(T a, T b) { return a; }
 static <T> T two(List<T> l, T t) { return t; }
 void m(List raw, List<String> strs, boolean b, int n) {
  int a = o(head(b ? raw : raw));
  int c = o(head(b ? null : (raw())));
  int d = o(head(switch (n) { case 0 -> raw; default -> b ? null : raw; }));
  int e = o(head(b ? gen(1) : null));
  int f = o(new Box<>(b ? raw : null).get());
  int g = o(id(head(b ? raw : raw)));
  String h = o(head(b ? strs : strs));
  String i = head(copy(b ? raw : raw));
  String j = head(copy(b ? raw : copy(strs)));
  String k = head(b ? raw : raw);
  int p = q(first(head(b ? raw : strs), 1));
  int r = q(id(head(b ? raw : strs)));
  int s = q(id(two(raw, "s")));
  String t = q(head(b ? raw : strs));
 }
}
"#,
        &[(26, "Type mismatch: cannot convert from Object to String")],
    );
}

#[test]
fn nested_calls_infer_unchecked_exceptions_like_ecj() {
    check(
        r#"import java.io.*; import java.util.*; import java.util.function.*;
class A {
 interface R<E extends Exception> { void r() throws E; }
 static class C<E extends Exception> implements R<E> { public void r() throws E { } }
 static class I<E extends IOException> implements R<E> { public void r() throws E { } }
 static <E extends Exception> void run(R<E> r) throws E { }
 static <E extends Exception> void no(R<E> r) { }
 static <E extends Exception> void rw(R<? extends E> r) throws E { }
 static <E extends Exception> void su(Supplier<R<E>> s) throws E { }
 static <E extends Exception> void two(R<E> a, R<E> b) throws E { }
 static <E extends Exception, F extends E> void ef(R<F> r) throws F { }
 static <E extends Exception> R<E> mk() { return null; }
 static <E extends Exception> R<E> mkt() throws E { return null; }
 static <E extends Exception> R<E> id(R<E> r) { return r; }
 static <T> T any(T t) { return t; }
 void m() {
  run(new R<>() { public void r() { } });
  run(new C<>());
  run(mk());
  run(id(new C<>()));
  run(any(mk()));
  rw(new C<>());
  su(() -> mk());
  su(C::new);
  two(mk(), new C<>());
  ef(mk());
  Object o = mkt();
 }
 void n() {
  no(mk());
  two(mk(), (R<IOException>) null);
  run(new I<>());
  R<Exception> r = mkt();
 }
}
"#,
        &[
            (31, "Unhandled exception type IOException"),
            (32, "Unhandled exception type IOException"),
            (33, "Unhandled exception type Exception"),
        ],
    );
}

#[test]
fn overriding_methods_throw_the_substituted_exceptions_like_ecj() {
    check(
        r#"import java.io.*;
class A {
 interface R<E extends Exception> { void r() throws E; }
 interface G { <E extends Exception> void g() throws E; }
 static class S<E extends Exception> { void s() throws E { } }
 class A1 implements R<RuntimeException> { public void r() throws IOException { } }
 class A2 implements R<IOException> { public void r() throws FileNotFoundException { } }
 class A3 implements R { public void r() throws IOException { } }
 class A4<E extends Exception> implements R<E> { public void r() throws IOException { } }
 class A5<E extends Exception, F extends E> implements R<E> { public void r() throws F { } }
 class A6 implements G { public <X extends Exception> void g() throws X { } }
 class A7 implements G { public <X extends Exception> void g() throws IOException { } }
 class A8 implements G { public void g() throws Exception { } }
 class A9 extends S<FileNotFoundException> { void s() throws IOException { } }
 class B1<E extends Exception> implements R<IOException> { public void r() throws E { } }
 Object a = new R<RuntimeException>() { public void r() throws IOException { } };
 R<? extends IOException> b = new R<>() { public void r() throws IOException { } };
}
"#,
        &[
            (
                6,
                "Exception IOException is not compatible with throws clause in A.R<RuntimeException>.r()",
            ),
            (
                9,
                "Exception IOException is not compatible with throws clause in A.R<E>.r()",
            ),
            (
                12,
                "Exception IOException is not compatible with throws clause in A.G.g()",
            ),
            (
                14,
                "Exception IOException is not compatible with throws clause in A.S<FileNotFoundException>.s()",
            ),
            (
                15,
                "Exception E is not compatible with throws clause in A.R<IOException>.r()",
            ),
            (
                16,
                "Exception IOException is not compatible with throws clause in A.R<RuntimeException>.r()",
            ),
        ],
    );
}

#[test]
fn switch_results_with_wildcards_are_captured_like_ecj() {
    check(
        r#"import java.util.*;
class A {
 static <T> T head(List<T> l) { return null; }
 static <T> List<T> copy(List<? extends T> l) { return null; }
 void m(List<?> w, List raw, List<? extends Number> e, int n) {
  Object a = head(switch (n) { case 0 -> w; default -> raw; });
  Object b = head(switch (n) { case 0 -> null; default -> w; });
  Number c = head(switch (n) { default -> e; });
  List<Number> d = copy(switch (n) { case 0 -> e; default -> e; });
  Number f = head(switch (n) { case 0: yield e; default: yield null; });
 }
}
"#,
        &[],
    );
}

#[test]
fn raw_types_inferred_through_an_equality_are_kept_like_ecj() {
    check(
        r#"import java.util.*; import java.util.function.*; import java.util.stream.*;
class A {
 static <T> Collection<T> set(Collection<T> c) { return c; }
 static <T> int size(Collection<T> c) { return 1; }
 static <T, C extends Collection<T>> C fill(T t, Supplier<C> s) { return null; }
 void m(Stream<String> s, Supplier<List> lists, Supplier raw) {
  int a = s.collect(Collectors.toCollection(lists)).size();
  int b = fill("a", lists).size();
  for (Object o : s.collect(Collectors.toCollection(lists))) { }
  Collection<String> c = set(s.collect(Collectors.toCollection(lists)));
  List<Integer> d = s.collect(Collectors.toCollection(lists));
  int e = size(s.collect(Collectors.toCollection(lists)));
  List<String> f = new ArrayList<>(s.collect(Collectors.toCollection(lists)));
  int g = s.collect(Collectors.toCollection(raw)).size();
 }
}
"#,
        &[(14, "The method size() is undefined for the type Object")],
    );
}

#[test]
fn a_recursive_bound_keeps_the_variables_already_solved_like_ecj() {
    check(
        r#"import java.util.*;
class A {
 static <T> T id(T t) { return t; }
 static <T> T first(T a, T b) { return a; }
 static <T> T head(List<T> l) { return null; }
 static <T extends Comparable<T>> T max(List<T> l) { return null; }
 void m(List raw, List<String> strs, boolean b) {
  Object a = id(first(new Object(), max(null)));
  Object c = id(first(max(null), strs));
  Object d = id(first(head(b ? raw : strs), max(null)));
  String e = id(first(new Object(), max(null)));
 }
}
"#,
        &[(11, "Type mismatch: cannot convert from Object to String")],
    );
}

#[test]
fn a_branch_with_a_raw_result_erases_an_overload_argument_like_ecj() {
    check(
        r#"import java.util.*;
class A {
 static int o(Object a) { return 0; }
 static String o(String a) { return null; }
 static String o(char[] a) { return null; }
 static int one(String a) { return 0; }
 static <T> T head(List<T> l) { return null; }
 static <T> T id(T t) { return t; }
 void m(List raw, List<Integer> ints, boolean b) {
  int a = o(head(b ? id(raw) : null));
  int c = o(head(b ? id(raw) : id(raw)));
  int d = o(head(b ? id(b ? raw : ints) : id(raw)));
  int e = one(head(b ? id(raw) : null));
  char[] f = String.valueOf(head(b ? id(raw) : null)).toCharArray();
 }
}
"#,
        &[],
    );
}

#[test]
fn references_to_generic_methods_on_raw_types_erase_the_result_like_ecj() {
    check(
        r#"import java.util.*; import java.util.function.*; import java.util.stream.*;
class A {
 static <T> T first(List<T> l) { return null; }
 static <T> List<T> same(List<T> l) { return l; }
 static <T> int size(List<T> l) { return 1; }
 static String text(List<String> l) { return null; }
 static <T> Stream<T> stream(List<T> l) { return null; }
 static <X, Y> List<Y> map(List<X> l, Function<X, Y> f) { return null; }
 static List raw() { return null; }
 void m(Stream<List> s, Optional<List> o, List<List> l) {
  List<String> a = Stream.of(raw()).map(A::first).toList();
  List<Integer> b = s.map(A::same).toList();
  List<Integer> c = s.map(A::size).toList();
  List<String> d = s.map(A::text).toList();
  List<Integer> e = s.map(x -> size(x)).toList();
  Optional<String> f = o.map(A::first);
  s.flatMap(A::stream).map(x -> x.toString()).forEach(x -> x.hashCode());
  int g = map(l, A::first).size();
  int h = map(l, A::size).get(0);
  List<String> i = s.map(A::size).toList();
  List<Object> j = s.map(A::first).collect(Collectors.toList());
  s.map(A::same).forEach(x -> x.size());
  List<Integer> k = s.map(x -> first(x)).toList();
 }
}
"#,
        &[
            (
                16,
                "Type mismatch: cannot convert from Optional<Object> to Optional<String>",
            ),
            (
                20,
                "Type mismatch: cannot convert from List<Integer> to List<String>",
            ),
            (
                21,
                "Type mismatch: cannot convert from Object to List<Object>",
            ),
            (22, "The method size() is undefined for the type Object"),
            (
                23,
                "Type mismatch: cannot convert from List<Object> to List<Integer>",
            ),
        ],
    );
}

#[test]
fn exhaustive_sealed_switches_like_ecj() {
    check(
        r#"import java.util.List;
class C {
  sealed interface A<T> { }
  record B<T>(int i) implements A<Integer> { }
  record D(String s) implements A<String> { }
  record W(A<?> a) { }
  record P<U>(R<U> c0, A2<Integer> c1) { }
  sealed interface A2<T> { }
  non-sealed interface N<T> extends A2<T> { }
  record R<T>(T t) implements A2<T> { }
  int a(List<? extends A<?>> l) { return switch (l.get(0)) { case D d -> 1; }; }
  int b(A<?> x) { return switch (x) { case D d -> 1; }; }
  int c(A<?> x) { return switch (x) { case B(int i) -> i; case D(var s) -> 1; }; }
  int d(List<? extends A<?>> l) { return switch (l.get(0)) { case B(int i) -> i; case D(var s) -> 1; }; }
  int e(W w) { return switch (w) { case W(D d) -> 1; }; }
  int f(W w) { return switch (w) { case W(B<?> d) -> 1; case W(D d) -> 2; }; }
  int g(List<? extends W> l) { return switch (l.get(0)) { case W(var a) -> 1; }; }
  int h(P<Object> p) { return switch (p) { case P(R<Object> x, N<Integer> y) -> 0; case P(R<Object> x, R<Integer>(Integer y)) -> 1; }; }
  int i(P<Object> p) { return switch (p) { case P(R<Object>(Object x), N<Integer> y) -> 0; case P(R<Object> x, R<Integer> y) -> 1; }; }
  int j(A<String> x) { return switch (x) { case D(var s) -> 1; }; }
  int k(A<String> x) { return switch (x) { case D(var s) when s != null -> 1; }; }
  void l(A<?> x) { switch (x) { case B<?> b -> { } } }
  int m(A<?> x) { return switch (x) { case A<?> v -> 0; case A<?> w -> 1; }; }
}
"#,
        &[
            (11, "A switch expression should have a default case"),
            (12, "A switch expression should have a default case"),
            (15, "A switch expression should have a default case"),
            (17, "A switch expression should have a default case"),
            (19, "A switch expression should have a default case"),
            (21, "A switch expression should have a default case"),
            (
                22,
                "An enhanced switch statement should be exhaustive; a default label expected",
            ),
            (
                23,
                "This case label is dominated by one of the preceding case labels",
            ),
        ],
    );
}

#[test]
fn record_patterns_are_inferred_like_ecj() {
    check(
        r#"class C {
  interface A<T> { }
  record K<T extends Comparable<T>>(int i) implements A<T> { }
  record D(int i) implements A<Integer> { }
  record E<T>(T t) implements A<T> { }
  void a(A<?> o) { if (o instanceof K(var i)) { } }
  void b(K<?> o) { if (o instanceof K(var i)) { } }
  void c(K<String> o) { if (o instanceof K(var i)) { } }
  int d(A<String> o) { return switch (o) { case K(int i) -> i; case E(var t) -> t.length(); default -> 0; }; }
  int e(A<? extends Number> o) { return switch (o) { case E(var t) -> t.intValue(); default -> 0; }; }
}
"#,
        &[(7, "Cannot infer record pattern types for K(var i)")],
    );
}

#[test]
fn patterns_apply_like_ecj() {
    check(
        r#"import java.util.List;
class C {
  sealed interface A<T> { }
  record B<T>(T t) implements A<T> { }
  record D() implements A<Integer> { }
  record W<T>(A<T> a) { }
  void a(Object o) { switch (o) { case A<String> a -> { } default -> { } } }
  void b(Object o) { switch (o) { case W(A<String> a) -> { } default -> { } } }
  void c(A<String> o) { switch (o) { case B<String> b -> { } default -> { } } }
  void d(A<String> o) { switch (o) { case D b -> { } default -> { } } }
  void e(A<String> o) { switch (o) { case B<Integer> b -> { } default -> { } } }
  void f(W<String> o) { switch (o) { case W(D d) -> { } default -> { } } }
  void g(W<String> o) { switch (o) { case W(B<String> d) -> { } default -> { } } }
  void h(List<? extends A<String>> l) { if (l.get(0) instanceof B<String> b) { } }
  void i(Object o) { if (o instanceof A<String> b) { } }
  void j(A<? extends Number> o) { if (o instanceof D d) { } }
}
"#,
        &[
            (7, "Type Object cannot be safely cast to C.A<String>"),
            (
                8,
                "Type C.A<capture#1-of ?> cannot be safely cast to C.A<String>",
            ),
            (10, "Type mismatch: cannot convert from C.A<String> to C.D"),
            (
                11,
                "Incompatible operand types C.A<String> and C.B<Integer>",
            ),
            (
                12,
                "Record component with type C.A<String> is not compatible with type C.D",
            ),
            (
                14,
                "? extends C.A<String> cannot be safely cast to C.B<String>",
            ),
            (15, "Type Object cannot be safely cast to C.A<String>"),
        ],
    );
}

#[test]
fn record_patterns_infer_bounded_wildcards_like_ecj() {
    check(
        r#"class C {
  sealed interface A<T extends Comparable<T>> { }
  record R<T extends Comparable<T>>(T t) implements A<T> { }
  sealed interface F<T extends F<T>> { }
  static final class G implements F<G> { }
  record H<T extends F<T>>(T t) implements F<H<T>> { }
  static int a(A<? extends String> a) { return switch (a) { case R(var x) -> 1; }; }
  static int b(A<? super Integer> a) { return switch (a) { case R(var x) -> 1; }; }
  static int c(F<?> a) { return switch (a) { case G f -> 1; case H(var x) -> 2; }; }
  static boolean d(A<?> a) { return a instanceof R(var x); }
  record B<T extends Comparable<T>>(A<? super T> a) { }
  static boolean e(Object o) { return o instanceof B(R(var v)); }
  static boolean f(B<?> o) { return o instanceof B<?>(R(var v)); }
  interface I<T> { }
  record J<T extends Comparable<T>>(T t) implements I<T> { }
  static <Z> boolean g(boolean b, I<? super Z> x, I<? super Z> y) { return (b ? x : y) instanceof J(var v); }
  static boolean h(boolean b, A<? super Integer> x, A<? super Integer> y) { var z = b ? x : y; return z instanceof R(var v); }
  static int p(Object o) { return 0; }
  static <X extends Comparable<? super X>> String p(X x) { return null; }
  static boolean j(A<? super Integer>[] x, A<? extends String>[] y, boolean b) { return (b ? x : y)[0] instanceof R(var v); }
  static boolean k(A<? super String> o) { for (var z : java.util.List.of(o)) if (z instanceof R(var v)) return true; return false; }
  static boolean l(A<? super String> o) { var z = java.util.List.of(o).get(0); return z instanceof R(var v); }
  static boolean m(A<? super String> o) { var z = java.util.List.of(o); return z.get(0) instanceof R(var v); }
  static String i(R o) { return o instanceof R(var v) ? p(v) : null; }
}
"#,
        &[
            (10, "Cannot infer record pattern types for R(var x)"),
            (13, "Cannot infer record pattern types for R(var v)"),
            (17, "Cannot infer record pattern types for R(var v)"),
        ],
    );
}

#[test]
fn patterns_keep_the_place_of_their_wildcards_like_ecj() {
    check(
        r#"import java.util.List;
class C {
  interface I<T> { }
  interface J<T> extends I<List<T>> { }
  interface K<T> extends I<T> { }
  static boolean a(I<List<?>> a) { return a instanceof J<?> x; }
  static boolean b(I<List<String>> a) { return a instanceof J<String> x; }
  static boolean c(I<?> a) { return a instanceof K<?> x; }
  interface L<T> extends I<List<? super T>> { }
  static boolean d(I<? super List<String>> a) { return a instanceof L<?> x; }
  static boolean e(I<? super List<Object>> a) { return a instanceof L<?> x; }
  static boolean f(I<? super List<String>> a) { return a instanceof L x; }
}
"#,
        &[
            (
                6,
                "Incompatible conditional operand types C.I<List<?>> and C.J<?>",
            ),
            (
                10,
                "Incompatible conditional operand types C.I<capture#2-of ? super List<String>> and C.L<?>",
            ),
        ],
    );
}

#[test]
fn primitive_patterns_cover_the_boxed_components_like_ecj() {
    check_with(
        &["-27", "--enable-preview"],
        r#"class C {
  record P<T>(T a) { }
  record L(Integer a, long b) { }
  static int a(P<Integer> o) { return switch (o) { case P(int v) -> v; }; }
  static int b(P<Integer> o) { return switch (o) { case P(long v) -> 1; }; }
  static int c(L o) { return switch (o) { case L(int v, Long w) -> v; }; }
  static int d(P<P<Integer>> o) { return switch (o) { case P(P(int v)) -> v; }; }
  static <Z extends Integer> int e(P<Z> o) { return switch (o) { case P(int v) -> v; }; }
  static int f(P<Integer> o) { return switch (o) { case P(float v) -> 1; }; }
}
"#,
        &[(9, "A switch expression should have a default case")],
    );
}

#[test]
fn unconditional_patterns_dominate_the_next_patterns_like_ecj() {
    let dominated = "This case label is dominated by one of the preceding case labels";
    check(
        r#"class C {
  static int a(Integer v) { return switch (v) { case Integer z -> 1; case Object z -> 2; }; }
  static int b(String v) { return switch (v) { case CharSequence z -> 1; case Comparable<?> z -> 2; }; }
  static int c(Integer v) { return switch (v) { case Integer z when z > 1 -> 1; case Object z -> 2; }; }
  static int d(Object v) { return switch (v) { case Integer z -> 1; case Object z -> 2; }; }
  static int e(Integer v) { return switch (v) { case Integer z -> 1; case Number z -> 2; case Object z -> 3; }; }
}
"#,
        &[
            (2, dominated),
            (3, dominated),
            (6, dominated),
            (6, dominated),
        ],
    );
}

#[test]
fn unsafe_patterns_show_the_captured_conditional_like_ecj() {
    check(
        r#"import java.util.*;
class C {
  static boolean a(List<?> x, List<?> y, boolean b) { return (b ? x : y) instanceof ArrayList<String> z; }
  static boolean b(List<?>[] x) { return x[0] instanceof ArrayList<String> z; }
}
"#,
        &[
            (
                3,
                "Type List<capture#1-of ?> cannot be safely cast to ArrayList<String>",
            ),
            (
                4,
                "Type List<capture#3-of ?> cannot be safely cast to ArrayList<String>",
            ),
        ],
    );
}

#[test]
fn bodies_in_dead_code_stay_checked_like_ecj() {
    let undefined = "The method undefined() is undefined for the type";
    check(
        r#"class C {
  static final boolean D = false;
  class In { }
  static void a() { if (D) { new In() { void k() { undefined(); } }; } }
  static void b() { if (D) { new In() { void k() { toString(); } }; } }
  static void c() { if (D) { Runnable r = () -> undefined(); } }
}
"#,
        &[(4, undefined), (6, undefined)],
    );
}

#[test]
fn final_assignments_in_a_single_pass_do_loop_like_ecj() {
    let assigned = "The final local variable x may already have been assigned";
    check(
        r#"class C {
  static void a(boolean b) { final int x; do { x = 2; if (b) break; } while (false); }
  static void b(boolean b) { final int x; do { if (b) continue; x = 2; } while (b && false); }
  static void c(boolean b) { final int x; do { x = 2; } while (b & false); }
  static void d(boolean b) { final int x; for (;;) { do { x = 2; } while (b ? false : !true); break; } }
  static void e(boolean b) { int x; do { x = 2; Runnable r = () -> System.out.print(x); } while (b & false); }
  static void f(boolean b) { final int x; do { x = 2; if (b) break; } while (b); }
  static void g(boolean b) { final int x; while (b) { do { x = 2; if (b) break; } while (false); } }
}
"#,
        &[(7, assigned), (8, assigned)],
    );
}

#[test]
fn branches_with_a_captured_type_are_captured_once_like_ecj() {
    let one = "The method head(List<T>) in the type C is not applicable for the arguments";
    check(
        r#"import java.util.*;
class C {
  static <T> T head(List<T> l) { return l.get(0); }
  static Number a(int n, List<? extends List<? extends Number>> l) { return head(switch (n) { default -> l.get(0); }); }
  static Number b(int n, List<? extends List<? extends Number>> l) { return head(switch (n) { case 1 -> null; default -> { yield l.get(0); } }); }
  static Number c(int n, List<? extends List<? extends Number>> l) { return head(n > 0 ? l.get(0) : null); }
  static <L extends List<? extends Number>> Object d(int n, L l) { return head(l); }
}
"#,
        &[(7, one)],
    );
}

#[test]
fn packages_of_the_class_path_and_of_a_module_conflict_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let run = |options: &[&str], name: &str, source: &str| {
        fs::write(work.path().join(name), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .arg("--mode=ecj")
            .args(options)
            .args(["-nowarn", "-proc:none", name])
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stderr).unwrap();
        (output.status.success(), text)
    };
    let library = "package org.w3c.dom; public class Zork { }";
    let built = run(&["--release", "8", "-d", "lib"], "Zork.java", library);
    assert!(built.0, "{}", built.1);
    let library = "package java.util; public class Zork { }";
    let built = run(&["--release", "8", "-d", "lib"], "Zork.java", library);
    assert!(built.0, "{}", built.1);
    let message = "is accessible from more than one module: <unnamed>, java.";
    for (source, conflicts) in [
        ("import org.w3c.dom.Element; class C { }", 1),
        ("import org.w3c.dom.*; class C { }", 1),
        ("import static org.w3c.dom.Node.*; class C { }", 1),
        ("class C { org.w3c.dom.Element e; }", 1),
        ("import org.w3c.dom.events.Event; class C { Event e; }", 0),
        ("import org.w3c.dom.events.*; class C { Event e; }", 0),
        ("class C { org.w3c.dom.events.Event e; }", 0),
        ("class C { java.util.List<String> e; }", 0),
        ("class C { Class<java.util.Locale> e; }", 1),
        ("class C { java.util.Locale[] e; }", 1),
        (
            "class C { void m() throws org.w3c.dom.DOMException { } }",
            1,
        ),
        (
            "class C { Object m(Object o) { return (org.w3c.dom.Node) o; } }",
            1,
        ),
        ("class C { java.util.Map.Entry<String, String> e; }", 0),
        ("class C { java.util.List<String>[] e; }", 0),
        ("class C extends java.util.ArrayList<String> { }", 0),
        ("class C { Object e = new java.util.ArrayList<>(); }", 0),
        ("class C<T extends java.util.List<String>> { }", 0),
        (
            "class C { java.util.AbstractMap.SimpleEntry<String, String> e; }",
            0,
        ),
        ("/** {@link org.w3c.dom.Node} */ class C { }", 0),
    ] {
        let options = ["--release", "21", "-cp", "lib", "-d", "out"];
        let (accepted, text) = run(&options, "C.java", source);
        assert_eq!(accepted, conflicts == 0, "{source}\n{text}");
        assert_eq!(text.matches(message).count(), conflicts, "{source}\n{text}");
        let options = ["--release", "8", "-cp", "lib", "-d", "out"];
        let (accepted, text) = run(&options, "C.java", source);
        assert!(accepted, "{source}\n{text}");
        let options = ["--release", "21", "-cp", "out", "-d", "out"];
        let (accepted, text) = run(&options, "C.java", source);
        assert!(accepted, "{source}\n{text}");
    }
}

#[test]
fn lambdas_of_anonymous_classes_read_blank_finals_like_ecj() {
    let blank = "The blank final field X may not have been initialized";
    check(
        r#"class C {
  static final int X;
  static Object a = new Object() { Runnable r = () -> System.out.println(X); };
  static Object b = new Object() { Object c = new Object() { int y = X; }; };
  static Runnable d = () -> { new Object() { Runnable r = () -> System.out.println(X); }; };
  static Object e = new Object() { void m() { System.out.println(X); } };
  static { X = 1; }
  static Object f = new Object() { Runnable r = () -> System.out.println(X); };
  final int y;
  Object g = new Object() { int z = C.this.y; Runnable r = () -> System.out.println((C.this).y); };
  Runnable h = () -> System.out.println((C.this).y);
  Object i = new Object() { Runnable r = () -> System.out.println(y); };
  C() { y = 1; }
}
"#,
        &[
            (3, blank),
            (4, blank),
            (5, blank),
            (12, "The blank final field y may not have been initialized"),
        ],
    );
}

#[test]
fn deprecated_annotations_are_placed_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = r#"@p.D class C {
  @p.O.In int a;
  @p.M(x = 1) void m() { }
  void n(java.util.List<String> l) { for (@p.D String s : l) { } }
}
"#;
    let annotations = [
        ("D", "@Deprecated public @interface D { }"),
        (
            "O",
            "public class O { @Deprecated public @interface In { } }",
        ),
        ("M", "public @interface M { @Deprecated int x(); }"),
    ];
    fs::create_dir(work.path().join("p")).unwrap();
    for (name, text) in annotations {
        let path = work.path().join(format!("p/{name}.java"));
        fs::write(path, format!("package p; {text}")).unwrap();
    }
    fs::write(work.path().join("C.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .args([
            "--mode=ecj",
            "-21",
            "-warn:deprecation",
            "-proc:none",
            "-d",
            "none",
        ])
        .args(["-cp", ".", "-sourcepath", ".", "C.java"])
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let found: Vec<(&str, &str)> = lines
        .windows(2)
        .filter(|l| l[0].trim_start().starts_with('^'))
        .map(|l| (l[0].trim_start_matches('\t'), l[1]))
        .collect();
    let expected = [
        ("   ^", "The type D is deprecated"),
        ("     ^^", "The type O.In is deprecated"),
        ("     ^", "The method x() from the type M is deprecated"),
        (
            "                                           ^",
            "The type D is deprecated",
        ),
    ];
    assert_eq!(found, expected, "{text}");
}

#[test]
fn records_and_enums_have_no_explicit_subclass_like_ecj() {
    check(
        r#"class C {
  static abstract class A extends Record { }
  Object o = new Record() { };
  static abstract class E<T extends Enum<T>> extends Enum<T> { }
  void m() { abstract class L extends java.lang.Record { } }
  record R(int x) { }
  enum F { X { } }
}
"#,
        &[
            (2, "The type A may not subclass Record explicitly"),
            (
                3,
                "The type new Record(){} may not subclass Record explicitly",
            ),
            (4, "The type E may not subclass Enum<T> explicitly"),
            (5, "The type L may not subclass Record explicitly"),
        ],
    );
}

#[test]
fn methods_take_at_most_255_words_of_parameters_like_ecj() {
    let cases = [
        ("class C { void m(#) { } }", "int", 254, ""),
        ("class C { static void m(#) { } }", "int", 255, ""),
        ("class C { static native void m(#); }", "int", 254, ""),
        ("class C { C(#) { } }", "int", 254, ""),
        ("class C { class I { I(#) { } } }", "int", 253, ""),
        ("enum C { ; C(#) { } }", "int", 252, ""),
        ("record C(#) { C { } }", "int", 254, "synthetic "),
        ("class C { static void m(#) { } }", "long", 127, ""),
        ("class C { C(#) { } }", "double", 127, ""),
    ];
    for (source, ty, count, synthetic) in cases {
        let source = |count: usize| {
            let list: Vec<String> = (0..count).map(|i| format!("{ty} p{i}")).collect();
            source.replace('#', &list.join(", "))
        };
        check(&source(count), &[]);
        let kind = if synthetic.is_empty() {
            ""
        } else {
            "emulated "
        };
        let message = format!(
            "Too many {synthetic}parameters, {kind}parameter p{count} is exceeding the limit of 255 words eligible for method parameters"
        );
        check(&source(count + 1), &[(1, &message)]);
    }
}

#[test]
fn default_methods_limit_the_exceptions_of_an_abstract_class_like_ecj() {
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
                .args([
                    "--mode=ecj",
                    "-nowarn",
                    "--release",
                    "21",
                    "-d",
                    ".",
                    "C.java",
                ])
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
            .filter_map(|l| l.split_once(" (at line ")?.1.strip_suffix(')'))
            .collect();
        assert_eq!(lines, ["13", "14", "15", "16", "17", "18", "22"], "{text}");
    }
}

#[test]
fn methods_of_types_in_local_classes_stay_instance_methods_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = r#"class C {
  void a() { new Object() { record M(int y) { } }; }
  void b() { class L { record M(int y) { int q() { return 1; } } } }
  void c() { new Object() { static class S { int q() { return 1; } } enum E { A; int r() { return 2; } } }; }
  Object f = new Object() { record M(int y) { int q() { return 1; } } };
  static class W { int d() { return 1; } }
  interface J { record R(int y) { int e() { return 1; } public int y() { return 2; } } }
  Object g = new Object() { interface I { private int h() { return 1; } } };
}
"#;
    fs::write(work.path().join("C.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .args([
            "--mode=ecj",
            "-21",
            "-warn:+all-static-method,static-method",
        ])
        .args(["-proc:none", "-cp", ".", "-d", "none", "C.java"])
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    let found: Vec<&str> = text
        .lines()
        .filter(|l| l.ends_with("declared as static"))
        .collect();
    let expected = [
        "The method a() from the type C can potentially be declared as static",
        "The method b() from the type C can potentially be declared as static",
        "The method c() from the type C can potentially be declared as static",
        "The method d() from the type C.W can potentially be declared as static",
        "The method e() from the type C.J.R can be declared as static",
        "The method h() from the type new Object(){}.I can be declared as static",
    ];
    assert_eq!(found, expected, "{text}");
}

#[test]
fn deprecated_methods_with_anonymous_classes_are_reported_once_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = r#"class C {
  /** @deprecated */ void a() { Runnable r = new Runnable() { public void run() { } }; }
  /** @deprecated */ void b() { new Object() { record M(int y) { } }; class L { } enum E { A } }
  /** @deprecated */ C() { Runnable q = () -> { new Object() { int z() { return 1; } }; }; }
}
"#;
    fs::write(work.path().join("C.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .args(["--mode=ecj", "-21", "-warn:dep-ann", "-proc:none"])
        .args(["-cp", ".", "-d", "none", "C.java"])
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .output()
        .unwrap();
    let text = String::from_utf8(output.stderr).unwrap();
    let found: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("The deprecated"))
        .collect();
    let expected = [
        "The deprecated method a() of type C should be annotated with @Deprecated",
        "The deprecated method b() of type C should be annotated with @Deprecated",
        "The deprecated method <init>() of type C should be annotated with @Deprecated",
    ];
    assert_eq!(found, expected, "{text}");
}

#[test]
fn bodies_of_enum_constants_stay_out_of_the_enclosing_method_like_ecj() {
    let source = r#"class C {
  /** @deprecated x */ void a() { enum E { A { }, B { int q() { return 1; } } } }
  /** @deprecated x */ void b() { enum E { A(1) { int f, g = 2; record R(int z) { } }; E(int k) { } } }
  /** @deprecated x */ C() { enum E { A { /** @deprecated */ void s() { } } } }
  record R(int k) { /** @deprecated */ public int k() { enum E { A { } } return k; } }
  Object o = new Object() { /** @deprecated x */ void f() { enum E { A { } } } };
  void c(int p) { enum E { A { int v(int w) { return 1; } } } }
}
"#;
    let expected = [
        (
            2,
            26,
            3,
            "The deprecated method a() of type C should be annotated with @Deprecated",
        ),
        (
            2,
            26,
            3,
            "The method a() from the type C can potentially be declared as static",
        ),
        (
            3,
            26,
            3,
            "The deprecated method b() of type C should be annotated with @Deprecated",
        ),
        (
            3,
            26,
            3,
            "The method b() from the type C can potentially be declared as static",
        ),
        (3, 91, 1, "The value of the parameter k is not used"),
        (
            4,
            21,
            3,
            "The deprecated method <init>() of type C should be annotated with @Deprecated",
        ),
        (
            4,
            64,
            3,
            "The deprecated method s() of type new E(){} should be annotated with @Deprecated",
        ),
        (
            5,
            48,
            3,
            "The deprecated method k() of type C.R should be annotated with @Deprecated",
        ),
        (
            6,
            52,
            3,
            "The deprecated method f() of type new Object(){} should be annotated with @Deprecated",
        ),
        (
            7,
            5,
            8,
            "The method c(int) from the type C can potentially be declared as static",
        ),
        (7, 11, 1, "The value of the parameter p is not used"),
        (7, 39, 1, "The value of the parameter w is not used"),
    ];
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        fs::write(work.path().join("C.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .args(["--mode=ecj", "-21", "-proc:none", "-cp", ".", "-d", "none"])
            .arg("-warn:dep-ann,static-method,all-static-method,unusedParam")
            .arg("C.java")
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stderr).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let found: Vec<(usize, usize, usize, &str)> = lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| {
                let (_, line) = l.split_once(" (at line ")?;
                let marks = lines.get(i + 2)?.trim_start_matches('\t');
                Some((
                    line.trim_end_matches(')').parse().ok()?,
                    marks.find('^')?,
                    marks.matches('^').count(),
                    *lines.get(i + 3)?,
                ))
            })
            .collect();
        assert_eq!(found, expected, "{} {text}", jdk.feature);
    }
}

#[test]
fn bodies_of_local_enum_constants_are_analysed_like_ecj() {
    let source = r#"class C {
  void a() { enum E { A { void f() { String s = null; s.length(); } }, B(1) { { String s = null; s.length(); } }; E(int... k) { } } }
  void b() { enum E { A { int f() { if (true) return 1; else return 2; } } } }
  void c() { enum E { A { void f() throws Exception { java.io.FileReader r = new java.io.FileReader("x"); r.read(); } } } }
  void d() { enum E { A { boolean f(Object o) { Object p = o; return p == p; } } } }
  Object e = new Object() { enum E { A { enum F { B { void f() { String s = null; s.length(); } } } } } };
  Runnable f = () -> { enum E { A { Object g = ((Object) null).hashCode(); void f() { String s = null; s.length(); } } } };
  enum G { A { void f() { String s = null; s.length(); } } }
}
"#;
    let expected = [
        (2, 16, "The type E is never used locally"),
        (
            2,
            29,
            "The method f() from the type new E(){} is never used locally",
        ),
        (
            2,
            52,
            "Null pointer access: The variable s can only be null at this location",
        ),
        (
            2,
            95,
            "Null pointer access: The variable s can only be null at this location",
        ),
        (3, 16, "The type E is never used locally"),
        (
            3,
            28,
            "The method f() from the type new E(){} is never used locally",
        ),
        (3, 59, "Dead code"),
        (4, 16, "The type E is never used locally"),
        (
            4,
            29,
            "The method f() from the type new E(){} is never used locally",
        ),
        (4, 71, "Resource leak: 'r' is never closed"),
        (5, 16, "The type E is never used locally"),
        (
            5,
            32,
            "The method f(Object) from the type new E(){} is never used locally",
        ),
        (5, 67, "Comparing identical expressions"),
        (6, 31, "The type new Object(){}.E is never used locally"),
        (
            6,
            44,
            "The type new new Object(){}.E(){}.F is never used locally",
        ),
        (
            6,
            57,
            "The method f() from the type new new new Object(){}.E(){}.F(){} is never used locally",
        ),
        (
            6,
            80,
            "Null pointer access: The variable s can only be null at this location",
        ),
        (7, 26, "The type E is never used locally"),
        (7, 41, "The value of the field new E(){}.g is not used"),
        (
            7,
            78,
            "The method f() from the type new E(){} is never used locally",
        ),
        (
            7,
            101,
            "Null pointer access: The variable s can only be null at this location",
        ),
        (
            8,
            18,
            "The method f() from the type new C.G(){} is never used locally",
        ),
        (
            8,
            41,
            "Null pointer access: The variable s can only be null at this location",
        ),
    ];
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        fs::write(work.path().join("C.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .args(["--mode=ecj", "-21", "-proc:none", "-cp", ".", "-d", "none"])
            .args(["-warn:+null,resource,compareIdentical", "C.java"])
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stderr).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let found: Vec<(usize, usize, &str)> = lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| {
                let (_, line) = l.split_once(" (at line ")?;
                let marks = lines.get(i + 2)?.trim_start_matches('\t');
                let line = line.trim_end_matches(')').parse().ok()?;
                Some((line, marks.find('^')?, *lines.get(i + 3)?))
            })
            .collect();
        assert_eq!(found, expected, "{} {text}", jdk.feature);
    }
}

#[test]
fn inherited_raw_and_generic_methods_like_ecj() {
    let poly = [
        "new HashMap<>()",
        "Map.of()",
        "new HashMap<>(m)",
        "id(m)",
        "id(new HashMap<>())",
        "b ? m : new HashMap<>()",
        "new HashMap<>() { }",
        "r",
    ];
    let plain = [
        "m",
        "null",
        "new HashMap<String, String>()",
        "(Map<String, String>) m",
    ];
    for (receiver, declared) in [("C", ""), ("T", "<T extends A<String, String> & B> ")] {
        for (arguments, accepted) in [(&poly[..], false), (&plain[..], true)] {
            for argument in arguments {
                let source = format!(
                    "import java.util.*;
                    interface A<K, V> {{ List<V> get(Map<K, V> m); }}
                    interface B {{ ArrayList get(Map m); }}
                    interface C extends A<String, String>, B {{ }}
                    class X {{
                        static <T> T id(T t) {{ return t; }}
                        {declared}void f({receiver} c, Map<String, String> m, Map r, boolean b) {{
                            String s = c.get({argument}).get(0);
                        }}
                    }}"
                );
                verdict("21", &source, accepted);
            }
        }
    }
}

#[test]
fn default_and_abstract_methods_are_not_ambiguous_like_ecj() {
    let both = |first: &str, second: &str| {
        [
            format!("abstract class C implements {first}, {second} {{ }}"),
            format!("interface C extends {first}, {second} {{ }}"),
        ]
    };
    let mut receivers = both("A<String>", "B").to_vec();
    receivers.extend(both("B", "A<String>"));
    for receiver in receivers {
        for (generic, raw, argument) in [
            ("List<T>", "List", "new ArrayList<>()"),
            ("List<T>", "List", "l"),
            ("List<T>", "List", "id(l)"),
            ("Function<T, String>", "Function", "x -> \"a\""),
            ("Function<T, String>", "Function", "Object::toString"),
        ] {
            for result in ["String", "Object"] {
                let source = format!(
                    "import java.util.*;
                    import java.util.function.*;
                    interface A<T> {{ default Object g({generic} a, T s) {{ return null; }} }}
                    interface B {{ {result} g({raw} a, String s); }}
                    {receiver}
                    class X {{
                        static <Z> Z id(Z z) {{ return z; }}
                        void f(C c, List<String> l) {{ Object o = c.g({argument}, \"a\"); }}
                    }}"
                );
                verdict("21", &source, true);
            }
        }
    }
    for (first, second, accepted) in [("A<String>", "B", false), ("B", "A<String>", true)] {
        let source = format!(
            "import java.util.*;
            interface A<T> {{ default Object g(List<T> a, T s) {{ return null; }} }}
            interface B {{ String g(List a, String s); }}
            interface C extends {first}, {second} {{ }}
            class X {{ void f(C c) {{ String s = c.g(new ArrayList<>(), \"a\"); }} }}"
        );
        verdict("21", &source, accepted);
    }
}

#[test]
fn varargs_annotation_elements_are_not_members_like_ecj() {
    check(
        r#"@BadAnnotation(1)
@interface BadAnnotation {
    int value(int... illegal);
}
"#,
        &[
            (
                1,
                r#"The attribute value is undefined for the annotation type BadAnnotation"#,
            ),
            (3, r#"Annotation attributes cannot have parameters"#),
        ],
    );
}
