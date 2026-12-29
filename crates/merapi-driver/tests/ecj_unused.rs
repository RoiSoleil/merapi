use std::process::Command;

use merapi_testkit::jdk;

const CLEAN: &str = r#"import java.io.File;
import java.util.*;
import java.util.List;
import static java.lang.Math.max;

public class U {
    private int unusedField;
    private int writtenOnly;
    private int read;
    private U() {}
    U(int x) { writtenOnly = x; }
    private void unusedMethod(String s, int... rest) {}
    private class Inner {}
    @SuppressWarnings("unused")
    private int suppressed;
    int use(List<String> l) {
        int local = 1;
        int other = 2;
        return read + other + l.size();
    }
}
"#;

const CLEAN_EXPECTED: &[&str] = &[
    "\timport java.io.File;",
    "\t       ^^^^^^^^^^^^",
    "The import java.io.File is never used",
    "\timport java.util.*;",
    "\t       ^^^^^^^^^",
    "The import java.util is never used",
    "\timport static java.lang.Math.max;",
    "\t              ^^^^^^^^^^^^^^^^^^",
    "The import java.lang.Math.max is never used",
    "\tprivate int unusedField;",
    "\t            ^^^^^^^^^^^",
    "The value of the field U.unusedField is not used",
    "\tprivate int writtenOnly;",
    "\t            ^^^^^^^^^^^",
    "The value of the field U.writtenOnly is not used",
    "\tprivate U() {}",
    "\t        ^^^",
    "The constructor U() is never used locally",
    "\tprivate void unusedMethod(String s, int... rest) {}",
    "\t             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
    "The method unusedMethod(String, int...) from the type U is never used locally",
    "\tprivate class Inner {}",
    "\t              ^^^^^",
    "The type U.Inner is never used locally",
    "\tint local = 1;",
    "\t    ^^^^^",
    "The value of the local variable local is not used",
];

const BROKEN: &str = r#"import java.io.File;

public class U {
    private int unusedField;
    void ok() {
        int local = 1;
    }
    void broken() {
        int hidden = 0;
        undefined();
    }
    private void taintedPrivate() { alsoUndefined(); }
}
"#;

const BROKEN_EXPECTED: &[&str] = &[
    "The value of the field U.unusedField is not used",
    "The value of the local variable local is not used",
];

fn problems(source: &str) -> Option<Vec<String>> {
    problems_with(source, &["-21"])
}

fn problems_with(source: &str, levels: &[&str]) -> Option<Vec<String>> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("U.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .env("CLASSPATH", ".")
        .arg("--mode=ecj")
        .args(levels)
        .args(["-proceedOnError", "-d", "none", "U.java"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    Some(
        stderr
            .lines()
            .chain(stdout.lines())
            .filter(|l| {
                !l.starts_with("----") && !l.contains("U.java (at line") && !l.contains("problem")
            })
            .map(str::to_string)
            .collect(),
    )
}

#[test]
fn unused_declarations_and_imports_read_like_ecj() {
    let Some(lines) = problems(CLEAN) else {
        return;
    };
    assert_eq!(lines, CLEAN_EXPECTED);
}

#[test]
fn errors_silence_unused_reports_like_ecj() {
    let Some(lines) = problems(BROKEN) else {
        return;
    };
    let warnings: Vec<&String> = lines
        .iter()
        .filter(|l| l.ends_with(" is not used"))
        .collect();
    assert_eq!(warnings, BROKEN_EXPECTED);
}

const DEAD: &str = r#"public class U {
    static final boolean DEBUG = false;
    boolean b;
    int m(int n) {
        if (DEBUG) n++;
        int i = false && b ? 0 : 1;
        for (int a = 0; a < n; a++) { return a; }
        if (true) return i;
        n++;
        return n;
    }
}
"#;

const DEAD_EXPECTED: &[&str] = &[
    "\tint i = false && b ? 0 : 1;",
    "\t                 ^",
    "Dead code",
    "\tint i = false && b ? 0 : 1;",
    "\t                     ^",
    "Dead code",
    "\tfor (int a = 0; a < n; a++) { return a; }",
    "\t                       ^^^",
    "Dead code",
    "\tn++;",
    "\t^^^",
    "Dead code",
];

#[test]
fn constant_conditions_report_dead_code_like_ecj() {
    let Some(lines) = problems(DEAD) else {
        return;
    };
    assert_eq!(lines, DEAD_EXPECTED);
}

const DEAD_COMPOUND: &str = r#"public class U {
    void m() { int x = 0; if (false) { x++; } }
    void n() { int c = 0; if (false) { c += 2; } }
    void p() { int a = 0; a++; }
    void q() { Object o = null; int y = 0; if (o != null) { y++; } }
}
"#;

