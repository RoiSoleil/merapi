use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk;

fn collect(dir: &Path, base: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, base, ext, out);
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path.strip_prefix(base).unwrap().to_path_buf());
        }
    }
}

fn strip_pool_refs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' && chars.peek().is_some_and(char::is_ascii_digit) {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            out.push('#');
            continue;
        }
        out.push(c);
    }
    match out.find(" //") {
        Some(at) => format!("{} {}", out[..at].trim_end(), out[at..].trim_start()),
        None => out,
    }
}

fn stdout_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .trim()
        .to_string()
}

fn normalize(text: &str, keep_pool: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_pool = false;
    for line in text.lines() {
        if line.starts_with("Classfile ")
            || line.contains("Last modified")
            || line.contains("SHA-256")
            || line.contains("MD5 checksum")
        {
            continue;
        }
        if keep_pool {
            out.push(line.to_string());
            continue;
        }
        if line.starts_with("Constant pool:") {
            in_pool = true;
            continue;
        }
        if in_pool {
            if line.starts_with('{') {
                in_pool = false;
            } else {
                continue;
            }
        }
        out.push(strip_pool_refs(line));
    }
    out
}

fn javap_text(jdk: &jdk::Jdk, class: &Path) -> String {
    let output = Command::new(jdk.tool("javap"))
        .args(["-J-XX:-UsePerfData", "-v", "-p", "-c"])
        .arg(class)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn synthetic_local_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix('$') else {
        return false;
    };
    let digits = rest.strip_prefix('-').unwrap_or(rest);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn synthetic_local_line(line: &str) -> bool {
    let parts: Vec<&str> = line.split_whitespace().collect();
    parts.len() == 5
        && parts[..3]
            .iter()
            .all(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
        && synthetic_local_name(parts[3])
}

fn has_leaked_synthetic_local(text: &str) -> bool {
    text.lines().any(synthetic_local_line)
}

fn drop_synthetic_locals(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .filter(|line| !synthetic_local_line(line))
        .collect()
}

fn compare_details(jdk: &jdk::Jdk, fixture: &Path, args: &[&str]) -> tempfile::TempDir {
    let mut sources = Vec::new();
    collect(fixture, fixture, "java", &mut sources);
    sources.sort();
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let compile = |out: &str, command: &mut Command| {
        command
            .current_dir(fixture)
            .args(args)
            .arg("-g")
            .arg("-d")
            .arg(root.join(out))
            .args(&sources);
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    compile("javac-out", &mut Command::new(jdk.javac()));
    compile(
        "merapi-out",
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .arg("--mode=javac")
            .env("JAVA_HOME", &jdk.home),
    );
    let mut classes = Vec::new();
    collect(
        &root.join("javac-out"),
        &root.join("javac-out"),
        "class",
        &mut classes,
    );
    classes.sort();
    let mut produced = Vec::new();
    collect(
        &root.join("merapi-out"),
        &root.join("merapi-out"),
        "class",
        &mut produced,
    );
    produced.sort();
    assert_eq!(produced, classes);
    let mut mismatches = Vec::new();
    for class in &classes {
        let pool = class.starts_with("pool")
            || class.starts_with("p/")
            || class.starts_with("q/")
            || class.starts_with("misc/ConstField")
            || fixture.ends_with("release8_details");
        let expected_text = javap_text(jdk, &root.join("javac-out").join(class));
        let actual_text = javap_text(jdk, &root.join("merapi-out").join(class));
        let leaked = jdk.feature < 27 && has_leaked_synthetic_local(&expected_text);
        let keep_pool = pool && !leaked;
        let mut expected = normalize(&expected_text, keep_pool);
        let mut actual = normalize(&actual_text, keep_pool);
        if leaked {
            expected = drop_synthetic_locals(expected);
            actual = drop_synthetic_locals(actual);
        }
        if expected != actual {
            let at = expected
                .iter()
                .zip(&actual)
                .position(|(a, b)| a != b)
                .unwrap_or(expected.len().min(actual.len()));
            let from = at.saturating_sub(3);
            mismatches.push(format!(
                "{}:\n--- javac\n{}\n--- merapi\n{}",
                class.display(),
                expected[from..(at + 4).min(expected.len())].join("\n"),
                actual[from..(at + 4).min(actual.len())].join("\n"),
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
    work
}

#[test]
fn class_file_details_match_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    if jdk.feature < 25 {
        return;
    }
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/classfile_details");
    let work = compare_details(&jdk, &fixture, &[]);
    let run = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path().join("merapi-out"))
        .arg("castcheck.Q")
        .output()
        .unwrap();
    assert_eq!(stdout_text(&run.stdout), "CCE");
    let run = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path().join("merapi-out"))
        .arg("pool.superlam.Sub")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(stdout_text(&run.stdout), "5 fc 8 5 fc");
    let run = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path().join("merapi-out"))
        .arg("pool.superstatic.Sub")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(stdout_text(&run.stdout), "5 6 o7");
    let run = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path().join("merapi-out"))
        .arg("pool.qualsub.Sub")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(
        stdout_text(&run.stdout),
        "2 st sty 6\n7 7 5 20\ntrue sty45 67 5"
    );
    let run = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path().join("merapi-out"))
        .arg("pool.boxedsub.Sub")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(
        stdout_text(&run.stdout),
        "ANnull\nCMnull\nB3\n2\n1\n2\nB4\n8"
    );
    let run = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path().join("merapi-out"))
        .arg("pool.boxedlam.Sub")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(
        stdout_text(&run.stdout),
        "1 11 100 99 6 61\n5 24\n30\n31 99 61"
    );
    let run = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path().join("merapi-out"))
        .arg("pool.supermethod.p.Same")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(stdout_text(&run.stdout), "3 6 6");
    let run = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path().join("merapi-out"))
        .arg("pool.supermethod.q.Sub")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(stdout_text(&run.stdout), "4 3 5 9 7 8 x\nS3x4");
    let run = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(work.path().join("merapi-out"))
        .arg("enclosingctor.Enclosing")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(
        stdout_text(&run.stdout),
        "enclosingctor.Enclosing$1D(java.lang.String)"
    );
}

