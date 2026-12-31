use merapi_diag::Diagnostic;
use merapi_span::{Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::ecj_messages as em;
use crate::enter::Sources;
use crate::messages;
use crate::unused::{statement_range, trimmed_range};

fn node_at(
    root: &SyntaxNode,
    pos: TextSize,
    accept: impl Fn(&SyntaxNode) -> bool,
) -> Option<SyntaxNode> {
    let token = root.token_at_offset(pos).right_biased()?;
    token
        .parent_ancestors()
        .take_while(|n| n.text_range().start() <= pos)
        .find(|n| accept(n) && crate::attr::pref(n) == pos)
}

fn exception_site(root: &SyntaxNode, pos: TextSize) -> Option<TextRange> {
    let node = node_at(root, pos, |n| {
        matches!(n.kind(), METHOD_CALL | NEW_EXPR | THROW_STMT)
    })
    .or_else(|| {
        let token = root.token_at_offset(pos).right_biased()?;
        token
            .parent_ancestors()
            .find(|n| n.kind() == THROW_STMT && n.text_range().start() == pos)
    })?;
    Some(match node.kind() {
        METHOD_CALL => statement_range(&node),
        _ => trimmed_range(&node),
    })
}

pub(crate) fn unknown_type(ty: &merapi_model::Type) -> bool {
    match ty {
        merapi_model::Type::Array(element) => unknown_type(element),
        _ => matches!(ty, merapi_model::Type::Error),
    }
}

pub(crate) fn declared_return_type(node: &SyntaxNode) -> String {
    let method = node.ancestors().find_map(ast::MethodDecl::cast);
    let Some((method, ty)) = method.and_then(|m| m.return_type().map(|ty| (m, ty))) else {
        return String::new();
    };
    let mut shown: Vec<String> = Vec::new();
    let mut inner = ty.syntax().descendants();
    let generic = inner.any(|n| n.kind() == TYPE_ARGUMENTS);
    let tokens = ty.syntax().descendants_with_tokens();
    for token in tokens.filter_map(|e| e.into_token()) {
        let mut above = token.parent_ancestors();
        if token.kind().is_trivia() || above.any(|n| n.kind() == ANNOTATION) {
            continue;
        }
        let package = |name: &String| !generic || name.starts_with(char::is_lowercase);
        match token.kind() {
            DOT if shown.last().is_some_and(package) => {
                shown.pop();
            }
            EXTENDS_KW | SUPER_KW | AMP => shown.push(format!(" {} ", token.text())),
            _ => shown.push(token.text().to_string()),
        }
    }
    let dimensions = method.syntax().children().filter(|n| n.kind() == DIMS);
    let dimensions = dimensions.flat_map(|n| n.descendants_with_tokens());
    let count = dimensions.filter(|e| e.kind() == L_BRACK).count();
    shown.concat() + &"[]".repeat(count)
}

pub fn skip_unreachable(sources: &crate::Sources, found: &mut Vec<Diagnostic>) {
    let mut skipped: Vec<(Span, TextSize)> = Vec::new();
    for d in found.iter().filter(|d| d.key == messages::UNREACHABLE) {
        let Some(span) = d.primary.as_ref().map(|l| l.span) else {
            continue;
        };
        let Some(file) = sources.files.iter().find(|f| f.file == span.file) else {
            continue;
        };
        let root = SyntaxNode::new_root(file.green.clone());
        let token = root.token_at_offset(span.range.start()).right_biased();
        let mut around = token.into_iter().flat_map(|t| t.parent_ancestors());
        let Some(mut stmt) = around.find(|n| ast::Stmt::can_cast(n.kind())) else {
            continue;
        };
        while let Some(parent) = stmt.parent()
            && ast::Stmt::can_cast(parent.kind())
            && parent.text_range().start() == stmt.text_range().start()
        {
            stmt = parent;
        }
        let list = stmt.parent();
        let list = list.filter(|n| matches!(n.kind(), BLOCK | SWITCH_GROUP));
        skipped.push((span, list.unwrap_or(stmt).text_range().end()));
    }
    found.retain(|d| {
        let Some(at) = d.primary.as_ref().map(|l| l.span) else {
            return true;
        };
        !skipped.iter().any(|&(first, end)| {
            let start = at.range.start();
            first.file == at.file
                && (start > first.range.start() || d.key != messages::UNREACHABLE)
                && (first.range.start()..end).contains(&start)
        })
    });
}

pub fn missing_return(sources: &crate::Sources, d: &mut Diagnostic) {
    if d.key != crate::messages::MISSING_RETURN
        && d.key != crate::messages::MISSING_RETURN_HINT_MISSING_DEFAULT
    {
        return;
    }
    if d.args.first().is_none_or(|a| !a.is_empty()) {
        return;
    }
    let Some(span) = d.primary.as_ref().map(|l| l.span) else {
        return;
    };
    let Some(file) = sources.files.iter().find(|f| f.file == span.file) else {
        return;
    };
    let root = SyntaxNode::new_root(file.green.clone());
    let token = root.token_at_offset(span.range.start()).right_biased();
    if let Some(node) = token.and_then(|t| t.parent()) {
        d.args[0] = declared_return_type(&node);
    }
}

pub fn declaration_places(d: &mut Diagnostic, tree: Option<&rowan::GreenNode>) {
    let keys = [
        merapi_syntax::messages::VARARGS_MUST_BE_LAST,
        merapi_syntax::messages::INSTANCE_INITIALIZER_NOT_ALLOWED_IN_RECORDS,
        messages::CALL_MUST_BE_FIRST_STMT_IN_CTOR,
        messages::CALL_MUST_BE_FIRST,
        messages::CTOR_CALLS_NOT_ALLOWED_HERE,
        messages::REDUNDANT_SUPERCLASS_INIT,
    ];
    let (Some(label), Some(tree)) = (&mut d.primary, tree) else {
        return;
    };
    if !keys.contains(&d.key) {
        return;
    }
    let root = SyntaxNode::new_root(tree.clone());
    let pos = label.span.range.start();
    if d.key == keys[0] {
        if let Some((ty, owner, record)) = variable_arity(&root, pos) {
            d.args = vec![ty, owner];
            if record {
                d.key = em::RECORD_ILLEGAL_VARARG;
            }
        }
        return;
    }
    let kind = match d.key == keys[1] {
        true => BLOCK,
        false => EXPR_STMT,
    };
    let token = root.token_at_offset(pos).right_biased();
    let mut around = token.into_iter().flat_map(|t| t.parent_ancestors());
    if let Some(node) = around.find(|n| n.kind() == kind) {
        label.span.range = trimmed_range(&node);
    }
}

pub fn literal_out_of_range(d: &mut Diagnostic, tree: Option<&rowan::GreenNode>) {
    if d.key == merapi_syntax::messages::INT_NUMBER_TOO_LARGE
        && let (Some(label), Some(tree)) = (&mut d.primary, tree)
    {
        label.span.range = parenthesized(&SyntaxNode::new_root(tree.clone()), label.span.range);
    }
}

pub fn repeated_modifier(d: &mut Diagnostic, tree: Option<&rowan::GreenNode>) {
    if d.key != merapi_syntax::messages::REPEATED_MODIFIER {
        return;
    }
    let (Some(label), Some(tree)) = (&mut d.primary, tree) else {
        return;
    };
    let root = SyntaxNode::new_root(tree.clone());
    let token = root
        .token_at_offset(label.span.range.start())
        .right_biased();
    let mods = token.and_then(|t| t.parent_ancestors().find(|n| n.kind() == MODIFIERS));
    let Some(decl) = mods.and_then(|m| m.parent()) else {
        return;
    };
    let class_name = |n: &SyntaxNode| {
        let mut tokens = n.children_with_tokens().filter_map(|e| e.into_token());
        tokens.find(|t| t.kind() == IDENT)
    };
    let own = class_name(&decl).map(|t| (t.text().to_string(), t.text_range()));
    let variable = decl.children().find(|n| n.kind() == VARIABLE_DECLARATOR);
    let variable = variable.and_then(|n| class_name(&n));
    let variable = variable.map(|t| (t.text().to_string(), t.text_range()));
    let (key, named, outer) = match decl.kind() {
        FIELD_DECL => (em::DUPLICATE_FIELD_MODIFIER, variable, None),
        LOCAL_VAR_DECL => {
            let around = decl.parent().and_then(|b| b.parent());
            let body =
                |n: &SyntaxNode| matches!(n.kind(), METHOD_DECL | CONSTRUCTOR_DECL | LAMBDA_EXPR);
            let key = match around.as_ref().is_some_and(body) {
                true => em::DUPLICATE_PARAMETER_MODIFIER,
                false => em::DUPLICATE_VARIABLE_MODIFIER,
            };
            (key, variable, None)
        }
        METHOD_DECL | CONSTRUCTOR_DECL => {
            let classes = decl
                .ancestors()
                .filter(|n| crate::enter::class_decl_kind(n.kind()));
            let mut names: Vec<String> = classes
                .filter_map(|n| class_name(&n))
                .map(|t| t.text().to_string())
                .collect();
            names.reverse();
            let named = own.map(|(name, range)| {
                let list = decl.children().find(|n| n.kind() == PARAMETER_LIST);
                let end = list.map_or(range.end(), |l| trimmed_range(&l).end());
                (name, TextRange::new(range.start(), end))
            });
            (em::DUPLICATE_METHOD_MODIFIER, named, Some(names.join(".")))
        }
        PARAMETER => (em::DUPLICATE_PARAMETER_MODIFIER, own, None),
        _ => (d.key, own, None),
    };
    let Some((name, range)) = named else {
        return;
    };
    label.span.range = range;
    d.key = key;
    d.args = outer.into_iter().chain([name]).collect();
}

pub(crate) fn imported_name(tree: &crate::Green, at: Span) -> Span {
    let root = SyntaxNode::new_root(tree.clone());
    let token = root.token_at_offset(at.range.start()).right_biased();
    let import = token.and_then(|t| t.parent_ancestors().find(|n| n.kind() == IMPORT_DECL));
    let name = import.and_then(|n| n.children().find(|n| n.kind() == NAME));
    name.map_or(at, |n| Span::new(at.file, trimmed_range(&n)))
}

pub fn module_reference(d: &mut Diagnostic, tree: Option<&rowan::GreenNode>) {
    let keys = [
        messages::REQUIRED_MODULE_NOT_FOUND,
        messages::PACKAGE_EMPTY_OR_NOT_FOUND,
        messages::DUPLICATE_REQUIRES,
        crate::ecj_messages::CYCLIC_MODULE_DEPENDENCY,
    ];
    let (Some(label), Some(tree)) = (&mut d.primary, tree) else {
        return;
    };
    if !keys.contains(&d.key) {
        return;
    }
    let root = SyntaxNode::new_root(tree.clone());
    let token = root
        .token_at_offset(label.span.range.start())
        .right_biased();
    let name = token.and_then(|t| t.parent_ancestors().find(|n| n.kind() == NAME));
    if let Some(name) = name {
        label.span.range = trimmed_range(&name);
    }
}

fn class_name(root: &SyntaxNode, pos: TextSize) -> Option<TextRange> {
    let token = root.token_at_offset(pos).right_biased()?;
    let decl = token
        .parent_ancestors()
        .find(|n| crate::enter::class_decl_kind(n.kind()))?;
    let name = ast::TypeDecl::cast(decl).and_then(|d| crate::enter::decl_name(&d))?;
    Some(name.text_range())
}

fn unreachable_statement(root: &SyntaxNode, pos: TextSize) -> Option<TextRange> {
    let token = root.token_at_offset(pos).right_biased()?;
    if let Some(local) = token
        .parent_ancestors()
        .find(|n| ast::Stmt::can_cast(n.kind()))
        .filter(|n| n.kind() == LOCAL_VAR_DECL)
        && local
            .children()
            .find(|n| n.kind() == VARIABLE_DECLARATOR)
            .is_some_and(|first| first.text_range().contains(pos))
    {
        return Some(trimmed_range(&local));
    }
    let stmt = token
        .parent_ancestors()
        .take_while(|n| n.text_range().start() == pos)
        .filter(|n| ast::Stmt::can_cast(n.kind()))
        .last()?;
    if stmt.kind() == EXPR_STMT {
        return Some(trimmed_range(&stmt));
    }
    Some(crate::unused::stmt_range(&stmt))
}

pub(crate) fn method_name(call: &SyntaxNode) -> Option<TextRange> {
    let args = call.children().find(|n| n.kind() == ARG_LIST)?;
    let name = std::iter::successors(args.first_token()?.prev_token(), |t| t.prev_token())
        .find(|t| !t.kind().is_trivia())?;
    Some(name.text_range())
}

fn whole_expression(root: &SyntaxNode, range: TextRange) -> Option<TextRange> {
    let token = root.token_at_offset(range.start()).right_biased()?;
    let mut best = None;
    for n in token.parent_ancestors() {
        let r = trimmed_range(&n);
        if r.start() > range.start() || r.end() < range.end() {
            continue;
        }
        if r.end() != range.end()
            || (best.is_some() && matches!(n.kind(), ASSIGN_EXPR | CONDITIONAL_EXPR | LAMBDA_EXPR))
        {
            break;
        }
        if ast::Expr::can_cast(n.kind()) {
            best = Some(r);
        } else if n.kind() != ARG_LIST {
            break;
        }
    }
    best
}

fn selected_expression(root: &SyntaxNode, range: TextRange) -> Option<TextRange> {
    let token = root.token_at_offset(range.start()).right_biased()?;
    if !matches!(token.kind(), DOT | L_PAREN) {
        return None;
    }
    let mut nodes = token.parent_ancestors();
    let node = nodes.find(|n| ast::Expr::can_cast(n.kind()))?;
    let whole = trimmed_range(&node);
    (whole.end() == range.end()).then_some(whole)
}

fn missing_qualifier(root: &SyntaxNode, range: TextRange, name: &str) -> Option<TextRange> {
    let token = root.token_at_offset(range.start()).right_biased()?;
    if token.kind() != DOT {
        return None;
    }
    let node = token.parent()?;
    let whole = trimmed_range(&node);
    let first = root.token_at_offset(whole.start()).right_biased()?;
    let names = std::iter::successors(Some(first), |t| t.next_token());
    let names = names.filter(|t| t.kind() == IDENT);
    let last = names.take(name.split('.').count()).last()?;
    let found = TextRange::new(whole.start(), last.text_range().end());
    (found.end() <= range.start()).then_some(found)
}

fn variable_arity(root: &SyntaxNode, pos: TextSize) -> Option<(String, String, bool)> {
    let token = root.token_at_offset(pos).right_biased()?;
    let parameter = token
        .parent_ancestors()
        .find(|n| matches!(n.kind(), PARAMETER | RECORD_COMPONENT))?;
    let ty = parameter.children().find_map(ast::Type::cast)?;
    let owner = parameter.ancestors().find(|n| {
        matches!(
            n.kind(),
            METHOD_DECL | CONSTRUCTOR_DECL | RECORD_DECL | LAMBDA_EXPR
        )
    })?;
    let tokens = owner.children_with_tokens().filter_map(|e| e.into_token());
    let name = tokens.filter(|t| t.kind() == IDENT).last()?;
    let shown = trimmed_text(ty.syntax());
    Some((shown, name.text().to_string(), owner.kind() == RECORD_DECL))
}

fn trimmed_text(node: &SyntaxNode) -> String {
    let text = node.text().to_string();
    text.trim().to_string()
}

fn widen(root: &SyntaxNode, range: TextRange, key: merapi_diag::MessageKey) -> Option<TextRange> {
    if key == crate::lint_messages::POSSIBLE_FALL_THROUGH {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let label = token.parent_ancestors().find(|n| {
            matches!(n.kind(), SWITCH_LABEL | DEFAULT_LABEL)
                && n.text_range().start() == range.start()
        })?;
        return Some(trimmed_range(&label));
    }
    if key == messages::RULE_COMPLETES_NORMALLY
        || key == messages::SWITCH_EXPRESSION_COMPLETES_NORMALLY
    {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let mut tokens = std::iter::successors(Some(token), |t| t.prev_token());
        let end = match key == messages::RULE_COMPLETES_NORMALLY {
            true => tokens.next()?.text_range().end(),
            false => {
                let last = tokens.skip(1).find(|t| !t.kind().is_trivia())?;
                let parent = last.parent()?.kind();
                let before =
                    last.kind() == SEMICOLON && matches!(parent, EXPR_STMT | LOCAL_VAR_DECL);
                match before {
                    true => last.text_range().start(),
                    false => last.text_range().end(),
                }
            }
        };
        let start = end.checked_sub(TextSize::from(2))?;
        return Some(TextRange::new(start, end));
    }
    if key == messages::FLOWS_THROUGH_TO_PATTERN {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let label = token
            .parent_ancestors()
            .find(|n| n.kind() == SWITCH_LABEL && n.text_range().start() <= range.start())?;
        return Some(trimmed_range(&label));
    }
    if key == crate::lint_messages::FINALLY_CANNOT_COMPLETE {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let clause = token
            .parent_ancestors()
            .find(|n| n.kind() == FINALLY_CLAUSE)?;
        let block = clause.children().find(|n| n.kind() == BLOCK)?;
        return Some(block.text_range());
    }
    if key == messages::CANNOT_THROW_TYPE
        && let Some(union) = root
            .token_at_offset(range.start())
            .right_biased()
            .and_then(|token| {
                token
                    .parent_ancestors()
                    .find(|n| n.kind() == UNION_TYPE && n.text_range() == range)
            })
    {
        return Some(trimmed_range(&union));
    }
    if matches!(
        key,
        messages::EXCEPT_ALREADY_CAUGHT
            | messages::EXCEPT_NEVER_THROWN
            | messages::UNREACHABLE_CATCH
            | messages::UNREACHABLE_CATCH1
            | messages::CANNOT_THROW_TYPE
            | messages::INVALID_CATCH_BLOCK_SEQUENCE
            | messages::MASKED_CATCH
    ) {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let mut node = token
            .parent_ancestors()
            .find(|n| ast::Type::can_cast(n.kind()) && n.text_range().start() == range.start())?;
        while let Some(parent) = node.parent()
            && ast::Type::can_cast(parent.kind())
            && parent.kind() != UNION_TYPE
            && parent.text_range().start() == range.start()
        {
            node = parent;
        }
        let trimmed = trimmed_range(&node);
        if node.kind() == CLASS_TYPE
            && let Some(args) = node.children().find(|n| n.kind() == TYPE_ARGUMENTS)
        {
            let end = args.text_range().start();
            if end > trimmed.start() && end < trimmed.end() {
                return Some(TextRange::new(trimmed.start(), end));
            }
        }
        return Some(trimmed);
    }
    if key == merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let array = token
            .parent_ancestors()
            .find(|n| n.kind() == ARRAY_TYPE && n.text_range().start() == range.start())?;
        return Some(array.text_range());
    }
    if key == messages::CANT_RESOLVE_METHOD
        || key == messages::REF_AMBIGUOUS
        || key == messages::CANT_APPLY_METHOD
        || key == messages::CANT_APPLY_SYMBOLS
    {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let call = token
            .parent_ancestors()
            .find(|n| n.kind() == METHOD_CALL && n.text_range().contains_range(range))?;
        let name = method_name(&call)?;
        return range.contains_range(name).then_some(name);
    }
    if [
        messages::NOT_A_VARIABLE,
        messages::INC_NOT_VARIABLE,
        messages::NO_ENCL_INSTANCE_IN_SCOPE,
        messages::NOT_ENCL_CLASS,
    ]
    .contains(&key)
    {
        return selected_expression(root, range);
    }
    if [
        messages::CONST_EXPR_REQ,
        messages::STRING_CONST_REQ,
        messages::DUPLICATE_CASE_LABEL,
        messages::GUARD_HAS_CONSTANT_EXPRESSION_FALSE,
    ]
    .contains(&key)
    {
        return selected_expression(root, range).or_else(|| whole_expression(root, range));
    }
    if key == messages::NON_STATIC_METHOD {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let call = token
            .parent_ancestors()
            .find(|n| n.kind() == METHOD_CALL && n.text_range().contains_range(range))?;
        let name = method_name(&call)?;
        let implicit = trimmed_range(&call).start() == name.start();
        return (implicit && range.contains_range(name)).then_some(name);
    }
    if key == messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED
        || key == messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
        || key == messages::FIELD_MIGHT_ALREADY_BE_ASSIGNED
        || key == messages::FIELD_MIGHT_BE_ASSIGNED_IN_LOOP
    {
        let dot = root.token_at_offset(range.start()).right_biased();
        let dot = dot.filter(|t| t.kind() == DOT)?;
        return std::iter::successors(dot.next_token(), |t| t.next_token())
            .find(|t| t.kind() == IDENT)
            .map(|t| t.text_range());
    }
    if key == messages::NON_STATIC_VAR || key == em::STATIC_REFERENCE_TO_OUTER_LOCAL {
        let at = root.token_at_offset(range.start()).right_biased();
        let name = std::iter::successors(at, |t| t.next_token()).find(|t| t.kind() == IDENT)?;
        let named = |n: &SyntaxNode| matches!(n.kind(), NAME_EXPR | FIELD_ACCESS);
        let whole = name.parent_ancestors().take_while(named).last()?;
        let simple = |n: SyntaxNode| named(&n);
        let start = if range.start() < name.text_range().start() {
            range.start()
        } else {
            name.text_range().start()
        };
        let end = trimmed_range(&whole).end().max(range.end());
        return whole
            .descendants()
            .all(simple)
            .then(|| TextRange::new(start, end));
    }
    if key == messages::RECURSIVE_CTOR_INVOCATION {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let call = token.parent_ancestors().find(|n| n.kind() == EXPR_STMT)?;
        return Some(trimmed_range(&call));
    }
    if key == messages::CANT_ASSIGN_FINAL_FIELD {
        let dot = root
            .token_at_offset(range.start())
            .right_biased()
            .filter(|t| t.kind() == DOT)?;
        let name = std::iter::successors(dot.next_token(), |t| t.next_token())
            .find(|t| !t.kind().is_trivia())?;
        return Some(name.text_range());
    }
    if key == messages::UNEXPECTED_RETURN_VALUE {
        let token = root.token_at_offset(range.start()).right_biased()?;
        let ret = token.parent_ancestors().find(|n| n.kind() == RETURN_STMT)?;
        return Some(trimmed_range(&ret));
    }
    if key == messages::INCOMPARABLE_TYPES
        && root
            .token_at_offset(range.start())
            .right_biased()
            .is_some_and(|t| {
                t.parent_ancestors()
                    .any(|n| ast::Expr::can_cast(n.kind()) && trimmed_range(&n) == range)
            })
    {
        return Some(range);
    }
    if key == messages::INCOMPATIBLE_TYPES
        || key == crate::ecj_messages::INCOMPATIBLE_CASE_TYPE
        || key == crate::ecj_messages::NULL_CASE_ONLY_OR_FIRST
        || key == crate::ecj_messages::ENUM_CONSTANT_IN_PARENTHESES
        || key == messages::PATTERN_OR_ENUM_REQ
        || key == messages::ENUM_LABEL_MUST_BE_ENUM_CONSTANT
        || key == messages::POSSIBLE_LOSS
        || key == messages::UNCHECKED_ASSIGN
        || key == messages::UNCHECKED_CAST_TO_TYPE
        || key == messages::INCONVERTIBLE_CAST
        || key == messages::INCOMPARABLE_TYPES
        || key == messages::INCOMPATIBLE_IN_CONDITIONAL
        || key == messages::POSSIBLE_LOSS_IN_CONDITIONAL
        || key == messages::INCOMPATIBLE_IN_SWITCH_EXPRESSION
        || key == messages::POSSIBLE_LOSS_IN_SWITCH_EXPRESSION
    {
        if range.is_empty() {
            return None;
        }
        let whole = whole_expression(root, range);
        return match key == messages::UNCHECKED_CAST_TO_TYPE {
            true => whole.map(|whole| parenthesized(root, whole)),
            false => whole,
        };
    }
    None
}

