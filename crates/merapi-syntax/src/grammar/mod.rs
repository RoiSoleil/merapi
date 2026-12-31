mod decls;
mod exprs;
mod stmts;
mod types;

use crate::SyntaxKind::{self, *};
use crate::messages;
use crate::parser::{CompletedMarker, Marker, Parser, TokenSet};
use merapi_span::TextRange;

pub(crate) use decls::modifiers;

pub(crate) fn compilation_unit(p: &mut Parser<'_>) {
    let m = p.start();
    let mut first = true;
    let mut seen_package = false;
    let mut seen_import = false;
    let mut types_since_import = None;
    let mut empty_before_package = false;
    while !p.at(EOF) {
        if !p.ecj && p.at_or_before_error_end() {
            skip(p, first, false, false, false);
            if p.at(EOF) {
                break;
            }
        }
        let start = p.position();
        let start_kind = p.current();
        let start_offset = p.current_range().start();
        if p.at(SEMICOLON) {
            if !seen_package {
                empty_before_package = true;
            }
            let semi_range = p.current_range();
            while p.at(SEMICOLON) {
                let e = p.start();
                p.bump(SEMICOLON);
                e.complete(p, EMPTY_DECL);
            }
            if first && decls::starts_after_extraneous_semicolon(p) {
                p.push_error(semi_range, messages::EXTRANEOUS_SEMICOLON, vec![]);
            }
            continue;
        }
        if p.at(IMPORT_KW) && (first || p.ecj) {
            if let Some(from) = types_since_import.take()
                && p.ecj
            {
                let range = merapi_span::TextRange::new(from, p.prev_end());
                p.push_error_force(range, messages::MISPLACED_CONSTRUCTS);
            }
            import_decl(p);
            seen_import = true;
            continue;
        }
        let decl = p.start();
        if let Some((final_idx, after)) = decls::ecj_final_block_member(p) {
            let anchor = p.nth_range(final_idx);
            decls::push_insert_to_complete(p, anchor, "enum Identifier", "EnumHeader");
            for _ in 0..after {
                p.bump_any();
            }
            decl.complete(p, ERROR);
            first = false;
            continue;
        }
        modifiers(p);
        if first
            && !seen_package
            && !seen_import
            && p.at(PACKAGE_KW)
            && (p.ecj || start == 0 && matches!(start_kind, AT | PACKAGE_KW))
        {
            let terminated = package_decl(p, decl);
            seen_package = true;
            p.package_seen = true;
            p.seen_package_decl = terminated && !empty_before_package;
            continue;
        }
        if first && p.reject_module_decl && p.at_ckw(MODULE_KW) && matches!(p.nth(1), IDENT) {
            rejected_module_decl(p, decl);
            first = false;
            continue;
        }
        if first && p.reject_module_decl && p.at_ckw(OPEN_KW) && p.nth_at_ckw(1, MODULE_KW) {
            rejected_open_module_decl(p, decl);
            first = false;
            continue;
        }
        if first && p.reject_module_decl && p.at_ckw(MODULE_KW) && lone_keyword_trigger(p) {
            rejected_lone_keyword(p, decl, MODULE_KW);
            first = false;
            continue;
        }
        if first && p.reject_module_decl && p.at_ckw(OPEN_KW) && lone_keyword_trigger(p) {
            rejected_lone_keyword(p, decl, OPEN_KW);
            first = false;
            continue;
        }
        if first && (p.at_ckw(OPEN_KW) || p.at_ckw(MODULE_KW)) {
            if p.at_ckw(OPEN_KW) && p.nth_at_ckw(1, MODULE_KW) {
                p.suspect_ecj(seen_package);
                module_decl(p, decl);
                p.suspect_ecj(!p.at(EOF));
                first = false;
                if !p.ecj {
                    close_module_file(p);
                }
                continue;
            }
            if p.at_ckw(MODULE_KW) && (!p.ecj || p.nth_at(1, IDENT)) {
                p.suspect_ecj(seen_package);
                module_decl(p, decl);
                p.suspect_ecj(!p.at(EOF));
                first = false;
                if !p.ecj {
                    close_module_file(p);
                }
                continue;
            }
            if p.at_ckw(OPEN_KW) {
                p.bump_remap(OPEN_KW);
                p.error_here(messages::EXPECTED_MODULE);
            }
        }
        types_since_import.get_or_insert(start_offset);
        top_level_decl(p, decl, seen_package);
        first = false;
        if p.position() == start && (p.ecj || !p.at_or_before_error_end()) {
            p.bump_error();
        }
        if p.ecj {
            recover_after_error(p, first, decls::is_top_level_member(p), false, false);
        }
    }
    m.complete(p, COMPILATION_UNIT);
}

