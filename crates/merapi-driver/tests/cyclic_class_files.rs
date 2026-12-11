use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn cycle_through_a_class_file_matches_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    write(root, "old/p/A.java", "package p;\npublic class A {}\n");
    write(
        root,
        "old/q/B.java",
        "package q;\npublic class B extends p.A {}\n",
    );
    let status = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-d", "lib", "old/p/A.java", "old/q/B.java"])
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::remove_file(root.join("lib/p/A.class")).unwrap();
    write(
        root,
        "src/p/A.java",
        "package p;\npublic class A extends q.B {}\n",
    );
    let run = |command: &mut Command, out: &str| {
        command
            .current_dir(root)
            .args(["-d", out, "-cp", "lib", "src/p/A.java"])
            .output()
            .unwrap()
    };
    let expected = run(&mut Command::new(jdk.javac()), "javac-out");
    let actual = run(
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .arg("--mode=javac")
            .env("JAVA_HOME", &jdk.home),
        "merapi-out",
    );
    assert_eq!(expected.status.code(), actual.status.code());
    assert_eq!(
        String::from_utf8_lossy(&expected.stderr),
        String::from_utf8_lossy(&actual.stderr)
    );
}

fn forged_class(this: &str, sup: &str) -> Vec<u8> {
    fn u2(v: u16) -> [u8; 2] {
        v.to_be_bytes()
    }
    fn utf8(s: &str) -> Vec<u8> {
        let mut entry = vec![1u8];
        entry.extend(u2(s.len() as u16));
        entry.extend(s.as_bytes());
        entry
    }
    fn class_entry(index: u16) -> Vec<u8> {
        let mut e = vec![7u8];
        e.extend(u2(index));
        e
    }
    let entries: Vec<Vec<u8>> = vec![
        utf8(this),
        class_entry(1),
        utf8(sup),
        class_entry(3),
        utf8("<init>"),
        utf8("()V"),
        {
            let mut e = vec![12u8];
            e.extend(u2(5));
            e.extend(u2(6));
            e
        },
        {
            let mut e = vec![10u8];
            e.extend(u2(4));
            e.extend(u2(7));
            e
        },
        utf8("Code"),
    ];
    let mut out: Vec<u8> = vec![0xca, 0xfe, 0xba, 0xbe];
    out.extend(u2(0));
    out.extend(u2(65));
    out.extend(u2(entries.len() as u16 + 1));
    for entry in &entries {
        out.extend(entry);
    }
    out.extend(u2(0x0021));
    out.extend(u2(2));
    out.extend(u2(4));
    out.extend(u2(0));
    out.extend(u2(0));
    let code: [u8; 5] = [0x2a, 0xb7, 0, 8, 0xb1];
    let mut code_attr: Vec<u8> = Vec::new();
    code_attr.extend(u2(9));
    code_attr.extend(((2 + 2 + 4 + code.len() + 2 + 2) as u32).to_be_bytes());
    code_attr.extend(u2(1));
    code_attr.extend(u2(1));
    code_attr.extend((code.len() as u32).to_be_bytes());
    code_attr.extend(code);
    code_attr.extend(u2(0));
    code_attr.extend(u2(0));
    let mut meth: Vec<u8> = Vec::new();
    meth.extend(u2(1));
    meth.extend(u2(5));
    meth.extend(u2(6));
    meth.extend(u2(1));
    meth.extend(code_attr);
    out.extend(u2(1));
    out.extend(meth);
    out.extend(u2(0));
    out
}

#[test]
fn kind_diagnostic_skips_cyclic_class_file_supertype() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::write(root.join("lib/BinA.class"), forged_class("BinA", "BinB")).unwrap();
    std::fs::write(root.join("lib/BinB.class"), forged_class("BinB", "BinA")).unwrap();
    let run = |command: &mut Command, out: &str| {
        command
            .current_dir(root)
            .args(["-d", out, "-cp", "lib", "T.java"])
            .output()
            .unwrap()
    };
    for source in [
        "class X extends BinA {} class D implements BinA {}\n",
        "class D implements BinA {}\n",
    ] {
        write(root, "T.java", source);
        let expected = run(&mut Command::new(jdk.javac()), "javac-out");
        let actual = run(
            Command::new(env!("CARGO_BIN_EXE_merapi"))
                .arg("--mode=javac")
                .env("JAVA_HOME", &jdk.home),
            "merapi-out",
        );
        assert_eq!(expected.status.code(), actual.status.code(), "{source}");
        assert_eq!(
            String::from_utf8_lossy(&expected.stderr),
            String::from_utf8_lossy(&actual.stderr),
            "{source}"
        );
    }
}
