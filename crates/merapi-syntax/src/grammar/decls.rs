use super::exprs::{Ctx, arg_list, can_start_expr, element_value, expr, variable_initializer};
use super::stmts::{block, block_named, block_statement, is_definite_statement_start};
use super::types::{
    EcjUnnamedLambda, at_dims, declarator_dims, ecj_unnamed_lambda_scan, parse_type,
    parse_type_or_void, parse_type_unchecked, scan_type, skip_annotation, skip_annotations,
    type_annotations, type_list, type_parameters, variable_dims,
};
use super::{
    MODIFIER_KEYWORDS, can_start_class_member, ident_or_error, is_lax_ident, qualified_name,
    recover_after_error,
};
use crate::SyntaxKind::{self, *};
use crate::literals::identifier_text;
use crate::messages;
use crate::parser::{CompletedMarker, Marker, Parser};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BodyKind {
    Class,
    Interface,
    Record,
    Enum,
    Annotation,
    TopLevel,
}

pub(crate) struct BodyCtx<'t> {
    kind: BodyKind,
    name: Option<&'t str>,
    anon: bool,
}

impl<'t> BodyCtx<'t> {
    pub(crate) fn anonymous() -> BodyCtx<'t> {
        BodyCtx {
            kind: BodyKind::Class,
            name: None,
            anon: true,
        }
    }

    pub(crate) fn top_level() -> BodyCtx<'t> {
        BodyCtx {
            kind: BodyKind::TopLevel,
            name: None,
            anon: false,
        }
    }

    fn is_interface(&self) -> bool {
        matches!(self.kind, BodyKind::Interface | BodyKind::Annotation)
    }
}

pub(super) fn modifier_flag(kind: SyntaxKind) -> u32 {
    match kind {
        PUBLIC_KW => 1,
        PROTECTED_KW => 1 << 1,
        PRIVATE_KW => 1 << 2,
        STATIC_KW => 1 << 3,
        ABSTRACT_KW => 1 << 4,
        FINAL_KW => 1 << 5,
        NATIVE_KW => 1 << 6,
        SYNCHRONIZED_KW => 1 << 7,
        TRANSIENT_KW => 1 << 8,
        VOLATILE_KW => 1 << 9,
        STRICTFP_KW => 1 << 10,
        DEFAULT_KW => 1 << 11,
        SEALED_KW => 1 << 12,
        NON_SEALED_KW => 1 << 13,
        VALUE_KW => 1 << 14,
        _ => 0,
    }
}

pub(crate) fn javac_lowest_modifier(flags: u32) -> Option<&'static str> {
    [
        (PUBLIC_KW, "public"),
        (PRIVATE_KW, "private"),
        (PROTECTED_KW, "protected"),
        (STATIC_KW, "static"),
        (FINAL_KW, "final"),
        (SYNCHRONIZED_KW, "synchronized"),
        (VOLATILE_KW, "volatile"),
        (TRANSIENT_KW, "transient"),
        (NATIVE_KW, "native"),
        (ABSTRACT_KW, "abstract"),
        (STRICTFP_KW, "strictfp"),
        (DEFAULT_KW, "default"),
        (SEALED_KW, "sealed"),
        (NON_SEALED_KW, "non-sealed"),
        (VALUE_KW, "value"),
    ]
    .into_iter()
    .find(|(k, _)| flags & modifier_flag(*k) != 0)
    .map(|(_, name)| name)
}

pub(crate) struct Modifiers {
    pub(crate) flags: u32,
    pub(crate) annotations: bool,
}

pub(crate) fn modifiers(p: &mut Parser<'_>) -> Option<Modifiers> {
    let m = p.start();
    let mut flags = 0u32;
    let mut annotations = false;
    let mut any = false;
    let mut duplicates: Vec<(merapi_span::TextRange, String)> = Vec::new();
    loop {
        let kind = if MODIFIER_KEYWORDS.contains(p.current()) {
            p.current()
        } else if p.at(AT) {
            if p.nth_at(1, INTERFACE_KW) {
                break;
            }
            annotation(p);
            annotations = true;
            any = true;
            continue;
        } else if p.at(IDENT) {
            if p.at_non_sealed(0)
                && if p.ecj {
                    sealed_type_follows(p, 3)
                } else {
                    allowed_after_sealed(p, 3)
                }
            {
                NON_SEALED_KW
            } else if p.at_ckw(SEALED_KW)
                && if p.ecj {
                    sealed_type_follows(p, 1)
                } else {
                    allowed_after_sealed(p, 1)
                }
            {
                SEALED_KW
            } else if p.at_ckw(VALUE_KW) && allowed_after_sealed(p, 1) {
                VALUE_KW
            } else {
                break;
            }
        } else if p.at(ERROR_TOKEN) && !p.ecj {
            p.bump_any();
            any = true;
            if p.at(EOF) {
                break;
            }
            p.bump_any();
            continue;
        } else {
            break;
        };
        let flag = modifier_flag(kind);
        if flags & flag != 0 {
            let suppress = p.ecj
                && p.nth_at(1, AT)
                && p.nth_at(2, INTERFACE_KW)
                && (kind == SEALED_KW || kind == FINAL_KW && flags & modifier_flag(SEALED_KW) != 0);
            if !suppress {
                let text = kind.text().unwrap_or("").to_string();
                if p.ecj {
                    duplicates.push((p.current_range(), text));
                } else {
                    p.error_here_args(messages::REPEATED_MODIFIER, vec![text]);
                }
            }
        }
        flags |= flag;
        any = true;
        match kind {
            NON_SEALED_KW => p.bump_composite(NON_SEALED_KW, 3),
            SEALED_KW | VALUE_KW => p.bump_remap(kind),
            _ => p.bump_any(),
        }
    }
    if p.ecj && !duplicates.is_empty() {
        if is_declaration(p) {
            let off = if p.at(AT) { 2 } else { 1 };
            let range = if matches!(p.nth(off), IDENT | UNDERSCORE) {
                p.nth_range(off)
            } else {
                duplicates[0].0
            };
            let name = if matches!(p.nth(off), IDENT | UNDERSCORE) {
                p.nth_text(off).to_string()
            } else {
                duplicates[0].1.clone()
            };
            p.push_error_force_args(range, messages::REPEATED_MODIFIER, vec![name]);
        } else {
            for (range, text) in duplicates {
                p.push_error_force_args(range, messages::REPEATED_MODIFIER, vec![text]);
            }
        }
    }
    p.last_modifier_flags = flags;
    if any {
        m.complete(p, MODIFIERS);
        Some(Modifiers { flags, annotations })
    } else {
        m.abandon(p);
        None
    }
}

fn sealed_type_follows(p: &Parser<'_>, mut lookahead: usize) -> bool {
    loop {
        match p.nth(lookahead) {
            AT => {
                if p.nth_at(lookahead + 1, INTERFACE_KW) {
                    return true;
                }
                lookahead = skip_annotation(p, lookahead);
            }
            PUBLIC_KW | PROTECTED_KW | PRIVATE_KW | ABSTRACT_KW | STATIC_KW | FINAL_KW
            | STRICTFP_KW | CLASS_KW | INTERFACE_KW | ENUM_KW => {
                if matches!(p.nth(lookahead), CLASS_KW | INTERFACE_KW | ENUM_KW) {
                    return true;
                }
                lookahead += 1;
            }
            IDENT => {
                if p.at_non_sealed(lookahead) {
                    lookahead += 3;
                } else if p.nth_at_ckw(lookahead, SEALED_KW) || p.nth_at_ckw(lookahead, VALUE_KW) {
                    lookahead += 1;
                } else {
                    return p.nth_at_ckw(lookahead, RECORD_KW)
                        && p.nth_at(lookahead + 1, IDENT)
                        && records_allowed(p);
                }
            }
            _ => return false,
        }
    }
}

fn allowed_after_sealed(p: &Parser<'_>, mut lookahead: usize) -> bool {
    if p.no_value_classes && !p.ecj {
        return allowed_after_sealed_before_28(p, lookahead);
    }
    loop {
        match p.nth(lookahead) {
            AT => {
                if p.nth_at(lookahead + 1, INTERFACE_KW) {
                    return true;
                }
                lookahead = skip_annotation(p, lookahead);
            }
            ABSTRACT_KW | STATIC_KW | FINAL_KW | STRICTFP_KW | CLASS_KW | INTERFACE_KW
            | ENUM_KW => return true,
            PUBLIC_KW | PROTECTED_KW | PRIVATE_KW => return true,
            VOID_KW | BOOLEAN_KW | BYTE_KW | SHORT_KW | CHAR_KW | INT_KW | LONG_KW | FLOAT_KW
            | DOUBLE_KW => return true,
            IDENT => {
                if p.nth_at_ckw(lookahead, RECORD_KW)
                    && p.nth_at(lookahead + 1, IDENT)
                    && records_allowed(p)
                {
                    return true;
                } else if p.at_non_sealed(lookahead) {
                    lookahead += 3;
                } else if p.nth_at_ckw(lookahead, SEALED_KW) || p.nth_at_ckw(lookahead, VALUE_KW) {
                    lookahead += 1;
                } else {
                    match p.nth(lookahead + 1) {
                        IDENT | DOT | LT => return true,
                        AT => lookahead += 1,
                        _ => return false,
                    }
                }
            }
            _ => return false,
        }
    }
}

pub(crate) fn starts_after_extraneous_semicolon(p: &Parser<'_>) -> bool {
    if p.at(IMPORT_KW) {
        return true;
    }
    let mut n = 0;
    loop {
        let kind = p.nth(n);
        if MODIFIER_KEYWORDS.contains(kind) {
            n += 1;
        } else if kind == AT && !p.nth_at(n + 1, INTERFACE_KW) {
            n = skip_annotation(p, n);
        } else {
            break;
        }
    }
    p.nth_at(n, IDENT)
}

pub(crate) fn annotation(p: &mut Parser<'_>) -> CompletedMarker {
    let m = p.start();
    p.bump(AT);
    qualified_name(p);
    if p.at(L_PAREN) {
        let a = p.start();
        let lparen_range = p.current_range();
        p.bump(L_PAREN);
        let mut paren_inserted = false;
        if p.ecj && !p.at(R_PAREN) {
            let method_type = (p.current().is_primitive_type() || p.at(VOID_KW))
                && p.nth_at(1, IDENT)
                && p.nth_at(2, L_PAREN);
            if method_type {
                let range = p.current_range();
                p.push_error_force(range, messages::DOT_CLASS_EXPECTED);
                p.push_error_force(range, messages::INSERT_PAREN_TO_COMPLETE_MODIFIERS);
                paren_inserted = true;
            } else if p.current().is_primitive_type() && p.nth_at(1, IDENT) && !p.nth_at(2, L_PAREN)
                || p.at(PUBLIC_KW) && matches!(p.nth(1), CLASS_KW | INTERFACE_KW | ENUM_KW)
                || matches!(p.current(), CLASS_KW | INTERFACE_KW | ENUM_KW)
                || matches!(p.current(), FINAL_KW | ABSTRACT_KW)
            {
                p.push_error_force(lparen_range, messages::INSERT_PAREN_TO_COMPLETE_MODIFIERS);
                paren_inserted = true;
            }
        }
        if !paren_inserted {
            if !p.at(R_PAREN) {
                loop {
                    if is_lax_ident(p.current()) && p.nth_at(1, EQ) {
                        let pair = p.start();
                        p.bump_any();
                        p.bump(EQ);
                        element_value(p);
                        pair.complete(p, ANNOTATION_PAIR);
                    } else {
                        element_value(p);
                    }
                    if !p.eat(COMMA) {
                        break;
                    }
                }
            }
            if p.ecj
                && (p.current().is_primitive_type() || p.at(VOID_KW))
                && p.nth_at(1, IDENT)
                && p.nth_at(2, L_PAREN)
            {
                p.push_error_force(p.prev_range(), messages::INSERT_PAREN_TO_COMPLETE_MODIFIERS);
            } else {
                p.expect(R_PAREN);
            }
        }
        a.complete(p, ANNOTATION_ARGS);
    }
    m.complete(p, ANNOTATION)
}

pub(crate) fn is_record_keyword_start(p: &Parser<'_>) -> bool {
    if p.no_records
        || !p.at_ckw(RECORD_KW)
        || !p.nth_at(1, IDENT) && !(p.ecj && p.nth_at(1, UNDERSCORE))
    {
        return false;
    }
    if !p.ecj {
        return true;
    }
    let mut n = 2;
    if p.nth_at(n, LT) {
        let mut depth = 0i32;
        loop {
            match p.nth(n) {
                LT => depth += 1,
                GT => depth -= 1,
                SHR => depth -= 2,
                USHR => depth -= 3,
                EOF => return false,
                _ => {}
            }
            n += 1;
            if depth <= 0 {
                break;
            }
        }
    }
    matches!(p.nth(n), L_PAREN | L_BRACE)
}

pub(crate) fn records_allowed(p: &Parser<'_>) -> bool {
    p.ecj || p.source_level == 0 || p.source_level >= 16
}

pub(crate) fn is_record_start(p: &Parser<'_>) -> bool {
    is_record_keyword_start(p) && records_allowed(p)
}

pub(crate) fn is_declaration(p: &Parser<'_>) -> bool {
    matches!(p.current(), CLASS_KW | INTERFACE_KW | ENUM_KW)
        || (p.at(AT) && p.nth_at(1, INTERFACE_KW))
        || is_record_start(p)
}

pub(crate) fn type_decl(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    let sealed = p.last_modifier_flags & modifier_flag(SEALED_KW) != 0;
    p.last_modifier_flags = 0;
    p.decl_is_sealed = sealed;
    match p.current() {
        CLASS_KW => class_decl(p, m),
        INTERFACE_KW => interface_decl(p, m),
        ENUM_KW => enum_decl(p, m),
        AT => annotation_type_decl(p, m),
        _ => record_decl(p, m),
    }
}

pub(crate) fn restricted_type_name(
    p: &Parser<'_>,
    n: usize,
) -> Option<(&'static str, &'static str)> {
    let source = p.source_level;
    let allowed = |since: u32| source == 0 || source >= since;
    match p.nth_ckw(n) {
        VAR_KW if allowed(10) => Some(("var", "10")),
        YIELD_KW if p.ecj || !p.no_yield_statements => Some(("yield", "14")),
        RECORD_KW if allowed(16) => Some(("record", "14")),
        SEALED_KW | PERMITS_KW if allowed(17) => Some((
            if p.nth_ckw(n) == SEALED_KW {
                "sealed"
            } else {
                "permits"
            },
            "15",
        )),
        VALUE_KW if p.value_restricted => Some(("value", "28")),
        _ => None,
    }
}

fn type_name<'t>(p: &mut Parser<'t>) -> Option<&'t str> {
    let text = if matches!(p.current(), IDENT | UNDERSCORE) {
        Some(p.nth_text(0))
    } else {
        None
    };
    if let Some((name, release)) = restricted_type_name(p, 0) {
        let range = p.current_range();
        p.push_error(
            range,
            messages::RESTRICTED_TYPE_NOT_ALLOWED,
            vec![name.into(), release.into()],
        );
    }
    ident_or_error(p);
    text
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeclCtx {
    Field,
    Local,
    ForInit,
    Resource,
}

#[derive(Clone, Copy)]
pub(crate) struct DeclType {
    restricted: Option<(&'static str, &'static str, merapi_span::TextRange)>,
    array: bool,
    local: bool,
    constant: bool,
    annotated_dims: bool,
    pub(crate) ctx: DeclCtx,
}

pub(crate) fn parse_decl_type(p: &mut Parser<'_>, local: bool) -> DeclType {
    let restricted = decl_type_restriction(p, local);
    let annotated_dims = super::types::annotated_dims(p);
    parse_type_unchecked(p);
    finish_decl_type(p, restricted, local, annotated_dims)
}

pub(crate) fn decl_type_restriction(
    p: &Parser<'_>,
    local: bool,
) -> Option<(&'static str, &'static str, merapi_span::TextRange)> {
    let existing = if matches!(p.nth(1), DOT | LT) {
        None
    } else {
        let range = if !local && p.restricted_array_bracket && p.nth_at(1, L_BRACK) {
            p.nth_range(1)
        } else {
            p.current_range()
        };
        restricted_type_name(p, 0)
            .filter(|(name, _)| *name != "var" || !p.no_var_type)
            .map(|(name, release)| (name, release, range))
    };
    if existing.is_some() || !p.ecj {
        return existing;
    }
    let scan = super::types::restricted_scan(p, false)?;
    Some((
        scan.name,
        scan.release,
        merapi_span::TextRange::new(scan.first.start(), scan.last.end()),
    ))
}

pub(crate) fn finish_decl_type(
    p: &Parser<'_>,
    restricted: Option<(&'static str, &'static str, merapi_span::TextRange)>,
    local: bool,
    annotated_dims: bool,
) -> DeclType {
    let restricted = restricted.map(|(name, release, range)| {
        if p.ecj && p.prev_kind() == R_BRACK {
            (
                name,
                release,
                merapi_span::TextRange::new(range.start(), p.prev_end()),
            )
        } else {
            (name, release, range)
        }
    });
    DeclType {
        restricted,
        array: p.prev_kind() == R_BRACK,
        local,
        constant: false,
        annotated_dims,
        ctx: if local {
            DeclCtx::Local
        } else {
            DeclCtx::Field
        },
    }
}

fn class_decl(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    let sealed = p.decl_is_sealed;
    p.bump(CLASS_KW);
    let name = type_name(p);
    if p.at(LT) {
        type_parameters(p);
    }
    if p.at(EXTENDS_KW) {
        let c = p.start();
        p.bump(EXTENDS_KW);
        if p.ecj && p.at(L_BRACE) {
            let range = p.prev_range();
            let text = p.prev_text();
            p.push_error_force_args(
                range,
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec![text, "Type".to_string()],
            );
        } else {
            parse_type(p);
        }
        c.complete(p, EXTENDS_CLAUSE);
    }
    if p.at(IMPLEMENTS_KW) {
        let c = p.start();
        p.bump(IMPLEMENTS_KW);
        if p.ecj && p.at(L_BRACE) {
            let range = p.prev_range();
            let text = p.prev_text();
            p.push_error_force_args(
                range,
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec![text, "InterfaceType".to_string()],
            );
        } else {
            type_list(p);
        }
        c.complete(p, IMPLEMENTS_CLAUSE);
    }
    permits_clause(p, sealed, "class", name, name.is_some());
    class_body(
        p,
        &BodyCtx {
            kind: BodyKind::Class,
            name,
            anon: false,
        },
    );
    m.complete(p, CLASS_DECL)
}

fn ecj_permits_follow_valid(p: &Parser<'_>, mut n: usize) -> bool {
    loop {
        if !matches!(p.nth(n), IDENT | UNDERSCORE) {
            return false;
        }
        n += 1;
        loop {
            if p.nth_at(n, LT) {
                let mut depth = 0i32;
                loop {
                    match p.nth(n) {
                        LT => depth += 1,
                        GT => depth -= 1,
                        SHR => depth -= 2,
                        USHR => depth -= 3,
                        EOF => return false,
                        _ => {}
                    }
                    n += 1;
                    if depth <= 0 {
                        break;
                    }
                }
            }
            if p.nth_at(n, DOT) {
                n += 1;
                if !matches!(p.nth(n), IDENT | UNDERSCORE) {
                    return false;
                }
                n += 1;
            } else {
                break;
            }
        }
        if p.nth_at(n, COMMA) {
            n += 1;
            continue;
        }
        return p.nth_at(n, L_BRACE);
    }
}

fn permits_clause(p: &mut Parser<'_>, sealed: bool, what: &str, name: Option<&str>, named: bool) {
    if p.at_ckw(PERMITS_KW) {
        if p.ecj && !ecj_permits_follow_valid(p, 1) {
            if p.nth_at_ckw(1, PERMITS_KW) && ecj_permits_follow_valid(p, 2) {
                let range = p.current_range();
                p.push_error_force_args(
                    range,
                    messages::DELETE_THIS_TOKEN,
                    vec!["permits".into(), "permits".into()],
                );
                let m = p.start();
                p.bump_any();
                m.complete(p, ERROR);
                permits_clause(p, sealed, what, name, named);
                return;
            }
            if p.nth_at(1, L_BRACE) {
                let range = p.current_range();
                p.push_error_force_args(
                    range,
                    messages::EXPECTED,
                    vec!["{".into(), String::new(), "permits".into(), "{".into()],
                );
                let brace = p.nth_range(1);
                p.push_error_force_args(
                    brace,
                    messages::INSERT_TO_COMPLETE,
                    vec!["}".into(), "Block".into()],
                );
                let m = p.start();
                p.bump_any();
                m.complete(p, ERROR);
                return;
            }
        }
        if !sealed && !(p.ecj && named) {
            let range = p.current_range();
            p.push_error_force_args(
                range,
                messages::INVALID_PERMITS_CLAUSE,
                vec![
                    format!("{what} must be sealed"),
                    name.unwrap_or("").to_string(),
                ],
            );
        }
        let c = p.start();
        p.bump_remap(PERMITS_KW);
        super::types::qualident_list(p, false);
        c.complete(p, PERMITS_CLAUSE);
    }
}

fn interface_decl(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    let sealed = p.decl_is_sealed;
    p.bump(INTERFACE_KW);
    let name = type_name(p);
    if p.at(LT) {
        type_parameters(p);
    }
    if p.at(EXTENDS_KW) {
        let c = p.start();
        p.bump(EXTENDS_KW);
        if p.ecj && p.at(L_BRACE) {
            let range = p.prev_range();
            let text = p.prev_text();
            p.push_error_force_args(
                range,
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec![text, "InterfaceType".to_string()],
            );
        } else {
            type_list(p);
        }
        c.complete(p, EXTENDS_CLAUSE);
    }
    permits_clause(p, sealed, "interface", name, name.is_some());
    class_body(
        p,
        &BodyCtx {
            kind: BodyKind::Interface,
            name,
            anon: false,
        },
    );
    m.complete(p, INTERFACE_DECL)
}

fn annotation_type_decl(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    let sealed = p.decl_is_sealed;
    p.bump(AT);
    p.bump(INTERFACE_KW);
    let name = type_name(p);
    if p.at(LT) {
        type_parameters(p);
    }
    if p.at(EXTENDS_KW) {
        let c = p.start();
        p.bump(EXTENDS_KW);
        if p.ecj && p.at(L_BRACE) {
            let range = p.prev_range();
            let text = p.prev_text();
            p.push_error_force_args(
                range,
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec![text, "Type".to_string()],
            );
        } else {
            type_list(p);
        }
        c.complete(p, EXTENDS_CLAUSE);
    }
    permits_clause(p, sealed, "interface", name, false);
    class_body(
        p,
        &BodyCtx {
            kind: BodyKind::Annotation,
            name,
            anon: false,
        },
    );
    m.complete(p, ANNOTATION_TYPE_DECL)
}

fn record_decl(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    p.bump_remap(RECORD_KW);
    let name = type_name(p);
    if p.at(LT) {
        type_parameters(p);
    }
    let (_, record_repaired) =
        formal_parameters(p, ParamCtx::Record, BodyKind::Record, None, false);
    if record_repaired {
        if p.at(SEMICOLON) {
            p.note_error(p.current_range());
            p.bump(SEMICOLON);
            if p.at(EOF) {
                p.note_error(p.current_range());
            }
        } else if p.at(EOF) {
            p.note_error(p.current_range());
        } else if p.at(R_BRACE) {
            p.note_error(p.current_range());
            p.bump_any();
            if p.at(EOF) {
                p.note_error(p.current_range());
            }
        }
    }
    if p.at(IMPLEMENTS_KW) {
        let c = p.start();
        p.bump(IMPLEMENTS_KW);
        if p.ecj && p.at(L_BRACE) {
            let range = p.prev_range();
            let text = p.prev_text();
            p.push_error_force_args(
                range,
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec![text, "InterfaceType".to_string()],
            );
        } else {
            type_list(p);
        }
        c.complete(p, IMPLEMENTS_CLAUSE);
    }
    class_body(
        p,
        &BodyCtx {
            kind: BodyKind::Record,
            name,
            anon: false,
        },
    );
    m.complete(p, RECORD_DECL)
}

fn enum_decl(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    p.bump(ENUM_KW);
    let name = type_name(p);
    if p.at(LT) {
        let range = if p.nth_at(1, GT) {
            p.current_range()
        } else {
            let start = p.nth_range(1).start();
            let mut end = p.nth_range(1).end();
            let mut depth = 0usize;
            let mut i = 0usize;
            loop {
                match p.nth(i) {
                    LT => depth += 1,
                    GT => {
                        depth -= 1;
                        if depth == 0 {
                            end = p.nth_range(i).start();
                            break;
                        }
                    }
                    EOF => break,
                    _ => {}
                }
                i += 1;
            }
            merapi_span::TextRange::new(start, end.max(start))
        };
        if p.nth_at(1, GT) {
            let t = p.start();
            p.bump(LT);
            p.bump(GT);
            t.complete(p, TYPE_PARAMETERS);
        } else {
            type_parameters(p);
        }
        p.push_error_force(range, messages::ENUM_CANT_BE_GENERIC);
    }
    if p.at(IMPLEMENTS_KW) {
        let c = p.start();
        p.bump(IMPLEMENTS_KW);
        if p.ecj && p.at(L_BRACE) {
            let range = p.prev_range();
            let text = p.prev_text();
            p.push_error_force_args(
                range,
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec![text, "InterfaceType".to_string()],
            );
        } else {
            type_list(p);
        }
        c.complete(p, IMPLEMENTS_CLAUSE);
    }
    enum_body(p, name);
    m.complete(p, ENUM_DECL)
}

pub(crate) fn class_body(p: &mut Parser<'_>, ctx: &BodyCtx<'_>) {
    crate::parser::guarded(p, |p| p.in_class(|p| class_body_inner(p, ctx)))
}

