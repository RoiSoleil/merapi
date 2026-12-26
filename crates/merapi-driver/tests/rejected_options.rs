use std::process::Command;

use merapi_testkit::jdk;

fn run(mode: &str, args: &[&str]) -> Option<(Option<i32>, String)> {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return None;
    };
    let work = tempfile::tempdir().unwrap();
    let write = |name: &str, bytes: &[u8]| std::fs::write(work.path().join(name), bytes).unwrap();
    write("A.java", b"class A {\n}\n");
    write("Bad.java", b"class Bad {\n    int x = \"\";\n}\n");
    write("L.java", b"class L {\n    String s = \"\xe9\";\n}\n");
    write("file", b"x");
    write("args", b"-J -d out A.java");
    write("memory", b"-J-Xmx300m\n-d out A.java");
    write("Bom.java", b"\xef\xbb\xbfclass Bom {\n}\n");
    write(
        "BadBom.java",
        b"\xef\xbb\xbfclass BadBom { int x = \"\"; }\n",
    );
    write("bom-args", b"\xef\xbb\xbf-d out\nBom.java");
    write("Mac.java", b"class Mac {\n    char c = '\x8e';\n}\n");
    write("Dos.java", b"class Dos {\n    char c = '\x82';\n}\n");
    write(
        "Jis.java",
        b"class Jis {\n    char c = '\x1b$B$\"\x1b(B';\n}\n",
    );
    let wide = "class Wide {\n    char c = '\u{e9}';\n}\n";
    let big: Vec<u8> = wide
        .chars()
        .flat_map(|c| u32::from(c).to_be_bytes())
        .collect();
    write("Wide.java", &big);
    let marked: Vec<u8> = "\u{feff}class Marked {}\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    write("Marked.java", &marked);
    write(
        "Kana.java",
        b"class Kana {\n    char c = '\x81\x60';\n    char d = '\x87\x40';\n}\n",
    );
    let services = "META-INF/services/javax.annotation.processing.Processor";
    std::fs::create_dir_all(work.path().join("svc/META-INF/services")).unwrap();
    write(&format!("svc/{services}"), b"p.Missing\n");
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(work.path())
        .env("JAVA_HOME", &jdk.home)
        .arg(format!("--mode={mode}"))
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
    Some((output.status.code(), text))
}

#[test]
fn javac_rejects_the_values_of_options() {
    let cases: &[(&[&str], &str)] = &[
        (&["-d", "file"], "error: not a directory: file"),
        (&["-s", "file"], "error: not a directory: file"),
        (&["-h", "file"], "error: not a directory: file"),
        (
            &["-p", "file"],
            "error: illegal argument for --module-path: file",
        ),
        (
            &["--upgrade-module-path", "file"],
            "error: illegal argument for --upgrade-module-path: file",
        ),
        (
            &["--add-modules", "ALL-DEFAULT"],
            "error: bad name in value for --add-modules option: 'ALL-DEFAULT'",
        ),
        (
            &["--limit-modules", "java.base,a!"],
            "error: bad name in value for --limit-modules option: 'a!'",
        ),
        (
            &["-profile", "compact9"],
            "error: invalid profile: compact9",
        ),
        (
            &["-profile", "compact1", "--release", "11"],
            "error: option -profile not allowed with target 11",
        ),
        (
            &["-Djava.ext.dirs=x", "-source", "11"],
            "error: option -extdirs not allowed with target",
        ),
        (
            &["-Djava.endorsed.dirs=x", "--release", "11"],
            "error: option -endorseddirs cannot be used together with --release",
        ),
        (&["-Xdoclint:foo"], "error: invalid flag: -Xdoclint:foo"),
        (
            &["-Xdoclint/package:1x"],
            "error: invalid flag: -Xdoclint/package:1x",
        ),
    ];
    for (args, expected) in cases {
        let mut all = args.to_vec();
        all.push("A.java");
        let Some((code, text)) = run("javac", &all) else {
            return;
        };
        assert_eq!(code, Some(2), "{args:?}\n{text}");
        assert!(text.contains(expected), "{args:?}\n{text}");
    }
}

#[test]
fn javac_accepts_the_values_of_options() {
    let cases: &[&[&str]] = &[
        &["-d", "missing"],
        &["-p", "missing"],
        &["-profile", "compact1", "--release", "8"],
        &["-Xdoclint:all,-html/public,none"],
        &["-Xdoclint/package:-a.b,c.*"],
        &["-Akey", "-cp", "svc"],
    ];
    let implicit = jdk::latest().is_some_and(|jdk| jdk.feature < 23);
    for args in cases {
        if implicit && args.contains(&"-Akey") {
            continue;
        }
        let mut all = args.to_vec();
        all.push("A.java");
        let Some((code, text)) = run("javac", &all) else {
            return;
        };
        assert_eq!(code, Some(0), "{args:?}\n{text}");
    }
}

#[test]
fn a_lone_launcher_option_is_refused_like_the_java_launcher() {
    let Some((code, text)) = run("javac", &["-J", "A.java"]) else {
        return;
    };
    assert_eq!(code, Some(1));
    assert_eq!(
        text,
        "Error: The -J option should not be followed by a space.\n"
    );
}

