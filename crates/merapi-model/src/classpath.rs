use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use rustc_hash::{FxHashMap, FxHashSet};
use zip::ZipArchive;

use crate::error::{Error, Result};

pub(crate) enum Entry {
    Directory(PathBuf),
    Jar(Jar),
}

pub(crate) struct Jar {
    path: PathBuf,
    archive: Mutex<ZipArchive<File>>,
    packages: FxHashMap<Box<str>, Vec<Box<str>>>,
    entries: FxHashSet<Box<str>>,
    versioned: FxHashMap<Box<str>, Box<str>>,
}

const VERSIONS: &str = "META-INF/versions/";

fn multi_release(archive: &mut ZipArchive<File>) -> bool {
    let Ok(mut file) = archive.by_name("META-INF/MANIFEST.MF") else {
        return false;
    };
    let mut text = String::new();
    if file.read_to_string(&mut text).is_err() {
        return false;
    }
    main_attribute(&text, "Multi-Release").is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
}

const MAX_PREALLOCATION: u64 = 1 << 20;

fn split(internal: &str) -> (&str, &str) {
    match internal.rfind('/') {
        Some(slash) => (&internal[..slash], &internal[slash + 1..]),
        None => ("", internal),
    }
}

fn is_listed_class(base: &str) -> bool {
    base != "module-info" && base != "package-info" && !base.is_empty()
}

impl Jar {
    pub(crate) fn automatic_module_name(&self) -> Option<String> {
        let mut archive = self.archive.lock();
        let mut file = archive.by_name("META-INF/MANIFEST.MF").ok()?;
        let mut text = String::new();
        file.read_to_string(&mut text).ok()?;
        main_attribute(&text, "Automatic-Module-Name")
    }
}

pub(crate) fn main_attribute(manifest: &str, name: &str) -> Option<String> {
    let mut current: Option<(String, String)> = None;
    let mut found = None;
    let mut finish = |entry: Option<(String, String)>| {
        if let Some((key, value)) = entry
            && found.is_none()
            && key.eq_ignore_ascii_case(name)
        {
            found = Some(value);
        }
    };
    for line in manifest.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            break;
        }
        if let Some(rest) = line.strip_prefix(' ') {
            if let Some((_, value)) = current.as_mut() {
                value.push_str(rest);
            }
            continue;
        }
        finish(current.take());
        current = line
            .split_once(": ")
            .map(|(k, v)| (k.to_string(), v.to_string()));
    }
    finish(current);
    found
}

impl Entry {
    pub(crate) fn open(path: &Path, release: Option<u32>) -> Result<Option<Entry>> {
        if path.is_dir() {
            return Ok(Some(Entry::Directory(path.to_path_buf())));
        }
        if !path.is_file() {
            return Ok(None);
        }
        let file = File::open(path).map_err(|e| Error::io(format!("{}: {e}", path.display())))?;
        let mut archive =
            ZipArchive::new(file).map_err(|e| Error::io(format!("{}: {e}", path.display())))?;
        let mut packages: FxHashMap<Box<str>, Vec<Box<str>>> = FxHashMap::default();
        let mut entries: FxHashSet<Box<str>> = FxHashSet::default();
        let mut versioned: FxHashMap<Box<str>, (u32, Box<str>)> = FxHashMap::default();
        let versions = release.filter(|&r| {
            r >= 9
                && archive.file_names().any(|n| n.starts_with(VERSIONS))
                && multi_release(&mut archive)
        });
        let names: Vec<String> = archive.file_names().map(str::to_string).collect();
        for name in &names {
            let Some(mut internal) = name.strip_suffix(".class") else {
                continue;
            };
            if let Some(rest) = internal.strip_prefix(VERSIONS) {
                let Some(max) = versions else {
                    continue;
                };
                let Some((version, inner)) = rest.split_once('/') else {
                    continue;
                };
                let Ok(version) = version.parse::<u32>() else {
                    continue;
                };
                if version < 9 || version > max {
                    continue;
                }
                if versioned.get(inner).is_none_or(|(v, _)| *v < version) {
                    versioned.insert(inner.into(), (version, name.as_str().into()));
                }
                internal = inner;
            } else if internal.starts_with("META-INF/") {
                continue;
            }
            if !entries.insert(internal.into()) {
                continue;
            }
            let (package, base) = split(internal);
            if !is_listed_class(base) {
                continue;
            }
            packages
                .entry(package.into())
                .or_default()
                .push(internal.into());
        }
        for classes in packages.values_mut() {
            classes.sort();
        }
        Ok(Some(Entry::Jar(Jar {
            path: path.to_path_buf(),
            archive: Mutex::new(archive),
            packages,
            entries,
            versioned: versioned.into_iter().map(|(k, (_, v))| (k, v)).collect(),
        })))
    }

