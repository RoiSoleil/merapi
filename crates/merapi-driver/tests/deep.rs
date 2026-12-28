use std::process::Command;

use merapi_testkit::jdk;

#[test]
fn deeply_nested_expressions_compile_through_every_phase() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let depth = 20_000;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("T.java");
    std::fs::write(
        &source,
        format!(
            "class T {{ int m(int a) {{ int x = {}; String s = {}; return x + s.length(); }} }}",
            vec!["a"; depth].join(" + "),
            vec!["\"a\" + a"; depth].join(" + ")
        ),
    )
    .unwrap();
    let out = dir.path().join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .env("JAVA_HOME", jdk.home)
        .arg("-d")
        .arg(&out)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(out.join("T.class").is_file());
}

#[test]
fn long_constant_concatenations_with_field_operands_compile() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let terms = 4_000;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("C.java");
    std::fs::write(
        &source,
        format!(
            "class C {{ static final String K = \"k\"; static final String S = {}; \
             static class I {{ String s() {{ return {}; }} }} }}",
            vec!["K + \"abcdefghijklm\""; terms].join(" + "),
            ["S.length() + K + \"abcdefghijklm\""; 2].join(" + ")
        ),
    )
    .unwrap();
    let out = dir.path().join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .env("JAVA_HOME", jdk.home)
        .arg("-d")
        .arg(&out)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let class = std::fs::read(out.join("C.class")).unwrap();
    let value = "kabcdefghijklm".repeat(terms);
    assert!(class.windows(value.len()).any(|w| w == value.as_bytes()));
}

fn nested(depth: usize) -> String {
    format!(
        "class T {{ static int f(int i) {{ return i; }} int x = {}1{}; }}\n",
        "f(".repeat(depth),
        ")".repeat(depth)
    )
}

fn merapi(jdk: &jdk::Jdk, dir: &std::path::Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(dir)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args(args)
        .args(["-proc:none", "-d", "out"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
    (output.status.code(), stderr)
}

#[test]
fn code_deeper_than_the_stack_of_a_thread_compiles() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    write("T.java", &nested(11_000));
    write("U.java", "class U { T t; }\n");
    let args = ["--mode=javac", "-sourcepath", ".", "U.java"];
    assert_eq!(merapi(&jdk, dir.path(), &args), (Some(0), String::new()));
    assert!(dir.path().join("out/T.class").is_file());
}

#[test]
fn long_chains_of_constants_compile() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let links = 1_500;
    let mut text = format!("class K{links} {{ static final int A = 1; }}\n");
    for i in 0..links {
        text += &format!("class K{i} {{ static final int A = K{}.A + 1; }}\n", i + 1);
    }
    std::fs::write(dir.path().join("K.java"), text).unwrap();
    for args in [
        &["--mode=javac", "--jobs=1", "K.java"][..],
        &["--mode=ecj", "--jobs=1", "-21", "-cp", ".", "K.java"],
    ] {
        assert_eq!(merapi(&jdk, dir.path(), args), (Some(0), String::new()));
    }
}

#[test]
fn constants_that_need_too_many_others_are_refused_like_javac() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let links = 35_000;
    let mut text = String::new();
    for i in 0..links {
        text += &format!("class K{i} {{ static final int A = K{}.A + 1; }}\n", i + 1);
    }
    text += &format!("class K{links} {{ static final int A = 1; }}\n");
    std::fs::write(dir.path().join("K.java"), text).unwrap();
    let (code, text) = merapi(&jdk, dir.path(), &["--mode=javac", "--jobs=1", "K.java"]);
    assert_eq!(code, Some(3), "{text}");
    assert!(
        text.ends_with("java.lang.StackOverflowError: a constant needs too many others\n"),
        "{text}"
    );
}

#[test]
fn code_that_is_nested_too_deeply_is_refused_like_javac() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    let classes = 2_000;
    write("Calls.java", &nested(200_000));
    write(
        "Sum.java",
        &format!("class Sum {{ int x = 1{}; }}", " + 1".repeat(200_000)),
    );
    write(
        "Types.java",
        &format!(
            "class Types<T> {{ {}T{} x; }}",
            "Types<".repeat(2_000_000),
            ">".repeat(2_000_000)
        ),
    );
    write(
        "Open.java",
        &format!("class Open {{ int x = {}", "(".repeat(2_000_000)),
    );
    write(
        "Classes.java",
        &format!(
            "class Classes {{ {} {} }}",
            "class D { ".repeat(classes),
            "}".repeat(classes)
        ),
    );
    write("Fine.java", "class Fine { }");
    for name in ["Calls", "Sum", "Types", "Open", "Classes"] {
        let file = format!("{name}.java");
        let reason = format!("java.lang.StackOverflowError: {file} is nested too deeply\n");
        let args = ["--mode=javac", "Fine.java", &file];
        assert_eq!(
            merapi(&jdk, dir.path(), &args),
            (
                Some(3),
                format!(
                    "\n\nThe system is out of resources.\n\
                     Consult the following stack trace for details.\n{reason}"
                )
            )
        );
        let (code, text) = merapi(&jdk, dir.path(), &["--mode=ecj", "-cp", ".", &file]);
        assert_ne!(code, Some(0));
        assert!(
            text.contains(&format!("Internal compiler error: {reason}")),
            "{text}"
        );
    }
    assert!(!dir.path().join("out/Fine.class").exists());
}

