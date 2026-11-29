use std::path::{Path, PathBuf};
use std::process::Command;

fn library_name() -> &'static str {
    if cfg!(windows) {
        "merapi_jni.dll"
    } else if cfg!(target_os = "macos") {
        "libmerapi_jni.dylib"
    } else {
        "libmerapi_jni.so"
    }
}

fn library() -> Option<PathBuf> {
    let name = library_name();
    let exe = std::env::current_exe().ok()?;
    let deps = exe.parent()?;
    [deps.join(name), deps.parent()?.join(name)]
        .into_iter()
        .filter(|p| p.is_file())
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

fn build_library() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("jni");
    let output = Command::new(env!("CARGO"))
        .args(["build", "-p", "merapi-jni", "--lib", "--target-dir"])
        .arg(&dir)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let path = dir.join("debug").join(library_name());
    assert!(path.is_file(), "{} is missing", path.display());
    path
}

fn section<'a>(output: &'a str, label: &str) -> &'a str {
    let start = output.find(&format!("== {label}\n")).expect(label);
    let rest = &output[start..];
    let end = rest[3..].find("== ").map_or(rest.len(), |i| i + 3);
    rest[label.len() + 4..end].trim_end()
}

#[test]
fn merapi_through_javax_tools() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    assert!(
        !merapi_jni::API_JAR.is_empty(),
        "built without merapi-api.jar"
    );
    let library = library().unwrap_or_else(build_library);
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src").join("p");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("Hello.java"),
        "package p;\n\npublic class Hello {\n    public static void main(String[] args) {\n        System.out.println(\"hi\");\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Bad.java"),
        "package p;\n\nclass Bad {\n\tint f() {\n\t\treturn missing;\n\t}\n\n    String g() {\n        return 1;\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Use.java"),
        "package p;\n\nclass Use {\n    q.Dep dep;\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Enc.java"),
        b"package p;\n\nclass Enc {\n    String s = \"\xe9t\xe9\";\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Rem.java"),
        "package p;\n\nclass Rem {\n    Object o = new Integer(1);\n}\n",
    )
    .unwrap();
    let dep = dir.path().join("dep");
    std::fs::create_dir_all(dep.join("q")).unwrap();
    std::fs::write(
        dep.join("q").join("Dep.java"),
        "package q;\npublic class Dep {}\n",
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(dir.path().join("lib"))
        .arg(dep.join("q").join("Dep.java"))
        .status()
        .unwrap();
    assert!(status.success());
    let check = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ToolsCheck.java");
    let classes = dir.path().join("check");
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&classes)
        .arg(&check)
        .status()
        .unwrap();
    assert!(status.success());
    let separator = if cfg!(windows) { ";" } else { ":" };
    let output = Command::new(jdk.java())
        .arg("-cp")
        .arg(format!(
            "{}{separator}{}",
            merapi_jni::API_JAR,
            classes.display()
        ))
        .arg(format!("-Dmerapi.library={}", library.display()))
        .arg("ToolsCheck")
        .arg(dir.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.starts_with("tool true\n"), "{stdout}");
    let merapi = section(&stdout, "merapi");
    let javac = section(&stdout, "javac").replace("java.lang.String", "String");
    assert_eq!(merapi, javac, "{stdout}");
    assert!(merapi.contains("hello true true"));
    assert!(merapi.contains("memory true true"));
    assert!(merapi.contains("bogus rejected"));
    assert!(!merapi.contains("bogus accepted by getTask"));
    assert!(merapi.contains("use true"));
    assert!(merapi.contains("enc true"));
    assert!(merapi.contains(" Rem.java "), "{merapi}");
    assert!(
        merapi.contains("MANDATORY_WARNING Rem.java 4:16"),
        "{merapi}"
    );
    assert!(merapi.contains("argfile proc 0"), "{merapi}");
    assert!(merapi.contains("ERROR Bad.java 5:24 @44"), "{merapi}");
}
