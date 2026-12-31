use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use crate::ctsym::{CtSym, ReleaseIndex, UNNAMED};
use crate::error::{Error, Result};
use crate::jimage::{JImage, LocationKind};
use crate::mutf8;

#[derive(Clone, Debug)]
pub struct ClassData<'a> {
    pub module: Option<Cow<'a, str>>,
    pub bytes: Cow<'a, [u8]>,
}

#[derive(Clone, Debug)]
pub struct Platform {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    java_home: PathBuf,
    release: Option<u32>,
    backend: Backend,
    preview: bool,
    current_release: bool,
    symbol_file: bool,
}

enum Backend {
    Image {
        image: Arc<JImage>,
        modules: Option<Vec<String>>,
    },
    CtSym {
        ctsym: Arc<CtSym>,
        release: u32,
        candidates: Arc<Vec<u32>>,
        index: OnceLock<std::result::Result<Arc<ReleaseIndex>, Error>>,
    },
}

impl std::fmt::Debug for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Backend::Image { image, modules } => f
                .debug_struct("Image")
                .field("image", image)
                .field("modules", modules)
                .finish(),
            Backend::CtSym { ctsym, release, .. } => f
                .debug_struct("CtSym")
                .field("ctsym", ctsym)
                .field("release", release)
                .finish(),
        }
    }
}

fn modules_path(java_home: &Path) -> PathBuf {
    java_home.join("lib").join("modules")
}

fn ct_sym_path(java_home: &Path) -> PathBuf {
    java_home.join("lib").join("ct.sym")
}

