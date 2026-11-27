use std::fmt;
use std::marker::PhantomData;

use crate::error::{Error, ErrorKind, Result};

pub(crate) const MAX_DEPTH: u16 = 256;

#[derive(Clone, Copy)]
pub struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
    base: usize,
    depth: u16,
}

impl<'a> Cursor<'a> {
    #[inline]
    pub fn new(data: &'a [u8], base: usize) -> Cursor<'a> {
        Cursor {
            data,
            pos: 0,
            base,
            depth: 0,
        }
    }

    #[inline]
    pub fn offset(&self) -> usize {
        self.base + self.pos
    }

    #[inline]
    pub fn pos(&self) -> usize {
        self.pos
    }

    #[inline]
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.pos >= self.data.len()
    }

    #[inline]
    pub fn error(&self, kind: ErrorKind) -> Error {
        Error::new(kind, self.offset())
    }

    #[inline]
    fn eof(&self) -> Error {
        self.error(ErrorKind::UnexpectedEof)
    }

    #[inline]
    pub fn u1(&mut self) -> Result<u8> {
        match self.data.get(self.pos) {
            Some(&b) => {
                self.pos += 1;
                Ok(b)
            }
            None => Err(self.eof()),
        }
    }

    #[inline]
    pub fn u2(&mut self) -> Result<u16> {
        match self.data.get(self.pos..self.pos + 2) {
            Some(b) => {
                self.pos += 2;
                Ok(u16::from_be_bytes([b[0], b[1]]))
            }
            None => Err(self.eof()),
        }
    }

    #[inline]
    pub fn u4(&mut self) -> Result<u32> {
        match self.data.get(self.pos..self.pos + 4) {
            Some(b) => {
                self.pos += 4;
                Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            }
            None => Err(self.eof()),
        }
    }

    #[inline]
    pub fn i1(&mut self) -> Result<i8> {
        self.u1().map(|v| v as i8)
    }

    #[inline]
    pub fn i2(&mut self) -> Result<i16> {
        self.u2().map(|v| v as i16)
    }

    #[inline]
    pub fn i4(&mut self) -> Result<i32> {
        self.u4().map(|v| v as i32)
    }

    #[inline]
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or_else(|| self.eof())?;
        match self.data.get(self.pos..end) {
            Some(b) => {
                self.pos = end;
                Ok(b)
            }
            None => Err(self.eof()),
        }
    }

    #[inline]
    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.bytes(n).map(|_| ())
    }

    pub fn sub(&mut self, n: usize) -> Result<Cursor<'a>> {
        let base = self.offset();
        let depth = self.depth;
        let data = self.bytes(n)?;
        Ok(Cursor {
            data,
            pos: 0,
            base,
            depth,
        })
    }

    pub fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    pub fn finish(&self) -> Result<()> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(self.error(ErrorKind::TrailingBytes))
        }
    }

    pub(crate) fn enter(&mut self) -> Result<()> {
        if self.depth >= MAX_DEPTH {
            return Err(self.error(ErrorKind::TooDeep));
        }
        self.depth += 1;
        Ok(())
    }

    pub(crate) fn leave(&mut self) {
        self.depth -= 1;
    }

    pub fn seq<T: Decode<'a>>(&mut self, count: usize) -> Result<Seq<'a, T>> {
        let start = self.pos;
        let base = self.offset();
        for _ in 0..count {
            T::skip(self)?;
        }
        Ok(Seq {
            data: &self.data[start..self.pos],
            count,
            base,
            depth: self.depth,
            marker: PhantomData,
        })
    }

    pub fn table<T: FixedEntry>(&mut self, count: usize) -> Result<Table<'a, T>> {
        let data = self.bytes(count * T::SIZE)?;
        Ok(Table {
            data,
            marker: PhantomData,
        })
    }

    pub fn table_u2<T: FixedEntry>(&mut self) -> Result<Table<'a, T>> {
        let n = self.u2()? as usize;
        self.table(n)
    }

    pub fn seq_u2<T: Decode<'a>>(&mut self) -> Result<Seq<'a, T>> {
        let n = self.u2()? as usize;
        self.seq(n)
    }
}