fn class_body_inner(p: &mut Parser<'_>, ctx: &BodyCtx<'_>) {
    let saved = p.semi_list_started;
    p.semi_list_started = false;
    let anonymous = u32::from(ctx.kind == BodyKind::Class && ctx.name.is_none());
    p.anonymous_depth += anonymous;
    class_body_loop(p, ctx);
    p.anonymous_depth -= anonymous;
    p.semi_list_started = saved;
}

fn class_body_loop(p: &mut Parser<'_>, ctx: &BodyCtx<'_>) {
    let m = p.start();
    if !p.expect(L_BRACE) {
        recover_after_error(p, false, true, false, false);
        if !p.eat(L_BRACE) {
            m.complete(p, CLASS_BODY);
            return;
        }
    }
    let body_brace = p.prev_range();
    let saved_class_brace = p.ecj_class_brace.replace(body_brace);
    let saved_static_recovery = p.ecj_static_recovery.take();
    let saved_instance_recovery = p.ecj_instance_recovery.take();
    let saved_instance_no_classbody = std::mem::replace(&mut p.ecj_instance_no_classbody, false);
    let saved_class_depth = p.ecj_class_depth;
    if ctx.kind != BodyKind::TopLevel {
        p.ecj_class_depth = saved_class_depth + 1;
    }
    let saved_pending_instance = std::mem::replace(&mut p.ecj_pending_instance, false);
    let saved_method_after_static = p.ecj_method_after_static.take();
    let saved_member_anchor = p.ecj_last_member_anchor.take();
    let saved_block_deferred = std::mem::replace(&mut p.ecj_instance_block_deferred, false);
    let saved_throws_done = std::mem::replace(&mut p.ecj_throws_done, false);
    let saved_throws_enum_header = std::mem::replace(&mut p.ecj_throws_enum_header, false);
    let saved_second_static_eof = p.ecj_second_static_eof.take();
    let frame_pushed = ctx.kind != BodyKind::TopLevel;
    if frame_pushed {
        let name = match ctx.kind {
            BodyKind::Interface => "InterfaceBody",
            BodyKind::Enum => "EnumBody",
            BodyKind::Annotation => "AnnotationTypeBody",
            _ => "ClassBody",
        };
        p.push_eof_frame(crate::parser::EofFrame {
            inserted: "}",
            name_a: name,
            name_b: name,
            brace: Some(p.prev_range()),
            is_type: true,
            body: true,
            decl_anchor: ctx.anon || p.local_type_depth > 0,
        });
    }
    let errors_before = p.errors.len();
    while !p.at(R_BRACE) && !p.at(EOF) {
        let start = p.position();
        let start_kind = p.current();
        if p.ecj && start_kind == ERROR_TOKEN && p.nth_at(1, IDENT) && p.nth_at(2, R_BRACE) {
            let range =
                merapi_span::TextRange::new(p.current_range().start(), p.nth_range(1).end());
            p.push_error_force(range, messages::DELETE_TOKENS);
            let e = p.start();
            p.bump_any();
            p.bump_any();
            e.complete(p, ERROR);
            continue;
        }
        if frame_pushed {
            p.update_top_eof_brace(p.prev_range());
        }
        member(p, ctx);
        if p.ecj_instance_recovery.is_some() || p.ecj_method_after_static.is_some() {
            let anchor = if matches!(p.prev_kind(), R_BRACE | SEMICOLON) {
                Some(p.prev_range())
            } else {
                None
            };
            if let Some(anchor) = anchor {
                p.ecj_last_member_anchor = Some(anchor);
            }
        }
        if p.ecj_method_after_static == Some(None) && p.prev_kind() == R_BRACE {
            p.ecj_method_after_static = Some(Some(p.prev_range()));
        }
        recover_after_error(p, false, true, true, false);
        if p.position() == start {
            p.bump_error();
        }
        if can_start_class_member(start_kind)
            || (p.position() > start && p.prev_kind() == SEMICOLON)
        {
            p.semi_list_started = true;
        }
    }
    let mut special = false;
    if p.at(R_BRACE) {
        if p.ecj_instance_block_deferred {
            if let Some(close) = p.ecj_instance_recovery.take() {
                p.push_error_force_args(
                    close,
                    messages::INSERT_TO_COMPLETE,
                    vec!["}".to_string(), "Block".to_string()],
                );
            }
        } else if let Some(_close) = p.ecj_instance_recovery.take()
            && !p.ecj_instance_no_classbody
        {
            let range = p.current_range();
            p.push_error_force_args(
                range,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "ClassBody".to_string()],
            );
        }
        p.ecj_instance_block_deferred = false;
        p.ecj_throws_done = false;
        p.ecj_instance_no_classbody = false;
        p.ecj_static_recovery = None;
        p.ecj_second_static_eof = None;
        p.ecj_method_after_static = None;
    } else if p.at(EOF) && !p.eof_done() {
        if p.ecj_throws_done {
            p.ecj_throws_done = false;
            special = true;
        } else if let Some(close) = p.ecj_second_static_eof.take() {
            p.push_error_force_args(
                close,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "Block".to_string()],
            );
            p.push_error_force_args(
                close,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "ClassBody".to_string()],
            );
            special = true;
        } else if let Some(close) = p.ecj_instance_recovery.take() {
            let anchor = p.ecj_last_member_anchor.unwrap_or(close);
            p.push_error_force_args(
                anchor,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "Block".to_string()],
            );
            p.push_error_force_args(
                anchor,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "ClassBody".to_string()],
            );
            special = true;
        } else if let Some(recovery) = p.ecj_static_recovery.take() {
            let anchor = recovery.class_brace.unwrap_or_else(|| p.prev_range());
            p.push_error_force_args(
                anchor,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "ClassBody".to_string()],
            );
            special = true;
        } else if let Some(Some(close)) = p.ecj_method_after_static {
            let anchor = p.ecj_last_member_anchor.unwrap_or(close);
            p.push_error_force_args(
                anchor,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "ClassBody".to_string()],
            );
            special = true;
        }
        if special {
            p.eof_reported = true;
        }
        p.ecj_instance_block_deferred = false;
        p.ecj_throws_done = false;
    }
    p.ecj_method_after_static = None;
    let mut deferred = false;
    let inserted = !special
        && p.ecj
        && p.at(EOF)
        && ctx.name.is_some()
        && p.only_insert_to_complete_since(errors_before);
    let inserted = if inserted {
        if p.eof_frames.iter().all(|frame| frame.is_type) {
            p.ecj_eof_closing_scopes(p.prev_range())
        } else {
            deferred = true;
            true
        }
    } else {
        false
    };
    if !inserted && !special {
        p.expect(R_BRACE);
    }
    if frame_pushed && !deferred {
        p.pop_eof_frame();
    }
    p.ecj_class_brace = saved_class_brace;
    p.ecj_static_recovery = saved_static_recovery;
    p.ecj_instance_recovery = saved_instance_recovery;
    p.ecj_instance_no_classbody = saved_instance_no_classbody;
    p.ecj_class_depth = saved_class_depth;
    p.ecj_pending_instance = saved_pending_instance;
    p.ecj_method_after_static = saved_method_after_static;
    p.ecj_last_member_anchor = saved_member_anchor;
    p.ecj_instance_block_deferred = saved_block_deferred;
    p.ecj_throws_done = saved_throws_done;
    p.ecj_throws_enum_header = saved_throws_enum_header;
    p.ecj_second_static_eof = saved_second_static_eof;
    m.complete(p, CLASS_BODY);
}

fn names_equal(a: &str, b: &str) -> bool {
    a == b || identifier_text(a) == identifier_text(b)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Estimate {
    Enumerator,
    Member,
    Unknown,
}

fn estimate_enumerator_or_member(p: &Parser<'_>, enum_name: Option<&str>) -> Estimate {
    let ident = matches!(p.current(), IDENT | UNDERSCORE);
    if ident
        && enum_name.is_none_or(|n| !names_equal(p.nth_text(0), n))
        && !is_record_start(p)
        && matches!(p.nth(1), L_PAREN | L_BRACE | COMMA | SEMICOLON)
    {
        return Estimate::Enumerator;
    }
    match p.current() {
        IDENT if is_record_start(p) => Estimate::Member,
        IDENT | AT | LT | UNDERSCORE => Estimate::Unknown,
        _ => Estimate::Member,
    }
}

fn enum_body(p: &mut Parser<'_>, name: Option<&str>) {
    let saved = p.semi_list_started;
    p.semi_list_started = false;
    crate::parser::guarded(p, |p| p.in_class(|p| enum_body_loop(p, name)));
    p.semi_list_started = saved;
}

fn enum_body_loop(p: &mut Parser<'_>, name: Option<&str>) {
    let m = p.start();
    if !p.expect(L_BRACE) && p.ecj {
        m.complete(p, ENUM_BODY);
        return;
    }
    p.push_eof_frame(crate::parser::EofFrame {
        inserted: "}",
        name_a: "EnumBody",
        name_b: "EnumBody",
        brace: Some(p.prev_range()),
        is_type: true,
        body: true,
        decl_anchor: p.local_type_depth > 0,
    });
    let saved_static_recovery = p.ecj_static_recovery.take();
    let saved_instance_recovery = p.ecj_instance_recovery.take();
    let saved_instance_no_classbody = std::mem::replace(&mut p.ecj_instance_no_classbody, false);
    let saved_pending_instance = std::mem::replace(&mut p.ecj_pending_instance, false);
    let saved_method_after_static = p.ecj_method_after_static.take();
    let saved_member_anchor = p.ecj_last_member_anchor.take();
    let saved_block_deferred = std::mem::replace(&mut p.ecj_instance_block_deferred, false);
    let saved_throws_done = std::mem::replace(&mut p.ecj_throws_done, false);
    let saved_throws_enum_header = std::mem::replace(&mut p.ecj_throws_enum_header, false);
    let saved_second_static_eof = p.ecj_second_static_eof.take();
    let errors_before = p.errors.len();
    let ctx = BodyCtx {
        kind: BodyKind::Enum,
        name,
        anon: false,
    };
    let mut was_semi = false;
    let mut has_structural_errors = false;
    let mut was_error = false;
    if p.at(COMMA) {
        p.bump(COMMA);
        if p.at(SEMICOLON) {
            was_semi = true;
            p.bump(SEMICOLON);
            p.update_top_eof_brace(p.prev_range());
        } else if !p.at(R_BRACE) {
            p.error_expected(&[R_BRACE, SEMICOLON]);
            was_error = true;
        }
    }
    while !p.at(R_BRACE) && !p.at(EOF) {
        let start = p.position();
        if p.at(SEMICOLON) && !(was_semi && !has_structural_errors) {
            p.bump(SEMICOLON);
            p.update_top_eof_brace(p.prev_range());
            was_semi = true;
            if p.at(R_BRACE) || p.at(EOF) {
                break;
            }
        }
        let mut estimate = estimate_enumerator_or_member(p, name);
        if estimate == Estimate::Unknown {
            estimate = if was_semi {
                Estimate::Member
            } else {
                Estimate::Enumerator
            };
        }
        if estimate == Estimate::Enumerator {
            was_error = false;
            if was_semi && !has_structural_errors {
                p.error_here(messages::ENUM_CONSTANT_NOT_EXPECTED);
                has_structural_errors = true;
            }
            enum_constant(p);
            if p.at_or_before_error_end() {
                super::skip(p, false, true, true, false);
            } else if !matches!(p.current(), R_BRACE | SEMICOLON | EOF) {
                if p.at(COMMA) {
                    p.bump(COMMA);
                } else {
                    p.error_expected(&[COMMA, R_BRACE, SEMICOLON]);
                    was_error = true;
                }
            }
        } else {
            if !was_semi && !has_structural_errors && !was_error {
                p.error_here(messages::ENUM_CONSTANT_EXPECTED);
                has_structural_errors = true;
            }
            was_error = false;
            let start_kind = p.current();
            let member_start = p.position();
            p.update_top_eof_brace(p.prev_range());
            member(p, &ctx);
            recover_after_error(p, false, true, true, false);
            if can_start_class_member(start_kind)
                || (was_semi && p.position() > member_start && p.prev_kind() == SEMICOLON)
            {
                p.semi_list_started = true;
            }
        }
        if p.position() == start {
            p.bump_error();
        }
    }
    let mut deferred = false;
    let inserted = if p.ecj && p.at(EOF) && p.only_insert_to_complete_since(errors_before) {
        if p.eof_frames.iter().all(|frame| frame.is_type) {
            p.ecj_eof_closing_scopes(p.prev_range())
        } else {
            deferred = true;
            true
        }
    } else {
        false
    };
    if !inserted {
        p.expect(R_BRACE);
    }
    if !deferred {
        p.pop_eof_frame();
    }
    p.ecj_static_recovery = saved_static_recovery;
    p.ecj_instance_recovery = saved_instance_recovery;
    p.ecj_instance_no_classbody = saved_instance_no_classbody;
    p.ecj_pending_instance = saved_pending_instance;
    p.ecj_method_after_static = saved_method_after_static;
    p.ecj_last_member_anchor = saved_member_anchor;
    p.ecj_instance_block_deferred = saved_block_deferred;
    p.ecj_throws_done = saved_throws_done;
    p.ecj_throws_enum_header = saved_throws_enum_header;
    p.ecj_second_static_eof = saved_second_static_eof;
    m.complete(p, ENUM_BODY);
}

fn enum_constant(p: &mut Parser<'_>) {
    let m = p.start();
    let mods = p.start();
    let mut any = false;
    while p.at(AT) && !p.nth_at(1, INTERFACE_KW) {
        annotation(p);
        any = true;
    }
    if any {
        mods.complete(p, MODIFIERS);
    } else {
        mods.abandon(p);
    }
    if p.at(LT) {
        p.suspect_ecj(true);
        if !p.ecj {
            p.error_here(messages::ILLEGAL_START_OF_TYPE);
        }
        super::types::type_arguments(p, false);
    }
    ident_or_error(p);
    let mut closed = true;
    if p.at(L_PAREN) {
        let saved = p.arg_completion;
        p.arg_completion = "Arguments";
        closed = arg_list(p);
        p.arg_completion = saved;
    }
    if p.at(L_BRACE) {
        class_body(
            p,
            &BodyCtx {
                kind: BodyKind::Class,
                name: None,
                anon: false,
            },
        );
    }
    if closed {
        m.complete(p, ENUM_CONSTANT);
    } else {
        m.complete(p, ERROR);
    }
}

pub(super) fn ecj_final_block_member(p: &Parser<'_>) -> Option<(usize, usize)> {
    if !p.ecj {
        return None;
    }
    let mut n = 0;
    let mut final_idx = None;
    loop {
        if p.nth_at(n, AT) && !p.nth_at(n + 1, INTERFACE_KW) {
            let next = super::types::skip_annotations(p, n);
            if next == n {
                break;
            }
            n = next;
            continue;
        }
        let kind = p.nth(n);
        if !super::MODIFIER_KEYWORDS.contains(kind) {
            break;
        }
        if kind == FINAL_KW && final_idx.is_none() {
            final_idx = Some(n);
        }
        n += 1;
    }
    let final_idx = final_idx?;
    if !p.nth_at(n, L_BRACE) {
        return None;
    }
    let after = ecj_skip_braces(p, n)?;
    Some((final_idx, after))
}

fn member(p: &mut Parser<'_>, ctx: &BodyCtx<'_>) {
    let unbalanced = p.ecj && !p.ecj_braces_balanced();
    let method_member = unbalanced && starts_ecj_method_member(p);
    if let Some(recovery) = p.ecj_static_recovery.take()
        && unbalanced
    {
        if !p.at(AT) && method_member && p.ecj_class_depth == 1 {
            push_delete_token(p, recovery.close, "}");
            p.ecj_method_after_static = Some(None);
        } else if p.at(STATIC_KW) && p.nth_at(1, L_BRACE) {
            if let Some(close) = ecj_second_static_eof_close(p) {
                p.push_error_force(p.current_range(), messages::MISPLACED_CONSTRUCTS);
                p.ecj_second_static_eof = Some(close);
            } else {
                p.push_error_force_args(
                    recovery.open,
                    messages::INSERT_TO_COMPLETE,
                    vec!["}".to_string(), "Block".to_string()],
                );
            }
            if recovery.body_error {
                p.drop_missing_initializer_errors(recovery.errors_start);
            }
        } else if p.at(L_BRACE) {
            p.ecj_pending_instance = true;
            if recovery.body_error {
                p.drop_missing_initializer_errors(recovery.errors_start);
            }
        }
    }
    let mut throws_drop: Option<(usize, merapi_span::TextSize)> = None;
    if let Some(close) = p.ecj_instance_recovery
        && unbalanced
    {
        let anchor = p.ecj_last_member_anchor.unwrap_or(close);
        if p.at(STATIC_KW) && p.nth_at(1, L_BRACE) {
            p.push_error_force_args(
                anchor,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "Block".to_string()],
            );
            p.ecj_instance_recovery = None;
            p.ecj_instance_no_classbody = false;
        } else if method_member {
            if let Some(repair) = ecj_throws_repair(p) {
                push_ecj_throws_repair(p, &repair, close);
                match repair.shape {
                    EcjThrowsShape::QualifiedSingle
                    | EcjThrowsShape::QualifiedMulti
                    | EcjThrowsShape::GenericType => {}
                    EcjThrowsShape::ArrayPlain
                    | EcjThrowsShape::ArrayAnnot
                    | EcjThrowsShape::ArrayQualified => {
                        p.ecj_instance_recovery = None;
                        p.ecj_instance_no_classbody = false;
                        p.ecj_throws_done = true;
                    }
                    _ => {
                        p.ecj_instance_recovery = None;
                        p.ecj_instance_no_classbody = false;
                        p.ecj_method_after_static = Some(None);
                    }
                }
                throws_drop = Some((p.errors.len(), repair.sig_end));
            } else if ecj_instance_method_block(p) {
                if ecj_is_modified_ctor(p) && ecj_ctor_block_deferred(p) {
                    p.ecj_instance_block_deferred = true;
                    push_ecj_record_expected(p);
                } else {
                    push_ecj_instance_block(p, anchor);
                    p.ecj_instance_recovery = None;
                    p.ecj_instance_no_classbody = false;
                    p.ecj_method_after_static = Some(None);
                }
            } else {
                p.ecj_instance_no_classbody = ecj_instance_plain_call(p);
            }
        }
    }
    let recovered_static_initializer = std::mem::take(&mut p.ecj_static_initializer_delete);
    if p.at(SEMICOLON) {
        let m = p.start();
        p.bump(SEMICOLON);
        m.complete(p, EMPTY_DECL);
        return;
    }
    let member_prev = if p.position() > 0 {
        Some(p.prev_range())
    } else {
        None
    };
    if let Some((final_idx, after)) = ecj_final_block_member(p) {
        let anchor = p.nth_range(final_idx);
        if p.ecj_throws_enum_header
            || matches!(
                ctx.kind,
                BodyKind::Interface | BodyKind::Annotation | BodyKind::TopLevel
            )
        {
            push_insert_to_complete(p, anchor, "enum Identifier", "EnumHeader");
        } else {
            push_insert_to_complete(p, anchor, "Identifier", "CompactConstructorHeader");
        }
        let t = p.start();
        for _ in 0..after {
            p.bump_any();
        }
        t.complete(p, ERROR);
        return;
    }
    let m = p.start();
    let mods = modifiers(p);
    if is_declaration(p) {
        type_decl(p, m);
        return;
    }
    let only_static = mods
        .as_ref()
        .is_none_or(|mods| !mods.annotations && mods.flags & !modifier_flag(STATIC_KW) == 0);
    if p.at(L_BRACE) && only_static {
        let is_static = mods.is_some();
        let range = p.current_range();
        if ctx.is_interface() {
            let name = ctx.name.unwrap_or("").to_string();
            p.push_error_force_args(range, messages::INITIALIZER_NOT_ALLOWED, vec![name]);
        } else if ctx.kind == BodyKind::Record && !is_static {
            p.push_error_force(range, messages::INSTANCE_INITIALIZER_NOT_ALLOWED_IN_RECORDS);
        }
        let track_static = recovered_static_initializer
            && ctx.kind == BodyKind::Class
            && ctx.name.is_some()
            && p.local_type_depth == 0
            && unbalanced;
        let saved_depth = p.ecj_initializer_depth;
        if track_static {
            p.ecj_initializer_depth = Some(p.block_depth + 1);
        }
        let errors_before = p.errors.len();
        block_named(p, "Block", "Block");
        p.ecj_initializer_depth = saved_depth;
        let clean = recovered_static_initializer
            && ctx.kind == BodyKind::Class
            && ctx.name.is_some()
            && p.local_type_depth == 0
            && p.errors.len() == errors_before
            && p.prev_kind() == R_BRACE
            && unbalanced;
        if clean {
            let close = p.prev_range();
            push_delete_token(p, close, "}");
        }
        if track_static && p.prev_kind() == R_BRACE {
            let close = p.prev_range();
            p.ecj_static_recovery = Some(crate::parser::EcjStaticRecovery {
                open: range,
                close,
                body_error: !clean,
                errors_start: errors_before,
                class_brace: p.ecj_class_brace,
            });
        }
        if p.ecj_pending_instance {
            p.ecj_pending_instance = false;
            if p.prev_kind() == R_BRACE {
                p.ecj_instance_recovery = Some(p.prev_range());
            }
        }
        m.complete(p, INITIALIZER);
        return;
    }
    if is_definite_statement_start(p) && (p.ecj || p.errs_since(25)) {
        let start = p.current_range();
        block_statement(p);
        p.push_error(start, messages::STATEMENT_NOT_EXPECTED, vec![]);
        let error = m.complete(p, ERROR);
        if !p.ecj {
            error.precede(p).complete(p, INITIALIZER);
        }
        return;
    }
    let is_static = mods.is_some_and(|mods| mods.flags & modifier_flag(STATIC_KW) != 0);
    member_rest(p, m, ctx, is_static, member_prev);
    if let Some((start, sig_end)) = throws_drop
        && p.errors.len() > start
    {
        let tail: Vec<_> = p
            .errors
            .drain(start..)
            .filter(|(_, e)| e.range.start() > sig_end)
            .collect();
        p.errors.extend(tail);
    }
}

pub(crate) fn is_top_level_member(p: &Parser<'_>) -> bool {
    let mut n = 0;
    let mut has_type_params = false;
    if p.at(LT) {
        let mut depth = 0i32;
        loop {
            match p.nth(n) {
                LT => depth += 1,
                GT => {
                    depth -= 1;
                    if depth == 0 {
                        n += 1;
                        break;
                    }
                }
                EOF | L_BRACE | R_BRACE | SEMICOLON | L_PAREN => return false,
                _ => {}
            }
            n += 1;
        }
        has_type_params = true;
    }
    n = skip_annotations(p, n);
    if p.nth_at(n, IDENT) && p.nth_at(n + 1, L_PAREN) {
        return p.ecj || p.errs_since(25);
    }
    let is_void = p.nth_at(n, VOID_KW);
    let after = if is_void {
        n + 1
    } else {
        match scan_type(p, n) {
            Some(after) => after,
            None => return false,
        }
    };
    if !p.nth_at(after, IDENT) {
        return false;
    }
    if p.nth(after + 1) == L_PAREN {
        return true;
    }
    if is_void || has_type_params {
        return false;
    }
    if matches!(p.nth(after + 1), EQ | SEMICOLON | COMMA) {
        return p.ecj || !p.nth_at(after + 1, COMMA) || p.errs_since(26);
    }
    if !p.ecj {
        return false;
    }
    let mut follow = after + 1;
    while p.nth(follow) == L_BRACK {
        let mut depth = 0i32;
        loop {
            match p.nth(follow) {
                L_BRACK => depth += 1,
                R_BRACK => {
                    depth -= 1;
                    if depth == 0 {
                        follow += 1;
                        break;
                    }
                }
                EOF => return false,
                _ => {}
            }
            follow += 1;
        }
    }
    match p.nth(follow) {
        EQ | SEMICOLON | COMMA => true,
        IDENT => matches!(p.nth(follow + 1), IDENT | UNDERSCORE),
        EOF => true,
        kind => can_start_class_member(kind) && !matches!(kind, L_BRACE | R_BRACE | UNDERSCORE),
    }
}

#[cold]
pub(crate) fn trial_top_level_member(p: &mut Parser<'_>) -> bool {
    let has_type_params = p.at(LT);
    if has_type_params {
        type_parameters(p);
    }
    while p.at(AT) {
        annotation(p);
    }
    let is_void = p.at(VOID_KW);
    let start = p.position();
    let simple = p.at(IDENT);
    parse_type_or_void(p);
    if !p.at(IDENT) {
        return p.at(L_PAREN) && simple && p.position() == start + 1 && p.errs_since(25);
    }
    match p.nth(1) {
        L_PAREN => true,
        EQ | SEMICOLON => !is_void && !has_type_params,
        COMMA => !is_void && !has_type_params && p.errs_since(26),
        _ => false,
    }
}

fn skip_parens(p: &Parser<'_>, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut n = open;
    loop {
        match p.nth(n) {
            EOF => return None,
            L_PAREN => depth += 1,
            R_PAREN => {
                depth -= 1;
                if depth == 0 {
                    return Some(n + 1);
                }
            }
            _ => {}
        }
        n += 1;
    }
}

fn starts_ecj_constructor(p: &Parser<'_>, n: usize) -> bool {
    let Some(after) = skip_parens(p, n + 1) else {
        return false;
    };
    if !matches!(p.nth(after), L_BRACE | THROWS_KW) {
        return false;
    }
    if after == n + 3 {
        return true;
    }
    let mut first = n + 2;
    while p.nth_at(first, FINAL_KW) || p.nth_at(first, AT) {
        if p.nth_at(first, AT) {
            first = super::types::skip_annotations(p, first);
        } else {
            first += 1;
        }
    }
    match scan_type(p, first) {
        Some(end) => end + 1 < after && is_lax_ident(p.nth(end)),
        None => false,
    }
}

