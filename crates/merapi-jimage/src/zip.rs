use std::borrow::Cow;
use std::fs::File;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use memmap2::Mmap;
use rustc_hash::FxHashMap;

use crate::error::{Error, Result};

const EOCD_SIGNATURE: u32 = 0x0605_4b50;
const EOCD_SIZE: usize = 22;
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
const ZIP64_LOCATOR_SIZE: usize = 20;
const ZIP64_EOCD_SIGNATURE: u32 = 0x0606_4b50;
const ZIP64_EOCD_SIZE: usize = 56;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
const CENTRAL_HEADER_SIZE: usize = 46;
const LOCAL_HEADER_SIZE: usize = 30;
const MAX_ENTRY_SIZE: u64 = i32::MAX as u64;
const PROBE_TAIL: usize = 4096;
const ZIP_CACHE_BYTES: usize = 16 * 1024 * 1024;
const ZIP_CACHE_PATHS: usize = 2048;

enum Storage {
    Mapped(Mmap),
    File { file: File, central: Arc<Vec<u8>> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    len: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    ctime: i64,
    #[cfg(unix)]
    ctime_nsec: i64,
    #[cfg(windows)]
    identity: FileIdentity,
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileIdentity {
    volume: u64,
    id: [u8; 16],
    change_time: i64,
}

#[cfg(windows)]
impl FileIdentity {
    fn settled(file: &File) -> Option<FileIdentity> {
        const LIMIT: i64 = 1_000_000;
        let start = coarse_time();
        let mut now = start;
        loop {
            let identity = FileIdentity::of(file)?;
            if identity.change_time < now {
                return Some(identity);
            }
            while now <= identity.change_time {
                if identity.change_time - start > LIMIT || now - start > LIMIT || now < start {
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
                now = coarse_time();
            }
        }
    }

    fn of(file: &File) -> Option<FileIdentity> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_BASIC_INFO, FILE_ID_INFO, FileBasicInfo, FileIdInfo, GetFileInformationByHandleEx,
        };
        let handle = file.as_raw_handle();
        let mut id = FILE_ID_INFO::default();
        let mut basic = FILE_BASIC_INFO::default();
        let read = unsafe {
            GetFileInformationByHandleEx(
                handle,
                FileIdInfo,
                (&raw mut id).cast(),
                std::mem::size_of::<FILE_ID_INFO>() as u32,
            ) != 0
                && GetFileInformationByHandleEx(
                    handle,
                    FileBasicInfo,
                    (&raw mut basic).cast(),
                    std::mem::size_of::<FILE_BASIC_INFO>() as u32,
                ) != 0
        };
        if !read || id.FileId.Identifier == [0; 16] || basic.ChangeTime == 0 {
            return None;
        }
        Some(FileIdentity {
            volume: id.VolumeSerialNumber,
            id: id.FileId.Identifier,
            change_time: basic.ChangeTime,
        })
    }
}

#[cfg(windows)]
fn coarse_time() -> i64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    let mut time = FILETIME::default();
    unsafe { GetSystemTimeAsFileTime(&mut time) };
    (i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime)
}

