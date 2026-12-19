use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use std::hash::Hasher;

use rustc_hash::{FxHashMap, FxHasher};

use crate::classfile;
use crate::error::{Error, Result};
use crate::mutf8;
use crate::zip::{Fingerprint, Zip};

pub(crate) const UNNAMED: u32 = u32::MAX;
const PREVIEW_CODE: char = '@';
const MIN_KNOWN_TARGET: u32 = 5;
const MODULES_SUFFIX: &str = "-modules";
const SIG: &[u8] = b".sig";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Modern,
    Legacy,
}

struct Sections {
    names: Vec<Box<str>>,
    layout: Layout,
    system_modules: Vec<(Box<str>, u32)>,
}

struct CachedCtSym {
    fingerprint: Fingerprint,
    ctsym: Arc<CtSym>,
    used: u64,
}

#[derive(Default)]
struct CtSymCache {
    paths: FxHashMap<PathBuf, CachedCtSym>,
    tick: u64,
}

static CTSYM_CACHE: OnceLock<Mutex<CtSymCache>> = OnceLock::new();
const CTSYM_CACHE_PATHS: usize = 4;

fn ctsym_cache() -> &'static Mutex<CtSymCache> {
    CTSYM_CACHE.get_or_init(|| Mutex::new(CtSymCache::default()))
}

pub struct CtSym {
    zip: Zip,
    sections: OnceLock<std::result::Result<Sections, Error>>,
    candidates: Mutex<FxHashMap<Box<str>, Arc<Vec<u32>>>>,
    indexes: Mutex<Vec<(u32, Arc<ReleaseIndex>)>>,
}

impl std::fmt::Debug for CtSym {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CtSym")
            .field("path", &self.zip.path())
            .finish()
    }
}

pub(crate) fn release_code(release: u32) -> String {
    let mut digits = Vec::new();
    let mut n = release;
    loop {
        digits.push(std::char::from_digit(n % 36, 36).unwrap_or('0'));
        n /= 36;
        if n == 0 {
            break;
        }
    }
    digits.iter().rev().collect::<String>().to_uppercase()
}

fn section_matches(section: &str, code: &str) -> bool {
    section.contains(code) && !section.contains('-')
}

fn split_first(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let slash = bytes.iter().position(|&b| b == b'/')?;
    Some((&bytes[..slash], &bytes[slash + 1..]))
}

fn key(bytes: &[u8]) -> u64 {
    let mut hasher = FxHasher::default();
    hasher.write(bytes);
    hasher.finish()
}

impl CtSym {
    pub fn open(path: impl AsRef<Path>) -> Result<CtSym> {
        Ok(CtSym {
            zip: Zip::open(path.as_ref())?,
            sections: OnceLock::new(),
            candidates: Mutex::new(FxHashMap::default()),
            indexes: Mutex::new(Vec::new()),
        })
    }

    pub(crate) fn open_shared(path: &Path) -> Result<Arc<CtSym>> {
        let fingerprint = std::fs::metadata(path)
            .ok()
            .and_then(|metadata| Fingerprint::of(&metadata));
        if let Some(fingerprint) = fingerprint
            && let Ok(mut cache) = ctsym_cache().lock()
        {
            cache.tick = cache.tick.wrapping_add(1);
            let tick = cache.tick;
            if cache
                .paths
                .get(path)
                .is_some_and(|entry| entry.fingerprint == fingerprint)
            {
                let entry = cache.paths.get_mut(path).unwrap();
                entry.used = tick;
                return Ok(entry.ctsym.clone());
            }
            cache.paths.remove(path);
        }
        let ctsym = Arc::new(CtSym::open(path)?);
        if let Some(fingerprint) = fingerprint {
            let after = std::fs::metadata(path)
                .ok()
                .and_then(|metadata| Fingerprint::of(&metadata));
            if after == Some(fingerprint)
                && let Ok(mut cache) = ctsym_cache().lock()
            {
                cache.tick = cache.tick.wrapping_add(1);
                let tick = cache.tick;
                if cache
                    .paths
                    .get(path)
                    .is_some_and(|entry| entry.fingerprint != fingerprint)
                {
                    cache.paths.remove(path);
                }
                cache.paths.insert(
                    path.to_path_buf(),
                    CachedCtSym {
                        fingerprint,
                        ctsym: ctsym.clone(),
                        used: tick,
                    },
                );
                while cache.paths.len() > CTSYM_CACHE_PATHS {
                    let Some(oldest) = cache
                        .paths
                        .iter()
                        .min_by_key(|(_, entry)| entry.used)
                        .map(|(path, _)| path.clone())
                    else {
                        break;
                    };
                    cache.paths.remove(&oldest);
                }
            }
        }
        Ok(ctsym)
    }