fn skip_qualified_name(p: &mut Parser<'_>) {
    while is_lax_ident(p.current()) || p.at(DOT) {
        p.bump_any();
    }
}

fn bump_name_tokens(p: &mut Parser<'_>, count: usize) {
    for _ in 0..count {
        p.bump_any();
    }
}

fn skip_balanced_body(p: &mut Parser<'_>) {
    if !p.at(L_BRACE) {
        return;
    }
    let mut depth = 0usize;
    while !p.at(EOF) {
        if p.at(L_BRACE) {
            depth += 1;
        } else if p.at(R_BRACE) {
            depth -= 1;
        }
        p.bump_any();
        if depth == 0 {
            break;
        }
    }
}

fn rejected_module_decl_fallback(p: &mut Parser<'_>, m: Marker) {
    p.error_expected_here(&[CLASS_KW]);
    p.bump_remap(MODULE_KW);
    skip_qualified_name(p);
    if p.at(L_BRACE) {
        skip_balanced_body(p);
    } else if p.at(SEMICOLON) {
        p.bump_any();
    }
    m.complete(p, ERROR);
}

fn rejected_module_decl(p: &mut Parser<'_>, m: Marker) {
    let module_range = p.current_range();
    let Some(scan) = scan_name(p, 1) else {
        rejected_module_decl_fallback(p, m);
        return;
    };
    let following = p.nth(scan.end);
    if following == L_BRACE {
        let body = scan_simple_body(p, scan.end);
        if scan.segments >= 2 && matches!(body, BodyKind::Empty | BodyKind::Simple { .. }) {
            if scan.segments == 2 {
                p.push_error_force_args(module_range, messages::MISPLACED_CONSTRUCTS, vec![]);
            } else {
                push_expected(p, scan.first_dot.unwrap(), SEMICOLON);
            }
            push_insertions(p, scan.last);
        } else {
            p.error_expected_here(&[CLASS_KW]);
        }
        p.bump_remap(MODULE_KW);
        bump_name_tokens(p, scan.end - 1);
        skip_balanced_body(p);
        m.complete(p, ERROR);
        return;
    }
    if following == EOF {
        let last_range = p.nth_range(scan.last);
        if scan.segments == 1 {
            p.push_error_force_args(
                last_range,
                messages::INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT,
                vec![],
            );
        } else if scan.segments == 2 {
            p.push_error_force_args(module_range, messages::MISPLACED_CONSTRUCTS, vec![]);
            push_insertions(p, scan.last);
            p.push_error_force_args(
                last_range,
                messages::INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT,
                vec![],
            );
        } else {
            push_expected(p, scan.first_dot.unwrap(), SEMICOLON);
            push_insertions(p, scan.last);
            p.push_error_force_args(
                last_range,
                messages::INSERT_SEMI_TO_COMPLETE_IMPLICITLY_DECLARED_CLASS_BODY,
                vec![],
            );
        }
        p.bump_remap(MODULE_KW);
        bump_name_tokens(p, scan.end - 1);
        m.complete(p, ERROR);
        return;
    }
    if following == SEMICOLON {
        if scan.segments == 2 {
            push_expected(p, scan.first_dot.unwrap(), COMMA);
        } else if scan.segments >= 3 {
            push_expected(p, scan.first_dot.unwrap(), EQ);
        } else {
            p.error_expected_here(&[CLASS_KW]);
        }
        p.bump_remap(MODULE_KW);
        bump_name_tokens(p, scan.end - 1);
        p.bump_any();
        m.complete(p, ERROR);
        return;
    }
    if scan.segments == 1 && (is_decl_start(following) || following == AT) {
        p.push_error_force_args(
            p.nth_range(scan.last),
            messages::INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
            vec![],
        );
        p.bump_remap(MODULE_KW);
        bump_name_tokens(p, scan.end - 1);
        m.complete(p, ERROR);
        return;
    }
    rejected_module_decl_fallback(p, m);
}