pub fn exact_path(path: &str) -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, GetFinalPathNameByHandleW,
        };
        let file = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
            .ok()?;
        let mut buffer = [0u16; 1024];
        let len = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                0,
            )
        } as usize;
        let name = String::from_utf16(buffer.get(..len)?).ok()?;
        same_file_name(path, name.strip_prefix(r"\\?\")?)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

#[cfg(any(windows, test))]
fn same_file_name(path: &str, name: &str) -> Option<String> {
    let drive = matches!(name.as_bytes(), [b'A'..=b'Z', b':', b'\\', ..]);
    (drive && name.eq_ignore_ascii_case(path)).then(|| name.to_string())
}

pub fn file_id(file: &File) -> Option<(u64, [u8; 16])> {
    #[cfg(unix)]
    {
        let metadata = file.metadata().ok()?;
        Fingerprint::of_metadata(&metadata)
            .map(|fingerprint| (fingerprint.dev, u128::from(fingerprint.ino).to_ne_bytes()))
    }
    #[cfg(windows)]
    {
        FileIdentity::of(file).map(|identity| (identity.volume, identity.id))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = file;
        None
    }
}

pub fn file_stamp(path: &Path) -> Option<String> {
    #[cfg(unix)]
    {
        let metadata = std::fs::metadata(path).ok()?;
        if !metadata.is_file() {
            return None;
        }
        Fingerprint::of_metadata(&metadata).map(|fingerprint| format!("{fingerprint:?}"))
    }
    #[cfg(windows)]
    {
        let file = File::open(path).ok()?;
        let metadata = file.metadata().ok()?;
        if !metadata.is_file() {
            return None;
        }
        Fingerprint::of_file(&file, &metadata).map(|fingerprint| format!("{fingerprint:?}"))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        None
    }
}

impl Fingerprint {
    #[cfg(unix)]
    fn of_metadata(metadata: &std::fs::Metadata) -> Option<Fingerprint> {
        use std::os::unix::fs::MetadataExt;
        let ino = metadata.ino();
        let ctime = metadata.ctime();
        if ino == 0 || ctime == 0 {
            return None;
        }
        Some(Fingerprint {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            dev: metadata.dev(),
            ino,
            ctime,
            ctime_nsec: metadata.ctime_nsec(),
        })
    }

    pub fn of_file(file: &File, metadata: &std::fs::Metadata) -> Option<Fingerprint> {
        #[cfg(unix)]
        {
            let _ = file;
            Fingerprint::of_metadata(metadata)
        }
        #[cfg(windows)]
        {
            let identity = FileIdentity::settled(file)?;
            Some(Fingerprint {
                len: metadata.len(),
                modified: metadata.modified().ok(),
                created: metadata.created().ok(),
                identity,
            })
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (file, metadata);
            None
        }
    }

    fn current(file: &File) -> Option<Fingerprint> {
        let metadata = file.metadata().ok()?;
        Fingerprint::of_file(file, &metadata)
    }

    pub fn of_path(path: &Path) -> Option<Fingerprint> {
        #[cfg(unix)]
        {
            std::fs::metadata(path)
                .ok()
                .and_then(|metadata| Fingerprint::of_metadata(&metadata))
        }
        #[cfg(windows)]
        {
            let file = File::open(path).ok()?;
            let metadata = file.metadata().ok()?;
            Fingerprint::of_file(&file, &metadata)
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = path;
            None
        }
    }
}

struct CachedCentral {
    fingerprint: Fingerprint,
    path: Arc<Path>,
    central: Arc<Vec<u8>>,
    base: u64,
    entries: usize,
    bytes: usize,
    used: u64,
}

struct CachedZip {
    path: Arc<Path>,
    central: Arc<Vec<u8>>,
    base: u64,
    entries: usize,
}

#[derive(Default)]
struct ZipCache {
    paths: FxHashMap<Arc<Path>, CachedCentral>,
    bytes: usize,
    tick: u64,
}

static ZIP_CACHE: OnceLock<Mutex<ZipCache>> = OnceLock::new();

fn zip_cache() -> &'static Mutex<ZipCache> {
    ZIP_CACHE.get_or_init(|| Mutex::new(ZipCache::default()))
}

impl ZipCache {
    fn lookup(&mut self, path: &Path, fingerprint: Fingerprint) -> Option<CachedZip> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let entry = self.paths.get_mut(path)?;
        if entry.fingerprint != fingerprint {
            if let Some(removed) = self.paths.remove(path) {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
            }
            return None;
        }
        entry.used = tick;
        Some(CachedZip {
            path: entry.path.clone(),
            central: entry.central.clone(),
            base: entry.base,
            entries: entry.entries,
        })
    }

    fn insert(
        &mut self,
        path: Arc<Path>,
        fingerprint: Fingerprint,
        central: Arc<Vec<u8>>,
        base: u64,
        entries: usize,
    ) {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let size = central
            .len()
            .saturating_add(path.as_os_str().len())
            .saturating_add(128);
        if size > ZIP_CACHE_BYTES {
            if self
                .paths
                .get(path.as_ref())
                .is_some_and(|entry| entry.fingerprint != fingerprint)
                && let Some(removed) = self.paths.remove(path.as_ref())
            {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
            }
            return;
        }
        if let Some(entry) = self.paths.get_mut(path.as_ref()) {
            if entry.fingerprint != fingerprint {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
                *entry = CachedCentral {
                    fingerprint,
                    path,
                    central,
                    base,
                    entries,
                    bytes: size,
                    used: tick,
                };
                self.bytes = self.bytes.saturating_add(size);
            } else {
                entry.used = tick;
            }
        } else {
            self.paths.insert(
                path.clone(),
                CachedCentral {
                    fingerprint,
                    path,
                    central,
                    base,
                    entries,
                    bytes: size,
                    used: tick,
                },
            );
            self.bytes = self.bytes.saturating_add(size);
        }
        while self.bytes > ZIP_CACHE_BYTES || self.paths.len() > ZIP_CACHE_PATHS {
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
    }
}

pub struct Zip {
    path: Arc<Path>,
    storage: Storage,
    central_start: usize,
    central_end: usize,
    base: u64,
    entries_hint: usize,
}

const EXTENDED_TIMESTAMP: u16 = 0x5455;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZipTime {
    Unix(i64),
    Dos { date: u16, time: u16 },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry<'a> {
    pub(crate) name: &'a [u8],
}

fn le16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn le32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn le64(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        data.get(at..at.checked_add(8)?)?.try_into().ok()?,
    ))
}

fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        file.read_exact_at(buf, offset)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt;
        let mut buf = buf;
        let mut offset = offset;
        while !buf.is_empty() {
            let n = file.seek_read(buf, offset)?;
            if n == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            buf = &mut buf[n..];
            offset += n as u64;
        }
        Ok(())
    }
}

struct Layout {
    central_pos: u64,
    central_size: u64,
    base: u64,
    entries: usize,
}

fn find_layout(
    path: &Path,
    len: u64,
    mut read: impl FnMut(u64, usize) -> std::io::Result<Vec<u8>>,
) -> Result<Layout> {
    let corrupt = |m: &str| Error::format(path, m.to_string());
    let io = |e| Error::io(path, e);
    if len < EOCD_SIZE as u64 {
        return Err(corrupt("zip end of central directory not found"));
    }
    let tail_len = len.min((EOCD_SIZE + 0xFFFF) as u64);
    let max_tail = tail_len as usize;
    let probe_len = max_tail.min(PROBE_TAIL);
    let mut tail_start = len - probe_len as u64;
    let mut tail = read(tail_start, probe_len).map_err(io)?;
    let find = |data: &[u8]| {
        (0..=data.len() - EOCD_SIZE)
            .rev()
            .find(|&at| le32(data, at) == Some(EOCD_SIGNATURE))
    };
    let mut found = find(&tail);
    if tail_start > 0 && (found.is_none() || found.is_some_and(|at| at < ZIP64_LOCATOR_SIZE)) {
        tail_start = len - tail_len;
        tail = read(tail_start, max_tail).map_err(io)?;
        found = find(&tail);
    }
    let eocd = found.ok_or_else(|| corrupt("zip end of central directory not found"))?;
    let mut end_pos = tail_start + eocd as u64;
    let mut entries = le16(&tail, eocd + 10).unwrap_or(0) as usize;
    let mut size = u64::from(le32(&tail, eocd + 12).unwrap_or(0));
    let mut offset = u64::from(le32(&tail, eocd + 16).unwrap_or(0));
    if eocd >= ZIP64_LOCATOR_SIZE
        && le32(&tail, eocd - ZIP64_LOCATOR_SIZE) == Some(ZIP64_LOCATOR_SIGNATURE)
    {
        let recorded = le64(&tail, eocd - ZIP64_LOCATOR_SIZE + 8).unwrap_or(u64::MAX);
        let adjacent = (tail_start + eocd as u64)
            .checked_sub((ZIP64_LOCATOR_SIZE + ZIP64_EOCD_SIZE) as u64)
            .unwrap_or(u64::MAX);
        let mut found = false;
        for record in [recorded, adjacent] {
            if record
                .checked_add(ZIP64_EOCD_SIZE as u64)
                .is_some_and(|end| end <= len)
                && let Ok(bytes) = read(record, ZIP64_EOCD_SIZE)
                && le32(&bytes, 0) == Some(ZIP64_EOCD_SIGNATURE)
            {
                size = le64(&bytes, 40).unwrap_or(0);
                offset = le64(&bytes, 48).unwrap_or(0);
                entries = le64(&bytes, 32).unwrap_or(0) as usize;
                end_pos = record;
                found = true;
                break;
            }
        }
        if !found && (size == u64::from(u32::MAX) || offset == u64::from(u32::MAX)) {
            return Err(corrupt("zip64 end of central directory record not found"));
        }
    }
    let central_pos = end_pos
        .checked_sub(size)
        .ok_or_else(|| corrupt("invalid END header (bad central directory size)"))?;
    let base = central_pos
        .checked_sub(offset)
        .ok_or_else(|| corrupt("invalid END header (bad central directory offset)"))?;
    if u32::try_from(size).is_err() {
        return Err(corrupt(
            "zip central directory beyond 4 GiB is not supported",
        ));
    }
    let central_size = size as usize;
    let entries = entries.min(central_size / CENTRAL_HEADER_SIZE + 1);
    Ok(Layout {
        central_pos,
        central_size: size,
        base,
        entries,
    })
}

