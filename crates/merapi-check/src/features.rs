use merapi_diag::Diagnostic;
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxNode, SyntaxToken};

use crate::messages;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Feature {
    SwitchMultipleCaseLabels,
    SwitchRules,
    SwitchExpressions,
    TextBlocks,
    PatternMatchingInstanceof,
    CaseNull,
    PatternSwitch,
    RecordPatterns,
    ImplicitClasses,
    UnnamedVariables,
    FlexibleConstructors,
    ModuleImports,
}

impl Feature {
    pub fn min_source(self) -> u32 {
        match self {
            Feature::SwitchMultipleCaseLabels
            | Feature::SwitchRules
            | Feature::SwitchExpressions => 14,
            Feature::TextBlocks => 15,
            Feature::PatternMatchingInstanceof => 16,
            Feature::CaseNull | Feature::PatternSwitch | Feature::RecordPatterns => 21,
            Feature::UnnamedVariables => 22,
            Feature::ImplicitClasses | Feature::FlexibleConstructors | Feature::ModuleImports => 25,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Feature::SwitchMultipleCaseLabels => "multiple case labels",
            Feature::SwitchRules => "switch rules",
            Feature::SwitchExpressions => "switch expressions",
            Feature::TextBlocks => "text blocks",
            Feature::PatternMatchingInstanceof => "pattern matching in instanceof",
            Feature::CaseNull => "null in switch cases",
            Feature::PatternSwitch => "patterns in switch statements",
            Feature::RecordPatterns => "deconstruction patterns",
            Feature::ImplicitClasses => "implicitly declared classes",
            Feature::UnnamedVariables => "unnamed variables",
            Feature::FlexibleConstructors => "flexible constructors",
            Feature::ModuleImports => "module imports",
        }
    }

    pub fn plural(self) -> bool {
        !matches!(
            self,
            Feature::PatternMatchingInstanceof | Feature::CaseNull | Feature::FlexibleConstructors
        )
    }

    pub fn allowed_in(self, source: u32) -> bool {
        source >= self.min_source()
    }

    pub fn diagnostic(self, source: u32, at: Span) -> Diagnostic {
        let key = if self.plural() {
            messages::FEATURE_NOT_SUPPORTED_IN_SOURCE_PLURAL
        } else {
            messages::FEATURE_NOT_SUPPORTED_IN_SOURCE
        };
        Diagnostic::error(key)
            .arg(self.name())
            .arg(source.to_string())
            .arg(self.min_source().to_string())
            .at(at)
    }
}

struct Scan {
    file: FileId,
    source: u32,
    out: Vec<Diagnostic>,
}

impl Scan {
    fn report(&mut self, f: Feature, pos: TextSize) {
        if !f.allowed_in(self.source) {
            let at = Span::new(self.file, TextRange::empty(pos));
            self.out.push(f.diagnostic(self.source, at));
        }
    }

    fn token(&mut self, t: &SyntaxToken) {
        match t.kind() {
            TEXT_BLOCK => self.report(Feature::TextBlocks, t.text_range().start()),
            UNDERSCORE if self.source >= 9 => {
                let named = t.parent().is_some_and(|p| {
                    matches!(
                        p.kind(),
                        VARIABLE_DECLARATOR
                            | TYPE_PATTERN
                            | MATCH_ALL_PATTERN
                            | PARAMETER
                            | CATCH_PARAMETER
                            | LAMBDA_PARAMETERS
                            | LAMBDA_EXPR
                    )
                });
                if named {
                    self.report(Feature::UnnamedVariables, t.text_range().start());
                }
            }
            _ => {}
        }
    }

    fn node(&mut self, n: &SyntaxNode) {
        match n.kind() {
            SWITCH_EXPR => {
                if let Some(t) = child_token(n, SWITCH_KW) {
                    self.report(Feature::SwitchExpressions, t.text_range().start());
                }
            }
            IMPORT_DECL => {
                if let Some(t) = child_token(n, MODULE_KW) {
                    self.report(Feature::ModuleImports, t.text_range().start());
                }
            }
            TYPE_PATTERN if n.parent().is_some_and(|p| p.kind() == INSTANCEOF_EXPR) => {
                if let Some(name) = ast::TypePattern::cast(n.clone()).and_then(|p| p.name()) {
                    self.report(
                        Feature::PatternMatchingInstanceof,
                        name.text_range().start(),
                    );
                }
            }
            RECORD_PATTERN => {
                let paren = n
                    .children()
                    .find(|c| c.kind() == PATTERN_LIST)
                    .and_then(|l| child_token(&l, L_PAREN))
                    .or_else(|| child_token(n, L_PAREN));
                if let Some(t) = paren {
                    self.report(Feature::RecordPatterns, t.text_range().start());
                }
            }
            CASE_PATTERN => self.report(Feature::PatternSwitch, first_token_pos(n)),
            _ => {}
        }
        let rule = n.kind() == SWITCH_RULE;
        for child in n.children_with_tokens() {
            match child {
                rowan::NodeOrToken::Node(c) => {
                    self.node(&c);
                    if rule
                        && c.kind() == SWITCH_LABEL
                        && let Some(arrow) = child_token(n, ARROW)
                    {
                        self.report(Feature::SwitchRules, arrow.text_range().start());
                    }
                }
                rowan::NodeOrToken::Token(t) => {
                    if t.kind() == COMMA
                        && n.kind() == SWITCH_LABEL
                        && t.prev_sibling_or_token()
                            .is_some_and(|p| p.kind() == CASE_CONSTANT || p.kind() == CASE_PATTERN)
                    {
                        self.report(Feature::SwitchMultipleCaseLabels, t.text_range().start());
                    }
                    self.token(&t);
                }
            }
        }
    }
}

fn child_token(n: &SyntaxNode, kind: merapi_syntax::SyntaxKind) -> Option<SyntaxToken> {
    n.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == kind)
}

fn first_token_pos(n: &SyntaxNode) -> TextSize {
    crate::attr::start(n)
}

pub fn source_diagnostics(file: FileId, root: &SyntaxNode, source: u32) -> Vec<Diagnostic> {
    let mut scan = Scan {
        file,
        source,
        out: Vec::new(),
    };
    let cu = ast::CompilationUnit::cast(root.clone());
    let implicit = cu
        .as_ref()
        .is_some_and(|c| c.is_implicitly_declared_class());
    let first_member = cu
        .as_ref()
        .filter(|_| implicit)
        .and_then(|c| c.members().next())
        .map(|m| m.syntax().clone());
    for child in root.children_with_tokens() {
        match child {
            rowan::NodeOrToken::Node(c) => {
                scan.node(&c);
                if first_member.as_ref() == Some(&c) {
                    scan.report(Feature::ImplicitClasses, first_token_pos(&c));
                }
            }
            rowan::NodeOrToken::Token(t) => scan.token(&t),
        }
    }
    scan.out
}
