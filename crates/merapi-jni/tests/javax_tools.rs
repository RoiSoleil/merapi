use std::path::{Path, PathBuf};
use std::process::Command;

fn library() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "merapi_jni.dll"
    } else if cfg!(target_os = "macos") {
        "libmerapi_jni.dylib"
    } else {
        "libmerapi_jni.so"
    };
    let exe = std::env::current_exe().ok()?;
    let deps = exe.parent()?;
    [deps.parent()?.join(name), deps.join(name)]
        .into_iter()
        .find(|p| p.is_file())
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
    let library = library().expect("the merapi_jni library next to the test binary");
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
    assert!(merapi.contains("ERROR Bad.java 5:24 @44"), "{merapi}");
}
