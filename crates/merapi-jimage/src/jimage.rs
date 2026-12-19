use std::borrow::Cow;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use memmap2::Mmap;
use rustc_hash::FxHashMap;

use crate::decompress;
use crate::error::{Error, Result};
use crate::mutf8;
use crate::zip::Fingerprint;

pub const MAGIC: u32 = 0xCAFE_DADA;
pub(crate) const MAX_RESOURCE_SIZE: u64 = i32::MAX as u64;
const HEADER_SIZE: usize = 28;
const SUPPORTED_MAJOR: u16 = 1;

const ATTRIBUTE_MODULE: usize = 1;
const ATTRIBUTE_PARENT: usize = 2;
const ATTRIBUTE_BASE: usize = 3;
const ATTRIBUTE_EXTENSION: usize = 4;
const ATTRIBUTE_OFFSET: usize = 5;
const ATTRIBUTE_COMPRESSED: usize = 6;
const ATTRIBUTE_UNCOMPRESSED: usize = 7;
const ATTRIBUTE_PREVIEW_FLAGS: usize = 8;
const ATTRIBUTE_COUNT: usize = 9;

const PKG_HAS_NORMAL_VERSION: u32 = 0x2;
const PKG_HAS_RESOURCES: u32 = 0x4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteOrder {
    Little,
    Big,
}

impl ByteOrder {
    fn u32(self, bytes: [u8; 4]) -> u32 {
        match self {
            ByteOrder::Little => u32::from_le_bytes(bytes),
            ByteOrder::Big => u32::from_be_bytes(bytes),
        }
    }

    fn u64(self, bytes: [u8; 8]) -> u64 {
        match self {
            ByteOrder::Little => u64::from_le_bytes(bytes),
            ByteOrder::Big => u64::from_be_bytes(bytes),
        }
    }

    pub(crate) fn read_u32(self, data: &[u8], at: usize) -> Option<u32> {
        let bytes = data.get(at..at.checked_add(4)?)?;
        Some(self.u32(bytes.try_into().ok()?))
    }

    pub(crate) fn read_u64(self, data: &[u8], at: usize) -> Option<u64> {
        let bytes = data.get(at..at.checked_add(8)?)?;
        Some(self.u64(bytes.try_into().ok()?))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub major_version: u16,
    pub minor_version: u16,
    pub flags: u32,
    pub resource_count: u32,
    pub table_length: u32,
    pub locations_size: u32,
    pub strings_size: u32,
}

impl Header {
    fn redirect_offset(&self) -> usize {
        HEADER_SIZE
    }

    fn offsets_offset(&self) -> usize {
        self.redirect_offset() + self.table_length as usize * 4
    }

    fn locations_offset(&self) -> usize {
        self.offsets_offset() + self.table_length as usize * 4
    }

    fn strings_offset(&self) -> usize {
        self.locations_offset() + self.locations_size as usize
    }

