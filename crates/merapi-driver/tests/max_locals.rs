use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use merapi_classfile::ClassFile;
use merapi_testkit::jdk;

fn max_locals(bytes: &[u8]) -> BTreeMap<(String, String, String), u16> {
    let cf = ClassFile::parse(bytes).unwrap();
    let cp = &cf.constant_pool;
    let class = cf.name().unwrap().to_string();
    let mut out = BTreeMap::new();
    for m in cf.methods.iter() {
        if let Some(code) = m.code(cp).unwrap() {
            out.insert(
                (
                    class.clone(),
                    m.name(cp).unwrap().to_string(),
                    m.descriptor(cp).unwrap().to_string(),
                ),
                code.max_locals,
            );
        }
    }
    out
}

fn collect(dir: &Path, out: &mut BTreeMap<(String, String, String), u16>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "class") {
            out.extend(max_locals(&fs::read(path).unwrap()));
        }
    }
}

fn compile(dir: &Path, out: &Path) -> BTreeMap<(String, String, String), u16> {
    let mut classes = BTreeMap::new();
    collect(out, &mut classes);
    assert!(
        !classes.is_empty(),
        "no classes produced in {}",
        dir.display()
    );
    classes
}

#[test]
fn max_locals_matches_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = root.join("tests/fixtures/basic/max-locals-parity/src/Main.java");
    let work = tempfile::tempdir().unwrap();
    let javac_out = work.path().join("javac");
    let merapi_out = work.path().join("merapi");
    fs::create_dir_all(&javac_out).unwrap();
    fs::create_dir_all(&merapi_out).unwrap();
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&javac_out)
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());
    let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .arg("--mode=javac")
        .arg("-d")
        .arg(&merapi_out)
        .arg(&source)
        .env("JAVA_HOME", &jdk.home)
        .status()
        .unwrap();
    assert!(status.success());
    let expected = compile(&javac_out, &javac_out);
    let actual = compile(&merapi_out, &merapi_out);
    assert_eq!(actual, expected);
    let key = |class: &str, method: &str, desc: &str| {
        (class.to_string(), method.to_string(), desc.to_string())
    };
    assert_eq!(actual[&key("Main", "unusedLocal", "()V")], 2);
    assert_eq!(actual[&key("Main", "unusedLocalStatic", "()V")], 1);
    assert_eq!(actual[&key("Main", "unusedWideLocal", "()V")], 5);
    assert_eq!(actual[&key("Main", "unusedWideParams", "(JD)V")], 5);
    assert_eq!(
        actual[&key("Main$InnerWithoutOuter", "<init>", "(LMain;)V")],
        2
    );
    assert_eq!(
        actual[&key("Main$InnerConstructors", "<init>", "(LMain;)V")],
        2
    );
    assert_eq!(
        actual[&key("Main$InnerConstructors", "<init>", "(LMain;JD)V")],
        6
    );
    assert_eq!(
        actual[&key("Main$InnerConstructors", "unusedWide", "(JD)V")],
        5
    );
}
