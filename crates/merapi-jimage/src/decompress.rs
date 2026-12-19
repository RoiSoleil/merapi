use std::cell::RefCell;
use std::io;

use flate2::{Decompress, FlushDecompress, Status};

use crate::error::Result;
use crate::jimage::{JImage, MAX_RESOURCE_SIZE};

thread_local! {
    static INFLATER: RefCell<Decompress> = RefCell::new(Decompress::new(false));
}

pub(crate) fn inflate_into(
    zlib_header: bool,
    input: &[u8],
    out: &mut Vec<u8>,
    limit: u64,
) -> io::Result<()> {
    INFLATER.with(|cell| {
        let mut decoder = cell.borrow_mut();
        decoder.reset(zlib_header);
        let mut at = 0usize;
        while (out.len() as u64) < limit {
            if out.len() == out.capacity() {
                let room = (limit - out.len() as u64).min(32 * 1024) as usize;
                out.reserve_exact(room.max(1));
            }
            let before_in = decoder.total_in();
            let before_out = decoder.total_out();
            let flush = if at == input.len() {
                FlushDecompress::Finish
            } else {
                FlushDecompress::None
            };
            let status = decoder
                .decompress_vec(&input[at..], out, flush)
                .map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidInput, "corrupt deflate stream")
                })?;
            let consumed = (decoder.total_in() - before_in) as usize;
            at += consumed;
            let produced = decoder.total_out() != before_out;
            match status {
                Status::StreamEnd => break,
                Status::Ok | Status::BufError => {
                    if produced {
                        continue;
                    }
                    if at == input.len() {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "incomplete deflate stream",
                        ));
                    }
                    if consumed == 0 {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "corrupt deflate stream",
                        ));
                    }
                }
            }
        }
        Ok(())
    })
}

const HEADER_MAGIC: u32 = 0xCAFE_FAFA;
const HEADER_SIZE: usize = 29;

const CONSTANT_UTF8: u8 = 1;
const EXTERNALIZED_STRING: u8 = 23;
const EXTERNALIZED_STRING_DESCRIPTOR: u8 = 25;

pub(crate) fn decompress(image: &JImage, compressed: &[u8]) -> Result<Vec<u8>> {
    let order = image.byte_order();
    let mut content = compressed.to_vec();
    loop {
        if content.len() < HEADER_SIZE || order.read_u32(&content, 0) != Some(HEADER_MAGIC) {
            return Ok(content);
        }
        let uncompressed = order.read_u64(&content, 12).unwrap_or(0);
        let name_offset = order.read_u32(&content, 20).unwrap_or(0);
        let payload = &content[HEADER_SIZE..];
        content = match image.string_bytes(name_offset)? {
            b"zip" => inflate(image, payload, uncompressed)?,
            b"compact-cp" => StringSharing {
                image,
                input: payload,
                at: 0,
            }
            .normalize()?,
            other => {
                return Err(image.corrupt(format!(
                    "plugin not found: {}",
                    String::from_utf8_lossy(other)
                )));
            }
        };
    }
}

fn inflate(image: &JImage, input: &[u8], uncompressed: u64) -> Result<Vec<u8>> {
    if uncompressed > MAX_RESOURCE_SIZE {
        return Err(image.corrupt(format!("bad uncompressed size: {uncompressed}")));
    }
    let size = uncompressed as usize;
    let mut out = Vec::with_capacity(size.min(input.len().saturating_mul(4)));
    inflate_into(true, input, &mut out, uncompressed)
        .map_err(|e| image.corrupt(format!("zip decompression failed: {e}")))?;
    if out.len() != size {
        return Err(image.corrupt("resource content size mismatch"));
    }
    Ok(out)
}

struct StringSharing<'a> {
    image: &'a JImage,
    input: &'a [u8],
    at: usize,
}

