use super::decls::annotation;
use super::ident_or_error;
use crate::SyntaxKind::{self, *};
use crate::messages;
use crate::parser::{CompletedMarker, Marker, Parser};

pub(crate) fn type_annotations(p: &mut Parser<'_>) -> bool {
    if !p.at(AT) {
        return false;
    }
    let seen = p.annotation_value_seen;
    let any = type_annotations_inner(p);
    p.annotation_value_seen = seen;
    any
}

fn type_annotations_inner(p: &mut Parser<'_>) -> bool {
    let mut any = false;
    let group = (p.collect_type_annotation_groups > 0 && p.at(AT) && !p.nth_at(1, INTERFACE_KW))
        .then(|| p.current_range().start());
    if p.collect_type_annotations > 0 && p.at(AT) && !p.nth_at(1, INTERFACE_KW) {
        let range = p.current_range();
        p.type_annotation_starts.push(range);
    }
    while p.at(AT) && !p.nth_at(1, INTERFACE_KW) {
        annotation(p);
        any = true;
    }
    if let Some(start) = group
        && any
    {
        let end = p.prev_range().end();
        p.type_annotation_groups
            .push(merapi_span::TextRange::new(start, end));
    }
    any
}

pub(crate) fn collect_type_annotation_groups<R>(
    p: &mut Parser<'_>,
    f: impl FnOnce(&mut Parser<'_>) -> R,
) -> (R, Vec<merapi_span::TextRange>) {
    let start = p.type_annotation_groups.len();
    p.collect_type_annotation_groups += 1;
    let out = f(p);
    p.collect_type_annotation_groups -= 1;
    let groups = p.type_annotation_groups[start..].to_vec();
    p.type_annotation_groups.truncate(start);
    (out, groups)
}

pub(crate) fn report_illegal_type_annotations(
    p: &mut Parser<'_>,
    groups: &[merapi_span::TextRange],
) {
    for &range in groups {
        p.push_error_force(range, messages::TYPE_ANNOTATIONS_ILLEGAL_HERE);
    }
}

pub(crate) fn illegal_type_annotations(p: &mut Parser<'_>) -> bool {
    if !p.ecj || !p.at(AT) || p.nth_at(1, INTERFACE_KW) {
        return false;
    }
    let start = p.current_range().start();
    let any = type_annotations(p);
    if any {
        let end = p.prev_range().end();
        p.push_error_force(
            merapi_span::TextRange::new(start, end),
            messages::TYPE_ANNOTATIONS_ILLEGAL_HERE,
        );
    }
    any
}

pub(crate) fn fused_diamond_error(error: &crate::SyntaxError) -> bool {
    error.key == messages::EXPECTED_AFTER_THIS_TOKEN
        && error.args.len() == 2
        && error.args[0] == "<"
        && error.args[1] == "?"
}

pub(crate) fn parse_type(p: &mut Parser<'_>) -> Option<CompletedMarker> {
    let err_start = p.errors.len();
    let restricted = restricted_here(p);
    let mut ty = parse_type_unchecked(p);
    if p.ecj
        && let Some(ty) = &mut ty
        && p.errors[err_start..]
            .iter()
            .any(|(_, error)| fused_diamond_error(error))
    {
        ty.change_kind(p, ERROR);
    }
    let ty = ty;
    if ty.is_some() {
        let restricted = match (restricted, &ty) {
            (Some((name, release, range)), Some(ty)) if p.ecj && ty.kind() == ARRAY_TYPE => Some((
                name,
                release,
                merapi_span::TextRange::new(range.start(), p.node_range(ty).end()),
            )),
            other => other.0,
        };
        report_restricted(p, restricted);
    }
    ty
}

type Restricted = (&'static str, &'static str, merapi_span::TextRange);

pub(crate) struct RestrictedScan {
    pub(crate) name: &'static str,
    pub(crate) release: &'static str,
    pub(crate) first: merapi_span::TextRange,
    pub(crate) last: merapi_span::TextRange,
    pub(crate) last_index: usize,
    pub(crate) qualified: bool,
}

pub(crate) fn restricted_scan(p: &Parser<'_>, keep_var: bool) -> Option<RestrictedScan> {
    let mut n = skip_annotations(p, 0);
    let mut first = None;
    let mut last;
    let mut last_index;
    let mut last_restricted;
    let mut qualified = false;
    loop {
        if !matches!(p.nth(n), IDENT | UNDERSCORE) {
            return None;
        }
        let range = p.nth_range(n);
        if first.is_none() {
            first = Some(range);
        }
        last = range;
        last_index = n;
        last_restricted =
            super::decls::restricted_type_name(p, n).filter(|(name, _)| keep_var || *name != "var");
        let after = n + 1;
        if p.nth_at(after, LT) {
            return None;
        }
        if !p.nth_at(after, DOT) {
            break;
        }
        qualified = true;
        n = skip_annotations(p, after + 1);
    }
    let (name, release) = last_restricted?;
    if qualified && name == "yield" {
        return None;
    }
    Some(RestrictedScan {
        name,
        release,
        first: first?,
        last,
        last_index,
        qualified,
    })
}

pub(crate) fn restricted_here(p: &Parser<'_>) -> Option<Restricted> {
    if annotated_dims(p) {
        return None;
    }
    let scan = restricted_scan(p, !p.var_type_allowed && !p.ecj)?;
    if scan.qualified && !p.ecj {
        return None;
    }
    let range = if p.ecj {
        merapi_span::TextRange::new(p.current_range().start(), scan.last.end())
    } else if p.restricted_array_bracket && p.nth_at(scan.last_index + 1, L_BRACK) {
        p.nth_range(scan.last_index + 1)
    } else {
        scan.last
    };
    Some((scan.name, scan.release, range))
}

pub(crate) fn report_restricted(p: &mut Parser<'_>, restricted: Option<Restricted>) {
    if let Some((name, release, range)) = restricted {
        p.push_error(
            range,
            messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE,
            vec![name.into(), release.into()],
        );
    }
}

pub(crate) fn parse_type_unchecked(p: &mut Parser<'_>) -> Option<CompletedMarker> {
    crate::parser::guarded(p, parse_type_inner)
}

fn parse_type_inner(p: &mut Parser<'_>) -> Option<CompletedMarker> {
    let m = p.start();
    type_annotations(p);
    let ty = unannotated_type_in(p, m)?;
    Some(type_dims_opt(p, ty))
}

pub(crate) fn parse_type_or_void(p: &mut Parser<'_>) -> Option<CompletedMarker> {
    if p.at(VOID_KW) {
        let m = p.start();
        p.bump(VOID_KW);
        return Some(m.complete(p, VOID_TYPE));
    }
    parse_type_unchecked(p)
}

fn unannotated_type_in(p: &mut Parser<'_>, m: Marker) -> Option<CompletedMarker> {
    let kind = p.current();
    if kind.is_primitive_type() {
        p.bump_any();
        if p.at(DOT) && !p.ecj {
            while p.eat(DOT) {
                type_annotations(p);
                if !ident_or_error(p) {
                    p.eat(CLASS_KW);
                }
            }
            return Some(m.complete(p, ERROR));
        }
        return Some(m.complete(p, PRIMITIVE_TYPE));
    }
    match kind {
        IDENT | UNDERSCORE => Some(class_type_rest(p, m, false)),
        LT if !p.ecj => Some(misplaced_arguments(p, m)),
        SWITCH_KW if !p.ecj => {
            m.abandon(p);
            super::exprs::conditional(p, super::exprs::Ctx::default())
        }
        VOID_KW => {
            p.bump_any();
            Some(m.complete(p, VOID_TYPE))
        }
        ASSERT_KW | ENUM_KW if !p.ecj => Some(class_type_rest(p, m, false)),
        ASSERT_KW | ENUM_KW => {
            p.error_expected(&[IDENT]);
            p.bump_any();
            Some(m.complete(p, CLASS_TYPE))
        }
        _ => {
            p.error_here(messages::ILLEGAL_START_OF_TYPE);
            m.abandon(p);
            None
        }
    }
}

#[cold]
fn misplaced_arguments(p: &mut Parser<'_>, m: Marker) -> CompletedMarker {
    p.error_here(messages::ILLEGAL_START_OF_TYPE);
    type_arguments(p, true);
    if !p.errs_since(26) || super::exprs::can_start_expr(p.current()) {
        p.error_here(messages::ILLEGAL_START_OF_EXPR);
    }
    let cm = m.complete(p, ERROR);
    super::exprs::operators(p, cm)
}

pub(crate) fn class_type_rest(p: &mut Parser<'_>, m: Marker, diamond: bool) -> CompletedMarker {
    if p.at(IDENT) || p.ecj {
        p.bump_any();
    } else {
        ident_or_error(p);
    }
    let mut fused = false;
    let args = p.position();
    if p.at(LT) {
        fused = type_arguments_impl(p, false, diamond).kind() == ERROR;
    }
    let mut cm = m.complete_op(p, CLASS_TYPE, args);
    if fused {
        cm.change_kind(p, ERROR);
    }
    while p.at(DOT) && (!p.ecj || matches!(p.nth(1), IDENT | UNDERSCORE | AT)) {
        let m = cm.precede(p);
        let dot = p.position();
        p.bump(DOT);
        type_annotations(p);
        ident_or_error(p);
        fused = false;
        if p.at(LT) {
            fused = type_arguments_impl(p, false, diamond).kind() == ERROR;
        }
        cm = m.complete_op(p, CLASS_TYPE, dot);
        if fused {
            cm.change_kind(p, ERROR);
        }
    }
    cm
}

pub(crate) fn at_dims(p: &Parser<'_>) -> bool {
    if p.at(L_BRACK) && p.nth_at(1, R_BRACK) {
        return true;
    }
    if p.at(AT) {
        let n = skip_annotations(p, 0);
        return p.nth_at(n, L_BRACK) && p.nth_at(n + 1, R_BRACK);
    }
    false
}

pub(crate) fn dims_opt(p: &mut Parser<'_>, mut ty: CompletedMarker) -> CompletedMarker {
    let mut first = None;
    while at_dims(p) {
        if ty.kind() == VOID_TYPE && !p.ecj {
            break;
        }
        let m = ty.precede(p);
        type_annotations(p);
        let bracket = *first.get_or_insert(p.position());
        p.bump(L_BRACK);
        p.bump(R_BRACK);
        ty = match p.ecj {
            true => m.complete(p, ARRAY_TYPE),
            false => m.complete_op(p, ARRAY_TYPE, bracket),
        };
    }
    ty
}

pub(crate) fn type_dims_opt(p: &mut Parser<'_>, ty: CompletedMarker) -> CompletedMarker {
    let mut ty = dims_opt(p, ty);
    if p.at(AT) && !p.nth_at(1, INTERFACE_KW) {
        let n = skip_annotations(p, 0);
        if !p.nth_at(n, ELLIPSIS) && !p.nth_at(n, L_BRACK) {
            let range = p.current_range();
            let m = p.start();
            type_annotations(p);
            m.complete(p, ERROR);
            p.push_error(range, messages::ILLEGAL_START_OF_TYPE, vec![]);
        }
    } else if p.at(L_BRACK) && !p.nth_at(1, R_BRACK) && (ty.kind() != VOID_TYPE || p.ecj) {
        let m = ty.precede(p);
        let bracket = p.position();
        p.bump(L_BRACK);
        p.expect(R_BRACK);
        ty = m.complete_op(p, ARRAY_TYPE, bracket);
        if !p.ecj {
            return type_dims_opt(p, ty);
        }
    }
    ty
}

pub(crate) fn variable_dims(p: &mut Parser<'_>) {
    declarator_dims(p);
    if p.at(AT) && !p.ecj {
        let range = p.current_range();
        let m = p.start();
        let key = match p.annotation_value_seen {
            true => messages::ILLEGAL_START_OF_EXPR,
            false => messages::ILLEGAL_START_OF_TYPE,
        };
        type_annotations(p);
        m.complete(p, ERROR);
        p.push_error(range, key, vec![]);
    }
}

pub(crate) fn declarator_dims(p: &mut Parser<'_>) {
    if !at_dims(p) && (p.ecj || !p.at(L_BRACK)) {
        return;
    }
    let m = p.start();
    while at_dims(p) || !p.ecj && p.at(L_BRACK) {
        type_annotations(p);
        p.bump(L_BRACK);
        p.expect(R_BRACK);
    }
    m.complete(p, DIMS);
}

pub(crate) fn type_arguments(p: &mut Parser<'_>, allow_void: bool) -> CompletedMarker {
    type_arguments_impl(p, allow_void, false)
}

pub(crate) fn diamond_type_arguments(p: &mut Parser<'_>) -> CompletedMarker {
    type_arguments_impl(p, false, true)
}

fn type_arguments_impl(p: &mut Parser<'_>, allow_void: bool, diamond: bool) -> CompletedMarker {
    crate::parser::guarded(p, |p| type_arguments_inner(p, allow_void, diamond))
}

fn type_arguments_inner(p: &mut Parser<'_>, allow_void: bool, diamond: bool) -> CompletedMarker {
    let m = p.start();
    let cast_head = std::mem::take(&mut p.ecj_cast_head);
    p.bump(LT);
    if diamond && p.at(GT) {
        p.bump(GT);
        return m.complete(p, TYPE_ARGUMENTS);
    }
    if !diamond && p.ecj && p.at(GT) {
        let lt = p.prev_range();
        let joined = cast_head || (p.nth_at(1, GT) && p.is_joint(0));
        p.bump(GT);
        let mut cm = m.complete(p, TYPE_ARGUMENTS);
        if joined {
            p.push_error_force_args(
                lt,
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec!["<".into(), "?".into()],
            );
            cm.change_kind(p, ERROR);
        }
        return cm;
    }
    loop {
        if allow_void && !p.ecj && p.at(QUESTION) {
            p.error_here(messages::ILLEGAL_START_OF_TYPE);
            if !p.eat(COMMA) {
                break;
            }
            continue;
        }
        let wildcard = p.ecj && p.at(QUESTION);
        type_argument(p, allow_void);
        if p.ecj && !wildcard && (p.at(EXTENDS_KW) || p.at(SUPER_KW)) && ecj_separates_arguments(p)
        {
            super::exprs::replaced_token(p, ",");
            continue;
        }
        if !p.eat(COMMA) {
            break;
        }
    }
    if !p.eat(GT) {
        p.error_expected_here(&[GT, COMMA]);
    }
    m.complete(p, TYPE_ARGUMENTS)
}

#[cold]
fn ecj_separates_arguments(p: &mut Parser<'_>) -> bool {
    if p.in_method_body {
        return true;
    }
    let mut depth = 1;
    let mut n = 1;
    while depth > 0 && n < 60 {
        match p.nth(n) {
            LT => depth += 1,
            GT => depth -= 1,
            IDENT | DOT | COMMA | QUESTION | EXTENDS_KW | SUPER_KW | L_BRACK | R_BRACK => {}
            _ => return false,
        }
        n += 1;
    }
    let field = p.nth_at(n, IDENT) && matches!(p.nth(n + 1), SEMICOLON | EQ | COMMA);
    p.ecj_dropped_field |= field;
    field
}

fn requires_dimensions(p: &mut Parser<'_>, ty: &CompletedMarker, completed: &str) {
    if p.ecj && ty.kind() == PRIMITIVE_TYPE {
        let range = p.node_range(ty);
        p.push_error(
            range,
            messages::INSERT_TO_COMPLETE,
            vec!["Dimensions".into(), completed.into()],
        );
    }
}

#[inline(always)]
fn type_argument(p: &mut Parser<'_>, allow_void: bool) {
    let m = p.start();
    let restricted = restricted_here(p);
    type_annotations(p);
    if p.at(QUESTION) {
        p.bump(QUESTION);
        if p.at(EXTENDS_KW) || p.at(SUPER_KW) {
            p.bump_any();
            if let Some(ty) = parse_type(p) {
                requires_dimensions(p, &ty, "ReferenceType");
            }
        } else if !p.ecj && super::is_lax_ident(p.current()) {
            let range = p.prev_range();
            ident_or_error(p);
            p.push_error(
                range,
                messages::EXPECTED3,
                vec![">".into(), "extends".into(), "super".into()],
            );
        }
        m.complete(p, WILDCARD_TYPE);
        return;
    }
    if allow_void && p.at(VOID_KW) {
        p.bump_any();
        m.complete(p, VOID_TYPE);
        return;
    }
    if let Some(ty) = unannotated_type_in(p, m) {
        let ty = match p.ecj {
            true => dims_opt(p, ty),
            false => type_dims_opt(p, ty),
        };
        requires_dimensions(p, &ty, "ReferenceType");
        let restricted = match (restricted, &ty) {
            (Some((name, release, range)), ty) if p.ecj && ty.kind() == ARRAY_TYPE => Some((
                name,
                release,
                merapi_span::TextRange::new(range.start(), p.node_range(ty).end()),
            )),
            other => other.0,
        };
        report_restricted(p, restricted);
    }
}

pub(crate) fn type_parameters(p: &mut Parser<'_>) {
    let m = p.start();
    p.bump(LT);
    loop {
        type_parameter(p);
        if !p.eat(COMMA) {
            break;
        }
    }
    let shift = !p.ecj && p.is_joint(0) && matches!(p.nth(1), GT | EQ);
    if shift || !p.eat(GT) {
        if p.ecj {
            p.error_expected(&[GT, COMMA]);
        } else {
            p.error_expected(&[GT]);
        }
    }
    m.complete(p, TYPE_PARAMETERS);
}

fn type_bound(p: &mut Parser<'_>) -> bool {
    let err_start = p.errors.len();
    let Some(ty) = parse_type(p).filter(|_| p.ecj) else {
        return false;
    };
    requires_dimensions(p, &ty, "ArrayType");
    p.errors[err_start..]
        .iter()
        .any(|(_, error)| fused_diamond_error(error))
}

fn type_parameter(p: &mut Parser<'_>) {
    let m = p.start();
    type_annotations(p);
    if let Some((name, release)) = super::decls::restricted_type_name(p, 0) {
        let range = p.current_range();
        p.push_error(
            range,
            messages::RESTRICTED_TYPE_NOT_ALLOWED,
            vec![name.into(), release.into()],
        );
    }
    ident_or_error(p);
    if p.at(EXTENDS_KW) {
        let b = p.start();
        p.bump(EXTENDS_KW);
        let mut poisoned = type_bound(p);
        while p.eat(AMP) {
            poisoned |= type_bound(p);
        }
        let mut bound = b.complete(p, TYPE_BOUND);
        if poisoned {
            bound.change_kind(p, ERROR);
        }
    }
    m.complete(p, TYPE_PARAMETER);
}

pub(crate) fn qualident_list(p: &mut Parser<'_>, allow_annotations: bool) {
    loop {
        let err_start = p.errors.len();
        let entry_start = p.current_range().start();
        let m = p.start();
        if allow_annotations {
            type_annotations(p);
        }
        let mut last_restricted =
            super::decls::restricted_type_name(p, 0).filter(|(name, _)| *name != "var");
        ident_or_error(p);
        if p.ecj && p.at(LT) {
            type_arguments(p, false);
        }
        let mut cm = m.complete(p, CLASS_TYPE);
        while p.at(DOT) {
            let m = cm.precede(p);
            p.bump(DOT);
            if allow_annotations {
                type_annotations(p);
            }
            last_restricted =
                super::decls::restricted_type_name(p, 0).filter(|(name, _)| *name != "var");
            ident_or_error(p);
            if p.ecj && p.at(LT) {
                type_arguments(p, false);
            }
            cm = m.complete(p, CLASS_TYPE);
        }
        if p.ecj
            && p.errors[err_start..]
                .iter()
                .any(|(_, error)| fused_diamond_error(error))
        {
            cm.change_kind(p, ERROR);
        }
        if p.ecj
            && let Some((name, release)) = last_restricted
        {
            p.push_error(
                merapi_span::TextRange::new(entry_start, p.prev_end()),
                messages::RESTRICTED_TYPE_NOT_ALLOWED_HERE,
                vec![name.into(), release.into()],
            );
        }
        if !p.eat(COMMA) {
            break;
        }
    }
}

pub(crate) fn type_list(p: &mut Parser<'_>) {
    parse_type(p);
    while p.eat(COMMA) {
        parse_type(p);
    }
}

pub(crate) fn skip_annotation(p: &Parser<'_>, n: usize) -> usize {
    let mut n = n + 1;
    if p.nth_at(n, IDENT) || p.nth(n).is_contextual_keyword() {
        n += 1;
    }
    while p.nth_at(n, DOT) && p.nth_at(n + 1, IDENT) {
        n += 2;
    }
    if p.nth_at(n, L_PAREN) {
        let mut depth = 0usize;
        loop {
            match p.nth(n) {
                EOF => return n,
                L_PAREN => depth += 1,
                R_PAREN => {
                    depth -= 1;
                    if depth == 0 {
                        return n + 1;
                    }
                }
                _ => {}
            }
            n += 1;
        }
    }
    n
}

pub(crate) fn annotated_dims(p: &Parser<'_>) -> bool {
    p.restricted_array_bracket && p.nth_at(1, AT) && p.nth_at(skip_annotations(p, 1), L_BRACK)
}

pub(crate) fn skip_annotations(p: &Parser<'_>, mut n: usize) -> usize {
    while p.nth_at(n, AT) && !p.nth_at(n + 1, INTERFACE_KW) {
        n = skip_annotation(p, n);
    }
    n
}

fn javac_skip_annotation(p: &Parser<'_>, lookahead: usize) -> usize {
    let mut lookahead = lookahead + 1;
    while p.nth_at(lookahead + 1, DOT) {
        lookahead += 2;
    }
    if p.nth_at(lookahead + 1, L_PAREN) {
        lookahead += 1;
        let mut nesting = 0i32;
        loop {
            match p.nth(lookahead) {
                EOF => return lookahead,
                L_PAREN => nesting += 1,
                R_PAREN => {
                    nesting -= 1;
                    if nesting == 0 {
                        return lookahead;
                    }
                }
                _ => {}
            }
            lookahead += 1;
        }
    }
    lookahead
}

pub(crate) fn scan_type_arguments(p: &Parser<'_>, n: usize) -> Option<usize> {
    crate::parser::grown(|| scan_type_arguments_inner(p, n))
}

fn scan_type_arguments_inner(p: &Parser<'_>, mut n: usize) -> Option<usize> {
    n += 1;
    if p.nth_at(n, GT) {
        return Some(n + 1);
    }
    loop {
        n = skip_annotations(p, n);
        if p.nth_at(n, QUESTION) {
            n += 1;
            if p.nth_at(n, EXTENDS_KW) || p.nth_at(n, SUPER_KW) {
                n = scan_type(p, n + 1)?;
            }
        } else {
            n = scan_type(p, n)?;
        }
        match p.nth(n) {
            COMMA => n += 1,
            GT => return Some(n + 1),
            _ => return None,
        }
    }
}

pub(crate) fn scan_type(p: &Parser<'_>, n: usize) -> Option<usize> {
    Some(scan_dimensions(p, scan_base_type(p, n)?))
}

fn scan_dimensions(p: &Parser<'_>, mut n: usize) -> usize {
    loop {
        let after = skip_annotations(p, n);
        if p.nth_at(after, L_BRACK) && p.nth_at(after + 1, R_BRACK) {
            n = after + 2;
        } else {
            break;
        }
    }
    n
}

fn scan_base_type(p: &Parser<'_>, n: usize) -> Option<usize> {
    let mut n = skip_annotations(p, n);
    let kind = p.nth(n);
    if kind.is_primitive_type() {
        n += 1;
    } else if kind == IDENT || (kind == UNDERSCORE && (p.ecj || p.source_level < 9)) {
        n += 1;
        if p.nth_at(n, LT) {
            n = scan_type_arguments(p, n)?;
        }
        while p.nth_at(n, DOT) {
            let after = skip_annotations(p, n + 1);
            let kind = p.nth(after);
            if kind != IDENT && !(kind == UNDERSCORE && (p.ecj || p.source_level < 9)) {
                break;
            }
            n = after + 1;
            if p.nth_at(n, LT) {
                n = scan_type_arguments(p, n)?;
            }
        }
    } else {
        return None;
    }
    Some(n)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ParensResult {
    Cast,
    ExplicitLambda,
    ImplicitLambda,
    Parens,
}

fn lax(kind: SyntaxKind) -> bool {
    super::is_lax_ident(kind)
}

#[derive(Clone, Copy)]
pub(crate) enum EcjUnnamedLambda {
    Prim {
        span_start: merapi_span::TextSize,
        final_range: Option<merapi_span::TextRange>,
    },
    Ref {
        final_range: Option<merapi_span::TextRange>,
    },
    RefVarargsDelete {
        range: merapi_span::TextRange,
    },
    RefVarargsExpected {
        span_start: merapi_span::TextSize,
    },
    PrimMixedRefExpected {
        span_start: merapi_span::TextSize,
        comma_range: merapi_span::TextRange,
    },
    DeclFallback {
        annotation_range: Option<merapi_span::TextRange>,
        comma_delete: Option<merapi_span::TextRange>,
    },
    ElidedWithModifiers,
    WholeListExpr,
    RefSuffixExpr {
        suffix: merapi_span::TextRange,
        list: merapi_span::TextRange,
    },
    ScopedList {
        expected_start: merapi_span::TextSize,
        insert_bracket: bool,
    },
    MultiPrimUnnamedThenNamed {
        first_last: merapi_span::TextRange,
        comma: merapi_span::TextRange,
        second_type: merapi_span::TextRange,
        second_name: merapi_span::TextRange,
        annotated_second: bool,
        expr_body: bool,
    },
    NamedPrimThenUnnamedRef {
        first_off: usize,
        first_type: merapi_span::TextRange,
        comma: merapi_span::TextRange,
        second_last: merapi_span::TextRange,
        expr_body: bool,
    },
    RefUnnamedThenPrim {
        comma: merapi_span::TextRange,
        expr_body: bool,
    },
    ElidedThenTyped {
        comma: merapi_span::TextRange,
    },
    NamedRefThenElided {
        token_off: usize,
        token: merapi_span::TextRange,
    },
    PrimMixedRefExpr {
        comma: merapi_span::TextRange,
    },
    PrimExprArrow {
        final_range: Option<merapi_span::TextRange>,
    },
    DisplacedRefThenPrim {
        displaced: merapi_span::TextRange,
        token_off: usize,
        token: merapi_span::TextRange,
        second_start: merapi_span::TextSize,
        expr_body: bool,
    },
    NamedPrimThenRefFallback {
        eq: merapi_span::TextRange,
        second_last: merapi_span::TextRange,
    },
    MultiFinalPrimHead {
        misplaced: merapi_span::TextRange,
        first_type: merapi_span::TextRange,
        final_range: merapi_span::TextRange,
        expr_body: bool,
    },
}

impl EcjUnnamedLambda {
    pub(crate) fn body_insertions(self) -> &'static [(&'static str, &'static str)] {
        match self {
            EcjUnnamedLambda::Prim { .. }
            | EcjUnnamedLambda::RefVarargsDelete { .. }
            | EcjUnnamedLambda::RefVarargsExpected { .. }
            | EcjUnnamedLambda::PrimMixedRefExpected { .. }
            | EcjUnnamedLambda::DisplacedRefThenPrim {
                expr_body: false, ..
            } => &[(")", "Expression")],
            EcjUnnamedLambda::ScopedList {
                insert_bracket: true,
                ..
            } => &[("]", "Expression"), (")", "Expression")],
            EcjUnnamedLambda::ScopedList {
                insert_bracket: false,
                ..
            } => &[(")", "Expression")],
            _ => &[],
        }
    }
}

struct MixParam {
    type_start: usize,
    type_end: usize,
    prim: bool,
    has_at: bool,
    has_final: bool,
    final_range: Option<merapi_span::TextRange>,
    varargs: bool,
    dims: usize,
    marker_dimension: Option<usize>,
    ref_suffix: Option<usize>,
    generic: bool,
    dot: bool,
    name: Option<merapi_span::TextRange>,
    next: usize,
}

fn mix_param(p: &Parser<'_>, pos: usize) -> Option<MixParam> {
    let mut i = pos;
    let mut has_at = false;
    let mut has_final = false;
    let mut final_range = None;
    loop {
        if p.nth_at(i, AT) {
            has_at = true;
            i = skip_annotation(p, i);
        } else if p.nth_at(i, FINAL_KW) {
            has_final = true;
            final_range = Some(p.nth_range(i));
            i += 1;
        } else {
            break;
        }
    }
    let type_start = i;
    let prim = p.nth(i).is_primitive_type() || p.nth(i) == VOID_KW;
    let mut varargs = false;
    let mut dims = 0usize;
    let mut marker_dimension = None;
    let mut ref_suffix = None;
    let mut generic = false;
    let mut dot = false;
    let type_end;
    if prim {
        i += 1;
        loop {
            let j = skip_annotations(p, i);
            if p.nth_at(j, ELLIPSIS) {
                varargs = true;
                i = j + 1;
                break;
            }
            if p.nth_at(j, L_BRACK) && p.nth_at(j + 1, R_BRACK) {
                dims += 1;
                i = j + 2;
            } else {
                i = j;
                break;
            }
        }
        type_end = i;
    } else if p.nth(i) == IDENT {
        let base = scan_base_type(p, i)?;
        let end = scan_dimensions(p, base);
        marker_dimension = p.nth_at(base, AT).then_some(base);
        let mut angle = 0i32;
        for k in i..end {
            match p.nth(k) {
                LT => {
                    ref_suffix.get_or_insert(k);
                    angle += 1;
                    generic = true;
                }
                GT => angle -= 1,
                DOT if angle == 0 => dot = true,
                L_BRACK if k >= base => dims += 1,
                AT | L_PAREN if k > base => marker_dimension = None,
                _ => {}
            }
        }
        if base < end {
            ref_suffix.get_or_insert(base);
        }
        type_end = end;
        i = end;
        if p.nth_at(i, ELLIPSIS) {
            varargs = true;
            i += 1;
        }
    } else {
        return None;
    }
    let name = if matches!(p.nth(i), IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW | THIS_KW) {
        let range = p.nth_range(i);
        i += 1;
        Some(range)
    } else {
        None
    };
    if !matches!(p.nth(i), COMMA | R_PAREN) {
        return None;
    }
    Some(MixParam {
        type_start,
        type_end,
        prim,
        has_at,
        has_final,
        final_range,
        varargs,
        dims,
        marker_dimension,
        ref_suffix,
        generic,
        dot,
        name,
        next: i,
    })
}

fn list_repair(p: &Parser<'_>, close: usize, first: &MixParam) -> EcjUnnamedLambda {
    let body = close + 2;
    if !p.nth_at(body, L_BRACE) && p.nth_at(body + 1, SEMICOLON) {
        return EcjUnnamedLambda::WholeListExpr;
    }
    if first.varargs && !first.prim && first.type_end == first.type_start + 1 {
        return EcjUnnamedLambda::RefVarargsDelete {
            range: merapi_span::TextRange::new(
                p.nth_range(first.type_end).start(),
                p.nth_range(close).end(),
            ),
        };
    }
    let plain = first.dims == 1 && first.ref_suffix.is_some_and(|k| p.nth_at(k, L_BRACK));
    if !plain
        && !p.nth_at(body, L_BRACE)
        && let Some(suffix) = first.ref_suffix
    {
        return EcjUnnamedLambda::RefSuffixExpr {
            suffix: merapi_span::TextRange::new(
                p.nth_range(suffix).start(),
                p.nth_range(close + 1).end(),
            ),
            list: merapi_span::TextRange::new(p.nth_range(1).start(), p.nth_range(close).end()),
        };
    }
    EcjUnnamedLambda::ScopedList {
        expected_start: p
            .nth_range(if plain { first.type_end - 1 } else { 1 })
            .start(),
        insert_bracket: plain,
    }
}

fn ecj_mixed_lambda_scan(p: &Parser<'_>) -> Option<EcjUnnamedLambda> {
    if !p.ecj || !p.nth_at(0, L_PAREN) {
        return None;
    }
    let first = mix_param(p, 1)?;
    if p.nth_at(first.next, R_PAREN) {
        if !p.nth_at(first.next + 1, ARROW) {
            return None;
        }
        let expr_body = !p.nth_at(first.next + 2, L_BRACE);
        if first.has_at || first.has_final || !first.varargs || first.name.is_some() {
            return None;
        }
        if expr_body || !first.prim && first.dims > 0 {
            return Some(list_repair(p, first.next, &first));
        }
        return None;
    }
    if !p.nth_at(first.next, COMMA) {
        return None;
    }
    let second = mix_param(p, first.next + 1)?;
    if !p.nth_at(second.next, R_PAREN) || !p.nth_at(second.next + 1, ARROW) {
        return None;
    }
    let expr_body = !p.nth_at(second.next + 2, L_BRACE);
    let first_last = p.nth_range(first.type_end - 1);
    let second_last = p.nth_range(second.type_end - 1);
    let comma = p.nth_range(first.next);
    if first.prim
        && !first.has_final
        && !first.varargs
        && first.name.is_none()
        && !second.prim
        && second.name.is_some()
        && !second.has_final
        && !second.varargs
        && !second.dot
        && !second.generic
        && second.dims == 0
    {
        return Some(EcjUnnamedLambda::MultiPrimUnnamedThenNamed {
            first_last,
            comma,
            second_type: second_last,
            second_name: second.name?,
            annotated_second: second.has_at,
            expr_body,
        });
    }
    if first.prim
        && first.name.is_some()
        && !first.has_at
        && !first.has_final
        && first.dims == 0
        && !first.varargs
        && !second.prim
        && second.name.is_none()
        && !second.has_at
        && !second.has_final
        && !second.varargs
        && !second.dot
        && !second.generic
    {
        return Some(EcjUnnamedLambda::NamedPrimThenUnnamedRef {
            first_off: first.type_start,
            first_type: p.nth_range(first.type_start),
            comma,
            second_last,
            expr_body,
        });
    }
    if !first.prim
        && first.name.is_none()
        && !first.has_at
        && !first.has_final
        && !first.varargs
        && first.dims == 0
        && !first.generic
        && second.prim
        && !second.has_at
        && !second.has_final
        && !second.varargs
        && second.dims == 0
    {
        if second.name.is_some() {
            return Some(EcjUnnamedLambda::ElidedThenTyped { comma });
        }
        return Some(EcjUnnamedLambda::RefUnnamedThenPrim { comma, expr_body });
    }
    let elided = |param: &MixParam| {
        !param.prim
            && param.name.is_none()
            && !param.has_at
            && !param.has_final
            && !param.varargs
            && param.dims == 0
            && !param.generic
            && !param.dot
    };
    if elided(&first) && second.name.is_some() && !second.varargs && !second.generic {
        return Some(EcjUnnamedLambda::ElidedThenTyped { comma });
    }
    if elided(&second)
        && !first.prim
        && first.name.is_some()
        && !first.has_at
        && !first.has_final
        && !first.varargs
        && first.dims == 0
        && !first.generic
    {
        return Some(EcjUnnamedLambda::NamedRefThenElided {
            token_off: first.type_end - 1,
            token: first_last,
        });
    }
    if !first.prim
        && first.name.is_none()
        && !first.has_final
        && !first.varargs
        && (first.dims > 0 || first.generic)
        && second.prim
        && second.name.is_none()
        && !second.has_at
        && !second.has_final
        && !second.varargs
        && second.dims == 0
    {
        if !first.generic
            && let Some(at) = first.marker_dimension
        {
            return Some(EcjUnnamedLambda::DisplacedRefThenPrim {
                displaced: merapi_span::TextRange::new(p.nth_range(1).start(), comma.end()),
                token_off: at,
                token: p.nth_range(at),
                second_start: p.nth_range(second.type_start).start(),
                expr_body,
            });
        }
        return Some(list_repair(p, second.next, &first));
    }
    if first.prim
        && first.name.is_none()
        && !first.has_final
        && first.dims == 0
        && !first.varargs
        && !second.prim
        && second.name.is_none()
        && !second.has_at
        && !second.has_final
        && !second.varargs
        && expr_body
    {
        return Some(EcjUnnamedLambda::PrimMixedRefExpr { comma });
    }
    if first.prim
        && first.name.is_none()
        && !first.has_final
        && !first.varargs
        && second.prim
        && second.name.is_none()
        && !second.has_at
        && !second.has_final
        && !second.varargs
        && second.dims == 0
        && expr_body
    {
        return Some(list_repair(p, second.next, &first));
    }
    if !first.prim
        && first.name.is_some()
        && !first.has_at
        && !first.has_final
        && !first.varargs
        && first.dims == 0
        && !first.generic
        && second.prim
        && second.name.is_none()
        && !second.has_at
        && !second.has_final
        && !second.varargs
        && second.dims == 0
    {
        let displaced =
            merapi_span::TextRange::new(p.nth_range(first.type_start).start(), comma.end());
        return Some(EcjUnnamedLambda::DisplacedRefThenPrim {
            displaced,
            token_off: first.type_end - 1,
            token: first_last,
            second_start: p.nth_range(second.type_start).start(),
            expr_body,
        });
    }
    if first.prim
        && first.name.is_some()
        && !first.has_at
        && !first.has_final
        && first.dims == 0
        && !first.varargs
        && !second.prim
        && second.name.is_none()
        && !second.has_final
        && !second.varargs
        && second.dims == 0
        && (second.has_at || second.dot || second.generic)
        && p.prev_kind() == EQ
    {
        return Some(EcjUnnamedLambda::NamedPrimThenRefFallback {
            eq: p.prev_range(),
            second_last,
        });
    }
    if first.prim
        && first.has_final
        && !first.has_at
        && first.name.is_none()
        && first.dims == 0
        && !first.varargs
        && !second.has_at
        && second.dims == 0
        && (!second.varargs || second.prim)
        && (second.prim || (!second.dot && !second.generic))
        && (second.prim || second.name.is_none())
        && p.block_depth > 0
        && p.prev_kind() == EQ
        && p.nth_prev(2) == IDENT
        && p.nth_prev(3) == IDENT
    {
        let misplaced =
            merapi_span::TextRange::new(p.nth_prev_range(3).start(), p.nth_range(0).end());
        return Some(EcjUnnamedLambda::MultiFinalPrimHead {
            misplaced,
            first_type: p.nth_range(first.type_start),
            final_range: first.final_range?,
            expr_body,
        });
    }
    None
}

pub(crate) fn ecj_unnamed_lambda_scan(p: &Parser<'_>) -> Option<EcjUnnamedLambda> {
    if !p.ecj || !p.nth_at(0, L_PAREN) {
        return None;
    }
    if let Some(special) = ecj_mixed_lambda_scan(p) {
        return Some(special);
    }
    let mut pos = 1usize;
    let mut count = 0usize;
    let mut all_prim = true;
    let mut all_simple = true;
    let mut any_mods_simple = false;
    let mut any_at_final = false;
    let mut first_span_start = None;
    let mut first_final_range = None;
    let mut first_has_at = false;
    let mut first_has_final = false;
    let mut first_type_tokens = 0usize;
    let mut first_prim = false;
    let mut ref_varargs = None;
    let mut first_prim_unnamed = false;
    let mut first_comma_range = None;
    let mut second_ref_unnamed = false;
    let mut second_name_like = false;
    let mut decl_fallback = false;
    let mut fallback_annotation = None;
    loop {
        let param_start = pos;
        let mut i = pos;
        let mut has_at = false;
        let mut has_final = false;
        let mut final_range = None;
        let mut at_range = None;
        loop {
            if p.nth_at(i, AT) {
                has_at = true;
                let j = skip_annotation(p, i);
                if at_range.is_none() {
                    at_range = Some(merapi_span::TextRange::new(
                        p.nth_range(i).start(),
                        p.nth_range(j - 1).end(),
                    ));
                }
                i = j;
            } else if p.nth_at(i, FINAL_KW) {
                has_final = true;
                final_range = Some(p.nth_range(i));
                i += 1;
            } else {
                break;
            }
        }
        let type_start = i;
        let tok = p.nth(i);
        let mut varargs = false;
        let mut simple_ident = false;
        let prim = if tok.is_primitive_type() || tok == VOID_KW {
            i += 1;
            loop {
                let j = skip_annotations(p, i);
                if p.nth_at(j, ELLIPSIS) {
                    varargs = true;
                    i = j + 1;
                    break;
                }
                if p.nth_at(j, L_BRACK) && p.nth_at(j + 1, R_BRACK) {
                    i = j + 2;
                } else {
                    break;
                }
            }
            true
        } else if tok == IDENT {
            if matches!(p.nth(i + 1), COMMA | R_PAREN) {
                simple_ident = true;
                i += 1;
            } else {
                i = scan_type(p, type_start)?;
                if p.nth_at(i, ELLIPSIS) {
                    let simple = i == type_start + 1;
                    let dims = (type_start..i).any(|k| p.nth_at(k, L_BRACK));
                    let ellipsis = p.nth_range(i);
                    i += 1;
                    varargs = true;
                    if !has_at && !has_final {
                        if dims {
                            return None;
                        }
                        ref_varargs = Some((simple, ellipsis, p.nth_range(type_start).start()));
                    }
                }
            }
            false
        } else {
            return None;
        };
        if !simple_ident {
            all_simple = false;
        }
        if simple_ident && (has_at || has_final) {
            any_mods_simple = true;
        }
        if varargs && !matches!(p.nth(i), R_PAREN) {
            return None;
        }
        if !matches!(p.nth(i), COMMA | R_PAREN) {
            return None;
        }
        if count == 0 {
            first_prim = prim;
            first_has_at = has_at;
            first_has_final = has_final;
            first_type_tokens = i - type_start;
            first_final_range = final_range;
            first_span_start = Some(if prim && has_final && !has_at {
                p.nth_range(type_start).start()
            } else {
                p.nth_range(param_start).start()
            });
            first_prim_unnamed =
                prim && !varargs && !has_at && !has_final && matches!(p.nth(i), COMMA);
            if matches!(p.nth(i), COMMA) {
                first_comma_range = Some(p.nth_range(i));
            }
            let has_dims = (type_start..i).any(|k| p.nth_at(k, L_BRACK));
            if (has_at && has_final) || (varargs && (has_at || has_final)) {
                decl_fallback = true;
                fallback_annotation = if varargs && has_at && !has_final && !prim && !has_dims {
                    at_range
                } else {
                    None
                };
            }
        } else if count == 1 {
            second_ref_unnamed =
                tok == IDENT && !varargs && !has_at && !has_final && matches!(p.nth(i), R_PAREN);
            second_name_like =
                second_ref_unnamed && !(type_start..i).any(|k| matches!(p.nth(k), DOT | LT));
        }
        if !prim {
            all_prim = false;
        }
        if has_at && has_final {
            any_at_final = true;
        }
        count += 1;
        match p.nth(i) {
            COMMA => pos = i + 1,
            R_PAREN => {
                pos = i + 1;
                break;
            }
            _ => return None,
        }
    }
    if all_simple && any_mods_simple && p.nth_at(pos, ARROW) {
        return Some(EcjUnnamedLambda::ElidedWithModifiers);
    }
    if decl_fallback && p.nth_at(pos, ARROW) {
        return Some(EcjUnnamedLambda::DeclFallback {
            annotation_range: fallback_annotation,
            comma_delete: if count == 2 && second_name_like {
                first_comma_range
            } else {
                None
            },
        });
    }
    if !p.nth_at(pos, ARROW) {
        return None;
    }
    if !p.nth_at(pos + 1, L_BRACE) {
        if all_prim && count == 1 && !any_at_final && super::exprs::can_start_expr(p.nth(pos + 1)) {
            return Some(EcjUnnamedLambda::PrimExprArrow {
                final_range: if first_has_at {
                    None
                } else {
                    first_final_range
                },
            });
        }
        return None;
    }
    if let Some((simple, ellipsis, span_start)) = ref_varargs {
        if count != 1 || first_prim {
            return None;
        }
        return Some(if simple {
            EcjUnnamedLambda::RefVarargsDelete {
                range: merapi_span::TextRange::new(ellipsis.start(), p.nth_range(pos - 1).end()),
            }
        } else {
            EcjUnnamedLambda::RefVarargsExpected { span_start }
        });
    }
    if count == 2 && first_prim_unnamed && second_ref_unnamed {
        return Some(EcjUnnamedLambda::PrimMixedRefExpected {
            span_start: first_span_start?,
            comma_range: first_comma_range?,
        });
    }
    if all_prim {
        if any_at_final {
            return None;
        }
        if count > 1 && first_has_final {
            return None;
        }
        Some(EcjUnnamedLambda::Prim {
            span_start: first_span_start?,
            final_range: if count == 1 && !first_has_at {
                first_final_range
            } else {
                None
            },
        })
    } else {
        if count != 1 || first_prim || (first_has_at && first_has_final) || first_type_tokens <= 1 {
            return None;
        }
        Some(EcjUnnamedLambda::Ref {
            final_range: if first_has_at {
                None
            } else {
                first_final_range
            },
        })
    }
}

pub(crate) fn analyze_parens(p: &Parser<'_>, no_lambda: bool) -> ParensResult {
    if !no_lambda && ecj_unnamed_lambda_scan(p).is_some() {
        return ParensResult::ExplicitLambda;
    }
    let mut depth: i32 = 0;
    let mut is_type = false;
    let mut default_result = ParensResult::Parens;
    let mut lookahead = 0usize;
    loop {
        let tk = p.nth(lookahead);
        match tk {
            COMMA => {
                is_type = true;
            }
            EXTENDS_KW | SUPER_KW | DOT | AMP => {}
            QUESTION => {
                if p.nth_at(lookahead + 1, EXTENDS_KW) || p.nth_at(lookahead + 1, SUPER_KW) {
                    is_type = true;
                }
            }
            BYTE_KW | SHORT_KW | INT_KW | LONG_KW | FLOAT_KW | DOUBLE_KW | BOOLEAN_KW | CHAR_KW
            | VOID_KW => {
                if p.nth_at(lookahead + 1, R_PAREN) {
                    return ParensResult::Cast;
                } else if lax(p.nth(lookahead + 1)) {
                    return ParensResult::ExplicitLambda;
                }
            }
            L_PAREN => {
                if lookahead != 0 {
                    return ParensResult::Parens;
                } else if p.nth_at(lookahead + 1, R_PAREN) {
                    return ParensResult::ExplicitLambda;
                }
            }
            R_PAREN => {
                if is_type {
                    return ParensResult::Cast;
                }
                return match p.nth(lookahead + 1) {
                    BANG | TILDE | L_PAREN | THIS_KW | SUPER_KW | INT_LITERAL | LONG_LITERAL
                    | FLOAT_LITERAL | DOUBLE_LITERAL | CHAR_LITERAL | STRING_LITERAL
                    | TEXT_BLOCK | TEMPLATE_BEGIN | TRUE_KW | FALSE_KW | NULL_KW | NEW_KW
                    | IDENT | ASSERT_KW | ENUM_KW | UNDERSCORE | SWITCH_KW | BYTE_KW | SHORT_KW
                    | CHAR_KW | INT_KW | LONG_KW | FLOAT_KW | DOUBLE_KW | BOOLEAN_KW | VOID_KW => {
                        ParensResult::Cast
                    }
                    _ => default_result,
                };
            }
            UNDERSCORE | ASSERT_KW | ENUM_KW | IDENT => {
                if lax(p.nth(lookahead + 1)) {
                    return ParensResult::ExplicitLambda;
                } else if p.nth_at(lookahead + 1, R_PAREN) && p.nth_at(lookahead + 2, ARROW) {
                    return if !no_lambda {
                        ParensResult::ImplicitLambda
                    } else {
                        ParensResult::Parens
                    };
                } else if depth == 0 && p.nth_at(lookahead + 1, COMMA) {
                    default_result = ParensResult::ImplicitLambda;
                }
                is_type = false;
            }
            FINAL_KW | ELLIPSIS => return ParensResult::ExplicitLambda,
            AT => {
                is_type = true;
                lookahead = javac_skip_annotation(p, lookahead);
            }
            L_BRACK => {
                if p.nth_at(lookahead + 1, R_BRACK) && lax(p.nth(lookahead + 2)) {
                    return ParensResult::ExplicitLambda;
                } else if p.nth_at(lookahead + 1, R_BRACK)
                    && (p.nth_at(lookahead + 2, R_PAREN) || p.nth_at(lookahead + 2, AMP))
                {
                    return ParensResult::Cast;
                } else if p.nth_at(lookahead + 1, R_BRACK) {
                    is_type = true;
                    lookahead += 1;
                } else {
                    return ParensResult::Parens;
                }
            }
            LT => depth += 1,
            GT => {
                depth -= 1;
                if depth == 0 {
                    if p.nth_at(lookahead + 1, R_PAREN) || p.nth_at(lookahead + 1, AMP) {
                        return ParensResult::Cast;
                    } else if (lax(p.nth(lookahead + 1)) && p.nth_at(lookahead + 2, COMMA))
                        || (lax(p.nth(lookahead + 1))
                            && p.nth_at(lookahead + 2, R_PAREN)
                            && p.nth_at(lookahead + 3, ARROW))
                        || p.nth_at(lookahead + 1, ELLIPSIS)
                    {
                        return ParensResult::ExplicitLambda;
                    }
                    is_type = true;
                } else if depth < 0 {
                    return ParensResult::Parens;
                }
            }
            _ => return default_result,
        }
        lookahead += 1;
    }
}

pub(crate) fn is_parameterized_type_prefix(p: &Parser<'_>, mut pos: usize) -> bool {
    let mut depth: i32 = 0;
    loop {
        match p.nth(pos) {
            IDENT | UNDERSCORE | QUESTION | EXTENDS_KW | SUPER_KW | DOT | R_BRACK | L_BRACK
            | COMMA | BYTE_KW | SHORT_KW | INT_KW | LONG_KW | FLOAT_KW | DOUBLE_KW | BOOLEAN_KW
            | CHAR_KW => {}
            AT => {
                pos = javac_skip_annotation(p, pos);
            }
            LT => depth += 1,
            GT => {
                depth -= 1;
                if depth == 0 {
                    pos += 1;
                    let mut next = p.nth(pos);
                    while next == AT {
                        pos = javac_skip_annotation(p, pos);
                        pos += 1;
                        next = p.nth(pos);
                    }
                    return matches!(next, DOT | L_BRACK | COLON2);
                } else if depth < 0 {
                    return false;
                }
            }
            COLON2 => return depth == 0,
            _ => return false,
        }
        pos += 1;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PatternResult {
    Expression,
    Pattern,
}

pub(crate) fn analyze_pattern(p: &Parser<'_>, mut lookahead: usize) -> PatternResult {
    let mut type_depth: i32 = 0;
    let mut paren_depth: i32 = 0;
    let mut pending = PatternResult::Expression;
    loop {
        let token = p.nth(lookahead);
        match token {
            BYTE_KW | SHORT_KW | INT_KW | LONG_KW | FLOAT_KW | DOUBLE_KW | BOOLEAN_KW | CHAR_KW
            | VOID_KW | ASSERT_KW | ENUM_KW | IDENT => {
                if type_depth == 0 && lax(p.nth(lookahead + 1)) {
                    if paren_depth == 0 {
                        return PatternResult::Pattern;
                    } else {
                        pending = PatternResult::Pattern;
                    }
                } else if type_depth == 0
                    && paren_depth == 0
                    && matches!(p.nth(lookahead + 1), ARROW | COMMA)
                {
                    return PatternResult::Expression;
                }
            }
            UNDERSCORE => {
                if type_depth == 0 && matches!(p.nth(lookahead + 1), R_PAREN | COMMA) {
                    return PatternResult::Pattern;
                } else if type_depth == 0 && lax(p.nth(lookahead + 1)) {
                    if paren_depth == 0 {
                        return PatternResult::Pattern;
                    } else {
                        pending = PatternResult::Pattern;
                    }
                }
            }
            DOT | QUESTION | EXTENDS_KW | SUPER_KW | COMMA => {}
            LT => type_depth += 1,
            GT => {
                type_depth -= 1;
                if type_depth == 0 && !p.nth_at(lookahead + 1, DOT) {
                    if lax(p.nth(lookahead + 1)) || p.nth_at(lookahead + 1, L_PAREN) {
                        return PatternResult::Pattern;
                    } else if p.nth_at(lookahead + 1, L_BRACK) || p.nth_at(lookahead + 1, AT) {
                    } else {
                        return PatternResult::Expression;
                    }
                } else if type_depth < 0 {
                    return PatternResult::Expression;
                }
            }
            AT => {
                lookahead = javac_skip_annotation(p, lookahead);
            }
            L_BRACK => {
                if p.nth_at(lookahead + 1, R_BRACK) && lax(p.nth(lookahead + 2)) {
                    return PatternResult::Pattern;
                } else if p.nth_at(lookahead + 1, R_BRACK) {
                    lookahead += 1;
                } else {
                    return pending;
                }
            }
            L_PAREN => {
                if p.nth_at(lookahead + 1, R_PAREN) {
                    return if paren_depth != 0 && p.nth_at(lookahead + 2, ARROW) {
                        PatternResult::Expression
                    } else {
                        PatternResult::Pattern
                    };
                }
                paren_depth += 1;
            }
            R_PAREN => {
                paren_depth -= 1;
                if paren_depth == 0
                    && type_depth == 0
                    && p.nth_at(lookahead + 1, IDENT)
                    && p.nth_at_ckw(lookahead + 1, WHEN_KW)
                {
                    return PatternResult::Pattern;
                }
            }
            ARROW => {
                return if paren_depth > 0 {
                    PatternResult::Expression
                } else {
                    pending
                };
            }
            FINAL_KW => {
                if paren_depth > 0 {
                    return PatternResult::Pattern;
                }
                return pending;
            }
            _ => return pending,
        }
        lookahead += 1;
    }
}
