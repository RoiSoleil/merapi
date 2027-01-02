use merapi_diag::MessageKey;

use super::decls::{
    DeclCtx, DeclType, DeclaratorCtx, broken_generic_decl_shape, is_declaration, is_record_start,
    modifiers, parse_decl_type, starts_ecj_member_not_statement, type_decl, variable_declarator,
    variable_declarator_head, variable_declarator_tail, variable_declarators,
};
use super::exprs::{self, Ctx, variable_initializer};
use super::types::{parse_type, scan_type, skip_annotation};
use super::{can_start_block_statement, ident_or_error, is_lax_ident};
use crate::SyntaxKind::{self, *};
use crate::messages;
use crate::parser::{EofFrame, EofMode, Marker, Parser};

pub(crate) fn is_definite_statement_start(p: &Parser<'_>) -> bool {
    matches!(
        p.current(),
        IF_KW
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
    )
}

pub(crate) fn block(p: &mut Parser<'_>) {
    let name_b = if let Some(b) = p.block_b_override {
        b
    } else if p.bare_stmt_depth > 0 {
        "Block"
    } else {
        "BlockStatements"
    };
    block_named(p, "Block", name_b);
}

pub(crate) fn block_named(p: &mut Parser<'_>, name_a: &'static str, name_b: &'static str) {
    let saved_method_body = p.in_method_body;
    p.in_method_body = name_a == "MethodBody";
    let m = p.start();
    if !p.expect(L_BRACE) && p.ecj {
        p.in_method_body = saved_method_body;
        m.complete(p, BLOCK);
        return;
    }
    let brace = p.prev_range();
    let saved_bare = std::mem::replace(&mut p.bare_stmt_depth, 0);
    p.block_b_override = None;
    p.push_eof_frame(EofFrame {
        inserted: "}",
        name_a,
        name_b,
        brace: Some(brace),
        is_type: false,
        body: true,
        decl_anchor: false,
    });
    let errors_before = p.errors.len();
    let is_method_body = p.in_method_body;
    p.block_depth += 1;
    let stopped = block_statements_with(p, is_method_body);
    if !stopped {
        while p.at(CASE_KW) || p.at(DEFAULT_KW) {
            let text = p.nth_text(0).to_string();
            p.error_here_args(messages::ORPHANED, vec![text]);
            switch_groups(p, false);
        }
        let inserted = is_method_body
            && p.ecj
            && p.at(EOF)
            && p.only_insert_to_complete_since(errors_before)
            && p.ecj_eof_insertions(p.prev_range(), Vec::new(), EofMode::Missing, false);
        if !inserted {
            p.expect(R_BRACE);
        }
    }
    p.block_depth -= 1;
    p.pop_eof_frame();
    p.bare_stmt_depth = saved_bare;
    p.in_method_body = saved_method_body;
    m.complete(p, BLOCK);
}

fn suffix_frame(inserted: &'static str, name_a: &'static str) -> EofFrame {
    EofFrame {
        inserted,
        name_a,
        name_b: "BlockStatements",
        brace: None,
        is_type: false,
        body: false,
        decl_anchor: false,
    }
}

fn expect_semi_eof(p: &mut Parser<'_>, specific: &'static str) {
    if p.ecj && p.at(EOF) && p.bare_stmt_depth == 0 && !p.eof_done() {
        let name = if p.semi_list_started {
            specific
        } else {
            "BlockStatements"
        };
        let range = p.prev_range();
        p.ecj_eof_insertions(
            range,
            vec![(
                range,
                messages::INSERT_TO_COMPLETE,
                vec![";".to_string(), name.to_string()],
            )],
            EofMode::Terminator,
            false,
        );
    } else {
        p.expect(SEMICOLON);
    }
}

pub(crate) fn block_statements(p: &mut Parser<'_>) {
    block_statements_with(p, false);
}

fn block_statements_with(p: &mut Parser<'_>, is_method_body: bool) -> bool {
    let saved = p.semi_list_started;
    p.semi_list_started = false;
    let stopped = block_statements_loop(p, is_method_body);
    p.semi_list_started = saved;
    stopped
}

fn block_statements_loop(p: &mut Parser<'_>, is_method_body: bool) -> bool {
    let mut last_err_pos: Option<usize> = None;
    loop {
        if matches!(p.current(), R_BRACE | EOF) {
            return false;
        }
        if is_method_body
            && p.ecj
            && !p.modified_locals
            && !p.last_error_at_current()
            && starts_ecj_member_not_statement(p)
        {
            let range = p.prev_range();
            p.insert_to_complete(range, "}", "MethodBody");
            p.ecj_static_initializer_delete = p.at(STATIC_KW) && p.nth_at(1, L_BRACE);
            return true;
        }
        if matches!(p.current(), CASE_KW | DEFAULT_KW) {
            return false;
        }
        let start = p.position();
        let start_kind = p.current();
        block_statement(p);
        if last_err_pos == Some(p.position()) {
            return false;
        }
        if p.at_or_before_error_end() {
            super::skip(p, false, true, true, true);
            last_err_pos = Some(p.position());
        }
        if p.position() == start {
            if matches!(p.current(), R_BRACE | CASE_KW | DEFAULT_KW | EOF) {
                return false;
            }
            if !p.ecj && last_err_pos == Some(start) {
                continue;
            }
            p.bump_error();
        }
        if can_start_block_statement(start_kind)
            || (p.position() > start && p.prev_kind() == SEMICOLON)
        {
            p.semi_list_started = true;
        }
    }
}

