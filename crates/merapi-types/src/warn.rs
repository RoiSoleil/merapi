#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Warner {
    pub unchecked: bool,
    pub silent_unchecked: bool,
    pub varargs: bool,
    pub(crate) incorporated: bool,
    pub(crate) keeps_bounds: bool,
    pub(crate) collects: bool,
    pub(crate) waiting: bool,
    pub erases_result: bool,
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

    pub(crate) fn leave_unchecked(&mut self) {
        self.unchecked = false;
        self.silent_unchecked = true;
        self.incorporated = true;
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
        self.incorporated |= other.incorporated;
        self.waiting |= other.waiting;
        self.erases_result |= other.erases_result;
    }
}
