use std::path::{Path, PathBuf};
use std::sync::Arc;

use merapi_jimage::Zip;
use parking_lot::RwLock;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::error::{Error, Result};

pub(crate) enum Entry {
    Directory(Arc<Directory>),
    Jar(Box<Jar>),
}

pub(crate) struct Directory {
    root: PathBuf,
    absolute: PathBuf,
    packages: RwLock<FxHashMap<Box<str>, Option<Arc<Listing>>>>,
}

#[derive(Default)]
struct Listing {
    files: FxHashSet<Box<str>>,
    dirs: FxHashSet<Box<str>>,
    opaque: bool,
}

impl Listing {
    fn read(dir: &Path) -> Option<Listing> {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                return Some(Listing {
                    opaque: true,
                    ..Listing::default()
                });
            }
            Err(_) => return None,
        };
        let mut listing = Listing::default();
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let (is_file, is_dir) = if kind.is_symlink() {
                match std::fs::metadata(entry.path()) {
                    Ok(target) => (target.is_file(), target.is_dir()),
                    Err(_) => continue,
                }
            } else {
                (kind.is_file(), kind.is_dir())
            };
            let name: Box<str> = entry.file_name().to_string_lossy().into();
            if is_file {
                listing.files.insert(name);
            } else if is_dir {
                listing.dirs.insert(name);
            }
        }
        Some(listing)
    }
}