fn parenthesized(root: &SyntaxNode, range: TextRange) -> TextRange {
    let token = root.token_at_offset(range.start()).right_biased();
    let mut nodes = token
        .into_iter()
        .flat_map(|t| t.parent_ancestors())
        .skip_while(|n| trimmed_range(n) != range);
    let outer = nodes.by_ref().skip(1).take_while(|n| {
        let statement = |p: SyntaxNode| ast::Stmt::can_cast(p.kind());
        n.kind() == PAREN_EXPR && !n.parent().is_some_and(statement)
    });
    outer.last().map_or(range, |n| trimmed_range(&n))
}

fn restricted_whole_type(
    root: &SyntaxNode,
    range: TextRange,
) -> Option<Option<(TextRange, String, u32)>> {
    let token = root.token_at_offset(range.start()).right_biased()?;
    let mut node = token
        .parent_ancestors()
        .find(|n| matches!(n.kind(), CLASS_TYPE | NAME) && n.text_range().contains_range(range))?;
    while let Some(parent) = node.parent()
        && parent.kind() == node.kind()
        && parent.text_range().contains_range(range)
    {
        node = parent;
    }
    if node.descendants().any(|n| n.kind() == TYPE_ARGUMENTS) {
        return Some(None);
    }
    let last = node
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| matches!(t.kind(), IDENT | UNDERSCORE))
        .last()?;
    let name = last.text().to_string();
    let Some(feature) = restricted_feature(&name) else {
        return Some(None);
    };
    let mut whole = node.text_range();
    for ancestor in node.ancestors().skip(1) {
        if ancestor.kind() == ARRAY_TYPE && ancestor.text_range().start() == whole.start() {
            whole = ancestor.text_range();
        } else {
            break;
        }
    }
    Some(Some((whole, name, feature)))
}