fn rejected_open_module_decl_fallback(p: &mut Parser<'_>, m: Marker) {
    p.bump_remap(OPEN_KW);
    p.bump_remap(MODULE_KW);
    let mut ahead = 0usize;
    while is_lax_ident(p.nth(ahead)) || p.nth(ahead) == DOT {
        ahead += 1;
    }
    if p.nth(ahead) == L_BRACE {
        p.error_expected_here(&[EQ]);
        skip_qualified_name(p);
        let range = p.current_range();
        p.push_error(
            range,
            messages::INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT,
            vec![],
        );
        skip_balanced_body(p);
    } else if p.nth(ahead) == SEMICOLON {
        p.error_here(messages::CLASS_METHOD_OR_FIELD_EXPECTED);
        skip_qualified_name(p);
        p.bump_any();
    } else {
        p.error_expected_here(&[EQ]);
        skip_qualified_name(p);
        if p.at(L_BRACE) {
            skip_balanced_body(p);
        } else if p.at(SEMICOLON) {
            p.bump_any();
        }
    }
    m.complete(p, ERROR);
}

enum OpenAction {
    Fallback,
    SemiDelete,
    QualifiedSemi,
    NamedBrace { body: BodyKind },
    NamedEof,
    NamedDeclSemi,
    QualifiedDecl,
}

fn rejected_open_module_decl(p: &mut Parser<'_>, m: Marker) {
    let open_range = p.current_range();
    let module_range = p.nth_range(1);
    let after_module = p.nth(2);
    if after_module == L_BRACE {
        if matches!(
            scan_simple_body(p, 2),
            BodyKind::Empty | BodyKind::SemiOnly | BodyKind::Simple { .. }
        ) {
            push_expected_range(p, open_range, p.nth_text(0), CLASS_KW);
            p.bump_remap(OPEN_KW);
            p.bump_remap(MODULE_KW);
            skip_balanced_body(p);
            m.complete(p, ERROR);
            return;
        }
        rejected_open_module_decl_fallback(p, m);
        return;
    }
    if after_module == EOF {
        p.push_error_force_args(
            module_range,
            messages::INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT,
            vec![],
        );
        p.bump_remap(OPEN_KW);
        p.bump_remap(MODULE_KW);
        m.complete(p, ERROR);
        return;
    }
    if is_decl_start(after_module) {
        p.push_error_force_args(
            module_range,
            messages::INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
            vec![],
        );
        p.bump_remap(OPEN_KW);
        p.bump_remap(MODULE_KW);
        m.complete(p, ERROR);
        return;
    }
    if after_module == SEMICOLON {
        rejected_open_module_decl_fallback(p, m);
        return;
    }
    if after_module != IDENT {
        rejected_open_module_decl_fallback(p, m);
        return;
    }
    let Some(scan) = scan_name(p, 2) else {
        rejected_open_module_decl_fallback(p, m);
        return;
    };
    let following = p.nth(scan.end);
    let action = if following == L_BRACE {
        let body = scan_simple_body(p, scan.end);
        if scan.segments == 1 {
            match &body {
                BodyKind::Empty => {
                    let close = scan.end + 1;
                    match p.nth(close + 1) {
                        EOF | SEMICOLON | AT => OpenAction::NamedBrace { body },
                        kind if is_decl_start(kind) => OpenAction::NamedBrace { body },
                        _ => OpenAction::Fallback,
                    }
                }
                BodyKind::Simple { .. } => OpenAction::NamedBrace { body },
                _ => OpenAction::Fallback,
            }
        } else if matches!(body, BodyKind::Empty | BodyKind::Simple { .. }) {
            OpenAction::NamedBrace { body }
        } else {
            OpenAction::Fallback
        }
    } else if following == EOF {
        OpenAction::NamedEof
    } else if following == SEMICOLON {
        if scan.segments == 1 {
            OpenAction::SemiDelete
        } else {
            OpenAction::QualifiedSemi
        }
    } else if is_decl_start(following) {
        if scan.segments == 1 {
            OpenAction::NamedDeclSemi
        } else {
            OpenAction::QualifiedDecl
        }
    } else if following == AT && scan.segments == 1 {
        OpenAction::NamedDeclSemi
    } else {
        OpenAction::Fallback
    };
    match action {
        OpenAction::Fallback => rejected_open_module_decl_fallback(p, m),
        OpenAction::SemiDelete => {
            p.bump_remap(OPEN_KW);
            p.bump_remap(MODULE_KW);
            p.error_here(messages::CLASS_METHOD_OR_FIELD_EXPECTED);
            skip_qualified_name(p);
            p.bump_any();
            m.complete(p, ERROR);
        }
        _ => {
            let consume_body = matches!(action, OpenAction::NamedBrace { .. });
            let consume_semi = matches!(action, OpenAction::QualifiedSemi);
            emit_open_action(p, action, scan, module_range);
            p.bump_remap(OPEN_KW);
            p.bump_remap(MODULE_KW);
            bump_name_tokens(p, scan.end - 2);
            if consume_body {
                skip_balanced_body(p);
                if p.at(SEMICOLON) {
                    p.bump_any();
                }
            }
            if consume_semi {
                p.bump_any();
            }
            m.complete(p, ERROR);
        }
    }
}

