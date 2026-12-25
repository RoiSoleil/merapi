use super::token::{self as t, Token};

pub const FINAL: u8 = 1;
pub const OTHER: u8 = 2;
pub const ABSTRACT: u8 = 4;
pub const NATIVE: u8 = 8;
pub const DEFAULT: u8 = 16;
pub const STATIC: u8 = 32;
pub const PRIVATE: u8 = 64;

pub fn bodiless(modifiers: u8, in_interface: bool) -> bool {
    modifiers & (ABSTRACT | NATIVE) != 0
        || in_interface && modifiers & (STATIC | DEFAULT | PRIVATE) == 0
}

pub fn modifier(token: Token) -> u8 {
    if token == t::DEFAULT {
        return DEFAULT;
    }
    declared_modifier(token)
}

pub fn declared_modifier(token: Token) -> u8 {
    match token {
        t::FINAL => FINAL,
        t::ABSTRACT => ABSTRACT,
        t::NATIVE => NATIVE,
        t::STATIC => STATIC,
        t::PRIVATE => PRIVATE,
        t::STRICTFP
        | t::NON_SEALED
        | t::OPEN
        | t::PROTECTED
        | t::PUBLIC
        | t::RESTRICTED_SEALED
        | t::TRANSIENT
        | t::TRANSITIVE
        | t::VOLATILE
        | t::SYNCHRONIZED => OTHER,
        _ => 0,
    }
}