impl Zip {
    pub fn open(path: &Path) -> Result<Zip> {
        let file = File::open(path).map_err(|e| Error::io(path, e))?;
        let map = unsafe { Mmap::map(&file) }.map_err(|e| Error::io(path, e))?;
        let layout = find_layout(path, map.len() as u64, |at, n| {
            let start = at as usize;
            Ok(map[start..start + n].to_vec())
        })?;
        let central_start = layout.central_pos as usize;
        Ok(Zip {
            path: Arc::from(path),
            storage: Storage::Mapped(map),
            central_start,
            central_end: central_start + layout.central_size as usize,
            base: layout.base,
            entries_hint: layout.entries,
        })
    }

    pub fn open_file(path: &Path) -> Result<Zip> {
        Zip::open_with_fingerprint(path).map(|(zip, _)| zip)
    }

    pub fn open_with_fingerprint(path: &Path) -> Result<(Zip, Option<Fingerprint>)> {
        let file = File::open(path).map_err(|e| Error::io(path, e))?;
        let metadata = file.metadata().map_err(|e| Error::io(path, e))?;
        Zip::from_file(path, file, &metadata)
    }

    pub fn from_file(
        path: &Path,
        file: File,
        metadata: &std::fs::Metadata,
    ) -> Result<(Zip, Option<Fingerprint>)> {
        let len = metadata.len();
        let fingerprint = Fingerprint::of_file(&file, metadata);
        let cached = fingerprint.and_then(|fingerprint| {
            zip_cache()
                .lock()
                .ok()
                .and_then(|mut cache| cache.lookup(path, fingerprint))
        });
        if let Some(cached) = cached {
            let central_end = cached.central.len();
            let zip = Zip {
                path: cached.path,
                storage: Storage::File {
                    file,
                    central: cached.central,
                },
                central_start: 0,
                central_end,
                base: cached.base,
                entries_hint: cached.entries,
            };
            return Ok((zip, fingerprint));
        }
        let read = |at: u64, n: usize| {
            let mut buf = vec![0; n];
            read_exact_at(&file, &mut buf, at).map(|()| buf)
        };
        let layout = find_layout(path, len, read)?;
        let central = Arc::new(
            read(layout.central_pos, layout.central_size as usize)
                .map_err(|e| Error::io(path, e))?,
        );
        let path: Arc<Path> = Arc::from(path);
        let fingerprint = fingerprint.filter(|&before| Fingerprint::current(&file) == Some(before));
        if let Some(fingerprint) = fingerprint
            && let Ok(mut cache) = zip_cache().lock()
        {
            cache.insert(
                path.clone(),
                fingerprint,
                central.clone(),
                layout.base,
                layout.entries,
            );
        }
        let central_end = central.len();
        let zip = Zip {
            path,
            storage: Storage::File { file, central },
            central_start: 0,
            central_end,
            base: layout.base,
            entries_hint: layout.entries,
        };
        Ok((zip, fingerprint))
    }

