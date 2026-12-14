pub const REACHABLE: u8 = 0;
pub const UNREACHABLE_OR_DEAD: u8 = 1;
pub const UNREACHABLE_BY_NULLANALYSIS: u8 = 2;
pub const UNREACHABLE: u8 = UNREACHABLE_OR_DEAD | UNREACHABLE_BY_NULLANALYSIS;
pub const NULL_FLAG_MASK: u8 = 4;
pub const UNROOTED: u8 = 64;

pub const UNKNOWN: u32 = 1;
pub const NULL: u32 = 2;
pub const NON_NULL: u32 = 4;
pub const POTENTIALLY_UNKNOWN: u32 = 8;
pub const POTENTIALLY_NULL: u32 = 16;
pub const POTENTIALLY_NON_NULL: u32 = 32;

const WORDS: usize = 4;
const BITS: u32 = 64 * WORDS as u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct W([u64; WORDS]);

impl W {
    pub const ZERO: W = W([0; WORDS]);

    fn bit(slot: u32) -> W {
        let mut w = W::ZERO;
        w.0[(slot / 64) as usize] = 1u64 << (slot % 64);
        w
    }

    fn is_zero(&self) -> bool {
        self.0.iter().all(|x| *x == 0)
    }
}

impl PartialEq<i32> for W {
    fn eq(&self, other: &i32) -> bool {
        *other == 0 && self.is_zero()
    }
}

impl std::ops::BitAnd for W {
    type Output = W;
    fn bitand(self, o: W) -> W {
        W(std::array::from_fn(|i| self.0[i] & o.0[i]))
    }
}

impl std::ops::BitOr for W {
    type Output = W;
    fn bitor(self, o: W) -> W {
        W(std::array::from_fn(|i| self.0[i] | o.0[i]))
    }
}

impl std::ops::BitXor for W {
    type Output = W;
    fn bitxor(self, o: W) -> W {
        W(std::array::from_fn(|i| self.0[i] ^ o.0[i]))
    }
}

impl std::ops::Not for W {
    type Output = W;
    fn not(self) -> W {
        W(std::array::from_fn(|i| !self.0[i]))
    }
}

impl std::ops::BitAndAssign for W {
    fn bitand_assign(&mut self, o: W) {
        *self = *self & o;
    }
}

impl std::ops::BitOrAssign for W {
    fn bitor_assign(&mut self, o: W) {
        *self = *self | o;
    }
}

