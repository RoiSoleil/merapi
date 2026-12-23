use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn java_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            java_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "java") {
            out.push(path);
        }
    }
}

fn class_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            class_files(root, &path, out);
        } else if path.extension().is_some_and(|e| e == "class") {
            let relative = path.strip_prefix(root).unwrap().with_extension("");
            let name = relative
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(".");
            out.push((name, path));
        }
    }
}

fn javac() -> PathBuf {
    let exe = if cfg!(windows) { "javac.exe" } else { "javac" };
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        let candidate = PathBuf::from(home).join("bin").join(exe);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(exe)
}

fn compile(sources: &Path, classes: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    java_files(sources, &mut files);
    files.sort();
    let _ = std::fs::remove_dir_all(classes);
    std::fs::create_dir_all(classes).map_err(|e| e.to_string())?;
    let output = Command::new(javac())
        .args([
            "-source",
            "21",
            "-target",
            "21",
            "-Xlint:-options",
            "-nowarn",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.api=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.code=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.main=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.model=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.file=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.jvm=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.parser=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.processing=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.tree=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.util=ALL-UNNAMED",
            "-encoding",
            "UTF-8",
            "-d",
        ])
        .arg(classes)
        .args(&files)
        .output()
        .map_err(|e| format!("cannot run javac: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    Ok(())
}

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let sources = manifest.join("../../java/merapi-bridge/src");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let classes = out.join("bridge-classes");
    println!("cargo:rerun-if-changed={}", sources.display());
    println!("cargo:rerun-if-env-changed=JAVA_HOME");
    println!("cargo:rerun-if-env-changed=PATH");
    println!("cargo:rerun-if-env-changed=MERAPI_SKIP_JAVA_BRIDGE");
    let mut found = Vec::new();
    match compile(&sources, &classes) {
        Ok(()) => class_files(&classes, &classes, &mut found),
        Err(e) => {
            let first = e.lines().next().unwrap_or_default().to_string();
            if std::env::var_os("MERAPI_SKIP_JAVA_BRIDGE").is_none() {
                panic!(
                    "the Java bridge needs a JDK 21+ javac (JAVA_HOME or PATH), \
                     or set MERAPI_SKIP_JAVA_BRIDGE=1 to build without it: {e}"
                );
            }
            println!("cargo:warning=the Java bridge was not built: {first}");
        }
    }
    found.sort();
    let mut code = String::from("pub static CLASSES: &[(&str, &[u8])] = &[\n");
    for (name, path) in &found {
        let _ = writeln!(
            code,
            "    ({name:?}, include_bytes!({:?})),",
            path.display().to_string()
        );
    }
    code.push_str("];\n");
    std::fs::write(out.join("bridge_classes.rs"), code).unwrap();
}