fn emit_open_action(
    p: &mut Parser<'_>,
    action: OpenAction,
    scan: NameScan,
    module_range: TextRange,
) {
    let last_range = p.nth_range(scan.last);
    match action {
        OpenAction::NamedBrace { body } => {
            if scan.segments == 1 {
                push_expected(p, 2, EQ);
                match body {
                    BodyKind::Empty => {
                        let close = scan.end + 1;
                        let close_range = p.nth_range(close);
                        match p.nth(close + 1) {
                            SEMICOLON => {}
                            kind if is_decl_start(kind) || kind == AT => {
                                p.push_error_force_args(
                                    close_range,
                                    messages::INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
                                    vec![],
                                );
                            }
                            _ => {
                                p.push_error_force_args(
                                    close_range,
                                    messages::INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT,
                                    vec![],
                                );
                            }
                        }
                    }
                    BodyKind::Simple {
                        groups,
                        first_kw,
                        first_name,
                        close,
                    } => {
                        if groups == 1 {
                            let span = TextRange::new(
                                p.nth_range(scan.end).start(),
                                p.nth_range(first_kw).end(),
                            );
                            p.push_error_force_args(span, messages::MISPLACED_CONSTRUCTS, vec![]);
                        } else {
                            push_expected(p, first_name, R_BRACE);
                        }
                        push_delete(p, close);
                    }
                    _ => {}
                }
            } else {
                p.push_error_force_args(
                    module_range,
                    messages::INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
                    vec![],
                );
                push_insertions(p, scan.last);
            }
        }
        OpenAction::NamedEof => {
            if scan.segments == 1 {
                push_expected(p, 2, SEMICOLON);
            } else {
                p.push_error_force_args(
                    module_range,
                    messages::INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
                    vec![],
                );
                push_insertions(p, scan.last);
                p.push_error_force_args(
                    last_range,
                    messages::INSERT_SEMI_TO_COMPLETE_IMPLICITLY_DECLARED_CLASS_BODY,
                    vec![],
                );
            }
        }
        OpenAction::QualifiedDecl => {
            p.push_error_force_args(
                module_range,
                messages::INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
                vec![],
            );
            push_insertions(p, scan.last);
            p.push_error_force_args(
                last_range,
                messages::INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
                vec![],
            );
        }
        OpenAction::NamedDeclSemi => {
            push_expected(p, 2, SEMICOLON);
        }
        OpenAction::QualifiedSemi => {
            let text = p.nth_text(1).to_string();
            p.push_error_force_args(
                module_range,
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec![text, "=".to_string()],
            );
        }
        _ => {}
    }
}

fn rejected_lone_keyword(p: &mut Parser<'_>, m: Marker, kw: SyntaxKind) {
    let range = p.current_range();
    let following = p.nth(1);
    p.push_error_force_args(
        range,
        messages::INSERT_IDENT_TO_COMPLETE_METHOD_HEADER_NAME,
        vec![],
    );
    p.push_error_force_args(
        range,
        messages::INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION,
        vec![],
    );
    match following {
        EOF => p.push_error_force_args(
            range,
            messages::INSERT_SEMI_TO_COMPLETE_COMPILATION_UNIT,
            vec![],
        ),
        CLASS_KW | INTERFACE_KW | ENUM_KW => p.push_error_force_args(
            range,
            messages::INSERT_SEMI_TO_COMPLETE_CLASS_MEMBER_DECLARATION,
            vec![],
        ),
        _ => {}
    }
    p.bump_remap(kw);
    if p.at(SEMICOLON) {
        p.bump_any();
    } else if p.at(L_BRACE) {
        skip_balanced_body(p);
    }
    m.complete(p, ERROR);
}

fn lone_keyword_trigger(p: &Parser<'_>) -> bool {
    match p.nth(1) {
        EOF | SEMICOLON | CLASS_KW | INTERFACE_KW | ENUM_KW => true,
        L_BRACE => !matches!(scan_simple_body(p, 1), BodyKind::Other),
        _ => false,
    }
}