    pub fn path(&self) -> &Path {
        self.zip.path()
    }

    fn sections(&self) -> Result<&Sections> {
        self.sections
            .get_or_init(|| self.scan(None).map(|(sections, _)| sections))
            .as_ref()
            .map_err(Error::duplicate)
    }

    fn scan(&self, code: Option<&str>) -> Result<(Sections, Vec<u32>)> {
        let mut names: Vec<Box<str>> = Vec::new();
        let mut system_modules = Vec::new();
        let mut layout = Layout::Modern;
        let mut candidates = Vec::new();
        let legacy_modules = code.map(|c| format!("{c}{MODULES_SUFFIX}"));
        let mut last: Option<&[u8]> = None;
        let mut keep = false;
        self.zip.scan_names(|central, name| {
            let Some((section, rest)) = split_first(name) else {
                return;
            };
            if last != Some(section) {
                last = Some(section);
                let text = String::from_utf8_lossy(section);
                keep = code.is_some_and(|c| section_matches(&text, c))
                    || legacy_modules.as_deref() == Some(&*text);
                if section != b"META-INF" && !names.iter().any(|n| **n == *text) {
                    if text.ends_with(MODULES_SUFFIX) {
                        layout = Layout::Legacy;
                    }
                    names.push(text.into());
                }
            }
            if rest == b"system-modules" {
                system_modules.push((String::from_utf8_lossy(section).into(), central));
            } else if keep && !rest.is_empty() && !rest.ends_with(b"/") {
                candidates.push(central);
            }
        })?;
        Ok((
            Sections {
                names,
                layout,
                system_modules,
            },
            candidates,
        ))
    }

    pub(crate) fn release_candidates(&self, release: u32) -> Result<Arc<Vec<u32>>> {
        let code = release_code(release);
        let cached = self
            .candidates
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(code.as_str())
            .cloned();
        if let Some(candidates) = cached {
            return Ok(candidates);
        }
        let (sections, candidates) = self.scan(Some(&code))?;
        let _ = self.sections.set(Ok(sections));
        let candidates = Arc::new(candidates);
        if code.len() != 1 || candidates.is_empty() {
            return Ok(candidates);
        }
        self.candidates
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(code.into_boxed_str(), candidates.clone());
        Ok(candidates)
    }

    pub fn section_names(&self) -> Result<Vec<String>> {
        Ok(self
            .sections()?
            .names
            .iter()
            .map(|n| n.to_string())
            .collect())
    }

    pub fn layout(&self) -> Result<Layout> {
        Ok(self.sections()?.layout)
    }

    pub fn supported_releases(&self) -> Result<Vec<u32>> {
        let mut releases: Vec<u32> = Vec::new();
        for section in &self.sections()?.names {
            if section.contains('-') {
                continue;
            }
            for c in section.chars() {
                if c == PREVIEW_CODE {
                    continue;
                }
                if let Some(release) = c.to_digit(36).filter(|&r| r >= MIN_KNOWN_TARGET)
                    && !releases.contains(&release)
                {
                    releases.push(release);
                }
            }
        }
        releases.sort_unstable();
        Ok(releases)
    }

    pub fn system_modules(&self, release: u32) -> Result<Option<Vec<String>>> {
        let code = release_code(release);
        let sections = self.sections()?;
        let found = match sections.layout {
            Layout::Modern => sections
                .system_modules
                .iter()
                .find(|(section, _)| **section == *code),
            Layout::Legacy => sections
                .system_modules
                .iter()
                .find(|(section, _)| section_matches(section, &code)),
        };
        let Some(&(_, central)) = found else {
            return Ok(None);
        };
        let content = self.zip.read(central)?;
        Ok(Some(
            String::from_utf8_lossy(&content)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect(),
        ))
    }