    pub fn index_size(&self) -> usize {
        self.strings_offset() + self.strings_size as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocationKind {
    Resource,
    ModulesRoot,
    ModulesDir,
    PackagesRoot,
    PackagesDir,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageLink<'a> {
    pub module: Cow<'a, str>,
    pub has_resources: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct PackageLinkEntry {
    pub(crate) module: u32,
    pub(crate) has_resources: bool,
}

struct CachedImage {
    fingerprint: Fingerprint,
    image: Arc<JImage>,
    used: u64,
}

#[derive(Default)]
struct ImageCache {
    paths: FxHashMap<PathBuf, CachedImage>,
    tick: u64,
}

static IMAGE_CACHE: OnceLock<Mutex<ImageCache>> = OnceLock::new();
const IMAGE_CACHE_PATHS: usize = 4;

fn image_cache() -> &'static Mutex<ImageCache> {
    IMAGE_CACHE.get_or_init(|| Mutex::new(ImageCache::default()))
}

fn cache_image(path: &Path, fingerprint: Option<Fingerprint>, image: &Arc<JImage>) {
    let Some(fingerprint) = fingerprint else {
        return;
    };
    let after = std::fs::metadata(path)
        .ok()
        .and_then(|metadata| Fingerprint::of(&metadata));
    if after != Some(fingerprint) {
        return;
    }
    let Ok(mut cache) = image_cache().lock() else {
        return;
    };
    cache.tick = cache.tick.wrapping_add(1);
    let tick = cache.tick;
    if cache
        .paths
        .get(path)
        .is_some_and(|entry| entry.fingerprint != fingerprint)
    {
        cache.paths.remove(path);
    }
    if let Some(entry) = cache.paths.get_mut(path) {
        entry.used = tick;
        entry.image = image.clone();
    } else {
        cache.paths.insert(
            path.to_path_buf(),
            CachedImage {
                fingerprint,
                image: image.clone(),
                used: tick,
            },
        );
    }
    while cache.paths.len() > IMAGE_CACHE_PATHS {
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

pub struct JImage {
    path: PathBuf,
    map: Mmap,
    order: ByteOrder,
    header: Header,
    packages_cache: OnceLock<std::result::Result<Vec<Box<str>>, Error>>,
    package_links: Mutex<FxHashMap<Box<str>, Arc<Vec<PackageLinkEntry>>>>,
}

impl std::fmt::Debug for JImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JImage")
            .field("path", &self.path)
            .field("order", &self.order)
            .field("header", &self.header)
            .finish()
    }
}

impl JImage {
    pub fn open(path: impl AsRef<Path>) -> Result<JImage> {
        let path = path.as_ref();
        let file = File::open(path).map_err(|e| Error::io(path, e))?;
        let map = unsafe { Mmap::map(&file) }.map_err(|e| Error::io(path, e))?;
        JImage::from_map(path, map)
    }

    pub(crate) fn open_shared(path: &Path) -> Result<Arc<JImage>> {
        let fingerprint = std::fs::metadata(path)
            .ok()
            .and_then(|metadata| Fingerprint::of(&metadata));
        if let Some(fingerprint) = fingerprint
            && let Ok(mut cache) = image_cache().lock()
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
                return Ok(entry.image.clone());
            }
            cache.paths.remove(path);
        }
        let image = Arc::new(JImage::open(path)?);
        cache_image(path, fingerprint, &image);
        Ok(image)
    }