pub fn restricted_type_name(d: &mut Diagnostic, source: u32, tree: Option<&crate::Green>) {
    if d.key == messages::VAR_NOT_ALLOWED_HERE
        && let (Some(tree), Some(label)) = (tree, d.primary.as_mut())
        && let Some(range) =
            var_type_reference(&SyntaxNode::new_root(tree.clone()), label.span.range)
    {
        label.span.range = range;
        return;
    }
    if d.key != messages::CANT_RESOLVE_TYPE
        && d.key != messages::CANT_RESOLVE_TYPE_NO_LOCATION
        && d.key != messages::PACKAGE_DOES_NOT_EXIST
    {
        return;
    }
    if let Some(tree) = tree
        && let Some(label) = &d.primary
    {
        let root = SyntaxNode::new_root(tree.clone());
        match restricted_whole_type(&root, label.span.range) {
            Some(Some((range, name, feature))) => {
                d.key = merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED;
                if source < feature {
                    d.severity = merapi_diag::Severity::Warning;
                    d.args = vec![name, source.to_string()];
                } else {
                    d.args = vec![name, feature.to_string()];
                }
                if let Some(label) = d.primary.as_mut() {
                    label.span.range = range;
                }
                return;
            }
            Some(None) => return,
            None => {
                let token = root.token_at_offset(label.span.range.start());
                let named = token.right_biased().map(|t| t.text().to_string());
                if d.key == messages::PACKAGE_DOES_NOT_EXIST || named.as_ref() != d.args.first() {
                    return;
                }
            }
        }
    }
    let Some(first) = d.args.first().cloned() else {
        return;
    };
    let candidate = if d.key == messages::PACKAGE_DOES_NOT_EXIST {
        first.rsplit('.').next().unwrap_or(&first).to_string()
    } else {
        first
    };
    let Some(feature) = restricted_feature(&candidate) else {
        return;
    };
    if source < feature {
        d.key = merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED;
        d.severity = merapi_diag::Severity::Warning;
        d.args = vec![candidate, source.to_string()];
        return;
    }
    d.key = merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED;
    d.args = vec![candidate, feature.to_string()];
}

