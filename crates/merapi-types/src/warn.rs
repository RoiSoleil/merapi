#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Warner {
    pub unchecked: bool,
    pub silent_unchecked: bool,
    pub varargs: bool,
}

impl Warner {
    pub fn new() -> Warner {
        Warner::default()
    }

    pub fn warn_unchecked(&mut self) {
        self.unchecked = true;
    }

    pub fn silent_warn_unchecked(&mut self) {
        self.silent_unchecked = true;
    }

    pub fn has_unchecked(&self) -> bool {
        self.unchecked || self.silent_unchecked
    }

    pub fn has_non_silent_unchecked(&self) -> bool {
        self.unchecked
    }

    pub fn clear(&mut self) {
        *self = Warner::default();
    }

    pub fn merge(&mut self, other: &Warner) {
        self.unchecked |= other.unchecked;
        self.silent_unchecked |= other.silent_unchecked;
        self.varargs |= other.varargs;
    }
}