pub(crate) fn starts_ecj_member_not_statement(p: &Parser<'_>) -> bool {
    if !p.ecj {
        return false;
    }
    let mut n = 0;
    let mut bad_modifier = false;
    loop {
        if p.nth_at(n, AT) && !p.nth_at(n + 1, INTERFACE_KW) {
            let next = super::types::skip_annotations(p, n);
            if next == n {
                break;
            }
            n = next;
            continue;
        }
        let kind = p.nth(n);
        if !super::MODIFIER_KEYWORDS.contains(kind) {
            break;
        }
        if kind != FINAL_KW {
            bad_modifier = true;
        }
        n += 1;
    }
    let kind = p.nth(n);
    if kind == LT {
        return !ecj_explicit_ctor_invocation(p, n);
    }
    if kind == VOID_KW {
        return true;
    }
    if matches!(kind, CLASS_KW | INTERFACE_KW | ENUM_KW)
        || p.nth_at_ckw(n, RECORD_KW)
        || (kind == AT && p.nth_at(n + 1, INTERFACE_KW))
    {
        return false;
    }
    if kind == L_BRACE {
        return bad_modifier;
    }
    if matches!(
        kind,
        EOF | L_PAREN | R_BRACE | CASE_KW | DEFAULT_KW | SEMICOLON
    ) {
        return false;
    }
    if is_lax_ident(kind) && p.nth_at(n + 1, L_PAREN) && starts_ecj_constructor(p, n) {
        return true;
    }
    match scan_type(p, n) {
        Some(end) => {
            is_lax_ident(p.nth(end)) && p.nth_at(end + 1, L_PAREN)
                || (bad_modifier && is_lax_ident(p.nth(end)))
        }
        None => false,
    }
}

pub(crate) fn starts_ecj_method_member(p: &Parser<'_>) -> bool {
    starts_ecj_method_member_at(p, 0)
}

fn starts_ecj_method_member_at(p: &Parser<'_>, base: usize) -> bool {
    if !p.ecj {
        return false;
    }
    let mut n = 0;
    loop {
        if p.nth_at(base + n, AT) && !p.nth_at(base + n + 1, INTERFACE_KW) {
            let next = super::types::skip_annotations(p, base + n);
            if next == base + n {
                break;
            }
            n = next - base;
            continue;
        }
        let kind = p.nth(base + n);
        if !super::MODIFIER_KEYWORDS.contains(kind) {
            break;
        }
        n += 1;
    }
    let kind = p.nth(base + n);
    if kind == LT {
        return !ecj_explicit_ctor_invocation(p, base + n);
    }
    if kind == VOID_KW {
        return true;
    }
    if matches!(kind, CLASS_KW | INTERFACE_KW | ENUM_KW)
        || p.nth_at_ckw(base + n, RECORD_KW)
        || (kind == AT && p.nth_at(base + n + 1, INTERFACE_KW))
    {
        return false;
    }
    if is_lax_ident(kind) && p.nth_at(base + n + 1, L_PAREN) && starts_ecj_constructor(p, base + n)
    {
        return true;
    }
    match scan_type(p, base + n) {
        Some(end) => is_lax_ident(p.nth(end)) && p.nth_at(end + 1, L_PAREN),
        None => false,
    }
}

fn ecj_member_prefix(p: &Parser<'_>) -> (usize, bool, bool) {
    let mut n = 0;
    let mut modifier = false;
    let mut annotation = false;
    loop {
        if p.nth_at(n, AT) && !p.nth_at(n + 1, INTERFACE_KW) {
            let next = super::types::skip_annotations(p, n);
            if next == n {
                break;
            }
            annotation = true;
            n = next;
            continue;
        }
        let kind = p.nth(n);
        if !super::MODIFIER_KEYWORDS.contains(kind) {
            break;
        }
        modifier = true;
        n += 1;
    }
    (n, modifier, annotation)
}

fn ecj_throws_anchor(p: &Parser<'_>, lparen: usize) -> Option<(merapi_span::TextRange, bool)> {
    if !p.nth_at(lparen + 1, R_PAREN) {
        return None;
    }
    let mut t = lparen + 2;
    let mut dims = false;
    while p.nth_at(t, L_BRACK) {
        dims = true;
        t += 1;
        if !p.nth_at(t, R_BRACK) {
            return None;
        }
        t += 1;
    }
    if p.nth(t) != THROWS_KW || p.nth_at(t + 1, AT) {
        return None;
    }
    let after = scan_type(p, t + 1)?;
    if !matches!(p.nth(after), L_BRACE | SEMICOLON) {
        return None;
    }
    Some((p.nth_range(t - 1), dims))
}

fn ecj_generic_block_anchor(p: &Parser<'_>) -> Option<merapi_span::TextRange> {
    let (n, _, _) = ecj_member_prefix(p);
    if n >= 2 && super::MODIFIER_KEYWORDS.contains(p.nth(n - 1)) {
        Some(p.nth_range(n - 2))
    } else {
        None
    }
}

fn ecj_is_modified_ctor(p: &Parser<'_>) -> bool {
    let (n, modifier, _) = ecj_member_prefix(p);
    modifier && is_lax_ident(p.nth(n)) && p.nth_at(n + 1, L_PAREN) && starts_ecj_constructor(p, n)
}

fn ecj_throws_class_body_recovery(p: &Parser<'_>, next: usize) -> bool {
    if !p.ecj {
        return false;
    }
    if p.nth_at(next, AT) && p.nth_at(next + 1, INTERFACE_KW) {
        return false;
    }
    let mut n = next;
    let mut other_modifier = false;
    loop {
        if p.nth_at(n, AT) && !p.nth_at(n + 1, INTERFACE_KW) {
            let after = super::types::skip_annotations(p, n);
            if after == n {
                break;
            }
            n = after;
            continue;
        }
        let kind = p.nth(n);
        if !super::MODIFIER_KEYWORDS.contains(kind) {
            break;
        }
        if kind != FINAL_KW {
            other_modifier = true;
        }
        n += 1;
    }
    let kind = p.nth(n);
    if matches!(kind, CLASS_KW | ENUM_KW) || p.nth_at_ckw(n, RECORD_KW) {
        return true;
    }
    if kind == INTERFACE_KW {
        return false;
    }
    if kind == L_BRACE {
        return !other_modifier;
    }
    if other_modifier || starts_ecj_method_member_at(p, next) {
        return false;
    }
    true
}

struct EcjThrowsBodyRecovery {
    anchor: usize,
    static_block: Option<(usize, usize)>,
}

fn ecj_throws_local_statement_end(p: &Parser<'_>, n: usize) -> Option<usize> {
    match p.nth(n) {
        SEMICOLON => return Some(n + 1),
        L_BRACE => return ecj_skip_braces(p, n),
        _ => {}
    }
    let mut decl = n;
    loop {
        if p.nth_at(decl, AT) && !p.nth_at(decl + 1, INTERFACE_KW) {
            let after = skip_annotations(p, decl);
            if after == decl {
                break;
            }
            decl = after;
            continue;
        }
        if super::MODIFIER_KEYWORDS.contains(p.nth(decl)) {
            decl += 1;
            continue;
        }
        break;
    }
    if matches!(p.nth(decl), CLASS_KW | ENUM_KW) || p.nth_at_ckw(decl, RECORD_KW) {
        let mut open = decl + 1;
        loop {
            match p.nth(open) {
                L_BRACE => return ecj_skip_braces(p, open),
                EOF | SEMICOLON | R_BRACE => return None,
                _ => open += 1,
            }
        }
    }
    let mut m = n;
    loop {
        if p.nth_at(m, AT) && !p.nth_at(m + 1, INTERFACE_KW) {
            let after = skip_annotations(p, m);
            if after == m {
                return None;
            }
            m = after;
            continue;
        }
        if p.nth_at(m, FINAL_KW) {
            m += 1;
            continue;
        }
        break;
    }
    let end = scan_type(p, m)?;
    if !is_lax_ident(p.nth(end)) {
        return None;
    }
    let start = end + 1;
    if !matches!(p.nth(start), EQ | COMMA | SEMICOLON | L_BRACK | AT) {
        return None;
    }
    let mut paren = 0i32;
    let mut brace = 0i32;
    let mut bracket = 0i32;
    let mut t = start;
    loop {
        match p.nth(t) {
            EOF => return None,
            SEMICOLON if paren == 0 && brace == 0 && bracket == 0 => return Some(t + 1),
            L_PAREN => paren += 1,
            R_PAREN => {
                paren -= 1;
                if paren < 0 {
                    return None;
                }
            }
            L_BRACE => brace += 1,
            R_BRACE => {
                if brace == 0 {
                    return None;
                }
                brace -= 1;
            }
            L_BRACK => bracket += 1,
            R_BRACK => {
                bracket -= 1;
                if bracket < 0 {
                    return None;
                }
            }
            _ => {}
        }
        t += 1;
    }
}

fn ecj_throws_modifier_block(p: &Parser<'_>, n: usize) -> bool {
    let mut m = n;
    loop {
        if p.nth_at(m, AT) && !p.nth_at(m + 1, INTERFACE_KW) {
            let after = skip_annotations(p, m);
            if after == m {
                break;
            }
            m = after;
            continue;
        }
        if super::MODIFIER_KEYWORDS.contains(p.nth(m)) {
            m += 1;
            continue;
        }
        break;
    }
    p.nth_at(m, L_BRACE)
}

fn ecj_throws_method_body_recovery(p: &Parser<'_>, next: usize) -> Option<EcjThrowsBodyRecovery> {
    let mut n = next;
    let mut last_semi = None;
    loop {
        match p.nth(n) {
            EOF | R_BRACE => return None,
            _ => {}
        }
        let Some(after) = ecj_throws_local_statement_end(p, n) else {
            let anchor = last_semi?;
            if !(p.nth_at(n, STATIC_KW) && p.nth_at(n + 1, L_BRACE))
                && ecj_throws_modifier_block(p, n)
            {
                return None;
            }
            let static_block = if p.nth_at(n, STATIC_KW)
                && p.nth_at(n + 1, L_BRACE)
                && let Some(after_static) = ecj_skip_braces(p, n + 1)
            {
                Some((after_static, after_static - 1))
            } else {
                None
            };
            return Some(EcjThrowsBodyRecovery {
                anchor,
                static_block,
            });
        };
        last_semi = (p.nth(after - 1) == SEMICOLON).then_some(after - 1);
        n = after;
    }
}

fn ecj_throws_static_method_duplicate(p: &Parser<'_>, after_static: usize) -> bool {
    p.nth(after_static) != AT && starts_ecj_method_member_at(p, after_static)
}

fn ecj_skip_braces(p: &Parser<'_>, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut n = open;
    loop {
        match p.nth(n) {
            EOF => return None,
            L_BRACE => depth += 1,
            R_BRACE => {
                depth -= 1;
                if depth == 0 {
                    return Some(n + 1);
                }
            }
            _ => {}
        }
        n += 1;
    }
}

fn ecj_ctor_block_deferred(p: &Parser<'_>) -> bool {
    let (n, _, _) = ecj_member_prefix(p);
    let Some(mut t) = skip_parens(p, n + 1) else {
        return false;
    };
    while p.nth_at(t, L_BRACK) {
        t += 1;
        if !p.nth_at(t, R_BRACK) {
            return false;
        }
        t += 1;
    }
    if p.nth(t) == THROWS_KW {
        return false;
    }
    let mut m = if p.nth_at(t, L_BRACE) {
        match ecj_skip_braces(p, t) {
            Some(next) => next,
            None => return false,
        }
    } else if p.nth_at(t, SEMICOLON) {
        t + 1
    } else {
        return false;
    };
    loop {
        match p.nth(m) {
            EOF => return true,
            R_BRACE => return false,
            L_BRACE => match ecj_skip_braces(p, m) {
                Some(next) => m = next,
                None => return true,
            },
            _ => {
                if starts_ecj_method_member_at(p, m) {
                    return false;
                }
                if p.nth_at(m, STATIC_KW) && p.nth_at(m + 1, L_BRACE) {
                    return false;
                }
                m += 1;
            }
        }
    }
}

fn push_ecj_record_expected(p: &mut Parser<'_>) {
    let (n, _, _) = ecj_member_prefix(p);
    for k in 0..n {
        if super::MODIFIER_KEYWORDS.contains(p.nth(k)) {
            let text = p.nth_text(k).to_string();
            p.push_error_force_args(
                p.nth_range(k),
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec![text, "record".to_string()],
            );
            return;
        }
    }
}

fn push_ecj_instance_block(p: &mut Parser<'_>, anchor: merapi_span::TextRange) {
    let (n, modifier, annotation) = ecj_member_prefix(p);
    let prefixed = modifier || annotation;
    if prefixed
        && p.nth(n) == LT
        && let Some(generic_anchor) = ecj_generic_block_anchor(p)
    {
        p.push_error_force_args(
            generic_anchor,
            messages::INSERT_TO_COMPLETE,
            vec!["enum Identifier".to_string(), "EnumHeaderName".to_string()],
        );
        p.push_error_force_args(
            generic_anchor,
            messages::INSERT_TO_COMPLETE,
            vec!["EnumBody".to_string(), "EnumDeclaration".to_string()],
        );
        p.push_error_force_args(
            generic_anchor,
            messages::INSERT_TO_COMPLETE,
            vec!["}".to_string(), "Block".to_string()],
        );
        return;
    }
    if prefixed && p.nth(n) != LT {
        let kind = p.nth(n);
        let is_ctor =
            is_lax_ident(kind) && p.nth_at(n + 1, L_PAREN) && starts_ecj_constructor(p, n);
        if !is_ctor {
            let end = if kind == VOID_KW {
                Some(n + 1)
            } else {
                scan_type(p, n)
            };
            if let Some(end) = end
                && is_lax_ident(p.nth(end))
                && p.nth_at(end + 1, L_PAREN)
                && let Some((throws_anchor, dims)) = ecj_throws_anchor(p, end + 1)
            {
                let name_text = p.nth_text(end).to_string();
                p.push_error_force_args(
                    p.nth_range(end),
                    messages::EXPECTED_AFTER_THIS_TOKEN,
                    vec![name_text, "AnnotationName".to_string()],
                );
                if !dims {
                    p.push_error_force_args(
                        throws_anchor,
                        messages::INSERT_TO_COMPLETE,
                        vec!["[ ]".to_string(), "Dimension".to_string()],
                    );
                }
                p.push_error_force_args(
                    throws_anchor,
                    messages::INSERT_TO_COMPLETE,
                    vec![
                        ";".to_string(),
                        "LocalVariableDeclarationStatement".to_string(),
                    ],
                );
                p.push_error_force_args(
                    throws_anchor,
                    messages::INSERT_TO_COMPLETE,
                    vec!["}".to_string(), "Block".to_string()],
                );
                return;
            }
        }
    }
    p.push_error_force_args(
        anchor,
        messages::INSERT_TO_COMPLETE,
        vec!["}".to_string(), "Block".to_string()],
    );
}

fn ecj_second_static_eof_close(p: &Parser<'_>) -> Option<merapi_span::TextRange> {
    let next = ecj_skip_braces(p, 1)?;
    if p.nth(next) == EOF {
        Some(p.nth_range(next - 1))
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EcjThrowsShape {
    Simple,
    AnnotSingle,
    AnnotMulti,
    AnnotSecond,
    QualifiedSingle,
    QualifiedMulti,
    MultiSimple,
    ArrayPlain,
    ArrayAnnot,
    ArrayQualified,
    GenericType,
}

struct EcjThrowsAnnot {
    start: usize,
    name_last: usize,
    end: usize,
    segs: usize,
    parens: bool,
    rparen: usize,
}

struct EcjThrowsType {
    annots: Vec<EcjThrowsAnnot>,
    segs: usize,
    has_args: bool,
    has_dims: bool,
    name_end: usize,
    type_end: usize,
}

struct EcjThrowsRepair {
    shape: EcjThrowsShape,
    dims_after: usize,
    name_idx: usize,
    lparen: usize,
    rparen: usize,
    throws_idx: usize,
    types: Vec<EcjThrowsType>,
    commas: Vec<usize>,
    body_open: usize,
    body_close: usize,
    sig_end: merapi_span::TextSize,
}

fn ecj_parse_throws_annot(p: &Parser<'_>, mut n: usize) -> Option<(EcjThrowsAnnot, usize)> {
    let start = n;
    n += 1;
    let mut segs = 0usize;
    let mut name_last;
    loop {
        if !is_lax_ident(p.nth(n)) {
            return None;
        }
        name_last = n;
        segs += 1;
        n += 1;
        if !p.nth_at(n, DOT) {
            break;
        }
        n += 1;
    }
    let (parens, rparen, end) = if p.nth_at(n, L_PAREN) {
        let next = skip_parens(p, n)?;
        (true, next - 1, next)
    } else {
        (false, name_last, n)
    };
    Some((
        EcjThrowsAnnot {
            start,
            name_last,
            end,
            segs,
            parens,
            rparen,
        },
        end,
    ))
}

fn ecj_parse_throws_type(p: &Parser<'_>, mut n: usize) -> Option<(EcjThrowsType, usize)> {
    let mut annots = Vec::new();
    while p.nth_at(n, AT) {
        let (annot, next) = ecj_parse_throws_annot(p, n)?;
        annots.push(annot);
        n = next;
    }
    let name_start = n;
    let type_end = scan_type(p, n)?;
    let mut segs = 1usize;
    let mut has_args = false;
    let mut has_dims = false;
    let mut name_end = type_end;
    let mut angle = 0i32;
    let mut brack = 0i32;
    let mut k = name_start;
    while k < type_end {
        match p.nth(k) {
            AT if angle == 0 && brack == 0 => return None,
            LT => {
                if angle == 0 && brack == 0 {
                    if !has_args && !has_dims {
                        name_end = k;
                    }
                    has_args = true;
                }
                angle += 1;
            }
            GT => angle -= 1,
            SHR => angle -= 2,
            USHR => angle -= 3,
            L_BRACK => {
                if angle == 0 && brack == 0 {
                    if !has_dims {
                        name_end = k.min(name_end);
                    }
                    has_dims = true;
                }
                brack += 1;
            }
            R_BRACK => brack -= 1,
            DOT if angle == 0 && brack == 0 => segs += 1,
            _ => {}
        }
        k += 1;
    }
    if !is_lax_ident(p.nth(name_start)) {
        return None;
    }
    Some((
        EcjThrowsType {
            annots,
            segs,
            has_args,
            has_dims,
            name_end,
            type_end,
        },
        type_end,
    ))
}

fn ecj_throws_repair(p: &Parser<'_>) -> Option<EcjThrowsRepair> {
    let (n, modifier, annotation) = ecj_member_prefix(p);
    let prefixed = modifier || annotation;
    let kind = p.nth(n);
    if is_lax_ident(kind) && p.nth_at(n + 1, L_PAREN) && starts_ecj_constructor(p, n) {
        return None;
    }
    let mut generic_method = false;
    let mut type_start = n;
    if kind == LT {
        if !prefixed {
            return None;
        }
        let mut angle = 0i32;
        let mut k = n;
        loop {
            match p.nth(k) {
                EOF => return None,
                LT => angle += 1,
                GT => angle -= 1,
                SHR => angle -= 2,
                USHR => angle -= 3,
                _ => {}
            }
            k += 1;
            if angle == 0 {
                break;
            }
            if angle < 0 {
                return None;
            }
        }
        generic_method = true;
        type_start = k;
    }
    let end = if p.nth(type_start) == VOID_KW {
        type_start + 1
    } else {
        scan_type(p, type_start)?
    };
    if !is_lax_ident(p.nth(end)) || !p.nth_at(end + 1, L_PAREN) {
        return None;
    }
    let lparen = end + 1;
    if !p.nth_at(lparen + 1, R_PAREN) {
        return None;
    }
    let rparen = lparen + 1;
    let mut t = rparen + 1;
    let mut dims_after = 0usize;
    while p.nth_at(t, L_BRACK) {
        dims_after += 1;
        t += 1;
        if !p.nth_at(t, R_BRACK) {
            return None;
        }
        t += 1;
    }
    if p.nth(t) != THROWS_KW {
        return None;
    }
    let throws_idx = t;
    let mut types = Vec::new();
    let mut commas = Vec::new();
    let mut cur = t + 1;
    loop {
        let (ty, next) = ecj_parse_throws_type(p, cur)?;
        types.push(ty);
        cur = next;
        if p.nth_at(cur, COMMA) {
            commas.push(cur);
            cur += 1;
            continue;
        }
        break;
    }
    if !p.nth_at(cur, L_BRACE) {
        return None;
    }
    let body_open = cur;
    let body_close = ecj_skip_braces(p, body_open)? - 1;
    let simple = |ty: &EcjThrowsType| ty.segs == 1 && !ty.has_args && !ty.has_dims;
    let shape = if dims_after > 0 {
        if prefixed && types.len() == 1 && types[0].annots.is_empty() && simple(&types[0]) {
            EcjThrowsShape::Simple
        } else {
            return None;
        }
    } else if types.len() == 1 {
        let ty = &types[0];
        if ty.has_args && ty.has_dims {
            return None;
        }
        if !ty.annots.is_empty() {
            if !prefixed || ty.segs != 1 || ty.has_args {
                return None;
            }
            if ty.has_dims {
                EcjThrowsShape::ArrayAnnot
            } else {
                EcjThrowsShape::AnnotSingle
            }
        } else if ty.has_args {
            if !prefixed {
                return None;
            }
            EcjThrowsShape::GenericType
        } else if ty.has_dims {
            if ty.segs == 1 {
                EcjThrowsShape::ArrayPlain
            } else if prefixed {
                EcjThrowsShape::ArrayQualified
            } else {
                return None;
            }
        } else if !prefixed {
            return None;
        } else if ty.segs == 1 {
            EcjThrowsShape::Simple
        } else {
            EcjThrowsShape::QualifiedSingle
        }
    } else if !prefixed {
        return None;
    } else if !types[0].annots.is_empty() {
        if types[0].segs != 1
            || types[0].has_args
            || types[0].has_dims
            || !types[1..]
                .iter()
                .all(|ty| ty.annots.is_empty() && simple(ty))
        {
            return None;
        }
        EcjThrowsShape::AnnotMulti
    } else if types.iter().all(|ty| ty.annots.is_empty() && simple(ty)) {
        EcjThrowsShape::MultiSimple
    } else if types
        .iter()
        .all(|ty| ty.annots.is_empty() && ty.segs > 1 && !ty.has_args && !ty.has_dims)
    {
        EcjThrowsShape::QualifiedMulti
    } else if types.len() == 2
        && types[0].annots.is_empty()
        && simple(&types[0])
        && simple(&types[1])
        && !types[1].annots.is_empty()
    {
        EcjThrowsShape::AnnotSecond
    } else {
        return None;
    };
    if generic_method && shape != EcjThrowsShape::ArrayPlain {
        return None;
    }
    Some(EcjThrowsRepair {
        shape,
        dims_after,
        name_idx: end,
        lparen,
        rparen,
        throws_idx,
        types,
        commas,
        body_open,
        body_close,
        sig_end: p.nth_range(body_open).start(),
    })
}

fn ecj_throws_del_anchor(p: &Parser<'_>, repair: &EcjThrowsRepair) -> Option<usize> {
    let after = repair.body_close + 1;
    match p.nth(after) {
        EOF => None,
        R_BRACE => Some(after),
        _ => Some(repair.body_close),
    }
}

fn push_ecj_throws_repair(
    p: &mut Parser<'_>,
    repair: &EcjThrowsRepair,
    close: merapi_span::TextRange,
) {
    let range_of = |p: &Parser<'_>, start: usize, end_exclusive: usize| {
        merapi_span::TextRange::new(
            p.nth_range(start).start(),
            p.nth_range(end_exclusive - 1).end(),
        )
    };
    let annotation_name = |p: &mut Parser<'_>| {
        let text = p.nth_text(repair.name_idx).to_string();
        p.push_error_force_args(
            p.nth_range(repair.name_idx),
            messages::EXPECTED_AFTER_THIS_TOKEN,
            vec![text, "AnnotationName".to_string()],
        );
    };
    let insert = |p: &mut Parser<'_>, range: merapi_span::TextRange, token: &str, scope: &str| {
        p.push_error_force_args(
            range,
            messages::INSERT_TO_COMPLETE,
            vec![token.to_string(), scope.to_string()],
        );
    };
    let enum_scopes = |p: &mut Parser<'_>, anchor: merapi_span::TextRange| {
        insert(p, anchor, "enum Identifier", "EnumHeaderName");
        insert(p, anchor, "EnumBody", "EnumDeclaration");
        insert(p, anchor, "}", "Block");
    };
    let annot_anchor = |annot: &EcjThrowsAnnot| {
        if annot.parens {
            annot.rparen
        } else {
            annot.name_last
        }
    };
    let first_complex =
        |ty: &EcjThrowsType| ty.annots.first().is_some_and(|a| a.parens || a.segs > 1);
    let dimension_scopes = |p: &mut Parser<'_>, complex: bool, ty: &EcjThrowsType| {
        if complex {
            p.push_error_force_args(
                p.nth_range(repair.lparen),
                messages::INSERT_RPAREN_TO_COMPLETE,
                vec!["NormalAnnotation".to_string(), ")".to_string()],
            );
            insert(p, p.nth_range(repair.lparen), "[ ]", "Dimension");
            insert(
                p,
                p.nth_range(repair.lparen),
                ";",
                "LocalVariableDeclarationStatement",
            );
        } else {
            let _ = ty;
            insert(p, p.nth_range(repair.rparen), "[ ]", "Dimension");
            insert(
                p,
                p.nth_range(repair.rparen),
                ";",
                "LocalVariableDeclarationStatement",
            );
        }
    };
    match repair.shape {
        EcjThrowsShape::Simple => {
            annotation_name(p);
            let anchor = p.nth_range(repair.throws_idx - 1);
            if repair.dims_after == 0 {
                insert(p, anchor, "[ ]", "Dimension");
            }
            insert(p, anchor, ";", "LocalVariableDeclarationStatement");
            insert(p, anchor, "}", "Block");
        }
        EcjThrowsShape::AnnotSingle => {
            annotation_name(p);
            let ty = &repair.types[0];
            dimension_scopes(p, first_complex(ty), ty);
            let last = ty.annots.last().unwrap();
            enum_scopes(p, p.nth_range(annot_anchor(last)));
        }
        EcjThrowsShape::AnnotSecond => {
            annotation_name(p);
            let ty = &repair.types[1];
            dimension_scopes(p, first_complex(ty), ty);
            let last = ty.annots.last().unwrap();
            enum_scopes(p, p.nth_range(annot_anchor(last)));
        }
        EcjThrowsShape::AnnotMulti => {
            annotation_name(p);
            let ty = &repair.types[0];
            dimension_scopes(p, first_complex(ty), ty);
            let first = &ty.annots[0];
            p.push_error_force_args(
                range_of(p, first.start, first.end),
                messages::EXPECTED_INSTEAD_TOKENS,
                vec!["Type".to_string()],
            );
            push_expected_on(p, p.nth_range(repair.body_open), "{", ";");
        }
        EcjThrowsShape::MultiSimple => {
            annotation_name(p);
            p.push_error_force_args(
                range_of(p, repair.name_idx, repair.throws_idx + 1),
                messages::DELETE_TOKENS,
                vec![],
            );
            push_expected_on(p, p.nth_range(repair.body_open), "{", ";");
        }
        EcjThrowsShape::QualifiedSingle => {
            let ty = &repair.types[0];
            p.push_error_force(range_of(p, 0, ty.type_end), messages::MISPLACED_CONSTRUCTS);
            annotation_name(p);
            push_expected_on(p, p.nth_range(repair.throws_idx), "throws", "@");
        }
        EcjThrowsShape::QualifiedMulti => {
            let last = repair.types.last().unwrap();
            p.push_error_force(
                range_of(p, 0, last.type_end),
                messages::MISPLACED_CONSTRUCTS,
            );
            annotation_name(p);
            push_expected_on(p, p.nth_range(repair.throws_idx), "throws", "@");
            push_expected_on(p, p.nth_range(repair.commas[0]), ",", ".");
        }
        EcjThrowsShape::ArrayPlain => {
            insert(p, close, "}", "Block");
            insert(p, close, "}", "ClassBody");
            push_expected_on(p, p.nth_range(repair.throws_idx), "throws", "@");
            if let Some(del) = ecj_throws_del_anchor(p, repair) {
                push_delete_token(p, p.nth_range(del), "}");
            }
        }
        EcjThrowsShape::ArrayAnnot => {
            insert(p, close, "}", "Block");
            insert(p, close, "}", "ClassBody");
            push_expected_on(p, p.nth_range(repair.throws_idx), "throws", "{");
            let dims_last = p.nth_range(repair.types[0].type_end - 1);
            insert(
                p,
                dims_last,
                "VariableDeclarators",
                "LocalVariableDeclaration",
            );
            insert(p, dims_last, ";", "BlockStatements");
        }
        EcjThrowsShape::ArrayQualified => {
            insert(p, close, "}", "Block");
            insert(p, close, "}", "ClassBody");
            p.push_error_force(
                range_of(p, repair.throws_idx, repair.types[0].name_end),
                messages::MISPLACED_CONSTRUCTS,
            );
            if let Some(del) = ecj_throws_del_anchor(p, repair) {
                push_delete_token(p, p.nth_range(del), "}");
            }
        }
        EcjThrowsShape::GenericType => {
            annotation_name(p);
            p.push_error_force_args(
                range_of(p, repair.rparen, repair.throws_idx + 1),
                messages::EXPECTED_INSTEAD_TOKENS,
                vec!["ClassInstanceCreationExpressionName".to_string()],
            );
            p.push_error_force(
                range_of(p, repair.rparen, repair.types[0].type_end),
                messages::MISPLACED_CONSTRUCTS,
            );
            let body_close = p.nth_range(repair.body_close);
            p.push_error_force_args(
                body_close,
                messages::INSERT_RPAREN_TO_COMPLETE,
                vec!["TypeAnnotations".to_string(), ")".to_string()],
            );
            insert(p, body_close, "[ ]", "Dimensions");
            insert(p, body_close, ";", "LocalVariableDeclarationStatement");
        }
    }
}