pub fn only_restricted_name(sources: &Sources, d: &Diagnostic, source: u32) -> bool {
    if source >= 17
        || d.key != messages::CANT_RESOLVE_TYPE && d.key != messages::CANT_RESOLVE_TYPE_NO_LOCATION
    {
        return false;
    }
    let file = d.primary.as_ref().map(|l| l.span.file);
    let tree = sources.files.iter().find(|f| Some(f.file) == file);
    let mut shown = d.clone();
    restricted_type_name(&mut shown, source, tree.map(|f| &f.green));
    shown.severity == merapi_diag::Severity::Warning
}

pub fn restricted_feature(name: &str) -> Option<u32> {
    match name {
        "yield" => Some(14),
        "record" => Some(16),
        "sealed" | "permits" | "non-sealed" => Some(17),
        _ => None,
    }
}

pub(crate) fn anchor_captures(text: &str, anchor: TextSize) -> String {
    let mark = crate::expr::CAPTURE_ORD;
    let mut out = String::with_capacity(text.len());
    let mut open = false;
    for ch in text.chars() {
        if ch == mark && open {
            out.push('@');
            out.push_str(&u32::from(anchor).to_string());
        }
        if ch == mark {
            open = !open;
        }
        out.push(ch);
    }
    out
}

pub(crate) fn capture_marks(arg: &str) -> String {
    capture_ordinals(arg, 1, |_| 1)
}