fn unlisted_match(root: &Path, relative: &str, name: &str, exists: fn(&Path) -> bool) -> bool {
    if !cfg!(target_os = "macos") || name.is_ascii() {
        return false;
    }
    let path = root.join(relative);
    exists(&path) && std::fs::canonicalize(&path).is_ok_and(|real| !case_differs(&real, relative))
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

impl Directory {
    pub(crate) fn new(root: PathBuf) -> Arc<Directory> {
        Arc::new(Directory {
            absolute: std::path::absolute(&root).unwrap_or_else(|_| root.clone()),
            root,
            packages: RwLock::new(FxHashMap::default()),
        })
    }

    pub(crate) fn wrote(&self, path: &Path) {
        let Ok(relative) = path.strip_prefix(&self.absolute) else {
            return;
        };
        let Some(parts) = relative
            .components()
            .map(|c| c.as_os_str().to_str())
            .collect::<Option<Vec<&str>>>()
        else {
            return;
        };
        let Some((file, dirs)) = parts.split_last() else {
            return;
        };
        let mut packages = self.packages.write();
        if packages.is_empty() {
            return;
        }
        let mut key = String::with_capacity(relative.as_os_str().len());
        let mut ends = Vec::with_capacity(dirs.len() + 1);
        ends.push(0);
        for (i, dir) in dirs.iter().enumerate() {
            if i > 0 {
                key.push('/');
            }
            key.push_str(dir);
            ends.push(key.len());
        }
        let Some(stale) = (0..=dirs.len()).find(|&depth| match packages.get(&key[..ends[depth]]) {
            None => false,
            Some(None) => true,
            Some(Some(listing)) if depth == dirs.len() => !listing.files.contains(*file),
            Some(Some(listing)) => !listing.dirs.contains(dirs[depth]),
        }) else {
            return;
        };
        for depth in stale..=dirs.len() {
            packages.remove(&key[..ends[depth]]);
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.root
    }

    fn package(&self, package: &str) -> Option<Arc<Listing>> {
        if let Some(listing) = self.packages.read().get(package) {
            return listing.clone();
        }
        let listing = if package.is_empty() {
            Listing::read(&self.root)
        } else {
            let (parent, name) = split(package);
            match self.package(parent) {
                Some(parent)
                    if parent.dirs.contains(name)
                        || parent.opaque
                        || unlisted_match(&self.root, package, name, Path::is_dir) =>
                {
                    Listing::read(&self.root.join(package))
                }
                _ => None,
            }
        };
        self.packages
            .write()
            .entry(package.into())
            .or_insert_with(|| listing.map(Arc::new))
            .clone()
    }

    pub(crate) fn contains(&self, relative: &str) -> bool {
        let (package, name) = split(relative);
        match self.package(package) {
            Some(listing) if listing.files.contains(name) => true,
            Some(listing) if listing.opaque => self.root.join(relative).is_file(),
            Some(_) => unlisted_match(&self.root, relative, name, Path::is_file),
            None => false,
        }
    }

    pub(crate) fn file(&self, relative: &str) -> Option<PathBuf> {
        self.contains(relative).then(|| self.root.join(relative))
    }

    pub(crate) fn has_files(&self, package: &str) -> bool {
        self.package(package)
            .is_some_and(|listing| !listing.files.is_empty())
    }

    pub(crate) fn has_package(&self, package: &str) -> bool {
        self.package(package).is_some()
    }

    pub(crate) fn has_classes(&self, package: &str) -> bool {
        self.package(package).is_some_and(|listing| {
            listing
                .files
                .iter()
                .any(|name| name.strip_suffix(".class").is_some_and(is_listed_class))
        })
    }

    pub(crate) fn classes(&self, package: &str, suffix: &str) -> Vec<String> {
        let Some(listing) = self.package(package) else {
            return Vec::new();
        };
        let mut out: Vec<String> = listing
            .files
            .iter()
            .filter_map(|name| {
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
}

pub(crate) fn find_file(dirs: &[Arc<Directory>], relative: &str) -> Option<PathBuf> {
    dirs.iter().find_map(|dir| dir.file(relative))
}

pub fn exact_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let path = dir.join(name);
    (path.is_file()
        && std::fs::read_dir(dir)
            .is_ok_and(|mut entries| entries.any(|e| e.is_ok_and(|e| e.file_name() == name))))
    .then_some(path)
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
            return Ok(Some(Entry::Directory(Directory::new(path.to_path_buf()))));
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
            Entry::Directory(dir) => {
                let mut out = Vec::new();
                collect_packages(dir.path(), dir.path(), "class", &mut out);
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
            Entry::Directory(dir) => dir.path(),
            Entry::Jar(jar) => &jar.path,
        }
    }

    pub(crate) fn has_package_prefix(&self, package: &str) -> bool {
        let prefix = format!("{package}/");
        match self {
            Entry::Directory(dir) => dir.has_package(package),
            Entry::Jar(jar) => jar
                .packages
                .keys()
                .any(|p| p.as_ref() == package || p.starts_with(&prefix)),
        }
    }

    pub(crate) fn has_classes(&self, package: &str) -> bool {
        match self {
            Entry::Directory(dir) => dir.has_classes(package),
            Entry::Jar(jar) => jar
                .packages
                .get(package)
                .is_some_and(|classes| !classes.is_empty()),
        }
    }

    pub(crate) fn classes(&self, package: &str) -> Vec<String> {
        match self {
            Entry::Directory(dir) => dir.classes(package, ".class"),
            Entry::Jar(jar) => jar
                .packages
                .get(package)
                .map(|c| c.iter().map(|n| n.to_string()).collect())
                .unwrap_or_default(),
        }
    }

    pub(crate) fn contains(&self, internal: &str) -> bool {
        match self {
            Entry::Directory(dir) => dir.contains(&format!("{internal}.class")),
            Entry::Jar(jar) => jar.entries.contains(internal),
        }
    }

    pub(crate) fn read(&self, internal: &str) -> Result<Option<Vec<u8>>> {
        match self {
            Entry::Directory(dir) => {
                let Some(path) = dir.file(&format!("{internal}.class")) else {
                    return Ok(None);
                };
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
    fn lookups_match_listed_names_exactly() {
        use std::sync::Arc;

        use super::{Directory, Listing};

        let listing = |files: &[&str], dirs: &[&str]| {
            Some(Arc::new(Listing {
                files: files.iter().map(|&f| f.into()).collect(),
                dirs: dirs.iter().map(|&d| d.into()).collect(),
                opaque: false,
            }))
        };
        let dir = Directory::new(std::path::PathBuf::from("/merapi-unlisted-root"));
        dir.packages.write().extend([
            ("".into(), listing(&[], &["a"])),
            ("a".into(), listing(&[], &["type"])),
            (
                "a/type".into(),
                listing(&["Quantite.java", "Quantite.class"], &["quantite"]),
            ),
            ("a/type/quantite".into(), listing(&["Unite.class"], &[])),
        ]);
        assert!(dir.contains("a/type/Quantite.java"));
        assert!(!dir.contains("a/type/quantite.java"));
        assert!(!dir.contains("a/type/QUANTITE.class"));
        assert!(!dir.contains("a/Type/Quantite.java"));
        assert!(!dir.contains("A/type/Quantite.java"));
        assert!(dir.has_files("a/type/quantite"));
        assert!(!dir.has_files("a/type/Quantite"));
        assert_eq!(
            dir.classes("a/type", ".java"),
            vec!["a/type/Quantite".to_string()]
        );
        assert!(dir.classes("a/Type/quantite", ".class").is_empty());
        assert_eq!(
            super::find_file(std::slice::from_ref(&dir), "a/type/Quantite.java"),
            Some(std::path::PathBuf::from("/merapi-unlisted-root").join("a/type/Quantite.java"))
        );
        assert_eq!(super::find_file(&[dir], "a/type/quantite.java"), None);
    }

    #[test]
    fn lookups_ignore_names_matching_only_by_case() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("a/type/quantite")).unwrap();
        std::fs::write(root.join("a/type/Quantite.java"), "").unwrap();
        std::fs::write(root.join("a/type/Quantite.class"), "").unwrap();
        std::fs::write(root.join("a/type/quantite/Unite.class"), "").unwrap();
        std::fs::write(root.join("Module-Info.class"), "").unwrap();
        let dirs = [super::Directory::new(root.to_path_buf())];
        assert_eq!(
            super::find_file(&dirs, "a/type/Quantite.java"),
            Some(root.join("a/type/Quantite.java"))
        );
        assert_eq!(super::find_file(&dirs, "a/type/quantite.java"), None);
        let entry = Entry::Directory(dirs[0].clone());
        assert!(entry.contains("a/type/Quantite"));
        assert!(!entry.contains("a/type/quantite"));
        assert_eq!(entry.read("a/type/Quantite").unwrap(), Some(Vec::new()));
        assert_eq!(entry.read("a/type/quantite").unwrap(), None);
        assert_eq!(entry.read("module-info").unwrap(), None);
        assert_eq!(
            entry.classes("a/type/quantite"),
            vec!["a/type/quantite/Unite".to_string()]
        );
        assert!(entry.classes("a/type/Quantite").is_empty());
        assert!(entry.classes("a/Type").is_empty());
        assert_eq!(
            dirs[0].classes("a/type", ".java"),
            vec!["a/type/Quantite".to_string()]
        );
        assert_eq!(super::exact_file(root, "module-info.class"), None);
        assert_eq!(
            super::exact_file(root, "Module-Info.class"),
            Some(root.join("Module-Info.class"))
        );
    }

    #[test]
    fn written_files_refresh_the_cached_listings() {
        let work = tempfile::tempdir().unwrap();
        let root = std::path::absolute(work.path()).unwrap();
        std::fs::create_dir_all(root.join("p")).unwrap();
        let dir = super::Directory::new(root.clone());
        assert!(!dir.contains("p/A.class"));
        assert!(!dir.contains("q/r/B.class"));
        std::fs::write(root.join("p/A.class"), "").unwrap();
        dir.wrote(&root.join("p/A.class"));
        assert!(dir.contains("p/A.class"));
        std::fs::create_dir_all(root.join("q/r")).unwrap();
        std::fs::write(root.join("q/r/B.class"), "").unwrap();
        dir.wrote(&root.join("q/r/B.class"));
        assert!(dir.contains("q/r/B.class"));
        assert!(dir.contains("p/A.class"));
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_parents_do_not_hide_packages() {
        use std::os::unix::fs::PermissionsExt;

        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/b/C.class"), "").unwrap();
        std::fs::set_permissions(root.join("a"), std::fs::Permissions::from_mode(0o311)).unwrap();
        let readable = std::fs::read_dir(root.join("a")).is_ok();
        let dir = super::Directory::new(root.to_path_buf());
        let found = dir.contains("a/b/C.class");
        let listed = dir.classes("a/b", ".class");
        let missing = dir.contains("a/x/C.class");
        std::fs::set_permissions(root.join("a"), std::fs::Permissions::from_mode(0o755)).unwrap();
        if readable {
            return;
        }
        assert!(found);
        assert_eq!(listed, vec!["a/b/C".to_string()]);
        assert!(!missing);
    }
}