fn is_decl_start(kind: SyntaxKind) -> bool {
    matches!(kind, CLASS_KW | INTERFACE_KW | ENUM_KW)
}

pub(crate) fn can_start_class_member(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SEMICOLON
            | L_BRACE
            | R_BRACE
            | AT
            | LT
            | CLASS_KW
            | INTERFACE_KW
            | ENUM_KW
            | PUBLIC_KW
            | PROTECTED_KW
            | PRIVATE_KW
            | STATIC_KW
            | FINAL_KW
            | ABSTRACT_KW
            | STRICTFP_KW
            | SYNCHRONIZED_KW
            | TRANSIENT_KW
            | VOLATILE_KW
            | DEFAULT_KW
            | VOID_KW
            | BOOLEAN_KW
            | BYTE_KW
            | CHAR_KW
            | SHORT_KW
            | INT_KW
            | LONG_KW
            | FLOAT_KW
            | DOUBLE_KW
            | IDENT
            | UNDERSCORE
            | ASSERT_KW
            | THIS_KW
    )
}

pub(crate) fn can_start_block_statement(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SEMICOLON
            | L_BRACE
            | R_BRACE
            | CASE_KW
            | DEFAULT_KW
            | AT
            | CLASS_KW
            | INTERFACE_KW
            | ENUM_KW
            | ABSTRACT_KW
            | STRICTFP_KW
            | FINAL_KW
            | IF_KW
            | WHILE_KW
            | DO_KW
            | SWITCH_KW
            | RETURN_KW
            | TRY_KW
            | FOR_KW
            | ASSERT_KW
            | BREAK_KW
            | CONTINUE_KW
            | THROW_KW
            | SYNCHRONIZED_KW
            | VOID_KW
            | BOOLEAN_KW
            | BYTE_KW
            | CHAR_KW
            | SHORT_KW
            | INT_KW
            | LONG_KW
            | FLOAT_KW
            | DOUBLE_KW
            | IDENT
            | UNDERSCORE
            | THIS_KW
            | PLUS2
            | MINUS2
    )
}

pub(crate) fn can_start_compilation_unit_item(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        EOF | AT
            | IMPORT_KW
            | CLASS_KW
            | INTERFACE_KW
            | ENUM_KW
            | PUBLIC_KW
            | PROTECTED_KW
            | PRIVATE_KW
            | STATIC_KW
            | FINAL_KW
            | ABSTRACT_KW
            | STRICTFP_KW
            | SYNCHRONIZED_KW
            | TRANSIENT_KW
            | VOLATILE_KW
            | VOID_KW
            | BOOLEAN_KW
            | BYTE_KW
            | CHAR_KW
            | SHORT_KW
            | INT_KW
            | LONG_KW
            | FLOAT_KW
            | DOUBLE_KW
            | IDENT
            | UNDERSCORE
            | ASSERT_KW
            | THIS_KW
    )
}

fn expect_compilation_unit_semicolon(p: &mut Parser<'_>) -> bool {
    if p.at(SEMICOLON) {
        p.bump(SEMICOLON);
        return true;
    }
    if p.ecj && can_start_compilation_unit_item(p.current()) {
        let range = p.prev_range();
        let text = p.prev_text();
        p.push_error_force_args(
            range,
            messages::EXPECTED_AFTER_THIS_TOKEN,
            vec![text, ";".to_string()],
        );
        p.note_error(p.current_range());
        return false;
    }
    p.expect(SEMICOLON);
    false
}

#[derive(Clone, Copy)]
struct NameScan {
    segments: usize,
    last: usize,
    end: usize,
    first_dot: Option<usize>,
}

fn scan_name(p: &Parser<'_>, start: usize) -> Option<NameScan> {
    let mut off = start;
    let mut segments = 0usize;
    let mut last: usize;
    let mut first_dot = None;
    loop {
        if p.nth(off) != IDENT {
            return None;
        }
        segments += 1;
        last = off;
        off += 1;
        if p.nth(off) == DOT {
            if p.nth(off + 1) != IDENT {
                return None;
            }
            if first_dot.is_none() {
                first_dot = Some(off);
            }
            off += 1;
            continue;
        }
        break;
    }
    Some(NameScan {
        segments,
        last,
        end: off,
        first_dot,
    })
}

enum BodyKind {
    Empty,
    SemiOnly,
    Simple {
        groups: usize,
        first_kw: usize,
        first_name: usize,
        close: usize,
    },
    Other,
}