fn capture_ordinals(arg: &str, base: u32, base_at: impl Fn(u32) -> u32) -> String {
    let mark = crate::expr::CAPTURE_ORD;
    let mut out = String::with_capacity(arg.len());
    let mut rest = arg;
    while let Some(at) = rest.find(mark) {
        out.push_str(&rest[..at]);
        let after = &rest[at + mark.len_utf8()..];
        let Some(end) = after.find(mark) else {
            out.push_str(&rest[at..]);
            return out;
        };
        let text = &after[..end];
        let (ordinal, base) = match text.split_once('@') {
            Some((n, at)) => (
                n.parse::<u32>(),
                at.parse::<u32>().map(&base_at).unwrap_or(base),
            ),
            None => (text.parse::<u32>(), base),
        };
        if let Ok(ordinal) = ordinal {
            out.push_str(&(base + ordinal - 1).to_string());
        } else {
            out.push_str(&rest[at..at + mark.len_utf8() + end + mark.len_utf8()]);
        }
        rest = &after[end + mark.len_utf8()..];
    }
    out.push_str(rest);
    out
}

pub fn documented_fallthrough(sources: &Sources, file: merapi_span::FileId, pos: TextSize) -> bool {
    let Some(source) = sources.files.iter().find(|f| f.file == file) else {
        return false;
    };
    let root = SyntaxNode::new_root(source.green.clone());
    let Some(token) = root.token_at_offset(pos).right_biased() else {
        return false;
    };
    let Some(label) = token.parent_ancestors().find(|n| {
        matches!(n.kind(), SWITCH_LABEL | DEFAULT_LABEL) && n.text_range().start() == pos
    }) else {
        return false;
    };
    has_leading_tag(&label, "$FALL-THROUGH$")
}

