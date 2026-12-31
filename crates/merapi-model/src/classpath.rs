use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::{File, Metadata};
use std::hash::Hasher;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

use merapi_jimage::{Fingerprint, Zip, ZipTime};
use parking_lot::{Mutex, RwLock};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::error::{Error, Result};

#[derive(Clone)]
pub(crate) enum Entry {
    Directory(Arc<Directory>),
    Jar(Arc<Jar>),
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

    pub(crate) fn has_resources(&self, package: &str) -> bool {
        self.package(package)
            .is_some_and(|listing| listing.files.iter().any(|name| !name.ends_with(".java")))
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

pub(crate) fn find_source(roots: &[Entry], name: &str) -> Option<PathBuf> {
    roots.iter().find_map(|root| root.source(name))
}

pub fn read_source(path: &Path) -> std::io::Result<Vec<u8>> {
    let Some(found) = merapi_span::archived::split(path) else {
        return std::fs::read(path);
    };
    let missing = || std::io::Error::from(std::io::ErrorKind::NotFound);
    let opened =
        Entry::open(found.archive, None).map_err(|e| std::io::Error::other(e.to_string()))?;
    let Some(Entry::Jar(jar)) = opened else {
        return Err(missing());
    };
    let listed = |entry: &str| Some(jar.sources().get(entry.strip_suffix(".java")?)?.offset);
    let offset = found.offset.or_else(|| listed(found.entry));
    let offset = offset.ok_or_else(missing)?;
    let bytes = jar.zip.read(offset);
    Ok(bytes
        .map_err(|e| std::io::Error::other(e.to_string()))?
        .into_owned())
}

fn file_time(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

#[cfg(unix)]
fn local_seconds(date: u16, time: u16) -> i64 {
    let mut fields: libc::tm = unsafe { std::mem::zeroed() };
    fields.tm_year = i32::from(date >> 9) + 80;
    fields.tm_mon = i32::from((date >> 5) & 15) - 1;
    fields.tm_mday = i32::from(date & 31);
    fields.tm_hour = i32::from(time >> 11);
    fields.tm_min = i32::from((time >> 5) & 63);
    fields.tm_sec = i32::from(time & 31) * 2;
    fields.tm_isdst = -1;
    unsafe { libc::mktime(&mut fields) }
}

#[cfg(not(unix))]
fn local_seconds(date: u16, time: u16) -> i64 {
    let (year, month) = (i64::from(date >> 9) + 1980, i64::from((date >> 5) & 15));
    let shifted = year - i64::from(month <= 2);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + i64::from(date & 31) - 1;
    let days = shifted * 365 + shifted / 4 - shifted / 100 + shifted / 400 + day_of_year - 719_468;
    days * 86_400
        + i64::from(time >> 11) * 3_600
        + i64::from((time >> 5) & 63) * 60
        + i64::from(time & 31) * 2
}

impl Jar {
    fn sources(&self) -> &FxHashMap<Box<str>, SourceEntry> {
        self.index.sources.get_or_init(|| self.read_sources())
    }

    fn source_entry(&self, name: &str) -> Option<SourceEntry> {
        let package = split(name).0.as_bytes();
        let known = self.index.source_packages.may_contain(package);
        known.then(|| self.sources().get(name).copied())?
    }

    fn read_sources(&self) -> FxHashMap<Box<str>, SourceEntry> {
        let mut sources: FxHashMap<Box<str>, SourceEntry> = FxHashMap::default();
        let mut versioned: Vec<(u32, u32, &[u8])> = Vec::new();
        for &offset in &self.index.source_offsets {
            let name = self.zip.name(offset).unwrap_or_default();
            let Some(name) = name.strip_suffix(b".java") else {
                continue;
            };
            if let Some(rest) = name.strip_prefix(VERSIONS.as_bytes()) {
                let slash = rest.iter().position(|&b| b == b'/');
                let version = slash.and_then(|i| std::str::from_utf8(&rest[..i]).ok());
                let version = version.and_then(|v| v.parse::<u32>().ok());
                if let (Some(slash), Some(version)) = (slash, version)
                    && version >= 9
                    && self.index.release.is_some_and(|max| version <= max)
                {
                    versioned.push((version, offset, &rest[slash + 1..]));
                }
                continue;
            }
            let entry = SourceEntry {
                offset,
                versioned: false,
            };
            sources.insert(decode_name(name).as_ref().into(), entry);
        }
        if !versioned.is_empty() && multi_release(&self.zip, self.index.manifest) {
            versioned.sort_unstable();
            for (_, offset, name) in versioned {
                let entry = SourceEntry {
                    offset,
                    versioned: true,
                };
                sources.insert(decode_name(name).as_ref().into(), entry);
            }
        }
        sources
    }

    fn listed(&self, name: &str) -> Option<(u32, i64)> {
        let mut base = None;
        let mut created: Option<(u32, i64)> = None;
        let scanned = self.zip.scan_names(|offset, entry| {
            if entry == name.as_bytes() {
                base = Some((0, i64::from(offset)));
                return;
            }
            let version = entry
                .strip_suffix(name.as_bytes())
                .and_then(|prefix| prefix.strip_prefix(VERSIONS.as_bytes()))
                .and_then(|prefix| prefix.strip_suffix(b"/"))
                .and_then(|version| std::str::from_utf8(version).ok()?.parse::<u32>().ok());
            if let Some(version) = version
                && self.index.release.is_some_and(|max| version <= max)
                && created.is_none_or(|(lowest, _)| version <= lowest)
            {
                created = Some((version, -i64::from(offset)));
            }
        });
        scanned.ok()?;
        base.or(created)
    }

    fn class_offset(&self, name: &str) -> Option<u32> {
        let versioned = self.index.versioned.get(name).map(|(offset, _)| *offset);
        versioned.or_else(|| self.index.offsets.get(name).copied())
    }

    fn modified(&self, offset: u32) -> Option<SystemTime> {
        let seconds = match self.zip.modified(offset)? {
            ZipTime::Unix(seconds) => seconds,
            ZipTime::Dos { date, time } => local_seconds(date, time),
        };
        SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(seconds).ok()?))
    }
}

pub fn exact_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let path = dir.join(name);
    (path.is_file()
        && std::fs::read_dir(dir)
            .is_ok_and(|mut entries| entries.any(|e| e.is_ok_and(|e| e.file_name() == name))))
    .then_some(path)
}