#[test]
fn lambda_locals_match_javac() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lambda_locals");
    for jdk in jdk::discover().into_iter().filter(|jdk| jdk.feature >= 21) {
        let _work = compare_details(&jdk, &fixture, &[]);
    }
}

fn compare_with_every_jdk(name: &str) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name);
    for jdk in jdk::discover().into_iter().filter(|jdk| jdk.feature >= 21) {
        for args in [&[][..], &["--release", "8"]] {
            let _work = compare_details(&jdk, &fixture, args);
        }
    }
}

#[test]
fn boxed_updates_match_javac() {
    compare_with_every_jdk("boxed_updates");
}

#[test]
fn returns_after_initializer_blocks_match_javac() {
    compare_with_every_jdk("initializer_returns");
}

#[test]
fn lines_of_references_made_lambdas_match_javac() {
    compare_with_every_jdk("converted_mrefs");
}

#[test]
fn lines_of_lowered_code_match_javac() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("source_lines");
    for jdk in jdk::discover().into_iter().filter(|jdk| jdk.feature >= 21) {
        let _work = compare_details(&jdk, &fixture, &[]);
    }
}

#[test]
fn bound_method_references_match_javac() {
    compare_with_every_jdk("bound_mrefs");
}

#[test]
fn primitive_type_tests_match_javac() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/primitive_type_tests");
    for jdk in jdk::discover() {
        if (23..=27).contains(&jdk.feature) {
            let release = jdk.feature.to_string();
            let args = ["--enable-preview", "--release", &release];
            let _work = compare_details(&jdk, &fixture, &args);
        }
    }
}

