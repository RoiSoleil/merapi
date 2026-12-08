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
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    std::fs::write(work.path().join("U.java"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .args([
            "--mode=ecj",
            "-21",
            "-proceedOnError",
            "-d",
            "none",
            "U.java",
        ])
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