fn scan_simple_body(p: &Parser<'_>, brace: usize) -> BodyKind {
    if p.nth(brace) != L_BRACE {
        return BodyKind::Other;
    }
    if p.nth(brace + 1) == R_BRACE {
        return BodyKind::Empty;
    }
    if p.nth(brace + 1) == SEMICOLON && p.nth(brace + 2) == R_BRACE {
        return BodyKind::SemiOnly;
    }
    let mut off = brace + 1;
    let mut groups = 0usize;
    let mut first_kw = off;
    let mut first_name = off;
    loop {
        if !matches!(
            p.nth_ckw(off),
            REQUIRES_KW | EXPORTS_KW | USES_KW | PROVIDES_KW
        ) {
            return BodyKind::Other;
        }
        if groups == 0 {
            first_kw = off;
            first_name = off + 1;
        }
        if p.nth(off + 1) != IDENT || p.nth(off + 2) != SEMICOLON {
            return BodyKind::Other;
        }
        groups += 1;
        off += 3;
        if p.nth(off) == R_BRACE {
            return BodyKind::Simple {
                groups,
                first_kw,
                first_name,
                close: off,
            };
        }
        if p.nth(off) == EOF {
            return BodyKind::Other;
        }
    }
}

fn push_insertions(p: &mut Parser<'_>, off: usize) {
    let range = p.nth_range(off);
    p.push_error_force_args(
        range,
        messages::INSERT_IDENT_TO_COMPLETE_METHOD_HEADER_NAME,
        vec![],
    );
    p.push_error_force_args(
        range,
        messages::INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION,
        vec![],
    );
}

fn push_delete(p: &mut Parser<'_>, off: usize) {
    let text = p.nth_text(off).to_string();
    p.push_error_force_args(
        p.nth_range(off),
        messages::DELETE_THIS_TOKEN,
        vec![format!("`{text}`"), text],
    );
}

fn push_expected(p: &mut Parser<'_>, off: usize, kind: SyntaxKind) {
    let range = p.nth_range(off);
    let text = p.nth_text(off).to_string();
    push_expected_range(p, range, &text, kind);
}

fn push_expected_range(p: &mut Parser<'_>, range: TextRange, found_text: &str, kind: SyntaxKind) {
    p.push_error_force_args(
        range,
        messages::EXPECTED,
        vec![
            kind.javac_name().to_string(),
            format!("`{found_text}`"),
            found_text.to_string(),
            kind.text().unwrap_or("token").to_string(),
        ],
    );
}

fn close_module_file(p: &mut Parser<'_>) {
    if p.at(EOF) {
        return;
    }
    p.error_expected(&[EOF]);
    let rest = p.start();
    while !p.at(EOF) {
        p.bump_any();
    }
    rest.complete(p, ERROR);
}

fn top_level_decl(p: &mut Parser<'_>, m: Marker, seen_package: bool) {
    if decls::is_declaration(p) || decls::is_record_keyword_start(p) {
        p.top_level_type_seen = true;
        decls::type_decl(p, m);
        return;
    }
    if decls::is_top_level_member(p) && p.has_implicit_classes()
        || !p.ecj && p.has_implicit_classes() && p.trial(decls::trial_top_level_member)
    {
        p.implicit_class.get_or_insert(p.current_range().start());
        let member_prev = if p.position() > 0 {
            Some(p.prev_range())
        } else {
            None
        };
        if p.lexical_errors_ahead() {
            let end = p.trial_end(|p| {
                let m = p.start();
                decls::member_rest(p, m, &decls::BodyCtx::top_level(), false, member_prev);
            });
            p.read_lexical_errors(end);
        }
        let errors = p.errors.len();
        decls::member_rest(p, m, &decls::BodyCtx::top_level(), false, member_prev);
        if !p.ecj {
            p.logged_errors_first(errors);
        }
        return;
    }
    if stmts::is_definite_statement_start(p) && (p.ecj || p.errs_since(25)) {
        let start = p.current_range();
        stmts::block_statement(p);
        p.push_error_no_eof(start, messages::STATEMENT_NOT_EXPECTED);
        m.complete(p, ERROR);
        return;
    }
    p.package_seen = seen_package;
    declaration_expected(p);
    m.complete(p, ERROR);
}

