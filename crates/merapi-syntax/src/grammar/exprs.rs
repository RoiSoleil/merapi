use super::decls::{BodyCtx, BodyKind, ParamCtx, annotation, class_body, formal_parameters};
use super::stmts::{block_named, par_expr, switch_block};
use super::types::{
    EcjUnnamedLambda, ParensResult, analyze_parens, at_dims, class_type_rest, dims_opt,
    ecj_unnamed_lambda_scan, is_parameterized_type_prefix, parse_type, scan_type_arguments,
    skip_annotations, type_annotations, type_arguments,
};
use super::{ident_or_error, is_lax_ident};
use crate::SyntaxKind::{self, *};
use crate::literals::{self, FloatLiteralError, IntLiteralError};
use crate::messages;
use crate::parser::{CompletedMarker, Marker, Parser};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Ctx {
    pub(crate) no_lambda: bool,
    pub(crate) stmt_expr: bool,
    pub(crate) block_stmt: bool,
    pub(crate) for_init: bool,
    pub(crate) for_cond: bool,
    pub(crate) arg_expr: bool,
}

pub(crate) fn can_start_expr(kind: SyntaxKind) -> bool {
    kind.is_primitive_type()
        || matches!(
            kind,
            PLUS2
                | MINUS2
                | BANG
                | TILDE
                | PLUS
                | MINUS
                | L_PAREN
                | THIS_KW
                | SUPER_KW
                | INT_LITERAL
                | LONG_LITERAL
                | FLOAT_LITERAL
                | DOUBLE_LITERAL
                | CHAR_LITERAL
                | STRING_LITERAL
                | TEXT_BLOCK
                | TRUE_KW
                | FALSE_KW
                | NULL_KW
                | TEMPLATE_BEGIN
                | NEW_KW
                | AT
                | IDENT
                | UNDERSCORE
                | ASSERT_KW
                | ENUM_KW
                | SWITCH_KW
        )
}

pub(crate) fn at_void_class(p: &Parser<'_>) -> bool {
    p.at(VOID_KW) && p.nth(1) == DOT && p.nth(2) == CLASS_KW
}

pub(crate) fn expr(p: &mut Parser<'_>, ctx: Ctx) -> Option<CompletedMarker> {
    crate::parser::guarded(p, |p| expr_inner(p, ctx))
}

fn with_expr_completion<R>(p: &mut Parser<'_>, f: impl FnOnce(&mut Parser<'_>) -> R) -> R {
    let saved = p.arg_completion;
    p.arg_completion = "Expression";
    let done = f(p);
    p.arg_completion = saved;
    done
}

fn expr_inner(p: &mut Parser<'_>, ctx: Ctx) -> Option<CompletedMarker> {
    let lhs_start = p.position();
    let lhs = conditional(p, ctx)?;
    if let Some((kind, n)) = assign_op(p) {
        let lhs_range = p.prev_range();
        let lhs_simple = p.position() - lhs_start == 1;
        let m = lhs.precede(p);
        let op = p.position();
        let op_start = p.current_range().start();
        let op_text = if p.ecj {
            kind.text().unwrap_or_default().to_string()
        } else {
            String::new()
        };
        p.bump_composite(kind, n);
        let op_range = merapi_span::TextRange::new(op_start, p.prev_end());
        let rhs_ctx = Ctx {
            block_stmt: false,
            ..ctx
        };
        let saved = p.arg_completion;
        p.arg_completion = "Expression";
        match missing_assign_rhs(p, kind, &op_text, op_range, ctx, lhs_range, lhs_simple) {
            Rhs::Parse => {
                expr(p, rhs_ctx);
            }
            Rhs::ParseWrap => {
                if let Some(mut cm) = expr(p, rhs_ctx) {
                    cm.change_kind(p, ERROR);
                }
            }
            Rhs::Done => {}
        }
        p.arg_completion = saved;
        return Some(m.complete_op(p, ASSIGN_EXPR, op));
    }
    Some(lhs)
}

fn expected_semi_on_op(p: &mut Parser<'_>, op_range: merapi_span::TextRange, op_text: &str) {
    p.push_error_force_args(
        op_range,
        messages::EXPECTED,
        vec![
            ";".to_string(),
            format!("`{op_text}`"),
            op_text.to_string(),
            ";".to_string(),
        ],
    );
    p.note_error(p.current_range());
}