pub(crate) fn has_leading_tag(label: &SyntaxNode, tag: &str) -> bool {
    let Some(first) = label.first_token() else {
        return false;
    };
    let mut tok = first.prev_token();
    while let Some(t) = tok {
        if !t.kind().is_trivia() {
            return false;
        }
        if matches!(
            t.kind(),
            LINE_COMMENT | DOC_LINE_COMMENT | BLOCK_COMMENT | DOC_COMMENT
        ) {
            let text = t.text();
            let rest = text
                .strip_prefix("//")
                .or_else(|| text.strip_prefix("/*"))
                .unwrap_or(text);
            return rest
                .trim_start_matches(|c: char| c.is_whitespace())
                .starts_with(tag);
        }
        tok = t.prev_token();
    }
    false
}

fn capture_anchor(root: &SyntaxNode, pos: TextSize) -> Option<TextSize> {
    let token = root.token_at_offset(pos).right_biased()?;
    let mut paren = token
        .parent_ancestors()
        .find(|n| n.kind() == PAREN_EXPR && n.text_range().start() == pos);
    while let Some(p) = paren {
        let Some(expr) = ast::ParenExpr::cast(p).and_then(|p| p.expr()) else {
            break;
        };
        match expr {
            ast::Expr::ParenExpr(inner) => paren = Some(inner.syntax().clone()),
            ast::Expr::MethodRef(m) => return Some(m.syntax().text_range().start()),
            _ => break,
        }
    }
    token
        .parent_ancestors()
        .take_while(|n| n.text_range().start() <= pos)
        .find(|n| {
            matches!(
                n.kind(),
                METHOD_CALL | FIELD_ACCESS | METHOD_REF | ARRAY_ACCESS
            )
        })
        .map(|n| n.text_range().start())
}

