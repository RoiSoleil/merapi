struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let slice = self.data.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(slice)
    }

    fn u16(&mut self) -> Option<u16> {
        let b = self.bytes(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        let b = self.bytes(4)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn skip_members(&mut self) -> Option<()> {
        for _ in 0..self.u16()? {
            self.bytes(6)?;
            self.skip_attributes()?;
        }
        Some(())
    }

    fn skip_attributes(&mut self) -> Option<()> {
        for _ in 0..self.u16()? {
            self.bytes(2)?;
            let length = self.u32()? as usize;
            self.bytes(length)?;
        }
        Some(())
    }
}

#[derive(Clone, Copy)]
enum Constant<'a> {
    Utf8(&'a [u8]),
    Package(u16),
    Other,
}

pub(crate) fn module_exports(data: &[u8]) -> Option<Vec<String>> {
    let mut r = Reader { data, at: 0 };
    if r.u32()? != 0xCAFE_BABE {
        return None;
    }
    r.bytes(4)?;
    let count = r.u16()? as usize;
    let mut pool = vec![Constant::Other; count.max(1)];
    let mut i = 1;
    while i < count {
        let tag = r.bytes(1)?[0];
        pool[i] = match tag {
            1 => {
                let length = r.u16()? as usize;
                Constant::Utf8(r.bytes(length)?)
            }
            20 => Constant::Package(r.u16()?),
            3 | 4 | 9..=12 | 17 | 18 => {
                r.bytes(4)?;
                Constant::Other
            }
            5 | 6 => {
                r.bytes(8)?;
                i += 1;
                Constant::Other
            }
            7 | 8 | 16 | 19 => {
                r.bytes(2)?;
                Constant::Other
            }
            15 => {
                r.bytes(3)?;
                Constant::Other
            }
            _ => return None,
        };
        i += 1;
    }
    let utf8 = |index: u16| match pool.get(index as usize) {
        Some(Constant::Utf8(bytes)) => Some(*bytes),
        _ => None,
    };
    r.bytes(6)?;
    let interfaces = r.u16()? as usize;
    r.bytes(interfaces * 2)?;
    r.skip_members()?;
    r.skip_members()?;
    for _ in 0..r.u16()? {
        let name = utf8(r.u16()?)?;
        let length = r.u32()? as usize;
        let body = r.bytes(length)?;
        if name != b"Module" {
            continue;
        }
        let mut m = Reader { data: body, at: 0 };
        m.bytes(6)?;
        let requires = m.u16()? as usize;
        m.bytes(requires * 6)?;
        let exports = m.u16()?;
        let mut packages = Vec::with_capacity(exports as usize);
        for _ in 0..exports {
            let Constant::Package(name_index) = *pool.get(m.u16()? as usize)? else {
                return None;
            };
            packages.push(crate::mutf8::decode(utf8(name_index)?).into_owned());
            m.bytes(2)?;
            let targets = m.u16()? as usize;
            m.bytes(targets * 2)?;
        }
        return Some(packages);
    }
    Some(Vec::new())
}
