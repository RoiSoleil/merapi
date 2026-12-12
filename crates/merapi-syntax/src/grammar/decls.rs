use super::exprs::{Ctx, arg_list, can_start_expr, element_value, expr, variable_initializer};
use super::stmts::{block, block_named, block_statement, is_definite_statement_start};
use super::types::{
    at_dims, declarator_dims, parse_type, parse_type_or_void, parse_type_unchecked, scan_type,
    skip_annotation, skip_annotations, type_annotations, type_list, type_parameters,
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

fn modifier_flag(kind: SyntaxKind) -> u32 {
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
            if p.at_non_sealed(0) && allowed_after_sealed(p, 3) {
                NON_SEALED_KW
            } else if p.at_ckw(SEALED_KW) && allowed_after_sealed(p, 1) {
                SEALED_KW
            } else if p.at_ckw(VALUE_KW) && allowed_after_sealed(p, 1) {
                VALUE_KW
            } else {
                break;
            }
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
                p.error_here_args(messages::REPEATED_MODIFIER, vec![text]);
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
    p.last_modifier_flags = flags;
    if any {
        m.complete(p, MODIFIERS);
        Some(Modifiers { flags, annotations })
    } else {
        m.abandon(p);
        None
    }
}

fn allowed_after_sealed(p: &Parser<'_>, mut lookahead: usize) -> bool {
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
    p.at_ckw(RECORD_KW) && p.nth_at(1, IDENT)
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
    annotated_dims: bool,
    pub(crate) ctx: DeclCtx,
}

pub(crate) fn parse_decl_type(p: &mut Parser<'_>, local: bool) -> DeclType {
    let restricted = decl_type_restriction(p, local);
    let annotated_dims = super::types::annotated_dims(p);
    parse_type_unchecked(p);
    finish_decl_type(p, restricted, local, annotated_dims)
}

fn decl_type_restriction(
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
        restricted_type_name(p, 0).map(|(name, release)| (name, release, range))
    };
    if existing.is_some() || !p.ecj {
        return existing;
    }
    let scan = super::types::restricted_scan(p)?;
    Some((
        scan.name,
        scan.release,
        merapi_span::TextRange::new(scan.first.start(), scan.last.end()),
    ))
}