pub(crate) fn trial_block(p: &mut Parser<'_>) -> bool {
    let mut last_err_pos = None;
    let mut statement = false;
    let mut declaration = false;
    let mut after_error = false;
    loop {
        let start = p.position();
        p.erroneous_stmt = false;
        let Some(kind) = block_statement(p) else {
            break;
        };
        let erroneous = kind == ERROR || (kind == EXPR_STMT && p.erroneous_stmt);
        if last_err_pos == Some(p.position()) {
            break;
        }
        if p.at_or_before_error_end() {
            super::skip(p, false, true, true, true);
            last_err_pos = Some(p.position());
        } else if p.position() == start {
            break;
        }
        let declares = is_declaration_statement(kind) || matches!(kind, LOCAL_VAR_DECL | BLOCK);
        statement |= after_error || (!declares && !erroneous);
        declaration |= declares;
        after_error = erroneous;
    }
    while p.at(CASE_KW) || p.at(DEFAULT_KW) {
        switch_groups(p, false);
    }
    statement || declaration && !after_error
}

fn is_declaration_statement(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL
    )
}

fn misplaced_part(p: &mut Parser<'_>, key: merapi_diag::MessageKey, catch: bool) {
    let range = p.current_range();
    p.retry_after(|p| {
        if catch {
            catch_clause(p);
        } else {
            p.bump_any();
            statement_as_block(p);
        }
    });
    p.push_error(range, key, vec![]);
}

fn generic_type_statement(p: &mut Parser<'_>, m: Marker) -> SyntaxKind {
    if p.at(VOID_KW) {
        let range = p.current_range();
        p.bump_any();
        p.push_error(range, messages::ILLEGAL_START_OF_EXPR, vec![]);
        if is_lax_ident(p.current()) {
            let decl_type = super::decls::finish_decl_type(p, None, true, false);
            return local_variable_rest(p, m, decl_type);
        }
        p.expect(SEMICOLON);
        return m.complete(p, ERROR).kind();
    }
    let restricted = super::decls::decl_type_restriction(p, true);
    let annotated_dims = super::types::annotated_dims(p);
    let ty = super::types::parse_type_unchecked(p);
    if is_lax_ident(p.current()) {
        let decl_type = super::decls::finish_decl_type(p, restricted, true, annotated_dims);
        return local_variable_rest(p, m, decl_type);
    }
    if let Some(ty) = ty {
        p.push_error_force(p.node_range(&ty), messages::NOT_STMT);
    }
    p.expect(SEMICOLON);
    m.complete(p, ERROR).kind()
}

fn is_yield_statement(p: &Parser<'_>) -> bool {
    match p.nth(1) {
        PLUS | MINUS | STRING_LITERAL | TEXT_BLOCK | TEMPLATE_BEGIN | CHAR_LITERAL
        | INT_LITERAL | LONG_LITERAL | FLOAT_LITERAL | DOUBLE_LITERAL | NULL_KW | IDENT
        | UNDERSCORE | TRUE_KW | FALSE_KW | NEW_KW | SWITCH_KW | THIS_KW | SUPER_KW | BYTE_KW
        | CHAR_KW | SHORT_KW | INT_KW | LONG_KW | FLOAT_KW | DOUBLE_KW | VOID_KW | BOOLEAN_KW => {
            true
        }
        PLUS2 | MINUS2 => !p.nth_at(2, SEMICOLON),
        BANG | TILDE => !p.nth_at(1, SEMICOLON),
        L_PAREN => {
            let mut lookahead = 2;
            let mut balance = 1;
            let mut has_comma = false;
            let mut in_type_args = false;
            let mut last;
            loop {
                last = p.nth(lookahead);
                if last == EOF || balance == 0 {
                    break;
                }
                match last {
                    L_PAREN => balance += 1,
                    R_PAREN => balance -= 1,
                    L_BRACE if p.ecj => balance += 1,
                    R_BRACE if p.ecj => balance -= 1,
                    COMMA => {
                        if balance == 1 && !in_type_args {
                            has_comma = true;
                        }
                    }
                    LT => in_type_args = true,
                    GT => in_type_args = false,
                    _ => {}
                }
                lookahead += 1;
            }
            (!has_comma && lookahead != 3) || last == ARROW
        }
        SEMICOLON => true,
        _ => false,
    }
}

pub(crate) fn block_statement(p: &mut Parser<'_>) -> Option<SyntaxKind> {
    p.local_type_depth += 1;
    let saved = p.arg_completion;
    p.arg_completion = "Expression";
    let done = crate::parser::guarded(p, block_statement_inner);
    p.arg_completion = saved;
    p.local_type_depth -= 1;
    done
}

