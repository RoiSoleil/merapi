use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk::{self, Jdk};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/basic")
        .join(name)
        .join("src/Main.java")
}

fn compile(mut command: Command, source: &Path, out: &Path) -> Vec<u8> {
    fs::create_dir_all(out).unwrap();
    let status = command
        .args(["-g:none", "-d"])
        .arg(out)
        .arg(source)
        .status()
        .unwrap();
    assert!(status.success());
    fs::read(out.join("Main.class")).unwrap()
}

fn merapi(jdk: &Jdk) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command.arg("--mode=javac").env("JAVA_HOME", &jdk.home);
    command
}

#[test]
fn results_are_converted_in_each_branch_like_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let source = fixture("conditional-switch-conversions");
    let work = tempfile::tempdir().unwrap();
    let expected = compile(
        Command::new(jdk.javac()),
        &source,
        &work.path().join("javac"),
    );
    let actual = compile(merapi(&jdk), &source, &work.path().join("merapi"));
    assert!(actual == expected, "Main.class differs from javac's");
}

#[test]
fn rounding_result_types_are_not_skipped() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let source = fixture("conditional-switch-rounding");
    let work = tempfile::tempdir().unwrap();
    compile(merapi(&jdk), &source, work.path());
    let output = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .args(["-Xverify:all", "-cp"])
        .arg(work.path())
        .arg("Main")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "1.6777216E7",
            "1.6777216E7",
            "1.6777216E7",
            "16777216",
            "9007199254740992",
            "1.6777216E7",
            "1.6777216E7",
            "1.6777216E7",
        ]
    );
}

#[test]
fn null_switch_results_do_not_convert_to_primitives() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let null = "switch (n) { case 0 -> null; default -> null; }";
    for (name, body) in [
        ("Then", format!("long o = p ? {null} : b;")),
        ("Else", format!("double o = p ? b : {null};")),
        ("Condition", format!("boolean o = p ? {null} : p;")),
    ] {
        let source = work.path().join(format!("{name}.java"));
        fs::write(
            &source,
            format!("class {name} {{ void m(boolean p, int n, byte b) {{ {body} }} }}\n"),
        )
        .unwrap();
        for mode in ["--mode=javac", "--mode=ecj"] {
            let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .args([mode, "--release", "21", "-d"])
                .arg(work.path())
                .arg(&source)
                .env("JAVA_HOME", &jdk.home)
                .output()
                .unwrap()
                .status;
            assert_eq!(status.code().map(|c| c != 0), Some(true), "{name} {mode}");
        }
    }
}

#[test]
fn null_switch_results_are_accepted_in_ecj_conditions() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("C.java");
    let null = "switch (n) { case 0 -> null; default -> null; }";
    fs::write(
        &source,
        format!(
            "class C {{ void m(boolean p, int n, Boolean b) {{ if (p ? {null} : p) return; if (switch (n) {{ case 0 -> b; default -> null; }}) return; }} }}\n"
        ),
    )
    .unwrap();
    for (mode, accepted) in [("--mode=javac", false), ("--mode=ecj", true)] {
        let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .args([mode, "--release", "21", "-d"])
            .arg(work.path())
            .arg(&source)
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap()
            .status;
        assert_eq!(status.success(), accepted, "{mode}");
    }
}

const ECJ_VALUES: &str = r#"import java.util.function.*;