#[test]
fn compound_uses_in_dead_code_count_as_reads_like_ecj() {
    let Some(lines) = problems(DEAD_COMPOUND) else {
        return;
    };
    let unused: Vec<&String> = lines
        .iter()
        .filter(|l| l.ends_with(" is not used"))
        .collect();
    assert_eq!(
        unused,
        [
            "The value of the local variable a is not used",
            "The value of the local variable y is not used",
        ]
    );
}

const RESTRICTED: &str = r#"import java.util.List;
class record {}
public class U {
    private int unused;
    void m() { int x = 0; if (false) { x++; } }
}
"#;

const RESTRICTED_EXPECTED: &[&str] = &[
    "\tclass record {}",
    "\t      ^^^^^^",
    "'record' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 16",
    "\tprivate int unused;",
    "\t            ^^^^^^",
    "The value of the field U.unused is not used",
    "\tvoid m() { int x = 0; if (false) { x++; } }",
    "\t                                 ^^^^^^^^",
    "Dead code",
];

#[test]
fn restricted_type_names_skip_unused_imports_like_ecj() {
    for levels in [&["-21"][..], &["-17", "-source", "11"]] {
        let Some(lines) = problems_with(RESTRICTED, levels) else {
            return;
        };
        assert_eq!(lines, RESTRICTED_EXPECTED, "{levels:?}");
    }
}

const VAR_TYPE: &str = r#"class var {}
public class U {
    void m() { int x = 0; }
}
"#;

#[test]
fn var_type_declarations_read_like_ecj() {
    let Some(lines) = problems_with(VAR_TYPE, &["-21"]) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "\tclass var {}",
            "\t      ^^^",
            "'var' is not a valid type name",
            "\tvoid m() { int x = 0; }",
            "\t               ^",
            "The value of the local variable x is not used",
        ]
    );
    let Some(lines) = problems_with(VAR_TYPE, &["-8"]) else {
        return;
    };
    assert!(lines.iter().any(|l| l
        == "'var' should not be used as an type name, since it is a reserved word from source level 10 on"));
}

const REDECLARED: &str = r#"public class U {
    void m(Object o) {
        int a = 0;
        String s = "";
        Runnable r = () -> {
            try { } catch (RuntimeException a) { }
            try { } catch (IllegalStateException | IllegalArgumentException s) { }
            if (o instanceof String a) { }
        };
        if (o instanceof Integer s) { }
    }
}
"#;

#[test]
fn redeclared_locals_in_lambdas_read_like_ecj() {
    let Some(lines) = problems(REDECLARED) else {
        return;
    };
    let messages: Vec<&String> = lines.iter().filter(|l| !l.starts_with('\t')).collect();
    assert_eq!(
        messages,
        [
            "Duplicate parameter a",
            "Duplicate parameter s",
            "Lambda expression's local variable a cannot redeclare another local variable defined in an enclosing scope. ",
            "Duplicate local variable s",
        ]
    );
}

const STATIC_ACCESS: &str = r#"public class U {
    static int s;
    static void m(int a, String b) {}
    static class Sub extends U {}
    static void g() {}
    void f(U u) {
        int a = this.s;
        a = u.s;
        u.m(1, "");
        a = Sub.s;
        Sub.m(1, "");
        Runnable r = Sub::g;
    }
}
"#;