fn block_statement_inner(p: &mut Parser<'_>) -> Option<SyntaxKind> {
    match p.current() {
        R_BRACE | CASE_KW | DEFAULT_KW | EOF => return None,
        SYNCHRONIZED_KW if !modified_local(p, 0) => return Some(statement(p)),
        L_BRACE | IF_KW | FOR_KW | WHILE_KW | DO_KW | TRY_KW | SWITCH_KW | RETURN_KW | THROW_KW
        | BREAK_KW | CONTINUE_KW | SEMICOLON | ELSE_KW | FINALLY_KW | CATCH_KW | ASSERT_KW => {
            return Some(statement(p));
        }
        kind if matches!(kind, AT | FINAL_KW) || modified_local(p, 0) => {
            let m = p.start();
            modifiers(p);
            suspect_default(p);
            if is_declaration(p) {
                return Some(type_decl(p, m).kind());
            }
            if let Some(count) = broken_generic_local(p) {
                for _ in 0..count {
                    p.bump_any();
                }
                return Some(m.complete(p, ERROR).kind());
            }
            let decl_type = parse_decl_type(p, true);
            return Some(local_variable_rest(p, m, decl_type));
        }
        ABSTRACT_KW | STRICTFP_KW | INTERFACE_KW | CLASS_KW | ENUM_KW => {
            let m = p.start();
            modifiers(p);
            suspect_default(p);
            if is_declaration(p) {
                return Some(type_decl(p, m).kind());
            }
            if p.ecj {
                p.error_expected(&[CLASS_KW, INTERFACE_KW, ENUM_KW]);
            } else {
                super::declaration_expected(p);
            }
            return Some(m.complete(p, ERROR).kind());
        }
        IDENT => {
            if !p.no_yield_statements
                && p.at_ckw(YIELD_KW)
                && is_yield_statement(p)
                && !(p.ecj && p.opens_body())
            {
                let m = p.start();
                p.bump_remap(YIELD_KW);
                exprs::expr(p, Ctx::default());
                p.expect(SEMICOLON);
                return Some(m.complete(p, YIELD_STMT).kind());
            }
            let sealed_local = (p.at_non_sealed(0) && local_class_follows(p, 3))
                || (p.at_ckw(SEALED_KW) && local_class_follows(p, 1))
                || (p.at_ckw(VALUE_KW) && local_class_follows(p, 1));
            if sealed_local {
                let m = p.start();
                modifiers(p);
                suspect_default(p);
                if is_declaration(p) {
                    return Some(type_decl(p, m).kind());
                }
                m.abandon(p);
            }
        }
        _ => {}
    }
    if is_record_start(p) {
        let m = p.start();
        modifiers(p);
        suspect_default(p);
        return Some(type_decl(p, m).kind());
    }
    if (matches!(p.current(), IDENT | UNDERSCORE) || p.at(THIS_KW) && !p.ecj) && p.nth_at(1, COLON)
    {
        let m = p.start();
        p.bump_any();
        p.bump(COLON);
        statement_as_block(p);
        return Some(m.complete(p, LABELED_STMT).kind());
    }
    if p.at(VOID_KW) && !p.ecj && !p.nth_at(1, DOT) {
        let m = p.start();
        return Some(generic_type_statement(p, m));
    }
    match scan_type(p, 0) {
        Some(end) if is_lax_ident(p.nth(end)) => {
            let m = p.start();
            if let Some(count) = broken_generic_local(p) {
                for _ in 0..count {
                    p.bump_any();
                }
                return Some(m.complete(p, ERROR).kind());
            }
            let decl_type = parse_decl_type(p, true);
            return Some(local_variable_rest(p, m, decl_type));
        }
        Some(end) if p.ecj && matches!(p.nth(end), SEMICOLON | R_BRACE | L_BRACE) => {
            let m = p.start();
            let decl_type = parse_decl_type(p, true);
            return Some(local_variable_rest(p, m, decl_type));
        }
        Some(end) if p.ecj && p.nth_at(end, EQ) && scan_has(p, end, LT) => {
            let m = p.start();
            let decl_type = parse_decl_type(p, true);
            return Some(local_variable_rest(p, m, decl_type));
        }
        Some(end)
            if p.ecj
                && p.nth_at(end, EQ)
                && p.nth_at(end + 1, SEMICOLON)
                && (p.nth(0).is_primitive_type() || scan_has(p, end, L_BRACK)) =>
        {
            let m = p.start();
            let decl_type = parse_decl_type(p, true);
            return Some(local_variable_rest(p, m, decl_type));
        }
        Some(end)
            if p.ecj
                && p.nth_at(end, EQ)
                && !matches!(p.nth(end + 1), SEMICOLON | R_BRACE | EOF)
                && (p.nth(0).is_primitive_type() || scan_has(p, end, L_BRACK)) =>
        {
            let m = p.start();
            parse_decl_type(p, true);
            let range = p.prev_range();
            p.push_error_force(range, messages::DOT_CLASS_EXPECTED);
            p.bump(EQ);
            variable_initializer(p);
            if p.at(SEMICOLON) {
                p.bump(SEMICOLON);
            }
            return Some(m.complete(p, ERROR).kind());
        }
        scanned if !p.ecj && starts_with_bare_type(p, scanned) => {
            let m = p.start();
            return Some(generic_type_statement(p, m));
        }
        None if starts_with_generic_name(p) => {
            let m = p.start();
            if let Some(count) = broken_generic_local(p) {
                for _ in 0..count {
                    p.bump_any();
                }
                return Some(m.complete(p, ERROR).kind());
            }
            let decl_type = parse_decl_type(p, true);
            if is_lax_ident(p.current()) {
                return Some(local_variable_rest(p, m, decl_type));
            }
            p.expect(SEMICOLON);
            return Some(m.complete(p, ERROR).kind());
        }
        _ => {}
    }
    Some(expression_statement(p, messages::NOT_STMT))
}

fn scan_has(p: &Parser<'_>, end: usize, kind: SyntaxKind) -> bool {
    let mut i = 0;
    while i < end {
        if p.nth(i) == AT {
            i = skip_annotation(p, i);
            continue;
        }
        if p.nth(i) == kind {
            return true;
        }
        i += 1;
    }
    false
}

fn starts_with_generic_name(p: &Parser<'_>) -> bool {
    if !p.at(IDENT) {
        return false;
    }
    let mut n = 1;
    while p.nth_at(n, DOT) && p.nth_at(n + 1, IDENT) {
        n += 2;
    }
    p.nth_at(n, LT)
}

fn suspect_default(p: &mut Parser<'_>) {
    let default = super::decls::modifier_flag(DEFAULT_KW);
    p.suspect_ecj(p.last_modifier_flags & default != 0);
}

