use std::hash::{Hash, Hasher};

use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxKind, SyntaxNode};

use crate::attr::Attr;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    Attributed,
    Structural,
    Speculative,
}

impl Attr<'_, '_> {
    pub(crate) fn known_reference(&mut self, reference: &SyntaxNode) -> bool {
        let range = reference.text_range();
        let exact = self.exact_references.borrow().get(&range) == Some(&true);
        if !exact {
            return false;
        }
        let mut state = rustc_hash::FxHasher::default();
        self.first_passes.hash(&mut state);
        self.classified.hash(&mut state);
        self.exact_references.borrow().len().hash(&mut state);
        let key = (range, state.finish());
        if let Some(&known) = self.earlier_passes.get(&key) {
            return known;
        }
        let known = self.attributed_before(reference);
        self.earlier_passes.insert(key, known);
        known
    }

    fn attributed_before(&mut self, reference: &SyntaxNode) -> bool {
        let binder = reference.ancestors().find(|n| binds(n, reference));
        let Some(mut node) = binder.map(outermost) else {
            return false;
        };
        let mut reach = Reach::Attributed;
        let mut first = false;
        while let Some(parent) = node.parent() {
            first |= self.first_passes.contains(&node.text_range());
            match parent.kind() {
                ARG_LIST => {
                    if reach == Reach::Attributed
                        && crate::enter::is_deferred_arg(&node)
                        && !implicit(&node)
                        && (!first || declares_class(&node))
                    {
                        return true;
                    }
                    if reach == Reach::Structural {
                        reach = Reach::Speculative;
                    }
                }
                CONDITIONAL_EXPR if is_branch(&parent, &node) => {
                    if reach != Reach::Structural && self.classified_before(&node) {
                        return true;
                    }
                }
                LAMBDA_EXPR if implicit(&parent) => {
                    if reach != Reach::Structural && returns_value(&parent) && in_argument(&parent)
                    {
                        return true;
                    }
                    reach = Reach::Structural;
                }
                CLASS_BODY
                    if parent
                        .parent()
                        .is_some_and(|n| crate::enter::is_diamond(&n)) =>
                {
                    return false;
                }
                METHOD_CALL | NEW_EXPR
                    if node.kind() == ARG_LIST && crate::enter::is_deferred_arg(&parent) => {}
                kind if !keeps_target(kind, &parent) => reach = Reach::Attributed,
                _ => {}
            }
            node = parent;
        }
        false
    }

    fn classified_before(&mut self, branch: &SyntaxNode) -> bool {
        let Some(result) = ast::Expr::cast(branch.clone()) else {
            return false;
        };
        let result = crate::lambda::strip_parens(&result);
        let unattributed = matches!(
            result,
            ast::Expr::NewExpr(_)
                | ast::Expr::LambdaExpr(_)
                | ast::Expr::MethodRef(_)
                | ast::Expr::ConditionalExpr(_)
        );
        if unattributed || self.classified.contains(&result.syntax().text_range()) {
            return false;
        }
        let mut node = branch.clone();
        while let Some(parent) = node.parent() {
            match parent.kind() {
                PAREN_EXPR => {}
                CONDITIONAL_EXPR if is_branch(&parent, &node) => {
                    let conditional = ast::ConditionalExpr::cast(parent.clone());
                    let then = conditional.and_then(|c| c.then_expr());
                    if let Some(then) = then
                        && then.syntax() != &node
                        && !self.boolean_or_numeric(&then)
                    {
                        return false;
                    }
                }
                _ => break,
            }
            node = parent;
        }
        !standalone(&node)
    }
}

fn binds(node: &SyntaxNode, reference: &SyntaxNode) -> bool {
    let condition = ast::ConditionalExpr::cast(node.clone()).and_then(|c| c.condition());
    let mut patterns = condition
        .iter()
        .flat_map(|c| c.syntax().descendants())
        .filter_map(ast::TypePattern::cast);
    patterns.any(|p| {
        let name = p.name().map(|name| name.text().to_string());
        let mut tokens = reference
            .descendants_with_tokens()
            .filter_map(|t| t.into_token());
        name.is_some_and(|name| tokens.any(|t| t.text() == name))
    })
}