#[test]
fn static_access_warnings_read_like_ecj() {
    let Some(lines) = problems_with(STATIC_ACCESS, &["-21", "-warn:+static-access"]) else {
        return;
    };
    let messages: Vec<&String> = lines.iter().filter(|l| l.contains("static")).collect();
    assert_eq!(
        messages,
        [
            "The static field U.s should be accessed in a static way",
            "The static field U.s should be accessed in a static way",
            "The static method m(int, String) from the type U should be accessed in a static way",
            "The static field U.s should be accessed directly",
            "The static method m(int, String) from the type U should be accessed directly ",
            "The static method g() from the type U should be accessed directly ",
        ]
    );
}

const STATIC_GENERIC: &str = r#"import java.util.function.Supplier;
class G<T> {
    static int f;
    static int g() { return 0; }
}
class H extends G<String> {}
public class U<W extends G<Integer>> {
    void m(W w, H h) {
        int a = H.f;
        a = H.g();
        Supplier<Integer> s = H::g;
        a = w.f;
        a = w.g();
    }
}
"#;

#[test]
fn static_access_names_the_receiver_view_like_ecj() {
    let Some(lines) = problems_with(STATIC_GENERIC, &["-21", "-warn:+static-access"]) else {
        return;
    };
    let messages: Vec<&String> = lines.iter().filter(|l| l.contains("static")).collect();
    assert_eq!(
        messages,
        [
            "The static field G<String>.f should be accessed directly",
            "The static method g() from the type G<String> should be accessed directly ",
            "The static method g() from the type G<String> should be accessed directly ",
            "The static field G<Integer>.f should be accessed in a static way",
            "The static field G<Integer>.f should be accessed directly",
            "The static method g() from the type G<Integer> should be accessed in a static way",
            "The static method g() from the type G<Integer> should be accessed directly ",
        ]
    );
}

const STATIC_INVISIBLE: &str = r#"class A { private static int f; }
class B extends A {}
public class U {
    int g() { return B.f; }
}
"#;

#[test]
fn invisible_static_fields_skip_static_access_warnings_like_ecj() {
    let Some(lines) = problems_with(STATIC_INVISIBLE, &["-21", "-warn:+static-access"]) else {
        return;
    };
    assert!(lines.iter().all(|l| !l.contains("should be accessed")));
}

const CASTS: &str = r#"import java.util.ArrayList;
import java.util.List;

public class U {
    void foo(String s) {}
    void bar(Object o) {}
    int m(ArrayList<String> al, Object o, Integer a, long l3, String s) {
        String t = (String) "hello";
        float f = (float) 12;
        int n = (int) 3L;
        List<String> list = (List<String>) al;
        Object x = (List<?>) o;
        foo((String) "hello");
        bar((Object) s);
        long l1 = ((long) 1) + 2L;
        l3 += (long) 12;
        s += (List<String>) al;
        a = (Integer) a + (Integer) 2;
        boolean b = ((Object) s) == o;
        int len = ((String) s).length();
        int h = -(int) n;
        return (int) n;
    }
}
"#;

#[test]
fn unnecessary_casts_read_like_ecj() {
    let Some(lines) = problems_with(CASTS, &["-21", "-warn:+uselessTypeCheck"]) else {
        return;
    };
    let casts: Vec<&String> = lines
        .iter()
        .filter(|l| l.starts_with("Unnecessary cast"))
        .collect();
    assert_eq!(
        casts,
        [
            "Unnecessary cast from String to String",
            "Unnecessary cast from int to float",
            "Unnecessary cast from ArrayList<String> to List<String>",
            "Unnecessary cast from Object to List<?>",
            "Unnecessary cast from String to String",
            "Unnecessary cast from String to Object",
            "Unnecessary cast from int to long",
            "Unnecessary cast from int to long",
            "Unnecessary cast from ArrayList<String> to List<String>",
            "Unnecessary cast from Integer to Integer",
            "Unnecessary cast from int to Integer",
            "Unnecessary cast from String to Object",
            "Unnecessary cast from String to String",
            "Unnecessary cast from int to int",
            "Unnecessary cast from int to int",
        ]
    );
}

