use merapi_diag::MessageKey;
use merapi_syntax::messages::{
    DELETE_TOKENS, INSERT_TO_COMPLETE, INVALID_TOKEN, MISPLACED_CONSTRUCTS,
};

use super::diagnose::{Code, Repair};
use super::tables::Tables;
use super::token as t;

#[derive(Clone, Debug)]
pub struct Problem {
    pub key: MessageKey,
    pub args: Vec<String>,
    pub start: u32,
    pub end: u32,
}

pub const fn ecj(code: &'static str, text: &'static str) -> MessageKey {
    MessageKey {
        code,
        merapi: text,
        javac: text,
        ecj: text,
        raw: "",
    }
}

const TOKEN_EXPECTED: MessageKey = ecj("M1401", "Syntax error on token \"{0}\", {1} expected");
const NO_CORRECTION: MessageKey = ecj(
    "M1402",
    "Syntax error on token \"{0}\", no accurate correction available",
);
const EXPECTED_BEFORE: MessageKey = ecj(
    "M1403",
    "Syntax error on token \"{0}\", {1} expected before this token",
);
const EXPECTED_AFTER: MessageKey = ecj(
    "M1404",
    "Syntax error on token \"{0}\", {1} expected after this token",
);
const DELETE_TOKEN: MessageKey = ecj("M1405", "Syntax error on token \"{0}\", delete this token");
const MERGE_TOKENS: MessageKey = ecj(
    "M1406",
    "Syntax error on tokens, they can be merged to form {0}",
);
const TOKENS_EXPECTED: MessageKey = ecj("M1407", "Syntax error on tokens, {0} expected instead");
const NO_CORRECTION_FOR_TOKENS: MessageKey = ecj(
    "M1408",
    "Syntax error on tokens, no accurate correction available",
);
const UNEXPECTED_END: MessageKey = ecj("M1409", "Syntax error, unexpected {0}");
const COMPLETE_SCOPE: MessageKey = ecj("M1410", "Syntax error, insert \"{0}\" to complete scope");
const COMPLETE_PHRASE: MessageKey = ecj("M1411", "Syntax error, insert \"{0}\" to complete phrase");

fn shown(token: &str) -> &str {
    match token {
        "CaseArrow" => "->",
        "BeginTypeArguments" => ".",
        "BeginLambda" => "(",
        "RestrictedIdentifierYield" => "yield",
        "RestrictedIdentifierrecord" => "record",
        "RestrictedIdentifiersealed" => "sealed",
        "RestrictedIdentifierpermits" => "permits",
        token => token,
    }
}

pub fn problem(tables: &Tables, repair: &Repair, end_name: &str) -> Option<Problem> {
    let name = repair.name;
    let (key, args) = match (repair.token, repair.code) {
        (_, Code::Misplaced) => (MISPLACED_CONSTRUCTS, Vec::new()),
        (_, Code::Merge) => (MERGE_TOKENS, vec![name.to_string()]),
        (_, Code::Eof) => (UNEXPECTED_END, vec![end_name.to_string()]),
        (single, Code::Scope) => {
            let inserted = repair.inserted.clone();
            match repair.completed {
                Some(completed) => (INSERT_TO_COMPLETE, vec![inserted, completed.to_string()]),
                None if single.is_some() => (COMPLETE_SCOPE, vec![inserted]),
                None => (COMPLETE_PHRASE, vec![inserted]),
            }
        }
        (None, Code::Deletion) => (DELETE_TOKENS, Vec::new()),
        (None, _) if name.is_empty() => (NO_CORRECTION_FOR_TOKENS, Vec::new()),
        (None, _) => (TOKENS_EXPECTED, vec![name.to_string()]),
        (Some((kind, source)), code) => {
            if kind == t::AT && name == "@" || kind == t::ARROW && name == "CaseArrow" {
                return None;
            }
            let own = kind == t::IDENTIFIER
                || (t::INTEGER_LITERAL..=t::TEXT_BLOCK).contains(&kind)
                || tables
                    .terminal_name(kind)
                    .bytes()
                    .all(|b| b.is_ascii_lowercase());
            let token = match own {
                true => source,
                false => shown(tables.terminal_name(kind)),
            };
            let token = token.to_string();
            let expected = shown(name).to_string();
            match code {
                Code::Before => (EXPECTED_BEFORE, vec![token, expected]),
                Code::Insertion => (EXPECTED_AFTER, vec![token, expected]),
                Code::Deletion => (DELETE_TOKEN, vec![token]),
                Code::Invalid if !name.is_empty() => (INVALID_TOKEN, vec![token, expected]),
                Code::Substitution | Code::Invalid => (TOKEN_EXPECTED, vec![token, expected]),
                _ if name.is_empty() => (NO_CORRECTION, vec![token]),
                _ => (TOKEN_EXPECTED, vec![token, expected]),
            }
        }
    };
    Some(Problem {
        key,
        args,
        start: repair.start,
        end: repair.end,
    })
}
