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
        let mut width = 1;
        let constant = match tag {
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
                if i + 1 >= count {
                    return None;
                }
                r.bytes(8)?;
                width = 2;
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
        pool[i] = constant;
        i += width;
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

#[cfg(test)]
mod tests {
    use super::module_exports;

    fn header(count: u16) -> Vec<u8> {
        let mut out = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 53];
        out.extend_from_slice(&count.to_be_bytes());
        out
    }

    #[test]
    fn long_in_last_slot_is_rejected() {
        let mut data = header(2);
        data.push(5);
        data.extend_from_slice(&[0; 8]);
        assert_eq!(module_exports(&data), None);
        let mut data = header(3);
        data.push(6);
        data.extend_from_slice(&[0; 8]);
        data.extend_from_slice(&[0; 8]);
        assert_eq!(module_exports(&data), None);
    }

    #[test]
    fn truncated_inputs_are_rejected() {
        assert_eq!(module_exports(&[]), None);
        assert_eq!(module_exports(&[0xCA, 0xFE, 0xBA, 0xBE]), None);
        let mut data = header(0xFFFF);
        data.push(1);
        assert_eq!(module_exports(&data), None);
        let mut data = header(1);
        data.extend_from_slice(&[0; 6]);
        data.extend_from_slice(&[0xFF, 0xFF]);
        assert_eq!(module_exports(&data), None);
    }

    #[test]
    fn exports_are_read() {
        let mut data = header(5);
        for s in [&b"Module"[..], b"p/q"] {
            data.push(1);
            data.extend_from_slice(&(s.len() as u16).to_be_bytes());
            data.extend_from_slice(s);
        }
        data.extend_from_slice(&[20, 0, 2]);
        data.extend_from_slice(&[19, 0, 2]);
        data.extend_from_slice(&[0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        data.extend_from_slice(&[0, 1, 0, 1]);
        let body = [0, 4, 0, 0, 0, 0, 0, 0, 0, 1, 0, 3, 0, 0, 0, 0];
        data.extend_from_slice(&(body.len() as u32).to_be_bytes());
        data.extend_from_slice(&body);
        assert_eq!(module_exports(&data), Some(vec!["p/q".to_string()]));
    }
}