public class Main {
    static boolean p = true;
    static int n, i = 16777217;
    static byte b = 1;
    static short s = 2;
    static float f = 0.5f;
    static Integer boxed = 7;
    static Boolean yes = true;
    static String run(Object o) { return o.getClass().getSimpleName() + " " + o; }
    static String wide(byte o) { return "byte"; }
    static String wide(int o) { return "int"; }
    static String wide(double o) { return "double"; }
    static String narrow(Character o) { return "Character"; }
    static String narrow(Object o) { return "Object"; }
    static <T> String pick(T o) { return "T"; }
    static String pick(Number o) { return "Number"; }
    static <T> T id(T o) { return o; }
    static <T> T cast(Object o) { return (T) o; }
    public static void main(String[] args) {
        Object assigned = p ? switch (n) { case 0 -> b; default -> s; } : 'a';
        System.out.println(run(assigned));
        Number nested = p ? (n == 0 ? switch (n) { case 0 -> i; default -> f; } : 1L) : 2.0;
        System.out.println(run(nested));
        System.out.println(run(p ? switch (n) { case 0 -> i; default -> f; } : 1L));
        Supplier<Object> lambda = () -> p ? switch (n) { case 0 -> i; default -> f; } : 1L;
        System.out.println(run(lambda.get()));
        System.out.println(run(id(p ? switch (n) { case 0 -> i; default -> f; } : 1L)));
        double direct = p ? switch (n) { case 0 -> i; default -> f; } : 1L;
        System.out.println(direct);
        var standalone = p ? switch (n) { case 0 -> i; default -> f; } : 1L;
        System.out.println(run(standalone));
        System.out.println(run((Object) (p ? switch (n) { case 0 -> b; default -> 1L; } : 'a')));
        var results = switch (n) { case 0 -> 5; case 1 -> b; default -> s; };
        System.out.println(run(results));
        double sum = 0;
        sum += p ? switch (n) { case 0 -> Main.<Integer>cast(i); default -> 1L; } : f;
        System.out.println(sum);
        System.out.println(wide(p ? switch (n) { case 0 -> b; default -> b; } : b));
        System.out.println(narrow(p ? switch (n) { case 0 -> 300; default -> 'a'; } : null));
        System.out.println(pick(p ? switch (n) { case 0 -> i; default -> f; } : boxed));
        System.out.println(pick(p ? switch (n) { case 0 -> boxed; default -> boxed; } : boxed));
        if (p ? n == 0 ? yes : null : switch (n) { case 0 -> null; default -> yes; }) System.out.println("if");
        System.out.println((n == 0 ? p ? switch (n) { case 0 -> yes; default -> null; } : p ? true : true : p) ? i : f);
    }
}
"#;

#[test]
fn conditionals_with_a_switch_are_poly_expressions_in_ecj_mode() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("Main.java");
    fs::write(&source, ECJ_VALUES).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .args(["--mode=ecj", "-21", "-nowarn", "-d"])
        .arg(work.path())
        .arg(&source)
        .env("JAVA_HOME", &jdk.home)
        .status()
        .unwrap();
    assert!(status.success());
    let output = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .args(["-Xverify:all", "-cp"])
        .arg(work.path())
        .arg("Main")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "Byte 1",
            "Integer 16777217",
            "Integer 16777217",
            "Integer 16777217",
            "Integer 16777217",
            "1.6777217E7",
            "Float 1.6777216E7",
            "Long 1",
            "Short 5",
            "1.6777216E7",
            "byte",
            "Character",
            "T",
            "Number",
            "if",
            "1.6777216E7"
        ]
    );
}