fn local_class_follows(p: &Parser<'_>, mut n: usize) -> bool {
    loop {
        match p.nth(n) {
            ABSTRACT_KW | FINAL_KW | STATIC_KW | STRICTFP_KW => n += 1,
            CLASS_KW | INTERFACE_KW | ENUM_KW => return true,
            AT => {
                if p.nth_at(n + 1, INTERFACE_KW) {
                    return true;
                }
                n = super::types::skip_annotation(p, n);
            }
            IDENT => {
                if p.nth_at_ckw(n, RECORD_KW)
                    && p.nth_at(n + 1, IDENT)
                    && super::decls::records_allowed(p)
                {
                    return true;
                }
                if p.at_non_sealed(n) {
                    n += 3;
                } else if p.nth_at_ckw(n, SEALED_KW) || p.nth_at_ckw(n, VALUE_KW) {
                    n += 1;
                } else {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

fn broken_generic_local(p: &mut Parser<'_>) -> Option<usize> {
    if !p.ecj {
        return None;
    }
    let (count, span) = broken_generic_decl_shape(p)?;
    p.push_error_force(span, messages::INSERT_GT_TO_COMPLETE_REFERENCE_TYPE1);
    p.push_error_force(
        span,
        messages::INSERT_VAR_DECLARATORS_TO_COMPLETE_LOCAL_VAR_DECL,
    );
    Some(count)
}

fn local_variable_rest(p: &mut Parser<'_>, m: Marker, decl_type: DeclType) -> SyntaxKind {
    variable_declarators(p, decl_type);
    if p.at(SEMICOLON) {
        p.bump(SEMICOLON);
    } else if p.ecj && p.at(EOF) && p.bare_stmt_depth == 0 && !p.eof_done() {
        let name = if p.semi_list_started {
            "LocalVariableDeclarationStatement"
        } else {
            "BlockStatements"
        };
        let range = p.prev_range();
        p.ecj_eof_insertions(
            range,
            vec![(
                range,
                messages::INSERT_TO_COMPLETE,
                vec![";".to_string(), name.to_string()],
            )],
            EofMode::Terminator,
            false,
        );
    } else if p.ecj && can_start_block_statement(p.current()) && !p.last_error_at_current() {
        let range = p.prev_range();
        let name = if p.semi_list_started {
            "LocalVariableDeclarationStatement"
        } else {
            "BlockStatements"
        };
        p.push_error_force_args(
            range,
            messages::INSERT_TO_COMPLETE,
            vec![";".to_string(), name.to_string()],
        );
        p.note_error(p.current_range());
    } else {
        p.expect(SEMICOLON);
    }
    m.complete(p, LOCAL_VAR_DECL).kind()
}

fn ecj_yields(p: &Parser<'_>) -> bool {
    match p.current() {
        IDENT if p.nth_text(0) == "yield" => false,
        IDENT => scan_type(p, 0).is_none_or(|end| !is_lax_ident(p.nth(end))),
        kind => {
            matches!(
                kind,
                L_PAREN | NEW_KW | THIS_KW | SUPER_KW | PLUS | MINUS | PLUS2 | MINUS2 | BANG
            ) || matches!(kind, TILDE | TRUE_KW | FALSE_KW | NULL_KW)
                || kind.is_literal()
        }
    }
}

fn is_statement_expression(kind: SyntaxKind, first: SyntaxKind) -> bool {
    match kind {
        ASSIGN_EXPR | POSTFIX_EXPR | METHOD_CALL | NEW_EXPR | ERROR => true,
        PREFIX_EXPR => matches!(first, PLUS2 | MINUS2),
        _ => false,
    }
}

fn expression_statement(p: &mut Parser<'_>, invalid: MessageKey) -> SyntaxKind {
    let m = p.start();
    let first = p.current();
    let from = p.current_range().start();
    p.type_allowed_head = true;
    let e = exprs::expr(
        p,
        Ctx {
            stmt_expr: true,
            block_stmt: true,
            ..Default::default()
        },
    );
    p.type_allowed_head = false;
    let stmt_expr = e.is_some_and(|e| is_statement_expression(e.kind(), first));
    if let Some(e) = e
        && !is_statement_expression(e.kind(), first)
    {
        let range = match invalid == messages::NOT_STMT {
            true => p.node_range(&e),
            false => merapi_span::TextRange::new(from, p.prev_range().end()),
        };
        p.push_error_force(range, invalid);
    }
    let stmt_expr = stmt_expr || e.is_some() && invalid != messages::NOT_STMT;
    p.erroneous_stmt = !stmt_expr || e.is_none_or(|e| e.kind() == ERROR);
    if stmt_expr {
        expect_semi_eof(p, "Statement");
    } else {
        p.expect(SEMICOLON);
    }
    m.complete(p, EXPR_STMT).kind()
}

pub(crate) fn statement_as_block(p: &mut Parser<'_>) {
    let start = p.current_range();
    p.bare_stmt_depth += 1;
    let result = block_statement(p);
    p.bare_stmt_depth -= 1;
    match result {
        None => {
            p.error_here(messages::ILLEGAL_START_OF_STMT);
        }
        Some(LOCAL_VAR_DECL) => {
            let range = p.last_declarator_name.unwrap_or(start);
            p.push_error_force(range, messages::VARIABLE_NOT_ALLOWED);
        }
        Some(CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL) => {
            p.push_error(start, messages::CLASS_NOT_ALLOWED, vec![]);
        }
        Some(_) => {}
    }
}

pub(crate) fn par_expr(p: &mut Parser<'_>) {
    let m = p.start();
    p.expect(L_PAREN);
    if p.ecj && p.at(R_PAREN) && p.prev_kind() == L_PAREN {
        let range = p.prev_range();
        p.push_error_force_args(
            range,
            messages::EXPECTED_AFTER_THIS_TOKEN,
            vec!["(".to_string(), "Expression".to_string()],
        );
        p.note_error(p.current_range());
    } else {
        exprs::expr(p, Ctx::default());
    }
    p.expect(R_PAREN);
    m.complete(p, PAREN_EXPR);
}

pub(crate) fn statement(p: &mut Parser<'_>) -> SyntaxKind {
    if !p.at(L_BRACE) {
        p.block_b_override = None;
    }
    let m = p.start();
    let kind = match p.current() {
        L_BRACE => {
            m.abandon(p);
            block(p);
            return BLOCK;
        }
        IF_KW => {
            p.bump(IF_KW);
            par_expr(p);
            p.block_b_override = Some("Statement");
            p.push_eof_frame(suffix_frame("else Statement", "IfStatement"));
            p.no_rparen_depth += 1;
            statement_as_block(p);
            p.no_rparen_depth -= 1;
            p.pop_eof_frame();
            p.block_b_override = None;
            if p.eat(ELSE_KW) {
                p.no_rparen_depth += 1;
                statement_as_block(p);
                p.no_rparen_depth -= 1;
            }
            IF_STMT
        }
        FOR_KW => for_statement(p),
        WHILE_KW => {
            p.bump(WHILE_KW);
            par_expr(p);
            p.no_rparen_depth += 1;
            statement_as_block(p);
            p.no_rparen_depth -= 1;
            WHILE_STMT
        }
        DO_KW => {
            p.bump(DO_KW);
            p.push_eof_frame(suffix_frame("while ( Expression ) ;", "DoStatement"));
            p.no_rparen_depth += 1;
            statement_as_block(p);
            p.no_rparen_depth -= 1;
            p.pop_eof_frame();
            p.expect(WHILE_KW);
            par_expr(p);
            p.expect(SEMICOLON);
            DO_STMT
        }
        TRY_KW => try_statement(p),
        SWITCH_KW => {
            p.bump(SWITCH_KW);
            par_expr(p);
            switch_block(p, false);
            SWITCH_STMT
        }
        SYNCHRONIZED_KW => {
            p.bump(SYNCHRONIZED_KW);
            par_expr(p);
            block_named(p, "Block", "Block");
            SYNCHRONIZED_STMT
        }
        RETURN_KW => {
            p.bump(RETURN_KW);
            if !p.at(SEMICOLON) && !(p.ecj && p.at(EOF)) {
                exprs::expr(p, Ctx::default());
            }
            expect_semi_eof(p, "ReturnStatement");
            RETURN_STMT
        }
        THROW_KW => {
            p.bump(THROW_KW);
            exprs::expr(p, Ctx::default());
            expect_semi_eof(p, "ThrowStatement");
            THROW_STMT
        }
        BREAK_KW | CONTINUE_KW => {
            let kind = if p.at(BREAK_KW) {
                BREAK_STMT
            } else {
                CONTINUE_STMT
            };
            p.bump_any();
            if is_lax_ident(p.current()) {
                ident_or_error(p);
            }
            p.expect(SEMICOLON);
            kind
        }
        ASSERT_KW => {
            p.bump(ASSERT_KW);
            exprs::expr(p, Ctx::default());
            if p.eat(COLON) {
                exprs::expr(p, Ctx::default());
            }
            expect_semi_eof(p, "AssertStatement");
            ASSERT_STMT
        }
        SEMICOLON => {
            p.bump(SEMICOLON);
            EMPTY_STMT
        }
        ELSE_KW if !p.ecj => {
            misplaced_part(p, messages::ELSE_WITHOUT_IF, false);
            ERROR
        }
        FINALLY_KW if !p.ecj => {
            misplaced_part(p, messages::FINALLY_WITHOUT_TRY, false);
            ERROR
        }
        CATCH_KW if !p.ecj => {
            misplaced_part(p, messages::CATCH_WITHOUT_TRY, true);
            ERROR
        }
        ELSE_KW => {
            p.err_and_bump(messages::ELSE_WITHOUT_IF);
            ERROR
        }
        FINALLY_KW => {
            p.err_and_bump(messages::FINALLY_WITHOUT_TRY);
            ERROR
        }
        CATCH_KW => {
            p.error_here(messages::CATCH_WITHOUT_TRY);
            catch_clause(p);
            ERROR
        }
        _ => {
            m.abandon(p);
            return expression_statement(p, messages::NOT_STMT);
        }
    };
    m.complete(p, kind).kind()
}

fn modified_local(p: &Parser<'_>, mut n: usize) -> bool {
    if !p.modified_locals || !super::MODIFIER_KEYWORDS.contains(p.nth(n)) {
        return false;
    }
    while super::MODIFIER_KEYWORDS.contains(p.nth(n)) {
        n += 1;
    }
    !matches!(p.nth(n), L_BRACE | L_PAREN | COLON | ARROW)
}

fn for_statement(p: &mut Parser<'_>) -> SyntaxKind {
    p.bump(FOR_KW);
    p.expect(L_PAREN);
    let init_range = p.current_range();
    if !p.at(FINAL_KW)
        && !p.at(AT)
        && !modified_local(p, 0)
        && let Some(end) = scan_type(p, 0)
        && p.nth_at(end, COLON)
    {
        p.push_error_force_args(
            init_range,
            messages::BAD_INITIALIZER,
            vec!["for-loop".into()],
        );
        let decl = p.start();
        super::types::parse_type_unchecked(p);
        decl.complete(p, LOCAL_VAR_DECL);
        p.bump(COLON);
        exprs::expr(p, Ctx::default());
        p.expect(R_PAREN);
        p.no_rparen_depth += 1;
        statement_as_block(p);
        p.no_rparen_depth -= 1;
        return FOREACH_STMT;
    }
    let mut init_is_decl = false;
    if !p.at(SEMICOLON) {
        let init = p.start();
        let scan_end = scan_type(p, 0);
        let dot_class = p.ecj
            && scan_end.is_some_and(|end| {
                p.nth_at(end, EQ)
                    && !matches!(p.nth(end + 1), SEMICOLON | R_PAREN | EOF)
                    && !scan_has(p, end, LT)
                    && (p.nth(0).is_primitive_type() || scan_has(p, end, L_BRACK))
            });
        let is_decl = p.at(FINAL_KW)
            || p.at(AT)
            || modified_local(p, 0)
            || scan_end.is_some_and(|end| is_lax_ident(p.nth(end)))
            || (p.ecj && scan_end.is_some_and(|end| p.nth_at(end, SEMICOLON)))
            || (p.ecj && scan_end.is_some_and(|end| p.nth_at(end, EQ) && scan_has(p, end, LT)))
            || (p.ecj
                && scan_end.is_some_and(|end| {
                    p.nth_at(end, EQ)
                        && p.nth_at(end + 1, SEMICOLON)
                        && (p.nth(0).is_primitive_type() || scan_has(p, end, L_BRACK))
                }));
        if dot_class {
            let decl = p.start();
            parse_decl_type(p, true);
            decl.complete(p, LOCAL_VAR_DECL);
            let range = p.prev_range();
            p.push_error_force(range, messages::DOT_CLASS_EXPECTED);
            p.bump(EQ);
            variable_initializer(p);
        } else if is_decl {
            init_is_decl = true;
            let decl = p.start();
            modifiers(p);
            let mut decl_type = parse_decl_type(p, true);
            decl_type.ctx = DeclCtx::ForInit;
            let vd = p.start();
            let head = variable_declarator_head(p, DeclaratorCtx::ForInit);
            if p.at(COLON) {
                super::decls::check_restricted_decl_type(
                    p,
                    decl_type,
                    false,
                    head.dims,
                    head.annotated_dims,
                );
                vd.complete(p, VARIABLE_DECLARATOR);
                decl.complete(p, LOCAL_VAR_DECL);
                init.abandon(p);
                p.bump(COLON);
                exprs::expr(p, Ctx::default());
                p.expect(R_PAREN);
                p.no_rparen_depth += 1;
                statement_as_block(p);
                p.no_rparen_depth -= 1;
                return FOREACH_STMT;
            }
            variable_declarator_tail(p, vd, decl_type, false, head);
            while p.eat(COMMA) {
                variable_declarator(p, decl_type, true, DeclaratorCtx::ForInit);
            }
            decl.complete(p, LOCAL_VAR_DECL);
        } else {
            expression_list(p, true);
        }
        init.complete(p, FOR_INIT);
    }
    if p.eof_inserted {
        return FOR_STMT;
    }
    if p.for_rparen_recovered {
        p.for_rparen_recovered = false;
        p.expect(R_PAREN);
        p.no_rparen_depth += 1;
        statement_as_block(p);
        p.no_rparen_depth -= 1;
        return FOR_STMT;
    }
    if p.at(COLON) {
        p.push_error_force_args(
            init_range,
            messages::BAD_INITIALIZER,
            vec!["for-loop".into()],
        );
        p.bump(COLON);
        exprs::expr(p, Ctx::default());
        p.expect(R_PAREN);
        p.no_rparen_depth += 1;
        statement_as_block(p);
        p.no_rparen_depth -= 1;
        return FOREACH_STMT;
    }
    if p.ecj && p.at(EOF) && init_is_decl && p.bare_stmt_depth == 0 && !p.eof_done() {
        let name = if p.semi_list_started {
            "ForStatement"
        } else {
            "BlockStatements"
        };
        let range = p.prev_range();
        p.ecj_eof_insertions(
            range,
            vec![(
                range,
                messages::INSERT_TO_COMPLETE,
                vec!["; ; ) Statement".to_string(), name.to_string()],
            )],
            EofMode::Terminator,
            false,
        );
    } else {
        p.expect(SEMICOLON);
    }
    if !p.at(SEMICOLON) {
        exprs::expr(
            p,
            Ctx {
                for_cond: true,
                ..Default::default()
            },
        );
    }
    p.expect(SEMICOLON);
    if !p.at(R_PAREN) {
        let update = p.start();
        expression_list(p, false);
        update.complete(p, FOR_UPDATE);
    }
    p.expect(R_PAREN);
    p.no_rparen_depth += 1;
    statement_as_block(p);
    p.no_rparen_depth -= 1;
    FOR_STMT
}

fn starts_with_bare_type(p: &Parser<'_>, scanned: Option<usize>) -> bool {
    starts_with_generic_name(p)
        || scanned.is_some_and(|end| {
            !matches!(p.nth(end), DOT | COLON2 | L_BRACK)
                && (p.nth(0).is_primitive_type() || p.nth_at(end - 1, R_BRACK))
        })
}

fn expression_list(p: &mut Parser<'_>, for_init: bool) {
    loop {
        let m = p.start();
        let first = p.current();
        let first_of_init = for_init && !p.ecj && p.prev_kind() != COMMA;
        if first_of_init && starts_with_bare_type(p, scan_type(p, 0)) {
            if let Some(ty) = super::types::parse_type_unchecked(p) {
                p.push_error_force(p.node_range(&ty), messages::NOT_STMT);
            }
            m.complete(p, ERROR);
            if !p.eat(COMMA) {
                break;
            }
            continue;
        }
        p.type_allowed_head = first_of_init;
        if let Some(e) = exprs::expr(
            p,
            Ctx {
                stmt_expr: true,
                for_init,
                ..Default::default()
            },
        ) && !is_statement_expression(e.kind(), first)
        {
            let range = p.node_range(&e);
            p.push_error_force(range, messages::NOT_STMT);
        }
        m.complete(p, EXPR_STMT);
        if !p.eat(COMMA) {
            break;
        }
    }
}

fn try_statement(p: &mut Parser<'_>) -> SyntaxKind {
    let try_range = p.current_range();
    p.bump(TRY_KW);
    let mut has_resources = false;
    if p.at(L_PAREN) {
        let saved_try = p.resource_try_range.replace(try_range);
        let r = p.start();
        p.bump(L_PAREN);
        loop {
            resource(p);
            has_resources = true;
            if !p.eat(SEMICOLON) || p.at(R_PAREN) {
                break;
            }
        }
        p.expect(R_PAREN);
        let mut spec = r.complete(p, RESOURCE_SPEC);
        if p.eof_inserted {
            spec.change_kind(p, ERROR);
        }
        p.resource_try_range = saved_try;
    }
    p.push_eof_frame(suffix_frame(
        "Finally",
        if has_resources {
            "TryStatementWithResources"
        } else {
            "TryStatement"
        },
    ));
    p.no_rparen_depth += 1;
    block_named(p, "Block", "Block");
    p.no_rparen_depth -= 1;
    let mut has_catch = false;
    while p.at(CATCH_KW) {
        catch_clause(p);
        has_catch = true;
    }
    let mut has_finally = false;
    if p.at(FINALLY_KW) {
        p.pop_eof_frame();
        let f = p.start();
        p.bump(FINALLY_KW);
        block_named(p, "Block", "Block");
        f.complete(p, FINALLY_CLAUSE);
        has_finally = true;
    } else {
        p.pop_eof_frame();
    }
    if !has_catch && !has_finally && !has_resources && !p.eof_inserted {
        p.push_error_force(try_range, messages::TRY_WITHOUT_CATCH_FINALLY_OR_RESOURCES);
    }
    TRY_STMT
}

fn resource(p: &mut Parser<'_>) {
    let m = p.start();
    let is_decl =
        p.at(FINAL_KW) || p.at(AT) || scan_type(p, 0).is_some_and(|end| is_lax_ident(p.nth(end)));
    if is_decl {
        modifiers(p);
        let mut decl_type = parse_decl_type(p, true);
        decl_type.ctx = DeclCtx::Resource;
        variable_declarator(p, decl_type, false, DeclaratorCtx::Resource);
        p.recovered_eq = false;
    } else {
        let start_pos = p.position();
        let simple = p.ecj && is_lax_ident(p.current());
        let simple_assign = simple && p.nth_at(1, EQ) && !matches!(p.nth(2), EOF | SEMICOLON);
        let simple_var =
            simple && (p.nth(1) == EOF || (p.nth_at(1, SEMICOLON) && p.nth_at(2, EOF)));
        let expr = exprs::expr(p, Ctx::default());
        if !p.ecj
            && let Some(cm) = expr
            && !matches!(
                cm.kind(),
                NAME_EXPR | FIELD_ACCESS | THIS_EXPR | CLASS_LITERAL
            )
        {
            let pos = p.method_call_pos(&cm).unwrap_or_else(|| p.node_pos(&cm));
            p.push_error(
                merapi_span::TextRange::empty(pos),
                messages::TRY_WITH_RESOURCES_EXPR_NEEDS_VAR,
                Vec::new(),
            );
        }
        if p.ecj && p.prev_kind() == THIS_KW && p.position() > start_pos + 1 {
            let range = p.prev_range();
            super::decls::push_expected_on(p, range, "this", "Identifier");
        }
        let consumed = (simple_assign && p.position() >= start_pos + 3)
            || (simple_var && p.position() == start_pos + 1);
        if consumed && !p.eof_done() && (p.at(EOF) || (p.at(SEMICOLON) && p.nth(1) == EOF)) {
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
    m.complete(p, RESOURCE);
}

fn catch_clause(p: &mut Parser<'_>) {
    let m = p.start();
    let catch_range = p.current_range();
    p.bump(CATCH_KW);
    if p.ecj && p.at(L_BRACE) {
        p.push_error_force_args(
            catch_range,
            messages::EXPECTED,
            vec![
                "finally".to_string(),
                String::new(),
                "catch".to_string(),
                "finally".to_string(),
            ],
        );
        p.note_error(p.current_range());
        let param = p.start();
        param.complete(p, CATCH_PARAMETER);
        block(p);
        m.complete(p, CATCH_CLAUSE);
        return;
    }
    p.expect(L_PAREN);
    let param = p.start();
    if let Some(mods) = modifiers(p).filter(|_| !p.ecj) {
        super::decls::misplaced_modifier(p, mods.flags);
    }
    let ty = p.start();
    let mut parsed_type = parse_type(p).is_some();
    let mut union = false;
    while p.eat(PIPE) {
        parsed_type = parse_type(p).is_some() || parsed_type;
        union = true;
    }
    if union {
        ty.complete(p, UNION_TYPE);
    } else {
        ty.abandon(p);
    }
    if p.ecj && parsed_type && p.at(R_PAREN) {
        let range = p.prev_range();
        p.push_error_force_args(
            range,
            messages::INSERT_RPAREN_TO_COMPLETE,
            vec![
                "CatchFormalParameter".to_string(),
                "VariableDeclaratorId".to_string(),
            ],
        );
        p.note_error(p.current_range());
    } else {
        ident_or_error(p);
        while !p.ecj && p.eat(DOT) {
            ident_or_error(p);
        }
    }
    param.complete(p, CATCH_PARAMETER);
    p.expect(R_PAREN);
    block_named(p, "Block", "Block");
    m.complete(p, CATCH_CLAUSE);
}

pub(crate) fn switch_block(p: &mut Parser<'_>, is_expr: bool) {
    let m = p.start();
    if !p.expect(L_BRACE) && p.ecj {
        m.complete(p, SWITCH_BLOCK);
        return;
    }
    let brace = p.prev_range();
    let saved_bare = std::mem::replace(&mut p.bare_stmt_depth, 0);
    p.block_b_override = None;
    p.push_eof_frame(EofFrame {
        inserted: "}",
        name_a: "SwitchBlock",
        name_b: "SwitchBlock",
        brace: Some(brace),
        is_type: false,
        body: true,
        decl_anchor: false,
    });
    switch_groups(p, is_expr);
    p.expect(R_BRACE);
    p.pop_eof_frame();
    p.bare_stmt_depth = saved_bare;
    m.complete(p, SWITCH_BLOCK);
}

fn switch_groups(p: &mut Parser<'_>, is_expr: bool) {
    loop {
        match p.current() {
            CASE_KW | DEFAULT_KW => switch_group(p, is_expr),
            R_BRACE | EOF => return,
            _ => {
                p.error_expected_here(&[CASE_KW, DEFAULT_KW, R_BRACE]);
                p.bump_error();
            }
        }
    }
}

fn switch_group(p: &mut Parser<'_>, is_expr: bool) {
    let m = p.start();
    let label = p.start();
    let mut last_is_pattern = false;
    if p.at(DEFAULT_KW) {
        p.bump(DEFAULT_KW);
    } else {
        let case_range = p.current_range();
        p.bump(CASE_KW);
        if p.ecj && p.at(COLON) {
            p.push_error_force_args(
                case_range,
                messages::EXPECTED_AFTER_THIS_TOKEN,
                vec!["case".to_string(), "CaseLabelElement".to_string()],
            );
            p.note_error(p.current_range());
        } else {
            let mut allow_default = false;
            loop {
                let (is_pattern, is_null) = case_label(p, allow_default);
                last_is_pattern = is_pattern;
                if !p.at(COMMA) {
                    break;
                }
                p.bump(COMMA);
                allow_default = is_null;
            }
        }
    }
    if p.at_ckw(WHEN_KW) {
        let g = p.start();
        let when_range = p.current_range();
        p.bump_remap(WHEN_KW);
        exprs::expr(
            p,
            Ctx {
                no_lambda: true,
                ..Default::default()
            },
        );
        g.complete(p, GUARD);
        if !last_is_pattern {
            p.push_error(when_range, messages::GUARD_NOT_ALLOWED, vec![]);
        }
    }
    label.complete(p, SWITCH_LABEL);
    if p.at(ARROW) {
        p.bump(ARROW);
        if is_expr {
            if p.at(THROW_KW) || p.at(L_BRACE) {
                if p.at(L_BRACE) {
                    p.block_b_override = Some("Block");
                }
                statement(p);
            } else {
                let e = p.start();
                exprs::expr(p, Ctx::default());
                p.expect(SEMICOLON);
                e.complete(p, EXPR_STMT);
            }
        } else {
            let start = p.current_range();
            if p.at(L_BRACE) {
                p.block_b_override = Some("Block");
            }
            let kind = match p.ecj && ecj_yields(p) {
                true => Some(expression_statement(p, messages::ECJ_NOT_STATEMENT)),
                false => block_statement(p),
            };
            p.block_b_override = None;
            match kind {
                None => p.error_here(messages::ILLEGAL_START_OF_STMT),
                Some(EXPR_STMT | BLOCK | THROW_STMT) => {}
                Some(LOCAL_VAR_DECL) if !p.ecj => {
                    let range = p.last_declarator_name.unwrap_or(start);
                    p.push_error_force(range, messages::VARIABLE_NOT_ALLOWED);
                }
                Some(
                    CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL,
                ) if !p.ecj => {
                    p.push_error(start, messages::CLASS_NOT_ALLOWED, vec![]);
                }
                Some(_) => p.push_error(start, messages::SWITCH_CASE_UNEXPECTED_STATEMENT, vec![]),
            }
        }
        m.complete(p, SWITCH_RULE);
    } else {
        if !p.eat(COLON) {
            p.error_expected(&[COLON, ARROW]);
        }
        block_statements(p);
        m.complete(p, SWITCH_GROUP);
    }
}

fn case_label(p: &mut Parser<'_>, allow_default: bool) -> (bool, bool) {
    if p.at(DEFAULT_KW) {
        if !allow_default && !p.ecj {
            p.error_here(messages::DEFAULT_LABEL_NOT_ALLOWED);
        }
        let m = p.start();
        p.bump(DEFAULT_KW);
        m.complete(p, DEFAULT_LABEL);
        return (false, false);
    }
    let m = p.start();
    let pm = p.start();
    let mods = exprs::pattern_modifiers(p);
    let is_pattern =
        mods.any() || super::types::analyze_pattern(p, 0) == super::types::PatternResult::Pattern;
    if is_pattern {
        exprs::pattern_rest(p, pm, mods);
        m.complete(p, CASE_PATTERN);
        return (true, false);
    }
    pm.abandon(p);
    let is_null = p.at(NULL_KW) && matches!(p.nth(1), COMMA | ARROW | COLON)
        || (p.at(NULL_KW) && p.nth_at_ckw(1, WHEN_KW));
    exprs::expr(
        p,
        Ctx {
            no_lambda: true,
            ..Default::default()
        },
    );
    m.complete(p, CASE_CONSTANT);
    (false, is_null)
}