    pub fn fingerprint(&self) -> Option<Fingerprint> {
        match &self.storage {
            Storage::Mapped(_) => None,
            Storage::File { file, .. } => Fingerprint::current(file),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn entry_count_hint(&self) -> usize {
        self.entries_hint
    }

    fn corrupt(&self, message: impl Into<String>) -> Error {
        Error::format(&self.path, message)
    }

    fn central(&self) -> &[u8] {
        match &self.storage {
            Storage::Mapped(map) => &map[self.central_start..self.central_end],
            Storage::File { central, .. } => &central[self.central_start..self.central_end],
        }
    }

    fn data(&self, at: u64, len: usize) -> Result<Cow<'_, [u8]>> {
        let out_of_range = || self.corrupt("zip entry out of range");
        match &self.storage {
            Storage::Mapped(map) => {
                let start = usize::try_from(at).map_err(|_| out_of_range())?;
                start
                    .checked_add(len)
                    .and_then(|end| map.get(start..end))
                    .map(Cow::Borrowed)
                    .ok_or_else(out_of_range)
            }
            Storage::File { file, .. } => {
                let mut buf = vec![0; len];
                match read_exact_at(file, &mut buf, at) {
                    Ok(()) => Ok(Cow::Owned(buf)),
                    Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Err(out_of_range()),
                    Err(e) => Err(Error::io(&self.path, e)),
                }
            }
        }
    }

    fn local_header(&self, at: u64) -> Result<(u16, u16)> {
        let invalid = || self.corrupt("invalid zip local header");
        match &self.storage {
            Storage::Mapped(map) => {
                let start = usize::try_from(at).map_err(|_| invalid())?;
                let header = start
                    .checked_add(LOCAL_HEADER_SIZE)
                    .and_then(|end| map.get(start..end))
                    .ok_or_else(invalid)?;
                if le32(header, 0) != Some(LOCAL_SIGNATURE) {
                    return Err(invalid());
                }
                Ok((le16(header, 26).unwrap_or(0), le16(header, 28).unwrap_or(0)))
            }
            Storage::File { file, .. } => {
                let mut header = [0u8; LOCAL_HEADER_SIZE];
                read_exact_at(file, &mut header, at).map_err(|_| invalid())?;
                if le32(&header, 0) != Some(LOCAL_SIGNATURE) {
                    return Err(invalid());
                }
                Ok((
                    le16(&header, 26).unwrap_or(0),
                    le16(&header, 28).unwrap_or(0),
                ))
            }
        }
    }

    pub(crate) fn entry_at(&self, at: usize) -> Result<Entry<'_>> {
        let central = self.central();
        if le32(central, at) != Some(CENTRAL_SIGNATURE) {
            return Err(self.corrupt("invalid zip central directory entry"));
        }
        let field = |o: usize| le16(central, at + o).unwrap_or(0) as usize;
        let name_start = at + CENTRAL_HEADER_SIZE;
        let name_end = name_start + field(28);
        let name = central
            .get(name_start..name_end)
            .ok_or_else(|| self.corrupt("truncated zip central directory"))?;
        Ok(Entry { name })
    }