const MANIFEST: &[u8] = b"META-INF/MANIFEST.MF";

#[derive(Clone, Copy)]
struct SourceEntry {
    offset: u32,
    versioned: bool,
}

#[derive(Default)]
struct PackageFilter([u64; 16]);

impl PackageFilter {
    fn place(package: &[u8]) -> (usize, u64) {
        let mut hasher = rustc_hash::FxHasher::default();
        hasher.write(package);
        let hash = hasher.finish();
        ((hash >> 6) as usize & 15, 1 << (hash & 63))
    }

    fn insert(&mut self, package: &[u8]) {
        let (word, bit) = Self::place(package);
        self.0[word] |= bit;
    }

    fn may_contain(&self, package: &[u8]) -> bool {
        let (word, bit) = Self::place(package);
        self.0[word] & bit != 0
    }
}

#[derive(Default)]
struct SourceList<'a> {
    offsets: Vec<u32>,
    packages: PackageFilter,
    last: Option<&'a [u8]>,
}

impl<'a> SourceList<'a> {
    fn push(&mut self, offset: u32, name: &'a [u8], prefix: usize) {
        self.offsets.push(offset);
        if let Some(last) = self.last
            && name.starts_with(last)
            && !name[last.len()..].contains(&b'/')
        {
            return;
        }
        let end = name.iter().rposition(|&b| b == b'/').unwrap_or(0);
        self.packages
            .insert(name.get(prefix..end).unwrap_or_default());
        self.last = name.get(..end + 1).filter(|last| last.ends_with(b"/"));
    }
}

struct JarIndex {
    offsets: FxHashMap<Arc<str>, u32>,
    packages: FxHashMap<Box<str>, Vec<Arc<str>>>,
    versioned: FxHashMap<Box<str>, (u32, Box<str>)>,
    source_offsets: Box<[u32]>,
    source_packages: PackageFilter,
    sources: OnceLock<FxHashMap<Box<str>, SourceEntry>>,
    release: Option<u32>,
    manifest: Option<u32>,
    bytes: usize,
}

pub(crate) struct Jar {
    zip: Zip,
    index: Arc<JarIndex>,
    cache_id: Option<u64>,
}

const JMOD_CLASSES: &[u8] = b"classes/";
const VERSIONS: &str = "META-INF/versions/";

fn manifest(zip: &Zip, offset: Option<u32>) -> Option<Vec<u8>> {
    let bytes = zip.read(offset?).ok()?;
    Some(bytes.into_owned())
}

fn multi_release(zip: &Zip, manifest_offset: Option<u32>) -> bool {
    manifest(zip, manifest_offset).is_some_and(|text| {
        main_attribute(&text, "Multi-Release")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
    })
}

fn split(internal: &str) -> (&str, &str) {
    let bytes = internal.as_bytes();
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        if bytes[i] == b'/' {
            return (&internal[..i], &internal[i + 1..]);
        }
    }
    ("", internal)
}

#[inline]
fn decode_name(bytes: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => String::from_utf8_lossy(bytes),
    }
}

#[inline]
fn decode_name_arc(bytes: &[u8]) -> Arc<str> {
    Arc::from(decode_name(bytes).as_ref())
}

fn is_listed_class(base: &str) -> bool {
    base != "module-info" && base != "package-info" && !base.is_empty()
}

const ALLOCATION_BYTES: usize = 24;
const SOURCE_BYTES: usize = 96;

fn table_bytes<K, V>(map: &FxHashMap<K, V>) -> usize {
    map.capacity()
        .saturating_mul(8)
        .div_ceil(7)
        .next_power_of_two()
        .saturating_mul(std::mem::size_of::<(K, V)>() + 1)
}