const RESTRICTED_MEMBERS: &str = r#"import java.util.List;
class record {
    private int unused;
    void m() { int x = 0; if (false) { x++; } }
}
public class U {}
"#;

#[test]
fn restricted_type_names_silence_their_type_like_ecj() {
    let Some(lines) = problems(RESTRICTED_MEMBERS) else {
        return;
    };
    let messages: Vec<&String> = lines.iter().filter(|l| !l.starts_with('\t')).collect();
    assert_eq!(
        messages,
        [
            "'record' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 16"
        ]
    );
}

const JAVAC_ONLY_SYNTAX: &str = r#"class yield {}
public class U {
    record[] f;
    void m(Object o) {
        if (o instanceof var y) {}
        switch (1) { case 1: int z = 0; }
        for (record r : new record[0]) {}
    }
}
"#;

#[test]
fn javac_only_syntax_checks_stay_out_of_ecj_mode() {
    let Some(lines) = problems_with(JAVAC_ONLY_SYNTAX, &["-8"]) else {
        return;
    };
    let messages: Vec<&String> = lines.iter().filter(|l| !l.starts_with('\t')).collect();
    assert_eq!(
        messages,
        [
            "'yield' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 1.8",
            "'record' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 1.8",
            "The Java feature 'Type Patterns' is only available with source level 16 and above",
            "'var' is not allowed here",
            "'record' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 1.8",
            "'record' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 1.8",
        ]
    );
    let Some(lines) = problems_with(JAVAC_ONLY_SYNTAX, &["-21"]) else {
        return;
    };
    let messages: Vec<&String> = lines.iter().filter(|l| !l.starts_with('\t')).collect();
    let record = "'record' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 16";
    assert_eq!(
        messages,
        [
            "'yield' is not a valid type name; it is a restricted identifier and not allowed as a type identifier in Java 14",
            record,
            "'var' is not allowed here",
            record,
            record,
        ]
    );
}

const LEAKS: &str = r#"import java.io.*;
import java.util.Map;

interface EObject {}
interface Elem {}
public class U {
    void foo1() throws IOException {
        FileReader fileReader = new FileReader("x");
        fileReader.read();
    }
    void foo2(boolean b) throws IOException {
        FileReader fileReader2 = new FileReader("x");
        if (b) fileReader2.close();
    }
    void foo3() throws IOException {
        FileReader r = new FileReader("x");
        r.close();
    }
    int foo4(boolean b) throws IOException {
        FileReader r = new FileReader("x");
        if (b) return 1;
        r.close();
        return 0;
    }
    void foo5() throws IOException {
        new FileReader("x").read();
        BufferedReader br = new BufferedReader(new FileReader("y"));
        br.readLine();
        Reader a = (Reader) new BufferedReader(new FileReader("a"));
        a.close();
    }
    Reader foo6() throws IOException {
        FileReader r = new FileReader("x");
        return r;
    }
    void foo7(Map<Elem, Elem> map, EObject key, Elem e) throws IOException {
        try (FileReader r = new FileReader("x")) {
            r.read();
        }
        StringReader sr = new StringReader("a");
        sr.read();
        map.get((Elem) key);
        map.get((Elem) e);
    }
}
"#;

#[test]
fn resource_leaks_and_unlikely_casts_read_like_ecj() {
    let Some(lines) = problems_with(
        LEAKS,
        &[
            "-21",
            "-warn:+resource,+uselessTypeCheck,+unlikelyCollectionMethodArgumentType",
        ],
    ) else {
        return;
    };
    let messages: Vec<&String> = lines.iter().filter(|l| !l.starts_with('\t')).collect();
    assert_eq!(
        messages,
        [
            "Resource leak: 'fileReader' is never closed",
            "Potential resource leak: 'fileReader2' may not be closed",
            "Resource 'r' should be managed by try-with-resource",
            "Resource leak: 'r' is not closed at this location",
            "Resource leak: '<unassigned Closeable value>' is never closed",
            "Resource leak: 'br' is never closed",
            "Resource 'a' should be managed by try-with-resource",
            "Resource 'a' should be managed by try-with-resource",
            "Unnecessary cast from BufferedReader to Reader",
            "Unnecessary cast from Elem to Elem",
        ]
    );
}

