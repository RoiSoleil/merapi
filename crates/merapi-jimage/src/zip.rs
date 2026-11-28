use std::borrow::Cow;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use memmap2::Mmap;

use crate::error::{Error, Result};

const EOCD_SIGNATURE: u32 = 0x0605_4b50;
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
const ZIP64_EOCD_SIGNATURE: u32 = 0x0606_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
const CENTRAL_HEADER_SIZE: usize = 46;
const LOCAL_HEADER_SIZE: usize = 30;
const MAX_ENTRY_SIZE: u64 = i32::MAX as u64;

pub struct Zip {
    path: PathBuf,
    map: Mmap,
    central_start: usize,
    central_end: usize,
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

impl Zip {
    pub fn open(path: &Path) -> Result<Zip> {
        let file = File::open(path).map_err(|e| Error::io(path, e))?;
        let map = unsafe { Mmap::map(&file) }.map_err(|e| Error::io(path, e))?;
        let corrupt = |m: &str| Error::format(path, m.to_string());
        if map.len() < 22 {
            return Err(corrupt("zip end of central directory not found"));
        }
        let search_start = map.len().saturating_sub(22 + 0xFFFF);
        let eocd = (search_start..=map.len().saturating_sub(22))
            .rev()
            .find(|&at| le32(&map, at) == Some(EOCD_SIGNATURE))
            .ok_or_else(|| corrupt("zip end of central directory not found"))?;
        let mut size = le32(&map, eocd + 12).unwrap_or(0) as u64;
        let mut offset = le32(&map, eocd + 16).unwrap_or(0) as u64;
        if (size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF)
            && eocd >= 20
            && le32(&map, eocd - 20) == Some(ZIP64_LOCATOR_SIGNATURE)
        {
            let record = le64(&map, eocd - 12).unwrap_or(u64::MAX) as usize;
            if le32(&map, record) != Some(ZIP64_EOCD_SIGNATURE) {
                return Err(corrupt("invalid zip64 end of central directory"));
            }
            size = le64(&map, record + 40).unwrap_or(0);
            offset = le64(&map, record + 48).unwrap_or(0);
        }
        let central_start = offset as usize;
        let central_end = central_start
            .checked_add(size as usize)
            .filter(|&end| end <= map.len())
            .ok_or_else(|| corrupt("zip central directory out of range"))?;
        if u32::try_from(central_end).is_err() {
            return Err(corrupt(
                "zip central directory beyond 4 GiB is not supported",
            ));
        }
        Ok(Zip {
            path: path.to_path_buf(),
            map,
            central_start,
            central_end,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn corrupt(&self, message: impl Into<String>) -> Error {
        Error::format(&self.path, message)
    }

    pub(crate) fn entry_at(&self, at: usize) -> Result<Entry<'_>> {
        let map = &self.map[..self.central_end];
        if le32(map, at) != Some(CENTRAL_SIGNATURE) {
            return Err(self.corrupt("invalid zip central directory entry"));
        }
        let field = |o: usize| le16(map, at + o).unwrap_or(0) as usize;
        let name_start = at + CENTRAL_HEADER_SIZE;
        let name_end = name_start + field(28);
        let name = map
            .get(name_start..name_end)
            .ok_or_else(|| self.corrupt("truncated zip central directory"))?;
        Ok(Entry { name })
    }

    pub fn scan_names<'a>(&'a self, mut visit: impl FnMut(u32, &'a [u8])) -> Result<()> {
        let central = &self.map[self.central_start..self.central_end];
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
            visit((self.central_start + at) as u32, name);
            at = name_end + field(30) + field(32);
        }
        Ok(())
    }

    pub fn read(&self, central_offset: u32) -> Result<Cow<'_, [u8]>> {
        let at = central_offset as usize;
        let entry = self.entry_at(at)?;
        let map = &self.map[..];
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
        let local = usize::try_from(local).map_err(|_| self.corrupt("bad zip local offset"))?;
        let compressed =
            usize::try_from(compressed).map_err(|_| self.corrupt("bad zip entry size"))?;
        if le32(map, local) != Some(LOCAL_SIGNATURE) {
            return Err(self.corrupt("invalid zip local header"));
        }
        let data_start = local
            + LOCAL_HEADER_SIZE
            + le16(map, local + 26).unwrap_or(0) as usize
            + le16(map, local + 28).unwrap_or(0) as usize;
        let data = data_start
            .checked_add(compressed)
            .and_then(|end| map.get(data_start..end))
            .ok_or_else(|| self.corrupt("zip entry out of range"))?;
        match method {
            0 if uncompressed != data.len() as u64 => Err(self.corrupt("zip entry size mismatch")),
            0 => Ok(Cow::Borrowed(data)),
            8 => {
                if uncompressed > MAX_ENTRY_SIZE {
                    return Err(self.corrupt(format!("bad uncompressed size: {uncompressed}")));
                }
                let mut out =
                    Vec::with_capacity((uncompressed as usize).min(data.len().saturating_mul(4)));
                flate2::read::DeflateDecoder::new(data)
                    .take(uncompressed + 1)
                    .read_to_end(&mut out)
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

    fn read(bytes: &[u8]) -> crate::error::Result<Vec<u8>> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ct.sym");
        std::fs::write(&path, bytes).unwrap();
        let zip = Zip::open(&path)?;
        let mut entries = Vec::new();
        zip.scan_names(|central, name| entries.push((central, name.to_vec())))?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].1, b"A/x.sig");
        zip.read(entries[0].0).map(|bytes| bytes.into_owned())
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