impl JarIndex {
    fn build(zip: &Zip, release: Option<u32>, root: &[u8]) -> Result<JarIndex> {
        let mut offsets: FxHashMap<Arc<str>, u32> =
            FxHashMap::with_capacity_and_hasher(zip.entry_count_hint(), Default::default());
        let mut packages: FxHashMap<Box<str>, Vec<Arc<str>>> = FxHashMap::default();
        let mut name_bytes = 0usize;
        let mut has_versioned = false;
        let mut manifest_offset = None;
        let mut sources = SourceList::default();
        let release_for_versions = release.filter(|&r| r >= 9);
        let mut raw_versioned: FxHashMap<Box<str>, (u32, u32, Box<str>)> = FxHashMap::default();
        zip.scan_names(|offset, name| {
            let Some(name) = name.strip_prefix(root) else {
                return;
            };
            if name.starts_with(VERSIONS.as_bytes()) {
                has_versioned = true;
                let Some(max) = release_for_versions else {
                    return;
                };
                let Some(internal) = name.strip_suffix(b".class") else {
                    if name.ends_with(b".java") {
                        let versions = VERSIONS.len();
                        let slash = name[versions..].iter().position(|&b| b == b'/');
                        sources.push(offset, name, slash.map_or(0, |i| versions + i + 1));
                    }
                    return;
                };
                let Some(rest) = internal.strip_prefix(VERSIONS.as_bytes()) else {
                    return;
                };
                let Some(slash) = rest.iter().position(|&b| b == b'/') else {
                    return;
                };
                let version = &rest[..slash];
                let inner = &rest[slash + 1..];
                let Some(version) = std::str::from_utf8(version)
                    .ok()
                    .and_then(|v| v.parse::<u32>().ok())
                else {
                    return;
                };
                if version < 9 || version > max {
                    return;
                }
                let inner = decode_name(inner);
                if raw_versioned
                    .get(inner.as_ref())
                    .is_none_or(|(v, _, _)| *v < version)
                {
                    let full = decode_name(name);
                    name_bytes = name_bytes
                        .saturating_add(full.len())
                        .saturating_add(inner.len());
                    raw_versioned.insert(
                        inner.as_ref().into(),
                        (version, offset, full.as_ref().into()),
                    );
                }
                return;
            }
            if name.ends_with(b".class") {
                let raw = &name[..name.len() - 6];
                let internal = decode_name_arc(raw);
                name_bytes = name_bytes.saturating_add(internal.len());
                if raw.starts_with(b"META-INF/") {
                    offsets.insert(internal, offset);
                } else {
                    let (package, base) = split(&internal);
                    if is_listed_class(base) {
                        if offsets.insert(internal.clone(), offset).is_none() {
                            if let Some(classes) = packages.get_mut(package) {
                                classes.push(internal);
                            } else {
                                packages.insert(package.into(), vec![internal]);
                            }
                        }
                    } else {
                        offsets.insert(internal, offset);
                    }
                }
            } else if name.ends_with(b".java") {
                sources.push(offset, name, 0);
            } else if name == MANIFEST {
                manifest_offset = Some(offset);
            }
        })
        .map_err(|e| Error::io(e.to_string()))?;
        let versioned: FxHashMap<Box<str>, (u32, Box<str>)> = if has_versioned
            && release_for_versions.is_some()
            && multi_release(zip, manifest_offset)
        {
            raw_versioned
                .into_iter()
                .map(|(name, (_, offset, full))| (name, (offset, full)))
                .collect()
        } else {
            FxHashMap::default()
        };
        for name in versioned.keys() {
            if name.starts_with("META-INF/") || offsets.contains_key(name.as_ref()) {
                continue;
            }
            let (package, base) = split(name);
            if !is_listed_class(base) {
                continue;
            }
            let internal: Arc<str> = Arc::from(name.as_ref());
            if let Some(classes) = packages.get_mut(package) {
                classes.push(internal);
            } else {
                packages.insert(package.into(), vec![internal]);
            }
        }
        for classes in packages.values_mut() {
            classes.sort_unstable();
            classes.dedup();
        }
        let strings = offsets
            .len()
            .saturating_add(packages.len())
            .saturating_add(versioned.len().saturating_mul(3))
            .saturating_add(sources.offsets.len())
            .saturating_mul(ALLOCATION_BYTES);
        let listed = packages.iter().fold(0usize, |bytes, (package, classes)| {
            bytes.saturating_add(package.len()).saturating_add(
                classes
                    .capacity()
                    .saturating_mul(std::mem::size_of::<Arc<str>>()),
            )
        });
        let bytes = name_bytes
            .saturating_add(versioned.keys().map(|name| name.len()).sum::<usize>())
            .saturating_add(strings)
            .saturating_add(listed)
            .saturating_add(table_bytes(&offsets))
            .saturating_add(table_bytes(&packages))
            .saturating_add(table_bytes(&versioned))
            .saturating_add(sources.offsets.len().saturating_mul(SOURCE_BYTES))
            .saturating_add(std::mem::size_of::<JarIndex>());
        Ok(JarIndex {
            offsets,
            packages,
            versioned,
            source_offsets: sources.offsets.into_boxed_slice(),
            source_packages: sources.packages,
            sources: OnceLock::new(),
            release: release_for_versions,
            manifest: manifest_offset,
            bytes,
        })
    }
}

impl Jar {
    pub(crate) fn automatic_module_name(&self) -> Option<String> {
        let text = manifest(&self.zip, self.index.manifest)?;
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

pub(crate) struct SourceArchive {
    zip: Zip,
    offsets: FxHashMap<Box<str>, u32>,
}

impl SourceArchive {
    pub(crate) fn open(path: &Path, suffix: &str) -> Option<SourceArchive> {
        let zip = Zip::open(path).ok()?;
        let mut offsets: FxHashMap<Box<str>, u32> = FxHashMap::default();
        zip.scan_names(|offset, name| {
            if name.ends_with(suffix.as_bytes()) {
                offsets.insert(decode_name(name).into(), offset);
            }
        })
        .ok()?;
        Some(SourceArchive { zip, offsets })
    }

    pub(crate) fn contains(&self, relative: &str) -> bool {
        self.offsets.contains_key(relative)
    }

    pub(crate) fn read(&self, relative: &str) -> Option<Vec<u8>> {
        let bytes = self.zip.read(*self.offsets.get(relative)?).ok()?;
        Some(bytes.into_owned())
    }
}

enum AnnotationRoot {
    Directory(PathBuf),
    Archive(SourceArchive),
}

#[derive(Default)]
pub struct AnnotationFiles {
    roots: Vec<AnnotationRoot>,
    all_classes: bool,
}

impl std::fmt::Debug for AnnotationFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnnotationFiles").finish_non_exhaustive()
    }
}

impl AnnotationFiles {
    pub fn open<'a>(paths: impl Iterator<Item = &'a Path>, all_classes: bool) -> AnnotationFiles {
        let roots = paths.filter_map(|path| match path.is_dir() {
            true => Some(AnnotationRoot::Directory(path.to_path_buf())),
            false => SourceArchive::open(path, ".eea").map(AnnotationRoot::Archive),
        });
        AnnotationFiles {
            roots: roots.collect(),
            all_classes,
        }
    }

    pub fn configured(&self) -> bool {
        self.all_classes || !self.roots.is_empty()
    }

    pub fn covers_directories(&self) -> bool {
        self.all_classes
    }

    pub fn read(&self, class: &str, source: bool) -> Option<String> {
        let file = format!("{class}.eea");
        let bytes = self.roots.iter().find_map(|root| match root {
            AnnotationRoot::Directory(dir) => std::fs::read(dir.join(&file)).ok(),
            AnnotationRoot::Archive(_) if source && !self.all_classes => None,
            AnnotationRoot::Archive(archive) => archive.read(&file),
        })?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}

