#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bits {
    words: Vec<u64>,
}

impl Bits {
    pub fn new() -> Bits {
        Bits { words: Vec::new() }
    }

    fn ensure(&mut self, bit: usize) {
        let w = bit / 64 + 1;
        if self.words.len() < w {
            self.words.resize(w, 0);
        }
    }

    pub fn incl(&mut self, bit: usize) {
        self.ensure(bit);
        self.words[bit / 64] |= 1 << (bit % 64);
    }

    pub fn excl(&mut self, bit: usize) {
        if let Some(w) = self.words.get_mut(bit / 64) {
            *w &= !(1 << (bit % 64));
        }
    }

    pub fn is_member(&self, bit: usize) -> bool {
        self.words
            .get(bit / 64)
            .is_some_and(|w| w & (1 << (bit % 64)) != 0)
    }

    pub fn incl_range(&mut self, from: usize, to: usize) {
        for b in from..to {
            self.incl(b);
        }
    }

    pub fn exclude_from(&mut self, from: usize) {
        let n = self.words.len() * 64;
        for b in from..n {
            self.excl(b);
        }
    }

    pub fn and_set(&mut self, other: &Bits) -> &mut Bits {
        for (i, w) in self.words.iter_mut().enumerate() {
            *w &= other.words.get(i).copied().unwrap_or(0);
        }
        self
    }

    pub fn or_set(&mut self, other: &Bits) -> &mut Bits {
        if self.words.len() < other.words.len() {
            self.words.resize(other.words.len(), 0);
        }
        for (i, w) in other.words.iter().enumerate() {
            self.words[i] |= w;
        }
        self
    }

    pub fn diff_set(&mut self, other: &Bits) -> &mut Bits {
        for (i, w) in self.words.iter_mut().enumerate() {
            *w &= !other.words.get(i).copied().unwrap_or(0);
        }
        self
    }

    pub fn next_bit(&self, from: usize) -> Option<usize> {
        let n = self.words.len() * 64;
        (from..n).find(|&b| self.is_member(b))
    }
}