#[cold]
fn declaration_expected(p: &mut Parser<'_>) {
    let key = if p.module_info {
        messages::EXPECTED_MODULE_OR_OPEN
    } else if p.package_seen || !p.ecj && (!p.errs_since(25) || p.source_below(25)) {
        messages::CLASS_OR_INTERFACE_EXPECTED
    } else {
        messages::CLASS_METHOD_OR_FIELD_EXPECTED
    };
    let range = p.current_range();
    let args = vec![p.found_description(), p.found_text()];
    if is_lax_ident(p.current()) {
        p.bump_any();
        p.extend_error_end();
    }
    p.push_error(range, key, args);
}

pub(crate) fn recover_after_error(
    p: &mut Parser<'_>,
    stop_at_import: bool,
    stop_at_member: bool,
    stop_at_ident: bool,
    stop_at_statement: bool,
) {
    if p.at_or_before_error_end() {
        skip(
            p,
            stop_at_import,
            stop_at_member,
            stop_at_ident,
            stop_at_statement,
        );
    }
}

pub(crate) fn skip(
    p: &mut Parser<'_>,
    stop_at_import: bool,
    stop_at_member: bool,
    stop_at_ident: bool,
    stop_at_statement: bool,
) {
    let m = p.start();
    let mut any = false;
    loop {
        match p.current() {
            SEMICOLON => {
                p.bump_any();
                any = true;
                break;
            }
            PUBLIC_KW | FINAL_KW | ABSTRACT_KW | AT | EOF | CLASS_KW | INTERFACE_KW | ENUM_KW => {
                break;
            }
            IMPORT_KW if stop_at_import => break,
            L_BRACE | R_BRACE | PRIVATE_KW | PROTECTED_KW | STATIC_KW | TRANSIENT_KW
            | NATIVE_KW | VOLATILE_KW | SYNCHRONIZED_KW | STRICTFP_KW | LT | BYTE_KW | SHORT_KW
            | CHAR_KW | INT_KW | LONG_KW | FLOAT_KW | DOUBLE_KW | BOOLEAN_KW | VOID_KW
                if stop_at_member =>
            {
                break;
            }
            UNDERSCORE | IDENT if stop_at_ident => break,
            CASE_KW | DEFAULT_KW | IF_KW | FOR_KW | WHILE_KW | DO_KW | TRY_KW | SWITCH_KW
            | RETURN_KW | THROW_KW | BREAK_KW | CONTINUE_KW | ELSE_KW | FINALLY_KW | CATCH_KW
            | THIS_KW | SUPER_KW | NEW_KW | ASSERT_KW
                if stop_at_statement =>
            {
                break;
            }
            _ => {
                p.bump_any();
                any = true;
            }
        }
    }
    if any {
        m.complete(p, ERROR);
    } else {
        m.abandon(p);
    }
}

fn package_decl(p: &mut Parser<'_>, m: Marker) -> bool {
    p.bump(PACKAGE_KW);
    qualified_name(p);
    let terminated = expect_compilation_unit_semicolon(p);
    m.complete(p, PACKAGE_DECL);
    terminated
}

fn import_decl(p: &mut Parser<'_>) {
    let m = p.start();
    p.bump(IMPORT_KW);
    let mut module = false;
    if p.at(STATIC_KW) {
        p.bump_any();
    } else if p.at_ckw(MODULE_KW) && p.nth_at(1, IDENT) && (p.ecj || p.errs_since(23)) {
        p.bump_remap(MODULE_KW);
        module = true;
    }
    let name = p.start();
    if ident_or_error(p) && !module && !p.ecj && !p.expect_dot() {
        ident_or_error(p);
    }
    loop {
        if !module && p.at(DOT) && p.nth_at(1, STAR) {
            name.complete(p, NAME);
            p.bump(DOT);
            p.bump(STAR);
            break;
        }
        if p.at(DOT) {
            p.bump(DOT);
            if !ident_or_error(p) {
                name.complete(p, NAME);
                break;
            }
            continue;
        }
        name.complete(p, NAME);
        break;
    }
    expect_compilation_unit_semicolon(p);
    m.complete(p, IMPORT_DECL);
}

fn module_decl(p: &mut Parser<'_>, m: Marker) {
    if p.at_ckw(OPEN_KW) {
        p.bump_remap(OPEN_KW);
    }
    p.bump_remap(MODULE_KW);
    let named = p.ecj || p.at(IDENT);
    qualified_name(p);
    let body = p.start();
    if !p.ecj {
        p.expect(L_BRACE);
        while p.at(IDENT) && module_directive(p) {}
        p.expect(R_BRACE);
    } else if p.expect(L_BRACE) {
        while !p.at(R_BRACE) && !p.at(EOF) {
            let start = p.position();
            module_directive(p);
            if p.position() == start {
                p.bump_error();
            }
        }
        p.expect(R_BRACE);
    }
    body.complete(p, MODULE_BODY);
    m.complete(p, if named { MODULE_DECL } else { ERROR });
}