    fn from_map(path: &Path, map: Mmap) -> Result<JImage> {
        let not_an_image = || Error::format(path, "not an image file");
        if map.len() < HEADER_SIZE {
            return Err(not_an_image());
        }
        let order = if ByteOrder::Little.read_u32(&map, 0) == Some(MAGIC) {
            ByteOrder::Little
        } else if ByteOrder::Big.read_u32(&map, 0) == Some(MAGIC) {
            ByteOrder::Big
        } else {
            return Err(not_an_image());
        };
        let slot = |i: usize| order.read_u32(&map, i * 4).unwrap_or(0);
        let version = slot(1);
        let header = Header {
            major_version: (version >> 16) as u16,
            minor_version: (version & 0xFFFF) as u16,
            flags: slot(2),
            resource_count: slot(3),
            table_length: slot(4),
            locations_size: slot(5),
            strings_size: slot(6),
        };
        if header.major_version != SUPPORTED_MAJOR {
            return Err(Error::format(
                path,
                format!(
                    "the image file is not the correct version. Major: {}. Minor: {}",
                    header.major_version, header.minor_version
                ),
            ));
        }
        if map.len() < header.index_size() {
            return Err(Error::format(path, "the image file is corrupted"));
        }
        Ok(JImage {
            path: path.to_path_buf(),
            map,
            order,
            header,
            packages_cache: OnceLock::new(),
            package_links: Mutex::new(FxHashMap::default()),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn byte_order(&self) -> ByteOrder {
        self.order
    }

    pub(crate) fn corrupt(&self, message: impl Into<String>) -> Error {
        Error::format(&self.path, message)
    }

    fn table_slot(&self, base: usize, index: usize) -> u32 {
        self.order
            .read_u32(&self.map, base + index * 4)
            .unwrap_or(0)
    }

    fn strings(&self) -> &[u8] {
        let start = self.header.strings_offset();
        &self.map[start..start + self.header.strings_size as usize]
    }

    fn locations(&self) -> &[u8] {
        let start = self.header.locations_offset();
        &self.map[start..start + self.header.locations_size as usize]
    }

    pub(crate) fn string_bytes(&self, offset: u32) -> Result<&[u8]> {
        let strings = self.strings();
        let start = offset as usize;
        let tail = strings
            .get(start..)
            .ok_or_else(|| self.corrupt(format!("string offset {offset} out of range")))?;
        let end = memchr_zero(tail).ok_or_else(|| {
            self.corrupt("no terminating zero byte for modified UTF-8 byte sequence")
        })?;
        Ok(&tail[..end])
    }

    pub fn string(&self, offset: u32) -> Result<Cow<'_, str>> {
        self.string_bytes(offset).map(mutf8::decode)
    }

    fn location_index(&self, name: &[u8]) -> Option<usize> {
        let count = self.header.table_length as i32;
        if count <= 0 {
            return None;
        }
        let slot = mutf8::hash(name, mutf8::HASH_MULTIPLIER) % count;
        let value = self.table_slot(self.header.redirect_offset(), slot as usize) as i32;
        match value {
            v if v < 0 => Some((-(v as i64) - 1) as usize),
            v if v > 0 => Some((mutf8::hash(name, v) % count) as usize),
            _ => None,
        }
    }

    pub(crate) fn location_at(&self, offset: u32) -> Result<Location<'_>> {
        let locations = self.locations();
        let mut at = offset as usize;
        if at >= locations.len() {
            return Err(self.corrupt(format!("location offset {offset} out of range")));
        }
        let mut attributes = [0u64; ATTRIBUTE_COUNT];
        while at < locations.len() {
            let data = locations[at];
            at += 1;
            if data <= 0x7 {
                break;
            }
            let kind = (data >> 3) as usize;
            if kind >= ATTRIBUTE_COUNT {
                return Err(self.corrupt(format!("invalid jimage attribute kind: {kind}")));
            }
            let length = (data & 0x7) as usize + 1;
            let bytes = locations
                .get(at..at + length)
                .ok_or_else(|| self.corrupt("missing jimage attribute data"))?;
            attributes[kind] = bytes.iter().fold(0u64, |v, &b| (v << 8) | b as u64);
            at += length;
        }
        Ok(Location {
            image: self,
            attributes,
        })
    }

    pub fn find(&self, name: &str) -> Result<Option<Location<'_>>> {
        let name = mutf8::encode(name);
        self.find_bytes(&name)
    }

    fn find_bytes(&self, name: &[u8]) -> Result<Option<Location<'_>>> {
        let Some(index) = self.location_index(name) else {
            return Ok(None);
        };
        if index >= self.header.table_length as usize {
            return Ok(None);
        }
        let offset = self.table_slot(self.header.offsets_offset(), index);
        let location = self.location_at(offset)?;
        Ok(location.matches(name)?.then_some(location))
    }

