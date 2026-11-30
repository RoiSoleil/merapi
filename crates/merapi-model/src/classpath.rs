use std::path::{Path, PathBuf};

use merapi_jimage::Zip;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::error::{Error, Result};

pub(crate) enum Entry {
    Directory(PathBuf),
    Jar(Box<Jar>),
}

pub(crate) struct Jar {
    path: PathBuf,
    zip: Zip,
    offsets: FxHashMap<Box<str>, u32>,
    packages: FxHashMap<Box<str>, Vec<Box<str>>>,
    entries: FxHashSet<Box<str>>,
    versioned: FxHashMap<Box<str>, Box<str>>,
}

const VERSIONS: &str = "META-INF/versions/";

fn manifest(zip: &Zip, offsets: &FxHashMap<Box<str>, u32>) -> Option<Vec<u8>> {
    let bytes = zip.read(*offsets.get("META-INF/MANIFEST.MF")?).ok()?;
    Some(bytes.into_owned())
}

fn multi_release(zip: &Zip, offsets: &FxHashMap<Box<str>, u32>) -> bool {
    manifest(zip, offsets).is_some_and(|text| {
        main_attribute(&text, "Multi-Release")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
    })
}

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
        let text = manifest(&self.zip, &self.offsets)?;
        main_attribute(&text, "Automatic-Module-Name")
    }
}