    pub(crate) fn packages(&self) -> Vec<String> {
        match self {
            Entry::Directory(root) => {
                let mut out = Vec::new();
                collect_packages(root, root, "class", &mut out);
                out
            }
            Entry::Jar(jar) => {
                let mut out: Vec<String> = jar
                    .entries
                    .iter()
                    .filter(|e| !e.starts_with("META-INF/"))
                    .filter(|e| split(e).1 != "module-info")
                    .map(|e| split(e).0.to_string())
                    .filter(|p| !p.is_empty())
                    .collect();
                out.sort();
                out.dedup();
                out
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        match self {
            Entry::Directory(path) => path,
            Entry::Jar(jar) => &jar.path,
        }
    }

    pub(crate) fn classes(&self, package: &str) -> Vec<String> {
        match self {
            Entry::Directory(root) => {
                let dir = if package.is_empty() {
                    root.clone()
                } else {
                    root.join(package)
                };
                let Ok(entries) = std::fs::read_dir(dir) else {
                    return Vec::new();
                };
                let mut out: Vec<String> = entries
                    .flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                    .filter_map(|e| {
                        let name = e.file_name().into_string().ok()?;
                        let base = name.strip_suffix(".class")?;
                        if !is_listed_class(base) {
                            return None;
                        }
                        Some(if package.is_empty() {
                            base.to_string()
                        } else {
                            format!("{package}/{base}")
                        })
                    })
                    .collect();
                out.sort();
                out
            }
            Entry::Jar(jar) => jar
                .packages
                .get(package)
                .map(|c| c.iter().map(|n| n.to_string()).collect())
                .unwrap_or_default(),
        }
    }

    pub(crate) fn contains(&self, internal: &str) -> bool {
        match self {
            Entry::Directory(root) => class_path(root, internal).is_file(),
            Entry::Jar(jar) => jar.entries.contains(internal),
        }
    }

    pub(crate) fn read(&self, internal: &str) -> Result<Option<Vec<u8>>> {
        match self {
            Entry::Directory(root) => {
                let path = class_path(root, internal);
                match std::fs::read(&path) {
                    Ok(bytes) => Ok(Some(bytes)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(Error::io(format!("{}: {e}", path.display()))),
                }
            }
            Entry::Jar(jar) => {
                let name = match jar.versioned.get(internal) {
                    Some(entry) => entry.to_string(),
                    None => format!("{internal}.class"),
                };
                let mut archive = jar.archive.lock();
                let mut file = match archive.by_name(&name) {
                    Ok(file) => file,
                    Err(zip::result::ZipError::FileNotFound) => return Ok(None),
                    Err(e) => return Err(Error::io(format!("{}: {e}", jar.path.display()))),
                };
                let expected = file.size();
                let mut bytes = Vec::with_capacity(expected.min(MAX_PREALLOCATION) as usize);
                file.read_to_end(&mut bytes)
                    .map_err(|e| Error::io(format!("{}({name}): {e}", jar.path.display())))?;
                if bytes.len() as u64 != expected {
                    return Err(Error::io(format!(
                        "{}({name}): size mismatch, expected {expected} bytes, read {}",
                        jar.path.display(),
                        bytes.len()
                    )));
                }
                Ok(Some(bytes))
            }
        }
    }
}

pub(crate) fn collect_packages(root: &Path, dir: &Path, extension: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut has_file = false;
    let mut children = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_dir() => children.push(path),
            Ok(t)
                if t.is_file()
                    && path.extension().is_some_and(|e| e == extension)
                    && path.file_stem().is_some_and(|s| s != "module-info") =>
            {
                has_file = true;
            }
            _ => {}
        }
    }
    if has_file
        && dir != root
        && let Ok(relative) = dir.strip_prefix(root)
    {
        let parts: Vec<String> = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        out.push(parts.join("/"));
    }
    children.sort();
    for child in children {
        collect_packages(root, &child, extension, out);
    }
}

pub(crate) fn source_classes(root: &Path, package: &str) -> Vec<String> {
    let dir = if package.is_empty() {
        root.to_path_buf()
    } else {
        root.join(package)
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let base = name.strip_suffix(".java")?;
            if !is_listed_class(base) {
                return None;
            }
            Some(if package.is_empty() {
                base.to_string()
            } else {
                format!("{package}/{base}")
            })
        })
        .collect();
    out.sort();
    out
}