struct CachedView {
    release: Option<u32>,
    index: Arc<JarIndex>,
}

struct CachedPath {
    fingerprint: Fingerprint,
    id: u64,
    views: Vec<CachedView>,
    bytes: usize,
    used: u64,
}

struct ClassCacheEntry {
    bytes: Arc<[u8]>,
    size: usize,
    used: u64,
}

#[derive(Default)]
struct ClassCache {
    entries: FxHashMap<(u64, u32), ClassCacheEntry>,
    order: BTreeMap<u64, (u64, u32)>,
    bytes: usize,
    tick: u64,
}

const CLASS_CACHE_BYTES: usize = 32 * 1024 * 1024;

static CLASS_CACHE: OnceLock<Mutex<ClassCache>> = OnceLock::new();
static NEXT_CACHE_ID: AtomicU64 = AtomicU64::new(1);

fn class_cache() -> &'static Mutex<ClassCache> {
    CLASS_CACHE.get_or_init(|| Mutex::new(ClassCache::default()))
}

fn next_cache_id() -> u64 {
    NEXT_CACHE_ID.fetch_add(1, Ordering::Relaxed)
}

impl ClassCache {
    fn get(&mut self, id: u64, offset: u32) -> Option<Arc<[u8]>> {
        let key = (id, offset);
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let entry = self.entries.get_mut(&key)?;
        let previous = entry.used;
        entry.used = tick;
        self.order.remove(&previous);
        self.order.insert(tick, key);
        Some(entry.bytes.clone())
    }

    fn insert(&mut self, id: u64, offset: u32, bytes: Arc<[u8]>) {
        let key = (id, offset);
        let size = bytes.len().saturating_add(64);
        if size > CLASS_CACHE_BYTES {
            return;
        }
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        if let Some(entry) = self.entries.get_mut(&key) {
            self.order.remove(&entry.used);
            self.bytes = self.bytes.saturating_sub(entry.size).saturating_add(size);
            entry.used = tick;
            entry.bytes = bytes;
            entry.size = size;
            self.order.insert(tick, key);
            return;
        }
        self.bytes = self.bytes.saturating_add(size);
        self.entries.insert(
            key,
            ClassCacheEntry {
                bytes,
                size,
                used: tick,
            },
        );
        self.order.insert(tick, key);
        while self.bytes > CLASS_CACHE_BYTES {
            let Some((_, oldest)) = self.order.pop_first() else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(removed.size);
            }
        }
    }
}

#[derive(Default)]
struct JarCache {
    paths: FxHashMap<PathBuf, CachedPath>,
    bytes: usize,
    tick: u64,
}

const JAR_CACHE_BYTES: usize = 64 * 1024 * 1024;
const JAR_CACHE_PATHS: usize = 2048;

static JAR_CACHE: OnceLock<Mutex<JarCache>> = OnceLock::new();

fn jar_cache() -> &'static Mutex<JarCache> {
    JAR_CACHE.get_or_init(|| Mutex::new(JarCache::default()))
}

impl JarCache {
    fn lookup(
        &mut self,
        path: &Path,
        release: Option<u32>,
        fingerprint: Fingerprint,
    ) -> Option<(Arc<JarIndex>, u64)> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let entry = self.paths.get_mut(path)?;
        if entry.fingerprint != fingerprint {
            if let Some(removed) = self.paths.remove(path) {
                self.bytes -= removed.bytes;
            }
            return None;
        }
        entry.used = tick;
        let id = entry.id;
        entry
            .views
            .iter()
            .find(|view| view.release == release)
            .map(|view| (view.index.clone(), id))
    }

    #[cfg(test)]
    fn insert(
        &mut self,
        path: &Path,
        fingerprint: Fingerprint,
        release: Option<u32>,
        index: Arc<JarIndex>,
    ) {
        let _ = self.insert_with_id(path, fingerprint, release, index);
    }

    fn insert_with_id(
        &mut self,
        path: &Path,
        fingerprint: Fingerprint,
        release: Option<u32>,
        index: Arc<JarIndex>,
    ) -> Option<u64> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let size = index
            .bytes
            .saturating_add(path.as_os_str().len())
            .saturating_add(128);
        if size > JAR_CACHE_BYTES {
            if self
                .paths
                .get(path)
                .is_some_and(|entry| entry.fingerprint != fingerprint)
                && let Some(removed) = self.paths.remove(path)
            {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
            }
            return None;
        }
        let id = if let Some(entry) = self.paths.get_mut(path) {
            if entry.fingerprint != fingerprint {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                entry.fingerprint = fingerprint;
                entry.id = next_cache_id();
                entry.views.clear();
                entry.bytes = 0;
            }
            entry.used = tick;
            if entry.views.iter().any(|view| view.release == release) {
                return Some(entry.id);
            }
            if entry.bytes.saturating_add(size) > JAR_CACHE_BYTES {
                return None;
            }
            entry.views.push(CachedView { release, index });
            entry.bytes = entry.bytes.saturating_add(size);
            self.bytes = self.bytes.saturating_add(size);
            entry.id
        } else {
            let id = next_cache_id();
            let entry = CachedPath {
                fingerprint,
                id,
                views: vec![CachedView { release, index }],
                bytes: size,
                used: tick,
            };
            self.paths.insert(path.to_path_buf(), entry);
            self.bytes = self.bytes.saturating_add(size);
            id
        };
        while self.bytes > JAR_CACHE_BYTES || self.paths.len() > JAR_CACHE_PATHS {
            let Some(oldest) = self
                .paths
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(path, _)| path.clone())
            else {
                break;
            };
            if let Some(removed) = self.paths.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
            }
        }
        if self.paths.get(path).is_some_and(|entry| entry.id == id) {
            Some(id)
        } else {
            None
        }
    }
}