#[test]
fn hidden_constructor_with_errored_call_argument_keeps_unused_warning() {
    for id in [
        "static String id(String s) { return s; }",
        "static <T> T id(T t) { return t; }",
    ] {
        let source = format!(
            r#"class A {{
    private class H {{
        H(String s) {{}}
    }}
}}
class U {{
    {id}
    Object o = new A().new H(id(undefined));
}}
"#
        );
        let Some(lines) = problems(&source) else {
            return;
        };
        assert_eq!(
            lines,
            [
                "\tH(String s) {}",
                "\t^^^^^^^^^^^",
                "The constructor A.H(String) is never used locally",
                "\tObject o = new A().new H(id(undefined));",
                "\t                       ^",
                "The type A.H is not visible",
                "\tObject o = new A().new H(id(undefined));",
                "\t                            ^^^^^^^^^",
                "undefined cannot be resolved to a variable",
            ],
            "{id}"
        );
    }
}

#[test]
fn hidden_constructor_direct_argument_arity_matches_ecj() {
    let one = r#"class A {
    private class H {
        H(String s) {}
    }
}
class U {
    Object o = new A().new H(undefined);
}
"#;
    let Some(lines) = problems(one) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "\tH(String s) {}",
            "\t^^^^^^^^^^^",
            "The constructor A.H(String) is never used locally",
            "\tObject o = new A().new H(undefined);",
            "\t                       ^",
            "The type A.H is not visible",
            "\tObject o = new A().new H(undefined);",
            "\t                         ^^^^^^^^^",
            "undefined cannot be resolved to a variable",
        ]
    );
    let two = one.replace("H(undefined)", "H(undefined, undefined2)");
    let Some(lines) = problems(&two) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "\tObject o = new A().new H(undefined, undefined2);",
            "\t                       ^",
            "The type A.H is not visible",
            "\tObject o = new A().new H(undefined, undefined2);",
            "\t                         ^^^^^^^^^",
            "undefined cannot be resolved to a variable",
            "\tObject o = new A().new H(undefined, undefined2);",
            "\t                                    ^^^^^^^^^^",
            "undefined2 cannot be resolved to a variable",
        ]
    );
}

#[test]
fn hidden_constructor_error_arguments_follow_ecj_warning_rules() {
    let cases = [
        ("String s", "", "undefined", true),
        ("String s", "", "undefined, undefined2", false),
        ("String s", "", "id(undefined)", true),
        ("String s", "", "id(undefined), id(undefined2)", false),
        ("String a, String b", "", "undefined, undefined2", true),
        ("Object x", "", "(undefined)", true),
        ("Object x", "", "true ? undefined : \"s\"", true),
        ("Object x", "", "true ? \"s\" : undefined", true),
        ("Object x", "", "undefined instanceof String", true),
        (
            "Object x",
            "",
            "switch (1) { default -> undefined(); }",
            true,
        ),
        ("String x", "", "true ? id(undefined) : \"s\"", true),
        (
            "String x",
            "",
            "switch (1) { default -> id(undefined); }",
            true,
        ),
        ("Object x", "", "new Undefined()", true),
        ("String x", "", "new A.Missing()", true),
        ("String x", "", "new Missing.String()", true),
        ("String x", "", "new String(undefined)", false),
        ("String x", "", "new java.lang.String(undefined)", false),
        ("Object x", "", "new Object()::undefined", true),
        ("String x", "String s;", "s = undefined", true),
        ("String x", "String[] arr;", "arr[undefined]", false),
        ("String x", "String[] arr;", "arr[undefined] + \"\"", false),
        ("Object x", "", "undefined[0]", true),
        ("String x", "", "undefined[0] + \"\"", true),
        ("Object x", "String[] arr;", "arr[0]", false),
        ("Object x", "", "-undefined", true),
        ("Object x", "", "!undefined", true),
        ("Object x", "", "undefined++", true),
        ("String x", "", "-undefined", true),
        ("String x", "", "!undefined", true),
        ("String x", "", "undefined++", true),
        ("Object x", "int v;", "-v", false),
        ("Object x", "boolean b;", "!b", false),
        ("Object x", "int v;", "v++", false),
        ("String x", "", "undefined + \"\"", true),
        ("String x", "", "undefined.field", true),
        ("String x", "", "(String) undefined", false),
        ("Object x", "", "Undefined.class", false),
        ("F x", "", "() -> { undefined(); }", false),
        ("F x", "", "() -> undefined()", false),
        ("F x", "", "true ? () -> {} : () -> undefined()", false),
        ("Object x", "", "new String[undefined]", false),
        ("int x", "", "-undefined", false),
    ];
    for (params, decl, arg, warned) in cases {
        let source = format!(
            r#"interface F {{ void run(); }}
class A {{
    private class H {{
        H({params}) {{}}
    }}
}}
class U {{
    {decl}
    static String id(String s) {{ return s; }}
    Object o = new A().new H({arg});
}}
"#
        );
        let Some(lines) = problems(&source) else {
            return;
        };
        let warnings: Vec<&String> = lines
            .iter()
            .filter(|l| l.starts_with("The constructor A.H("))
            .collect();
        if warned {
            assert_eq!(warnings.len(), 1, "{params}: {arg}\n{lines:#?}");
        } else {
            assert!(warnings.is_empty(), "{params}: {arg}\n{lines:#?}");
        }
    }
}