#[test]
fn constant_type_tests_match_javac() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/constant_type_tests");
    for jdk in jdk::discover().into_iter().filter(|jdk| jdk.feature >= 27) {
        let _work = compare_details(&jdk, &fixture, &[]);
    }
}

#[test]
fn private_method_handles_match_javac() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/nest_handles");
    for jdk in jdk::discover().into_iter().filter(|jdk| jdk.feature >= 24) {
        for release in ["11", "14", "15"] {
            let _work = compare_details(&jdk, &fixture, &["--release", release]);
        }
    }
}

#[test]
fn javac25_details_match_javac() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/javac25_details");
    for jdk in jdk::discover()
        .into_iter()
        .filter(|jdk| matches!(jdk.feature, 25 | 26))
    {
        let _work = compare_details(&jdk, &fixture, &[]);
    }
}

#[test]
fn javac21_details_match_javac() {
    let Some(jdk) = jdk::discover().into_iter().find(|jdk| jdk.feature == 21) else {
        return;
    };
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/javac21_details");
    let _work = compare_details(&jdk, &fixture, &[]);
}

#[test]
fn classes_in_enum_lambdas_name_an_existing_constructor() {
    let source = r#"
import java.util.function.Supplier;
public class Main {
    enum E {
        A;
        Object field = ((Supplier<Object>) () -> new Object() { }).get();
        Object local;
        E() { Supplier<Object> s = () -> new Object() { }; local = s.get(); }
    }
    public static void main(String[] args) {
        System.out.println(E.A.local.getClass().getEnclosingConstructor());
        System.out.println(E.A.field.getClass().getEnclosingConstructor());
    }
}
"#;
    let ctor = "private Main$E(java.lang.String,int)";
    for jdk in jdk::discover().into_iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let file = work.path().join("Main.java");
        std::fs::write(&file, source).unwrap();
        let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-d"])
            .arg(work.path())
            .arg(&file)
            .status()
            .unwrap();
        assert!(status.success());
        let run = Command::new(jdk.java())
            .arg("-XX:-UsePerfData")
            .arg("-cp")
            .arg(work.path())
            .arg("Main")
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        let field = if jdk.feature < 24 { ctor } else { "null" };
        assert_eq!(
            stdout_text(&run.stdout),
            format!("{ctor}\n{field}"),
            "JDK {}",
            jdk.feature
        );
    }
}

fn compare_every_debug_option(name: &str, since: u32, mains: &[&str]) {
    compare_every_debug_option_on(name, since..=u32::MAX, false, mains);
}

fn compare_every_debug_option_on(
    name: &str,
    features: std::ops::RangeInclusive<u32>,
    preview: bool,
    mains: &[&str],
) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name);
    let mut sources = Vec::new();
    collect(&fixture, &fixture, "java", &mut sources);
    for jdk in jdk::discover()
        .into_iter()
        .filter(|jdk| features.contains(&jdk.feature))
    {
        let preview = preview.then(|| {
            let release = jdk.feature.to_string();
            [
                "--enable-preview".to_string(),
                "--release".to_string(),
                release,
            ]
        });
        for debug in [None, Some("-g"), Some("-g:none")] {
            let work = tempfile::tempdir().unwrap();
            let javac = work.path().join("javac");
            let merapi = work.path().join("merapi");
            let mut compilers = [
                (Command::new(jdk.javac()), &javac),
                (Command::new(env!("CARGO_BIN_EXE_merapi")), &merapi),
            ];
            compilers[1].0.arg("--mode=javac");
            for (command, out) in &mut compilers {
                let status = command
                    .current_dir(&fixture)
                    .env("JAVA_HOME", &jdk.home)
                    .args(debug)
                    .args(preview.iter().flatten())
                    .arg("-d")
                    .arg(out)
                    .args(&sources)
                    .status()
                    .unwrap();
                assert!(status.success());
            }
            let [expected, actual] = [&javac, &merapi].map(|out| {
                let mut classes = Vec::new();
                collect(out, out, "class", &mut classes);
                classes.sort();
                classes
            });
            assert_eq!(actual, expected);
            for class in &expected {
                assert!(
                    std::fs::read(javac.join(class)).unwrap()
                        == std::fs::read(merapi.join(class)).unwrap(),
                    "JDK {} {debug:?} {}",
                    jdk.feature,
                    class.display()
                );
            }
            for main in mains {
                let [expected, actual] = [&javac, &merapi].map(|dir| {
                    let run = Command::new(jdk.java())
                        .arg("-XX:-UsePerfData")
                        .arg("-Xverify:all")
                        .args(preview.iter().flatten().take(1))
                        .arg("-cp")
                        .arg(dir)
                        .arg(main)
                        .output()
                        .unwrap();
                    assert!(run.status.success());
                    stdout_text(&run.stdout)
                });
                assert_eq!(actual, expected);
            }
        }
    }
}