    pub(crate) fn read(&self, central: u32) -> Result<Cow<'_, [u8]>> {
        self.zip.read(central)
    }

    pub(crate) fn entry_name(&self, central: u32) -> Result<&[u8]> {
        Ok(self.zip.entry_at(central as usize)?.name)
    }

    pub(crate) fn release_index_shared(
        &self,
        release: u32,
        candidates: &[u32],
    ) -> Result<Arc<ReleaseIndex>> {
        if let Some(index) = self
            .indexes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|(r, _)| *r == release)
            .map(|(_, index)| index.clone())
        {
            return Ok(index);
        }
        let index = Arc::new(self.release_index(release, candidates)?);
        let mut indexes = self
            .indexes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, existing)) = indexes.iter().find(|(r, _)| *r == release) {
            return Ok(existing.clone());
        }
        indexes.insert(0, (release, index.clone()));
        indexes.truncate(4);
        Ok(index)
    }

    fn release_index(&self, release: u32, candidates: &[u32]) -> Result<ReleaseIndex> {
        let layout = self.sections()?.layout;
        let modular = release >= 9;
        let legacy_modules = if layout == Layout::Legacy && modular {
            format!("{}{MODULES_SUFFIX}", release_code(release))
        } else {
            String::new()
        };
        let mut index = ReleaseIndex {
            layout,
            modules: Vec::new(),
            module_info: Vec::new(),
            classes: FxHashMap::with_capacity_and_hasher(8192, Default::default()),
            collisions: Vec::new(),
            entries: Vec::new(),
            packages: Vec::new(),
            package_ids: FxHashMap::default(),
        };
        let mut module_ids: HashMap<Vec<u8>, u32> = HashMap::new();
        let mut last_section: Option<&[u8]> = None;
        let mut last_legacy_modules = false;
        let mut last_dash = false;
        let mut last_module: (&[u8], u32) = (b"", UNNAMED);
        let mut last_package: Option<(&[u8], u32)> = None;
        for &central in candidates {
            let Some((section, rest)) = split_first(self.entry_name(central)?) else {
                continue;
            };
            if last_section != Some(section) {
                last_section = Some(section);
                last_legacy_modules = section == legacy_modules.as_bytes();
                last_dash = section.contains(&b'-');
            }
            if last_legacy_modules {
                if let Some((module, b"module-info.sig")) = split_first(rest) {
                    let id = index.intern_module(&mut module_ids, module);
                    index.module_info[id as usize] = Some(central);
                }
                continue;
            }
            if last_dash {
                continue;
            }
            let (module, path) = match layout {
                Layout::Modern => match split_first(rest) {
                    Some(pair) => pair,
                    None => continue,
                },
                Layout::Legacy => (&b""[..], rest),
            };
            let Some(internal) = path.strip_suffix(SIG) else {
                continue;
            };
            let module_id = if layout == Layout::Modern && modular {
                if module != last_module.0 {
                    last_module = (module, index.intern_module(&mut module_ids, module));
                }
                last_module.1
            } else {
                UNNAMED
            };
            if internal == b"module-info" {
                if module_id != UNNAMED && index.module_info[module_id as usize].is_none() {
                    index.module_info[module_id as usize] = Some(central);
                }
                continue;
            }
            let package = match internal.iter().rposition(|&b| b == b'/') {
                Some(slash) => &internal[..slash],
                None => &b""[..],
            };
            let package_id = match last_package {
                Some((name, id)) if name == package => id,
                _ => {
                    let id = index.intern_package(package);
                    last_package = Some((package, id));
                    id
                }
            };
            index.add_class(self, internal, module_id, package_id, central)?;
        }
        if layout == Layout::Legacy && modular {
            index.assign_legacy_modules(self)?;
        }
        for package in &mut index.packages {
            package.modules.sort_unstable();
            package.modules.dedup();
        }
        Ok(index)
    }
}

pub(crate) struct ClassEntry {
    pub(crate) central: u32,
    pub(crate) module: u32,
}

pub(crate) struct PackageEntry {
    pub(crate) name: Box<str>,
    pub(crate) modules: Vec<u32>,
    pub(crate) classes: Vec<u32>,
}

pub(crate) struct ReleaseIndex {
    layout: Layout,
    pub(crate) modules: Vec<Box<str>>,
    pub(crate) module_info: Vec<Option<u32>>,
    classes: FxHashMap<u64, u32>,
    collisions: Vec<(u64, u32)>,
    pub(crate) entries: Vec<ClassEntry>,
    pub(crate) packages: Vec<PackageEntry>,
    package_ids: FxHashMap<u64, Vec<u32>>,
}