#[test]
fn conditionals_with_a_switch_report_their_results_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let cases: [(&str, bool, &[&str]); 11] = [
        (
            "Integer o = p ? switch (n) { case 0 -> b; default -> f; } : c;",
            false,
            &["b: Type mismatch: cannot convert from byte to Integer"],
        ),
        (
            "Integer o = p ? switch (n) { case 0 -> 1; default -> w; } : c;",
            true,
            &["c: Type mismatch: cannot convert from char to Integer"],
        ),
        (
            "Double o = p ? switch (n) { case 0 -> d; default -> d; } : f;",
            true,
            &["f: Type mismatch: cannot convert from float to Double"],
        ),
        (
            "Number o = p ? switch (n) { case 0 -> b; default -> 2; } : 'a';",
            true,
            &["'a': Type mismatch: cannot convert from char to Number"],
        ),
        (
            "ov(p ? switch (n) { case 0 -> b; default -> c; } : d);",
            true,
            &[],
        ),
        (
            "double o = switch (n) { case 0 -> p ? w : u; default -> u; };",
            false,
            &[
                "u: Type mismatch: cannot convert from Object to double",
                "u: Type mismatch: cannot convert from Object to double",
            ],
        ),
        (
            "double o = switch (n) { case 0 -> switch (n) { default -> u; }; default -> u; };",
            false,
            &["u: Type mismatch: cannot convert from Object to double"],
        ),
        (
            "double o = p ? u : x;",
            false,
            &["x: x cannot be resolved to a variable"],
        ),
        (
            "long o = switch (n) { case 0 -> { yield p ? d : 1; } default -> 1; };",
            false,
            &["p ? d : 1: Type mismatch: cannot convert from double to long"],
        ),
        (
            "if (p ? id(z) : z) return;",
            true,
            &["p ? id(z) : z: Type mismatch: cannot convert from Object to boolean"],
        ),
        (
            "if (p ? n == 0 ? z : null : switch (n) { case 0 -> null; default -> z; }) return;",
            true,
            &[],
        ),
    ];
    for (body, javac, expected) in cases {
        let source = work.path().join("C.java");
        fs::write(
            &source,
            format!(
                "class C {{ static void ov(int o) {{}} static void ov(double o) {{}} static void ov(Object o) {{}} static <T> T id(Object o) {{ return (T) o; }}\nvoid m(boolean p, int n, byte b, char c, float f, double d, Integer w, Object u, Boolean z) {{\n{body}\n}} }}\n"
            ),
        )
        .unwrap();
        let run = |mode: &str| {
            Command::new(env!("CARGO_BIN_EXE_merapi"))
                .args([mode, "--release", "21", "-nowarn", "-d"])
                .arg(work.path())
                .arg(&source)
                .env("JAVA_HOME", &jdk.home)
                .output()
                .unwrap()
        };
        assert_eq!(run("--mode=javac").status.success(), javac, "{body}");
        let text = String::from_utf8(run("--mode=ecj").stderr).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let found: Vec<String> = lines
            .windows(3)
            .filter(|w| w[1].contains('^') && w[0].trim_start() == body)
            .map(|w| {
                let from = w[1].find('^').unwrap_or(0);
                let to = w[1].rfind('^').unwrap_or(0);
                format!("{}: {}", &w[0][from..=to], w[2])
            })
            .collect();
        assert_eq!(found, expected, "{body}");
    }
}

const ECJ_OVERLOADS: &str = r#"public class Main {
    static int n, i = 1;
    static Integer boxed = 1;
    static <T> T id(T o) { return o; }
    static <T> String one(T o) { return "T"; }
    static String one(int o) { return "int"; }
    static <T> String two(T o, Integer other) { return "T"; }
    static String two(int o, Integer other) { return "int"; }
    static <T> String same(T o, T other) { return "T"; }
    static String same(int o, int other) { return "int"; }
    static <T> String many(T... o) { return "T"; }
    static String many(int... o) { return "int"; }
    public static void main(String[] args) {
        System.out.println(one(switch (n) { default -> i; }));
        System.out.println(one(n == 0 ? i : id(i)));
        System.out.println(one(boxed));
        System.out.println(two(i, 5));
        System.out.println(two(boxed, boxed));
        System.out.println(same(i, boxed));
        System.out.println(many(i, i));
        System.out.println(many(boxed));
    }
}
"#;