#[test]
fn folded_final_variables_match_javac_without_debug_variables() {
    let mains = [
        "FoldedOperands",
        "FoldedBranches",
        "u_a.Main",
        "u_b.Main",
        "u_c.Main",
        "u_d.Main",
        "u_e.Main",
        "u_f.Main",
        "u_g.Main",
        "g_c00.Main",
        "g_c01.Main",
        "g_c02.Main",
        "g_c04.Main",
        "g_c05.Main",
        "g_c06.Main",
        "g_c08.Main",
        "g_c10.Main",
        "g_c11.Main",
        "g_c12.Main",
        "g_c16.Main",
        "g_c17.Main",
        "g_c23.Main",
        "g_c28.Main",
        "g_c35.Main",
        "g_c40.Main",
        "g_c42.Main",
        "un_fk.Main",
        "g_c09.Main",
        "un_nl.Main",
        "null_loops.Main",
    ];
    compare_every_debug_option("folded_locals", 21, &mains);
}

#[test]
fn generated_code_matches_javac_with_every_debug_option() {
    let mains = [
        "merged_lambdas.Main",
        "merged_switches.Main",
        "true_asserts.Main",
        "kept_branches.Main",
        "nested_records.Main",
        "intersections.Main",
        "constant_operands.Main",
        "object_references.Main",
    ];
    compare_every_debug_option("generated_code", 21, &mains);
}

#[test]
fn methods_of_object_match_javac_with_every_debug_option() {
    compare_every_debug_option("object_methods", 17, &[]);
}

#[test]
fn enum_switch_maps_match_javac_with_every_debug_option() {
    compare_every_debug_option("enum_switch_maps", 17, &[]);
}

#[test]
fn updates_through_access_methods_match_javac_with_every_debug_option() {
    compare_every_debug_option("access_updates", 17, &[]);
}

#[test]
fn primitive_patterns_match_javac_with_every_debug_option() {
    let mains = [
        "from_byte.Main",
        "from_short.Main",
        "from_char.Main",
        "from_int.Main",
        "from_long.Main",
        "from_float.Main",
        "from_double.Main",
        "from_int_grouped.Main",
        "from_long_grouped.Main",
        "from_float_grouped.Main",
        "from_double_grouped.Main",
        "boxed_int.Main",
        "boxed_char.Main",
        "boxed_long.Main",
        "boxed_boolean_grouped.Main",
        "reference_components.Main",
        "constants.Main",
        "boxed_patterns.Main",
        "nested_components.Main",
    ];
    compare_every_debug_option_on("primitive_patterns", 23..=27, true, &mains);
}

#[test]
fn unnamed_variables_match_javac() {
    compare_every_debug_option("unnamed_variables", 22, &[]);
}

#[test]
fn release8_details_match_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/release8_details");
    let _work = compare_details(&jdk, &fixture, &["--release", "8"]);
}