    pub fn name(&self, central_offset: u32) -> Option<&[u8]> {
        Some(self.entry_at(central_offset as usize).ok()?.name)
    }

    pub fn modified(&self, central_offset: u32) -> Option<ZipTime> {
        let at = central_offset as usize;
        let entry = self.entry_at(at).ok()?;
        let map = self.central();
        let mut cursor = at + CENTRAL_HEADER_SIZE + entry.name.len();
        let end = cursor + le16(map, at + 30)? as usize;
        while cursor + 4 <= end {
            let size = le16(map, cursor + 2)? as usize;
            if le16(map, cursor)? == EXTENDED_TIMESTAMP
                && size >= 5
                && map.get(cursor + 4)? & 1 != 0
            {
                return Some(ZipTime::Unix(i64::from(le32(map, cursor + 5)? as i32)));
            }
            cursor += 4 + size;
        }
        Some(ZipTime::Dos {
            date: le16(map, at + 14)?,
            time: le16(map, at + 12)?,
        })
    }

    pub fn scan_names<'a>(&'a self, mut visit: impl FnMut(u32, &'a [u8])) -> Result<()> {
        let central = self.central();
        let mut at = 0;
        while at < central.len() {
            let header = central
                .get(at..at + CENTRAL_HEADER_SIZE)
                .filter(|h| h[..4] == CENTRAL_SIGNATURE.to_le_bytes())
                .ok_or_else(|| self.corrupt("invalid zip central directory entry"))?;
            let field = |o: usize| u16::from_le_bytes([header[o], header[o + 1]]) as usize;
            let name_start = at + CENTRAL_HEADER_SIZE;
            let name_end = name_start + field(28);
            let name = central
                .get(name_start..name_end)
                .ok_or_else(|| self.corrupt("truncated zip central directory"))?;
            visit(at as u32, name);
            at = name_end + field(30) + field(32);
        }
        Ok(())
    }

    pub fn find_name_ci(&self, wanted: &[u8]) -> Option<u32> {
        let central = self.central();
        let mut at = 0;
        let mut found = None;
        while at < central.len() {
            let Some(header) = central.get(at..at + CENTRAL_HEADER_SIZE) else {
                break;
            };
            if header[0] != 0x50 || header[1] != 0x4b || header[2] != 1 || header[3] != 2 {
                break;
            }
            let name_len = usize::from(u16::from_le_bytes([header[28], header[29]]));
            let extra_len = usize::from(u16::from_le_bytes([header[30], header[31]]));
            let comment_len = usize::from(u16::from_le_bytes([header[32], header[33]]));
            let name_start = at + CENTRAL_HEADER_SIZE;
            let name_end = name_start + name_len;
            if name_len == wanted.len() {
                let Some(name) = central.get(name_start..name_end) else {
                    break;
                };
                if name.eq_ignore_ascii_case(wanted) {
                    found = Some(at as u32);
                }
            }
            at = name_end + extra_len + comment_len;
        }
        found
    }

