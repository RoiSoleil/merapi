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
        text.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == "Automatic-Module-Name").then(|| value.trim().to_string())
        })
    }
}

impl Entry {
    pub(crate) fn open(path: &Path) -> Result<Option<Entry>> {
        if path.is_dir() {
            return Ok(Some(Entry::Directory(path.to_path_buf())));
        }
        if !path.is_file() {
            return Ok(None);
        }
        let file = File::open(path).map_err(|e| Error::io(format!("{}: {e}", path.display())))?;
        let archive =
            ZipArchive::new(file).map_err(|e| Error::io(format!("{}: {e}", path.display())))?;
        let mut packages: FxHashMap<Box<str>, Vec<Box<str>>> = FxHashMap::default();
        let mut entries: FxHashSet<Box<str>> = FxHashSet::default();
        for name in archive.file_names() {
            let Some(internal) = name.strip_suffix(".class") else {
                continue;
            };
            if internal.starts_with("META-INF/") {
                continue;
            }
            entries.insert(internal.into());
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
                let mut name = String::with_capacity(internal.len() + 6);
                name.push_str(internal);
                name.push_str(".class");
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