pub(crate) fn main_attribute(manifest: &[u8], name: &str) -> Option<String> {
    let mut current: Option<(Vec<u8>, Vec<u8>)> = None;
    let mut found = None;
    let mut finish = |entry: Option<(Vec<u8>, Vec<u8>)>| {
        if let Some((key, value)) = entry
            && found.is_none()
            && key.eq_ignore_ascii_case(name.as_bytes())
        {
            found = Some(String::from_utf8_lossy(&value).into_owned());
        }
    };
    for line in manifest.split(|&b| b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            break;
        }
        if let Some(rest) = line.strip_prefix(b" ") {
            if let Some((_, value)) = current.as_mut() {
                value.extend_from_slice(rest);
            }
            continue;
        }
        finish(current.take());
        current = line
            .windows(2)
            .position(|w| w == b": ")
            .map(|i| (line[..i].to_vec(), line[i + 2..].to_vec()));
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
        let zip = Zip::open_file(path).map_err(|e| Error::io(e.to_string()))?;
        let mut names: Vec<(String, u32)> = Vec::new();
        zip.scan_names(|offset, name| {
            names.push((String::from_utf8_lossy(name).into_owned(), offset));
        })
        .map_err(|e| Error::io(e.to_string()))?;
        let offsets: FxHashMap<Box<str>, u32> = names
            .iter()
            .map(|(name, offset)| (name.as_str().into(), *offset))
            .collect();
        let mut packages: FxHashMap<Box<str>, Vec<Box<str>>> = FxHashMap::default();
        let mut entries: FxHashSet<Box<str>> = FxHashSet::default();
        let mut versioned: FxHashMap<Box<str>, (u32, Box<str>)> = FxHashMap::default();
        let versions = release.filter(|&r| {
            r >= 9
                && names.iter().any(|(n, _)| n.starts_with(VERSIONS))
                && multi_release(&zip, &offsets)
        });
        for (name, _) in &names {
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
        Ok(Some(Entry::Jar(Box::new(Jar {
            path: path.to_path_buf(),
            zip,
            offsets,
            packages,
            entries,
            versioned: versioned.into_iter().map(|(k, (_, v))| (k, v)).collect(),
        }))))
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
            Entry::Directory(root) => package_files(root, package, ".class"),
            Entry::Jar(jar) => jar
                .packages
                .get(package)
                .map(|c| c.iter().map(|n| n.to_string()).collect())
                .unwrap_or_default(),
        }
    }

    pub(crate) fn contains(&self, internal: &str) -> bool {
        match self {
            Entry::Directory(root) => {
                let relative = format!("{internal}.class");
                is_exact_file(&root.join(&relative), &relative)
            }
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
                let Some(&offset) = jar.offsets.get(name.as_str()) else {
                    return Ok(None);
                };
                let bytes = jar.zip.read(offset).map_err(|e| {
                    Error::io(format!("{}({name}): {}", jar.path.display(), e.detail()))
                })?;
                Ok(Some(bytes.into_owned()))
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
    package_files(root, package, ".java")
}

fn package_files(root: &Path, package: &str, suffix: &str) -> Vec<String> {
    let Some(entries) = read_package(root, package) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let base = name.strip_suffix(suffix)?;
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

fn read_package(root: &Path, package: &str) -> Option<std::fs::ReadDir> {
    if package.is_empty() {
        return std::fs::read_dir(root).ok();
    }
    let dir = root.join(package);
    let entries = std::fs::read_dir(&dir).ok()?;
    exact_case(&dir, package).then_some(entries)
}

pub(crate) fn find_file(dirs: &[PathBuf], relative: &str) -> Option<PathBuf> {
    dirs.iter()
        .map(|d| d.join(relative))
        .find(|p| is_exact_file(p, relative))
}

fn is_exact_file(path: &Path, relative: &str) -> bool {
    path.is_file() && exact_case(path, relative)
}

const CASE_INSENSITIVE: bool = cfg!(any(windows, target_os = "macos"));

pub(crate) fn exact_case(path: &Path, relative: &str) -> bool {
    if !CASE_INSENSITIVE {
        return true;
    }
    match std::fs::canonicalize(path) {
        Ok(real) => !case_differs(&real, relative),
        Err(_) => true,
    }
}

fn case_differs(real: &Path, relative: &str) -> bool {
    fn fold(name: &str) -> impl Iterator<Item = char> + '_ {
        name.chars().flat_map(char::to_lowercase)
    }
    real.components()
        .rev()
        .zip(relative.rsplit('/'))
        .any(|(real, name)| {
            let real = real.as_os_str().to_string_lossy();
            real != name && fold(&real).eq(fold(name))
        })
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
        let text = b"Manifest-Version: 1.0\r\nAutomatic-Module-Name: foo.li\r\n b.x\r\n\r\nName: p/\r\nMulti-Release: true\r\n";
        assert_eq!(
            super::main_attribute(text, "Automatic-Module-Name").as_deref(),
            Some("foo.lib.x")
        );
        assert_eq!(super::main_attribute(text, "Multi-Release"), None);
        let split: &[u8] = b"Bundle-Developers: name=\"Herv\xc3\r\n \xa9 B\"\r\nAutomatic-Module-Name: org.apache.maven.resolver\r\n";
        assert_eq!(
            super::main_attribute(split, "Automatic-Module-Name").as_deref(),
            Some("org.apache.maven.resolver")
        );
        assert_eq!(
            super::main_attribute(split, "Bundle-Developers").as_deref(),
            Some("name=\"Herv\u{e9} B\"")
        );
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

    #[test]
    fn case_check_compares_the_real_spelling_with_the_requested_name() {
        use std::path::Path;

        use super::case_differs;

        let real = Path::new("/work/src/a/type/Quantite.java");
        assert!(case_differs(real, "a/type/quantite.java"));
        assert!(case_differs(real, "a/Type/Quantite.java"));
        assert!(!case_differs(real, "a/type/Quantite.java"));
        assert!(!case_differs(real, "Quantite.java"));
        assert!(case_differs(Path::new("/work/src/a/Type"), "a/type"));
        assert!(!case_differs(Path::new("/work/src/a/type"), "a/type"));
        assert!(case_differs(
            Path::new("/work/src/p/Unit\u{e9}.java"),
            "p/UNIT\u{c9}.java"
        ));
        assert!(!case_differs(
            Path::new("/work/shared/Target.java"),
            "a/type/Link.java"
        ));
    }

    #[test]
    fn lookups_ignore_names_matching_only_by_case() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("a/type/quantite")).unwrap();
        std::fs::write(root.join("a/type/Quantite.java"), "").unwrap();
        std::fs::write(root.join("a/type/Quantite.class"), "").unwrap();
        std::fs::write(root.join("a/type/quantite/Unite.class"), "").unwrap();
        let dirs = [root.to_path_buf()];
        assert_eq!(
            super::find_file(&dirs, "a/type/Quantite.java"),
            Some(root.join("a/type/Quantite.java"))
        );
        assert_eq!(super::find_file(&dirs, "a/type/quantite.java"), None);
        let entry = Entry::Directory(root.to_path_buf());
        assert!(entry.contains("a/type/Quantite"));
        assert!(!entry.contains("a/type/quantite"));
        assert_eq!(
            entry.classes("a/type/quantite"),
            vec!["a/type/quantite/Unite".to_string()]
        );
        assert!(entry.classes("a/type/Quantite").is_empty());
        assert!(entry.classes("a/Type").is_empty());
        assert_eq!(
            super::source_classes(root, "a/type"),
            vec!["a/type/Quantite".to_string()]
        );
    }
}
