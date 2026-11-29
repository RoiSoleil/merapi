use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Jdk;

pub const PLACEHOLDER: &str = "{processors}";

static SHARED: std::sync::OnceLock<Option<(tempfile::TempDir, PathBuf)>> =
    std::sync::OnceLock::new();

pub fn shared() -> Option<PathBuf> {
    SHARED
        .get_or_init(|| {
            let jdk = crate::jdk::latest().filter(|j| j.feature >= 21)?;
            let dir = tempfile::tempdir().ok()?;
            let classes = build(&jdk, dir.path());
            Some((dir, classes))
        })
        .as_ref()
        .map(|(_, classes)| classes.clone())
}

pub fn expand(options: &[String]) -> Vec<String> {
    options
        .iter()
        .map(|o| {
            if o.contains(PLACEHOLDER) {
                let dir = shared().expect("a JDK 21+ to build the test processors");
                o.replace(PLACEHOLDER, &dir.display().to_string())
            } else {
                o.clone()
            }
        })
        .collect()
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/processors")
}

fn collect(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, ext, out);
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
}

fn copy_tree(from: &Path, to: &Path) {
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    std::fs::create_dir_all(to).unwrap();
    for entry in entries.flatten() {
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

pub fn build(jdk: &Jdk, out: &Path) -> PathBuf {
    let classes = out.join("processor-classes");
    let mut sources = Vec::new();
    collect(&root().join("src"), "java", &mut sources);
    let status = Command::new(jdk.javac())
        .args([
            "-source",
            "21",
            "-target",
            "21",
            "-Xlint:-options",
            "-proc:none",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.code=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.comp=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.processing=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.tree=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.util=ALL-UNNAMED",
            "-d",
        ])
        .arg(&classes)
        .args(&sources)
        .status()
        .expect("javac");
    assert!(status.success(), "cannot build the test processors");
    copy_tree(&root().join("resources"), &classes);
    classes
}