#[test]
fn ordinary_methods_win_over_unbounded_type_variables_in_ecj_mode() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("Main.java");
    fs::write(&source, ECJ_OVERLOADS).unwrap();
    let compile = |mode: &str| {
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .args([mode, "--release", "21", "-nowarn", "-d"])
            .arg(work.path())
            .arg(&source)
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap()
    };
    assert!(!compile("--mode=javac").status.success());
    assert!(compile("--mode=ecj").status.success());
    let output = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .args(["-Xverify:all", "-cp"])
        .arg(work.path())
        .arg("Main")
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines, ["int", "T", "T", "int", "T", "int", "int", "int"]);

    for (declarations, call) in [
        (
            "static <T extends Number> void m(T o) {} static void m(int o) {}",
            "m(switch (n) { default -> i; })",
        ),
        (
            "static <T, U> void m(T o, U u) {} static void m(int o, int u) {}",
            "m(switch (n) { default -> i; }, switch (n) { default -> i; })",
        ),
    ] {
        fs::write(
            &source,
            format!("class Main {{ {declarations} void t(int n, int i) {{ {call}; }} }}\n"),
        )
        .unwrap();
        let output = compile("--mode=ecj");
        assert!(!output.status.success(), "{declarations}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains("is ambiguous for the type Main"), "{text}");
    }
}

#[test]
fn generic_conditions_are_typed_without_a_target_in_ecj_mode() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("C.java");
    for (condition, ecj) in [("any()", false), ("id(true)", true)] {
        fs::write(
            &source,
            format!(
                "class C {{ static <T> T any() {{ return null; }} static <T> T id(T t) {{ return t; }} void m() {{ if ({condition}) return; }} }}\n"
            ),
        )
        .unwrap();
        for (mode, accepted) in [("--mode=javac", true), ("--mode=ecj", ecj)] {
            let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .args([mode, "--release", "21", "-d"])
                .arg(work.path())
                .arg(&source)
                .env("JAVA_HOME", &jdk.home)
                .output()
                .unwrap()
                .status;
            assert_eq!(status.success(), accepted, "{condition} {mode}");
        }
    }
}

#[test]
fn members_of_null_are_reported_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("C.java");
    for (expression, marked, message) in [
        (
            "(null).m(n, \"a\", null)",
            "(null).m(n, \"a\", null)",
            "Cannot invoke m(int, String, null) on the primitive type null",
        ),
        ("(null).f", "f", "f cannot be resolved or is not a field"),
        ("((null)).x", "x", "x cannot be resolved or is not a field"),
        (
            "(null)[0]",
            "(null)[0]",
            "The type of the expression must be an array type but it resolved to null",
        ),
    ] {
        let line = format!("return {expression};");
        fs::write(
            &source,
            format!("class C {{ Object m(int n) {{\n{line}\n}} }}\n"),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .args(["--mode=ecj", "-21", "-nowarn", "-d"])
            .arg(work.path())
            .arg(&source)
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stderr).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let at = lines.iter().position(|l| l.trim_start() == line).unwrap();
        let from = lines[at + 1].find('^').unwrap();
        let to = lines[at + 1].rfind('^').unwrap();
        assert_eq!((&lines[at][from..=to], lines[at + 2]), (marked, message));
        assert!(text.contains("1 problem (1 error)"), "{text}");
    }
}

#[test]
fn enclosing_instances_that_are_not_references_are_reported_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("C.java");
    for (outer, ty) in [
        ("(null)", "null"),
        ("(i)", "int"),
        ("i", "int"),
        ("(a)", "int[]"),
        ("v()", "void"),
        ("this.v()", "void"),
    ] {
        let line = format!("return {outer}.new I();");
        fs::write(
            &source,
            format!(
                "class C {{ class I {{}} void v() {{}} Object m(int i, int[] a) {{\n{line}\n}} }}\n"
            ),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .args(["--mode=ecj", "-21", "-nowarn", "-d"])
            .arg(work.path())
            .arg(&source)
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8(output.stderr).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let at = lines.iter().position(|l| l.trim_start() == line).unwrap();
        let from = lines[at + 1].find('^').unwrap();
        let to = lines[at + 1].rfind('^').unwrap();
        assert_eq!(&lines[at][from..=to], outer);
        assert_eq!(
            lines[at + 2],
            format!("Cannot use an expression of the type {ty} as a valid enclosing instance")
        );
        assert!(text.contains("1 problem (1 error)"), "{text}");
    }
}