fn ecj_instance_method_block(p: &Parser<'_>) -> bool {
    let (n, modifier, annotation) = ecj_member_prefix(p);
    let prefixed = modifier || annotation;
    let kind = p.nth(n);
    if kind == LT {
        return prefixed;
    }
    if is_lax_ident(kind) && p.nth_at(n + 1, L_PAREN) && starts_ecj_constructor(p, n) {
        return modifier;
    }
    let end = if kind == VOID_KW {
        n + 1
    } else {
        match scan_type(p, n) {
            Some(end) => end,
            None => return false,
        }
    };
    if !is_lax_ident(p.nth(end)) || !p.nth_at(end + 1, L_PAREN) {
        return false;
    }
    if !prefixed {
        return end == n + 1;
    }
    ecj_throws_anchor(p, end + 1).is_some()
}

fn ecj_instance_plain_call(p: &Parser<'_>) -> bool {
    let (n, modifier, annotation) = ecj_member_prefix(p);
    if modifier || annotation {
        return false;
    }
    let kind = p.nth(n);
    if kind == LT {
        return true;
    }
    is_lax_ident(kind) && p.nth_at(n + 1, L_PAREN) && starts_ecj_constructor(p, n)
}

fn ecj_explicit_ctor_invocation(p: &Parser<'_>, mut n: usize) -> bool {
    let mut depth = 0i32;
    loop {
        match p.nth(n) {
            LT => depth += 1,
            GT => depth -= 1,
            EOF | SEMICOLON | L_BRACE | R_BRACE | L_PAREN | EQ => return false,
            _ => {}
        }
        n += 1;
        if depth <= 0 {
            break;
        }
    }
    matches!(p.nth(n), THIS_KW | SUPER_KW) && p.nth_at(n + 1, L_PAREN)
}

pub(crate) fn broken_generic_decl_shape(p: &Parser<'_>) -> Option<(usize, merapi_span::TextRange)> {
    if !p.at(IDENT) {
        return None;
    }
    let mut n = 1;
    while p.nth_at(n, DOT) && p.nth_at(n + 1, IDENT) {
        n += 2;
    }
    if !p.nth_at(n, LT) {
        return None;
    }
    n += 1;
    let mut last;
    loop {
        if !p.nth_at(n, IDENT) {
            return None;
        }
        last = n;
        n += 1;
        while p.nth_at(n, L_BRACK) && p.nth_at(n + 1, R_BRACK) {
            last = n + 1;
            n += 2;
        }
        if p.nth_at(n, COMMA) {
            n += 1;
            continue;
        }
        break;
    }
    if !p.nth_at(n, SEMICOLON) {
        return None;
    }
    Some((n + 1, p.nth_range(last)))
}

pub(crate) fn member_rest(
    p: &mut Parser<'_>,
    m: Marker,
    ctx: &BodyCtx<'_>,
    is_static: bool,
    member_prev: Option<merapi_span::TextRange>,
) {
    let anonymous_body = ctx.kind == BodyKind::Class && ctx.name.is_none();
    if ctx.kind == BodyKind::Annotation {
        p.suspect_ecj(p.last_modifier_flags & modifier_flag(DEFAULT_KW) != 0);
    }
    let has_type_params = p.at(LT);
    if has_type_params {
        type_parameters(p);
    }
    type_annotations(p);
    if p.ecj && p.at_ckw(PERMITS_KW) && p.nth_at(1, VOID_KW) {
        let range = p.nth_range(1);
        p.push_error_force_args(
            range,
            messages::DELETE_THIS_TOKEN,
            vec!["void".into(), "void".into()],
        );
        let m = p.start();
        p.bump_any();
        m.complete(p, ERROR);
    }
    let is_record = ctx.kind == BodyKind::Record;
    if matches!(p.current(), IDENT | UNDERSCORE) && p.nth_at(1, L_PAREN) && !ctx.is_interface() {
        let matches_class = match (ctx.kind, ctx.name) {
            (BodyKind::TopLevel, _) => false,
            (_, Some(name)) => names_equal(p.nth_text(0), name),
            (_, None) => false,
        };
        p.suspect_ecj(has_type_params && p.prev_kind() != GT);
        let mut missing_ret = false;
        if !matches_class {
            if p.ecj
                && ctx.kind == BodyKind::TopLevel
                && p.seen_package_decl
                && !p.top_level_type_seen
                && !has_type_params
                && !p.top_level_bare_seen
            {
                let range = p.prev_range();
                let text = p.prev_text();
                p.push_error_force_args(
                    range,
                    messages::EXPECTED_AFTER_THIS_TOKEN,
                    vec![text, "record".to_string()],
                );
            } else if p.ecj
                && ctx.kind == BodyKind::TopLevel
                && p.seen_package_decl
                && !p.top_level_type_seen
                && !has_type_params
                && p.top_level_bare_seen
            {
                let range = p.current_range();
                let text = p.nth_text(0).to_string();
                p.push_error_force_args(
                    range,
                    messages::EXPECTED_AFTER_THIS_TOKEN,
                    vec![text, "Identifier".to_string()],
                );
            } else if p.ecj {
                let start = p.current_range();
                let end = skip_parens(p, 1)
                    .filter(|&after| after > 1)
                    .map_or(start.end(), |after| p.nth_range(after - 1).end());
                p.push_error(
                    merapi_span::TextRange::new(start.start(), end),
                    messages::INVALID_METH_DECL_RET_TYPE_REQ,
                    Vec::new(),
                );
                missing_ret = true;
            } else {
                p.error_here_args(messages::INVALID_METH_DECL_RET_TYPE_REQ, vec![]);
            }
        }
        p.bump_any();
        let abandon = method_declarator_rest(p, true, ctx.kind, member_prev, anonymous_body);
        m.complete(
            p,
            if abandon {
                ERROR
            } else if missing_ret {
                METHOD_DECL
            } else {
                CONSTRUCTOR_DECL
            },
        );
        return;
    }
    if is_record && p.at(IDENT) && p.nth_at(1, L_BRACE) {
        p.suspect_ecj(has_type_params);
        compact_constructor_name(p, ctx.name);
        p.bump(IDENT);
        block_named(p, "MethodBody", "MethodBody");
        m.complete(p, COMPACT_CONSTRUCTOR_DECL);
        return;
    }
    if p.ecj
        && !has_type_params
        && !is_record
        && let Some((count, span)) = broken_generic_decl_shape(p)
    {
        p.push_error_force(span, messages::INSERT_GT_TO_COMPLETE_REFERENCE_TYPE1);
        p.push_error_force(span, messages::INSERT_IDENT_TO_COMPLETE_METHOD_HEADER_NAME);
        p.push_error_force(span, messages::INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION);
        for _ in 0..count {
            p.bump_any();
        }
        m.complete(p, ERROR);
        return;
    }
    if p.ecj && p.at_ckw(SEALED_KW) && p.nth_at(1, VOID_KW) {
        let range = p.current_range();
        if matches!(
            p.prev_kind(),
            PUBLIC_KW
                | PROTECTED_KW
                | PRIVATE_KW
                | STATIC_KW
                | ABSTRACT_KW
                | FINAL_KW
                | STRICTFP_KW
                | SYNCHRONIZED_KW
                | NATIVE_KW
        ) {
            p.push_error_force_args(
                range,
                messages::EXPECTED,
                vec![
                    "static".to_string(),
                    "static".to_string(),
                    "sealed".to_string(),
                    "static".to_string(),
                ],
            );
        } else {
            p.push_error_force(range, messages::SEALED_INVALID_MODIFIERS_TOKEN);
        }
        let e = p.start();
        p.bump_any();
        e.complete(p, ERROR);
    }
    let is_void = p.at(VOID_KW);
    let restricted = decl_type_restriction(p, false);
    let annotated_dims = super::types::annotated_dims(p);
    if parse_type_or_void(p).is_none() && p.ecj {
        m.complete(p, ERROR);
        return;
    }
    let mut decl_type = finish_decl_type(p, restricted, false, annotated_dims);
    decl_type.constant = ctx.is_interface() && !p.ecj;
    if !p.ecj
        && let Some((name, release, range)) = decl_type.restricted
        && !decl_type.annotated_dims
    {
        p.push_error(
            range,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE,
            vec![name.into(), release.into()],
        );
    }
    if p.ecj
        && !has_type_params
        && matches!(p.current(), SEMICOLON | R_BRACE | L_BRACE)
        && !(p.at(L_BRACE) && ctx.kind == BodyKind::Annotation)
    {
        let range = p.prev_range();
        p.push_error_force(range, messages::INSERT_IDENT_TO_COMPLETE_METHOD_HEADER_NAME);
        if ctx.kind == BodyKind::Annotation {
            p.push_error_force(
                range,
                messages::INSERT_PAREN_TO_COMPLETE_ANNOTATION_METHOD_HEADER,
            );
        } else {
            p.push_error_force(range, messages::INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION);
        }
        if p.at(SEMICOLON) {
            p.bump(SEMICOLON);
        } else if p.at(R_BRACE) {
            if ctx.kind == BodyKind::Annotation {
                p.push_error_force(
                    range,
                    messages::INSERT_SEMI_TO_COMPLETE_ANNOTATION_TYPE_MEMBER_DECLARATION,
                );
            } else if ctx.kind == BodyKind::TopLevel {
                p.push_error_force_args(
                    range,
                    messages::INSERT_TO_COMPLETE,
                    vec![";".to_string(), "ClassMemberDeclaration".to_string()],
                );
            } else {
                let name = if !ctx.is_interface() && !p.semi_list_started {
                    "ClassBodyDeclarations"
                } else {
                    "MethodDeclaration"
                };
                p.push_error_force_args(
                    range,
                    messages::INSERT_TO_COMPLETE,
                    vec![";".to_string(), name.to_string()],
                );
            }
        } else {
            block(p);
        }
        m.complete(p, ERROR);
        return;
    }
    let eq_insert = p.ecj && !is_void && p.at(EQ);
    if !matches!(
        p.current(),
        IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW | THIS_KW
    ) && !eq_insert
    {
        if p.at(L_PAREN) && (ctx.is_interface() || !p.ecj) {
            p.error_expected(&[IDENT]);
            let abandon = method_declarator_rest(p, false, ctx.kind, member_prev, anonymous_body);
            m.complete(p, if abandon { ERROR } else { METHOD_DECL });
            return;
        }
        if !p.ecj
            && let Some((name, release, range)) = decl_type.restricted
            && !decl_type.annotated_dims
        {
            p.push_error(
                range,
                messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE,
                vec![name.into(), release.into()],
            );
        }
        p.error_expected(&[IDENT]);
        if !p.ecj && !(is_void || has_type_params) {
            variable_declarators(p, decl_type);
            p.expect(SEMICOLON);
        } else if !p.ecj {
            p.error_expected_here(&[L_PAREN]);
        }
        m.complete(p, ERROR);
        return;
    }
    if matches!(
        p.current(),
        IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW | THIS_KW
    ) && p.nth_at(1, L_PAREN)
    {
        if let Some((name, release, range)) = decl_type.restricted
            && !decl_type.annotated_dims
            && !(p.ecj && name == "var")
        {
            p.push_error(
                range,
                messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE,
                vec![name.into(), release.into()],
            );
        }
        ident_or_error(p);
        let abandon = method_declarator_rest(p, false, ctx.kind, member_prev, anonymous_body);
        if ctx.kind == BodyKind::TopLevel {
            p.top_level_bare_seen = true;
        }
        m.complete(p, if abandon { ERROR } else { METHOD_DECL });
        return;
    }
    let follower = p.nth(1);
    let dims_follower =
        follower == L_BRACK || (follower == AT && p.nth_at(skip_annotations(p, 1), L_BRACK));
    let void_field = p.ecj
        && is_void
        && !has_type_params
        && (matches!(follower, SEMICOLON | L_BRACE | EQ | COMMA) || dims_follower)
        && !(ctx.kind == BodyKind::Annotation && follower == L_BRACE);
    if (!is_void && !has_type_params) || void_field {
        let component = is_record && !is_static && !(p.ecj && (is_void || p.at(EQ)));
        let name_range = p.current_range();
        if component && p.ecj {
            p.push_error_force(name_range, messages::RECORD_CANNOT_DECLARE_INSTANCE_FIELDS);
        }
        let saved_top = std::mem::replace(&mut p.top_level_field, ctx.kind == BodyKind::TopLevel);
        variable_declarators(p, decl_type);
        p.top_level_field = saved_top;
        let mut brace_body = false;
        if p.at(SEMICOLON) {
            p.bump(SEMICOLON);
        } else if p.ecj && ctx.kind == BodyKind::TopLevel && p.at(EOF) {
            let range = p.prev_range();
            p.push_error_force_args(
                range,
                messages::INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT,
                vec![],
            );
            p.note_error(p.current_range());
        } else if p.ecj && p.at(EOF) && ctx.kind != BodyKind::TopLevel && !p.eof_done() {
            let name = if ctx.is_interface() || p.semi_list_started {
                "FieldDeclaration"
            } else {
                "ClassBodyDeclarations"
            };
            let range = p.prev_range();
            p.ecj_eof_insertions(
                range,
                vec![(
                    range,
                    messages::INSERT_TO_COMPLETE,
                    vec![";".to_string(), name.to_string()],
                )],
                crate::parser::EofMode::Terminator,
                true,
            );
        } else if p.ecj && can_start_class_member(p.current()) && !p.last_error_at_current() {
            brace_body = p.at(L_BRACE);
            let range = p.prev_range();
            if ctx.kind == BodyKind::TopLevel {
                p.push_error_force_args(
                    range,
                    messages::INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
                    vec![],
                );
            } else {
                let name = if ctx.is_interface() || p.semi_list_started {
                    "FieldDeclaration"
                } else {
                    "ClassBodyDeclarations"
                };
                p.push_error_force_args(
                    range,
                    messages::INSERT_TO_COMPLETE,
                    vec![";".to_string(), name.to_string()],
                );
            }
            p.note_error(p.current_range());
        } else {
            p.expect(SEMICOLON);
        }
        if component && !p.ecj {
            let key = messages::RECORD_CANNOT_DECLARE_INSTANCE_FIELDS;
            p.push_error(name_range, key, vec![]);
        }
        if brace_body {
            block(p);
        }
        if ctx.kind == BodyKind::TopLevel {
            p.top_level_bare_seen = true;
        }
        let kind = match std::mem::take(&mut p.ecj_dropped_field) {
            true => ERROR,
            false => FIELD_DECL,
        };
        m.complete(p, kind);
        return;
    }
    ident_or_error(p);
    p.error_expected_here(&[L_PAREN]);
    if ctx.kind == BodyKind::TopLevel {
        p.top_level_bare_seen = true;
    }
    m.complete(p, METHOD_DECL);
}

fn method_declarator_rest(
    p: &mut Parser<'_>,
    is_constructor: bool,
    body_kind: BodyKind,
    member_prev: Option<merapi_span::TextRange>,
    anonymous_body: bool,
) -> bool {
    let (recovery, abandon) = formal_parameters(
        p,
        if is_constructor {
            ParamCtx::Constructor
        } else {
            ParamCtx::Method
        },
        body_kind,
        member_prev,
        anonymous_body,
    );
    let unclosed = p.error_ends_here();
    if !is_constructor {
        declarator_dims(p);
    }
    if recovery == ParamRecovery::CommaSemi {
        if p.at(SEMICOLON) {
            p.bump(SEMICOLON);
        }
        return true;
    }
    let mut fused_throws = false;
    if recovery == ParamRecovery::Throws
        && let Some(scan) = scan_broken_throws(p)
    {
        let t = p.start();
        for _ in 0..scan.count {
            p.bump_any();
        }
        t.complete(p, ERROR);
    } else if p.at(THROWS_KW) {
        let err_start = p.errors.len();
        let t = p.start();
        p.bump(THROWS_KW);
        super::types::qualident_list(p, true);
        t.complete(p, THROWS_CLAUSE);
        fused_throws = p.ecj
            && p.errors[err_start..]
                .iter()
                .any(|(_, error)| super::types::fused_diamond_error(error));
    }
    let mut skip_final_block = false;
    let mut skip_after_body: Option<usize> = None;
    if fused_throws
        && p.ecj
        && !is_constructor
        && p.at(L_BRACE)
        && let Some(next) = ecj_skip_braces(p, 0)
        && !starts_ecj_method_member_at(p, 1)
    {
        let body_close = next - 1;
        if p.nth(next) == STATIC_KW
            && p.nth_at(next + 1, L_BRACE)
            && let Some(after_static) = ecj_skip_braces(p, next + 1)
        {
            let static_close = after_static - 1;
            if static_close == next + 2 {
                p.push_error_force_args(
                    p.nth_range(0),
                    messages::INSERT_TO_COMPLETE,
                    vec!["}".to_string(), "MethodBody".to_string()],
                );
                push_delete_token(p, p.nth_range(static_close), "}");
            } else {
                p.push_error_force(
                    merapi_span::TextRange::new(
                        p.nth_range(body_close).start(),
                        p.nth_range(next).end(),
                    ),
                    messages::DELETE_TOKENS,
                );
                p.push_error_force_args(
                    p.nth_range(static_close),
                    messages::INSERT_TO_COMPLETE,
                    vec!["}".to_string(), "MethodBody".to_string()],
                );
                push_delete_token(p, p.nth_range(static_close), "}");
            }
            if !matches!(body_kind, BodyKind::Interface | BodyKind::Annotation)
                && ecj_throws_static_method_duplicate(p, after_static)
            {
                push_delete_token(p, p.nth_range(static_close), "}");
            }
            if matches!(body_kind, BodyKind::Interface | BodyKind::Annotation) {
                skip_after_body = Some(after_static - next);
            }
        } else if let Some(recovery) = ecj_throws_method_body_recovery(p, next) {
            push_delete_token(p, p.nth_range(body_close), "}");
            p.push_error_force_args(
                p.nth_range(recovery.anchor),
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "MethodBody".to_string()],
            );
            if let Some((after_static, static_close)) = recovery.static_block {
                push_delete_token(p, p.nth_range(static_close), "}");
                if !matches!(body_kind, BodyKind::Interface | BodyKind::Annotation)
                    && ecj_throws_static_method_duplicate(p, after_static)
                {
                    push_delete_token(p, p.nth_range(static_close), "}");
                }
                if matches!(body_kind, BodyKind::Interface | BodyKind::Annotation) {
                    skip_after_body = Some(after_static - next);
                }
            }
        } else if p.nth(next) == FINAL_KW
            && p.nth_at(next + 1, L_BRACE)
            && let Some(after_final) = ecj_skip_braces(p, next + 1)
            && ecj_throws_static_method_duplicate(p, after_final)
        {
            p.push_error_force_args(
                p.nth_range(0),
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), "MethodBody".to_string()],
            );
            skip_after_body = Some(after_final - next);
        } else if p.nth(next) == FINAL_KW
            && p.nth_at(next + 1, L_BRACE)
            && let Some(after_final) = ecj_skip_braces(p, next + 1)
            && !ecj_throws_static_method_duplicate(p, after_final)
            && let Some(anchor) = member_prev.or(p.ecj_class_brace)
            && let Some(scope) = body_insert_name(body_kind)
        {
            p.push_error_force_args(
                anchor,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), scope.to_string()],
            );
            p.push_error_force(
                merapi_span::TextRange::new(
                    p.nth_range(body_close).start(),
                    p.nth_range(next).end(),
                ),
                messages::DELETE_TOKENS,
            );
            skip_final_block = true;
        } else if ecj_throws_class_body_recovery(p, next)
            && let Some(anchor) = member_prev.or(p.ecj_class_brace)
            && let Some(scope) = body_insert_name(body_kind)
        {
            p.push_error_force_args(
                anchor,
                messages::INSERT_TO_COMPLETE,
                vec!["}".to_string(), scope.to_string()],
            );
            let del_idx = if p.nth(next) == R_BRACE {
                next
            } else {
                body_close
            };
            push_delete_token(p, p.nth_range(del_idx), "}");
            p.ecj_throws_enum_header = true;
        }
    }
    if p.at(L_BRACE) {
        block_named(p, "MethodBody", "MethodBody");
        if let Some(count) = skip_after_body.take() {
            let t = p.start();
            for _ in 0..count {
                p.bump_any();
            }
            t.complete(p, ERROR);
        }
        if skip_final_block && p.at(FINAL_KW) && p.nth_at(1, L_BRACE) {
            let t = p.start();
            p.bump(FINAL_KW);
            t.complete(p, ERROR);
        }
        if abandon && p.at(EOF) {
            p.note_error(p.current_range());
        }
        return abandon;
    }
    if abandon {
        if p.at(SEMICOLON) {
            p.bump(SEMICOLON);
        } else if p.at(EOF) {
            p.note_error(p.current_range());
        }
        return true;
    }
    if p.at(DEFAULT_KW) {
        let d = p.start();
        p.bump(DEFAULT_KW);
        element_value(p);
        d.complete(p, DEFAULT_VALUE);
        p.expect(SEMICOLON);
    } else if p.ecj || p.errs_since(25) {
        p.expect_or(SEMICOLON, &[L_BRACE, SEMICOLON]);
    } else {
        p.expect(SEMICOLON);
    }
    if p.at_or_before_error_end() && missing_body_follows(p, unclosed) {
        block_named(p, "MethodBody", "MethodBody");
    }
    abandon
}

const NESTED_TRIALS_MAX: u32 = 4;
const TRIAL_TOKENS_MAX: usize = 1 << 20;