pub fn adjust(sources: &Sources, diagnostics: &[Diagnostic]) -> Vec<Diagnostic> {
    diagnostics
        .iter()
        .map(|d| {
            let mut d = d.clone();
            let Some(label) = d.primary.as_mut() else {
                return d;
            };
            let Some(file_index) = sources.files.iter().position(|f| f.file == label.span.file)
            else {
                return d;
            };
            let file = &sources.files[file_index];
            if d.args.iter().any(|a| a.contains(crate::expr::CAPTURE_ORD)) {
                let start = label.span.range.start();
                let anchor = capture_anchor(&SyntaxNode::new_root(file.green.clone()), start)
                    .unwrap_or(start);
                let base = sources.ecj_capture_base(file_index, u32::from(anchor));
                for arg in &mut d.args {
                    *arg =
                        capture_ordinals(arg, base, |at| sources.ecj_capture_base(file_index, at));
                }
            }
            let root = SyntaxNode::new_root(file.green.clone());
            let pos = label.span.range.start();
            if pos >= root.text_range().end() {
                return d;
            }
            if [messages::UNDEFINED_NAME, messages::PACKAGE_DOES_NOT_EXIST].contains(&d.key)
                && let Some(name) = d.args.first()
                && let Some(range) = missing_qualifier(&root, label.span.range, name)
            {
                label.span.range = range;
                return d;
            }
            if let Some(range) = widen(&root, label.span.range, d.key) {
                label.span = Span::new(label.span.file, range);
                return d;
            }
            if !label.span.range.is_empty() {
                return d;
            }
            let key = d.key;
            let range = if key == messages::UNREPORTED_EXCEPTION {
                exception_site(&root, pos)
            } else if key == messages::UNREPORTED_EXCEPTION_DEFAULT_CTOR {
                class_name(&root, pos)
            } else if key == messages::ECJ_TYPE_NOT_VISIBLE {
                node_at(&root, pos, |n| {
                    matches!(n.kind(), METHOD_CALL | FIELD_ACCESS | NAME_EXPR)
                })
                .map(|n| trimmed_range(&n))
            } else if key == messages::UNREACHABLE {
                unreachable_statement(&root, pos)
            } else if key == messages::INITIALIZER_MUST_COMPLETE {
                let at = root.token_at_offset(pos).right_biased();
                let mut parents = at.into_iter().flat_map(|t| t.parent_ancestors());
                parents
                    .find(|n| n.kind() == INITIALIZER)
                    .and_then(|n| n.children().find(|c| c.kind() == BLOCK))
                    .map(|n| trimmed_range(&n))
            } else if key == messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED
                || key == messages::VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED
                || key == messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
                || key == messages::VAR_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
                || key == messages::VAR_MIGHT_ALREADY_BE_ASSIGNED
                || key == messages::FIELD_MIGHT_ALREADY_BE_ASSIGNED
                || key == messages::VAR_MIGHT_BE_ASSIGNED_IN_LOOP
                || key == messages::FIELD_MIGHT_BE_ASSIGNED_IN_LOOP
                || key == messages::VAR_NOT_INITIALIZED_IN_DEFAULT_CTOR
                || key == messages::CANT_REF_NON_EFFECTIVELY_FINAL_VAR
                || key == messages::LOCAL_MUST_BE_EFFECTIVELY_FINAL
                || key == messages::RESOURCE_LOCAL_MUST_BE_EFFECTIVELY_FINAL
                || key == messages::TRY_WITH_RESOURCES_EXPR_EFFECTIVELY_FINAL_VAR
                || key == messages::CANNOT_ASSIGN_NOT_DECLARED_GUARD
                || key == messages::FINAL_OUTER_LOCAL_ASSIGNMENT
            {
                root.token_at_offset(pos)
                    .right_biased()
                    .filter(|t| t.kind() == IDENT && t.text_range().start() == pos)
                    .map(|t| t.text_range())
            } else {
                None
            };
            if let Some(range) = range {
                label.span = Span::new(label.span.file, range);
            }
            d
        })
        .collect()
}

fn var_type_reference(root: &SyntaxNode, range: TextRange) -> Option<TextRange> {
    let token = root.token_at_offset(range.start()).right_biased()?;
    let mut node = token.parent().filter(|n| n.kind() == CLASS_TYPE)?;
    while let Some(parent) = node.parent().filter(|p| p.kind() == ARRAY_TYPE) {
        node = parent;
    }
    let mut end = trimmed_range(&node).end();
    if let Some(parent) = node.parent()
        && matches!(parent.kind(), PARAMETER | RECORD_COMPONENT)
    {
        for child in parent.children_with_tokens() {
            if child.kind() == ELLIPSIS {
                end = child.text_range().end();
            } else if child.kind() == DIMS
                && let Some(dims) = child.as_node()
            {
                end = trimmed_range(dims).end();
            }
        }
    }
    Some(TextRange::new(token.text_range().start(), end))
}
