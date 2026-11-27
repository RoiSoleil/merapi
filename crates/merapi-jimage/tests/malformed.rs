use std::path::Path;

use merapi_jimage::{CtSym, JImage, Platform};

struct Image {
    strings: Vec<u8>,
    redirect: i32,
    content: Vec<u8>,
    compressed: u32,
    uncompressed: u32,
}

impl Image {
    fn new() -> Image {
        Image {
            strings: vec![0],
            redirect: -1,
            content: Vec::new(),
            compressed: 0,
            uncompressed: 0,
        }
    }

    fn string(&mut self, s: &str) -> u32 {
        let offset = self.strings.len() as u32;
        self.strings.extend_from_slice(s.as_bytes());
        self.strings.push(0);
        offset
    }

    fn write(mut self, path: &Path) {
        let module = self.string("m");
        let parent = self.string("a");
        let base = self.string("B");
        let extension = self.string("class");
        let mut locations = vec![0u8];
        let location_offset = locations.len() as u32;
        for (kind, value) in [
            (1u8, module),
            (2, parent),
            (3, base),
            (4, extension),
            (5, 0),
            (6, self.compressed),
            (7, self.uncompressed),
        ] {
            locations.push((kind << 3) | 3);
            locations.extend_from_slice(&value.to_be_bytes());
        }
        locations.push(0);
        let mut out = Vec::new();
        for slot in [
            0xCAFE_DADAu32,
            1 << 16,
            0,
            1,
            1,
            locations.len() as u32,
            self.strings.len() as u32,
        ] {
            out.extend_from_slice(&slot.to_le_bytes());
        }
        out.extend_from_slice(&self.redirect.to_le_bytes());
        out.extend_from_slice(&location_offset.to_le_bytes());
        out.extend_from_slice(&locations);
        out.extend_from_slice(&self.strings);
        out.extend_from_slice(&self.content);
        std::fs::write(path, out).unwrap();
    }
}

fn compressed_header(name: u32, compressed: u64, uncompressed: u64) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0xCAFE_FAFAu32.to_le_bytes());
    out.extend_from_slice(&compressed.to_le_bytes());
    out.extend_from_slice(&uncompressed.to_le_bytes());
    out.extend_from_slice(&name.to_le_bytes());
    out.extend_from_slice(&(-1i32).to_le_bytes());
    out.push(1);
    out
}

fn read_resource(path: &Path) -> merapi_jimage::Result<Vec<u8>> {
    let image = JImage::open(path)?;
    let location = image
        .find("/m/a/B.class")?
        .expect("resource is found by its name");
    image.read(&location).map(|bytes| bytes.into_owned())
}

#[test]
fn well_formed_image_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    let mut image = Image::new();
    image.content = b"hello".to_vec();
    image.uncompressed = 5;
    image.write(&path);
    assert_eq!(read_resource(&path).unwrap(), b"hello");
}

#[test]
fn redirect_of_i32_min_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    let mut image = Image::new();
    image.redirect = i32::MIN;
    image.write(&path);
    let image = JImage::open(&path).unwrap();
    assert!(image.find("/m/a/B.class").unwrap().is_none());
}

#[test]
fn huge_zip_size_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    let mut image = Image::new();
    let zip = image.string("zip");
    image.content = compressed_header(zip, 8, u64::MAX);
    image
        .content
        .extend_from_slice(&[0x78, 0x9C, 0, 0, 0, 0, 0, 0]);
    image.compressed = image.content.len() as u32;
    image.uncompressed = 16;
    image.write(&path);
    assert!(read_resource(&path).is_err());
}

#[test]
fn huge_location_size_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    let mut image = Image::new();
    image.uncompressed = u32::MAX;
    image.write(&path);
    assert!(read_resource(&path).is_err());
}

#[test]
fn string_sharing_long_in_last_slot_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    let mut image = Image::new();
    let sharing = image.string("compact-cp");
    let mut class = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 61, 0xFF, 0xFF];
    for _ in 1..0xFFFE {
        class.extend_from_slice(&[3, 0, 0, 0, 0]);
    }
    class.push(5);
    class.extend_from_slice(&[0; 8]);
    image.content = compressed_header(sharing, class.len() as u64, class.len() as u64);
    image.content.extend_from_slice(&class);
    image.compressed = image.content.len() as u32;
    image.uncompressed = class.len() as u32;
    image.write(&path);
    assert!(read_resource(&path).is_err());
}

#[test]
fn string_sharing_truncated_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    let mut image = Image::new();
    let sharing = image.string("compact-cp");
    let class = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 61, 0, 3, 23, 0x80];
    image.content = compressed_header(sharing, class.len() as u64, 100);
    image.content.extend_from_slice(&class);
    image.compressed = image.content.len() as u32;
    image.uncompressed = 100;
    image.write(&path);
    assert!(read_resource(&path).is_err());
}

#[test]
fn unknown_decompressor_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    let mut image = Image::new();
    let other = image.string("lz4");
    image.content = compressed_header(other, 1, 1);
    image.content.push(0);
    image.compressed = image.content.len() as u32;
    image.uncompressed = 1;
    image.write(&path);
    assert!(read_resource(&path).is_err());
}

#[test]
fn truncated_index_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    let mut header = Vec::new();
    for slot in [0xCAFE_DADAu32, 1 << 16, 0, 1, u32::MAX, 10, 10] {
        header.extend_from_slice(&slot.to_le_bytes());
    }
    std::fs::write(&path, &header).unwrap();
    assert!(JImage::open(&path).is_err());
}

#[test]
fn image_without_directories_has_no_modules() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    Image::new().write(&path);
    let image = JImage::open(&path).unwrap();
    assert!(image.modules().unwrap().is_empty());
    assert!(image.packages().unwrap().is_empty());
}

#[test]
fn garbage_ct_sym_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("lib");
    std::fs::create_dir(&lib).unwrap();
    std::fs::write(lib.join("ct.sym"), b"PK\x05\x06 truncated").unwrap();
    assert!(CtSym::open(lib.join("ct.sym")).is_err());
    assert!(Platform::release(dir.path(), 17).is_err());
    let mut eocd = vec![0x50, 0x4B, 0x05, 0x06];
    eocd.extend_from_slice(&[0; 8]);
    eocd.extend_from_slice(&u32::MAX.to_le_bytes());
    eocd.extend_from_slice(&u32::MAX.to_le_bytes());
    eocd.extend_from_slice(&[0; 2]);
    std::fs::write(lib.join("ct.sym"), &eocd).unwrap();
    assert!(CtSym::open(lib.join("ct.sym")).is_err());
}