fn module_directive(p: &mut Parser<'_>) -> bool {
    let m = p.start();
    match p.nth_ckw(0) {
        REQUIRES_KW => {
            p.bump_remap(REQUIRES_KW);
            let mut transitive = false;
            let mut is_static = false;
            loop {
                if p.at_ckw(TRANSITIVE_KW) {
                    if matches!(p.nth(1), SEMICOLON | DOT) {
                        break;
                    }
                    if transitive && !p.ecj {
                        p.error_here_args(messages::REPEATED_MODIFIER, vec!["transitive".into()]);
                    }
                    transitive = true;
                    p.bump_remap(TRANSITIVE_KW);
                } else if p.at(STATIC_KW) {
                    if is_static && !p.ecj {
                        p.error_here_args(messages::REPEATED_MODIFIER, vec!["static".into()]);
                    }
                    is_static = true;
                    p.bump_any();
                } else {
                    break;
                }
            }
            qualified_name(p);
            p.expect(SEMICOLON);
            m.complete(p, REQUIRES_DIRECTIVE);
        }
        EXPORTS_KW | OPENS_KW => {
            let kind = p.nth_ckw(0);
            p.bump_remap(kind);
            qualified_name(p);
            if p.at_ckw(TO_KW) {
                p.bump_remap(TO_KW);
                qualified_name(p);
                while p.eat(COMMA) {
                    qualified_name(p);
                }
            }
            p.expect(SEMICOLON);
            m.complete(
                p,
                if kind == EXPORTS_KW {
                    EXPORTS_DIRECTIVE
                } else {
                    OPENS_DIRECTIVE
                },
            );
        }
        USES_KW => {
            p.bump_remap(USES_KW);
            qualified_name(p);
            p.expect(SEMICOLON);
            m.complete(p, USES_DIRECTIVE);
        }
        PROVIDES_KW => {
            p.bump_remap(PROVIDES_KW);
            qualified_name(p);
            if p.at_ckw(WITH_KW) {
                p.bump_remap(WITH_KW);
                qualified_name(p);
                while p.eat(COMMA) {
                    qualified_name(p);
                }
            } else {
                let args = vec![
                    "'with'".to_string(),
                    p.found_description(),
                    p.found_text(),
                    "with".to_string(),
                ];
                p.error_here_args(messages::EXPECTED_STR, args);
            }
            p.expect(SEMICOLON);
            m.complete(p, PROVIDES_DIRECTIVE);
        }
        _ => {
            p.error_here(messages::INVALID_MODULE_DIRECTIVE);
            m.abandon(p);
            if p.ecj {
                skip(p, false, false, false, false);
            }
            return false;
        }
    }
    true
}

pub(crate) fn is_lax_ident(kind: SyntaxKind) -> bool {
    matches!(kind, IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW)
}

pub(crate) fn ident_or_error(p: &mut Parser<'_>) -> bool {
    match p.current() {
        IDENT | UNDERSCORE => {
            p.bump_any();
            true
        }
        ASSERT_KW | ENUM_KW | THIS_KW => {
            let key = match p.current() {
                ASSERT_KW => messages::ASSERT_AS_IDENTIFIER,
                ENUM_KW => messages::ENUM_AS_IDENTIFIER,
                _ => messages::THIS_AS_IDENTIFIER,
            };
            let range = p.current_range();
            p.push_error_force(range, key);
            p.bump_any();
            true
        }
        _ => {
            p.error_expected(&[IDENT]);
            false
        }
    }
}

pub(crate) fn qualified_name(p: &mut Parser<'_>) -> CompletedMarker {
    let m = p.start();
    ident_or_error(p);
    while p.at(DOT) && !p.nth_at(1, STAR) {
        p.bump(DOT);
        if !ident_or_error(p) {
            break;
        }
    }
    m.complete(p, NAME)
}

pub(crate) const MODIFIER_KEYWORDS: TokenSet = TokenSet::new(&[
    PUBLIC_KW,
    PROTECTED_KW,
    PRIVATE_KW,
    STATIC_KW,
    ABSTRACT_KW,
    FINAL_KW,
    NATIVE_KW,
    SYNCHRONIZED_KW,
    TRANSIENT_KW,
    VOLATILE_KW,
    STRICTFP_KW,
    DEFAULT_KW,
]);