impl<'a> StringSharing<'a> {
    fn truncated(&self) -> crate::error::Error {
        self.image.corrupt("truncated string-sharing resource")
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let input = self.input;
        let slice = self
            .at
            .checked_add(n)
            .and_then(|end| input.get(self.at..end))
            .ok_or_else(|| self.truncated())?;
        self.at += n;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let b = self.bytes(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn compressed_int(&mut self) -> Result<u32> {
        let header = self.u8()?;
        let (size, mut value) = compressed_header(header);
        for &b in self.bytes(size.saturating_sub(1))? {
            value = (value << 8) | b as u32;
        }
        Ok(value)
    }

    fn normalize(mut self) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(self.input.len() * 2);
        out.extend_from_slice(self.bytes(8)?);
        let count = self.u16()?;
        out.extend_from_slice(&count.to_be_bytes());
        let count = count as usize;
        let mut i: usize = 1;
        while i < count {
            let tag = self.u8()?;
            match tag {
                CONSTANT_UTF8 => {
                    let length = self.u16()?;
                    out.push(CONSTANT_UTF8);
                    out.extend_from_slice(&length.to_be_bytes());
                    out.extend_from_slice(self.bytes(length as usize)?);
                }
                EXTERNALIZED_STRING => {
                    let index = self.compressed_int()?;
                    let string = self.image.string_bytes(index)?;
                    push_utf8(self.image, &mut out, string)?;
                }
                EXTERNALIZED_STRING_DESCRIPTOR => {
                    let descriptor = self.reconstruct()?;
                    push_utf8(self.image, &mut out, &descriptor)?;
                }
                _ => {
                    let size = constant_size(tag).ok_or_else(|| {
                        self.image.corrupt(format!(
                            "unknown constant pool tag {tag} in shared resource"
                        ))
                    })?;
                    if tag == 5 || tag == 6 {
                        if i + 1 >= count {
                            return Err(self.image.corrupt(
                                "long or double constant in the last constant pool slot",
                            ));
                        }
                        i += 1;
                    }
                    out.push(tag);
                    out.extend_from_slice(self.bytes(size)?);
                }
            }
            i += 1;
        }
        out.extend_from_slice(&self.input[self.at..]);
        Ok(out)
    }

    fn reconstruct(&mut self) -> Result<Vec<u8>> {
        let descriptor = self.image.string_bytes(self.compressed_int()?)?;
        let length = self.compressed_int()? as usize;
        let flow = self.bytes(length)?;
        let mut indices = Vec::new();
        let mut at = 0;
        while at < flow.len() {
            let (size, mut value) = compressed_header(flow[at]);
            for k in 1..size {
                value = (value << 8) | *flow.get(at + k).ok_or_else(|| self.truncated())? as u32;
            }
            indices.push(value);
            at += size.max(1);
        }
        let mut indices = indices.into_iter();
        let mut next = || indices.next().ok_or_else(|| self.truncated());
        let mut out = Vec::with_capacity(descriptor.len() * 2);
        for &c in descriptor {
            out.push(c);
            if c == b'L' {
                let package = self.image.string_bytes(next()?)?;
                if !package.is_empty() {
                    out.extend_from_slice(package);
                    out.push(b'/');
                }
                out.extend_from_slice(self.image.string_bytes(next()?)?);
            }
        }
        Ok(out)
    }
}

fn compressed_header(header: u8) -> (usize, u32) {
    if header & 0x80 != 0 {
        (((header >> 5) & 3) as usize, (header & 0x1F) as u32)
    } else {
        (4, header as u32)
    }
}

fn push_utf8(image: &JImage, out: &mut Vec<u8>, string: &[u8]) -> Result<()> {
    let length =
        u16::try_from(string.len()).map_err(|_| image.corrupt("shared string too long"))?;
    out.push(CONSTANT_UTF8);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(string);
    Ok(())
}

fn constant_size(tag: u8) -> Option<usize> {
    Some(match tag {
        3 | 4 => 4,
        5 | 6 => 8,
        7 | 8 => 2,
        9..=12 => 4,
        15 => 3,
        16 => 2,
        17 | 18 => 4,
        19 | 20 => 2,
        _ => return None,
    })
}