fn is_branch(conditional: &SyntaxNode, node: &SyntaxNode) -> bool {
    ast::ConditionalExpr::cast(conditional.clone())
        .and_then(|c| c.condition())
        .is_some_and(|c| c.syntax() != node)
}

pub(crate) fn outermost(conditional: SyntaxNode) -> SyntaxNode {
    let mut node = conditional;
    while let Some(parent) = node
        .parent()
        .filter(|p| p.kind() == PAREN_EXPR || p.kind() == CONDITIONAL_EXPR && is_branch(p, &node))
    {
        node = parent;
    }
    node
}

fn implicit(node: &SyntaxNode) -> bool {
    ast::Expr::cast(node.clone()).is_some_and(|e| crate::infer::implicit_lambda(&e))
}

fn declares_class(node: &SyntaxNode) -> bool {
    node.descendants().any(|n| n.kind() == CLASS_BODY)
}

fn returns_value(lambda: &SyntaxNode) -> bool {
    let Some(lambda) = ast::LambdaExpr::cast(lambda.clone()) else {
        return false;
    };
    let mut returns = Vec::new();
    let mut void = false;
    crate::lambda::lambda_returns(&lambda, &mut returns, &mut void);
    lambda.body_expr().is_none() && !returns.is_empty() && !void
}

fn in_argument(lambda: &SyntaxNode) -> bool {
    let mut node = lambda.clone();
    while let Some(parent) = node.parent() {
        if parent.kind() == ARG_LIST {
            return true;
        }
        if !keeps_target(parent.kind(), &parent) {
            return false;
        }
        node = parent;
    }
    false
}

fn keeps_target(kind: SyntaxKind, node: &SyntaxNode) -> bool {
    match kind {
        PAREN_EXPR | CONDITIONAL_EXPR | SWITCH_EXPR | SWITCH_BLOCK | SWITCH_GROUP | SWITCH_RULE
        | YIELD_STMT | RETURN_STMT | BLOCK | IF_STMT | WHILE_STMT | DO_STMT | FOR_STMT
        | FOREACH_STMT | TRY_STMT | CATCH_CLAUSE | FINALLY_CLAUSE | SWITCH_STMT
        | SYNCHRONIZED_STMT | LABELED_STMT | LAMBDA_EXPR => true,
        EXPR_STMT => node.parent().is_some_and(|p| p.kind() == SWITCH_RULE),
        _ => false,
    }
}

fn standalone(node: &SyntaxNode) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    let result_of = |n: &SyntaxNode| {
        let switch = n.ancestors().find(|n| n.kind() == SWITCH_EXPR);
        switch.is_some_and(|switch| standalone(&switch))
    };
    match parent.kind() {
        PAREN_EXPR => standalone(&parent),
        CONDITIONAL_EXPR => is_branch(&parent, node) && standalone(&parent),
        YIELD_STMT | SWITCH_RULE => result_of(&parent),
        EXPR_STMT => parent.parent().is_some_and(|p| p.kind() == SWITCH_RULE) && result_of(&parent),
        ASSIGN_EXPR => !ast::AssignExpr::cast(parent).is_some_and(|a| a.op() == Some(EQ)),
        VARIABLE_DECLARATOR => parent.parent().is_some_and(|d| {
            let ty = d.children().find_map(ast::Type::cast);
            ty.is_none_or(|t| t.syntax().text().to_string().trim() == "var")
        }),
        BINARY_EXPR | PREFIX_EXPR | POSTFIX_EXPR | CAST_EXPR | FIELD_ACCESS | METHOD_CALL
        | INSTANCEOF_EXPR | SWITCH_EXPR | SWITCH_STMT | FOREACH_STMT | SYNCHRONIZED_STMT
        | THROW_STMT => true,
        _ => false,
    }
}