    pub fn read(&self, central_offset: u32) -> Result<Cow<'_, [u8]>> {
        let at = central_offset as usize;
        let entry = self.entry_at(at)?;
        let map = self.central();
        let method = le16(map, at + 10).unwrap_or(0);
        let mut compressed = le32(map, at + 20).unwrap_or(0) as u64;
        let mut uncompressed = le32(map, at + 24).unwrap_or(0) as u64;
        let mut local = le32(map, at + 42).unwrap_or(0) as u64;
        if compressed == 0xFFFF_FFFF || uncompressed == 0xFFFF_FFFF || local == 0xFFFF_FFFF {
            let extra_start = at + CENTRAL_HEADER_SIZE + entry.name.len();
            let extra_len = le16(map, at + 30).unwrap_or(0) as usize;
            let mut cursor = extra_start;
            while cursor + 4 <= extra_start + extra_len {
                let id = le16(map, cursor).unwrap_or(0);
                let len = le16(map, cursor + 2).unwrap_or(0) as usize;
                if id == 1 {
                    let mut field = cursor + 4;
                    let mut take = |value: &mut u64| {
                        if *value == 0xFFFF_FFFF {
                            *value = le64(map, field).unwrap_or(0);
                            field += 8;
                        }
                    };
                    take(&mut uncompressed);
                    take(&mut compressed);
                    take(&mut local);
                }
                cursor += 4 + len;
            }
        }
        let local = local
            .checked_add(self.base)
            .ok_or_else(|| self.corrupt("bad zip local offset"))?;
        let compressed =
            usize::try_from(compressed).map_err(|_| self.corrupt("bad zip entry size"))?;
        let (name_len, extra_len) = self.local_header(local)?;
        let data_start =
            local + LOCAL_HEADER_SIZE as u64 + u64::from(name_len) + u64::from(extra_len);
        let data = self.data(data_start, compressed)?;
        match method {
            0 if uncompressed != data.len() as u64 => Err(self.corrupt("zip entry size mismatch")),
            0 => Ok(data),
            8 => {
                if uncompressed > MAX_ENTRY_SIZE {
                    return Err(self.corrupt(format!("bad uncompressed size: {uncompressed}")));
                }
                let limit = uncompressed + 1;
                let mut out = Vec::with_capacity(
                    (uncompressed as usize)
                        .min(data.len().saturating_mul(4))
                        .saturating_add(32)
                        .min(limit as usize),
                );
                crate::decompress::inflate_into(false, &data[..], &mut out, limit)
                    .map_err(|e| self.corrupt(format!("zip inflate failed: {e}")))?;
                if out.len() as u64 != uncompressed {
                    return Err(self.corrupt("zip entry size mismatch"));
                }
                Ok(Cow::Owned(out))
            }
            other => Err(self.corrupt(format!("unsupported zip compression method {other}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Zip;

    #[test]
    fn only_the_same_drive_path_is_exact() {
        let same = super::same_file_name;
        assert_eq!(
            same(r"c:\a\b.JAR", r"C:\A\b.jar").as_deref(),
            Some(r"C:\A\b.jar")
        );
        assert_eq!(same(r"C:\link\b.jar", r"C:\real\b.jar"), None);
        assert_eq!(same(r"C:\PROGRA~1\b.jar", r"C:\Program Files\b.jar"), None);
        assert_eq!(same(r"C:\a\.\b.jar", r"C:\a\b.jar"), None);
        assert_eq!(same(r"\\host\share\b.jar", r"UNC\host\share\b.jar"), None);
        assert_eq!(same("C:\\\u{e9}.jar", "C:\\\u{c9}.jar"), None);
    }

    #[cfg(windows)]
    #[test]
    fn each_rewrite_has_its_own_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("same.jar");
        let modified = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let mut stamps = std::collections::HashSet::new();
        for i in 0..200 {
            std::fs::write(&path, format!("{i:08}")).unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(modified).unwrap();
            drop(file);
            let stamp = super::file_stamp(&path).unwrap();
            assert_eq!(super::file_stamp(&path).as_ref(), Some(&stamp));
            assert!(stamps.insert(stamp), "rewrite {i} kept the stamp");
        }
    }

    #[cfg(windows)]
    #[test]
    fn exact_path_restores_the_case_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let root = root
            .to_str()
            .unwrap()
            .strip_prefix(r"\\?\")
            .unwrap()
            .to_string();
        std::fs::create_dir(format!(r"{root}\Sub")).unwrap();
        std::fs::write(format!(r"{root}\Sub\File.Jar"), b"x").unwrap();
        let expected = format!(r"{root}\Sub\File.Jar");
        assert_eq!(super::exact_path(&expected), Some(expected.clone()));
        assert_eq!(
            super::exact_path(&format!(r"{root}\sub\file.jar")),
            Some(expected)
        );
        assert_eq!(
            super::exact_path(&format!(r"{root}\Sub")),
            Some(format!(r"{root}\Sub"))
        );
        assert_eq!(super::exact_path(&format!(r"{root}\missing")), None);
    }

    fn archive(method: u16, data: &[u8], uncompressed: u32, local: u32) -> Vec<u8> {
        let name = b"A/x.sig";
        let mut out = Vec::new();
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0; 22]);
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        let central = out.len() as u32;
        out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&uncompressed.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0; 12]);
        out.extend_from_slice(&local.to_le_bytes());
        out.extend_from_slice(name);
        let size = out.len() as u32 - central;
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0, 1, 0, 1, 0]);
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&central.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    fn read_with(bytes: &[u8], mapped: bool) -> crate::error::Result<Vec<u8>> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ct.sym");
        std::fs::write(&path, bytes).unwrap();
        let zip = if mapped {
            Zip::open(&path)?
        } else {
            Zip::open_file(&path)?
        };
        let mut entries = Vec::new();
        zip.scan_names(|central, name| entries.push((central, name.to_vec())))?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].1, b"A/x.sig");
        zip.read(entries[0].0).map(|bytes| bytes.into_owned())
    }

    fn read(bytes: &[u8]) -> crate::error::Result<Vec<u8>> {
        let mapped = read_with(bytes, true);
        let positioned = read_with(bytes, false);
        assert_eq!(mapped.is_ok(), positioned.is_ok());
        if let (Ok(a), Ok(b)) = (&mapped, &positioned) {
            assert_eq!(a, b);
        }
        mapped
    }

    #[test]
    fn data_prepended_to_the_archive_is_skipped() {
        let mut bytes = b"#!/bin/sh\nexec java -jar \"$0\" \"$@\"\n".to_vec();
        bytes.extend_from_slice(&archive(0, b"abc", 3, 0));
        assert_eq!(read(&bytes).unwrap(), b"abc");
        let deflated = [0x4B, 0x4C, 0x4A, 0x06, 0x00];
        let mut bytes = vec![0x7F; 4096];
        bytes.extend_from_slice(&archive(8, &deflated, 3, 0));
        assert_eq!(read(&bytes).unwrap(), b"abc");
    }

    #[test]
    fn central_directory_before_its_recorded_offset_is_rejected() {
        let mut bytes = archive(0, b"abc", 3, 0);
        let end = bytes.len() - 22;
        let offset = u32::from_le_bytes(bytes[end + 16..end + 20].try_into().unwrap());
        bytes[end + 16..end + 20].copy_from_slice(&(offset + 100).to_le_bytes());
        assert!(read(&bytes).is_err());
    }

    #[test]
    fn stored_and_deflated_entries() {
        assert_eq!(read(&archive(0, b"abc", 3, 0)).unwrap(), b"abc");
        let deflated = [0x4B, 0x4C, 0x4A, 0x06, 0x00];
        assert_eq!(read(&archive(8, &deflated, 3, 0)).unwrap(), b"abc");
    }

    #[test]
    fn malformed_entries_are_rejected() {
        let deflated = [0x4B, 0x4C, 0x4A, 0x06, 0x00];
        assert!(read(&archive(8, &deflated, 0xFFFF_FFFE, 0)).is_err());
        assert!(read(&archive(8, &deflated, 0xFFFF_FFFF, 0)).is_err());
        assert!(read(&archive(8, &deflated, 2, 0)).is_err());
        assert!(read(&archive(8, &deflated, 4, 0)).is_err());
        assert!(read(&archive(0, b"abc", 3, 0xFFFF_FFF0)).is_err());
        assert!(read(&archive(9, b"abc", 3, 0)).is_err());
    }
}