#[test]
fn ecj_rejects_the_values_of_options() {
    let cases: &[(&[&str], &str)] = &[
        (&["-s", "file", "A.java"], "is not a directory"),
        (
            &["-log", "missing/log", "A.java"],
            "cannot open .log file: missing/log",
        ),
        (
            &["-classNames", "p.Missing", "A.java"],
            "invalid class name: p.Missing",
        ),
        (
            &["-21", "-classNames", "zz/p.A", "A.java"],
            "invalid module name: zz",
        ),
        (
            &["--patch-module", "a=x", "--patch-module", "b=x", "A.java"],
            "location x is specified more than once in --patch-module",
        ),
        (
            &["A.java", "L.java", "A.java"],
            "File A.java is specified more than once",
        ),
        (
            &["-proc:only", "A.java", "A.java"],
            "File A.java is specified more than once",
        ),
        (&["A.java", "./A.java"], "The type A is already defined"),
        (
            &["-proc:only", "-classNames", "p.Missing", "A.java"],
            "invalid class name: p.Missing",
        ),
    ];
    for (args, expected) in cases {
        let Some((code, text)) = run("ecj", args) else {
            return;
        };
        assert!(matches!(code, Some(255 | -1)), "{args:?} {code:?}\n{text}");
        assert!(text.contains(expected), "{args:?}\n{text}");
    }
}

#[test]
fn ecj_succeeds_without_compiling() {
    let cases: &[&[&str]] = &[
        &["-proc:only", "Bad.java"],
        &["-proc:only", "-classNames", "java.lang.String", "Bad.java"],
        &["-noExit", "Bad.java"],
        &["-s", "file", "-proc:none", "A.java"],
        &["-classNames", "p.Missing", "-proc:none", "A.java"],
    ];
    for args in cases {
        let Some((code, text)) = run("ecj", args) else {
            return;
        };
        assert_eq!(code, Some(0), "{args:?}\n{text}");
    }
}

#[test]
fn ecj_replaces_the_malformed_bytes_of_a_source() {
    let cases: &[&[&str]] = &[
        &["L.java"],
        &["-encoding", "UTF-8", "L.java"],
        &["L.java[ISO-8859-1]", "A.java"],
    ];
    for args in cases {
        let Some((code, text)) = run("ecj", args) else {
            return;
        };
        assert_eq!(code, Some(0), "{args:?}\n{text}");
        assert!(!text.contains("ERROR"), "{args:?}\n{text}");
    }
}

#[test]
fn launcher_options_are_not_read_in_an_argument_file() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    for (file, flag) in [("@args", "-J"), ("@memory", "-J-Xmx300m")] {
        let (code, text) = run("javac", &[file]).unwrap();
        if jdk.feature < 18 {
            assert_eq!((code, text.as_str()), (Some(0), ""), "{file}");
        } else {
            assert_eq!(code, Some(2), "{file}\n{text}");
            assert!(
                text.starts_with(&format!("error: invalid flag: {flag}\n")),
                "{text}"
            );
        }
    }
    let (code, text) = run("javac", &["-J-Xmx300m", "A.java"]).unwrap();
    assert_eq!((code, text.as_str()), (Some(0), ""));
}

#[test]
fn ecj_skips_the_utf8_byte_order_mark() {
    for args in [&["Bom.java"][..], &["@bom-args"], &["Bom.java[UTF-8]"]] {
        let Some((code, text)) = run("ecj", args) else {
            return;
        };
        assert_eq!(code, Some(0), "{args:?}\n{text}");
    }
    let (_, text) = run("ecj", &["BadBom.java"]).unwrap();
    assert!(
        text.contains("\tclass BadBom { int x = \"\"; }\n\t                       ^^\n"),
        "{text}"
    );
    let (code, _) = run("ecj", &["-encoding", "ISO-8859-1", "Bom.java"]).unwrap();
    assert!(matches!(code, Some(255 | -1)), "{code:?}");
    let (code, text) = run("javac", &["Bom.java"]).unwrap();
    assert_eq!(code, Some(1));
    assert!(text.contains("illegal character: '\\ufeff'"), "{text}");
}

#[test]
fn reads_the_charsets_of_java() {
    for (charset, file) in [
        ("x-UTF-16LE-BOM", "Marked.java"),
        ("UTF-32", "Wide.java"),
        ("IBM850", "Dos.java"),
        ("x-MacRoman", "Mac.java"),
        ("ISO-2022-JP", "Jis.java"),
    ] {
        for mode in ["ecj", "javac"] {
            let Some((code, text)) = run(mode, &["-encoding", charset, file]) else {
                return;
            };
            assert_eq!(code, Some(0), "{mode} {charset}\n{text}");
        }
    }
}

#[test]
fn ecj_finds_a_cycle_through_added_reads() {
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("module-info.java");
    std::fs::write(&source, "module a { requires java.sql; }\n").unwrap();
    let source = source.to_str().unwrap();
    let Some((code, text)) = run("ecj", &["-21", "--add-reads", "java.sql=a", source]) else {
        return;
    };
    assert!(matches!(code, Some(255 | -1)), "{code:?}\n{text}");
    assert!(
        text.contains("Cycle exists in module dependencies"),
        "{text}"
    );
}

#[test]
fn reads_the_other_charsets_of_java() {
    let cases = [
        ("windows-31j", "Kana.java"),
        ("MS932", "Kana.java"),
        ("Cp437", "Dos.java"),
        ("windows-1256", "Dos.java"),
    ];
    for (charset, file) in cases {
        for mode in ["ecj", "javac"] {
            let Some((code, text)) = run(mode, &["-encoding", charset, file]) else {
                return;
            };
            assert_eq!(code, Some(0), "{mode} {charset}\n{text}");
        }
    }
    let (code, text) = run("javac", &["-encoding", "windows-1255", "L.java"]).unwrap();
    assert_eq!(code, Some(0), "{text}");
    let (code, _) = run("javac", &["-encoding", "Foo", "A.java"]).unwrap();
    assert_ne!(code, Some(0));
}