    pub fn find_resource(&self, module: &str, path: &str) -> Result<Option<Location<'_>>> {
        let module = mutf8::encode(module);
        let path = mutf8::encode(path);
        let len = module.len() + path.len() + 2;
        if len <= 256 {
            let mut name = [0u8; 256];
            name[0] = b'/';
            name[1..1 + module.len()].copy_from_slice(&module);
            name[1 + module.len()] = b'/';
            name[2 + module.len()..len].copy_from_slice(&path);
            self.find_bytes(&name[..len])
        } else {
            let mut name = Vec::with_capacity(len);
            name.push(b'/');
            name.extend_from_slice(&module);
            name.push(b'/');
            name.extend_from_slice(&path);
            self.find_bytes(&name)
        }
    }

    pub(crate) fn find_class_resource(
        &self,
        module: &str,
        internal_name: &str,
        preview: bool,
    ) -> Result<Option<Location<'_>>> {
        let module = mutf8::encode(module);
        let internal_name = mutf8::encode(internal_name);
        let prefix: &[u8] = if preview { b"META-INF/preview/" } else { b"" };
        let len = module.len() + internal_name.len() + prefix.len() + 8;
        if len <= 256 {
            let mut name = [0u8; 256];
            let mut at = 0;
            name[at] = b'/';
            at += 1;
            name[at..at + module.len()].copy_from_slice(&module);
            at += module.len();
            name[at] = b'/';
            at += 1;
            name[at..at + prefix.len()].copy_from_slice(prefix);
            at += prefix.len();
            name[at..at + internal_name.len()].copy_from_slice(&internal_name);
            at += internal_name.len();
            name[at..at + 6].copy_from_slice(b".class");
            at += 6;
            self.find_bytes(&name[..at])
        } else {
            let mut name = Vec::with_capacity(len);
            name.push(b'/');
            name.extend_from_slice(&module);
            name.push(b'/');
            name.extend_from_slice(prefix);
            name.extend_from_slice(&internal_name);
            name.extend_from_slice(b".class");
            self.find_bytes(&name)
        }
    }

    pub fn read(&self, location: &Location<'_>) -> Result<Cow<'_, [u8]>> {
        let offset =
            usize::try_from(location.content_offset()).map_err(|_| self.corrupt("bad offset"))?;
        for (what, size) in [
            ("compressed", location.compressed_size()),
            ("uncompressed", location.uncompressed_size()),
        ] {
            if size > MAX_RESOURCE_SIZE {
                return Err(self.corrupt(format!("bad {what} size: {size}")));
            }
        }
        let start = self
            .header
            .index_size()
            .checked_add(offset)
            .ok_or_else(|| self.corrupt("bad offset"))?;
        let compressed = location.compressed_size() as usize;
        let uncompressed = location.uncompressed_size() as usize;
        let size = if compressed == 0 {
            uncompressed
        } else {
            compressed
        };
        let bytes = start
            .checked_add(size)
            .and_then(|end| self.map.get(start..end))
            .ok_or_else(|| {
                self.corrupt(format!(
                    "resource {} out of range",
                    location.full_name(false)
                ))
            })?;
        if compressed == 0 {
            Ok(Cow::Borrowed(bytes))
        } else {
            decompress::decompress(self, bytes).map(Cow::Owned)
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = Result<Location<'_>>> + '_ {
        (0..self.header.table_length as usize)
            .map(|i| self.table_slot(self.header.offsets_offset(), i))
            .filter(|&offset| offset != 0)
            .map(|offset| self.location_at(offset))
    }

    pub fn children(&self, directory: &Location<'_>) -> Result<Vec<Location<'_>>> {
        let content = self.read(directory)?;
        if content.len() % 4 != 0 {
            return Err(self.corrupt("invalid directory content"));
        }
        content
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| self.location_at(self.order.u32([c[0], c[1], c[2], c[3]])))
            .collect()
    }

    pub fn directory(&self, name: &str) -> Result<Option<Vec<Location<'_>>>> {
        match self.find(name)? {
            Some(location) if location.kind()? != LocationKind::Resource => {
                self.children(&location).map(Some)
            }
            _ => Ok(None),
        }
    }

    pub fn modules(&self) -> Result<Vec<Cow<'_, str>>> {
        let children = self.directory("/modules")?.unwrap_or_default();
        let mut out = Vec::with_capacity(children.len());
        for child in &children {
            if child.kind()? == LocationKind::ModulesDir {
                out.push(child.base()?);
            }
        }
        Ok(out)
    }

    pub fn packages(&self) -> Result<Vec<Cow<'_, str>>> {
        let cached = self
            .packages_cache
            .get_or_init(|| self.compute_packages())
            .as_ref()
            .map_err(Error::duplicate)?;
        Ok(cached
            .iter()
            .map(|package| Cow::Borrowed(package.as_ref()))
            .collect())
    }

    fn compute_packages(&self) -> Result<Vec<Box<str>>> {
        let children = self.directory("/packages")?.unwrap_or_default();
        let mut out = Vec::with_capacity(children.len());
        for child in &children {
            if child.kind()? == LocationKind::PackagesDir {
                out.push(child.base()?.into_owned().into_boxed_str());
            }
        }
        Ok(out)
    }

    pub(crate) fn package_link_entries(&self, package: &str) -> Result<Arc<Vec<PackageLinkEntry>>> {
        if let Some(entries) = self
            .package_links
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(package)
            .cloned()
        {
            return Ok(entries);
        }
        let entries = Arc::new(self.compute_package_link_entries(package)?);
        if entries.is_empty() {
            return Ok(entries);
        }
        self.package_links
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(package.into(), entries.clone());
        Ok(entries)
    }

    fn compute_package_link_entries(&self, package: &str) -> Result<Vec<PackageLinkEntry>> {
        let mut name = String::with_capacity(package.len() + 10);
        name.push_str("/packages/");
        name.push_str(package);
        let Some(location) = self.find(&name)? else {
            return Ok(Vec::new());
        };
        if location.kind()? != LocationKind::PackagesDir {
            return Ok(Vec::new());
        }
        let content = self.read(&location)?;
        if content.len() % 8 != 0 {
            return Err(self.corrupt(format!("invalid package directory {name}")));
        }
        let modern = self.header.minor_version >= 1;
        let mut links = Vec::with_capacity(content.len() / 8);
        for pair in content.as_chunks::<8>().0 {
            let flags = self.order.u32([pair[0], pair[1], pair[2], pair[3]]);
            let module = self.order.u32([pair[4], pair[5], pair[6], pair[7]]);
            let (normal, has_resources) = if modern {
                (
                    flags & PKG_HAS_NORMAL_VERSION != 0,
                    flags & PKG_HAS_RESOURCES != 0,
                )
            } else {
                (true, flags == 0)
            };
            if normal {
                links.push(PackageLinkEntry {
                    module,
                    has_resources,
                });
            }
        }
        Ok(links)
    }

    pub fn package_links(&self, package: &str) -> Result<Vec<PackageLink<'_>>> {
        let entries = self.package_link_entries(package)?;
        let mut links = Vec::with_capacity(entries.len());
        for entry in entries.iter() {
            links.push(PackageLink {
                module: self.string(entry.module)?,
                has_resources: entry.has_resources,
            });
        }
        Ok(links)
    }

    pub fn module_resources(&self, module: &str) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let root = format!("/modules/{module}");
        let Some(location) = self.find(&root)? else {
            return Ok(out);
        };
        let mut stack = vec![location];
        let prefix = format!("/{module}/");
        while let Some(directory) = stack.pop() {
            let hide_preview = directory.full_name(false) == format!("{root}/META-INF");
            for child in self.children(&directory)? {
                match child.kind()? {
                    LocationKind::ModulesDir => {
                        if !(hide_preview && child.base()? == "preview") {
                            stack.push(child);
                        }
                    }
                    LocationKind::Resource => {
                        let name = child.full_name(false);
                        if let Some(rest) = name.strip_prefix(&prefix) {
                            out.push(rest.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        out.sort();
        Ok(out)
    }
}

fn memchr_zero(bytes: &[u8]) -> Option<usize> {
    let (chunks, remainder) = bytes.as_chunks::<8>();
    let mut offset = 0usize;
    for chunk in chunks {
        let word = u64::from_ne_bytes(*chunk);
        if word.wrapping_sub(0x0101_0101_0101_0101) & !word & 0x8080_8080_8080_8080 != 0 {
            for (i, &b) in chunk.iter().enumerate() {
                if b == 0 {
                    return Some(offset + i);
                }
            }
        }
        offset += 8;
    }
    remainder.iter().position(|&b| b == 0).map(|i| offset + i)
}

#[derive(Clone, Copy)]
pub struct Location<'a> {
    image: &'a JImage,
    attributes: [u64; ATTRIBUTE_COUNT],
}

impl std::fmt::Debug for Location<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Location")
            .field("name", &self.full_name(false))
            .field("offset", &self.content_offset())
            .field("compressed", &self.compressed_size())
            .field("uncompressed", &self.uncompressed_size())
            .finish()
    }
}

impl<'a> Location<'a> {
    fn attribute_bytes(&self, kind: usize) -> Result<&'a [u8]> {
        self.image.string_bytes(self.attributes[kind] as u32)
    }

    fn attribute_string(&self, kind: usize) -> Result<Cow<'a, str>> {
        self.attribute_bytes(kind).map(mutf8::decode)
    }

    pub fn module(&self) -> Result<Cow<'a, str>> {
        self.attribute_string(ATTRIBUTE_MODULE)
    }

    pub fn parent(&self) -> Result<Cow<'a, str>> {
        self.attribute_string(ATTRIBUTE_PARENT)
    }

    pub fn base(&self) -> Result<Cow<'a, str>> {
        self.attribute_string(ATTRIBUTE_BASE)
    }

    pub fn extension(&self) -> Result<Cow<'a, str>> {
        self.attribute_string(ATTRIBUTE_EXTENSION)
    }

    pub(crate) fn has_extension(&self, extension: &str) -> Result<bool> {
        Ok(mutf8::decode(self.attribute_bytes(ATTRIBUTE_EXTENSION)?).as_ref() == extension)
    }

    pub fn content_offset(&self) -> u64 {
        self.attributes[ATTRIBUTE_OFFSET]
    }

    pub fn compressed_size(&self) -> u64 {
        self.attributes[ATTRIBUTE_COMPRESSED]
    }

    pub fn uncompressed_size(&self) -> u64 {
        self.attributes[ATTRIBUTE_UNCOMPRESSED]
    }

    pub fn preview_flags(&self) -> u64 {
        self.attributes[ATTRIBUTE_PREVIEW_FLAGS]
    }

    pub fn kind(&self) -> Result<LocationKind> {
        if self.attributes[ATTRIBUTE_MODULE] == 0 {
            let base = self.attribute_bytes(ATTRIBUTE_BASE)?;
            return Ok(if base.get(1) == Some(&b'p') {
                LocationKind::PackagesRoot
            } else {
                LocationKind::ModulesRoot
            });
        }
        Ok(match self.attribute_bytes(ATTRIBUTE_MODULE)? {
            b"modules" => LocationKind::ModulesDir,
            b"packages" => LocationKind::PackagesDir,
            _ => LocationKind::Resource,
        })
    }

    pub fn full_name(&self, modules_prefix: bool) -> String {
        let part = |kind: usize| self.attribute_string(kind).unwrap_or_default();
        let mut name = String::new();
        if self.attributes[ATTRIBUTE_MODULE] != 0 {
            if modules_prefix {
                name.push_str("/modules");
            }
            name.push('/');
            name.push_str(&part(ATTRIBUTE_MODULE));
            name.push('/');
        }
        if self.attributes[ATTRIBUTE_PARENT] != 0 {
            name.push_str(&part(ATTRIBUTE_PARENT));
            name.push('/');
        }
        name.push_str(&part(ATTRIBUTE_BASE));
        if self.attributes[ATTRIBUTE_EXTENSION] != 0 {
            name.push('.');
            name.push_str(&part(ATTRIBUTE_EXTENSION));
        }
        name
    }

    fn matches(&self, name: &[u8]) -> Result<bool> {
        let mut rest = name;
        let mut strip = |piece: &[u8]| -> bool {
            match rest.strip_prefix(piece) {
                Some(tail) => {
                    rest = tail;
                    true
                }
                None => false,
            }
        };
        if self.attributes[ATTRIBUTE_MODULE] != 0
            && !(strip(b"/") && strip(self.attribute_bytes(ATTRIBUTE_MODULE)?) && strip(b"/"))
        {
            return Ok(false);
        }
        if self.attributes[ATTRIBUTE_PARENT] != 0
            && !(strip(self.attribute_bytes(ATTRIBUTE_PARENT)?) && strip(b"/"))
        {
            return Ok(false);
        }
        if !strip(self.attribute_bytes(ATTRIBUTE_BASE)?) {
            return Ok(false);
        }
        if self.attributes[ATTRIBUTE_EXTENSION] != 0
            && !(strip(b".") && strip(self.attribute_bytes(ATTRIBUTE_EXTENSION)?))
        {
            return Ok(false);
        }
        Ok(rest.is_empty())
    }
}