#[test]
fn stacks_grow_only_by_small_segments() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut folders = vec![crates];
    let mut found = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && path.components().any(|c| c.as_os_str() == "src")
            {
                let text = std::fs::read_to_string(&path).unwrap();
                let bounded = text.contains("let bytes = depth * 2048 + 1024 * 1024;");
                for line in text.lines().filter(|l| l.contains("stacker::")) {
                    let small = [
                        "stacker::remaining_stack()",
                        "stacker::maybe_grow(128 * 1024, 8 * 1024 * 1024,",
                        "stacker::maybe_grow(RED_ZONE, STACK_SEGMENT,",
                        "stacker::grow(STACK_SEGMENT,",
                    ];
                    let drop = "stacker::maybe_grow(bytes, bytes, move || drop(green))";
                    assert!(
                        small.iter().any(|call| line.contains(call))
                            || bounded && line.contains(drop),
                        "{}: {line}",
                        path.display()
                    );
                    found += 1;
                }
            }
        }
    }
    assert!(found > 5);
}

fn read_at_the_bottom(class: &str, constant: &str, rest: &str, calls: usize) -> String {
    format!(
        "class {class} {{ {class}(int i) {{ }} {class} f() {{ return this; }} \
         Object o() {{ return new {class}({constant}){}; }} {rest} }}\n",
        ".f()".repeat(calls)
    )
}

fn compile_reads_at_the_bottom(calls: usize, runs: &[&[&str]]) {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    let own = "static final int B = 1 + 2;";
    write("Same.java", &read_at_the_bottom("Same", "B", own, calls));
    write("Other.java", &read_at_the_bottom("Other", "K.A", "", calls));
    write("K.java", "class K { static final int A = L.A + 1; }\n");
    write("L.java", "class L { static final int A = 1; }\n");
    for args in runs {
        assert_eq!(
            merapi(&jdk, dir.path(), args),
            (Some(0), String::new()),
            "{args:?}"
        );
    }
}

#[test]
fn constants_read_at_the_bottom_of_deep_code_compile() {
    let runs: [&[&str]; 4] = [
        &["--mode=javac", "--jobs=1", "Same.java"],
        &["--mode=javac", "--jobs=4", "Same.java"],
        &["--mode=javac", "--jobs=1", "Other.java", "K.java", "L.java"],
        &["--mode=javac", "--jobs=4", "L.java", "K.java", "Other.java"],
    ];
    compile_reads_at_the_bottom(5_000, &runs);
}

#[test]
fn constants_read_at_the_bottom_of_deep_code_compile_in_ecj_mode() {
    let runs: [&[&str]; 2] = [
        &[
            "--mode=ecj",
            "--jobs=1",
            "-21",
            "-cp",
            ".",
            "Other.java",
            "K.java",
            "L.java",
        ],
        &[
            "--mode=ecj",
            "--jobs=4",
            "-21",
            "-cp",
            ".",
            "Same.java",
            "L.java",
            "K.java",
            "Other.java",
        ],
    ];
    compile_reads_at_the_bottom(2_900, &runs);
}

#[test]
fn deep_code_reads_deep_constants() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    let deep = format!("0{}", " + 1".repeat(20_000));
    let blocks = 6_000;
    write(
        "Deep.java",
        &format!(
            "class Deep {{ void m() {{ {}int x = M.A;{} }} }}\n",
            "{".repeat(blocks),
            "}".repeat(blocks)
        ),
    );
    write(
        "M.java",
        &format!("class M {{ static final int A = N.A + {deep}; }}\n"),
    );
    write(
        "N.java",
        &format!("class N {{ static final int A = {deep}; }}\n"),
    );
    for mode in ["--mode=javac", "--mode=ecj"] {
        for (jobs, files) in [
            ("--jobs=1", ["Deep.java", "M.java", "N.java"]),
            ("--jobs=4", ["N.java", "M.java", "Deep.java"]),
        ] {
            let mut args = vec![mode, jobs];
            if mode == "--mode=ecj" {
                args.extend(["-21", "-nowarn", "-cp", "."]);
            }
            args.extend(files);
            assert_eq!(
                merapi(&jdk, dir.path(), &args),
                (Some(0), String::new()),
                "{args:?}"
            );
        }
    }
}