#[test]
fn hidden_constructor_overload_closest_match_matches_ecj() {
    let one = r#"class A {
    private class H {
        H(String s) {}
        H(Integer i) {}
    }
}
class U {
    Object o = new A().new H(undefined);
}
"#;
    let Some(lines) = problems(one) else {
        return;
    };
    assert_eq!(
        lines,
        [
            "\tH(Integer i) {}",
            "\t^^^^^^^^^^^^",
            "The constructor A.H(Integer) is never used locally",
            "\tObject o = new A().new H(undefined);",
            "\t                       ^",
            "The type A.H is not visible",
            "\tObject o = new A().new H(undefined);",
            "\t                         ^^^^^^^^^",
            "undefined cannot be resolved to a variable",
        ]
    );
    let over_undef = one.replace("H(undefined)", "H(undefined, undefined2)");
    let Some(lines) = problems(&over_undef) else {
        return;
    };
    let warnings: Vec<&String> = lines
        .iter()
        .filter(|l| l.starts_with("The constructor A.H("))
        .collect();
    assert_eq!(
        warnings,
        ["The constructor A.H(Integer) is never used locally"]
    );
    let cases = [
        (
            "interface F { void run(); }\nclass A {\n    private class H {\n        H(F f, String s) {}\n        H(F f, Integer i) {}\n    }\n}\nclass U {\n    Object o = new A().new H(() -> {}, undefined);\n}\n",
            vec!["The constructor A.H(F, Integer) is never used locally"],
        ),
        (
            "class A {\n    private class H {\n        H(String s, String t) {}\n        H(Integer i, Integer j) {}\n    }\n}\nclass U {\n    Object o = new A().new H(new String(undefined), undefined);\n}\n",
            vec![
                "The constructor A.H(String, String) is never used locally",
                "The constructor A.H(Integer, Integer) is never used locally",
            ],
        ),
        (
            "class A {\n    private class H {\n        H(String s, String t) {}\n        H(Integer i, Integer j) {}\n    }\n}\nclass U {\n    Object o = new A().new H(true ? \"a\" : \"b\", undefined);\n}\n",
            vec![
                "The constructor A.H(String, String) is never used locally",
                "The constructor A.H(Integer, Integer) is never used locally",
            ],
        ),
    ];
    for (source, expected) in cases {
        let Some(lines) = problems(source) else {
            return;
        };
        let warnings: Vec<&String> = lines
            .iter()
            .filter(|l| l.starts_with("The constructor A.H("))
            .collect();
        let expected: Vec<&str> = expected.to_vec();
        assert_eq!(warnings, expected, "{source}\n{lines:#?}");
    }
}