fn invalidate_cached(path: &Path) {
    let Some(cache) = JAR_CACHE.get() else {
        return;
    };
    let mut cache = cache.lock();
    if let Some(removed) = cache.paths.remove(path) {
        cache.bytes = cache.bytes.saturating_sub(removed.bytes);
    }
}

#[cfg(windows)]
fn open_handle(path: &Path) -> Option<(File, Metadata)> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    let file = File::options()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .ok()?;
    let metadata = file.metadata().ok()?;
    Some((file, metadata))
}

#[cfg(not(windows))]
fn open_handle(_path: &Path) -> Option<(File, Metadata)> {
    None
}

fn any_class_below(dir: &Path, test: &dyn Fn(&[u8]) -> bool) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let path = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => any_class_below(&path, test),
            _ if path.extension().is_some_and(|x| x == "class") => {
                std::fs::read(&path).is_ok_and(|bytes| test(&bytes))
            }
            _ => false,
        }
    })
}

impl Entry {
    pub(crate) fn open(path: &Path, release: Option<u32>) -> Result<Option<Entry>> {
        let handle = open_handle(path);
        let kind = match &handle {
            Some((_, metadata)) => Some(metadata.file_type()),
            None => std::fs::metadata(path).ok().map(|m| m.file_type()),
        };
        let Some(kind) = kind else {
            invalidate_cached(path);
            return Ok(None);
        };
        if kind.is_dir() {
            return Ok(Some(Entry::Directory(Directory::new(path.to_path_buf()))));
        }
        if !kind.is_file() {
            return Ok(None);
        }
        let opened = match handle {
            Some((file, metadata)) => Zip::from_file(path, file, &metadata),
            None => Zip::open_with_fingerprint(path),
        };
        let (zip, fingerprint) = match opened {
            Ok(opened) => opened,
            Err(e) => {
                invalidate_cached(path);
                return Err(Error::io(e.to_string()));
            }
        };
        let cached = fingerprint
            .and_then(|fingerprint| jar_cache().lock().lookup(path, release, fingerprint));
        if let Some((index, cache_id)) = cached {
            return Ok(Some(Entry::Jar(Arc::new(Jar {
                zip,
                index,
                cache_id: Some(cache_id),
            }))));
        }
        let index = match JarIndex::build(&zip, release, b"") {
            Ok(index) => Arc::new(index),
            Err(error) => {
                invalidate_cached(path);
                return Err(error);
            }
        };
        if let Some(fingerprint) = fingerprint
            && zip.fingerprint() == Some(fingerprint)
        {
            let _ = jar_cache()
                .lock()
                .insert_with_id(path, fingerprint, release, index.clone());
        }
        Ok(Some(Entry::Jar(Arc::new(Jar {
            zip,
            index,
            cache_id: None,
        }))))
    }

    pub(crate) fn open_jmod(path: &Path) -> Result<Entry> {
        let zip = Zip::open(path).map_err(|e| Error::io(e.to_string()))?;
        let index = Arc::new(JarIndex::build(&zip, None, JMOD_CLASSES)?);
        Ok(Entry::Jar(Arc::new(Jar {
            zip,
            index,
            cache_id: None,
        })))
    }

    pub(crate) fn source_root(path: PathBuf, release: Option<u32>) -> Entry {
        let opened = path.is_file().then(|| Entry::open(&path, release));
        match opened.and_then(|entry| entry.ok().flatten()) {
            Some(entry) => entry,
            None => Entry::Directory(Directory::new(path)),
        }
    }

    pub(crate) fn has_sources(&self) -> bool {
        match self {
            Entry::Directory(_) => true,
            Entry::Jar(jar) => !jar.index.source_offsets.is_empty(),
        }
    }

