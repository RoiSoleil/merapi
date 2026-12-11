mod decls;
mod exprs;
mod stmts;
mod types;

use crate::SyntaxKind::{self, *};
use crate::messages;
use crate::parser::{CompletedMarker, Marker, Parser, TokenSet};

pub(crate) use decls::modifiers;

pub(crate) fn compilation_unit(p: &mut Parser<'_>) {
    let m = p.start();
    let mut first = true;
    let mut seen_package = false;
    let mut seen_import = false;
    while !p.at(EOF) {
        let start = p.position();
        if p.at(SEMICOLON) {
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
        if p.at(IMPORT_KW) {
            import_decl(p);
            seen_import = true;
            continue;
        }
        let decl = p.start();
        modifiers(p);
        if first && !seen_package && !seen_import && p.at(PACKAGE_KW) {
            package_decl(p, decl);
            seen_package = true;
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
        if first && (p.at_ckw(OPEN_KW) || p.at_ckw(MODULE_KW)) {
            if p.at_ckw(OPEN_KW) && p.nth_at_ckw(1, MODULE_KW) {
                module_decl(p, decl);
                first = false;
                continue;
            }
            if p.at_ckw(MODULE_KW) && matches!(p.nth(1), IDENT) {
                module_decl(p, decl);
                first = false;
                continue;
            }
            if p.at_ckw(OPEN_KW) {
                p.bump_remap(OPEN_KW);
                p.error_here(messages::EXPECTED_MODULE);
            }
        }
        top_level_decl(p, decl, seen_package);
        first = false;
        if p.position() == start {
            p.bump_error();
        }
        recover_after_error(p, first, false, false, false);
    }
    m.complete(p, COMPILATION_UNIT);
}

fn skip_qualified_name(p: &mut Parser<'_>) {
    while is_lax_ident(p.current()) || p.at(DOT) {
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

fn rejected_module_decl(p: &mut Parser<'_>, m: Marker) {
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

fn rejected_open_module_decl(p: &mut Parser<'_>, m: Marker) {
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

fn top_level_decl(p: &mut Parser<'_>, m: Marker, seen_package: bool) {
    if decls::is_declaration(p) || decls::is_record_keyword_start(p) {
        decls::type_decl(p, m);
        return;
    }
    if decls::is_top_level_member(p) {
        decls::member_rest(p, m, &decls::BodyCtx::top_level(), false);
        return;
    }
    if stmts::is_definite_statement_start(p) {
        let start = p.current_range();
        stmts::block_statement(p);
        p.push_error_no_eof(start, messages::STATEMENT_NOT_EXPECTED);
        m.complete(p, ERROR);
        return;
    }
    let key = if p.module_info {
        messages::EXPECTED_MODULE_OR_OPEN
    } else if seen_package {
        messages::CLASS_OR_INTERFACE_EXPECTED
    } else {
        messages::CLASS_METHOD_OR_FIELD_EXPECTED
    };
    let range = p.current_range();
    let args = vec![p.found_description(), p.found_text()];
    if is_lax_ident(p.current()) {
        p.bump_any();
    }
    p.push_error(range, key, args);
    m.complete(p, ERROR);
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

fn package_decl(p: &mut Parser<'_>, m: Marker) {
    p.bump(PACKAGE_KW);
    qualified_name(p);
    p.expect(SEMICOLON);
    m.complete(p, PACKAGE_DECL);
}

fn import_decl(p: &mut Parser<'_>) {
    let m = p.start();
    p.bump(IMPORT_KW);
    let mut module = false;
    if p.at(STATIC_KW) {
        p.bump_any();
    } else if p.at_ckw(MODULE_KW) && p.nth_at(1, IDENT) {
        p.bump_remap(MODULE_KW);
        module = true;
    }
    let name = p.start();
    if ident_or_error(p) && !module && !p.ecj && !p.at(DOT) {
        p.expect(DOT);
    }
    loop {
        if p.at(DOT) && p.nth_at(1, STAR) {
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
    p.expect(SEMICOLON);
    m.complete(p, IMPORT_DECL);
}

fn module_decl(p: &mut Parser<'_>, m: Marker) {
    if p.at_ckw(OPEN_KW) {
        p.bump_remap(OPEN_KW);
    }
    p.bump_remap(MODULE_KW);
    qualified_name(p);
    let body = p.start();
    if p.expect(L_BRACE) {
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
    m.complete(p, MODULE_DECL);
}

fn module_directive(p: &mut Parser<'_>) {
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
                    if transitive {
                        p.error_here_args(messages::REPEATED_MODIFIER, vec!["transitive".into()]);
                    }
                    transitive = true;
                    p.bump_remap(TRANSITIVE_KW);
                } else if p.at(STATIC_KW) {
                    if is_static {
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
                p.error_here_args(messages::EXPECTED, args);
            }
            p.expect(SEMICOLON);
            m.complete(p, PROVIDES_DIRECTIVE);
        }
        _ => {
            p.error_here(messages::INVALID_MODULE_DIRECTIVE);
            m.abandon(p);
            skip(p, false, false, false, false);
        }
    }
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