fn class_path(root: &Path, internal: &str) -> PathBuf {
    root.join(format!("{internal}.class"))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::Entry;

    fn jar(dir: &std::path::Path, manifest: &str) -> std::path::PathBuf {
        let path = dir.join("mr.jar");
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in [
            ("META-INF/MANIFEST.MF", manifest.as_bytes()),
            ("p/A.class", b"base".as_slice()),
            ("META-INF/versions/11/p/A.class", b"v11".as_slice()),
            ("META-INF/versions/17/p/A.class", b"v17".as_slice()),
            ("META-INF/versions/17/p/B.class", b"b17".as_slice()),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    fn read(path: &std::path::Path, release: Option<u32>, name: &str) -> Option<Vec<u8>> {
        Entry::open(path, release)
            .unwrap()
            .unwrap()
            .read(name)
            .unwrap()
    }

    #[test]
    fn manifest_main_attributes() {
        let text = "Manifest-Version: 1.0\r\nAutomatic-Module-Name: foo.li\r\n b.x\r\n\r\nName: p/\r\nMulti-Release: true\r\n";
        assert_eq!(
            super::main_attribute(text, "Automatic-Module-Name").as_deref(),
            Some("foo.lib.x")
        );
        assert_eq!(super::main_attribute(text, "Multi-Release"), None);
        assert!(crate::modules::is_module_name("foo.lib.x"));
        assert!(!crate::modules::is_module_name("1bad"));
        assert!(!crate::modules::is_module_name("a.class"));
    }

    #[test]
    fn multi_release_jars_follow_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let path = jar(
            dir.path(),
            "Manifest-Version: 1.0\r\nMulti-Release: true\r\n\r\n",
        );
        assert_eq!(
            read(&path, None, "p/A").as_deref(),
            Some(b"base".as_slice())
        );
        assert_eq!(
            read(&path, Some(8), "p/A").as_deref(),
            Some(b"base".as_slice())
        );
        assert_eq!(
            read(&path, Some(11), "p/A").as_deref(),
            Some(b"v11".as_slice())
        );
        assert_eq!(
            read(&path, Some(16), "p/A").as_deref(),
            Some(b"v11".as_slice())
        );
        assert_eq!(
            read(&path, Some(21), "p/A").as_deref(),
            Some(b"v17".as_slice())
        );
        let entry = Entry::open(&path, Some(21)).unwrap().unwrap();
        assert_eq!(
            entry.classes("p"),
            vec!["p/A".to_string(), "p/B".to_string()]
        );
        let entry = Entry::open(&path, Some(11)).unwrap().unwrap();
        assert_eq!(entry.classes("p"), vec!["p/A".to_string()]);
        let plain = dir.path().join("plain");
        std::fs::create_dir(&plain).unwrap();
        let path = jar(&plain, "Manifest-Version: 1.0\r\n\r\n");
        assert_eq!(
            read(&path, Some(21), "p/A").as_deref(),
            Some(b"base".as_slice())
        );
    }
}