    pub(crate) fn same_root(&self, other: &Entry) -> bool {
        match (self, other) {
            (Entry::Directory(a), Entry::Directory(b)) => Arc::ptr_eq(a, b),
            (Entry::Jar(a), Entry::Jar(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub(crate) fn lists_source_first(&self, name: &str) -> bool {
        let Entry::Jar(jar) = self else {
            return false;
        };
        jar.listed(&format!("{name}.java")) > jar.listed(&format!("{name}.class"))
    }

    pub(crate) fn source(&self, name: &str) -> Option<PathBuf> {
        match self {
            Entry::Directory(dir) => dir.file(&format!("{name}.java")),
            Entry::Jar(jar) => {
                let entry = jar.source_entry(name)?;
                let offset = entry.versioned.then_some(entry.offset);
                let name = format!("{name}.java");
                Some(merapi_span::archived::join(jar.zip.path(), offset, &name))
            }
        }
    }

    pub(crate) fn sources(&self, package: &str) -> Vec<String> {
        match self {
            Entry::Directory(dir) => dir.classes(package, ".java"),
            Entry::Jar(jar) if !jar.index.source_packages.may_contain(package.as_bytes()) => {
                Vec::new()
            }
            Entry::Jar(jar) => {
                let names = jar.sources().keys();
                let mut out: Vec<String> = names
                    .filter(|name| {
                        let (parent, base) = split(name);
                        parent == package && is_listed_class(base)
                    })
                    .map(|name| name.to_string())
                    .collect();
                out.sort();
                out
            }
        }
    }

    pub(crate) fn collect_source_packages(&self, out: &mut Vec<String>) {
        match self {
            Entry::Directory(dir) => collect_packages(dir.path(), dir.path(), "java", out),
            Entry::Jar(jar) => {
                let names = jar.sources().keys().map(|name| split(name).0);
                out.extend(names.filter(|p| !p.is_empty()).map(str::to_string));
            }
        }
    }

    pub(crate) fn has_files(&self, package: &str) -> bool {
        match self {
            Entry::Directory(dir) => dir.has_files(package),
            Entry::Jar(_) => !self.sources(package).is_empty() || self.has_classes(package),
        }
    }

    pub(crate) fn has_resources(&self, package: &str) -> bool {
        match self {
            Entry::Directory(dir) => dir.has_resources(package),
            Entry::Jar(_) => !self.sources(package).is_empty() || self.has_classes(package),
        }
    }

    pub(crate) fn source_modified(&self, name: &str) -> Option<SystemTime> {
        match self {
            Entry::Directory(dir) => file_time(&dir.path().join(format!("{name}.java"))),
            Entry::Jar(jar) => jar.modified(jar.source_entry(name)?.offset),
        }
    }

    pub(crate) fn class_modified(&self, name: &str) -> Option<SystemTime> {
        match self {
            Entry::Directory(dir) => file_time(&dir.path().join(format!("{name}.class"))),
            Entry::Jar(jar) => jar.modified(jar.class_offset(name)?),
        }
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
                    .index
                    .offsets
                    .keys()
                    .filter_map(|name| {
                        if name.starts_with("META-INF/") {
                            return None;
                        }
                        let (package, base) = split(name);
                        if package.is_empty() || base == "module-info" {
                            return None;
                        }
                        Some(package.to_string())
                    })
                    .collect();
                out.extend(jar.index.versioned.keys().filter_map(|name| {
                    if name.starts_with("META-INF/") {
                        return None;
                    }
                    let (package, base) = split(name);
                    if package.is_empty() || base == "module-info" {
                        return None;
                    }
                    Some(package.to_string())
                }));
                out.sort();
                out.dedup();
                out
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        match self {
            Entry::Directory(dir) => dir.path(),
            Entry::Jar(jar) => jar.zip.path(),
        }
    }

    pub(crate) fn has_package_prefix(&self, package: &str) -> bool {
        let prefix = format!("{package}/");
        match self {
            Entry::Directory(dir) => dir.has_package(package),
            Entry::Jar(jar) => jar
                .index
                .packages
                .keys()
                .any(|p| p.as_ref() == package || p.starts_with(&prefix)),
        }
    }

    pub(crate) fn has_classes(&self, package: &str) -> bool {
        match self {
            Entry::Directory(dir) => dir.has_classes(package),
            Entry::Jar(jar) => jar
                .index
                .packages
                .get(package)
                .is_some_and(|classes| !classes.is_empty()),
        }
    }

    pub(crate) fn classes(&self, package: &str) -> Vec<String> {
        match self {
            Entry::Directory(dir) => dir.classes(package, ".class"),
            Entry::Jar(jar) => jar
                .index
                .packages
                .get(package)
                .map(|c| c.iter().map(|n| n.to_string()).collect())
                .unwrap_or_default(),
        }
    }

    pub(crate) fn any_class(&self, test: &dyn Fn(&[u8]) -> bool) -> bool {
        match self {
            Entry::Directory(dir) => any_class_below(dir.path(), test),
            Entry::Jar(jar) => {
                let names = jar.index.offsets.keys().map(|n| &**n);
                let mut names = names.chain(jar.index.versioned.keys().map(|n| &**n));
                names.any(|n| self.read(n).ok().flatten().is_some_and(|b| test(&b)))
            }
        }
    }

    pub(crate) fn contains(&self, internal: &str) -> bool {
        match self {
            Entry::Directory(dir) => dir.contains(&format!("{internal}.class")),
            Entry::Jar(jar) => {
                if jar.index.versioned.contains_key(internal) {
                    return true;
                }
                !internal.starts_with("META-INF/") && jar.index.offsets.contains_key(internal)
            }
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
                let versioned = jar.index.versioned.get(internal);
                let offset = match versioned {
                    Some((offset, _)) => *offset,
                    None => match jar.index.offsets.get(internal) {
                        Some(&offset) => offset,
                        None => return Ok(None),
                    },
                };
                if let Some(bytes) = jar
                    .cache_id
                    .and_then(|id| class_cache().lock().get(id, offset))
                {
                    return Ok(Some(bytes.to_vec()));
                }
                let bytes = jar.zip.read(offset).map_err(|e| {
                    let name = match versioned {
                        Some((_, name)) => name.to_string(),
                        None => format!("{internal}.class"),
                    };
                    Error::io(format!(
                        "{}({name}): {}",
                        jar.zip.path().display(),
                        e.detail()
                    ))
                })?;
                let bytes = bytes.into_owned();
                if let Some(cache_id) = jar.cache_id
                    && bytes.len() <= CLASS_CACHE_BYTES - 64
                {
                    let shared: Arc<[u8]> = Arc::from(bytes.as_slice());
                    class_cache().lock().insert(cache_id, offset, shared);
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

    fn stored_jar(
        dir: &std::path::Path,
        name: &str,
        entries: &[(&str, &[u8])],
    ) -> std::path::PathBuf {
        let path = dir.join(name);
        let file = std::fs::File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (entry, bytes) in entries {
            zip.start_file(*entry, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    fn jar_index(entry: Entry) -> (std::sync::Arc<super::JarIndex>, Vec<String>) {
        let Entry::Jar(jar) = entry else {
            panic!("expected jar");
        };
        let classes = jar
            .index
            .packages
            .get("p")
            .map(|classes| classes.iter().map(|name| name.to_string()).collect())
            .unwrap_or_default();
        (jar.index.clone(), classes)
    }

    #[test]
    fn jar_index_is_shared_and_invalidated_on_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = stored_jar(
            dir.path(),
            "shared.jar",
            &[("p/A.class", b"first"), ("r/readme.txt", b"x")],
        );
        let first = Entry::open(&path, Some(21)).unwrap().unwrap();
        assert_eq!(first.classes("p"), vec!["p/A".to_string()]);
        assert_eq!(
            first.read("p/A").unwrap().as_deref(),
            Some(b"first".as_slice())
        );
        let (first_index, first_classes) = jar_index(first);
        let second = Entry::open(&path, Some(21)).unwrap().unwrap();
        let (second_index, second_classes) = jar_index(second);
        #[cfg(unix)]
        assert!(std::sync::Arc::ptr_eq(&first_index, &second_index));
        assert_eq!(second_classes, first_classes);
        let other_release = Entry::open(&path, Some(11)).unwrap().unwrap();
        let (other_index, _) = jar_index(other_release);
        assert!(!std::sync::Arc::ptr_eq(&first_index, &other_index));

        let replacement = stored_jar(
            dir.path(),
            "replacement.jar",
            &[("p/B.class", b"other"), ("r/readme.txt", b"x")],
        );
        let old_len = std::fs::metadata(&path).unwrap().len();
        let new_len = std::fs::metadata(&replacement).unwrap().len();
        assert_eq!(old_len, new_len);
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::fs::File::options()
            .write(true)
            .open(&replacement)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        std::fs::rename(&replacement, &path).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            modified
        );
        let third = Entry::open(&path, Some(21)).unwrap().unwrap();
        assert_eq!(third.classes("p"), vec!["p/B".to_string()]);
        assert_eq!(third.read("p/A").unwrap(), None);
        assert_eq!(
            third.read("p/B").unwrap().as_deref(),
            Some(b"other".as_slice())
        );
        let (third_index, _) = jar_index(third);
        assert!(!std::sync::Arc::ptr_eq(&first_index, &third_index));
    }

    #[test]
    fn jar_index_is_invalidated_when_rewritten_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = stored_jar(dir.path(), "same.jar", &[("p/A.class", b"first")]);
        for _ in 0..2 {
            let entry = Entry::open(&path, Some(21)).unwrap().unwrap();
            assert_eq!(entry.classes("p"), vec!["p/A".to_string()]);
            assert_eq!(
                entry.read("p/A").unwrap().as_deref(),
                Some(b"first".as_slice())
            );
        }
        let before = std::fs::metadata(&path).unwrap();
        let replacement = stored_jar(dir.path(), "other.jar", &[("p/B.class", b"other")]);
        let bytes = std::fs::read(&replacement).unwrap();
        assert_eq!(bytes.len() as u64, before.len());
        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut file = std::fs::File::options().write(true).open(&path).unwrap();
        file.write_all(&bytes).unwrap();
        file.set_modified(before.modified().unwrap()).unwrap();
        drop(file);
        let after = std::fs::metadata(&path).unwrap();
        assert_eq!(after.len(), before.len());
        assert_eq!(after.modified().unwrap(), before.modified().unwrap());
        let entry = Entry::open(&path, Some(21)).unwrap().unwrap();
        assert_eq!(entry.classes("p"), vec!["p/B".to_string()]);
        assert_eq!(entry.read("p/A").unwrap(), None);
        assert_eq!(
            entry.read("p/B").unwrap().as_deref(),
            Some(b"other".as_slice())
        );
    }

    #[test]
    fn open_entry_keeps_reading_the_file_it_opened() {
        let dir = tempfile::tempdir().unwrap();
        let path = stored_jar(dir.path(), "moved.jar", &[("p/A.class", b"first")]);
        let entry = Entry::open(&path, Some(21)).unwrap().unwrap();
        let replacement = stored_jar(dir.path(), "next.jar", &[("p/B.class", b"other")]);
        std::fs::rename(&path, dir.path().join("old.jar")).unwrap();
        std::fs::rename(&replacement, &path).unwrap();
        assert_eq!(
            entry.read("p/A").unwrap().as_deref(),
            Some(b"first".as_slice())
        );
        let next = Entry::open(&path, Some(21)).unwrap().unwrap();
        assert_eq!(next.classes("p"), vec!["p/B".to_string()]);
    }

    #[test]
    fn class_path_elements_are_classified() {
        let dir = tempfile::tempdir().unwrap();
        let classes = dir.path().join("classes");
        std::fs::create_dir_all(classes.join("p")).unwrap();
        std::fs::write(classes.join("p/A.class"), b"a").unwrap();
        let entry = Entry::open(&classes, Some(21)).unwrap().unwrap();
        assert!(matches!(entry, Entry::Directory(_)));
        assert_eq!(entry.classes("p"), vec!["p/A".to_string()]);
        let jar = stored_jar(dir.path(), "a.jar", &[("p/A.class", b"x")]);
        assert!(matches!(
            Entry::open(&jar, Some(21)),
            Ok(Some(Entry::Jar(_)))
        ));
        assert!(matches!(
            Entry::open(&dir.path().join("missing.jar"), Some(21)),
            Ok(None)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn large_class_paths_reuse_their_jar_indexes() {
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<_> = (0..400)
            .map(|i| stored_jar(dir.path(), &format!("{i}.jar"), &[("p/A.class", b"x")]))
            .collect();
        let open = || {
            paths
                .iter()
                .map(|path| jar_index(Entry::open(path, Some(21)).unwrap().unwrap()).0)
                .collect::<Vec<_>>()
        };
        let first = open();
        let second = open();
        assert!(
            first
                .iter()
                .zip(&second)
                .all(|(first, second)| std::sync::Arc::ptr_eq(first, second))
        );
    }

    #[test]
    fn corrupt_jar_errors_are_not_cached() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.jar");
        std::fs::write(&path, b"not a zip").unwrap();
        let first = match Entry::open(&path, Some(21)) {
            Err(error) => error,
            Ok(_) => panic!("expected error"),
        };
        let second = match Entry::open(&path, Some(21)) {
            Err(error) => error,
            Ok(_) => panic!("expected error"),
        };
        assert_eq!(first, second);
        assert_eq!(first.kind, crate::error::ErrorKind::Io);
        let valid = stored_jar(dir.path(), "bad.jar", &[("p/C.class", b"ok")]);
        let entry = Entry::open(&valid, Some(21)).unwrap().unwrap();
        assert_eq!(entry.classes("p"), vec!["p/C".to_string()]);
        assert_eq!(
            entry.read("p/C").unwrap().as_deref(),
            Some(b"ok".as_slice())
        );
        let saved = std::fs::read(&valid).unwrap();
        let corrupted = dir.path().join("corrupted.jar");
        std::fs::write(&corrupted, vec![0u8; saved.len()]).unwrap();
        std::fs::rename(&corrupted, &valid).unwrap();
        assert!(Entry::open(&valid, Some(21)).is_err());
        let restored = dir.path().join("restored.jar");
        std::fs::write(&restored, saved).unwrap();
        std::fs::rename(&restored, &valid).unwrap();
        let entry = Entry::open(&valid, Some(21)).unwrap().unwrap();
        assert_eq!(entry.classes("p"), vec!["p/C".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn oversized_jar_index_does_not_evict_cache_entries() {
        use std::sync::Arc;

        use super::{Fingerprint, JAR_CACHE_BYTES, JarCache, JarIndex};

        let dir = tempfile::tempdir().unwrap();
        let fingerprint = |file: u32| {
            let path = dir.path().join(file.to_string());
            if !path.exists() {
                std::fs::write(&path, b"x").unwrap();
            }
            Fingerprint::of_path(&path).unwrap()
        };
        assert_eq!(fingerprint(1), fingerprint(1));
        assert_ne!(fingerprint(1), fingerprint(2));
        let index = |bytes| {
            Arc::new(JarIndex {
                offsets: Default::default(),
                packages: Default::default(),
                source_offsets: Default::default(),
                source_packages: Default::default(),
                sources: Default::default(),
                release: None,
                versioned: Default::default(),
                manifest: None,
                bytes,
            })
        };
        let mut cache = JarCache::default();
        cache.insert(
            std::path::Path::new("/keep.jar"),
            fingerprint(1),
            Some(21),
            index(1024),
        );
        let kept_bytes = cache.bytes;
        cache.insert(
            std::path::Path::new("/huge.jar"),
            fingerprint(2),
            Some(21),
            index(JAR_CACHE_BYTES.saturating_add(1)),
        );
        assert_eq!(cache.paths.len(), 1);
        assert_eq!(cache.bytes, kept_bytes);
        assert!(cache.paths.contains_key(std::path::Path::new("/keep.jar")));
        assert!(!cache.paths.contains_key(std::path::Path::new("/huge.jar")));
        let other = cache
            .paths
            .get(std::path::Path::new("/keep.jar"))
            .unwrap()
            .bytes;
        cache.insert(
            std::path::Path::new("/keep.jar"),
            fingerprint(1),
            Some(11),
            index(JAR_CACHE_BYTES.saturating_sub(other).saturating_add(1)),
        );
        assert_eq!(cache.paths.len(), 1);
        assert_eq!(cache.bytes, kept_bytes);
        assert_eq!(
            cache
                .paths
                .get(std::path::Path::new("/keep.jar"))
                .unwrap()
                .views
                .len(),
            1
        );
    }

    #[test]
    fn jar_index_memory_tracks_long_names() {
        let dir = tempfile::tempdir().unwrap();
        let short = stored_jar(dir.path(), "short.jar", &[("p/A.class", b"x")]);
        let long_name = format!("p/{}.class", "a".repeat(4096));
        let long = stored_jar(dir.path(), "long.jar", &[(&long_name, b"x")]);
        let Entry::Jar(short_jar) = Entry::open(&short, Some(21)).unwrap().unwrap() else {
            panic!("expected jar");
        };
        let Entry::Jar(long_jar) = Entry::open(&long, Some(21)).unwrap().unwrap() else {
            panic!("expected jar");
        };
        let longer = long_name.len() - "p/A.class".len();
        assert_eq!(long_jar.index.bytes, short_jar.index.bytes + longer);
        let versioned = |name: &str, class: &str| {
            let entry = format!("META-INF/versions/9/p/{class}.class");
            let manifest = b"Manifest-Version: 1.0\r\nMulti-Release: true\r\n\r\n";
            let path = stored_jar(
                dir.path(),
                name,
                &[("META-INF/MANIFEST.MF", manifest), (&entry, b"x")],
            );
            jar_index(Entry::open(&path, Some(21)).unwrap().unwrap()).0
        };
        let short_index = versioned("short-versioned.jar", "A");
        let long_index = versioned("long-versioned.jar", &"a".repeat(4096));
        assert_eq!(short_index.versioned.len(), 1);
        assert_eq!(long_index.bytes, short_index.bytes + 3 * 4095);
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
        let dirs = [super::Entry::Directory(dir)];
        assert_eq!(
            super::find_source(&dirs, "a/type/Quantite"),
            Some(std::path::PathBuf::from("/merapi-unlisted-root").join("a/type/Quantite.java"))
        );
        assert_eq!(super::find_source(&dirs, "a/type/quantite"), None);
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
        let dirs = [super::Entry::Directory(super::Directory::new(
            root.to_path_buf(),
        ))];
        assert_eq!(
            super::find_source(&dirs, "a/type/Quantite"),
            Some(root.join("a/type/Quantite.java"))
        );
        assert_eq!(super::find_source(&dirs, "a/type/quantite"), None);
        let entry = dirs[0].clone();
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
            dirs[0].sources("a/type"),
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