impl std::ops::BitXorAssign for W {
    fn bitxor_assign(&mut self, o: W) {
        *self = *self ^ o;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Var {
    pub slot: u32,
    pub base: bool,
    pub constant: bool,
}

impl Var {
    fn mask(self) -> Option<W> {
        (self.slot < BITS).then(|| W::bit(self.slot))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ufi {
    pub tag: u8,
    pub def: W,
    pub pot: W,
    pub n1: W,
    pub n2: W,
    pub n3: W,
    pub n4: W,
    pub i_n: W,
    pub i_nn: W,
    pub i_def_n: W,
    pub i_def_nn: W,
    pub dead_end: bool,
}

impl Ufi {
    pub fn initial() -> Ufi {
        Ufi {
            tag: 0,
            def: W::ZERO,
            pot: W::ZERO,
            n1: W::ZERO,
            n2: W::ZERO,
            n3: W::ZERO,
            n4: W::ZERO,
            i_n: W::ZERO,
            i_nn: W::ZERO,
            i_def_n: W::ZERO,
            i_def_nn: W::ZERO,
            dead_end: false,
        }
    }

    pub fn dead_end() -> Ufi {
        Ufi {
            tag: UNREACHABLE,
            dead_end: true,
            ..Ufi::initial()
        }
    }

    fn has_nulls(&self) -> bool {
        self.tag & NULL_FLAG_MASK != 0
    }

    pub fn add_info_from(&mut self, other: &Ufi, handle_inits: bool) {
        if self.dead_end || other.dead_end {
            return;
        }
        if handle_inits {
            self.def |= other.def;
            self.pot |= other.pot;
        }
        let this_had = self.has_nulls();
        if other.has_nulls() {
            if !this_had {
                self.n1 = other.n1;
                self.n2 = other.n2;
                self.n3 = other.n3;
                self.n4 = other.n4;
                self.i_n = other.i_n;
                self.i_nn = other.i_nn;
                self.i_def_n = other.i_def_n;
                self.i_def_nn = other.i_def_nn;
            } else {
                let (mut a1, mut a2, mut a3, mut a4) = (self.n1, self.n2, self.n3, self.n4);
                let prot_nn = a1 & a2 & a3 & a4;
                let accept_non_null = other.i_nn;
                let accept_null = other.i_n | prot_nn;
                let dont_reset = !prot_nn | accept_non_null;
                a1 &= dont_reset;
                a2 &= dont_reset & accept_null;
                a3 &= dont_reset & accept_non_null;
                a4 &= dont_reset;
                a1 &= a2 | a3 | a4;
                let (b1, b2, b3, b4) = (other.n1, other.n2, other.n3, other.n4);
                let (na1, na2, na3, na4) = (!a1, !a2, !a3, !a4);
                let (nb1, nb2, nb3, nb4) = (!b1, !b2, !b3, !b4);
                self.n1 =
                    b1 | a1 & (a3 & a4 & nb2 & nb4 | (na4 | na3) & (na2 & nb2 | a2 & nb3 & nb4));
                self.n2 = b2 & (nb4 | nb3)
                    | na3 & na4 & b2
                    | a2 & (nb3 & nb4 | nb1 & (na3 | na1) | a1 & b2);
                self.n3 = b3
                    & (nb1 & (b2 | a2 | na1) | b1 & (b4 | nb2 | a1 & a3) | na1 & na2 & na4)
                    | a3 & nb2 & nb4
                    | nb1 & ((na2 & a4 | na1) & a3 | a1 & na2 & na4 & b2);
                self.n4 = nb1
                    & (a4 & (na3 & nb3 | (a3 | na2) & nb2)
                        | a1 & (a3 & nb2 & b4 | a2 & b2 & (b4 | a3 & na4 & nb3)))
                    | b1 & (a3 & a4 & b4
                        | na2 & na4 & nb3 & b4
                        | a2 & ((b3 | a4) & b4 | na3 & a4 & b2 & b3)
                        | na1 & (b4 | (a4 | a2) & b2 & b3))
                    | (na1 & (na3 & nb3 | na2 & nb2) | a1 & (nb2 & nb3 | a2 & a3)) & b4;
                self.i_n &= other.i_n;
                self.i_nn &= other.i_nn;
                self.i_def_n &= other.i_def_n;
                self.i_def_nn &= other.i_def_nn;
            }
            self.tag |= NULL_FLAG_MASK;
        }
    }

    pub fn add_potential_initializations_from(&mut self, other: &Ufi) {
        if self.dead_end || other.dead_end {
            return;
        }
        self.pot |= other.pot;
        self.add_potential_null_info_from(other);
    }

    pub fn add_potential_null_info_from(&mut self, other: &Ufi) {
        if self.tag & UNREACHABLE != 0 || other.tag & UNREACHABLE != 0 || !other.has_nulls() {
            return;
        }
        let (b1, b2, b3, b4) = (other.n1, other.n2, other.n3, other.n4);
        let (nb1, nb2, nb3, nb4) = (!b1, !b2, !b3, !b4);
        if self.has_nulls() {
            let (a1, a2, a3, a4) = (self.n1, self.n2, self.n3, self.n4);
            let (na1, na2, na3, na4) = (!a1, !a2, !a3, !a4);
            self.n1 = a1
                & (a3 & a4 & (nb2 & nb4 | b1 & b3)
                    | na2 & (b1 & b3 | (na4 | na3) & nb2)
                    | a2 & ((na4 | na3) & (nb3 & nb4 | b1 & b2)));
            self.n2 = b2 & (nb3 | nb1) | a2 & (nb3 & nb4 | b2 | na3 | na1);
            self.n3 = b3 & (nb1 & b2 | a2 & (nb2 | a3) | na1 & nb2 | a1 & na2 & na4 & b1)
                | a3 & (nb2 & nb4 | na2 & a4 | na1)
                | a1 & na2 & na4 & b2;
            self.n4 = na3 & (nb1 & nb3 & b4 | a4 & (nb3 | b1 & b2))
                | nb2 & (na3 & b1 & nb3 | na2 & (nb1 & b4 | b1 & nb3 | a4))
                | a3 & (a4 & (nb2 | b1 & b3) | a1 & a2 & (nb1 & b4 | na4 & (b2 | b1) & nb3));
            self.i_def_n &= nb3;
            self.i_def_nn &= nb2 | (b1 & b2 & b3 & b4);
        } else {
            self.n1 = W::ZERO;
            self.n2 = b2 & (nb3 | nb1);
            self.n3 = b3 & (nb1 | nb2);
            self.n4 = !b1 & !b3 & b4 | !b2 & (b1 & !b3 | !b1 & b4);
            self.i_def_n &= other.i_def_n;
            self.i_def_nn &= other.i_def_nn;
        }
        if (self.n2 | self.n3 | self.n4) != 0 {
            self.tag |= NULL_FLAG_MASK;
        } else {
            self.tag &= NULL_FLAG_MASK;
        }
    }

    pub fn accept_incoming_nullness_from(&mut self, other: &Ufi) {
        if self.i_def_nn != 0 || self.i_def_n != 0 {
            let (b1, b2, b3) = (other.n1, other.n2, other.n3);
            let (nb2, nb3, nb4) = (!b2, !b3, !other.n4);
            let accept_nn = self.i_def_nn & b1 & nb2 & b3 & nb4;
            if accept_nn != 0 {
                self.n1 |= accept_nn;
                self.n2 &= !accept_nn;
                self.n3 |= accept_nn;
                self.n4 &= !accept_nn;
            }
            let accept_n = self.i_def_n & b1 & b2 & nb3 & nb4;
            if accept_n != 0 {
                self.n1 |= accept_n;
                self.n2 |= accept_n;
                self.n3 &= !accept_n;
                self.n4 &= !accept_n;
            }
        }
    }

    fn test(&self, v: Var, bits: W) -> bool {
        v.mask().is_some_and(|m| bits & m != 0)
    }

    pub fn cannot_be_definitely_null_or_non_null(&self, v: Var) -> bool {
        if !self.has_nulls() || v.base {
            return false;
        }
        self.test(
            v,
            !self.n1 & (self.n2 & self.n3 | self.n4) | !self.n2 & !self.n3 & self.n4,
        )
    }

    pub fn cannot_be_null(&self, v: Var) -> bool {
        if !self.has_nulls() || v.base {
            return false;
        }
        self.test(v, self.n1 & self.n3 & ((self.n2 & self.n4) | !self.n2))
    }

    pub fn can_only_be_null(&self, v: Var) -> bool {
        if !self.has_nulls() || v.base {
            return false;
        }
        self.test(v, self.n1 & self.n2 & (!self.n3 | !self.n4))
    }

    pub fn is_definitely_assigned(&self, v: Var) -> bool {
        self.test(v, self.def)
    }

    pub fn is_definitely_non_null(&self, v: Var) -> bool {
        if self.tag & UNREACHABLE != 0 || !self.has_nulls() {
            return false;
        }
        if v.base || v.constant {
            return true;
        }
        self.test(v, self.n1 & self.n3 & (!self.n2 | self.n4))
    }

    pub fn is_definitely_null(&self, v: Var) -> bool {
        if self.tag & UNREACHABLE != 0 || !self.has_nulls() || v.base {
            return false;
        }
        self.test(v, self.n1 & self.n2 & (!self.n3 | !self.n4))
    }

    pub fn is_definitely_unknown(&self, v: Var) -> bool {
        if self.tag & UNREACHABLE != 0 || !self.has_nulls() {
            return false;
        }
        self.test(v, self.n1 & self.n4 & !self.n2 & !self.n3)
    }

    pub fn is_potentially_assigned(&self, v: Var) -> bool {
        self.test(v, self.pot)
    }

    pub fn has_null_info_for(&self, v: Var) -> bool {
        if self.tag & UNREACHABLE != 0 || !self.has_nulls() {
            return false;
        }
        self.test(v, self.n1 | self.n2 | self.n3 | self.n4)
    }

    pub fn is_potentially_non_null(&self, v: Var) -> bool {
        if self.tag & UNREACHABLE != 0 || !self.has_nulls() || v.base {
            return false;
        }
        self.test(v, self.n3 & (!self.n1 | !self.n2))
    }

    pub fn is_potentially_null(&self, v: Var) -> bool {
        if self.tag & UNREACHABLE != 0 || !self.has_nulls() || v.base {
            return false;
        }
        self.test(v, self.n2 & (!self.n1 | !self.n3))
    }

    pub fn is_potentially_unknown(&self, v: Var) -> bool {
        if self.tag & UNREACHABLE != 0 || !self.has_nulls() {
            return false;
        }
        self.test(v, self.n4 & (!self.n1 | !self.n2 & !self.n3))
    }

    pub fn is_protected_non_null(&self, v: Var) -> bool {
        if !self.has_nulls() || v.base {
            return false;
        }
        self.test(v, self.n1 & self.n3 & self.n4)
    }

    pub fn mark_as_compared_equal_to_non_null(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        self.tag |= NULL_FLAG_MASK;
        let Some(mask) = v.mask() else {
            return;
        };
        let (a1, a2, a3, a4) = (self.n1, self.n2, self.n3, self.n4);
        let na2 = !a2;
        if mask & a1 & na2 & !a3 & a4 != 0 {
            self.n4 &= !mask;
        } else if mask & a1 & na2 & a3 == 0 {
            self.n4 |= mask;
            if mask & a1 == 0 {
                if mask & a2 & (a3 ^ a4) != 0 {
                    self.n2 &= !mask;
                } else if mask & (a2 | a3 | a4) == 0 {
                    self.n2 |= mask;
                }
            }
        }
        self.n1 |= mask;
        self.n3 |= mask;
        self.i_n &= !mask;
        self.i_def_n &= !mask;
    }

    pub fn mark_as_compared_equal_to_null(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        self.tag |= NULL_FLAG_MASK;
        let Some(mask) = v.mask() else {
            return;
        };
        if mask & self.n1 != 0 {
            if mask & (!self.n2 | self.n3 | !self.n4) != 0 {
                self.n4 &= !mask;
            }
        } else if mask & self.n4 != 0 {
            self.n3 &= !mask;
        } else if mask & self.n2 != 0 {
            self.n3 &= !mask;
            self.n4 |= mask;
        } else {
            self.n3 |= mask;
        }
        self.n1 |= mask;
        self.n2 |= mask;
        self.i_nn &= !mask;
        self.i_def_nn &= !mask;
    }

    pub fn mark_as_definitely_assigned(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        if let Some(mask) = v.mask() {
            self.def |= mask;
            self.pot |= mask;
        }
    }

    pub fn mark_as_definitely_non_null(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        self.tag |= NULL_FLAG_MASK;
        let Some(mask) = v.mask() else {
            return;
        };
        self.n1 |= mask;
        self.n3 |= mask;
        let m = !mask;
        self.n2 &= m;
        self.n4 &= m;
        self.i_n &= m;
        self.i_nn &= m;
        self.i_def_n &= m;
    }

    pub fn mark_as_definitely_null(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        self.tag |= NULL_FLAG_MASK;
        let Some(mask) = v.mask() else {
            return;
        };
        self.n1 |= mask;
        self.n2 |= mask;
        let m = !mask;
        self.n3 &= m;
        self.n4 &= m;
        self.i_n &= m;
        self.i_nn &= m;
        self.i_def_nn &= m;
    }

    pub fn mark_as_definitely_unknown(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        self.tag |= NULL_FLAG_MASK;
        let Some(mask) = v.mask() else {
            return;
        };
        self.n1 |= mask;
        self.n4 |= mask;
        let m = !mask;
        self.n2 &= m;
        self.n3 &= m;
        self.i_n &= m;
        self.i_nn &= m;
        self.i_def_n &= m;
        self.i_def_nn &= m;
    }

    pub fn reset_null_info(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        self.tag |= NULL_FLAG_MASK;
        let Some(mask) = v.mask() else {
            return;
        };
        let m = !mask;
        self.n1 &= m;
        self.n2 &= m;
        self.n3 &= m;
        self.n4 &= m;
        self.i_n &= m;
        self.i_nn &= m;
        self.i_def_n &= m;
        self.i_def_nn &= m;
    }

    pub fn mark_potentially_unknown_bit(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        self.tag |= NULL_FLAG_MASK;
        if let Some(mask) = v.mask() {
            self.n4 |= mask;
        }
    }

    pub fn mark_potentially_null_bit(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        self.tag |= NULL_FLAG_MASK;
        if let Some(mask) = v.mask() {
            self.n2 |= mask;
            self.i_def_nn &= !mask;
        }
    }

    pub fn mark_potentially_non_null_bit(&mut self, v: Var) {
        if self.dead_end {
            return;
        }
        self.tag |= NULL_FLAG_MASK;
        if let Some(mask) = v.mask() {
            self.n3 |= mask;
            self.i_def_n &= !mask;
        }
    }

    pub fn mark_null_status(&mut self, v: Var, status: u32) {
        match status {
            UNKNOWN => self.mark_as_definitely_unknown(v),
            NULL => self.mark_as_definitely_null(v),
            NON_NULL => self.mark_as_definitely_non_null(v),
            _ => {
                self.reset_null_info(v);
                if status & POTENTIALLY_UNKNOWN != 0 {
                    self.mark_potentially_unknown_bit(v);
                }
                if status & POTENTIALLY_NULL != 0 {
                    self.mark_potentially_null_bit(v);
                }
                if status & POTENTIALLY_NON_NULL != 0 {
                    self.mark_potentially_non_null_bit(v);
                }
                if status & (POTENTIALLY_NULL | POTENTIALLY_NON_NULL | POTENTIALLY_UNKNOWN) == 0 {
                    self.mark_as_definitely_unknown(v);
                }
            }
        }
    }

    pub fn null_status(&self, v: Var) -> u32 {
        if self.is_definitely_unknown(v) {
            return UNKNOWN;
        }
        if self.is_definitely_null(v) {
            return NULL;
        }
        if self.is_definitely_non_null(v) {
            return NON_NULL;
        }
        let mut status = 0;
        if self.is_potentially_unknown(v) {
            status |= POTENTIALLY_UNKNOWN;
        }
        if self.is_potentially_null(v) {
            status |= POTENTIALLY_NULL;
        }
        if self.is_potentially_non_null(v) {
            status |= POTENTIALLY_NON_NULL;
        }
        if status > 0 { status } else { UNKNOWN }
    }

    pub fn merge_in_place(&mut self, other: &Ufi) -> Ufi {
        let merged = self.merged_with(other);
        if self.tag & UNREACHABLE_OR_DEAD == 0 {
            *self = merged.clone();
        }
        merged
    }

    pub fn merged_with(&self, other: &Ufi) -> Ufi {
        if other.tag & UNREACHABLE_OR_DEAD != 0 && !self.dead_end {
            return self.clone();
        }
        if self.tag & UNREACHABLE_OR_DEAD != 0 {
            return other.clone();
        }
        let mut out = self.clone();
        out.def &= other.def;
        out.pot |= other.pot;
        let mut this_has = out.has_nulls();
        let other_has = other.has_nulls();
        if other.tag & UNREACHABLE_BY_NULLANALYSIS != 0 {
        } else if out.tag & UNREACHABLE_BY_NULLANALYSIS != 0 {
            out.n1 = other.n1;
            out.n2 = other.n2;
            out.n3 = other.n3;
            out.n4 = other.n4;
            out.i_n = other.i_n;
            out.i_nn = other.i_nn;
            out.i_def_n = other.i_def_n;
            out.i_def_nn = other.i_def_nn;
            this_has = other_has;
            out.tag = other.tag;
        } else if this_has {
            let (a1, a2, a3, a4) = (out.n1, out.n2, out.n3, out.n4);
            let (na1, na2, na3, na4) = (!a1, !a2, !a3, !a4);
            if other_has {
                let (b1, b2, b3, b4) = (other.n1, other.n2, other.n3, other.n4);
                let (nb1, nb2, nb3, nb4) = (!b1, !b2, !b3, !b4);
                out.n1 = a1
                    & b1
                    & ((a2 & ((b2 & !((a3 & a4) ^ (b3 & b4))) | (a3 & a4 & nb2)))
                        | (na2 & ((b2 & b3 & b4) | (nb2 & (na3 ^ b3)))));
                out.n2 = b2 & (nb3 | nb1 | a3 & (a4 | na1) & nb4)
                    | a2 & (b2 | na4 & b3 & (b4 | nb1) | na3 | na1);
                out.n3 = a3 & (na1 | a1 & na2 | b3 & (na4 ^ b4)) | b3 & (nb1 | b1 & nb2);
                out.n4 = na3
                    & (nb1 & nb3 & b4
                        | b1 & (nb2 & nb3 | a4 & b2 & nb4)
                        | na1 & a4 & (nb3 | b1 & b2))
                    | a3 & a4 & (b3 & b4 | b1 & nb2 | na1 & a2)
                    | na2 & (nb1 & b4 | b1 & nb3 | na1 & a4) & nb2
                    | a1 & (na3 & (nb3 & b4 | b1 & b2 & b3 & nb4 | na2 & (nb3 | nb2))
                        | na2 & b3 & b4
                        | a2 & (nb1 & b4 | a3 & na4 & b1) & nb3)
                    | nb1 & b2 & b3 & b4;
            } else {
                out.n1 = W::ZERO;
                out.n2 = a2 & (na3 | na1);
                out.n3 = a3 & (na2 & a4 | na1) | a1 & na2 & na4;
                out.n4 = na1 & a4 | a1 & na3 & na2;
            }
            out.i_n |= other.i_n;
            out.i_nn |= other.i_nn;
            if other_has {
                out.i_def_n &= other.i_def_n;
                out.i_def_nn &= other.i_def_nn;
            }
        } else if other_has {
            let (b1, b2, b3, b4) = (other.n1, other.n2, other.n3, other.n4);
            let (nb1, nb2, nb3) = (!b1, !b2, !b3);
            out.n1 = W::ZERO;
            out.n2 = b2 & (nb3 | nb1);
            out.n3 = b3 & (nb2 & b4 | nb1) | b1 & nb2 & !b4;
            out.n4 = nb1 & b4 | b1 & nb3 & nb2;
            out.i_n |= other.i_n;
            out.i_nn |= other.i_nn;
            out.i_def_n &= other.i_def_n;
            out.i_def_nn &= other.i_def_nn;
            this_has = out.n2 != 0 || out.n3 != 0 || out.n4 != 0;
        }
        if this_has {
            out.tag |= NULL_FLAG_MASK;
        } else {
            out.tag &= !NULL_FLAG_MASK;
        }
        out
    }

    pub fn null_info_less_unconditional_copy(&self) -> Ufi {
        if self.dead_end {
            return self.clone();
        }
        Ufi {
            tag: (self.tag & !NULL_FLAG_MASK) | UNROOTED,
            def: self.def,
            pot: self.pot,
            n1: W::ZERO,
            n2: W::ZERO,
            n3: W::ZERO,
            n4: W::ZERO,
            i_n: !W::ZERO,
            i_nn: !W::ZERO,
            i_def_n: !W::ZERO,
            i_def_nn: !W::ZERO,
            dead_end: false,
        }
    }

    pub fn discard_initialization_info(&mut self) {
        if self.dead_end {
            return;
        }
        self.def = W::ZERO;
        self.pot = W::ZERO;
    }

    pub fn set_reach_mode(&mut self, mode: u8) {
        if self.dead_end {
            return;
        }
        if mode == REACHABLE {
            self.tag &= !UNREACHABLE;
        } else if mode == UNREACHABLE_BY_NULLANALYSIS {
            self.tag |= UNREACHABLE_BY_NULLANALYSIS;
        } else {
            if self.tag & UNREACHABLE == 0 {
                self.pot = W::ZERO;
            }
            self.tag |= mode;
        }
    }

    pub fn merge_definite_inits_with(&self, other: &Ufi) -> Ufi {
        if other.tag & UNREACHABLE_OR_DEAD != 0 && !self.dead_end {
            return self.clone();
        }
        if self.tag & UNREACHABLE_OR_DEAD != 0 {
            return other.clone();
        }
        let mut out = self.clone();
        out.def &= other.def;
        out
    }

    pub fn accept_all_incoming_nullness(&mut self) {
        self.i_n = !W::ZERO;
        self.i_nn = !W::ZERO;
        self.i_def_n = !W::ZERO;
        self.i_def_nn = !W::ZERO;
    }
}

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Flow {
    U(Ufi),
    C(Ufi, Ufi),
}

impl From<Ufi> for Flow {
    fn from(u: Ufi) -> Flow {
        Flow::U(u)
    }
}

impl Flow {
    pub fn dead_end() -> Flow {
        Flow::U(Ufi::dead_end())
    }

    pub fn conditional(t: Flow, f: Flow) -> Flow {
        Flow::C(t.unconditional_inits(), f.unconditional_inits())
    }

    pub fn is_dead_end(&self) -> bool {
        matches!(self, Flow::U(u) if u.dead_end)
    }

    pub fn tag(&self) -> u8 {
        match self {
            Flow::U(u) => u.tag,
            Flow::C(t, f) => t.tag & f.tag & UNREACHABLE,
        }
    }

    pub fn reach_mode(&self) -> u8 {
        self.tag() & UNREACHABLE
    }

    pub fn inits_when_true(&self) -> Flow {
        match self {
            Flow::U(_) => self.clone(),
            Flow::C(t, _) => Flow::U(t.clone()),
        }
    }

    pub fn inits_when_false(&self) -> Flow {
        match self {
            Flow::U(_) => self.clone(),
            Flow::C(_, f) => Flow::U(f.clone()),
        }
    }

    pub fn when_true_mut(&mut self) -> &mut Ufi {
        match self {
            Flow::U(u) => u,
            Flow::C(t, _) => t,
        }
    }

    pub fn when_false_mut(&mut self) -> &mut Ufi {
        match self {
            Flow::U(u) => u,
            Flow::C(_, f) => f,
        }
    }

    pub fn safe_inits_when_true(&self) -> Flow {
        self.inits_when_true()
    }

    pub fn into_negated_condition(self) -> Flow {
        match self {
            Flow::C(t, f) => Flow::C(f, t),
            u => u,
        }
    }

    pub fn unconditional_inits(&self) -> Ufi {
        match self {
            Flow::U(u) => u.clone(),
            Flow::C(t, f) => t.merged_with(f),
        }
    }

    pub fn unconditional_copy(&self) -> Ufi {
        self.unconditional_inits()
    }

    pub fn null_info_less_unconditional_copy(&self) -> Ufi {
        self.unconditional_inits()
            .null_info_less_unconditional_copy()
    }

    fn each(&mut self, mut f: impl FnMut(&mut Ufi)) {
        match self {
            Flow::U(u) => f(u),
            Flow::C(t, e) => {
                f(t);
                f(e);
            }
        }
    }

    pub fn add_initializations_from(&mut self, other: &Flow) {
        let o = other.unconditional_inits();
        self.each(|u| u.add_info_from(&o, true));
    }

    pub fn add_potential_initializations_from(&mut self, other: &Flow) {
        let o = other.unconditional_inits();
        self.each(|u| u.add_potential_initializations_from(&o));
    }

    pub fn set_reach_mode(&mut self, mode: u8) {
        self.each(|u| u.set_reach_mode(mode));
    }

    pub fn mark_as_definitely_assigned(&mut self, v: Var) {
        self.each(|u| u.mark_as_definitely_assigned(v));
    }

    pub fn mark_as_compared_equal_to_non_null(&mut self, v: Var) {
        self.each(|u| u.mark_as_compared_equal_to_non_null(v));
    }

    pub fn mark_as_definitely_non_null(&mut self, v: Var) {
        self.each(|u| u.mark_as_definitely_non_null(v));
    }

    pub fn mark_as_definitely_null(&mut self, v: Var) {
        self.each(|u| u.mark_as_definitely_null(v));
    }

    pub fn mark_potentially_null_bit(&mut self, v: Var) {
        self.each(|u| u.mark_potentially_null_bit(v));
    }

    pub fn mark_null_status(&mut self, v: Var, status: u32) {
        self.each(|u| u.mark_null_status(v, status));
    }

    fn all(&self, f: impl Fn(&Ufi) -> bool) -> bool {
        match self {
            Flow::U(u) => f(u),
            Flow::C(t, e) => f(t) && f(e),
        }
    }

    fn any(&self, f: impl Fn(&Ufi) -> bool) -> bool {
        match self {
            Flow::U(u) => f(u),
            Flow::C(t, e) => f(t) || f(e),
        }
    }

    pub fn is_definitely_assigned(&self, v: Var) -> bool {
        self.all(|u| u.is_definitely_assigned(v))
    }

    pub fn is_definitely_non_null(&self, v: Var) -> bool {
        self.all(|u| u.is_definitely_non_null(v))
    }

    pub fn is_definitely_null(&self, v: Var) -> bool {
        self.all(|u| u.is_definitely_null(v))
    }

    pub fn cannot_be_null(&self, v: Var) -> bool {
        self.all(|u| u.cannot_be_null(v))
    }

    pub fn can_only_be_null(&self, v: Var) -> bool {
        self.all(|u| u.can_only_be_null(v))
    }

    pub fn is_definitely_unknown(&self, v: Var) -> bool {
        self.all(|u| u.is_definitely_unknown(v))
    }

    pub fn has_null_info_for(&self, v: Var) -> bool {
        self.any(|u| u.has_null_info_for(v))
    }

    pub fn is_potentially_assigned(&self, v: Var) -> bool {
        self.any(|u| u.is_potentially_assigned(v))
    }

    pub fn is_potentially_non_null(&self, v: Var) -> bool {
        self.any(|u| u.is_potentially_non_null(v))
    }

    pub fn is_potentially_null(&self, v: Var) -> bool {
        self.any(|u| u.is_potentially_null(v))
    }

    pub fn is_potentially_unknown(&self, v: Var) -> bool {
        self.any(|u| u.is_potentially_unknown(v))
    }

    pub fn is_protected_non_null(&self, v: Var) -> bool {
        self.all(|u| u.is_protected_non_null(v))
    }

    pub fn cannot_be_definitely_null_or_non_null(&self, v: Var) -> bool {
        match self {
            Flow::U(u) => u.cannot_be_definitely_null_or_non_null(v),
            Flow::C(..) => {
                self.is_potentially_unknown(v)
                    || self.is_potentially_non_null(v) && self.is_potentially_null(v)
            }
        }
    }

    pub fn null_status(&self, v: Var) -> u32 {
        match self {
            Flow::U(u) => u.null_status(v),
            Flow::C(..) => {
                if self.is_definitely_unknown(v) {
                    return UNKNOWN;
                }
                if self.is_definitely_null(v) {
                    return NULL;
                }
                if self.is_definitely_non_null(v) {
                    return NON_NULL;
                }
                let mut status = 0;
                if self.is_potentially_unknown(v) {
                    status |= POTENTIALLY_UNKNOWN;
                }
                if self.is_potentially_null(v) {
                    status |= POTENTIALLY_NULL;
                }
                if self.is_potentially_non_null(v) {
                    status |= POTENTIALLY_NON_NULL;
                }
                if status > 0 { status } else { UNKNOWN }
            }
        }
    }
}

pub fn merged_optimized_branches(
    when_true: Flow,
    optimized_true: bool,
    when_false: Flow,
    optimized_false: bool,
    allow_fake_dead_branch: bool,
) -> Ufi {
    if optimized_true {
        if when_true.is_dead_end() && allow_fake_dead_branch {
            let mut f = when_false;
            f.set_reach_mode(UNREACHABLE_OR_DEAD);
            f.unconditional_inits()
        } else {
            let mut t = when_true;
            t.add_potential_initializations_from(&Flow::U(
                when_false.null_info_less_unconditional_copy(),
            ));
            t.unconditional_inits()
        }
    } else if optimized_false {
        if when_false.is_dead_end() && allow_fake_dead_branch {
            let mut t = when_true;
            t.set_reach_mode(UNREACHABLE_OR_DEAD);
            t.unconditional_inits()
        } else {
            let mut f = when_false;
            f.add_potential_initializations_from(&Flow::U(
                when_true.null_info_less_unconditional_copy(),
            ));
            f.unconditional_inits()
        }
    } else {
        when_true
            .unconditional_inits()
            .merged_with(&when_false.unconditional_inits())
    }
}

pub fn compute_null_status(mut status: u32, combined: u32) -> u32 {
    if combined & (NULL | POTENTIALLY_NULL) != 0 {
        status |= POTENTIALLY_NULL;
    }
    if combined & (NON_NULL | POTENTIALLY_NON_NULL) != 0 {
        status |= POTENTIALLY_NON_NULL;
    }
    if combined & (UNKNOWN | POTENTIALLY_UNKNOWN) != 0 {
        status |= POTENTIALLY_UNKNOWN;
    }
    status
}