impl ReleaseIndex {
    fn intern_module(&mut self, ids: &mut HashMap<Vec<u8>, u32>, module: &[u8]) -> u32 {
        if let Some(&id) = ids.get(module) {
            return id;
        }
        let id = self.modules.len() as u32;
        self.modules.push(mutf8::decode(module).into());
        self.module_info.push(None);
        ids.insert(module.to_vec(), id);
        id
    }

    fn intern_package(&mut self, package: &[u8]) -> u32 {
        let name = mutf8::decode(package);
        let candidates = self.package_ids.entry(key(package)).or_default();
        if let Some(&id) = candidates
            .iter()
            .find(|&&id| *self.packages[id as usize].name == *name)
        {
            return id;
        }
        let id = self.packages.len() as u32;
        self.packages.push(PackageEntry {
            name: name.into(),
            modules: Vec::new(),
            classes: Vec::new(),
        });
        candidates.push(id);
        id
    }

    fn add_class(
        &mut self,
        ctsym: &CtSym,
        internal: &[u8],
        module: u32,
        package: u32,
        central: u32,
    ) -> Result<()> {
        let hash = key(internal);
        let id = self.entries.len() as u32;
        match self.classes.entry(hash) {
            Entry::Vacant(slot) => {
                slot.insert(id);
            }
            Entry::Occupied(slot) => {
                let existing = *slot.get();
                if self.entry_has_name(ctsym, existing, internal)? {
                    return Ok(());
                }
                for &(h, e) in &self.collisions {
                    if h == hash && self.entry_has_name(ctsym, e, internal)? {
                        return Ok(());
                    }
                }
                self.collisions.push((hash, id));
            }
        }
        self.entries.push(ClassEntry { central, module });
        let package = &mut self.packages[package as usize];
        package.classes.push(id);
        if module != UNNAMED && package.modules.last() != Some(&module) {
            package.modules.push(module);
        }
        Ok(())
    }

    pub(crate) fn relative_name<'a>(&self, full: &'a [u8]) -> &'a [u8] {
        let Some((_, rest)) = split_first(full) else {
            return full;
        };
        let rest = match self.layout {
            Layout::Modern => split_first(rest).map_or(rest, |(_, path)| path),
            Layout::Legacy => rest,
        };
        rest.strip_suffix(SIG).unwrap_or(rest)
    }

    fn entry_has_name(&self, ctsym: &CtSym, id: u32, internal: &[u8]) -> Result<bool> {
        let full = ctsym.entry_name(self.entries[id as usize].central)?;
        Ok(self.relative_name(full) == internal)
    }

    pub(crate) fn find(&self, ctsym: &CtSym, internal: &str) -> Result<Option<&ClassEntry>> {
        let bytes = mutf8::encode(internal);
        let hash = key(&bytes);
        let Some(&first) = self.classes.get(&hash) else {
            return Ok(None);
        };
        if self.entry_has_name(ctsym, first, &bytes)? {
            return Ok(Some(&self.entries[first as usize]));
        }
        for &(h, id) in &self.collisions {
            if h == hash && self.entry_has_name(ctsym, id, &bytes)? {
                return Ok(Some(&self.entries[id as usize]));
            }
        }
        Ok(None)
    }

    pub(crate) fn package(&self, name: &str) -> Option<&PackageEntry> {
        let bytes = mutf8::encode(name);
        self.package_ids
            .get(&key(&bytes))?
            .iter()
            .map(|&id| &self.packages[id as usize])
            .find(|p| *p.name == *name)
    }

    pub(crate) fn module_id(&self, module: &str) -> Option<u32> {
        self.modules
            .iter()
            .position(|m| **m == *module)
            .map(|i| i as u32)
    }

    fn assign_legacy_modules(&mut self, ctsym: &CtSym) -> Result<()> {
        let mut owner: HashMap<Box<str>, u32> = HashMap::new();
        for (id, info) in self.module_info.iter().enumerate() {
            let Some(central) = info else {
                continue;
            };
            let bytes = ctsym.read(*central)?;
            let exports = classfile::module_exports(&bytes).ok_or_else(|| {
                Error::format(
                    ctsym.path(),
                    format!("invalid module-info for {}", self.modules[id]),
                )
            })?;
            for package in exports {
                owner.entry(package.into()).or_insert(id as u32);
            }
        }
        for package in &mut self.packages {
            let module = owner.get(&package.name).copied().unwrap_or(UNNAMED);
            if module != UNNAMED {
                package.modules.push(module);
            }
            for &class in &package.classes {
                self.entries[class as usize].module = module;
            }
        }
        Ok(())
    }
}
