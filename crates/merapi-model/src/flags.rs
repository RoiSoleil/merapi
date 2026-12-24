use std::fmt;
use std::ops::{BitOr, BitOrAssign};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Flags(pub u32);

impl Flags {
    pub const PUBLIC: Flags = Flags(0x0001);
    pub const PRIVATE: Flags = Flags(0x0002);
    pub const PROTECTED: Flags = Flags(0x0004);
    pub const STATIC: Flags = Flags(0x0008);
    pub const FINAL: Flags = Flags(0x0010);
    pub const SUPER: Flags = Flags(0x0020);
    pub const SYNCHRONIZED: Flags = Flags(0x0020);
    pub const VOLATILE: Flags = Flags(0x0040);
    pub const BRIDGE: Flags = Flags(0x0040);
    pub const TRANSIENT: Flags = Flags(0x0080);
    pub const VARARGS: Flags = Flags(0x0080);
    pub const NATIVE: Flags = Flags(0x0100);
    pub const INTERFACE: Flags = Flags(0x0200);
    pub const ABSTRACT: Flags = Flags(0x0400);
    pub const STRICT: Flags = Flags(0x0800);
    pub const SYNTHETIC: Flags = Flags(0x1000);
    pub const ANNOTATION: Flags = Flags(0x2000);
    pub const ENUM: Flags = Flags(0x4000);
    pub const MANDATED: Flags = Flags(0x8000);
    pub const MODULE: Flags = Flags(0x8000);

    pub const DEPRECATED: Flags = Flags(1 << 16);
    pub const DEPRECATED_REMOVAL: Flags = Flags(1 << 17);
    pub const PREVIEW_API: Flags = Flags(1 << 18);
    pub const VALUE_BASED: Flags = Flags(1 << 19);
    pub const SIGNATURE_POLYMORPHIC: Flags = Flags(1 << 20);
    pub const RECORD: Flags = Flags(1 << 21);
    pub const SEALED: Flags = Flags(1 << 22);
    pub const RESTRICTED: Flags = Flags(1 << 23);
    pub const DEFAULT: Flags = Flags(1 << 24);
    pub const SAFE_VARARGS: Flags = Flags(1 << 25);
    pub const ANNOTATION_DEFAULT: Flags = Flags(1 << 26);
    pub const PREVIEW_REFLECTIVE: Flags = Flags(1 << 27);
    pub const REQUIRES_IDENTITY: Flags = Flags(1 << 28);
    pub const VALUE_CLASS: Flags = Flags(1 << 29);
    pub const CLASH: Flags = Flags(1 << 30);
    pub const GENERIC_LOCAL: Flags = Flags(1 << 31);

    pub const ACCESS_MASK: u32 = 0xFFFF;

    pub fn contains(self, other: Flags) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn intersects(self, other: Flags) -> bool {
        self.0 & other.0 != 0
    }

    pub fn access(self) -> u16 {
        (self.0 & Flags::ACCESS_MASK) as u16
    }

    pub fn from_access(access: u16) -> Flags {
        Flags(access as u32)
    }
}

impl BitOr for Flags {
    type Output = Flags;
    fn bitor(self, rhs: Flags) -> Flags {
        Flags(self.0 | rhs.0)
    }
}

impl BitOrAssign for Flags {
    fn bitor_assign(&mut self, rhs: Flags) {
        self.0 |= rhs.0;
    }
}

impl fmt::Debug for Flags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Flags({:#x})", self.0)
    }
}
