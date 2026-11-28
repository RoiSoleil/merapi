use merapi_syntax::SyntaxKind::STRING_LITERAL;
use merapi_syntax::ast::{self, AstNode};

pub const UNCHECKED: u8 = 1;
pub const RAWTYPES: u8 = 2;
pub const DEPRECATION: u8 = 4;
pub const REMOVAL: u8 = 8;
pub const OPTIONS: u8 = 16;
pub const MODULE: u8 = 32;
pub const INCUBATING: u8 = 64;

pub fn category_bit(category: &str) -> u8 {
    match category {
        "unchecked" => UNCHECKED,
        "rawtypes" => RAWTYPES,
        "deprecation" => DEPRECATION,
        "removal" => REMOVAL,
        "options" => OPTIONS,
        "module" => MODULE,
        "incubating" => INCUBATING,
        "all" => UNCHECKED | RAWTYPES | DEPRECATION | REMOVAL | OPTIONS | MODULE | INCUBATING,
        _ => 0,
    }
}

pub fn suppressions(mods: Option<&ast::Modifiers>) -> u8 {
    let Some(mods) = mods else {
        return 0;
    };
    let mut out = if crate::enter::deprecation_flags(Some(mods)) != 0 {
        DEPRECATION
    } else {
        0
    };
    for a in mods.annotations() {
        let is_suppress = a.name().is_some_and(|n| {
            let text = n.text();
            text == "SuppressWarnings" || text == "java.lang.SuppressWarnings"
        });
        if !is_suppress {
            continue;
        }
        for t in a
            .syntax()
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == STRING_LITERAL)
        {
            out |= category_bit(t.text().trim_matches('"'));
        }
    }
    out
}
