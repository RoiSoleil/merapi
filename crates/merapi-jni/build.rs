use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn files(dir: &Path, ext: Option<&str>, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, ext, out);
        } else if ext.is_none_or(|e| path.extension().is_some_and(|x| x == e)) {
            out.push(path);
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
    let mut java = Vec::new();
    files(sources, Some("java"), &mut java);
    java.sort();
    let _ = std::fs::remove_dir_all(classes);
    std::fs::create_dir_all(classes).map_err(|e| e.to_string())?;
    let output = Command::new(javac())
        .args(["--release", "21", "-nowarn", "-encoding", "UTF-8", "-d"])
        .arg(classes)
        .args(&java)
        .output()
        .map_err(|e| format!("cannot run javac: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    Ok(())
}

fn jar(roots: &[&Path], target: &Path) -> std::io::Result<()> {
    let file = std::fs::File::create(target)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    zip.start_file("META-INF/MANIFEST.MF", options)?;
    zip.write_all(b"Manifest-Version: 1.0\r\nCreated-By: merapi\r\n\r\n")?;
    let mut entries = Vec::new();
    for root in roots {
        let mut found = Vec::new();
        files(root, None, &mut found);
        for path in found {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            entries.push((name, path));
        }
    }
    entries.sort();
    for (name, path) in entries {
        zip.start_file(name, options)?;
        zip.write_all(&std::fs::read(path)?)?;
    }
    zip.finish()?;
    Ok(())
}

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let api = manifest.join("../../java/merapi-api");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", api.display());
    println!("cargo:rerun-if-env-changed=JAVA_HOME");
    println!("cargo:rerun-if-env-changed=PATH");
    println!("cargo:rerun-if-env-changed=MERAPI_SKIP_JAVA_BRIDGE");
    let classes = out.join("api-classes");
    let target = out.join("merapi-api.jar");
    match compile(&api.join("src"), &classes) {
        Ok(()) => {
            jar(&[&classes, &api.join("resources")], &target).unwrap();
            println!("cargo:rustc-env=MERAPI_API_JAR={}", target.display());
        }
        Err(e) => {
            if std::env::var_os("MERAPI_SKIP_JAVA_BRIDGE").is_none() {
                panic!(
                    "merapi-api.jar needs a JDK 21+ javac (JAVA_HOME or PATH), \
                     or set MERAPI_SKIP_JAVA_BRIDGE=1 to build without it: {e}"
                );
            }
            println!("cargo:rustc-env=MERAPI_API_JAR=");
        }
    }
}