#[cold]
fn missing_body_follows(p: &mut Parser<'_>, unclosed: bool) -> bool {
    let statements = p.errs_since(25) && !unclosed;
    super::skip(p, false, true, statements, statements);
    if p.at(L_BRACE) || !statements {
        return p.at(L_BRACE);
    }
    match p.current() {
        CASE_KW | DEFAULT_KW | IF_KW | FOR_KW | WHILE_KW | DO_KW | TRY_KW | SWITCH_KW
        | RETURN_KW | THROW_KW | BREAK_KW | CONTINUE_KW | ELSE_KW | FINALLY_KW | CATCH_KW
        | THIS_KW | SUPER_KW | NEW_KW => true,
        R_BRACE => p.closes_one_too_many(),
        _ if p.trials >= NESTED_TRIALS_MAX || p.trial_tokens > TRIAL_TOKENS_MAX => false,
        _ => p.trial(super::stmts::trial_block),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParamCtx {
    Method,
    Constructor,
    Record,
    Lambda,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LambdaParamKind {
    Implicit,
    Var,
    Explicit,
}

fn lambda_mix_fragment(a: LambdaParamKind, b: LambdaParamKind) -> &'static str {
    use LambdaParamKind::*;
    match (a, b) {
        (Implicit, Var) | (Var, Implicit) => "cannot mix 'var' and implicitly-typed parameters",
        (Var, Explicit) | (Explicit, Var) => "cannot mix 'var' and explicitly-typed parameters",
        _ => "cannot mix implicitly-typed and explicitly-typed parameters",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParamRecovery {
    None,
    Throws,
    CommaSemi,
}

pub(crate) fn formal_parameters(
    p: &mut Parser<'_>,
    ctx: ParamCtx,
    body_kind: BodyKind,
    member_prev: Option<merapi_span::TextRange>,
    anonymous_body: bool,
) -> (ParamRecovery, bool) {
    let node = if ctx == ParamCtx::Record {
        RECORD_HEADER
    } else {
        PARAMETER_LIST
    };
    let start_range = p.current_range();
    let unnamed_lambda = if ctx == ParamCtx::Lambda {
        ecj_unnamed_lambda_scan(p)
    } else {
        None
    };
    let (special_first_text, special_last_text) = match unnamed_lambda {
        Some(EcjUnnamedLambda::NamedPrimThenUnnamedRef { first_off, .. }) => {
            (Some(p.nth_text(first_off)), None)
        }
        Some(
            EcjUnnamedLambda::DisplacedRefThenPrim { token_off, .. }
            | EcjUnnamedLambda::NamedRefThenElided { token_off, .. },
        ) => (None, Some(p.nth_text(token_off))),
        _ => (None, None),
    };
    let fallback_anchor = match unnamed_lambda {
        Some(EcjUnnamedLambda::DeclFallback { .. }) => Some((p.prev_range(), p.prev_text())),
        _ => None,
    };
    let m = p.start();
    if !p.expect(L_PAREN) && p.ecj {
        m.complete(p, node);
        return (ParamRecovery::None, false);
    }
    if let Some((range, text)) = fallback_anchor {
        p.push_error_force_args(
            range,
            messages::EXPECTED_AFTER_THIS_TOKEN,
            vec![text, "(".to_string()],
        );
        if let Some(EcjUnnamedLambda::DeclFallback {
            annotation_range: Some(range),
            ..
        }) = unnamed_lambda
        {
            p.push_error_force(range, messages::TYPE_ANNOTATIONS_ILLEGAL_HERE);
        }
    }
    let mut lambda_kind: Option<LambdaParamKind> = None;
    let mut lambda_error: Option<&'static str> = None;
    let mut lambda_failed = false;
    let insert_paren_key = if ctx == ParamCtx::Constructor {
        messages::INSERT_PAREN_TO_COMPLETE_CTOR_DECLARATION
    } else {
        messages::INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION
    };
    let ecj_paren_recover = p.ecj
        && matches!(ctx, ParamCtx::Method | ParamCtx::Constructor)
        && (p.at(L_BRACE) || p.at(SEMICOLON));
    let mut paren_inserted = false;
    let mut recovery = ParamRecovery::None;
    let mut abandon_decl = false;
    let mut record_instance_fields = false;
    let mut suppress_next_unnamed = false;
    if !p.at(R_PAREN) {
        if ecj_paren_recover {
            p.push_error_force(start_range, insert_paren_key);
            paren_inserted = true;
        } else {
            let mut seen_varargs: Option<merapi_span::TextRange> = None;
            let mut first = true;
            loop {
                if let Some(range) = seen_varargs.take() {
                    p.push_error(range, messages::VARARGS_MUST_BE_LAST, vec![]);
                }
                if p.ecj && matches!(ctx, ParamCtx::Method | ParamCtx::Constructor) {
                    if !first && p.prev_kind() == COMMA && p.at(L_BRACE) {
                        let range = p.prev_range();
                        p.push_error_force_args(
                            range,
                            messages::INVALID_VARIABLE_INITIALIZER,
                            vec![")".to_string(), ",".to_string()],
                        );
                        paren_inserted = true;
                        break;
                    }
                    if !first && p.prev_kind() == COMMA && p.at(SEMICOLON) {
                        let range = p.prev_range();
                        p.push_error_force_args(
                            range,
                            messages::INVALID_VARIABLE_INITIALIZER,
                            vec![")".to_string(), ",".to_string()],
                        );
                        if ctx == ParamCtx::Constructor {
                            super::push_expected_range(p, range, ",", SEMICOLON);
                        }
                        paren_inserted = true;
                        recovery = ParamRecovery::CommaSemi;
                        break;
                    }
                    if broken_throws(p, ctx, !first && p.prev_kind() == COMMA) {
                        paren_inserted = true;
                        recovery = ParamRecovery::Throws;
                        break;
                    }
                }
                let start = p.position();
                let checked = p.lambda_array_params.len();
                let comma_range = if first {
                    None
                } else if p.prev_kind() == COMMA {
                    Some(p.prev_range())
                } else {
                    None
                };
                let suppress = suppress_next_unnamed;
                suppress_next_unnamed = false;
                let (varargs, kind, name_range, outcome) = formal_parameter(
                    p,
                    ctx,
                    first,
                    ParamSite {
                        body_kind,
                        member_prev,
                        l_paren_range: start_range,
                        comma_range,
                        suppress_next: suppress,
                        anonymous_body,
                        unnamed_lambda: unnamed_lambda.is_some(),
                        elided_mods: matches!(
                            unnamed_lambda,
                            Some(EcjUnnamedLambda::ElidedWithModifiers)
                        ),
                        force_explicit: matches!(
                            unnamed_lambda,
                            Some(
                                EcjUnnamedLambda::PrimMixedRefExpected { .. }
                                    | EcjUnnamedLambda::DeclFallback { .. }
                                    | EcjUnnamedLambda::NamedPrimThenUnnamedRef { .. }
                                    | EcjUnnamedLambda::RefUnnamedThenPrim { .. }
                                    | EcjUnnamedLambda::ScopedList { .. }
                                    | EcjUnnamedLambda::RefSuffixExpr { .. }
                                    | EcjUnnamedLambda::PrimMixedRefExpr { .. }
                                    | EcjUnnamedLambda::WholeListExpr
                                    | EcjUnnamedLambda::PrimExprArrow { .. }
                                    | EcjUnnamedLambda::MultiFinalPrimHead { .. }
                            )
                        ),
                        decl_fallback: matches!(
                            unnamed_lambda,
                            Some(EcjUnnamedLambda::DeclFallback { .. })
                        ),
                        decl_fallback_comma: matches!(
                            unnamed_lambda,
                            Some(EcjUnnamedLambda::DeclFallback {
                                comma_delete: Some(_),
                                ..
                            })
                        ),
                    },
                );
                if outcome.abandon {
                    abandon_decl = true;
                }
                if outcome.paren_inserted {
                    paren_inserted = true;
                }
                if outcome.suppress_next {
                    suppress_next_unnamed = true;
                }
                if ctx == ParamCtx::Record
                    && record_instance_fields
                    && let Some(range) = name_range
                {
                    p.push_error_force(range, messages::RECORD_CANNOT_DECLARE_INSTANCE_FIELDS);
                }
                if ctx == ParamCtx::Record && outcome.comma_terminated_unnamed {
                    record_instance_fields = true;
                }
                if lambda_failed {
                    p.lambda_array_params.truncate(checked);
                }
                first = false;
                if let Some(range) = varargs
                    && !outcome.unnamed_recovered
                {
                    seen_varargs = Some(range);
                }
                if ctx == ParamCtx::Lambda && !lambda_failed {
                    match lambda_kind {
                        None => lambda_kind = Some(kind),
                        Some(current) if current != kind => {
                            lambda_failed = true;
                            let with_var =
                                current == LambdaParamKind::Var || kind == LambdaParamKind::Var;
                            let typed = current != LambdaParamKind::Implicit
                                && kind != LambdaParamKind::Implicit;
                            if !with_var
                                || (p.source_level == 0 || p.source_level >= 11)
                                    && !(p.ecj && typed)
                            {
                                lambda_error = Some(lambda_mix_fragment(current, kind));
                            }
                        }
                        Some(_) => {}
                    }
                }
                if p.position() == start || !p.eat(COMMA) {
                    break;
                }
            }
        }
    }
    if !paren_inserted && broken_throws(p, ctx, false) {
        paren_inserted = true;
        recovery = ParamRecovery::Throws;
    }
    let rparen_range = if p.at(R_PAREN) {
        Some(p.current_range())
    } else {
        None
    };
    let ate_rparen = !paren_inserted && p.eat(R_PAREN);
    if let Some(unnamed) = unnamed_lambda
        && ate_rparen
        && let Some(range) = rparen_range
    {
        match unnamed {
            EcjUnnamedLambda::Prim {
                span_start,
                final_range,
            } => {
                if let Some(final_range) = final_range {
                    push_delete_token(p, final_range, "final");
                }
                p.push_error_force_args(
                    merapi_span::TextRange::new(span_start, range.end()),
                    messages::EXPECTED_INSTEAD_TOKENS,
                    vec!["TypeElidedUnnamedFormalParameter".to_string()],
                );
            }
            EcjUnnamedLambda::Ref { final_range } => {
                if let Some(final_range) = final_range {
                    push_delete_token(p, final_range, "final");
                }
                push_expected_after(p, range, ")", "TypeElidedUnnamedFormalParameter");
            }
            EcjUnnamedLambda::RefVarargsDelete { range: delete } => {
                p.push_error_force(delete, messages::DELETE_TOKENS);
            }
            EcjUnnamedLambda::RefVarargsExpected { span_start } => {
                p.push_error_force_args(
                    merapi_span::TextRange::new(span_start, range.end()),
                    messages::EXPECTED_INSTEAD_TOKENS,
                    vec!["TypeElidedUnnamedFormalParameter".to_string()],
                );
            }
            EcjUnnamedLambda::PrimMixedRefExpected {
                span_start,
                comma_range,
            } => {
                p.push_error_force_args(
                    merapi_span::TextRange::new(span_start, range.end()),
                    messages::EXPECTED_INSTEAD_TOKENS,
                    vec!["TypeElidedUnnamedFormalParameter".to_string()],
                );
                p.push_error_force_args(
                    comma_range,
                    messages::EXPECTED,
                    vec![
                        "&".to_string(),
                        ",".to_string(),
                        ",".to_string(),
                        "&".to_string(),
                    ],
                );
            }
            EcjUnnamedLambda::DeclFallback {
                comma_delete: Some(range),
                ..
            } => push_delete_token(p, range, ","),
            EcjUnnamedLambda::DeclFallback {
                comma_delete: None, ..
            }
            | EcjUnnamedLambda::ElidedWithModifiers
            | EcjUnnamedLambda::RefSuffixExpr { .. } => {}
            EcjUnnamedLambda::ScopedList { expected_start, .. } => {
                p.push_error_force_args(
                    merapi_span::TextRange::new(expected_start, range.end()),
                    messages::EXPECTED_INSTEAD_TOKENS,
                    vec!["TypeElidedUnnamedFormalParameter".to_string()],
                );
            }
            EcjUnnamedLambda::MultiPrimUnnamedThenNamed {
                first_last,
                comma,
                second_type,
                second_name,
                annotated_second,
                expr_body,
            } => {
                push_insert_to_complete(p, first_last, ") Expression", "CastExpression");
                push_insert_to_complete(p, first_last, ";", "BlockStatements");
                if !annotated_second {
                    push_invalid_token(p, comma, ",", "EmptyStatement");
                }
                if expr_body {
                    push_insert_to_complete(
                        p,
                        second_type,
                        "VariableDeclarators",
                        "LocalVariableDeclaration",
                    );
                    push_insert_to_complete(
                        p,
                        second_type,
                        ";",
                        "LocalVariableDeclarationStatement",
                    );
                } else {
                    push_insert_to_complete(
                        p,
                        second_name,
                        ";",
                        "LocalVariableDeclarationStatement",
                    );
                }
            }
            EcjUnnamedLambda::NamedPrimThenUnnamedRef {
                first_type,
                comma,
                second_last,
                expr_body,
                ..
            } => {
                push_expected_after(p, first_type, special_first_text.unwrap_or(""), ")");
                if expr_body {
                    push_delete_token(p, comma, ",");
                    push_insert_to_complete(p, comma, ";", "BlockStatements");
                } else {
                    push_insert_to_complete(p, second_last, ";", "BlockStatements");
                }
            }
            EcjUnnamedLambda::RefUnnamedThenPrim { comma, expr_body } => {
                push_expected_on(p, comma, ",", "instanceof");
                let arrow = p.current_range();
                if expr_body {
                    push_invalid_token(p, arrow, "->", "AssignmentOperator");
                } else {
                    push_expected_on(p, arrow, "->", ";");
                }
            }
            EcjUnnamedLambda::ElidedThenTyped { comma } => {
                push_expected_on(p, comma, ",", "instanceof");
            }
            EcjUnnamedLambda::NamedRefThenElided { token, .. } => {
                push_expected_after(p, token, special_last_text.unwrap_or(""), "(");
            }
            EcjUnnamedLambda::PrimMixedRefExpr { comma } => {
                push_expected_on(p, comma, ",", "&");
            }
            EcjUnnamedLambda::WholeListExpr => {
                p.push_error_force_args(
                    merapi_span::TextRange::new(start_range.start(), range.end()),
                    messages::EXPECTED_INSTEAD_TOKENS,
                    vec!["TypeElidedUnnamedFormalParameter".to_string()],
                );
            }
            EcjUnnamedLambda::PrimExprArrow { final_range } => {
                if let Some(final_range) = final_range {
                    push_delete_token(p, final_range, "final");
                }
            }
            EcjUnnamedLambda::DisplacedRefThenPrim {
                displaced,
                token,
                second_start,
                expr_body,
                ..
            } => {
                let last_text = special_last_text.unwrap_or("");
                if last_text == "@" {
                    p.push_error_force(displaced, messages::MISPLACED_CONSTRUCTS);
                    push_expected_on(p, token, "@", "<");
                } else if displaced.start() < token.start() {
                    p.push_error_force(displaced, messages::MISPLACED_CONSTRUCTS);
                    push_expected_after(p, token, last_text, "(");
                } else {
                    push_expected_after(p, token, last_text, "(");
                    p.push_error_force(displaced, messages::MISPLACED_CONSTRUCTS);
                }
                if !expr_body {
                    p.push_error_force_args(
                        merapi_span::TextRange::new(second_start, range.end()),
                        messages::EXPECTED_INSTEAD_TOKENS,
                        vec!["TypeElidedUnnamedFormalParameter".to_string()],
                    );
                }
            }
            EcjUnnamedLambda::NamedPrimThenRefFallback { eq, second_last } => {
                push_expected_after(p, eq, "=", "(");
                p.push_error_force(
                    second_last,
                    messages::INSERT_VAR_DECL_ID_TO_COMPLETE_SINGLE_VAR_DECLARATOR,
                );
            }
            EcjUnnamedLambda::MultiFinalPrimHead {
                misplaced,
                first_type,
                final_range,
                expr_body,
            } => {
                p.push_error_force(misplaced, messages::MISPLACED_CONSTRUCTS);
                if expr_body {
                    push_insert_to_complete(p, final_range, "enum Identifier", "EnumHeaderName");
                    push_insert_to_complete(p, final_range, "EnumBody", "BlockStatements");
                } else {
                    push_insert_to_complete(
                        p,
                        first_type,
                        "VariableDeclarators",
                        "LocalVariableDeclaration",
                    );
                    push_insert_to_complete(p, first_type, ";", "BlockStatements");
                }
            }
        }
    }
    if !paren_inserted && !ate_rparen {
        if p.ecj
            && matches!(ctx, ParamCtx::Method | ParamCtx::Constructor)
            && (p.at(L_BRACE) || p.at(SEMICOLON))
        {
            p.push_error_force(p.prev_range(), insert_paren_key);
        } else if p.ecj && ctx == ParamCtx::Record && (p.at(L_BRACE) || p.at(SEMICOLON)) {
            p.push_error_force_args(
                p.prev_range(),
                messages::INSERT_TO_COMPLETE,
                vec![")".to_string(), "RecordHeader".to_string()],
            );
        } else {
            p.error_expected(&[COMMA, R_PAREN, L_BRACK]);
        }
    }
    m.complete(p, node);
    let implicit_lambdas = p.source_level == 0 || p.source_level >= 11;
    for (name, release, range) in std::mem::take(&mut p.lambda_array_params) {
        if implicit_lambdas {
            p.push_error_force_args(
                range,
                messages::RESTRICTED_TYPE_NOT_ALLOWED_ARRAY,
                vec![name.into()],
            );
        } else {
            p.push_error_force_args(
                range,
                messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE,
                vec![name.into(), release.into()],
            );
        }
    }
    if let Some(fragment) = lambda_error
        && !matches!(
            unnamed_lambda,
            Some(
                EcjUnnamedLambda::ElidedThenTyped { .. }
                    | EcjUnnamedLambda::NamedRefThenElided { .. }
            )
        )
    {
        p.push_error_force_args(
            start_range,
            messages::INVALID_LAMBDA_PARAMETER_DECLARATION,
            vec![fragment.to_string()],
        );
    }
    (recovery, abandon_decl)
}

struct BrokenThrows {
    count: usize,
    types: usize,
    terminator: SyntaxKind,
    any_dot_or_lt: bool,
    all_simple: bool,
    first_complex: bool,
    first_annot: bool,
    rest_simple: bool,
    first_comma_off: usize,
    term_off: usize,
    last_type_off: usize,
    empty_body: bool,
}

#[derive(Clone, Copy)]
struct ParamSite {
    body_kind: BodyKind,
    member_prev: Option<merapi_span::TextRange>,
    l_paren_range: merapi_span::TextRange,
    comma_range: Option<merapi_span::TextRange>,
    suppress_next: bool,
    anonymous_body: bool,
    unnamed_lambda: bool,
    elided_mods: bool,
    force_explicit: bool,
    decl_fallback: bool,
    decl_fallback_comma: bool,
}

#[derive(Clone, Copy, Default)]
struct UnnamedOutcome {
    abandon: bool,
    paren_inserted: bool,
    suppress_next: bool,
    comma_terminated_unnamed: bool,
    unnamed_recovered: bool,
}

fn broken_throws(p: &mut Parser<'_>, ctx: ParamCtx, after_comma: bool) -> bool {
    if !p.ecj || !matches!(ctx, ParamCtx::Method | ParamCtx::Constructor) || !p.at(THROWS_KW) {
        return false;
    }
    let Some(scan) = scan_broken_throws(p) else {
        return false;
    };
    if after_comma && scan.terminator != L_BRACE {
        return false;
    }
    let range = p.prev_range();
    if after_comma {
        p.push_error_force_args(
            range,
            messages::INVALID_VARIABLE_INITIALIZER,
            vec![")".to_string(), ",".to_string()],
        );
    } else {
        let text = p.prev_text();
        p.push_error_force_args(
            range,
            messages::EXPECTED_AFTER_THIS_TOKEN,
            vec![text, ")".to_string()],
        );
        if ctx == ParamCtx::Constructor && scan.terminator == SEMICOLON && scan.types == 1 {
            p.error_expected_here(&[THROW_KW]);
        } else if ctx == ParamCtx::Constructor && scan.types > 1 && !scan.first_annot {
            if scan.any_dot_or_lt {
                p.error_expected_here(&[LT]);
            } else {
                p.error_expected_here(&[BYTE_KW]);
            }
            if scan.all_simple {
                if scan.terminator == L_BRACE {
                    super::push_expected(p, scan.term_off, SEMICOLON);
                }
            } else if scan.first_complex && scan.rest_simple {
                if scan.terminator == L_BRACE {
                    if scan.empty_body {
                        super::push_delete(p, scan.first_comma_off);
                        let cr = p.nth_range(scan.first_comma_off);
                        p.push_error_force_args(
                            cr,
                            messages::INSERT_TO_COMPLETE,
                            vec![
                                ", TypeArgument1".to_string(),
                                "TypeArgumentList1".to_string(),
                            ],
                        );
                        p.push_error_force_args(
                            cr,
                            messages::INSERT_TO_COMPLETE,
                            vec!["super ( ) ;".to_string(), "BlockStatements".to_string()],
                        );
                    }
                } else {
                    let lr = p.nth_range(scan.last_type_off);
                    p.push_error_force(lr, messages::INSERT_GT_TO_COMPLETE_REFERENCE_TYPE1);
                    p.push_error_force_args(
                        lr,
                        messages::INSERT_TO_COMPLETE,
                        vec!["super ( ) ;".to_string(), "BlockStatements".to_string()],
                    );
                }
            }
        }
    }
    true
}

fn scan_broken_throws(p: &Parser<'_>) -> Option<BrokenThrows> {
    let mut n = 1;
    let mut types = 0;
    let mut any_dot_or_lt = false;
    let mut all_simple = true;
    let mut first_complex = false;
    let mut first_annot = false;
    let mut rest_simple = true;
    let mut first_comma_off = 0;
    let mut last_type_off;
    loop {
        let mut t_dot = false;
        let mut t_lt = false;
        let mut t_annot = false;
        let mut t_brack = false;
        let mut idents = 0;
        while p.nth_at(n, AT) {
            t_annot = true;
            n = skip_annotation(p, n);
        }
        if !p.nth_at(n, IDENT) {
            return None;
        }
        let first_ident_off = n;
        idents += 1;
        n += 1;
        loop {
            if p.nth_at(n, DOT) {
                t_dot = true;
                n += 1;
                while p.nth_at(n, AT) {
                    t_annot = true;
                    n = skip_annotation(p, n);
                }
                if !p.nth_at(n, IDENT) {
                    return None;
                }
                idents += 1;
                n += 1;
                continue;
            }
            if p.nth_at(n, LT) {
                t_lt = true;
                let mut depth = 0i32;
                loop {
                    match p.nth(n) {
                        EOF => return None,
                        LT => {
                            depth += 1;
                            n += 1;
                        }
                        GT | GTEQ => {
                            depth -= 1;
                            n += 1;
                        }
                        SHR | SHREQ => {
                            depth -= 2;
                            n += 1;
                        }
                        USHR | USHREQ => {
                            depth -= 3;
                            n += 1;
                        }
                        _ => {
                            n += 1;
                        }
                    }
                    if depth == 0 {
                        break;
                    }
                    if depth < 0 {
                        return None;
                    }
                }
                continue;
            }
            if p.nth_at(n, AT) {
                t_annot = true;
                n = skip_annotation(p, n);
                continue;
            }
            if p.nth_at(n, L_BRACK) && p.nth_at(n + 1, R_BRACK) {
                t_brack = true;
                n += 2;
                continue;
            }
            break;
        }
        let complex = t_dot || t_lt;
        let simple = idents == 1 && !complex && !t_annot && !t_brack;
        if types == 0 {
            first_complex = complex;
            first_annot = t_annot;
        } else if !simple {
            rest_simple = false;
        }
        if complex {
            any_dot_or_lt = true;
        }
        if !simple {
            all_simple = false;
        }
        types += 1;
        last_type_off = first_ident_off;
        if p.nth_at(n, COMMA) {
            if types == 1 {
                first_comma_off = n;
            }
            n += 1;
            continue;
        }
        break;
    }
    let terminator = p.nth(n);
    if terminator == L_BRACE || terminator == SEMICOLON {
        let empty_body = terminator == L_BRACE && p.nth_at(n + 1, R_BRACE);
        Some(BrokenThrows {
            count: n,
            types,
            terminator,
            any_dot_or_lt,
            all_simple,
            first_complex,
            first_annot,
            rest_simple,
            first_comma_off,
            term_off: n,
            last_type_off,
            empty_body,
        })
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParamShape {
    Primitive,
    SimpleRef,
    QualifiedRef,
    GenericRef,
    ArrayType,
    Other,
}

struct TypeScanInfo {
    after: usize,
    last_range: merapi_span::TextRange,
    last_text: String,
    has_at: bool,
    has_lbrack: bool,
    first_bracket: Option<merapi_span::TextRange>,
    last_dot: Option<merapi_span::TextRange>,
    generic_last_arg: Option<merapi_span::TextRange>,
    gt_range: Option<merapi_span::TextRange>,
    shape: ParamShape,
}

fn scan_param_type(p: &Parser<'_>) -> Option<TypeScanInfo> {
    let first_kind = p.current();
    let after = if first_kind == VOID_KW {
        1
    } else {
        scan_type(p, 0)?
    };
    if after == 0 {
        return None;
    }
    let mut has_at = false;
    let mut has_lt = false;
    let mut has_lbrack = false;
    let mut first_bracket = None;
    let mut last_dot = None;
    for i in 0..after {
        match p.nth(i) {
            AT => has_at = true,
            LT => has_lt = true,
            L_BRACK => {
                has_lbrack = true;
                if first_bracket.is_none() {
                    first_bracket = Some(p.nth_range(i));
                }
            }
            DOT => last_dot = Some(p.nth_range(i)),
            _ => {}
        }
    }
    let last_idx = after - 1;
    let mut start_idx = last_idx;
    while start_idx > 0
        && p.nth(start_idx - 1) == GT
        && p.nth(start_idx) == GT
        && p.nth_range(start_idx - 1).end() == p.nth_range(start_idx).start()
    {
        start_idx -= 1;
    }
    let last_range =
        merapi_span::TextRange::new(p.nth_range(start_idx).start(), p.nth_range(last_idx).end());
    let gt_range = if p.nth(last_idx) == GT {
        Some(last_range)
    } else {
        None
    };
    let generic_last_arg = if has_lt && gt_range.is_some() {
        let j = start_idx;
        if j > 0 && matches!(p.nth(j - 1), IDENT | UNDERSCORE | QUESTION) {
            let mut start = j - 1;
            if matches!(p.nth(start), IDENT | UNDERSCORE) {
                loop {
                    if start >= 2
                        && p.nth(start - 1) == DOT
                        && matches!(p.nth(start - 2), IDENT | UNDERSCORE)
                    {
                        start -= 2;
                    } else {
                        break;
                    }
                }
            }
            Some(merapi_span::TextRange::new(
                p.nth_range(start).start(),
                p.nth_range(j - 1).end(),
            ))
        } else {
            None
        }
    } else {
        None
    };
    let shape = if has_lbrack {
        ParamShape::ArrayType
    } else if after == 1 && (first_kind.is_primitive_type() || first_kind == VOID_KW) {
        ParamShape::Primitive
    } else if after == 1 && first_kind == IDENT {
        ParamShape::SimpleRef
    } else if has_lt {
        ParamShape::GenericRef
    } else if last_dot.is_some() {
        ParamShape::QualifiedRef
    } else {
        ParamShape::Other
    };
    Some(TypeScanInfo {
        after,
        last_range,
        last_text: p.nth_text(last_idx).to_string(),
        has_at,
        has_lbrack,
        first_bracket,
        last_dot,
        generic_last_arg,
        gt_range,
        shape,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TermKind {
    Body,
    Semi,
    ThrowsBody,
    ThrowsSemi,
    ClassClose,
    Other,
}

struct TermInfo {
    kind: TermKind,
    rparen_range: Option<merapi_span::TextRange>,
    body_open_range: Option<merapi_span::TextRange>,
    body_close_range: Option<merapi_span::TextRange>,
    semi_range: Option<merapi_span::TextRange>,
    following_exists: bool,
    following_method_like: bool,
}

impl TermInfo {
    fn other(rparen_range: Option<merapi_span::TextRange>) -> TermInfo {
        TermInfo {
            kind: TermKind::Other,
            rparen_range,
            body_open_range: None,
            body_close_range: None,
            semi_range: None,
            following_exists: false,
            following_method_like: false,
        }
    }
}

fn scan_param_close(p: &Parser<'_>) -> Option<usize> {
    let mut depth_paren = 0i32;
    let mut depth_brack = 0i32;
    let mut depth_brace = 0i32;
    let mut off = 0usize;
    loop {
        match p.nth(off) {
            EOF => return None,
            L_PAREN => depth_paren += 1,
            R_PAREN => {
                if depth_paren == 0 && depth_brack == 0 && depth_brace == 0 {
                    return Some(off);
                }
                depth_paren -= 1;
            }
            L_BRACK => depth_brack += 1,
            R_BRACK => depth_brack -= 1,
            L_BRACE => depth_brace += 1,
            R_BRACE => {
                if depth_brace == 0 {
                    return None;
                }
                depth_brace -= 1;
            }
            SEMICOLON if depth_paren == 0 && depth_brack == 0 && depth_brace == 0 => {
                return None;
            }
            _ => {}
        }
        off += 1;
    }
}

fn following_is_method_like(p: &Parser<'_>, mut off: usize) -> bool {
    while p.nth_at(off, AT) {
        off = skip_annotation(p, off);
    }
    while MODIFIER_KEYWORDS.contains(p.nth(off)) {
        off += 1;
    }
    if p.nth_at(off, LT) {
        let mut depth = 0i32;
        loop {
            match p.nth(off) {
                LT => depth += 1,
                GT => {
                    depth -= 1;
                    off += 1;
                    if depth == 0 {
                        break;
                    }
                    continue;
                }
                EOF | L_BRACE | R_BRACE | SEMICOLON | L_PAREN => return false,
                _ => {}
            }
            off += 1;
            if depth == 0 {
                break;
            }
        }
        while p.nth_at(off, AT) {
            off = skip_annotation(p, off);
        }
    }
    if p.nth_at(off, VOID_KW) {
        return matches!(p.nth(off + 1), IDENT | UNDERSCORE) && p.nth_at(off + 2, L_PAREN);
    }
    if matches!(p.nth(off), IDENT | UNDERSCORE) && p.nth_at(off + 1, L_PAREN) {
        return true;
    }
    match scan_type(p, off) {
        Some(after) => {
            matches!(p.nth(off + after), IDENT | UNDERSCORE) && p.nth_at(off + after + 1, L_PAREN)
        }
        None => false,
    }
}

fn body_term_info(
    p: &Parser<'_>,
    brace_off: usize,
    kind: TermKind,
    rparen_range: Option<merapi_span::TextRange>,
) -> TermInfo {
    let mut depth = 0i32;
    let mut off = brace_off;
    loop {
        match p.nth(off) {
            EOF => return TermInfo::other(rparen_range),
            L_BRACE => depth += 1,
            R_BRACE => {
                depth -= 1;
                if depth == 0 {
                    let following_off = off + 1;
                    return TermInfo {
                        kind,
                        rparen_range,
                        body_open_range: Some(p.nth_range(brace_off)),
                        body_close_range: Some(p.nth_range(off)),
                        semi_range: None,
                        following_exists: p.nth(following_off) != EOF
                            && p.nth(following_off) != R_BRACE,
                        following_method_like: p.nth(following_off) != R_BRACE
                            && p.nth(following_off) != EOF
                            && following_is_method_like(p, following_off),
                    };
                }
            }
            _ => {}
        }
        off += 1;
    }
}

fn scan_after_close(p: &Parser<'_>, close_off: usize) -> TermInfo {
    let rparen_range = Some(p.nth_range(close_off));
    let term_off = close_off + 1;
    match p.nth(term_off) {
        L_BRACE => body_term_info(p, term_off, TermKind::Body, rparen_range),
        THROWS_KW => {
            let mut off = term_off + 1;
            let mut depth_paren = 0i32;
            let mut depth_brack = 0i32;
            let terminator = loop {
                match p.nth(off) {
                    EOF => break EOF,
                    L_PAREN => depth_paren += 1,
                    R_PAREN => depth_paren -= 1,
                    L_BRACK => depth_brack += 1,
                    R_BRACK => depth_brack -= 1,
                    k @ (L_BRACE | SEMICOLON | R_BRACE) if depth_paren == 0 && depth_brack == 0 => {
                        break k;
                    }
                    _ => {}
                }
                off += 1;
            };
            match terminator {
                L_BRACE => body_term_info(p, off, TermKind::ThrowsBody, rparen_range),
                SEMICOLON => {
                    let following_off = off + 1;
                    TermInfo {
                        kind: TermKind::ThrowsSemi,
                        rparen_range,
                        body_open_range: None,
                        body_close_range: None,
                        semi_range: Some(p.nth_range(off)),
                        following_exists: p.nth(following_off) != EOF
                            && p.nth(following_off) != R_BRACE,
                        following_method_like: p.nth(following_off) != R_BRACE
                            && p.nth(following_off) != EOF
                            && following_is_method_like(p, following_off),
                    }
                }
                _ => TermInfo::other(rparen_range),
            }
        }
        SEMICOLON => {
            let following_off = term_off + 1;
            TermInfo {
                kind: TermKind::Semi,
                rparen_range,
                body_open_range: None,
                body_close_range: None,
                semi_range: Some(p.nth_range(term_off)),
                following_exists: p.nth(following_off) != EOF && p.nth(following_off) != R_BRACE,
                following_method_like: p.nth(following_off) != R_BRACE
                    && p.nth(following_off) != EOF
                    && following_is_method_like(p, following_off),
            }
        }
        R_BRACE | EOF => TermInfo {
            kind: TermKind::ClassClose,
            rparen_range,
            body_open_range: None,
            body_close_range: None,
            semi_range: None,
            following_exists: false,
            following_method_like: false,
        },
        _ => TermInfo::other(rparen_range),
    }
}

fn scan_enclosing_close(p: &Parser<'_>) -> Option<merapi_span::TextRange> {
    let mut depth = 1i32;
    let mut off = 0usize;
    loop {
        match p.nth(off) {
            EOF => return None,
            L_BRACE => depth += 1,
            R_BRACE => {
                depth -= 1;
                if depth == 0 {
                    return Some(p.nth_range(off));
                }
            }
            _ => {}
        }
        off += 1;
    }
}

struct EqScan {
    sync_off: usize,
    sync: SyntaxKind,
    has_paren: bool,
    has_brack: bool,
    has_brace: bool,
}

fn scan_eq_init(p: &Parser<'_>, start_off: usize) -> EqScan {
    let mut depth_paren = 0i32;
    let mut depth_brack = 0i32;
    let mut depth_brace = 0i32;
    let mut has_paren = false;
    let mut has_brack = false;
    let mut has_brace = false;
    let mut off = start_off + 1;
    loop {
        let kind = p.nth(off);
        match kind {
            EOF => {
                return EqScan {
                    sync_off: off - start_off,
                    sync: EOF,
                    has_paren,
                    has_brack,
                    has_brace,
                };
            }
            L_PAREN => {
                depth_paren += 1;
                has_paren = true;
            }
            R_PAREN => {
                if depth_paren == 0 && depth_brack == 0 && depth_brace == 0 {
                    return EqScan {
                        sync_off: off - start_off,
                        sync: kind,
                        has_paren,
                        has_brack,
                        has_brace,
                    };
                }
                depth_paren -= 1;
            }
            L_BRACK => {
                depth_brack += 1;
                has_brack = true;
            }
            R_BRACK => depth_brack -= 1,
            L_BRACE => {
                depth_brace += 1;
                has_brace = true;
            }
            R_BRACE => {
                if depth_paren == 0 && depth_brack == 0 && depth_brace == 0 {
                    return EqScan {
                        sync_off: off - start_off,
                        sync: kind,
                        has_paren,
                        has_brack,
                        has_brace,
                    };
                }
                depth_brace -= 1;
            }
            COMMA | SEMICOLON if depth_paren == 0 && depth_brack == 0 && depth_brace == 0 => {
                return EqScan {
                    sync_off: off - start_off,
                    sync: kind,
                    has_paren,
                    has_brack,
                    has_brace,
                };
            }
            _ => {}
        }
        off += 1;
    }
}

struct NextParamInfo {
    named: bool,
    follow_off: usize,
    follow_kind: SyntaxKind,
}

fn scan_next_param(p: &Parser<'_>, type_off: usize) -> Option<NextParamInfo> {
    let after = if p.nth_at(type_off, VOID_KW) {
        type_off + 1
    } else {
        scan_type(p, type_off)?
    };
    let mut follow_off = after;
    if p.nth_at(follow_off, ELLIPSIS) {
        follow_off += 1;
    }
    let follow_kind = p.nth(follow_off);
    Some(NextParamInfo {
        named: matches!(
            follow_kind,
            IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW | THIS_KW
        ),
        follow_off,
        follow_kind,
    })
}

fn body_insert_name(kind: BodyKind) -> Option<&'static str> {
    match kind {
        BodyKind::Class | BodyKind::Record => Some("ClassBody"),
        BodyKind::Interface => Some("InterfaceBody"),
        BodyKind::Enum => Some("EnumBody"),
        BodyKind::Annotation => Some("AnnotationTypeBody"),
        BodyKind::TopLevel => None,
    }
}

pub(super) fn push_insert_to_complete(
    p: &mut Parser<'_>,
    range: merapi_span::TextRange,
    arg0: &str,
    arg1: &str,
) {
    p.push_error_force_args(
        range,
        messages::INSERT_TO_COMPLETE,
        vec![arg0.to_string(), arg1.to_string()],
    );
}

pub(super) fn push_delete_token(p: &mut Parser<'_>, range: merapi_span::TextRange, text: &str) {
    p.push_error_force_args(
        range,
        messages::DELETE_THIS_TOKEN,
        vec![format!("`{text}`"), text.to_string()],
    );
}

pub(super) fn push_expected_on(
    p: &mut Parser<'_>,
    range: merapi_span::TextRange,
    text: &str,
    expected: &str,
) {
    p.push_error_force_args(
        range,
        messages::EXPECTED,
        vec![
            expected.to_string(),
            format!("`{text}`"),
            text.to_string(),
            expected.to_string(),
        ],
    );
}

fn push_expected_after(
    p: &mut Parser<'_>,
    range: merapi_span::TextRange,
    text: &str,
    expected: &str,
) {
    p.push_error_force_args(
        range,
        messages::EXPECTED_AFTER_THIS_TOKEN,
        vec![text.to_string(), expected.to_string()],
    );
}

pub(super) fn push_invalid_token(
    p: &mut Parser<'_>,
    range: merapi_span::TextRange,
    text: &str,
    invalid: &str,
) {
    p.push_error_force_args(
        range,
        messages::INVALID_TOKEN,
        vec![text.to_string(), invalid.to_string()],
    );
}

fn push_insert_id(p: &mut Parser<'_>, range: merapi_span::TextRange, target: &str) {
    push_insert_to_complete(p, range, "... VariableDeclaratorId", target);
}

fn insert_id_target(first: bool, follow_comma: bool, record: bool) -> &'static str {
    if record {
        if first && !follow_comma {
            "RecordComponentsopt"
        } else if first {
            "SingleVariableDeclaratorList"
        } else {
            "SingleVariableDeclarator"
        }
    } else if first && !follow_comma {
        "FormalParameterList"
    } else if first {
        "SingleVariableDeclaratorList"
    } else {
        "SingleVariableDeclarator"
    }
}

fn decl_paren_semi_names(ctx: ParamCtx) -> (&'static str, &'static str) {
    if ctx == ParamCtx::Constructor {
        ("ConstructorDeclaration", "ConstructorDeclaration")
    } else {
        ("MethodDeclaration", "MethodDeclaration")
    }
}

fn formal_parameter(
    p: &mut Parser<'_>,
    ctx: ParamCtx,
    first: bool,
    site: ParamSite,
) -> (
    Option<merapi_span::TextRange>,
    LambdaParamKind,
    Option<merapi_span::TextRange>,
    UnnamedOutcome,
) {
    let node = if ctx == ParamCtx::Record {
        RECORD_COMPONENT
    } else {
        PARAMETER
    };
    let m = p.start();
    let mods_range = p.current_range();
    let mods_first_range = if p.at(AT) && matches!(p.nth(1), IDENT | UNDERSCORE) {
        p.nth_range(1)
    } else {
        mods_range
    };
    let mods = modifiers(p);
    let has_mods = mods.is_some();
    p.suspect_ecj(
        ctx == ParamCtx::Lambda
            && mods
                .as_ref()
                .is_some_and(|m| m.flags & modifier_flag(DEFAULT_KW) != 0),
    );
    if let Some(mods) = &mods
        && mods.flags & !modifier_flag(FINAL_KW) != 0
        && !p.ecj
        && ctx != ParamCtx::Record
    {
        misplaced_modifier(p, mods.flags);
    } else if !p.ecj && ctx != ParamCtx::Record && matches!(p.current(), ENUM_KW | INTERFACE_KW) {
        let word = p.nth_text(0).to_string();
        p.push_error_force_args(
            p.current_range(),
            messages::PATTERN_MOD_NOT_ALLOWED_HERE,
            vec![word],
        );
    }
    let component_mods = ctx == ParamCtx::Record && mods.is_some_and(|m| m.flags != 0);
    if ctx == ParamCtx::Lambda
        && !has_mods
        && !site.force_explicit
        && matches!(p.current(), IDENT | UNDERSCORE)
        && matches!(p.nth(1), COMMA | R_PAREN)
    {
        let implicit_range = p.current_range();
        p.bump_any();
        m.complete(p, PARAMETER);
        return (
            None,
            LambdaParamKind::Implicit,
            Some(implicit_range),
            UnnamedOutcome::default(),
        );
    }
    if p.ecj
        && ctx == ParamCtx::Lambda
        && site.elided_mods
        && has_mods
        && p.at(IDENT)
        && matches!(p.nth(1), COMMA | R_PAREN)
    {
        let range = p.current_range();
        let name = p.nth_text(0).to_string();
        p.push_error_force_args(
            range,
            messages::ILLEGAL_MODIFIERS_FOR_ELIDED_TYPE,
            vec![name],
        );
        p.bump_any();
        m.complete(p, node);
        return (
            None,
            LambdaParamKind::Implicit,
            Some(range),
            UnnamedOutcome::default(),
        );
    }
    let restricted = if ctx == ParamCtx::Lambda
        && !p.ecj
        && !matches!(p.nth(1), DOT | LT)
        && !(p.restricted_array_bracket && p.nth_at(1, AT))
    {
        restricted_type_name(p, 0)
    } else {
        None
    };
    let kind = if (p.at_ckw(VAR_KW) && !matches!(p.nth(1), DOT | LT)) || restricted.is_some() {
        LambdaParamKind::Var
    } else {
        LambdaParamKind::Explicit
    };
    let type_range_start = p.current_range().start();
    let type_start_pos = p.position();
    let scan_info = if p.ecj
        && matches!(
            ctx,
            ParamCtx::Method | ParamCtx::Constructor | ParamCtx::Record
        ) {
        scan_param_type(p)
    } else {
        None
    };
    let previous_var_type_allowed = p.var_type_allowed;
    p.var_type_allowed = ctx == ParamCtx::Lambda;
    let parsed_type = parse_type(p);
    p.var_type_allowed = previous_var_type_allowed;
    if parsed_type.is_none() && p.ecj {
        m.complete(p, node);
        return (None, kind, None, UnnamedOutcome::default());
    }
    let after_type_pos = p.position();
    let array = p.prev_kind() == R_BRACK;
    let mut varargs = None;
    if p.at(AT) {
        let n = skip_annotations(p, 0);
        if p.nth_at(n, ELLIPSIS) {
            type_annotations(p);
        }
    }
    if p.at(ELLIPSIS) {
        varargs = Some(p.current_range());
        p.bump(ELLIPSIS);
    }
    if let Some((name, release)) = restricted
        && (array || varargs.is_some())
        && matches!(p.current(), IDENT | UNDERSCORE)
    {
        let range = p.current_range();
        p.lambda_array_params.push((name, release, range));
    }
    if p.ecj
        && matches!(
            ctx,
            ParamCtx::Method | ParamCtx::Constructor | ParamCtx::Record
        )
        && p.at(EXTENDS_KW)
    {
        let range = p.current_range();
        p.push_error_force_args(
            range,
            messages::DELETE_THIS_TOKEN,
            vec!["extends".into(), "extends".into()],
        );
        let e = p.start();
        p.bump(EXTENDS_KW);
        e.complete(p, ERROR);
        if let Some(class_brace) = p.ecj_class_brace {
            p.push_error_force_args(
                class_brace,
                messages::INSERT_TO_COMPLETE,
                vec!["}".into(), "ClassBody".into()],
            );
        }
        if let Some(close) = scan_enclosing_close(p) {
            p.push_error_force_args(
                close,
                messages::DELETE_THIS_TOKEN,
                vec!["}".into(), "}".into()],
            );
        }
    }
    let allow_this = matches!(ctx, ParamCtx::Method | ParamCtx::Constructor) && first;
    if allow_this && p.at(THIS_KW) {
        p.bump(THIS_KW);
        receiver_checks(p, varargs);
        m.complete(p, RECEIVER_PARAMETER);
        return (varargs, kind, None, UnnamedOutcome::default());
    }
    if ctx != ParamCtx::Record && p.at(IDENT) && p.nth_at(1, DOT) {
        let q = p.start();
        p.bump(IDENT);
        let mut ends_with_this = false;
        while p.at(DOT) {
            p.bump(DOT);
            if p.at(THIS_KW) && allow_this {
                p.bump(THIS_KW);
                ends_with_this = true;
                break;
            }
            if !ident_or_error(p) {
                break;
            }
        }
        q.complete(p, NAME);
        if allow_this {
            receiver_checks(p, varargs);
            if !ends_with_this {
                let range = p.current_range();
                p.push_error_force(range, messages::WRONG_RECEIVER);
            }
        }
        m.complete(
            p,
            if matches!(ctx, ParamCtx::Method | ParamCtx::Constructor) {
                RECEIVER_PARAMETER
            } else {
                PARAMETER
            },
        );
        return (varargs, kind, None, UnnamedOutcome::default());
    }
    let name_range = p.current_range();
    let ident_like = matches!(
        p.current(),
        IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW | THIS_KW
    );
    let valid_scan = scan_info.filter(|s| !s.has_at && type_start_pos + s.after == after_type_pos);
    if p.ecj
        && matches!(
            ctx,
            ParamCtx::Method | ParamCtx::Constructor | ParamCtx::Record
        )
        && !ident_like
    {
        let mut outcome = unnamed_param_recovery(
            p,
            UnnamedParams {
                ctx,
                first,
                site,
                scan: valid_scan,
                has_mods,
                varargs,
                type_range_start,
                mods_first_range,
            },
        );
        if let Some(outcome) = outcome.as_mut() {
            outcome.unnamed_recovered = true;
        }
        if let Some(outcome) = outcome {
            declarator_dims(p);
            m.complete(p, node);
            let named = if ident_like { Some(name_range) } else { None };
            return (varargs.map(|_| name_range), kind, named, outcome);
        }
    }
    if component_mods {
        let name = p.nth_text(0).to_string();
        let range = match p.ecj && ident_like {
            true => p.current_range(),
            false => mods_range,
        };
        p.push_error_force_args(
            range,
            messages::RECORD_CANT_DECLARE_FIELD_MODIFIERS,
            vec![name],
        );
    }
    if p.ecj
        && matches!(
            ctx,
            ParamCtx::Method | ParamCtx::Constructor | ParamCtx::Record
        )
        && (p.at(L_BRACE) || p.at(SEMICOLON))
        && !ident_like
    {
        let ty_range = merapi_span::TextRange::new(type_range_start, p.prev_end());
        p.push_error_force(
            ty_range,
            messages::INSERT_VAR_DECL_ID_TO_COMPLETE_SINGLE_VAR_DECLARATOR,
        );
    } else if ctx == ParamCtx::Lambda
        && site.decl_fallback
        && !site.decl_fallback_comma
        && !ident_like
    {
        if let Some(range) = varargs {
            push_expected_after(p, range, "...", "VariableDeclaratorId");
        } else {
            push_insert_id(
                p,
                p.prev_range(),
                insert_id_target(first, p.at(COMMA), false),
            );
        }
    } else if ctx == ParamCtx::Lambda && site.unnamed_lambda && !ident_like {
    } else {
        ident_or_error(p);
        while !p.ecj && p.eat(DOT) {
            ident_or_error(p);
        }
    }
    if !p.ecj && ctx == ParamCtx::Record && p.at(L_BRACK) {
        p.error_here(messages::RECORD_COMPONENT_AND_OLD_ARRAY_SYNTAX);
    }
    let before_dims = p.position();
    variable_dims(p);
    if let Some((name, release)) = restricted
        && p.position() != before_dims
        && !array
        && varargs.is_none()
        && ident_like
    {
        p.lambda_array_params.push((name, release, name_range));
    }
    m.complete(p, node);
    let named = if ident_like { Some(name_range) } else { None };
    (
        varargs.map(|_| name_range),
        kind,
        named,
        UnnamedOutcome::default(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MainKind {
    InsertId,
    DeleteTokens,
    ExpectedInsteadTokens,
    InvalidToken,
    DeleteToken,
    ExpectedAfterThis,
}

struct MainError {
    kind: MainKind,
    range: merapi_span::TextRange,
    arg: String,
}

fn emit_main(p: &mut Parser<'_>, main: &MainError, last_type_range: merapi_span::TextRange) {
    match main.kind {
        MainKind::InsertId => push_insert_id(p, last_type_range, &main.arg),
        MainKind::DeleteTokens => p.push_error_force(main.range, messages::DELETE_TOKENS),
        MainKind::ExpectedInsteadTokens => p.push_error_force_args(
            main.range,
            messages::EXPECTED_INSTEAD_TOKENS,
            vec![main.arg.clone()],
        ),
        MainKind::InvalidToken => {
            let text = main.arg.clone();
            push_invalid_token(p, main.range, &text, "VariableDeclaratorId");
        }
        MainKind::DeleteToken => {
            let text = main.arg.clone();
            push_delete_token(p, main.range, &text);
        }
        MainKind::ExpectedAfterThis => {
            push_expected_after(p, main.range, &main.arg, "VariableDeclaratorId");
        }
    }
}

struct UnnamedParams {
    ctx: ParamCtx,
    first: bool,
    site: ParamSite,
    scan: Option<TypeScanInfo>,
    has_mods: bool,
    varargs: Option<merapi_span::TextRange>,
    type_range_start: merapi_span::TextSize,
    mods_first_range: merapi_span::TextRange,
}

fn unnamed_param_recovery(p: &mut Parser<'_>, params: UnnamedParams) -> Option<UnnamedOutcome> {
    let UnnamedParams {
        ctx,
        first,
        site,
        scan,
        has_mods,
        varargs,
        type_range_start,
        mods_first_range,
    } = params;
    let follow = p.current();
    if site.suppress_next {
        match follow {
            EQ => {
                let eq_scan = scan_eq_init(p, 0);
                for _ in 0..eq_scan.sync_off {
                    p.bump_any();
                }
            }
            SEMICOLON if p.nth_at(1, R_PAREN) => {
                p.bump_any();
            }
            COMMA if p.nth_at(1, R_PAREN) => {
                p.bump_any();
            }
            _ => {}
        }
        let comma_terminated = follow == COMMA && !p.nth_at(1, R_PAREN);
        return Some(UnnamedOutcome {
            comma_terminated_unnamed: comma_terminated,
            ..UnnamedOutcome::default()
        });
    }
    let scan = scan?;
    let is_record = ctx == ParamCtx::Record;
    let is_ctor = ctx == ParamCtx::Constructor;
    let last_type_range = scan.last_range;
    if follow == SEMICOLON && p.nth_at(1, R_BRACE) {
        let (paren_name, semi_name) = decl_paren_semi_names(ctx);
        if is_record {
            push_insert_to_complete(p, site.l_paren_range, ")", "RecordHeader");
            push_insert_to_complete(p, site.l_paren_range, "ClassBody", "CompilationUnit");
        } else {
            if matches!(
                site.body_kind,
                BodyKind::Class | BodyKind::Record | BodyKind::Enum
            ) && !site.anonymous_body
                && let Some(prev) = site.member_prev
            {
                push_insert_to_complete(p, prev, "}", body_insert_name(site.body_kind).unwrap());
            }
            push_insert_to_complete(p, site.l_paren_range, ")", paren_name);
            push_insert_to_complete(p, site.l_paren_range, ";", semi_name);
        }
        p.bump_any();
        return Some(UnnamedOutcome {
            abandon: true,
            paren_inserted: true,
            unnamed_recovered: true,
            ..UnnamedOutcome::default()
        });
    }
    if follow == SEMICOLON && p.nth_at(1, EOF) {
        if is_record {
            push_insert_id(p, last_type_range, insert_id_target(first, false, true));
            push_insert_to_complete(p, last_type_range, ")", "RecordHeader");
            push_insert_to_complete(p, last_type_range, "ClassBody", "CompilationUnit");
        } else {
            if !site.anonymous_body
                && let (Some(name), Some(prev)) =
                    (body_insert_name(site.body_kind), site.member_prev)
            {
                push_insert_to_complete(p, prev, "}", name);
            }
            push_insert_id(p, last_type_range, insert_id_target(first, false, false));
            let (paren_name, _) = decl_paren_semi_names(ctx);
            push_insert_to_complete(p, last_type_range, ")", paren_name);
        }
        p.bump_any();
        p.note_error(p.current_range());
        return Some(UnnamedOutcome {
            abandon: !is_record,
            paren_inserted: true,
            unnamed_recovered: true,
            ..UnnamedOutcome::default()
        });
    }
    if follow == COMMA && p.nth_at(1, EOF) {
        let (paren_name, semi_name) = decl_paren_semi_names(ctx);
        if is_record {
            push_insert_to_complete(p, site.l_paren_range, ")", "RecordHeader");
            push_insert_to_complete(p, site.l_paren_range, "ClassBody", "CompilationUnit");
        } else {
            if matches!(
                site.body_kind,
                BodyKind::Class | BodyKind::Record | BodyKind::Enum
            ) && !site.anonymous_body
                && let Some(prev) = site.member_prev
            {
                push_insert_to_complete(p, prev, "}", body_insert_name(site.body_kind).unwrap());
            }
            push_insert_to_complete(p, site.l_paren_range, ")", paren_name);
            push_insert_to_complete(p, site.l_paren_range, ";", semi_name);
        }
        p.note_error(p.nth_range(1));
        return Some(UnnamedOutcome {
            abandon: !is_record,
            paren_inserted: true,
            unnamed_recovered: true,
            ..UnnamedOutcome::default()
        });
    }
    if !matches!(follow, R_PAREN | COMMA | EQ | EOF)
        && !(follow == SEMICOLON && p.nth_at(1, R_PAREN))
    {
        return None;
    }
    if follow == EOF {
        if is_record {
            push_insert_id(p, last_type_range, insert_id_target(first, false, true));
            push_insert_to_complete(p, last_type_range, ")", "RecordHeader");
            push_insert_to_complete(p, last_type_range, "ClassBody", "CompilationUnit");
        } else {
            if is_ctor
                && !first
                && scan.shape == ParamShape::Primitive
                && let Some(comma_range) = site.comma_range
            {
                p.push_error_force(
                    merapi_span::TextRange::new(comma_range.start(), last_type_range.end()),
                    messages::DELETE_TOKENS,
                );
            }
            if !site.anonymous_body
                && let (Some(name), Some(prev)) =
                    (body_insert_name(site.body_kind), site.member_prev)
            {
                push_insert_to_complete(p, prev, "}", name);
            }
            push_insert_id(p, last_type_range, insert_id_target(first, false, false));
            let (paren_name, semi_name) = decl_paren_semi_names(ctx);
            push_insert_to_complete(p, last_type_range, ")", paren_name);
            push_insert_to_complete(p, last_type_range, ";", semi_name);
            if is_ctor && first && scan.shape == ParamShape::Primitive {
                push_insert_to_complete(
                    p,
                    last_type_range,
                    "VariableDeclarators",
                    "LocalVariableDeclaration",
                );
                push_insert_to_complete(p, last_type_range, ";", "BlockStatements");
            }
        }
        p.note_error(p.current_range());
        return Some(UnnamedOutcome {
            abandon: !is_record,
            paren_inserted: true,
            ..UnnamedOutcome::default()
        });
    }
    let enclosing_close = if is_record {
        None
    } else {
        scan_enclosing_close(p)
    };
    let mut main: Option<MainError> = None;
    let term: Option<TermInfo>;
    let consume: usize;
    let mut suppress_next = false;
    let mut comma_terminated = false;
    let mut repair3_eq = false;
    let mut repair3_no_paren = false;
    let mut eq_sync_comma_range: Option<merapi_span::TextRange> = None;
    if follow == EQ {
        let eq_range = p.current_range();
        let eq_scan = scan_eq_init(p, 0);
        let next = p.nth(1);
        if next == R_PAREN || next == COMMA {
            main = Some(MainError {
                kind: MainKind::InvalidToken,
                range: eq_range,
                arg: "=".to_string(),
            });
            let close_off = if next == R_PAREN {
                1
            } else {
                scan_param_close(p)?
            };
            term = Some(scan_after_close(p, close_off));
            if term.as_ref().unwrap().kind == TermKind::Other {
                return None;
            }
            consume = 1;
        } else if next == SEMICOLON {
            if !p.nth_at(2, R_PAREN) {
                return None;
            }
            let semi_range = p.nth_range(1);
            main = Some(MainError {
                kind: MainKind::DeleteTokens,
                range: merapi_span::TextRange::new(type_range_start, semi_range.end()),
                arg: String::new(),
            });
            term = Some(scan_after_close(p, 2));
            if term.as_ref().unwrap().kind == TermKind::Other {
                return None;
            }
            consume = 2;
        } else if next == EOF {
            return None;
        } else {
            if eq_scan.sync_off <= 1 {
                return None;
            }
            let plain = !has_mods && !scan.has_lbrack && varargs.is_none();
            if plain {
                if eq_scan.has_paren || eq_scan.has_brace || eq_scan.has_brack {
                    return None;
                }
            } else if eq_scan.has_paren {
                return None;
            }
            let init_end = p.nth_range(eq_scan.sync_off - 1).end();
            if eq_scan.sync == SEMICOLON || eq_scan.sync == EOF {
                repair3_eq = true;
                repair3_no_paren = true;
                term = Some(TermInfo::other(None));
                consume = eq_scan.sync_off;
            } else if eq_scan.sync == R_PAREN || eq_scan.sync == COMMA {
                if eq_scan.sync == COMMA {
                    eq_sync_comma_range = Some(p.nth_range(eq_scan.sync_off));
                }
                let close_off = if eq_scan.sync == R_PAREN {
                    eq_scan.sync_off
                } else {
                    scan_param_close(p)?
                };
                let scanned_term = scan_after_close(p, close_off);
                if scanned_term.kind == TermKind::Other {
                    return None;
                }
                if scanned_term.kind == TermKind::Semi || scanned_term.kind == TermKind::ClassClose
                {
                    repair3_eq = true;
                    term = Some(scanned_term);
                    consume = eq_scan.sync_off;
                } else {
                    term = Some(scanned_term);
                    consume = eq_scan.sync_off;
                    if plain {
                        if eq_scan.sync == COMMA {
                            let mut special = false;
                            if !is_ctor
                                && let Some(next_info) = scan_next_param(p, eq_scan.sync_off + 1)
                                && !next_info.named
                                && matches!(next_info.follow_kind, R_PAREN | EQ)
                            {
                                let span = if next_info.follow_kind == EQ {
                                    let next_scan = scan_eq_init(p, next_info.follow_off);
                                    if next_scan.sync_off <= 1 {
                                        return None;
                                    }
                                    let next_end = p
                                        .nth_range(next_info.follow_off + next_scan.sync_off - 1)
                                        .end();
                                    merapi_span::TextRange::new(type_range_start, next_end)
                                } else {
                                    merapi_span::TextRange::new(
                                        eq_range.start(),
                                        p.nth_range(eq_scan.sync_off).end(),
                                    )
                                };
                                main = Some(MainError {
                                    kind: MainKind::DeleteTokens,
                                    range: span,
                                    arg: String::new(),
                                });
                                suppress_next = true;
                                special = true;
                            }
                            if !special {
                                main = Some(MainError {
                                    kind: MainKind::ExpectedInsteadTokens,
                                    range: merapi_span::TextRange::new(type_range_start, init_end),
                                    arg: if first {
                                        "SingleVariableDeclaratorList".to_string()
                                    } else {
                                        "SingleVariableDeclarator".to_string()
                                    },
                                });
                                comma_terminated = true;
                            }
                        } else if first {
                            main = Some(MainError {
                                kind: MainKind::DeleteTokens,
                                range: merapi_span::TextRange::new(type_range_start, init_end),
                                arg: String::new(),
                            });
                        } else {
                            main = Some(MainError {
                                kind: MainKind::ExpectedInsteadTokens,
                                range: merapi_span::TextRange::new(type_range_start, init_end),
                                arg: "SingleVariableDeclarator".to_string(),
                            });
                        }
                    } else if varargs.is_some() {
                        main = Some(MainError {
                            kind: MainKind::ExpectedInsteadTokens,
                            range: merapi_span::TextRange::new(eq_range.start(), init_end),
                            arg: "VariableDeclaratorId".to_string(),
                        });
                        if eq_scan.sync == COMMA {
                            comma_terminated = true;
                        }
                    } else {
                        main = Some(MainError {
                            kind: MainKind::InsertId,
                            range: last_type_range,
                            arg: insert_id_target(first, eq_scan.sync == COMMA, is_record)
                                .to_string(),
                        });
                        if eq_scan.sync == COMMA {
                            comma_terminated = true;
                        }
                    }
                }
            } else {
                return None;
            }
        }
    } else if follow == SEMICOLON {
        main = Some(MainError {
            kind: MainKind::InvalidToken,
            range: p.current_range(),
            arg: ";".to_string(),
        });
        term = Some(scan_after_close(p, 1));
        if term.as_ref().unwrap().kind == TermKind::Other {
            return None;
        }
        consume = 1;
    } else if follow == COMMA {
        if p.nth_at(1, R_PAREN) {
            main = Some(MainError {
                kind: MainKind::InvalidToken,
                range: p.current_range(),
                arg: ",".to_string(),
            });
            term = Some(scan_after_close(p, 1));
            if term.as_ref().unwrap().kind == TermKind::Other {
                return None;
            }
            consume = 1;
        } else {
            let mut special = false;
            if !is_ctor
                && let Some(next_info) = scan_next_param(p, 1)
                && !next_info.named
            {
                main = Some(MainError {
                    kind: MainKind::DeleteToken,
                    range: p.current_range(),
                    arg: ",".to_string(),
                });
                suppress_next = true;
                special = true;
            }
            if !special {
                if let Some(range) = varargs {
                    main = Some(MainError {
                        kind: MainKind::ExpectedAfterThis,
                        range,
                        arg: "...".to_string(),
                    });
                } else {
                    main = Some(MainError {
                        kind: MainKind::InsertId,
                        range: last_type_range,
                        arg: insert_id_target(first, true, is_record).to_string(),
                    });
                }
                comma_terminated = true;
            }
            term = Some(scan_after_close(p, scan_param_close(p)?));
            if term.as_ref().unwrap().kind == TermKind::Other {
                return None;
            }
            consume = 0;
        }
    } else {
        if let Some(range) = varargs {
            main = Some(MainError {
                kind: MainKind::ExpectedAfterThis,
                range,
                arg: "...".to_string(),
            });
        } else {
            main = Some(MainError {
                kind: MainKind::InsertId,
                range: last_type_range,
                arg: insert_id_target(first, false, is_record).to_string(),
            });
        }
        term = Some(scan_after_close(p, 0));
        if term.as_ref().unwrap().kind == TermKind::Other {
            return None;
        }
        consume = 0;
    }
    let term = term?;
    let (paren_name, semi_name) = decl_paren_semi_names(ctx);
    let shape_x = |scan: &TypeScanInfo| -> (merapi_span::TextRange, u8) {
        if has_mods {
            (mods_first_range, 3)
        } else if varargs.is_some() {
            (scan.last_range, 4)
        } else if scan.shape == ParamShape::ArrayType {
            (scan.first_bracket.unwrap_or(scan.last_range), 2)
        } else if scan.shape == ParamShape::GenericRef {
            (scan.generic_last_arg.unwrap_or(scan.last_range), 1)
        } else if scan.shape == ParamShape::QualifiedRef {
            (scan.last_dot.unwrap_or(scan.last_range), 5)
        } else {
            (site.l_paren_range, 0)
        }
    };
    let mut outcome = UnnamedOutcome {
        suppress_next,
        comma_terminated_unnamed: comma_terminated && !suppress_next,
        ..UnnamedOutcome::default()
    };
    if is_record {
        let no_body = matches!(term.kind, TermKind::Semi | TermKind::ClassClose) || repair3_eq;
        if no_body {
            if follow == EQ {
                let (x_range, shape_code) = shape_x(&scan);
                match shape_code {
                    1 => {
                        push_insert_to_complete(p, x_range, ">", "ReferenceType1");
                        push_insert_id(p, x_range, "SingleVariableDeclarator");
                    }
                    2 => {
                        push_delete_token(p, x_range, "[");
                        push_insert_id(p, x_range, "SingleVariableDeclarator");
                    }
                    3 => {
                        push_insert_to_complete(
                            p,
                            x_range,
                            "Type VariableDeclaratorId",
                            "SingleVariableDeclarator",
                        );
                    }
                    4 => {
                        push_insert_id(p, x_range, "SingleVariableDeclarator");
                    }
                    5 => {
                        push_delete_token(p, x_range, ".");
                        push_insert_id(p, x_range, "SingleVariableDeclarator");
                    }
                    _ => {}
                }
                push_insert_to_complete(p, x_range, ")", "RecordHeader");
                push_insert_to_complete(p, x_range, "ClassBody", "CompilationUnit");
            } else {
                push_insert_to_complete(p, site.l_paren_range, ")", "RecordHeader");
                push_insert_to_complete(p, site.l_paren_range, "ClassBody", "CompilationUnit");
            }
            outcome.abandon = true;
            if repair3_no_paren {
                outcome.paren_inserted = true;
            }
        } else if let Some(main_error) = &main {
            emit_main(p, main_error, last_type_range);
        }
        for _ in 0..consume {
            p.bump_any();
        }
        return Some(outcome);
    }
    if repair3_eq {
        let enclosing = match site.body_kind {
            BodyKind::Class | BodyKind::Record | BodyKind::Enum => {
                !term.following_method_like && !site.anonymous_body
            }
            _ => false,
        };
        if enclosing && let Some(prev) = site.member_prev {
            push_insert_to_complete(p, prev, "}", body_insert_name(site.body_kind).unwrap());
        }
        let (x_range, shape_code) = shape_x(&scan);
        match shape_code {
            1 => {
                push_insert_to_complete(p, x_range, ">", "ReferenceType1");
                push_insert_id(p, x_range, "SingleVariableDeclarator");
            }
            2 => {
                push_delete_token(p, x_range, "[");
                push_insert_id(p, x_range, "SingleVariableDeclarator");
            }
            3 => {
                push_insert_to_complete(
                    p,
                    x_range,
                    "Type VariableDeclaratorId",
                    "SingleVariableDeclarator",
                );
            }
            4 => {
                push_insert_id(p, x_range, "SingleVariableDeclarator");
            }
            5 => {
                push_delete_token(p, x_range, ".");
                push_insert_id(p, x_range, "SingleVariableDeclarator");
            }
            _ => {}
        }
        push_insert_to_complete(p, x_range, ")", paren_name);
        push_insert_to_complete(p, x_range, ";", semi_name);
        if is_ctor {
            match shape_code {
                1 => {
                    if let Some(gt_range) = scan.gt_range {
                        push_expected_after(p, gt_range, ">", "VariableDeclaratorId");
                    }
                }
                2 | 0 if scan.shape == ParamShape::Primitive || shape_code == 2 => {
                    if scan.shape == ParamShape::Primitive || shape_code == 2 {
                        push_insert_to_complete(p, last_type_range, ". class", "Expression");
                    }
                }
                3 => {
                    push_expected_after(
                        p,
                        last_type_range,
                        &scan.last_text,
                        "VariableDeclaratorId",
                    );
                }
                4 => {
                    if let Some(range) = varargs {
                        push_invalid_token(p, range, "...", "VariableDeclaratorId");
                    }
                }
                _ => {}
            }
            if let Some(rparen_range) = term.rparen_range {
                if repair3_no_paren {
                } else if term.kind == TermKind::Semi {
                    push_delete_token(p, rparen_range, ")");
                } else if term.kind == TermKind::ClassClose && (shape_code == 0 || shape_code == 2)
                {
                    push_expected_on(p, rparen_range, ")", ";");
                }
            }
        }
        for _ in 0..consume {
            p.bump_any();
        }
        outcome.abandon = true;
        if repair3_no_paren {
            outcome.paren_inserted = true;
        }
        return Some(outcome);
    }
    if term.kind == TermKind::ClassClose {
        if matches!(
            site.body_kind,
            BodyKind::Class | BodyKind::Record | BodyKind::Enum
        ) && !site.anonymous_body
            && let Some(prev) = site.member_prev
        {
            push_insert_to_complete(p, prev, "}", body_insert_name(site.body_kind).unwrap());
        }
        push_insert_to_complete(p, site.l_paren_range, ")", paren_name);
        push_insert_to_complete(p, site.l_paren_range, ";", semi_name);
        if is_ctor
            && follow == R_PAREN
            && scan.shape == ParamShape::Primitive
            && let Some(rparen_range) = term.rparen_range
        {
            push_delete_token(p, rparen_range, ")");
        }
        for _ in 0..consume {
            p.bump_any();
        }
        outcome.abandon = true;
        return Some(outcome);
    }
    let repair1 = term.kind == TermKind::ThrowsBody
        || ((term.kind == TermKind::Body || term.kind == TermKind::Semi)
            && term.following_exists
            && term.following_method_like)
        || (site.body_kind == BodyKind::Interface
            && term.kind == TermKind::Semi
            && follow == R_PAREN)
        || site.body_kind == BodyKind::TopLevel
        || site.anonymous_body
        || (is_ctor && site.body_kind == BodyKind::Enum);
    if let Some(main_error) = &main {
        if repair1 {
            emit_main(p, main_error, last_type_range);
            if is_ctor
                && term.kind == TermKind::Body
                && term.following_method_like
                && follow == R_PAREN
                && matches!(scan.shape, ParamShape::Primitive | ParamShape::SimpleRef)
                && let (Some(rparen_range), Some(body_open)) =
                    (term.rparen_range, term.body_open_range)
            {
                p.push_error_force(
                    merapi_span::TextRange::new(rparen_range.start(), body_open.end()),
                    messages::DELETE_TOKENS,
                );
            }
            if is_ctor && site.body_kind == BodyKind::Enum {
                outcome.abandon = true;
            }
        } else {
            if let (Some(name), Some(prev)) = (body_insert_name(site.body_kind), site.member_prev) {
                push_insert_to_complete(p, prev, "}", name);
            }
            emit_main(p, main_error, last_type_range);
            if is_ctor {
                ctor_repair2_extras(
                    p,
                    CtorExtras {
                        scan: &scan,
                        has_mods,
                        varargs,
                        first,
                        follow,
                        follow_range: p.current_range(),
                        main_kind: main_error.kind,
                        term: &term,
                        comma_range: site.comma_range,
                        type_range_start,
                        mods_first_range,
                        eq_sync_comma_range,
                    },
                );
            }
            let delete_range = if term.kind == TermKind::Body && term.following_exists {
                term.body_close_range.or(enclosing_close)
            } else {
                enclosing_close
            };
            if let Some(close_range) = delete_range {
                push_delete_token(p, close_range, "}");
            }
            outcome.abandon = true;
        }
    }
    for _ in 0..consume {
        p.bump_any();
    }
    Some(outcome)
}

struct CtorExtras<'a> {
    scan: &'a TypeScanInfo,
    has_mods: bool,
    varargs: Option<merapi_span::TextRange>,
    first: bool,
    follow: SyntaxKind,
    follow_range: merapi_span::TextRange,
    main_kind: MainKind,
    term: &'a TermInfo,
    comma_range: Option<merapi_span::TextRange>,
    type_range_start: merapi_span::TextSize,
    mods_first_range: merapi_span::TextRange,
    eq_sync_comma_range: Option<merapi_span::TextRange>,
}

fn ctor_repair2_extras(p: &mut Parser<'_>, extras: CtorExtras<'_>) {
    let CtorExtras {
        scan,
        has_mods,
        varargs,
        first,
        follow,
        follow_range,
        main_kind,
        term,
        comma_range,
        type_range_start,
        mods_first_range,
        eq_sync_comma_range,
    } = extras;
    let body_close_end = term.body_close_range.map(|r| r.end());
    let Some(rparen_range) = term.rparen_range else {
        return;
    };
    let mods_case = has_mods
        && varargs.is_none()
        && scan.shape != ParamShape::ArrayType
        && scan.shape != ParamShape::GenericRef;
    let delete_to_body_close = |p: &mut Parser<'_>, start: merapi_span::TextSize| {
        if let Some(end) = body_close_end {
            p.push_error_force(
                merapi_span::TextRange::new(start, end),
                messages::DELETE_TOKENS,
            );
        }
    };
    let var_decls_semi = |p: &mut Parser<'_>, range: merapi_span::TextRange, semi_target: &str| {
        push_insert_to_complete(p, range, "VariableDeclarators", "LocalVariableDeclaration");
        push_insert_to_complete(p, range, ";", semi_target);
    };
    if first {
        match follow {
            R_PAREN => {
                if let Some(range) = varargs {
                    if term.kind == TermKind::Body {
                        delete_to_body_close(p, range.start());
                    }
                } else if mods_case {
                    if term.kind == TermKind::Body {
                        push_insert_to_complete(
                            p,
                            mods_first_range,
                            "enum Identifier",
                            "EnumHeaderName",
                        );
                        push_insert_to_complete(p, mods_first_range, "EnumBody", "BlockStatements");
                    }
                } else {
                    match scan.shape {
                        ParamShape::Primitive => {
                            if term.kind == TermKind::Body {
                                if term.following_exists && !term.following_method_like {
                                    p.push_error_force(
                                        merapi_span::TextRange::new(
                                            type_range_start,
                                            rparen_range.end(),
                                        ),
                                        messages::DELETE_TOKENS,
                                    );
                                } else {
                                    delete_to_body_close(p, rparen_range.start());
                                }
                            } else if term.kind == TermKind::ThrowsSemi
                                && let Some(semi_range) = term.semi_range
                            {
                                p.push_error_force(
                                    merapi_span::TextRange::new(
                                        rparen_range.start(),
                                        semi_range.end(),
                                    ),
                                    messages::DELETE_TOKENS,
                                );
                            } else if term.kind == TermKind::Semi {
                                push_invalid_token(p, rparen_range, ")", "VariableDeclarator");
                            }
                        }
                        ParamShape::SimpleRef => {
                            if term.kind == TermKind::Body {
                                push_expected_on(p, rparen_range, ")", ":");
                            } else if term.kind == TermKind::Semi {
                                push_expected_after(p, scan.last_range, &scan.last_text, "(");
                            }
                        }
                        ParamShape::QualifiedRef => {
                            if term.kind == TermKind::Body
                                && let Some(dot_range) = scan.last_dot
                            {
                                push_delete_token(p, dot_range, ".");
                                var_decls_semi(p, dot_range, "BlockStatements");
                            }
                        }
                        ParamShape::GenericRef => {
                            if term.kind == TermKind::Body
                                && let Some(arg_range) = scan.generic_last_arg
                            {
                                push_insert_to_complete(p, arg_range, ">", "ReferenceType1");
                                var_decls_semi(p, arg_range, "BlockStatements");
                            }
                        }
                        ParamShape::ArrayType => {
                            if term.kind == TermKind::Body
                                && let Some(bracket_range) = scan.first_bracket
                            {
                                push_delete_token(p, bracket_range, "[");
                                var_decls_semi(p, bracket_range, "BlockStatements");
                            }
                        }
                        ParamShape::Other => {}
                    }
                }
            }
            COMMA => {
                if main_kind == MainKind::InvalidToken {
                    if scan.shape == ParamShape::Primitive && !has_mods && varargs.is_none() {
                        delete_to_body_close(p, follow_range.start());
                    }
                } else if let Some(range) = varargs {
                    delete_to_body_close(p, range.start());
                } else if mods_case {
                    push_insert_to_complete(
                        p,
                        mods_first_range,
                        "enum Identifier",
                        "EnumHeaderName",
                    );
                    push_insert_to_complete(p, mods_first_range, "EnumBody", "BlockStatements");
                } else {
                    match scan.shape {
                        ParamShape::Primitive | ParamShape::SimpleRef => {
                            delete_to_body_close(p, follow_range.start());
                        }
                        ParamShape::QualifiedRef => {
                            if let Some(dot_range) = scan.last_dot {
                                p.push_error_force(dot_range, messages::MISPLACED_CONSTRUCTS);
                            }
                            push_expected_on(p, follow_range, ",", ";");
                            push_expected_on(p, rparen_range, ")", ";");
                        }
                        ParamShape::GenericRef => {
                            p.push_error_force(
                                merapi_span::TextRange::new(type_range_start, follow_range.end()),
                                messages::MISPLACED_CONSTRUCTS,
                            );
                            if let Some(gt_range) = scan.gt_range {
                                push_delete_token(p, gt_range, ">");
                            }
                            push_expected_on(p, rparen_range, ")", ";");
                        }
                        ParamShape::ArrayType => {
                            if let Some(bracket_range) = scan.first_bracket {
                                push_delete_token(p, bracket_range, "[");
                                var_decls_semi(p, bracket_range, "BlockStatements");
                            }
                        }
                        ParamShape::Other => {}
                    }
                }
            }
            EQ => {
                if main_kind == MainKind::InvalidToken {
                    if !has_mods && varargs.is_none() && scan.shape == ParamShape::Primitive {
                        delete_to_body_close(p, follow_range.start());
                    } else if !has_mods && varargs.is_none() && scan.shape == ParamShape::SimpleRef
                    {
                        if let Some(body_open) = term.body_open_range {
                            p.push_error_force(
                                merapi_span::TextRange::new(follow_range.start(), body_open.end()),
                                messages::DELETE_TOKENS,
                            );
                        }
                        push_expected_on(p, rparen_range, ")", "{");
                        push_insert_to_complete(
                            p,
                            term.body_open_range.unwrap_or(rparen_range),
                            "AssignmentOperator Expression",
                            "Assignment",
                        );
                        push_insert_to_complete(
                            p,
                            term.body_open_range.unwrap_or(rparen_range),
                            ";",
                            "BlockStatements",
                        );
                    }
                } else if term.kind == TermKind::Body {
                    if let Some(sync_comma) = eq_sync_comma_range {
                        if let Some(range) = varargs {
                            push_invalid_token(p, range, "...", "VariableDeclaratorId");
                        } else if mods_case {
                            push_expected_after(
                                p,
                                scan.last_range,
                                &scan.last_text,
                                "VariableDeclaratorId",
                            );
                        } else {
                            match scan.shape {
                                ParamShape::Primitive => {
                                    push_expected_after(
                                        p,
                                        scan.last_range,
                                        &scan.last_text,
                                        "VariableDeclaratorId",
                                    );
                                }
                                ParamShape::GenericRef => {
                                    if let Some(gt_range) = scan.gt_range {
                                        push_expected_after(
                                            p,
                                            gt_range,
                                            ">",
                                            "VariableDeclaratorId",
                                        );
                                    }
                                }
                                ParamShape::ArrayType => {
                                    push_expected_after(
                                        p,
                                        scan.last_range,
                                        &scan.last_text,
                                        "VariableDeclaratorId",
                                    );
                                }
                                _ => {}
                            }
                        }
                        push_expected_on(p, sync_comma, ",", ";");
                        push_expected_on(p, rparen_range, ")", ";");
                    } else if let Some(range) = varargs {
                        push_invalid_token(p, range, "...", "VariableDeclaratorId");
                        push_expected_on(p, rparen_range, ")", ";");
                    } else if mods_case {
                        push_expected_after(
                            p,
                            scan.last_range,
                            &scan.last_text,
                            "VariableDeclaratorId",
                        );
                        push_expected_on(p, rparen_range, ")", ";");
                    } else {
                        match scan.shape {
                            ParamShape::Primitive => {
                                push_insert_to_complete(
                                    p,
                                    scan.last_range,
                                    ". class",
                                    "Expression",
                                );
                                push_expected_on(p, rparen_range, ")", ";");
                            }
                            ParamShape::SimpleRef | ParamShape::QualifiedRef => {
                                push_expected_on(p, rparen_range, ")", ";");
                            }
                            ParamShape::GenericRef => {
                                if let Some(gt_range) = scan.gt_range {
                                    push_expected_after(p, gt_range, ">", "VariableDeclaratorId");
                                }
                                push_expected_on(p, rparen_range, ")", ";");
                            }
                            ParamShape::ArrayType => {
                                push_insert_to_complete(
                                    p,
                                    scan.last_range,
                                    ". class",
                                    "Expression",
                                );
                                push_expected_on(p, rparen_range, ")", ";");
                            }
                            ParamShape::Other => {}
                        }
                    }
                }
            }
            SEMICOLON if scan.shape == ParamShape::Primitive && !has_mods && varargs.is_none() => {
                delete_to_body_close(p, follow_range.start());
            }
            _ => {}
        }
        return;
    }
    let Some(comma_range) = comma_range else {
        return;
    };
    match follow {
        R_PAREN => {
            if term.kind != TermKind::Body {
                return;
            }
            if mods_case {
                push_invalid_token(p, comma_range, ",", "BlockStatements");
                push_insert_to_complete(p, mods_first_range, "enum Identifier", "EnumHeaderName");
                push_insert_to_complete(p, mods_first_range, "EnumBody", "BlockStatement");
            } else if varargs.is_some() || scan.shape == ParamShape::Primitive {
                delete_to_body_close(p, comma_range.start());
            } else {
                match scan.shape {
                    ParamShape::SimpleRef => {
                        push_invalid_token(p, comma_range, ",", "(");
                        push_insert_to_complete(
                            p,
                            rparen_range,
                            "AssignmentOperator Expression",
                            "Assignment",
                        );
                        push_insert_to_complete(p, rparen_range, ";", "BlockStatements");
                    }
                    ParamShape::GenericRef => {
                        push_invalid_token(p, comma_range, ",", "BlockStatements");
                        if let Some(arg_range) = scan.generic_last_arg {
                            push_insert_to_complete(p, arg_range, ">", "ReferenceType1");
                            var_decls_semi(p, arg_range, "LocalVariableDeclarationStatement");
                        }
                    }
                    ParamShape::ArrayType => {
                        push_invalid_token(p, comma_range, ",", "BlockStatements");
                        if let Some(bracket_range) = scan.first_bracket {
                            push_delete_token(p, bracket_range, "[");
                            var_decls_semi(p, bracket_range, "LocalVariableDeclarationStatement");
                        }
                    }
                    _ => {}
                }
            }
        }
        COMMA => {
            if main_kind == MainKind::InvalidToken || term.kind != TermKind::Body {
                return;
            }
            if scan.shape == ParamShape::Primitive && !has_mods && varargs.is_none() {
                delete_to_body_close(p, comma_range.start());
            } else if mods_case {
                push_invalid_token(p, comma_range, ",", "BlockStatements");
                push_insert_to_complete(p, mods_first_range, "enum Identifier", "EnumHeaderName");
                push_insert_to_complete(p, mods_first_range, "EnumBody", "BlockStatement");
            } else if scan.shape == ParamShape::SimpleRef && !has_mods && varargs.is_none() {
                push_expected_on(p, comma_range, ",", "<");
                p.push_error_force(
                    merapi_span::TextRange::new(comma_range.start(), follow_range.end()),
                    messages::MISPLACED_CONSTRUCTS,
                );
                push_expected_on(p, rparen_range, ")", ";");
            }
        }
        EQ => {
            if term.kind != TermKind::Body || main_kind == MainKind::InvalidToken {
                return;
            }
            if varargs.is_some() {
                if eq_sync_comma_range.is_some() {
                    delete_to_body_close(p, comma_range.start());
                }
                return;
            }
            if mods_case {
                push_invalid_token(p, comma_range, ",", "BlockStatements");
                push_expected_after(p, scan.last_range, &scan.last_text, "VariableDeclaratorId");
                if let Some(sync_comma) = eq_sync_comma_range {
                    push_expected_on(p, sync_comma, ",", ";");
                }
                push_expected_on(p, rparen_range, ")", ";");
            } else {
                match scan.shape {
                    ParamShape::Primitive => {
                        if !has_mods {
                            delete_to_body_close(p, comma_range.start());
                        }
                    }
                    ParamShape::SimpleRef => {
                        if !has_mods {
                            if let Some(sync_comma) = eq_sync_comma_range {
                                push_expected_on(p, comma_range, ",", "byte");
                                push_expected_on(p, sync_comma, ",", ";");
                                push_expected_on(p, rparen_range, ")", ";");
                            } else {
                                push_invalid_token(p, comma_range, ",", "(");
                                push_insert_to_complete(
                                    p,
                                    rparen_range,
                                    "AssignmentOperator Expression",
                                    "Assignment",
                                );
                                push_insert_to_complete(p, rparen_range, ";", "BlockStatements");
                            }
                        }
                    }
                    ParamShape::QualifiedRef => {
                        if !has_mods {
                            if let Some(sync_comma) = eq_sync_comma_range {
                                push_invalid_token(p, comma_range, ",", "BlockStatements");
                                push_expected_on(p, sync_comma, ",", ";");
                                push_expected_on(p, rparen_range, ")", ";");
                            } else {
                                push_invalid_token(p, comma_range, ",", "(");
                                push_insert_to_complete(
                                    p,
                                    rparen_range,
                                    "AssignmentOperator Expression",
                                    "Assignment",
                                );
                                push_insert_to_complete(p, rparen_range, ";", "BlockStatements");
                            }
                        }
                    }
                    ParamShape::GenericRef => {
                        if !has_mods {
                            push_invalid_token(p, comma_range, ",", "BlockStatements");
                            if let Some(gt_range) = scan.gt_range {
                                push_expected_after(p, gt_range, ">", "VariableDeclaratorId");
                            }
                            if let Some(sync_comma) = eq_sync_comma_range {
                                push_expected_on(p, sync_comma, ",", ";");
                            }
                            push_expected_on(p, rparen_range, ")", ";");
                        }
                    }
                    ParamShape::ArrayType => {
                        if !has_mods {
                            push_expected_on(p, comma_range, ",", "new");
                            if let Some(sync_comma) = eq_sync_comma_range {
                                push_expected_on(p, sync_comma, ",", ";");
                            }
                            push_expected_on(p, rparen_range, ")", ";");
                        }
                    }
                    ParamShape::Other => {}
                }
            }
        }
        _ => {}
    }
}

fn receiver_checks(p: &mut Parser<'_>, varargs: Option<merapi_span::TextRange>) {
    if varargs.is_some() {
        let range = p.current_range();
        p.push_error_force(range, messages::VARARGS_AND_RECEIVER);
    }
    if p.at(L_BRACK) {
        let range = p.current_range();
        p.push_error_force(range, messages::ARRAY_AND_RECEIVER);
        declarator_dims(p);
    }
}

pub(crate) fn variable_declarators(p: &mut Parser<'_>, decl_type: DeclType) {
    p.last_declarator_name = Some(p.current_range());
    let mut compound = false;
    loop {
        let ctx = if decl_type.local {
            DeclaratorCtx::Local
        } else {
            DeclaratorCtx::Field
        };
        variable_declarator(p, decl_type, compound, ctx);
        compound = true;
        if !p.eat(COMMA) {
            break;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeclaratorCtx {
    Field,
    Local,
    ForInit,
    Resource,
}

pub(crate) fn variable_declarator(
    p: &mut Parser<'_>,
    decl_type: DeclType,
    compound: bool,
    ctx: DeclaratorCtx,
) {
    let m = p.start();
    let head = variable_declarator_head(p, ctx);
    variable_declarator_tail(p, m, decl_type, compound, head);
}

#[derive(Clone, Copy)]
pub(crate) struct DeclaratorHead {
    unnamed: bool,
    pub(crate) dims: bool,
    pub(crate) annotated_dims: bool,
    invalid_eq: bool,
}

pub(crate) fn variable_declarator_head(p: &mut Parser<'_>, ctx: DeclaratorCtx) -> DeclaratorHead {
    let unnamed = p.at(UNDERSCORE);
    let mut invalid_eq = false;
    if p.ecj && p.at(EQ) && p.nth_at(1, SEMICOLON) {
        invalid_eq = true;
        if ctx == DeclaratorCtx::Resource {
            p.push_error_force_args(
                p.prev_range(),
                messages::INSERT_TO_COMPLETE,
                vec![
                    "VariableDeclaratorId = VariableInitializer".to_string(),
                    "Resources".to_string(),
                ],
            );
        } else {
            p.push_error_force_args(
                p.current_range(),
                messages::INVALID_VARIABLE_INITIALIZER,
                vec!["VariableDeclarator".to_string(), "=".to_string()],
            );
        }
        p.bump(EQ);
    } else if p.ecj && p.at(EQ) {
        let range = p.prev_range();
        let text = p.prev_text();
        p.push_error_force_args(
            range,
            messages::EXPECTED_AFTER_THIS_TOKEN,
            vec![text, "VariableDeclaratorId".to_string()],
        );
    } else if p.ecj && ctx == DeclaratorCtx::ForInit && p.at(SEMICOLON) {
        let range = p.prev_range();
        let text = p.prev_text();
        p.push_error_force_args(
            range,
            messages::EXPECTED_AFTER_THIS_TOKEN,
            vec![text, "VariableDeclarator".to_string()],
        );
    } else if p.ecj
        && ctx == DeclaratorCtx::Local
        && matches!(p.current(), SEMICOLON | R_BRACE | L_BRACE)
    {
        p.push_error_force(
            p.prev_range(),
            messages::INSERT_VAR_DECLARATORS_TO_COMPLETE_LOCAL_VAR_DECL,
        );
    } else if p.ecj && ctx == DeclaratorCtx::Resource && p.at(SEMICOLON) {
        p.push_error_force_args(
            p.prev_range(),
            messages::INSERT_TO_COMPLETE,
            vec![
                "VariableDeclaratorId = VariableInitializer".to_string(),
                "Resources".to_string(),
            ],
        );
    } else {
        ident_or_error(p);
    }
    let dims = at_dims(p);
    let annotated_dims = p.at(AT) && dims;
    variable_dims(p);
    DeclaratorHead {
        unnamed,
        dims,
        annotated_dims,
        invalid_eq,
    }
}

fn can_start_var_init(kind: SyntaxKind) -> bool {
    kind == L_BRACE || can_start_expr(kind)
}

fn force_var_array_restriction(p: &mut Parser<'_>, decl_type: DeclType, head: DeclaratorHead) {
    if let Some((name, _, range)) = decl_type.restricted
        && name == "var"
        && (decl_type.array || head.dims)
        && !(decl_type.annotated_dims || head.annotated_dims)
    {
        p.push_error_force_args(
            range,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_ARRAY,
            vec![name.to_string()],
        );
    }
}

fn missing_initializer(
    p: &mut Parser<'_>,
    eq_range: merapi_span::TextRange,
    eq_text: &str,
    expected: &str,
    decl_type: DeclType,
    head: DeclaratorHead,
) {
    p.push_error_force_args(
        eq_range,
        messages::EXPECTED_AFTER_THIS_TOKEN,
        vec![eq_text.to_string(), expected.to_string()],
    );
    force_var_array_restriction(p, decl_type, head);
    p.note_error(p.current_range());
}

fn trial_var_init_after_semi(p: &mut Parser<'_>, ctx: DeclCtx) -> bool {
    let snap = p.snapshot();
    p.bump(SEMICOLON);
    variable_initializer(p);
    let ok = match ctx {
        DeclCtx::Resource => matches!(p.current(), SEMICOLON | COMMA | R_PAREN),
        _ => matches!(p.current(), SEMICOLON | COMMA),
    };
    p.restore(snap);
    ok
}

pub(crate) fn variable_declarator_tail(
    p: &mut Parser<'_>,
    m: Marker,
    decl_type: DeclType,
    compound: bool,
    head: DeclaratorHead,
) {
    let recovered_eq = std::mem::replace(&mut p.recovered_eq, false);
    if !head.invalid_eq && p.at(EQ) {
        let eq_range = p.current_range();
        let eq_text = if p.ecj {
            p.nth_text(0).to_string()
        } else {
            String::new()
        };
        let name_range = p.prev_range();
        p.bump(EQ);
        if p.ecj
            && (p.at(EOF)
                || (p.at(SEMICOLON) && p.nth(1) == EOF && decl_type.ctx != DeclCtx::Resource))
            && !(decl_type.ctx == DeclCtx::Local && p.bare_stmt_depth > 0)
            && !(decl_type.ctx == DeclCtx::Field && p.top_level_field)
        {
            force_var_array_restriction(p, decl_type, head);
            let initial = match decl_type.ctx {
                DeclCtx::Field => vec![(
                    name_range,
                    messages::INSERT_TO_COMPLETE,
                    vec![";".to_string(), "FieldDeclaration".to_string()],
                )],
                DeclCtx::Local => vec![(
                    name_range,
                    messages::INSERT_TO_COMPLETE,
                    vec![
                        ";".to_string(),
                        "LocalVariableDeclarationStatement".to_string(),
                    ],
                )],
                DeclCtx::ForInit => vec![(
                    name_range,
                    messages::INSERT_TO_COMPLETE,
                    vec!["; ; ) Statement".to_string(), "ForStatement".to_string()],
                )],
                DeclCtx::Resource => {
                    let try_range = p.resource_try_range.unwrap_or(name_range);
                    let mut items = vec![
                        (
                            merapi_span::TextRange::new(try_range.start(), name_range.end()),
                            messages::DELETE_TOKENS,
                            Vec::new(),
                        ),
                        (
                            name_range,
                            messages::INSERT_TO_COMPLETE,
                            vec!["= VariableInitializer".to_string(), "Resource".to_string()],
                        ),
                        (
                            name_range,
                            messages::INSERT_TO_COMPLETE,
                            vec![")".to_string(), "ResourceSpecification".to_string()],
                        ),
                    ];
                    if let Some(item) = p.resource_assign_extra() {
                        items.push(item);
                    }
                    items
                }
            };
            p.ecj_eof_insertions(
                name_range,
                initial,
                crate::parser::EofMode::Missing,
                decl_type.ctx == DeclCtx::Field,
            );
        } else if p.ecj
            && p.at(SEMICOLON)
            && decl_type.ctx != DeclCtx::ForInit
            && can_start_var_init(p.nth(1))
            && trial_var_init_after_semi(p, decl_type.ctx)
        {
            force_var_array_restriction(p, decl_type, head);
            p.error_here(messages::ILLEGAL_START_OF_EXPR);
            p.bump(SEMICOLON);
            if p.at(L_BRACE) {
                variable_initializer(p);
            } else if let Some(mut cm) = expr(p, Ctx::default()) {
                cm.change_kind(p, ERROR);
            }
        } else if p.ecj && p.at(SEMICOLON) {
            if decl_type.ctx == DeclCtx::Local && p.ecj_initializer_depth == Some(p.block_depth) {
                p.push_error_force_args(
                    name_range,
                    messages::INSERT_TO_COMPLETE,
                    vec![";".to_string(), "BlockStatements".to_string()],
                );
            }
            missing_initializer(
                p,
                eq_range,
                &eq_text,
                if recovered_eq {
                    "Expression"
                } else {
                    "VariableInitializer"
                },
                decl_type,
                head,
            );
        } else if p.ecj && p.at(R_BRACE) && matches!(decl_type.ctx, DeclCtx::Field | DeclCtx::Local)
        {
            p.push_error_force_args(
                eq_range,
                messages::EXPECTED,
                vec![
                    ";".to_string(),
                    format!("`{eq_text}`"),
                    eq_text.clone(),
                    ";".to_string(),
                ],
            );
            force_var_array_restriction(p, decl_type, head);
            p.note_error(p.current_range());
        } else if p.ecj && p.at(R_PAREN) && decl_type.ctx == DeclCtx::Resource {
            missing_initializer(
                p,
                eq_range,
                &eq_text,
                "VariableInitializer",
                decl_type,
                head,
            );
        } else if p.ecj
            && p.at(R_PAREN)
            && decl_type.ctx == DeclCtx::ForInit
            && p.bare_stmt_depth == 0
            && p.no_rparen_depth == 0
            && !p.eof_done()
            && (p.nth(1) == EOF || p.nth(1) == SEMICOLON)
        {
            force_var_array_restriction(p, decl_type, head);
            if p.nth(1) == EOF {
                p.ecj_eof_insertions(
                    name_range,
                    vec![(
                        name_range,
                        messages::INSERT_TO_COMPLETE,
                        vec!["; ; ) Statement".to_string(), "ForStatement".to_string()],
                    )],
                    crate::parser::EofMode::Missing,
                    false,
                );
            } else {
                let mut items: Vec<(merapi_span::TextRange, merapi_diag::MessageKey, Vec<String>)> =
                    Vec::new();
                let mut any_frame = false;
                for frame in p.eof_frames.iter().rev() {
                    if frame.body {
                        if !frame.is_type && frame.name_a != "MethodBody" {
                            items.push((
                                name_range,
                                messages::INSERT_TO_COMPLETE,
                                vec![frame.inserted.to_string(), frame.name_b.to_string()],
                            ));
                            any_frame = true;
                        }
                        break;
                    }
                    items.push((
                        name_range,
                        messages::INSERT_TO_COMPLETE,
                        vec![frame.inserted.to_string(), frame.name_b.to_string()],
                    ));
                    any_frame = true;
                }
                let completed = if any_frame || p.semi_list_started {
                    "ForStatement"
                } else {
                    "BlockStatements"
                };
                p.push_error_force_args(
                    name_range,
                    messages::INSERT_TO_COMPLETE,
                    vec!["; ; ) Statement".to_string(), completed.to_string()],
                );
                for (range, key, args) in items {
                    p.push_error_force_args(range, key, args);
                }
                p.note_error(p.current_range());
                p.for_rparen_recovered = true;
            }
        } else if p.ecj && p.at(COMMA) && matches!(p.nth(1), SEMICOLON | R_PAREN) {
            let r = p.current_range();
            p.push_error_force_args(
                r,
                messages::INVALID_TOKEN,
                vec![",".to_string(), "VariableInitializer".to_string()],
            );
            p.bump(COMMA);
        } else if p.ecj
            && decl_type.ctx == DeclCtx::Resource
            && p.at(COMMA)
            && can_start_var_init(p.nth(1))
        {
            p.error_here(messages::ILLEGAL_START_OF_EXPR);
            p.bump(COMMA);
            if p.at(L_BRACE) {
                variable_initializer(p);
            } else if let Some(mut cm) = expr(p, Ctx::default()) {
                cm.change_kind(p, ERROR);
            }
        } else if p.ecj && p.at(COMMA) && can_start_var_init(p.nth(1)) {
            if is_lax_ident(p.nth(1)) || p.nth(1) == UNDERSCORE {
                p.recovered_eq = true;
                variable_initializer(p);
            } else {
                p.error_here(messages::ILLEGAL_START_OF_EXPR);
                p.bump(COMMA);
                if p.at(L_BRACE) {
                    variable_initializer(p);
                } else if let Some(mut cm) = expr(p, Ctx::default()) {
                    cm.change_kind(p, ERROR);
                }
            }
        } else if p.ecj
            && p.current() != ERROR_TOKEN
            && !can_start_var_init(p.current())
            && !super::exprs::at_void_class(p)
            && !matches!(p.current(), SEMICOLON | COMMA | R_BRACE | R_PAREN | EOF)
        {
            if can_start_var_init(p.nth(1)) {
                p.error_here(messages::ILLEGAL_START_OF_EXPR);
                p.bump_any();
                variable_initializer(p);
            } else {
                let r = p.current_range();
                let txt = p.nth_text(0).to_string();
                p.push_error_force_args(
                    r,
                    messages::INVALID_TOKEN,
                    vec![txt, "VariableInitializer".to_string()],
                );
                p.bump_any();
            }
        } else {
            variable_initializer(p);
            if decl_type.ctx == DeclCtx::Resource
                && p.ecj
                && !p.eof_done()
                && (p.at(EOF) || (p.at(SEMICOLON) && p.nth(1) == EOF))
            {
                let semi = p.at(SEMICOLON);
                let last = if semi {
                    p.current_range()
                } else {
                    p.prev_range()
                };
                let anchor = if semi {
                    p.prev_range()
                } else {
                    p.second_prev_range()
                };
                p.ecj_eof_resource_present(anchor, last);
            }
        }
    } else if head.unnamed && decl_type.local && !p.at(COLON)
        || decl_type.constant
        || decl_type.ctx == DeclCtx::Resource && !p.ecj
    {
        p.error_expected_here(&[EQ]);
    }
    check_restricted_decl_type(p, decl_type, compound, head.dims, head.annotated_dims);
    m.complete(p, VARIABLE_DECLARATOR);
}

pub(crate) fn check_restricted_decl_type(
    p: &mut Parser<'_>,
    decl_type: DeclType,
    compound: bool,
    declarator_dims: bool,
    annotated_dims: bool,
) {
    let Some((name, release, range)) = decl_type.restricted else {
        return;
    };
    if name != "var" {
        p.push_error(
            range,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE,
            vec![name.into(), release.into()],
        );
    } else if (decl_type.array || declarator_dims)
        && !compound
        && !(decl_type.annotated_dims || annotated_dims)
    {
        p.push_error(
            range,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_ARRAY,
            vec![name.into()],
        );
    } else if compound {
        p.push_error(
            range,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_COMPOUND,
            vec![name.into()],
        );
    }
}

#[cold]
pub(super) fn misplaced_modifier(p: &mut Parser<'_>, flags: u32) {
    if let Some(name) = javac_lowest_modifier(flags & !modifier_flag(FINAL_KW)) {
        p.push_error(
            p.current_range(),
            messages::PATTERN_MOD_NOT_ALLOWED_HERE,
            vec![name.into()],
        );
    }
}

#[cold]
fn compact_constructor_name(p: &mut Parser<'_>, record: Option<&str>) {
    let recovered = matches!(p.prev_kind(), THROWS_KW | COMMA);
    if !recovered && !record.is_some_and(|name| names_equal(p.nth_text(0), name)) {
        p.push_error(
            p.current_range(),
            messages::INVALID_METH_DECL_RET_TYPE_REQ,
            vec![],
        );
    }
}

#[cold]
fn allowed_after_sealed_before_28(p: &Parser<'_>, lookahead: usize) -> bool {
    match p.nth(lookahead) {
        AT => lookahead == 3 || !p.nth_at(lookahead + 1, INTERFACE_KW),
        PUBLIC_KW | PROTECTED_KW | PRIVATE_KW | ABSTRACT_KW | STATIC_KW | FINAL_KW
        | STRICTFP_KW | CLASS_KW | INTERFACE_KW | ENUM_KW => true,
        IDENT => p.at_non_sealed(lookahead) || p.nth_at_ckw(lookahead, SEALED_KW),
        _ => false,
    }
}