fn expected_expr_after_op(p: &mut Parser<'_>, op_range: merapi_span::TextRange, op_text: &str) {
    p.push_error_force_args(
        op_range,
        messages::EXPECTED_AFTER_THIS_TOKEN,
        vec![op_text.to_string(), "Expression".to_string()],
    );
    p.note_error(p.current_range());
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rhs {
    Parse,
    Done,
    ParseWrap,
}

fn trial_assign_after_semi(p: &mut Parser<'_>, ctx: Ctx) -> bool {
    let snap = p.snapshot();
    p.bump(SEMICOLON);
    expr(p, ctx);
    let ok = matches!(p.current(), SEMICOLON | COMMA | R_PAREN | R_BRACK | COLON);
    p.restore(snap);
    ok
}

fn missing_assign_rhs(
    p: &mut Parser<'_>,
    kind: SyntaxKind,
    op_text: &str,
    op_range: merapi_span::TextRange,
    ctx: Ctx,
    lhs_range: merapi_span::TextRange,
    lhs_simple: bool,
) -> Rhs {
    if !p.ecj {
        return Rhs::Parse;
    }
    let t = p.current();
    if t == EOF || (t == SEMICOLON && p.nth(1) == EOF) {
        if ctx.block_stmt && p.bare_stmt_depth == 0 {
            let initial = if lhs_simple {
                vec![
                    (
                        lhs_range,
                        messages::INSERT_TO_COMPLETE,
                        vec![
                            "VariableDeclarators".to_string(),
                            "LocalVariableDeclaration".to_string(),
                        ],
                    ),
                    (
                        lhs_range,
                        messages::INSERT_TO_COMPLETE,
                        vec![
                            ";".to_string(),
                            "LocalVariableDeclarationStatement".to_string(),
                        ],
                    ),
                ]
            } else {
                vec![
                    (
                        lhs_range,
                        messages::INSERT_TO_COMPLETE,
                        vec![
                            "AssignmentOperator Expression".to_string(),
                            "Assignment".to_string(),
                        ],
                    ),
                    (
                        lhs_range,
                        messages::INSERT_TO_COMPLETE,
                        vec![";".to_string(), "Statement".to_string()],
                    ),
                ]
            };
            p.ecj_eof_insertions(lhs_range, initial, crate::parser::EofMode::Missing, false);
            return Rhs::Done;
        }
        if t == EOF {
            return Rhs::Parse;
        }
    }
    if t == ERROR_TOKEN || t == EOF || can_start_expr(t) || at_void_class(p) {
        return Rhs::Parse;
    }
    if ctx.for_cond && t == R_PAREN {
        expected_semi_on_op(p, op_range, op_text);
        return Rhs::Done;
    }
    if t == R_BRACE && !ctx.stmt_expr {
        expected_semi_on_op(p, op_range, op_text);
        return Rhs::Done;
    }
    if t == COMMA && !can_start_expr(p.nth(1)) {
        let r = p.current_range();
        p.push_error_force_args(
            r,
            messages::INVALID_TOKEN,
            vec![",".to_string(), "Expression".to_string()],
        );
        p.bump(COMMA);
        return Rhs::Done;
    }
    if matches!(kind, PLUSEQ | MINUSEQ) && matches!(t, SEMICOLON | R_PAREN | R_BRACK | COLON) {
        let expected = if kind == PLUSEQ { "++" } else { "--" };
        p.push_error_force_args(
            op_range,
            messages::EXPECTED,
            vec![
                expected.to_string(),
                format!("`{op_text}`"),
                op_text.to_string(),
                expected.to_string(),
            ],
        );
        return Rhs::Done;
    }
    if t == SEMICOLON {
        if !ctx.for_init && can_start_expr(p.nth(1)) && trial_assign_after_semi(p, ctx) {
            p.error_here(messages::ILLEGAL_START_OF_EXPR);
            p.bump(SEMICOLON);
            return Rhs::ParseWrap;
        }
        expected_expr_after_op(p, op_range, op_text);
        return Rhs::Done;
    }
    if matches!(t, R_PAREN | R_BRACK | COLON | QUESTION) {
        expected_expr_after_op(p, op_range, op_text);
        return Rhs::Done;
    }
    if matches!(t, R_BRACE | L_BRACE) {
        return Rhs::Parse;
    }
    if t == COMMA && ctx.arg_expr {
        if matches!(kind, PLUSEQ | MINUSEQ) {
            let expected = if kind == PLUSEQ { "++" } else { "--" };
            p.push_error_force_args(
                op_range,
                messages::EXPECTED,
                vec![
                    expected.to_string(),
                    format!("`{op_text}`"),
                    op_text.to_string(),
                    expected.to_string(),
                ],
            );
            return Rhs::Done;
        }
        return Rhs::Parse;
    }
    if can_start_expr(p.nth(1)) {
        p.error_here(messages::ILLEGAL_START_OF_EXPR);
        p.bump_any();
        return Rhs::Parse;
    }
    let r = p.current_range();
    let txt = p.nth_text(0).to_string();
    p.push_error_force_args(
        r,
        messages::INVALID_TOKEN,
        vec![txt, "Expression".to_string()],
    );
    p.bump_any();
    Rhs::Done
}

fn assign_op(p: &Parser<'_>) -> Option<(SyntaxKind, u8)> {
    match p.current() {
        EQ | PLUSEQ | MINUSEQ | STAREQ | SLASHEQ | PERCENTEQ | AMPEQ | PIPEEQ | CARETEQ | SHLEQ => {
            Some((p.current(), 1))
        }
        GT => match p.gt_composite() {
            Some((kind @ (SHREQ | USHREQ), n)) => Some((kind, n)),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn conditional(p: &mut Parser<'_>, ctx: Ctx) -> Option<CompletedMarker> {
    let lhs = binary(p, 4, ctx)?;
    let next = p.current();
    if next == QUESTION {
        let m = lhs.precede(p);
        let op = p.position();
        p.bump(QUESTION);
        with_expr_completion(p, |p| expr(p, ctx));
        p.expect(COLON);
        with_expr_completion(p, |p| crate::parser::guarded(p, |p| conditional(p, ctx)));
        return Some(m.complete_op(p, CONDITIONAL_EXPR, op));
    }
    if next == IDENT && p.ecj && ecj_replaced_question(p) {
        return Some(ecj_replaced_conditional(p, lhs, ctx));
    }
    Some(lhs)
}

#[cold]
fn ecj_replaced_conditional(p: &mut Parser<'_>, lhs: CompletedMarker, ctx: Ctx) -> CompletedMarker {
    let m = lhs.precede(p);
    let op = p.position();
    replaced_token(p, "?");
    with_expr_completion(p, |p| expr(p, ctx));
    p.expect(COLON);
    with_expr_completion(p, |p| crate::parser::guarded(p, |p| conditional(p, ctx)));
    m.complete_op(p, CONDITIONAL_EXPR, op)
}

#[cold]
pub(crate) fn replaced_token(p: &mut Parser<'_>, expected: &str) {
    let text = p.nth_text(0).to_string();
    let args = vec![
        expected.to_string(),
        format!("`{text}`"),
        text,
        expected.to_string(),
    ];
    p.push_error_force_args(p.current_range(), messages::EXPECTED, args);
    let m = p.start();
    p.bump_any();
    m.complete(p, ERROR);
}

#[cold]
fn ecj_replaced_question(p: &Parser<'_>) -> bool {
    let field = !p.in_method_body && p.block_depth == 0;
    if p.at_ckw(WHEN_KW) || field && p.prev_kind() == R_PAREN || !can_start_expr(p.nth(1)) {
        return false;
    }
    let mut depth = 0i32;
    for n in 1..200 {
        match p.nth(n) {
            L_PAREN | L_BRACK => depth += 1,
            R_PAREN | R_BRACK if depth == 0 => return false,
            R_PAREN | R_BRACK => depth -= 1,
            COLON if depth == 0 => return true,
            COMMA if depth == 0 => return false,
            SEMICOLON | L_BRACE | R_BRACE | QUESTION | ARROW | EOF => return false,
            _ => {}
        }
    }
    false
}

fn binary_op(p: &Parser<'_>) -> Option<(SyntaxKind, u8, u8)> {
    let op = match p.current() {
        PIPE2 => (PIPE2, 1, 4),
        AMP2 => (AMP2, 1, 5),
        PIPE => (PIPE, 1, 6),
        CARET => (CARET, 1, 7),
        AMP => (AMP, 1, 8),
        EQ2 => (EQ2, 1, 9),
        NEQ => (NEQ, 1, 9),
        LT => (LT, 1, 10),
        LTEQ => (LTEQ, 1, 10),
        INSTANCEOF_KW => (INSTANCEOF_KW, 1, 10),
        GT => match p.gt_composite()? {
            (GT, n) => (GT, n, 10),
            (GTEQ, n) => (GTEQ, n, 10),
            (SHR, n) => (SHR, n, 11),
            (USHR, n) => (USHR, n, 11),
            _ => return None,
        },
        SHL => (SHL, 1, 11),
        PLUS => (PLUS, 1, 12),
        MINUS => (MINUS, 1, 12),
        STAR => (STAR, 1, 13),
        SLASH => (SLASH, 1, 13),
        PERCENT => (PERCENT, 1, 13),
        _ => return None,
    };
    Some(op)
}

fn binary(p: &mut Parser<'_>, min_prec: u8, ctx: Ctx) -> Option<CompletedMarker> {
    let lhs = match unary(p, ctx) {
        None if !p.ecj => p.start().complete(p, ERROR),
        operand => operand?,
    };
    Some(binary_operators(p, lhs, min_prec, ctx))
}

fn binary_operators(
    p: &mut Parser<'_>,
    mut lhs: CompletedMarker,
    min_prec: u8,
    ctx: Ctx,
) -> CompletedMarker {
    while let Some((kind, n, prec)) = binary_op(p) {
        if prec < min_prec {
            break;
        }
        let m = lhs.precede(p);
        let op = p.position();
        if kind == INSTANCEOF_KW {
            p.bump(INSTANCEOF_KW);
            instanceof_rhs(p);
            lhs = m.complete_op(p, INSTANCEOF_EXPR, op);
            continue;
        }
        p.bump_composite(kind, n);
        with_expr_completion(p, |p| binary(p, prec + 1, ctx));
        lhs = m.complete_op(p, BINARY_EXPR, op);
    }
    lhs
}

#[cold]
pub(crate) fn operators(p: &mut Parser<'_>, operand: CompletedMarker) -> CompletedMarker {
    let ctx = Ctx::default();
    let mut lhs = binary_operators(p, operand, 4, ctx);
    if p.at(QUESTION) {
        let m = lhs.precede(p);
        p.bump(QUESTION);
        expr(p, ctx);
        p.expect(COLON);
        conditional(p, ctx);
        lhs = m.complete(p, ERROR);
    }
    if let Some((kind, n)) = assign_op(p) {
        let m = lhs.precede(p);
        p.bump_composite(kind, n);
        expr(p, ctx);
        lhs = m.complete(p, ERROR);
    }
    lhs
}

fn instanceof_rhs(p: &mut Parser<'_>) {
    if p.at(L_PAREN) {
        pattern(p);
        return;
    }
    let m = p.start();
    let mods = pattern_modifiers(p);
    let type_range = p.current_range();
    let restricted_record =
        !p.ecj && !p.source_below(10) && p.nth_text(0) == "var" && p.nth_at(1, L_PAREN);
    let (ty, annotations) = parse_type_collecting(p);
    if ty.is_none() {
        m.abandon(p);
        return;
    }
    match p.current() {
        IDENT | UNDERSCORE => {
            illegal_variable_modifiers(p, mods);
            p.bump_any();
            m.complete(p, TYPE_PATTERN);
        }
        L_PAREN => {
            if restricted_record {
                p.push_error(
                    type_range,
                    messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE,
                    vec!["var".into(), "10".into()],
                );
            }
            record_pattern_rest(p, m, mods, annotations);
        }
        _ => {
            if p.ecj && mods.flags != 0 {
                let end = p.prev_range().end();
                let range = merapi_span::TextRange::new(mods.start.start(), end);
                p.push_error(range, messages::ILLEGAL_MODIFIERS, vec![]);
            } else if mods.flags & FINAL_FLAG != 0 {
                p.push_error(
                    type_range,
                    messages::PATTERN_MOD_NOT_ALLOWED_HERE,
                    vec!["final".into()],
                );
            }
            m.abandon(p);
        }
    }
}

const FINAL_FLAG: u32 = 1 << 5;

#[derive(Clone, Copy)]
pub(crate) struct PatternMods {
    flags: u32,
    start: merapi_span::TextRange,
    end: merapi_span::TextSize,
    annotation: Option<merapi_span::TextRange>,
}

impl PatternMods {
    pub(crate) fn any(&self) -> bool {
        self.flags != 0 || self.annotation.is_some()
    }
}

pub(crate) fn pattern_modifiers(p: &mut Parser<'_>) -> PatternMods {
    let start = p.current_range();
    let mut annotation = None;
    let mut n = 0;
    loop {
        match p.nth(n) {
            AT if !p.nth_at(n + 1, INTERFACE_KW) => {
                annotation.get_or_insert(p.nth_range(n));
                n = super::types::skip_annotation(p, n);
            }
            k if super::MODIFIER_KEYWORDS.contains(k) => n += 1,
            _ => break,
        }
    }
    let flags = super::decls::modifiers(p).map_or(0, |m| m.flags);
    let end = p.prev_range().end();
    if !p.ecj
        && let Some(name) = super::decls::javac_lowest_modifier(flags & !FINAL_FLAG)
    {
        let range = p.current_range();
        p.push_error(
            range,
            messages::PATTERN_MOD_NOT_ALLOWED_HERE,
            vec![name.into()],
        );
    }
    PatternMods {
        flags,
        start,
        end,
        annotation,
    }
}

pub(crate) fn pattern(p: &mut Parser<'_>) {
    crate::parser::guarded(p, pattern_inner)
}

fn pattern_inner(p: &mut Parser<'_>) {
    let m = p.start();
    let mods = pattern_modifiers(p);
    pattern_rest(p, m, mods);
}

pub(crate) fn pattern_rest(p: &mut Parser<'_>, m: Marker, mods: PatternMods) {
    if p.at(UNDERSCORE) && !p.nth_at(1, L_PAREN) && !p.nth_at(1, DOT) && !p.nth_at(1, LT) {
        p.bump(UNDERSCORE);
        m.complete(p, MATCH_ALL_PATTERN);
        return;
    }
    let (ty, annotations) = parse_type_collecting(p);
    if ty.is_none() {
        if p.at(L_PAREN) {
            record_pattern_rest(p, m, mods, annotations);
        } else {
            m.complete(p, TYPE_PATTERN);
        }
        return;
    }
    if p.at(L_PAREN) {
        record_pattern_rest(p, m, mods, annotations);
        return;
    }
    illegal_variable_modifiers(p, mods);
    ident_or_error(p);
    m.complete(p, TYPE_PATTERN);
}

fn illegal_variable_modifiers(p: &mut Parser<'_>, mods: PatternMods) {
    if p.ecj && mods.flags & !FINAL_FLAG != 0 {
        let name = p.nth_text(0).to_string();
        let range = p.current_range();
        p.push_error(
            range,
            messages::ILLEGAL_PATTERN_VARIABLE_MODIFIER,
            vec![name],
        );
    }
}

fn parse_type_collecting(
    p: &mut Parser<'_>,
) -> (
    Option<crate::parser::CompletedMarker>,
    Vec<merapi_span::TextRange>,
) {
    let start = p.type_annotation_starts.len();
    p.collect_type_annotations += 1;
    let ty = parse_type(p);
    p.collect_type_annotations -= 1;
    let found = p.type_annotation_starts.drain(start..).collect();
    (ty, found)
}

fn record_pattern_rest(
    p: &mut Parser<'_>,
    m: Marker,
    mods: PatternMods,
    annotations: Vec<merapi_span::TextRange>,
) {
    if p.ecj {
        if mods.flags != 0 {
            let range = merapi_span::TextRange::new(mods.start.start(), mods.end);
            p.push_error(range, messages::ILLEGAL_MODIFIERS, vec![]);
        }
        record_components(p, m);
        return;
    }
    if let Some(range) = mods.annotation {
        p.push_error(
            range,
            messages::RECORD_PATTERNS_ANNOTATIONS_NOT_ALLOWED,
            vec![],
        );
    }
    if mods.flags & FINAL_FLAG != 0 {
        p.push_error(
            mods.start,
            messages::PATTERN_MOD_NOT_ALLOWED_HERE,
            vec!["final".into()],
        );
    }
    for range in annotations {
        p.push_error(
            range,
            messages::RECORD_PATTERNS_ANNOTATIONS_NOT_ALLOWED,
            vec![],
        );
    }
    record_components(p, m);
}

fn record_components(p: &mut Parser<'_>, m: Marker) {
    let list = p.start();
    p.bump(L_PAREN);
    if !p.at(R_PAREN) {
        loop {
            let start = p.position();
            pattern(p);
            if p.position() == start || !p.eat(COMMA) {
                break;
            }
        }
    }
    p.expect(R_PAREN);
    list.complete(p, PATTERN_LIST);
    m.complete(p, RECORD_PATTERN);
}

fn is_decimal(text: &str) -> bool {
    let decoded = crate::unicode::decode_unicode_escapes(text);
    let d = decoded.as_bytes();
    !(d.len() > 1 && d[0] == b'0')
}

fn unary(p: &mut Parser<'_>, ctx: Ctx) -> Option<CompletedMarker> {
    crate::parser::guarded(p, |p| unary_inner(p, ctx))
}

fn unary_inner(p: &mut Parser<'_>, ctx: Ctx) -> Option<CompletedMarker> {
    match p.current() {
        PLUS2 | MINUS2 | BANG | TILDE | PLUS | MINUS => {
            p.type_allowed_head = false;
            let m = p.start();
            let op = p.current();
            p.bump_any();
            if op == MINUS
                && matches!(p.current(), INT_LITERAL | LONG_LITERAL)
                && is_decimal(p.nth_text(0))
            {
                literal(p, true);
                let cm = m.complete(p, PREFIX_EXPR);
                let cm = term3_rest(p, cm);
                return Some(postfix(p, cm));
            }
            with_expr_completion(p, |p| unary(p, ctx));
            Some(m.complete(p, PREFIX_EXPR))
        }
        _ => primary(p, ctx),
    }
}

fn literal(p: &mut Parser<'_>, negated: bool) -> CompletedMarker {
    let kind = p.current();
    if !p.current_has_lex_error() {
        let text = p.nth_text(0);
        let error = match kind {
            INT_LITERAL => literals::int_literal_value(text, negated)
                .err()
                .map(|e| (e, "int")),
            LONG_LITERAL => literals::long_literal_value(text, negated)
                .err()
                .map(|e| (e, "long")),
            _ => None,
        };
        if let Some((e, ty)) = error {
            let range = p.current_range();
            match e {
                IntLiteralError::IllegalDigit { radix: 2, offset }
                    if !p.ecj && !matches!(p.javac, 1..22) =>
                {
                    let start = range.start() + merapi_span::TextSize::from(offset as u32 - 2);
                    let digit = merapi_span::TextRange::new(start, range.end());
                    p.push_error_force(digit, messages::ILLEGAL_DIGIT_IN_BINARY_LITERAL);
                }
                IntLiteralError::IllegalDigit { radix, offset } => {
                    let start = range.start() + merapi_span::TextSize::from(offset as u32);
                    let key = if radix == 2 {
                        messages::ILLEGAL_DIGIT_IN_BINARY_LITERAL
                    } else {
                        messages::ILLEGAL_DIGIT_IN_OCTAL_LITERAL
                    };
                    let r = merapi_span::TextRange::new(start, range.end().max(start));
                    p.push_error_force(r, key);
                }
                IntLiteralError::TooLarge | IntLiteralError::Malformed => {
                    let shown = if !p.ecj {
                        let digits = literals::int_literal_digits(text).digits;
                        if negated {
                            format!("-{digits}")
                        } else {
                            digits
                        }
                    } else {
                        text.to_string()
                    };
                    p.push_error_force_args(
                        range,
                        messages::INT_NUMBER_TOO_LARGE,
                        vec![shown, ty.to_string()],
                    );
                }
            }
        }
        let ferror = match kind {
            FLOAT_LITERAL => literals::float_literal_value(text)
                .err()
                .map(|e| (e, "float")),
            DOUBLE_LITERAL => literals::double_literal_value(text)
                .err()
                .map(|e| (e, "double")),
            _ => None,
        };
        if let Some((e, ty)) = ferror {
            let range = p.current_range();
            let key = match e {
                FloatLiteralError::TooLarge => Some(messages::FP_NUMBER_TOO_LARGE),
                FloatLiteralError::TooSmall => Some(messages::FP_NUMBER_TOO_SMALL),
                FloatLiteralError::Malformed => None,
            };
            if let Some(key) = key {
                p.push_error_force_args(range, key, vec![text.to_string(), ty.to_string()]);
            }
        }
    }
    let m = p.start();
    p.bump_any();
    m.complete(p, LITERAL)
}

fn primary(p: &mut Parser<'_>, ctx: Ctx) -> Option<CompletedMarker> {
    let type_allowed = std::mem::take(&mut p.type_allowed_head);
    let cm = match p.current() {
        LT => {
            let m = p.start();
            type_arguments(p, true);
            match p.current() {
                kind if type_allowed && p.errs_since(26) && !can_start_expr(kind) => {
                    return Some(m.complete(p, CLASS_TYPE));
                }
                THIS_KW | SUPER_KW => {
                    p.bump_any();
                    if arg_list(p) {
                        m.complete(p, METHOD_CALL)
                    } else {
                        m.complete(p, ERROR)
                    }
                }
                _ => {
                    p.error_here(messages::ILLEGAL_START_OF_EXPR);
                    p.term_done = !p.ecj;
                    m.complete(p, ERROR)
                }
            }
        }
        L_PAREN => match analyze_parens(p, ctx.no_lambda) {
            ParensResult::Cast => {
                let m = p.start();
                p.bump(L_PAREN);
                p.ecj_cast_head = p.ecj;
                let primitive = p.current().is_primitive_type() && p.nth_at(1, R_PAREN);
                let ty = parse_type(p);
                p.ecj_cast_head = false;
                if let Some(ty) = ty
                    && p.at(AMP)
                {
                    p.suspect_ecj(matches!(ty.kind(), PRIMITIVE_TYPE | ARRAY_TYPE));
                    let i = ty.precede(p);
                    while p.eat(AMP) {
                        parse_type(p);
                    }
                    i.complete(p, INTERSECTION_TYPE);
                }
                p.expect(R_PAREN);
                p.suspect_ecj(!primitive && matches!(p.current(), PLUS | MINUS | PLUS2 | MINUS2));
                with_expr_completion(p, |p| unary(p, ctx));
                return Some(m.complete(p, CAST_EXPR));
            }
            ParensResult::ExplicitLambda if p.ecj => {
                suspect_operand(p);
                return Some(lambda(p, true, true));
            }
            ParensResult::ImplicitLambda if p.ecj => {
                suspect_operand(p);
                return Some(lambda(p, true, false));
            }
            ParensResult::ExplicitLambda => lambda(p, true, true),
            ParensResult::ImplicitLambda => lambda(p, true, false),
            ParensResult::Parens => {
                let m = p.start();
                p.bump(L_PAREN);
                with_expr_completion(p, |p| expr(p, ctx));
                p.expect(R_PAREN);
                m.complete(p, PAREN_EXPR)
            }
        },
        THIS_KW => {
            let m = p.start();
            p.bump(THIS_KW);
            let cm = m.complete(p, THIS_EXPR);
            if p.at(L_PAREN) {
                ctor_call_from(p, cm)
            } else {
                cm
            }
        }
        SUPER_KW => {
            let m = p.start();
            p.bump(SUPER_KW);
            let cm = m.complete(p, SUPER_EXPR);
            super_suffix(p, cm)
        }
        INT_LITERAL | LONG_LITERAL | FLOAT_LITERAL | DOUBLE_LITERAL | CHAR_LITERAL
        | STRING_LITERAL | TEXT_BLOCK | TRUE_KW | FALSE_KW | NULL_KW => literal(p, false),
        TEMPLATE_BEGIN => {
            let m = p.start();
            p.error_here(messages::PROCESSOR_MISSING_FROM_STRING_TEMPLATE);
            string_template(p, m)
        }
        NEW_KW => creator(p),
        AT => {
            let start = p.current_range();
            if annotated_twice(p) {
                let m = p.start();
                type_annotations(p);
                primary(p, ctx);
                return Some(m.complete(p, ERROR));
            }
            let type_start = p.position();
            let (ty, groups) = if p.ecj {
                let (ty, groups) = super::types::collect_type_annotation_groups(p, parse_type);
                (ty?, groups)
            } else {
                (
                    match annotated_class_literal(p) {
                        true => class_literal_type(p),
                        false => parse_type(p)?,
                    },
                    Vec::new(),
                )
            };
            if p.at(DOT) && p.nth_at(1, CLASS_KW) {
                let m = ty.precede(p);
                p.bump(DOT);
                p.bump(CLASS_KW);
                if p.ecj {
                    super::types::report_illegal_type_annotations(p, &groups);
                } else {
                    let range = p.current_range();
                    p.push_error_force(range, messages::NO_ANNOTATIONS_ON_DOT_CLASS);
                }
                m.complete(p, CLASS_LITERAL)
            } else {
                if !p.at(COLON2) {
                    let selected = (type_start..p.position()).any(|i| p.kind_at(i) == DOT);
                    let suffix = matches!(p.current(), L_PAREN | L_BRACK | PLUS2 | MINUS2 | COLON2);
                    let at = if !p.ecj && selected && !suffix {
                        p.current_range()
                    } else {
                        start
                    };
                    p.push_error(at, messages::ILLEGAL_START_OF_EXPR, vec![]);
                }
                ty
            }
        }
        IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW => {
            if !ctx.no_lambda && p.nth_at(1, ARROW) {
                suspect_operand(p);
                let cm = lambda(p, false, false);
                if p.ecj {
                    return Some(cm);
                }
                cm
            } else {
                name_chain(p, type_allowed)
            }
        }
        kind if kind.is_primitive_type() => {
            let m = p.start();
            p.bump_any();
            let ty = m.complete(p, PRIMITIVE_TYPE);
            let (ty, groups) = match p.ecj {
                true => super::types::collect_type_annotation_groups(p, |p| dims_opt(p, ty)),
                false => (super::types::type_dims_opt(p, ty), Vec::new()),
            };
            if p.ecj && p.at(DOT) && p.nth_at(1, CLASS_KW) {
                super::types::report_illegal_type_annotations(p, &groups);
            }
            brackets_suffix(p, ty, type_allowed)
        }
        VOID_KW => {
            if p.nth_at(1, DOT) {
                let m = p.start();
                p.bump(VOID_KW);
                let ty = m.complete(p, VOID_TYPE);
                brackets_suffix(p, ty, type_allowed)
            } else if p.ecj {
                p.error_here(messages::ILLEGAL_START_OF_EXPR);
                return None;
            } else {
                let range = p.current_range();
                let m = p.start();
                p.bump(VOID_KW);
                p.push_error(range, messages::ILLEGAL_START_OF_EXPR, vec![]);
                return Some(m.complete(p, ERROR));
            }
        }
        SWITCH_KW => {
            let m = p.start();
            p.bump(SWITCH_KW);
            if !p.ecj {
                p.no_yield_statements = false;
            }
            par_expr(p);
            switch_block(p, true);
            p.term_done = !p.ecj;
            p.suspect_ecj(matches!(
                p.current(),
                DOT | L_BRACK | COLON2 | PLUS2 | MINUS2
            ));
            m.complete(p, SWITCH_EXPR)
        }
        _ => {
            p.error_here(messages::ILLEGAL_START_OF_EXPR);
            return None;
        }
    };
    if std::mem::take(&mut p.term_done) {
        return Some(cm);
    }
    let cm = term3_rest(p, cm);
    Some(postfix(p, cm))
}

fn suspect_operand(p: &mut Parser<'_>) {
    p.suspect_ecj(matches!(
        p.prev_kind(),
        PLUS | MINUS | STAR | SLASH | PERCENT | AMP | PIPE | CARET | AMP2 | PIPE2 | EQ2 | NEQ
    ));
}

fn postfix(p: &mut Parser<'_>, mut cm: CompletedMarker) -> CompletedMarker {
    while p.at(PLUS2) || p.at(MINUS2) {
        let m = cm.precede(p);
        let op = p.position();
        p.bump_any();
        cm = m.complete_op(p, POSTFIX_EXPR, op);
    }
    cm
}

fn annotated_twice(p: &Parser<'_>) -> bool {
    if p.ecj || p.errs_since(28) {
        return false;
    }
    let first = skip_annotations(p, 0);
    let mut n = first;
    while p.nth_at(n, IDENT) {
        n += 1;
        if p.nth_at(n, LT) {
            match scan_type_arguments(p, n) {
                Some(end) => n = end,
                None => return false,
            }
        }
        if !p.nth_at(n, DOT) {
            return false;
        }
        n += 1;
    }
    n > first && p.nth_at(n, AT)
}

fn annotated_class_literal(p: &Parser<'_>) -> bool {
    if p.ecj {
        return false;
    }
    let mut n = skip_annotations(p, 0);
    if !p.nth(n).is_primitive_type() {
        if !p.nth_at(n, IDENT) {
            return false;
        }
        while p.nth_at(n + 1, DOT) && p.nth_at(n + 2, IDENT) {
            n += 2;
        }
    }
    p.nth_at(n + 1, DOT) && p.nth_at(n + 2, CLASS_KW)
}

fn class_literal_type(p: &mut Parser<'_>) -> CompletedMarker {
    let m = p.start();
    type_annotations(p);
    let kind = match p.current().is_primitive_type() {
        true => PRIMITIVE_TYPE,
        false => CLASS_TYPE,
    };
    p.bump_any();
    let mut ty = m.complete(p, kind);
    while p.at(DOT) && p.nth_at(1, IDENT) {
        let m = ty.precede(p);
        p.bump(DOT);
        p.bump(IDENT);
        ty = m.complete(p, CLASS_TYPE);
    }
    ty
}

fn brackets_suffix(p: &mut Parser<'_>, ty: CompletedMarker, type_allowed: bool) -> CompletedMarker {
    if p.at(DOT) {
        let m = ty.precede(p);
        let op = p.position();
        p.bump(DOT);
        if !p.expect(CLASS_KW) && !p.ecj {
            if is_lax_ident(p.current()) {
                p.bump_any();
            }
            return m.complete(p, ERROR);
        }
        if !p.ecj && ty.kind() == ARRAY_TYPE && p.annotated_before(&ty, op) {
            p.error_here(messages::NO_ANNOTATIONS_ON_DOT_CLASS);
        }
        return m.complete_op(p, CLASS_LITERAL, op);
    }
    if !p.at(COLON2) && !type_allowed {
        p.error_here(messages::DOT_CLASS_EXPECTED);
    }
    ty
}

fn call_from(p: &mut Parser<'_>, cm: CompletedMarker) -> CompletedMarker {
    let m = p.reopen(cm);
    if arg_list(p) {
        m.complete(p, METHOD_CALL)
    } else {
        m.complete(p, ERROR)
    }
}

fn ctor_call_from(p: &mut Parser<'_>, cm: CompletedMarker) -> CompletedMarker {
    let saved_completion = p.arg_completion;
    let saved_insert = p.arg_insert;
    p.arg_completion = "BlockStatements";
    p.arg_insert = ") ;";
    let done = call_from(p, cm);
    p.arg_completion = saved_completion;
    p.arg_insert = saved_insert;
    done
}

struct Chain {
    inline: [CompletedMarker; 4],
    len: usize,
    extra: Option<Vec<CompletedMarker>>,
}

impl Chain {
    fn new(first: CompletedMarker) -> Chain {
        Chain {
            inline: [first; 4],
            len: 1,
            extra: None,
        }
    }

    fn push(&mut self, cm: CompletedMarker) {
        if let Some(v) = &mut self.extra {
            v.push(cm);
        } else if self.len < self.inline.len() {
            self.inline[self.len] = cm;
            self.len += 1;
        } else {
            let mut v = Vec::with_capacity(self.inline.len() * 2);
            v.extend_from_slice(&self.inline[..self.len]);
            v.push(cm);
            self.extra = Some(v);
        }
    }

    fn iter_mut(&mut self) -> &mut [CompletedMarker] {
        match &mut self.extra {
            Some(v) => v,
            None => &mut self.inline[..self.len],
        }
    }
}

fn retag_types(p: &mut Parser<'_>, chain: &mut Chain) {
    for cm in chain.iter_mut() {
        cm.change_kind(p, CLASS_TYPE);
    }
}

fn name_chain(p: &mut Parser<'_>, type_allowed: bool) -> CompletedMarker {
    let m = p.start();
    ident_or_error(p);
    let mut cm = m.complete(p, NAME_EXPR);
    let mut chain = Chain::new(cm);
    loop {
        match p.current() {
            L_BRACK => {
                if p.nth_at(1, R_BRACK) {
                    retag_types(p, &mut chain);
                    let (ty, groups) = if p.ecj {
                        super::types::collect_type_annotation_groups(p, |p| dims_opt(p, cm))
                    } else {
                        (dims_opt(p, cm), Vec::new())
                    };
                    if p.ecj && p.at(DOT) && p.nth_at(1, CLASS_KW) {
                        super::types::report_illegal_type_annotations(p, &groups);
                    }
                    return brackets_suffix(p, ty, type_allowed);
                }
                let m = cm.precede(p);
                let op = p.position();
                p.bump(L_BRACK);
                with_expr_completion(p, |p| expr(p, Ctx::default()));
                p.expect(R_BRACK);
                return m.complete_op(p, ARRAY_ACCESS, op);
            }
            AT if at_dims(p) => {
                retag_types(p, &mut chain);
                let (ty, groups) = if p.ecj {
                    super::types::collect_type_annotation_groups(p, |p| dims_opt(p, cm))
                } else {
                    (dims_opt(p, cm), Vec::new())
                };
                if p.ecj && p.at(DOT) && p.nth_at(1, CLASS_KW) {
                    super::types::report_illegal_type_annotations(p, &groups);
                }
                return brackets_suffix(p, ty, type_allowed);
            }
            AT if !p.nth_at(1, INTERFACE_KW) => {
                let start = p.current_range();
                let m = cm.precede(p);
                type_annotations(p);
                if p.at(L_BRACK) {
                    p.bump(L_BRACK);
                    expr(p, Ctx::default());
                    p.expect(R_BRACK);
                    p.push_error(start, messages::ILLEGAL_START_OF_EXPR, vec![]);
                    return m.complete(p, ARRAY_ACCESS);
                }
                p.push_error(start, messages::ILLEGAL_START_OF_EXPR, vec![]);
                p.term_done = !p.ecj;
                return m.complete(p, ERROR);
            }
            L_PAREN => return call_from(p, cm),
            DOT => match p.nth(1) {
                CLASS_KW => {
                    retag_types(p, &mut chain);
                    let m = cm.precede(p);
                    let op = p.position();
                    p.bump(DOT);
                    p.bump(CLASS_KW);
                    return m.complete_op(p, CLASS_LITERAL, op);
                }
                THIS_KW => {
                    let m = cm.precede(p);
                    let op = p.position();
                    p.bump(DOT);
                    p.bump(THIS_KW);
                    return m.complete_op(p, THIS_EXPR, op);
                }
                SUPER_KW => {
                    let m = cm.precede(p);
                    p.bump(DOT);
                    p.bump(SUPER_KW);
                    let sup = m.complete(p, SUPER_EXPR);
                    return super_suffix(p, sup);
                }
                NEW_KW => {
                    let m = cm.precede(p);
                    p.bump(DOT);
                    return inner_creator(p, m);
                }
                LT => {
                    let m = cm.precede(p);
                    p.bump(DOT);
                    type_arguments(p, true);
                    if p.at(SUPER_KW) || p.at(THIS_KW) {
                        p.bump_any();
                    } else {
                        ident_or_error(p);
                    }
                    if p.at(DOT) && p.nth_at(1, IDENT) {
                        let range = p.nth_range(1);
                        p.push_error(range, messages::ILLEGAL_START_OF_EXPR, vec![]);
                        return m.complete(p, FIELD_ACCESS);
                    }
                    if !p.ecj && !p.at(L_PAREN) {
                        p.error_here(messages::ILLEGAL_START_OF_EXPR);
                        return m.complete(p, FIELD_ACCESS);
                    }
                    if arg_list(p) {
                        return m.complete(p, METHOD_CALL);
                    }
                    return m.complete(p, ERROR);
                }
                STRING_LITERAL | TEXT_BLOCK | TEMPLATE_BEGIN if p.string_templates => {
                    let m = cm.precede(p);
                    p.bump(DOT);
                    return string_template(p, m);
                }
                AT if !p.ecj && !type_allowed && !annotated_type_prefix(p) => {
                    let m = cm.precede(p);
                    p.bump(DOT);
                    ident_or_error(p);
                    p.term_done = true;
                    return m.complete(p, ERROR);
                }
                AT | IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW => {
                    let m = cm.precede(p);
                    let op = p.position();
                    p.bump(DOT);
                    if p.ecj {
                        super::types::illegal_type_annotations(p);
                    } else {
                        type_annotations(p);
                    }
                    ident_or_error(p);
                    cm = m.complete_op(p, FIELD_ACCESS, op);
                    chain.push(cm);
                }
                _ => {
                    let m = cm.precede(p);
                    let op = p.position();
                    p.bump(DOT);
                    ident_or_error(p);
                    cm = m.complete_op(p, FIELD_ACCESS, op);
                    if p.ecj {
                        return cm;
                    }
                    chain.push(cm);
                }
            },
            LT => {
                let ecj_diamond = p.ecj && p.nth_at(1, GT) && !p.nth_at(2, GT);
                if ecj_diamond || is_parameterized_type_prefix(p, 0) {
                    retag_types(p, &mut chain);
                    let gt = p.nth_range(1);
                    let m = p.reopen(cm);
                    type_arguments(p, false);
                    cm = m.complete(p, CLASS_TYPE);
                    if ecj_diamond {
                        return ecj_diamond_reference(p, cm, gt);
                    }
                    return type_continuation(p, cm);
                }
                return cm;
            }
            _ => return cm,
        }
    }
}

fn annotated_type_prefix(p: &Parser<'_>) -> bool {
    p.errs_since(28) && is_parameterized_type_prefix(p, 1)
}

fn ecj_diamond_reference(
    p: &mut Parser<'_>,
    mut cm: CompletedMarker,
    gt: merapi_span::TextRange,
) -> CompletedMarker {
    let m = cm.precede(p);
    while p.at(DOT) && p.nth_at(1, IDENT) {
        let inner = cm.precede(p);
        p.bump(DOT);
        p.bump(IDENT);
        if p.at(LT) {
            type_arguments(p, false);
        }
        cm = inner.complete(p, CLASS_TYPE);
    }
    let dims = at_dims(p);
    dims_opt(p, cm);
    if p.at(DOT) && p.nth_at(1, CLASS_KW) {
        p.bump(DOT);
        p.bump(CLASS_KW);
        super::decls::push_expected_on(p, gt, ">", "byte");
    } else if dims {
        super::decls::push_expected_on(p, gt, ">", "byte");
    } else if p.at(COLON2) {
        let what = if p.nth_at(1, NEW_KW) {
            "Name"
        } else {
            "Expression"
        };
        p.push_error_force_args(
            gt,
            messages::INVALID_TOKEN,
            vec![">".to_string(), what.to_string()],
        );
    } else {
        p.push_error_force_args(
            gt,
            messages::INVALID_TOKEN,
            vec![">".to_string(), "Expression".to_string()],
        );
        return m.complete(p, ERROR);
    }
    if p.eat(COLON2) {
        if p.at(LT) {
            constructor_type_arguments(p);
        }
        if !p.eat(NEW_KW) {
            ident_or_error(p);
        }
    }
    m.complete(p, ERROR)
}

fn type_continuation(p: &mut Parser<'_>, mut cm: CompletedMarker) -> CompletedMarker {
    let key = match p.at(DOT) && !p.ecj {
        true => messages::ILLEGAL_START_OF_TYPE,
        false => messages::ILLEGAL_START_OF_EXPR,
    };
    while p.at(DOT) {
        let m = cm.precede(p);
        p.bump(DOT);
        if p.ecj || p.errs_since(28) {
            type_annotations(p);
        }
        ident_or_error(p);
        if p.at(LT) {
            type_arguments(p, false);
        }
        cm = m.complete(p, CLASS_TYPE);
    }
    let ty = match p.ecj {
        true => dims_opt(p, cm),
        false => super::types::type_dims_opt(p, cm),
    };
    if !p.at(COLON2) {
        let range = p.current_range();
        p.push_error(range, key, vec![]);
    }
    ty
}

fn super_suffix(p: &mut Parser<'_>, sup: CompletedMarker) -> CompletedMarker {
    match p.current() {
        L_PAREN => ctor_call_from(p, sup),
        COLON2 => sup,
        _ => {
            let m = sup.precede(p);
            p.expect(DOT);
            if p.at(LT) {
                type_arguments(p, true);
            }
            ident_or_error(p);
            if p.at(L_PAREN) {
                if arg_list(p) {
                    m.complete(p, METHOD_CALL)
                } else {
                    m.complete(p, ERROR)
                }
            } else {
                m.complete(p, FIELD_ACCESS)
            }
        }
    }
}

fn term3_rest(p: &mut Parser<'_>, mut cm: CompletedMarker) -> CompletedMarker {
    loop {
        match p.current() {
            L_BRACK => {
                let m = cm.precede(p);
                let op = p.position();
                p.bump(L_BRACK);
                with_expr_completion(p, |p| expr(p, Ctx::default()));
                p.expect(R_BRACK);
                cm = m.complete_op(p, ARRAY_ACCESS, op);
            }
            DOT => match p.nth(1) {
                LT => {
                    let m = cm.precede(p);
                    p.bump(DOT);
                    type_arguments(p, true);
                    if p.at(SUPER_KW) {
                        p.bump_any();
                    } else {
                        ident_or_error(p);
                    }
                    if arg_list(p) {
                        cm = m.complete(p, METHOD_CALL);
                    } else {
                        cm = m.complete(p, ERROR);
                    }
                }
                SUPER_KW => {
                    let m = cm.precede(p);
                    p.bump(DOT);
                    p.bump(SUPER_KW);
                    if arg_list(p) {
                        cm = m.complete(p, METHOD_CALL);
                    } else {
                        cm = m.complete(p, ERROR);
                    }
                }
                NEW_KW => {
                    let m = cm.precede(p);
                    p.bump(DOT);
                    cm = inner_creator(p, m);
                }
                STRING_LITERAL | TEXT_BLOCK | TEMPLATE_BEGIN if p.string_templates => {
                    let m = cm.precede(p);
                    p.bump(DOT);
                    cm = string_template(p, m);
                }
                _ => {
                    let m = cm.precede(p);
                    let op = p.position();
                    p.bump(DOT);
                    let named = ident_or_error(p);
                    if !named && !p.ecj {
                        p.eat(CLASS_KW);
                    }
                    cm = m.complete_op(p, FIELD_ACCESS, op);
                    if !named && !p.ecj && p.at(AT) {
                        return cm;
                    }
                    if p.at(L_PAREN) {
                        cm = call_from(p, cm);
                    }
                }
            },
            COLON2 => {
                let m = cm.precede(p);
                p.bump(COLON2);
                if p.at(LT) {
                    type_arguments(p, true);
                }
                if p.at(NEW_KW) {
                    p.suspect_ecj(!matches!(
                        cm.kind(),
                        NAME_EXPR | FIELD_ACCESS | CLASS_TYPE | ARRAY_TYPE | PRIMITIVE_TYPE
                    ));
                    p.bump(NEW_KW);
                } else {
                    ident_or_error(p);
                }
                cm = m.complete(p, METHOD_REF);
            }
            AT if !p.ecj => {
                let range = p.current_range();
                let m = cm.precede(p);
                super::types::type_annotations(p);
                cm = m.complete(p, ERROR);
                if !matches!(p.current(), L_BRACK | DOT | COLON2) {
                    p.push_error(range, messages::ILLEGAL_START_OF_EXPR, vec![]);
                    return cm;
                }
            }
            _ => return cm,
        }
    }
}

fn string_template(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    if p.at(TEMPLATE_BEGIN) {
        p.bump(TEMPLATE_BEGIN);
        loop {
            if !matches!(p.current(), TEMPLATE_MID | TEMPLATE_END | EOF) {
                expr(p, Ctx::default());
                if !matches!(p.current(), TEMPLATE_MID | TEMPLATE_END) {
                    p.expect(R_BRACE);
                    while !matches!(p.current(), TEMPLATE_MID | TEMPLATE_END | EOF) {
                        p.bump_any();
                    }
                }
            }
            match p.current() {
                TEMPLATE_MID => p.bump(TEMPLATE_MID),
                TEMPLATE_END => {
                    p.bump(TEMPLATE_END);
                    break;
                }
                _ => break,
            }
        }
    } else {
        p.bump_any();
    }
    m.complete(p, STRING_TEMPLATE)
}

fn lambda(p: &mut Parser<'_>, has_parens: bool, explicit: bool) -> CompletedMarker {
    let m = p.start();
    let unnamed_lambda = if explicit {
        ecj_unnamed_lambda_scan(p)
    } else {
        None
    };
    let before = BeforeLambda {
        cast: unnamed_lambda.is_some() && p.prev_kind() == R_PAREN,
        first_argument: unnamed_lambda.is_some()
            && p.prev_kind() == L_PAREN
            && p.nth_prev(2) == IDENT,
    };
    let mut mixed_params = None;
    if explicit {
        let open = p.current_range();
        let _ = formal_parameters(p, ParamCtx::Lambda, BodyKind::Class, None, false);
        if matches!(
            unnamed_lambda,
            Some(
                EcjUnnamedLambda::ElidedThenTyped { .. }
                    | EcjUnnamedLambda::NamedRefThenElided { .. }
            )
        ) {
            mixed_params = Some(open.cover(p.prev_range()));
        }
    } else {
        let params = p.start();
        if has_parens {
            p.bump(L_PAREN);
            if !p.at(R_PAREN) {
                loop {
                    let start_range = p.current_range();
                    let param = p.start();
                    if p.ecj {
                        ident_or_error(p);
                    } else if is_lax_ident(p.current()) {
                        let simple = matches!(p.current(), IDENT | UNDERSCORE) && !p.nth_at(1, DOT);
                        ident_or_error(p);
                        while p.eat(DOT) {
                            if !ident_or_error(p) {
                                break;
                            }
                        }
                        if !simple {
                            p.error_expected_at(start_range, &[IDENT]);
                        }
                    }
                    param.complete(p, PARAMETER);
                    if !p.eat(COMMA) {
                        break;
                    }
                }
            }
            p.expect(R_PAREN);
        } else {
            let param = p.start();
            ident_or_error(p);
            param.complete(p, PARAMETER);
        }
        params.complete(p, LAMBDA_PARAMETERS);
    }
    let repair = unnamed_lambda.map(|header| (header, p.current_range()));
    p.expect(ARROW);
    if p.at(L_BRACE) {
        block_named(p, "Block", "Block");
    } else {
        let body = with_expr_completion(p, |p| expr(p, Ctx::default()));
        if let Some(EcjUnnamedLambda::RefSuffixExpr { suffix, list }) = unnamed_lambda {
            let assignment = body.is_some_and(|cm| cm.kind() == ASSIGN_EXPR);
            let (range, expected) = if assignment {
                (list, "TypeElidedUnnamedFormalParameter")
            } else {
                (suffix, ")")
            };
            p.push_error_force_args(
                range,
                messages::EXPECTED_INSTEAD_TOKENS,
                vec![expected.to_string()],
            );
            if assignment {
                super::decls::push_insert_to_complete(p, p.prev_range(), ")", "Expression");
            }
        } else if let Some((
            EcjUnnamedLambda::PrimExprArrow { .. }
            | EcjUnnamedLambda::PrimMixedRefExpr { .. }
            | EcjUnnamedLambda::DisplacedRefThenPrim { .. },
            arrow,
        )) = repair
        {
            if body.is_some_and(|cm| matches!(cm.kind(), ASSIGN_EXPR | LAMBDA_EXPR)) {
                super::decls::push_invalid_token(p, arrow, "->", "(");
                super::decls::push_insert_to_complete(p, p.prev_range(), ")", "Expression");
            } else {
                super::decls::push_expected_on(p, arrow, "->", "-");
            }
        }
    }
    let cm = m.complete(p, LAMBDA_EXPR);
    if let Some((header, arrow)) = repair
        && let Some(params) = mixed_params
    {
        ecj_mixed_lambda_repair(p, header, params, arrow, before);
    }
    if let Some(unnamed) = unnamed_lambda
        && (p.prev_kind() == R_BRACE
            || matches!(
                unnamed,
                EcjUnnamedLambda::ScopedList { .. } | EcjUnnamedLambda::RefVarargsDelete { .. }
            ))
    {
        let anchor = if p.at(R_PAREN) {
            p.current_range()
        } else {
            p.prev_range()
        };
        for (inserted, completed) in unnamed.body_insertions() {
            p.push_error_force_args(
                anchor,
                messages::INSERT_TO_COMPLETE,
                vec![inserted.to_string(), completed.to_string()],
            );
        }
    }
    cm
}

#[derive(Clone, Copy)]
struct BeforeLambda {
    cast: bool,
    first_argument: bool,
}

fn ecj_mixed_lambda_repair(
    p: &mut Parser<'_>,
    header: EcjUnnamedLambda,
    params: merapi_span::TextRange,
    arrow: merapi_span::TextRange,
    before: BeforeLambda,
) {
    use super::decls::{
        push_delete_token, push_expected_on, push_insert_to_complete, push_invalid_token,
    };
    let block = p.prev_kind() == R_BRACE;
    let mut close = 0usize;
    let mut depth = 0u32;
    while p.at(COMMA) {
        match p.nth(close) {
            L_PAREN | L_BRACK | L_BRACE => depth += 1,
            R_PAREN | R_BRACK | R_BRACE if depth == 0 => break,
            R_PAREN | R_BRACK | R_BRACE => depth -= 1,
            SEMICOLON if depth == 0 => break,
            EOF => break,
            _ => {}
        }
        close += 1;
    }
    let argument = p.nth_at(close, R_PAREN);
    let whole = |p: &mut Parser<'_>| {
        p.push_error_force_args(
            params,
            messages::EXPECTED_INSTEAD_TOKENS,
            vec!["TypeElidedUnnamedFormalParameter".to_string()],
        );
    };
    match header {
        EcjUnnamedLambda::ElidedThenTyped { .. } if block && argument => whole(p),
        EcjUnnamedLambda::ElidedThenTyped { .. } if block => push_expected_on(p, arrow, "->", ";"),
        EcjUnnamedLambda::ElidedThenTyped { .. } if before.cast => {
            push_expected_on(p, arrow, "->", "-")
        }
        EcjUnnamedLambda::ElidedThenTyped { .. } => {
            push_invalid_token(p, arrow, "->", "AssignmentOperator")
        }
        EcjUnnamedLambda::NamedRefThenElided { .. } if !block && !argument => whole(p),
        EcjUnnamedLambda::NamedRefThenElided { .. } if !block && p.at(R_PAREN) => {
            push_invalid_token(p, arrow, "->", "AssignmentOperator");
            push_insert_to_complete(p, p.current_range(), ")", "Expression");
        }
        EcjUnnamedLambda::NamedRefThenElided { .. } => {
            let close_paren = merapi_span::TextRange::new(
                params.end() - merapi_span::TextSize::from(1),
                params.end(),
            );
            push_delete_token(p, close_paren, ")");
            let anchor = if argument {
                let mut last = close;
                while !matches!(p.nth(close + 1), SEMICOLON | L_BRACE | R_BRACE | EOF) {
                    close += 1;
                    if p.nth_at(close, R_PAREN) {
                        last = close;
                    }
                }
                p.nth_range(last)
            } else if close > 0 {
                p.nth_range(close - 1)
            } else {
                p.prev_range()
            };
            let last_statement =
                p.block_depth > 0 && p.nth_at(close, SEMICOLON) && p.nth_at(close + 1, R_BRACE);
            let last_call = p.nth_at(close + 1, SEMICOLON) && p.nth_at(close + 2, R_BRACE);
            let completed = if argument && before.first_argument && last_call {
                "ArgumentList"
            } else if argument || last_statement {
                "Expression"
            } else {
                "MethodInvocation"
            };
            push_insert_to_complete(p, anchor, ")", completed);
            push_insert_to_complete(p, anchor, ")", "Expression");
        }
        _ => {}
    }
}

fn creator(p: &mut Parser<'_>) -> CompletedMarker {
    let m = p.start();
    p.bump(NEW_KW);
    if p.at(LT) {
        constructor_type_arguments(p);
    }
    let t = p.start();
    let restricted = if p.ecj {
        super::types::restricted_here(p)
    } else {
        None
    };
    type_annotations(p);
    let kind = p.current();
    if kind.is_primitive_type() {
        p.bump_any();
        t.complete(p, PRIMITIVE_TYPE);
        return array_creator_rest(p, m);
    }
    if !matches!(kind, IDENT | UNDERSCORE) && p.ecj {
        p.error_expected(&[IDENT]);
        t.abandon(p);
        return m.complete(p, NEW_EXPR);
    }
    class_type_rest(p, t, true);
    super::types::report_restricted(p, restricted);
    if p.at(L_BRACK) || (p.at(AT) && at_dims_or_dim_expr(p)) {
        return array_creator_rest(p, m);
    }
    if !p.at(L_PAREN) {
        p.error_expected_here(&[L_PAREN, L_BRACK]);
        return m.complete(p, NEW_EXPR);
    }
    class_creator_rest(p, m)
}

fn at_dims_or_dim_expr(p: &Parser<'_>) -> bool {
    let n = super::types::skip_annotations(p, 0);
    p.nth_at(n, L_BRACK)
}

fn class_creator_rest(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    if !arg_list(p) {
        return m.complete(p, ERROR);
    }
    if p.at(L_BRACE) {
        class_body(p, &BodyCtx::anonymous());
    }
    m.complete(p, NEW_EXPR)
}

fn inner_creator(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    p.bump(NEW_KW);
    if p.at(LT) {
        constructor_type_arguments(p);
    }
    let t = p.start();
    type_annotations(p);
    ident_or_error(p);
    if p.at(LT) {
        super::types::diamond_type_arguments(p);
    }
    t.complete(p, CLASS_TYPE);
    class_creator_rest(p, m)
}

fn array_creator_rest(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    if !p.ecj && !p.at(L_BRACK) && !p.at(AT) {
        p.expect(L_BRACK);
        if !p.eat(R_BRACK) {
            expr(p, Ctx::default());
            p.expect(R_BRACK);
        }
    }
    if at_dims(p) {
        creation_dims(p);
        if p.at(L_BRACE) {
            array_initializer(p);
        } else {
            p.error_here(messages::ARRAY_DIMENSION_MISSING);
        }
        return m.complete(p, ARRAY_CREATION_EXPR);
    }
    while (p.at(L_BRACK) && !p.nth_at(1, R_BRACK)) || (p.at(AT) && at_dim_expr_after_annotations(p))
    {
        let d = p.start();
        type_annotations(p);
        p.bump(L_BRACK);
        with_expr_completion(p, |p| expr(p, Ctx::default()));
        p.expect(R_BRACK);
        d.complete(p, DIM_EXPR);
    }
    if at_dims(p) {
        creation_dims(p);
    }
    if p.at(L_BRACE) {
        p.error_here(messages::ARRAY_CREATION_BOTH_DIMENSION_AND_INITIALIZATION);
        array_initializer(p);
    }
    m.complete(p, ARRAY_CREATION_EXPR)
}

fn creation_dims(p: &mut Parser<'_>) {
    let d = p.start();
    while p.at(L_BRACK) || (p.at(AT) && at_dims_or_dim_expr(p)) {
        type_annotations(p);
        p.bump(L_BRACK);
        if !p.expect(R_BRACK) {
            break;
        }
    }
    d.complete(p, DIMS);
}

fn at_dim_expr_after_annotations(p: &Parser<'_>) -> bool {
    let n = super::types::skip_annotations(p, 0);
    p.nth_at(n, L_BRACK) && !p.nth_at(n + 1, R_BRACK)
}

pub(crate) fn arg_list(p: &mut Parser<'_>) -> bool {
    let m = p.start();
    if !p.ecj && !p.at(L_PAREN) {
        p.error_expected_here(&[L_PAREN]);
        m.complete(p, ARG_LIST);
        return true;
    }
    if !p.expect(L_PAREN) {
        m.complete(p, ARG_LIST);
        return true;
    }
    let completion = p.arg_completion;
    let insert = p.arg_insert;
    let broken_semi = |p: &Parser<'_>| p.ecj && !p.in_array_initializer && p.at(SEMICOLON);
    if broken_semi(p) {
        let range = p.prev_range();
        p.push_error_force_args(
            range,
            messages::INSERT_RPAREN_TO_COMPLETE,
            vec![completion.to_string(), insert.to_string()],
        );
        p.note_error(range);
        m.complete(p, ARG_LIST);
        return false;
    }
    if !p.at(R_PAREN) {
        let mut comma_range = None;
        loop {
            if let Some(range) = comma_range
                && broken_semi(p)
            {
                p.push_error_force_args(
                    range,
                    messages::EXPECTED,
                    vec![
                        ")".to_string(),
                        String::new(),
                        ",".to_string(),
                        ")".to_string(),
                    ],
                );
                p.note_error(range);
                m.complete(p, ARG_LIST);
                return false;
            }
            let start = p.position();
            let saved = p.arg_completion;
            p.arg_completion = "ArgumentList";
            expr(
                p,
                Ctx {
                    arg_expr: true,
                    ..Default::default()
                },
            );
            p.arg_completion = saved;
            if !p.eat(COMMA) {
                break;
            }
            comma_range = Some(p.prev_range());
            if p.ecj && p.position() == start + 1 && p.at(R_PAREN) {
                break;
            }
        }
    }
    p.arg_completion = completion;
    p.arg_insert = insert;
    if broken_semi(p) {
        let range = p.prev_range();
        p.push_error_force_args(
            range,
            messages::INSERT_RPAREN_TO_COMPLETE,
            vec![completion.to_string(), insert.to_string()],
        );
        p.note_error(range);
        m.complete(p, ARG_LIST);
        return false;
    }
    if p.eat(R_PAREN) {
        m.complete(p, ARG_LIST);
        return true;
    }
    p.expect_or(R_PAREN, &[R_PAREN, COMMA]);
    m.complete(p, ARG_LIST);
    true
}

pub(crate) fn variable_initializer(p: &mut Parser<'_>) {
    if p.at(L_BRACE) {
        crate::parser::guarded(p, array_initializer);
    } else {
        let saved = p.arg_completion;
        if !p.in_array_initializer {
            p.arg_completion = "VariableInitializer";
        }
        expr(p, Ctx::default());
        p.arg_completion = saved;
    }
}

pub(crate) fn array_initializer(p: &mut Parser<'_>) {
    let saved = p.in_array_initializer;
    p.in_array_initializer = true;
    if p.ecj {
        ecj_array_initializer(p);
        p.in_array_initializer = saved;
        return;
    }
    let m = p.start();
    p.bump(L_BRACE);
    if p.at(COMMA) {
        p.bump(COMMA);
    } else if !p.at(R_BRACE) {
        variable_initializer(p);
        while p.at(COMMA) {
            p.bump(COMMA);
            if p.at(R_BRACE) {
                break;
            }
            variable_initializer(p);
        }
    }
    p.expect(R_BRACE);
    m.complete(p, ARRAY_INITIALIZER);
    p.in_array_initializer = saved;
}

fn ecj_array_initializer(p: &mut Parser<'_>) {
    let m = p.start();
    p.bump(L_BRACE);
    if p.at(R_BRACE) {
        p.bump(R_BRACE);
    } else if p.at(EOF) {
        p.expect(R_BRACE);
    } else if p.at(COMMA) {
        if p.nth_at(1, R_BRACE) {
            p.bump(COMMA);
            p.bump(R_BRACE);
        } else if p.nth_at(1, COMMA) && p.nth_at(2, R_BRACE) {
            p.bump(COMMA);
            p.error_here(messages::DELETE_THIS_TOKEN);
            p.bump(COMMA);
            p.bump(R_BRACE);
        } else if p.nth_at(1, COMMA) {
            p.error_here_args(
                messages::INVALID_VARIABLE_INITIALIZER,
                vec!["VariableInitializers".to_string(), p.found_text()],
            );
            skip_ecj_to_close(p);
        } else {
            let deleted = p.nth(1);
            p.bump(COMMA);
            p.error_here(messages::DELETE_THIS_TOKEN);
            p.bump_any();
            skip_ecj_to_comma_or_close(p, usize::from(deleted == L_BRACE));
            if p.at(COMMA) {
                p.bump(COMMA);
                ecj_array_elements(p);
            } else if p.at(R_BRACE) {
                p.bump(R_BRACE);
            } else {
                p.expect(R_BRACE);
            }
        }
    } else {
        ecj_array_elements(p);
    }
    m.complete(p, ARRAY_INITIALIZER);
}

fn ecj_array_elements(p: &mut Parser<'_>) {
    let mut after_element = false;
    loop {
        if p.at(R_BRACE) {
            p.bump(R_BRACE);
            return;
        }
        if p.at(EOF) {
            p.expect(R_BRACE);
            return;
        }
        if after_element {
            if p.at(COMMA) {
                p.bump(COMMA);
                after_element = false;
                continue;
            }
            match ecj_missing_separator(p) {
                EcjSeparator::Element => after_element = false,
                EcjSeparator::AfterElement => {}
                EcjSeparator::Done => return,
            }
            continue;
        }
        if p.at(COMMA) {
            let mut run = 0;
            while p.nth_at(run, COMMA) {
                run += 1;
            }
            if run == 1 {
                p.error_here(messages::DELETE_THIS_TOKEN);
                p.bump(COMMA);
                continue;
            }
            p.error_here_args(
                messages::INVALID_VARIABLE_INITIALIZER,
                vec!["VariableInitializer".to_string(), p.found_text()],
            );
            skip_ecj_to_close(p);
            return;
        }
        let start = p.position();
        variable_initializer(p);
        if p.position() == start {
            skip_ecj_to_close(p);
            return;
        }
        after_element = true;
    }
}

enum EcjSeparator {
    Element,
    AfterElement,
    Done,
}

fn ecj_missing_separator(p: &mut Parser<'_>) -> EcjSeparator {
    let kind = p.current();
    if matches!(kind, L_BRACE | L_PAREN | NEW_KW) {
        let range = p.prev_range();
        let text = p.prev_text();
        p.push_error_force_args(
            range,
            messages::EXPECTED_AFTER_THIS_TOKEN,
            vec![text, ",".to_string()],
        );
        p.note_error(range);
        return EcjSeparator::Element;
    }
    if ecj_element_start(kind) {
        let next = p.nth(1);
        if next == COMMA || next == R_BRACE || !ecj_element_start(next) {
            p.error_here(messages::DELETE_THIS_TOKEN);
            p.bump_any();
            skip_ecj_to_comma_or_close(p, 0);
            return EcjSeparator::AfterElement;
        }
    }
    if kind == SEMICOLON && ecj_semicolon_closes_outer(p) {
        let range = p.prev_range();
        p.push_error_force(range, messages::INSERT_RBRACE_TO_COMPLETE_ARRAY_INITIALIZER);
        p.note_error(range);
        return EcjSeparator::Done;
    }
    p.error_expected_here(&[COMMA]);
    skip_ecj_to_close(p);
    EcjSeparator::Done
}

fn ecj_semicolon_closes_outer(p: &Parser<'_>) -> bool {
    let mut depth = 0usize;
    let mut n = 1;
    loop {
        match p.nth(n) {
            EOF => return true,
            L_BRACE => depth += 1,
            R_BRACE => {
                if depth == 0 {
                    return matches!(p.nth(n + 1), R_BRACE | EOF);
                }
                depth -= 1;
            }
            _ => {}
        }
        n += 1;
    }
}

fn ecj_element_start(kind: SyntaxKind) -> bool {
    kind.is_primitive_type()
        || matches!(
            kind,
            INT_LITERAL
                | LONG_LITERAL
                | FLOAT_LITERAL
                | DOUBLE_LITERAL
                | CHAR_LITERAL
                | STRING_LITERAL
                | TEXT_BLOCK
                | TRUE_KW
                | FALSE_KW
                | NULL_KW
                | IDENT
                | UNDERSCORE
                | ASSERT_KW
                | ENUM_KW
                | THIS_KW
                | SUPER_KW
                | VOID_KW
                | NEW_KW
                | SWITCH_KW
                | L_PAREN
                | L_BRACE
                | AT
                | LT
                | TEMPLATE_BEGIN
        )
}

fn skip_ecj_to_comma_or_close(p: &mut Parser<'_>, depth: usize) {
    let mut depth = depth;
    loop {
        let kind = p.current();
        if kind == EOF {
            return;
        }
        if depth == 0 && (kind == COMMA || kind == R_BRACE) {
            return;
        }
        if kind == L_BRACE {
            depth += 1;
        } else if kind == R_BRACE {
            depth -= 1;
        }
        p.bump_any();
    }
}

fn skip_ecj_to_close(p: &mut Parser<'_>) {
    let mut depth = 0usize;
    loop {
        let kind = p.current();
        if kind == EOF {
            return;
        }
        if kind == L_BRACE {
            depth += 1;
        } else if kind == R_BRACE {
            if depth == 0 {
                p.bump_any();
                return;
            }
            depth -= 1;
        }
        p.bump_any();
    }
}

pub(crate) fn element_value(p: &mut Parser<'_>) {
    crate::parser::guarded(p, element_value_inner)
}

fn element_value_inner(p: &mut Parser<'_>) {
    match p.current() {
        AT => {
            annotation(p);
        }
        L_BRACE => {
            let m = p.start();
            p.bump(L_BRACE);
            if p.at(COMMA) {
                p.bump(COMMA);
            } else if !p.at(R_BRACE) {
                element_value(p);
                while p.at(COMMA) {
                    p.bump(COMMA);
                    if p.at(R_BRACE) {
                        break;
                    }
                    let start = p.position();
                    element_value(p);
                    if p.ecj && p.position() == start {
                        break;
                    }
                }
            }
            p.expect_key(R_BRACE, messages::ANNOTATION_MISSING_ELEMENT_VALUE);
            m.complete(p, ELEMENT_VALUE_ARRAY);
        }
        _ => {
            p.annotation_value_seen = true;
            conditional(p, Ctx::default());
        }
    }
}

fn constructor_type_arguments(p: &mut Parser<'_>) {
    if !p.ecj && p.nth_at(1, QUESTION) {
        p.push_error(p.nth_range(1), messages::ILLEGAL_START_OF_TYPE, vec![]);
    }
    type_arguments(p, false);
}