fn jdk_feature(java_home: &Path) -> Option<u32> {
    let release = std::fs::read_to_string(java_home.join("release")).ok()?;
    let version = release
        .lines()
        .find_map(|line| line.strip_prefix("JAVA_VERSION="))?
        .trim()
        .trim_matches('"');
    let mut parts = version.split(['.', '_', '-', '+']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

fn known_releases(java_home: &Path, releases: Vec<u32>) -> Vec<u32> {
    match jdk_feature(java_home) {
        Some(max) => releases.into_iter().filter(|&r| r <= max).collect(),
        None => releases,
    }
}

fn is_hidden_package(package: &str) -> bool {
    static HIDDEN: OnceLock<Vec<&str>> = OnceLock::new();
    HIDDEN
        .get_or_init(|| include_str!("hidden_packages.txt").lines().collect())
        .binary_search(&package)
        .is_ok()
}

fn split_package(internal: &str) -> &str {
    internal.rfind('/').map_or("", |slash| &internal[..slash])
}

impl Platform {
    pub fn current(java_home: impl AsRef<Path>) -> Result<Platform> {
        Platform::current_with_preview(java_home, false)
    }

    pub fn current_with_preview(java_home: impl AsRef<Path>, preview: bool) -> Result<Platform> {
        let java_home = java_home.as_ref();
        let image = JImage::open_shared(&modules_path(java_home))?;
        let mut platform = Platform::new(
            java_home,
            None,
            Backend::Image {
                image,
                modules: None,
            },
        );
        if let Some(inner) = Arc::get_mut(&mut platform.inner) {
            inner.preview = preview;
        }
        Ok(platform)
    }

    pub fn as_current_release(mut self) -> Platform {
        if let Some(inner) = Arc::get_mut(&mut self.inner) {
            inner.current_release = true;
        }
        self
    }

    pub fn with_symbol_file(mut self) -> Platform {
        if let Some(inner) = Arc::get_mut(&mut self.inner) {
            inner.symbol_file = true;
        }
        self
    }

    fn hides(&self, package: &str) -> bool {
        self.inner.symbol_file && is_hidden_package(package)
    }

    pub fn release(java_home: impl AsRef<Path>, release: u32) -> Result<Platform> {
        let java_home = java_home.as_ref();
        let ctsym = CtSym::open_shared(&ct_sym_path(java_home))?;
        let candidates = ctsym.release_candidates(release)?;
        let supported = known_releases(java_home, ctsym.supported_releases()?);
        if !supported.contains(&release) {
            return Err(Error::UnsupportedRelease { release, supported });
        }
        if release >= 9
            && let Some(listed) = ctsym.system_modules(release)?
        {
            let image = JImage::open_shared(&modules_path(java_home))?;
            let mut modules: Vec<String> = listed
                .into_iter()
                .filter(|m| matches!(image.find(&format!("/modules/{m}")), Ok(Some(_))))
                .collect();
            modules.sort();
            modules.dedup();
            return Ok(Platform::new(
                java_home,
                Some(release),
                Backend::Image {
                    image,
                    modules: Some(modules),
                },
            ));
        }
        Ok(Platform::new(
            java_home,
            Some(release),
            Backend::CtSym {
                ctsym,
                release,
                candidates,
                index: OnceLock::new(),
            },
        ))
    }

    pub fn supported_releases(java_home: impl AsRef<Path>) -> Result<Vec<u32>> {
        let java_home = java_home.as_ref();
        let ctsym = CtSym::open_shared(&ct_sym_path(java_home))?;
        Ok(known_releases(java_home, ctsym.supported_releases()?))
    }

    fn new(java_home: &Path, release: Option<u32>, backend: Backend) -> Platform {
        Platform {
            inner: Arc::new(Inner {
                java_home: java_home.to_path_buf(),
                release,
                backend,
                preview: false,
                current_release: false,
                symbol_file: false,
            }),
        }
    }

    pub fn java_home(&self) -> &Path {
        &self.inner.java_home
    }

    pub fn release_number(&self) -> Option<u32> {
        self.inner.release
    }

    pub fn current_release(&self) -> bool {
        self.inner.current_release
    }

    pub fn release_module_info(&self, module: &str, release: u32) -> Option<Vec<u8>> {
        let ctsym = CtSym::open_shared(&ct_sym_path(&self.inner.java_home)).ok()?;
        let candidates = ctsym.release_candidates(release).ok()?;
        let index = ctsym
            .release_index_shared(release, candidates.as_slice())
            .ok()?;
        let id = index.module_id(module)?;
        let central = (*index.module_info.get(id as usize)?)?;
        ctsym.read(central).ok().map(Cow::into_owned)
    }

    pub fn image(&self) -> Option<&JImage> {
        match &self.inner.backend {
            Backend::Image { image, .. } => Some(image.as_ref()),
            Backend::CtSym { .. } => None,
        }
    }

    pub fn is_modular(&self) -> bool {
        match &self.inner.backend {
            Backend::Image { .. } => true,
            Backend::CtSym { release, .. } => *release >= 9,
        }
    }

    fn index(&self) -> Result<Option<(&CtSym, &ReleaseIndex)>> {
        match &self.inner.backend {
            Backend::Image { .. } => Ok(None),
            Backend::CtSym {
                ctsym,
                release,
                candidates,
                index,
            } => index
                .get_or_init(|| ctsym.release_index_shared(*release, candidates.as_slice()))
                .as_ref()
                .map(|index| Some((ctsym.as_ref(), &**index)))
                .map_err(Error::duplicate),
        }
    }

    fn allowed(filter: &Option<Vec<String>>, module: &str) -> bool {
        filter
            .as_ref()
            .is_none_or(|modules| modules.binary_search_by(|m| m.as_str().cmp(module)).is_ok())
    }

    fn allowed_bytes(filter: &Option<Vec<String>>, module: &[u8]) -> bool {
        match filter {
            None => true,
            Some(_) => Platform::allowed(filter, &mutf8::decode(module)),
        }
    }

    pub fn modules(&self) -> Result<Vec<String>> {
        if let Backend::Image { image, modules } = &self.inner.backend {
            if let Some(modules) = modules {
                return Ok(modules.clone());
            }
            let mut all: Vec<String> = image.modules()?.into_iter().map(Cow::into_owned).collect();
            all.sort();
            return Ok(all);
        }
        let Some((_, index)) = self.index()? else {
            return Ok(Vec::new());
        };
        let mut all: Vec<String> = index.modules.iter().map(|m| m.to_string()).collect();
        all.sort();
        Ok(all)
    }

    pub fn module_info(&self, module: &str) -> Result<Option<Cow<'_, [u8]>>> {
        if let Backend::Image { image, modules } = &self.inner.backend {
            if !Platform::allowed(modules, module) {
                return Ok(None);
            }
            return match image.find_resource(module, "module-info.class")? {
                Some(location) => image.read(&location).map(Some),
                None => Ok(None),
            };
        }
        let Some((ctsym, index)) = self.index()? else {
            return Ok(None);
        };
        match index
            .module_id(module)
            .and_then(|id| index.module_info[id as usize])
        {
            Some(central) => ctsym.read(central).map(Some),
            None => Ok(None),
        }
    }

    pub fn packages(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        if let Backend::Image { image, modules } = &self.inner.backend {
            for package in image.packages()? {
                let entries = image.package_link_entries(&package)?;
                let mut has_resources = false;
                for entry in entries.iter() {
                    let module = image.string_bytes(entry.module)?;
                    if entry.has_resources && Platform::allowed_bytes(modules, module) {
                        has_resources = true;
                    }
                }
                let package = package.replace('.', "/");
                if has_resources && !self.hides(&package) {
                    out.push(package);
                }
            }
        } else if let Some((_, index)) = self.index()? {
            out.extend(
                index
                    .packages
                    .iter()
                    .filter(|p| !p.classes.is_empty())
                    .map(|p| p.name.to_string()),
            );
        }
        out.sort();
        Ok(out)
    }

    pub fn package_modules(&self, package: &str) -> Result<Vec<String>> {
        if let Backend::Image { image, modules } = &self.inner.backend {
            let dotted = package.replace('/', ".");
            let entries = image.package_link_entries(&dotted)?;
            let mut out = Vec::new();
            for entry in entries.iter() {
                let module = mutf8::decode(image.string_bytes(entry.module)?);
                if entry.has_resources && Platform::allowed(modules, &module) {
                    out.push(module.into_owned());
                }
            }
            out.sort();
            return Ok(out);
        }
        let Some((_, index)) = self.index()? else {
            return Ok(Vec::new());
        };
        let mut out: Vec<String> = index
            .package(package)
            .map(|p| {
                p.modules
                    .iter()
                    .map(|&m| index.modules[m as usize].to_string())
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        Ok(out)
    }

    pub fn classes(&self, module: Option<&str>, package: &str) -> Result<Vec<String>> {
        let mut out = Vec::new();
        if module.is_none() && self.hides(package) {
            return Ok(out);
        }
        if let Backend::Image {
            image,
            modules: filter,
        } = &self.inner.backend
        {
            let modules = match module {
                Some(m) => vec![m.to_string()],
                None => self.package_modules(package)?,
            };
            for m in modules {
                if !Platform::allowed(filter, &m) {
                    continue;
                }
                let mut directory = String::with_capacity(m.len() + package.len() + 10);
                directory.push_str("/modules/");
                directory.push_str(&m);
                if !package.is_empty() {
                    directory.push('/');
                    directory.push_str(package);
                }
                for child in image.directory(&directory)?.unwrap_or_default() {
                    if child.kind()? != LocationKind::Resource || !child.has_extension("class")? {
                        continue;
                    }
                    let base = child.base()?;
                    if base == "module-info" {
                        continue;
                    }
                    if package.is_empty() {
                        out.push(base.into_owned());
                    } else {
                        let mut name = String::with_capacity(package.len() + 1 + base.len());
                        name.push_str(package);
                        name.push('/');
                        name.push_str(&base);
                        out.push(name);
                    }
                }
            }
        } else if let Some((ctsym, index)) = self.index()? {
            let wanted = match module {
                Some(m) => match index.module_id(m) {
                    Some(id) => Some(id),
                    None => return Ok(out),
                },
                None => None,
            };
            if let Some(p) = index.package(package) {
                for &class in &p.classes {
                    let entry = &index.entries[class as usize];
                    if wanted.is_some_and(|w| w != entry.module) {
                        continue;
                    }
                    let name = index.relative_name(ctsym.entry_name(entry.central)?);
                    out.push(String::from_utf8_lossy(name).into_owned());
                }
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    pub fn class(&self, module: &str, internal_name: &str) -> Result<Option<Cow<'_, [u8]>>> {
        if let Backend::Image { image, modules } = &self.inner.backend {
            if !Platform::allowed(modules, module) {
                return Ok(None);
            }
            if self.inner.preview
                && let Some(location) = image.find_class_resource(module, internal_name, true)?
            {
                return image.read(&location).map(Some);
            }
            return match image.find_class_resource(module, internal_name, false)? {
                Some(location) => image.read(&location).map(Some),
                None => Ok(None),
            };
        }
        let Some((ctsym, index)) = self.index()? else {
            return Ok(None);
        };
        let Some(entry) = index.find(ctsym, internal_name)? else {
            return Ok(None);
        };
        if entry.module == UNNAMED || *index.modules[entry.module as usize] != *module {
            return Ok(None);
        }
        ctsym.read(entry.central).map(Some)
    }

    pub fn class_file_name(&self, module: &str, internal_name: &str) -> String {
        if let Backend::Image { .. } = &self.inner.backend {
            if self.inner.current_release {
                return format!("/@/{module}/{internal_name}.sig");
            }
            return format!("/modules/{module}/{internal_name}.class");
        }
        let found = self.index().ok().flatten().and_then(|(ctsym, index)| {
            let entry = index.find(ctsym, internal_name).ok().flatten()?;
            let name = ctsym.entry_name(entry.central).ok()?;
            Some(format!("/{}", String::from_utf8_lossy(name)))
        });
        found.unwrap_or_else(|| format!("/{module}/{internal_name}.sig"))
    }

    pub fn find_class(&self, internal_name: &str) -> Result<Option<ClassData<'_>>> {
        if self.hides(split_package(internal_name)) {
            return Ok(None);
        }
        if let Backend::Image { image, modules } = &self.inner.backend {
            let package = split_package(internal_name).replace('/', ".");
            let entries = image.package_link_entries(&package)?;
            for entry in entries.iter() {
                image.string_bytes(entry.module)?;
            }
            for entry in entries.iter() {
                if !entry.has_resources {
                    continue;
                }
                let module = mutf8::decode(image.string_bytes(entry.module)?);
                if !Platform::allowed(modules, &module) {
                    continue;
                }
                if let Some(bytes) = self.class(&module, internal_name)? {
                    return Ok(Some(ClassData {
                        module: Some(module),
                        bytes,
                    }));
                }
            }
            return Ok(None);
        }
        let Some((ctsym, index)) = self.index()? else {
            return Ok(None);
        };
        let Some(entry) = index.find(ctsym, internal_name)? else {
            return Ok(None);
        };
        let module = (entry.module != UNNAMED)
            .then(|| Cow::Borrowed(&*index.modules[entry.module as usize]));
        Ok(Some(ClassData {
            module,
            bytes: ctsym.read(entry.central)?,
        }))
    }
}