fn finish_decl_type(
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

fn permits_clause(p: &mut Parser<'_>, sealed: bool, what: &str, name: Option<&str>, named: bool) {
    if p.at_ckw(PERMITS_KW) {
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
    let _ = formal_parameters(p, ParamCtx::Record);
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
    crate::parser::guarded(|| class_body_inner(p, ctx))
}

fn class_body_inner(p: &mut Parser<'_>, ctx: &BodyCtx<'_>) {
    let saved = p.semi_list_started;
    p.semi_list_started = false;
    class_body_loop(p, ctx);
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
    while !p.at(R_BRACE) && !p.at(EOF) {
        let start = p.position();
        let start_kind = p.current();
        if frame_pushed {
            p.update_top_eof_brace(p.prev_range());
        }
        member(p, ctx);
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
    p.expect(R_BRACE);
    if frame_pushed {
        p.pop_eof_frame();
    }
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
    enum_body_loop(p, name);
    p.semi_list_started = saved;
}

fn enum_body_loop(p: &mut Parser<'_>, name: Option<&str>) {
    let m = p.start();
    if !p.expect(L_BRACE) {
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
        if p.at(SEMICOLON) {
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
    p.expect(R_BRACE);
    p.pop_eof_frame();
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
        super::types::type_arguments(p, false);
    }
    ident_or_error(p);
    if p.at(L_PAREN) {
        arg_list(p);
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
    m.complete(p, ENUM_CONSTANT);
}

fn member(p: &mut Parser<'_>, ctx: &BodyCtx<'_>) {
    if p.at(SEMICOLON) {
        let m = p.start();
        p.bump(SEMICOLON);
        m.complete(p, EMPTY_DECL);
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
        block_named(p, "Block", "Block");
        m.complete(p, INITIALIZER);
        return;
    }
    if is_definite_statement_start(p) {
        let start = p.current_range();
        block_statement(p);
        p.push_error(start, messages::STATEMENT_NOT_EXPECTED, vec![]);
        m.complete(p, ERROR);
        return;
    }
    let is_static = mods.is_some_and(|mods| mods.flags & modifier_flag(STATIC_KW) != 0);
    member_rest(p, m, ctx, is_static);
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
        return true;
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
        return true;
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

pub(crate) fn member_rest(p: &mut Parser<'_>, m: Marker, ctx: &BodyCtx<'_>, is_static: bool) {
    let has_type_params = p.at(LT);
    if has_type_params {
        type_parameters(p);
    }
    type_annotations(p);
    let is_record = ctx.kind == BodyKind::Record;
    if p.at(IDENT) && p.nth_at(1, L_PAREN) && !ctx.is_interface() {
        let matches_class = match (ctx.kind, ctx.name) {
            (BodyKind::TopLevel, _) => false,
            (_, Some(name)) => names_equal(p.nth_text(0), name),
            (_, None) => false,
        };
        if !matches_class {
            p.error_here_args(messages::INVALID_METH_DECL_RET_TYPE_REQ, vec![]);
        }
        p.bump(IDENT);
        if method_declarator_rest(p, true) {
            m.complete(p, ERROR);
        } else {
            m.complete(p, CONSTRUCTOR_DECL);
        }
        return;
    }
    if is_record && p.at(IDENT) && p.nth_at(1, L_BRACE) {
        p.bump(IDENT);
        block_named(p, "MethodBody", "MethodBody");
        m.complete(p, COMPACT_CONSTRUCTOR_DECL);
        return;
    }
    if p.ecj && !has_type_params && !is_record {
        if let Some((count, span)) = broken_generic_decl_shape(p) {
            p.push_error_force(span, messages::INSERT_GT_TO_COMPLETE_REFERENCE_TYPE1);
            p.push_error_force(span, messages::INSERT_IDENT_TO_COMPLETE_METHOD_HEADER_NAME);
            p.push_error_force(span, messages::INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION);
            for _ in 0..count {
                p.bump_any();
            }
            m.complete(p, ERROR);
            return;
        }
    }
    let is_void = p.at(VOID_KW);
    let restricted = decl_type_restriction(p, false);
    let annotated_dims = super::types::annotated_dims(p);
    if parse_type_or_void(p).is_none() {
        m.complete(p, ERROR);
        return;
    }
    let decl_type = finish_decl_type(p, restricted, false, annotated_dims);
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
        if p.at(L_PAREN) && ctx.is_interface() {
            p.error_expected(&[IDENT]);
            if method_declarator_rest(p, false) {
                m.complete(p, ERROR);
            } else {
                m.complete(p, METHOD_DECL);
            }
            return;
        }
        p.error_expected(&[IDENT]);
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
        {
            p.push_error(
                range,
                messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE,
                vec![name.into(), release.into()],
            );
        }
        ident_or_error(p);
        if method_declarator_rest(p, false) {
            m.complete(p, ERROR);
        } else {
            m.complete(p, METHOD_DECL);
        }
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
        if is_record && !is_static && !(p.ecj && (is_void || p.at(EQ))) {
            let range = p.current_range();
            p.push_error_force(range, messages::RECORD_CANNOT_DECLARE_INSTANCE_FIELDS);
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
        if brace_body {
            block(p);
        }
        m.complete(p, FIELD_DECL);
        return;
    }
    ident_or_error(p);
    p.error_expected_here(&[L_PAREN]);
    m.complete(p, METHOD_DECL);
}

fn method_declarator_rest(p: &mut Parser<'_>, is_constructor: bool) -> bool {
    let recovery = formal_parameters(
        p,
        if is_constructor {
            ParamCtx::Constructor
        } else {
            ParamCtx::Method
        },
    );
    if !is_constructor {
        declarator_dims(p);
    }
    if recovery == ParamRecovery::CommaSemi {
        if p.at(SEMICOLON) {
            p.bump(SEMICOLON);
        }
        return true;
    }
    if recovery == ParamRecovery::Throws
        && let Some(scan) = scan_broken_throws(p)
    {
        let t = p.start();
        for _ in 0..scan.count {
            p.bump_any();
        }
        t.complete(p, ERROR);
    } else if p.at(THROWS_KW) {
        let t = p.start();
        p.bump(THROWS_KW);
        super::types::qualident_list(p, true);
        t.complete(p, THROWS_CLAUSE);
    }
    if p.at(L_BRACE) {
        block_named(p, "MethodBody", "MethodBody");
        return false;
    }
    if p.at(DEFAULT_KW) {
        let d = p.start();
        p.bump(DEFAULT_KW);
        element_value(p);
        d.complete(p, DEFAULT_VALUE);
        p.expect(SEMICOLON);
    } else {
        p.expect_or(SEMICOLON, &[L_BRACE, SEMICOLON]);
    }
    if p.at_or_before_error_end() {
        super::skip(p, false, true, false, false);
        if p.at(L_BRACE) {
            block_named(p, "MethodBody", "MethodBody");
        }
    }
    false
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

pub(crate) fn formal_parameters(p: &mut Parser<'_>, ctx: ParamCtx) -> ParamRecovery {
    let node = if ctx == ParamCtx::Record {
        RECORD_HEADER
    } else {
        PARAMETER_LIST
    };
    let start_range = p.current_range();
    let m = p.start();
    if !p.expect(L_PAREN) {
        if ctx == ParamCtx::Record
            && !p.ecj
            && !p.at(R_PAREN)
            && !p.current().is_primitive_type()
            && !matches!(p.current(), IDENT | UNDERSCORE | AT | FINAL_KW)
        {
            p.error_here(messages::ILLEGAL_START_OF_TYPE);
        }
        m.complete(p, node);
        return ParamRecovery::None;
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
                let (varargs, kind) = formal_parameter(p, ctx, first);
                if lambda_failed {
                    p.lambda_array_params.truncate(checked);
                }
                first = false;
                if let Some(range) = varargs {
                    seen_varargs = Some(range);
                }
                if ctx == ParamCtx::Lambda && !lambda_failed {
                    match lambda_kind {
                        None => lambda_kind = Some(kind),
                        Some(current) if current != kind => {
                            lambda_failed = true;
                            let with_var =
                                current == LambdaParamKind::Var || kind == LambdaParamKind::Var;
                            if !with_var || p.source_level == 0 || p.source_level >= 11 {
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
    if !paren_inserted && !p.eat(R_PAREN) {
        if p.ecj
            && matches!(ctx, ParamCtx::Method | ParamCtx::Constructor)
            && (p.at(L_BRACE) || p.at(SEMICOLON))
        {
            p.push_error_force(p.prev_range(), insert_paren_key);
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
    if let Some(fragment) = lambda_error {
        p.push_error_force_args(
            start_range,
            messages::INVALID_LAMBDA_PARAMETER_DECLARATION,
            vec![fragment.to_string()],
        );
    }
    recovery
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

fn formal_parameter(
    p: &mut Parser<'_>,
    ctx: ParamCtx,
    first: bool,
) -> (Option<merapi_span::TextRange>, LambdaParamKind) {
    let node = if ctx == ParamCtx::Record {
        RECORD_COMPONENT
    } else {
        PARAMETER
    };
    let m = p.start();
    let mods_range = p.current_range();
    let mods = modifiers(p);
    let has_mods = mods.is_some();
    let component_mods = ctx == ParamCtx::Record && mods.is_some_and(|m| m.flags != 0);
    if ctx == ParamCtx::Lambda
        && !has_mods
        && matches!(p.current(), IDENT | UNDERSCORE)
        && matches!(p.nth(1), COMMA | R_PAREN)
    {
        p.bump_any();
        m.complete(p, PARAMETER);
        return (None, LambdaParamKind::Implicit);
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
    if parse_type(p).is_none() {
        m.complete(p, node);
        return (None, kind);
    }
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
    let allow_this = matches!(ctx, ParamCtx::Method | ParamCtx::Constructor) && first;
    if allow_this && p.at(THIS_KW) {
        p.bump(THIS_KW);
        receiver_checks(p, varargs);
        m.complete(p, RECEIVER_PARAMETER);
        return (varargs, kind);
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
        return (varargs, kind);
    }
    let name_range = p.current_range();
    if component_mods {
        let name = p.nth_text(0).to_string();
        p.push_error_force_args(
            mods_range,
            messages::RECORD_CANT_DECLARE_FIELD_MODIFIERS,
            vec![name],
        );
    }
    if p.ecj
        && matches!(ctx, ParamCtx::Method | ParamCtx::Constructor)
        && (p.at(L_BRACE) || p.at(SEMICOLON))
        && !matches!(
            p.current(),
            IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW | THIS_KW
        )
    {
        let ty_range = merapi_span::TextRange::new(type_range_start, p.prev_end());
        p.push_error_force(
            ty_range,
            messages::INSERT_VAR_DECL_ID_TO_COMPLETE_SINGLE_VAR_DECLARATOR,
        );
    } else {
        ident_or_error(p);
    }
    declarator_dims(p);
    m.complete(p, node);
    (varargs.map(|_| name_range), kind)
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
    declarator_dims(p);
    DeclaratorHead {
        unnamed,
        dims,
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
                    vec![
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
                    ]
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
        }
    } else if head.unnamed && decl_type.local && !p.at(COLON) {
        p.error_expected_here(&[EQ]);
    }
    check_restricted_decl_type(p, decl_type, compound, head.dims);
    m.complete(p, VARIABLE_DECLARATOR);
}

pub(crate) fn check_restricted_decl_type(
    p: &mut Parser<'_>,
    decl_type: DeclType,
    compound: bool,
    declarator_dims: bool,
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
    } else if (decl_type.array || declarator_dims) && !compound {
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