pub trait Decode<'a>: Sized {
    fn decode(c: &mut Cursor<'a>) -> Result<Self>;

    fn skip(c: &mut Cursor<'a>) -> Result<()> {
        Self::decode(c).map(|_| ())
    }
}

pub trait FixedEntry: Sized {
    const SIZE: usize;
    fn read(b: &[u8]) -> Self;
}

#[inline]
pub(crate) fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

#[inline]
pub(crate) fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl FixedEntry for u16 {
    const SIZE: usize = 2;
    fn read(b: &[u8]) -> u16 {
        be16(b, 0)
    }
}

impl FixedEntry for i32 {
    const SIZE: usize = 4;
    fn read(b: &[u8]) -> i32 {
        be32(b, 0) as i32
    }
}

impl FixedEntry for (i32, i32) {
    const SIZE: usize = 8;
    fn read(b: &[u8]) -> (i32, i32) {
        (be32(b, 0) as i32, be32(b, 4) as i32)
    }
}

pub struct Table<'a, T> {
    data: &'a [u8],
    marker: PhantomData<T>,
}

impl<T> Clone for Table<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Table<'_, T> {}

impl<'a, T: FixedEntry> Table<'a, T> {
    pub fn empty() -> Table<'a, T> {
        Table {
            data: &[],
            marker: PhantomData,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.data.len() / T::SIZE
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    #[inline]
    pub fn get(&self, i: usize) -> Option<T> {
        let start = i.checked_mul(T::SIZE)?;
        let end = start.checked_add(T::SIZE)?;
        self.data.get(start..end).map(T::read)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = T> + 'a
    where
        T: 'a,
    {
        self.data.chunks_exact(T::SIZE).map(T::read)
    }

    pub fn raw(&self) -> &'a [u8] {
        self.data
    }
}

impl<T: FixedEntry + fmt::Debug> fmt::Debug for Table<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

pub struct Seq<'a, T> {
    data: &'a [u8],
    count: usize,
    base: usize,
    depth: u16,
    marker: PhantomData<T>,
}

impl<T> Clone for Seq<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Seq<'_, T> {}

impl<'a, T: Decode<'a>> Seq<'a, T> {
    pub fn empty() -> Seq<'a, T> {
        Seq {
            data: &[],
            count: 0,
            base: 0,
            depth: 0,
            marker: PhantomData,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.count
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn raw(&self) -> &'a [u8] {
        self.data
    }

    pub fn iter(&self) -> SeqIter<'a, T> {
        SeqIter {
            cursor: Cursor {
                data: self.data,
                pos: 0,
                base: self.base,
                depth: self.depth,
            },
            left: self.count,
            marker: PhantomData,
        }
    }

    pub fn to_vec(&self) -> Result<Vec<T>> {
        self.iter().collect()
    }
}

impl<'a, T: Decode<'a> + fmt::Debug> fmt::Debug for Seq<'a, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<'a, T: Decode<'a>> IntoIterator for Seq<'a, T> {
    type Item = Result<T>;
    type IntoIter = SeqIter<'a, T>;
    fn into_iter(self) -> SeqIter<'a, T> {
        self.iter()
    }
}

pub struct SeqIter<'a, T> {
    cursor: Cursor<'a>,
    left: usize,
    marker: PhantomData<T>,
}

impl<'a, T: Decode<'a>> Iterator for SeqIter<'a, T> {
    type Item = Result<T>;

    fn next(&mut self) -> Option<Result<T>> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        let r = T::decode(&mut self.cursor);
        if r.is_err() {
            self.left = 0;
        }
        Some(r)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_get_does_not_overflow() {
        let data = [0u8; 16];
        let mut c = Cursor::new(&data, 0);
        let t: Table<'_, (i32, i32)> = c.table(2).unwrap();
        assert!(t.get(1).is_some());
        assert!(t.get(2).is_none());
        assert!(t.get(usize::MAX / 8).is_none());
        assert!(t.get(usize::MAX).is_none());
    }
}
