use merapi_diag::{Diagnostic, MessageKey};
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxNode, SyntaxToken};

use crate::{ecj_messages as em, messages};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Feature {
    Modules,
    JavaBaseTransitive,
    PrivateInterfaceMethods,
    DiamondWithAnonymousClassCreation,
    VarInTryWithResources,
    VarSyntaxImplicitLambdas,
    Records,
    SealedClasses,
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
    StringTemplates,
    ValueClasses,
    ReifiableTypesInstanceof,
    UnconditionalPatternsInInstanceof,
    PrimitivePatterns,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lang {
    pub source: u32,
    pub javac: u32,
    pub preview: bool,
    pub force_preview: bool,
    pub ecj: bool,
}

impl Lang {
    pub fn new(source: u32, javac: u32, preview: bool, force_preview: bool) -> Lang {
        Lang {
            source,
            javac,
            preview,
            force_preview,
            ecj: false,
        }
    }

    pub fn value_classes(self) -> bool {
        self.preview && Feature::ValueClasses.preview_in(self.javac) && self.source >= self.javac
    }

    pub fn string_templates(self) -> bool {
        Feature::StringTemplates.preview_in(self.javac)
    }

    pub fn is_preview_feature(self, f: Feature) -> bool {
        self.force_preview || f.preview_in(self.javac)
    }

    pub fn needs_check(self, f: Feature) -> bool {
        self.is_preview_feature(f) || !f.allowed_in(self.source)
    }

    pub fn allows_pattern_switch(self) -> bool {
        (self.preview || !self.is_preview_feature(Feature::PatternSwitch))
            && Feature::PatternSwitch.allowed_in(self.source)
    }

    pub fn check(self, f: Feature, at: Span) -> Option<Diagnostic> {
        if self.is_preview_feature(f) {
            let name = f.name_in(self.javac);
            if !self.preview {
                let key = if f.plural() {
                    messages::PREVIEW_FEATURE_DISABLED_PLURAL
                } else {
                    messages::PREVIEW_FEATURE_DISABLED
                };
                return Some(Diagnostic::error(key).arg(name).at(at));
            }
            if self.source < self.javac {
                return Some(
                    Diagnostic::error(messages::FEATURE_NOT_SUPPORTED_IN_SOURCE_PLURAL)
                        .arg(name)
                        .arg(self.source.to_string())
                        .arg(self.javac.to_string())
                        .at(at),
                );
            }
            let key = if f.plural() {
                messages::PREVIEW_FEATURE_USE_PLURAL
            } else {
                messages::PREVIEW_FEATURE_USE
            };
            return Some(Diagnostic::warning(key).arg(name).lint("preview").at(at));
        }
        (!f.allowed_in(self.source)).then(|| f.diagnostic(self.source, at))
    }
}

impl Feature {
    pub fn min_source(self) -> u32 {
        match self {
            Feature::Modules
            | Feature::PrivateInterfaceMethods
            | Feature::DiamondWithAnonymousClassCreation
            | Feature::VarInTryWithResources => 9,
            Feature::VarSyntaxImplicitLambdas => 11,
            Feature::Records => 16,
            Feature::SealedClasses => 17,
            Feature::SwitchMultipleCaseLabels
            | Feature::SwitchRules
            | Feature::SwitchExpressions => 14,
            Feature::TextBlocks => 15,
            Feature::PatternMatchingInstanceof | Feature::ReifiableTypesInstanceof => 16,
            Feature::UnconditionalPatternsInInstanceof => 21,
            Feature::CaseNull | Feature::PatternSwitch | Feature::RecordPatterns => 21,
            Feature::UnnamedVariables => 22,
            Feature::PrimitivePatterns => 23,
            Feature::JavaBaseTransitive
            | Feature::ImplicitClasses
            | Feature::FlexibleConstructors
            | Feature::ModuleImports => 25,
            Feature::StringTemplates => u32::MAX,
            Feature::ValueClasses => 28,
        }
    }

    pub fn preview_in(self, javac: u32) -> bool {
        match self {
            Feature::UnnamedVariables | Feature::ImplicitClasses => javac == 21,
            Feature::JavaBaseTransitive => matches!(javac, 23 | 24),
            Feature::StringTemplates => matches!(javac, 21 | 22),
            Feature::ValueClasses => javac >= 28,
            Feature::PrimitivePatterns => matches!(javac, 23..=27),
            _ => false,
        }
    }

    pub fn name_in(self, javac: u32) -> &'static str {
        match self {
            Feature::ImplicitClasses if javac == 21 => "unnamed classes",
            _ => self.name(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Feature::Modules => "modules",
            Feature::JavaBaseTransitive => "transitive modifier for java.base",
            Feature::PrivateInterfaceMethods => "private interface methods",
            Feature::DiamondWithAnonymousClassCreation => "'<>' with anonymous inner classes",
            Feature::VarInTryWithResources => "variables in try-with-resources",
            Feature::VarSyntaxImplicitLambdas => "var syntax in implicit lambdas",
            Feature::Records => "records",
            Feature::SealedClasses => "sealed classes",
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
            Feature::StringTemplates => "string templates",
            Feature::ValueClasses => "value classes",
            Feature::ReifiableTypesInstanceof => "reifiable types in instanceof",
            Feature::UnconditionalPatternsInInstanceof => "unconditional patterns in instanceof",
            Feature::PrimitivePatterns => "primitive patterns",
        }
    }

    pub fn plural(self) -> bool {
        !matches!(
            self,
            Feature::PatternMatchingInstanceof
                | Feature::CaseNull
                | Feature::FlexibleConstructors
                | Feature::DiamondWithAnonymousClassCreation
        )
    }

    pub fn allowed_in(self, source: u32) -> bool {
        source >= self.min_source()
    }

    pub fn fragment(self, source: u32) -> String {
        let verb = if self.plural() { "are" } else { "is" };
        format!(
            "{0} {verb} not supported in -source {source}\n    (use -source {1} or higher to enable {0})",
            self.name(),
            self.min_source()
        )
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
    lang: Lang,
    out: Vec<Diagnostic>,
    stack: Vec<(merapi_syntax::SyntaxKind, usize)>,
    reds: Vec<Option<SyntaxNode>>,
    want_text_block: bool,
    check_value_names: bool,
    check_switch_expr: bool,
    check_module_import: bool,
    check_records: bool,
    check_record_patterns: bool,
    check_pattern_matching: bool,
    check_pattern_switch: bool,
    check_sealed: bool,
    check_value_classes: bool,
    check_private_interface: bool,
    check_var_try: bool,
    check_var_lambda: bool,
    check_string_templates: bool,
    check_switch_rules: bool,
    check_switch_label: bool,
}

fn kind_of(raw: rowan::SyntaxKind) -> merapi_syntax::SyntaxKind {
    merapi_syntax::SyntaxKind::from_raw(raw.0)
}

#[inline]
fn has_token(g: &rowan::GreenNodeData, kind: merapi_syntax::SyntaxKind) -> bool {
    let kind = kind as u16;
    g.children().any(|c| c.kind().0 == kind)
}

#[inline]
fn has_token2(
    g: &rowan::GreenNodeData,
    a: merapi_syntax::SyntaxKind,
    b: merapi_syntax::SyntaxKind,
) -> bool {
    let (a, b) = (a as u16, b as u16);
    g.children().any(|c| {
        let kind = c.kind().0;
        kind == a || kind == b
    })
}

impl Scan {
    fn report(&mut self, f: Feature, pos: TextSize) {
        let at = Span::new(self.file, TextRange::empty(pos));
        if let Some(d) = self.lang.check(f, at) {
            self.out.push(d);
        }
    }

    fn ecj_switch_feature(&mut self, key: MessageKey, node: &SyntaxNode) {
        if Feature::SwitchRules.allowed_in(self.source) {
            return;
        }
        let tokens = node.children_with_tokens();
        let tokens = tokens.filter(|e| !e.kind().is_trivia());
        let last = tokens
            .take_while(|e| !matches!(e.kind(), ARROW | COLON))
            .last();
        let range = crate::unused::trimmed_range(node);
        let end = last.map_or(range.end(), |last| match last {
            rowan::NodeOrToken::Node(n) => crate::unused::trimmed_range(&n).end(),
            rowan::NodeOrToken::Token(t) => t.text_range().end(),
        });
        let at = Span::new(self.file, TextRange::new(range.start(), end));
        self.out.push(Diagnostic::error(key).at(at));
    }

    #[cold]
    fn unsupported(&mut self, f: Feature, node: &SyntaxNode, range: TextRange) {
        let at = |range| Span::new(self.file, range);
        let whole = crate::unused::trimmed_range(node);
        let (name, range) = match f {
            Feature::TextBlocks => ("Text Blocks", range),
            Feature::PatternMatchingInstanceof => ("Type Patterns", whole),
            Feature::RecordPatterns => ("Record Pattern", whole),
            _ => {
                let d = self.lang.check(f, at(TextRange::empty(range.start())));
                return self.out.extend(d);
            }
        };
        self.out.push(
            Diagnostic::error(messages::JAVA_FEATURE_NOT_SUPPORTED)
                .arg(name)
                .arg(f.min_source().to_string())
                .arg(self.source.to_string())
                .at(at(range)),
        );
    }

    fn ecj_case_pattern(&mut self, pattern: &SyntaxNode) {
        let Some(case) = pattern.parent().filter(|p| p.kind() == CASE_PATTERN) else {
            return;
        };
        if self.allows(Feature::PatternSwitch) {
            return;
        }
        let range = crate::unused::trimmed_range(&case);
        let guard = case.next_sibling().filter(|g| g.kind() == GUARD);
        let end = guard.map_or(range.end(), |g| crate::unused::trimmed_range(&g).end());
        self.out.push(
            Diagnostic::error(messages::JAVA_FEATURE_NOT_SUPPORTED)
                .arg("Pattern Matching in Switch")
                .arg("21")
                .arg(self.source.to_string())
                .at(Span::new(self.file, TextRange::new(range.start(), end))),
        );
    }

    fn report_in(&mut self, f: Feature, node: &SyntaxNode, range: TextRange) {
        if self.lang.ecj && !f.allowed_in(self.source) {
            return self.unsupported(f, node, range);
        }
        self.report(f, range.start());
    }

    fn warn_record(&mut self, pos: TextSize) {
        if !Feature::Records.allowed_in(self.source) {
            let at = Span::new(self.file, TextRange::empty(pos));
            self.out.push(
                Diagnostic::warning(messages::RESTRICTED_TYPE_NOT_ALLOWED_PREVIEW)
                    .arg("record")
                    .arg("14")
                    .at(at),
            );
        }
    }

    fn token(&mut self, t: &SyntaxToken) {
        match t.kind() {
            TEXT_BLOCK if t.parent().is_none_or(|p| p.kind() != STRING_TEMPLATE) => {
                match t.parent() {
                    Some(parent) => self.report_in(Feature::TextBlocks, &parent, t.text_range()),
                    None => self.report(Feature::TextBlocks, t.text_range().start()),
                }
            }
            UNDERSCORE if self.lang.ecj => self.ecj_underscore(t),
            UNDERSCORE => self.underscore(t),
            STRING_LITERAL | CHAR_LITERAL => self.space_escapes(t),
            _ => {}
        }
    }

    #[cold]
    fn space_escapes(&mut self, t: &SyntaxToken) {
        let mut escaped = false;
        let at = t.text().char_indices().find(|&(_, c)| {
            let found = escaped && c == 's';
            escaped = c == '\\' && !escaped;
            found
        });
        let Some((offset, _)) = at else {
            return;
        };
        if self.lang.ecj {
            self.out.push(
                Diagnostic::error(merapi_syntax::messages::ILLEGAL_ESC_CHAR)
                    .at(Span::new(self.file, t.text_range())),
            );
        } else {
            let start = t.text_range().start();
            self.report(Feature::TextBlocks, start + TextSize::from(offset as u32));
        }
    }

    fn ecj_underscore(&mut self, t: &SyntaxToken) {
        let at = Span::new(self.file, t.text_range());
        let Some(parent) = t.parent() else {
            return;
        };
        let above = parent.parent();
        if parent.kind() == MATCH_ALL_PATTERN {
            if self.case_underscore_rejected() {
                if above.is_some_and(|p| p.kind() == CASE_PATTERN) {
                    self.out.push(
                        Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED_NON_VARIABLE)
                            .at(at),
                    );
                }
            } else if self.source >= 9 {
                let pos = std::iter::successors(t.next_token(), |x| x.next_token())
                    .find(|x| !x.kind().is_trivia())
                    .map_or(t.text_range().end(), |x| x.text_range().start());
                self.report(Feature::UnnamedVariables, pos);
            }
            return;
        }
        if self.source < 9 {
            let lambda = std::iter::successors(Some(parent), |n| n.parent())
                .take_while(|n| {
                    matches!(
                        n.kind(),
                        PARAMETER | PARAMETER_LIST | LAMBDA_PARAMETERS | LAMBDA_EXPR
                    )
                })
                .find(|n| n.kind() == LAMBDA_EXPR);
            let listed = lambda
                .as_ref()
                .is_some_and(|l| l.first_token().is_some_and(|first| first.kind() == L_PAREN));
            if !listed {
                self.out
                    .push(Diagnostic::warning(messages::UNDERSCORE_AS_IDENTIFIER_WARNING).at(at));
            }
            if lambda.is_some() {
                self.out
                    .push(Diagnostic::error(messages::UNDERSCORE_AS_IDENTIFIER).at(at));
            }
            return;
        }
        if !Feature::UnnamedVariables.allowed_in(self.source) {
            self.out
                .push(Diagnostic::error(messages::UNDERSCORE_AS_IDENTIFIER).at(at));
            return;
        }
        let at = Span::new(self.file, t.text_range());
        let above_kind = above.as_ref().map(|p| p.kind());
        match parent.kind() {
            CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL
            | TYPE_PARAMETER | PACKAGE_DECL => self.ecj_identifier_expected(at),
            METHOD_DECL => {
                self.ecj_identifier_expected(at);
                let void = parent.children().any(|c| c.kind() == VOID_TYPE);
                self.out.push(if void {
                    Diagnostic::error(messages::VOID_VARIABLE_TYPE)
                        .arg("_")
                        .at(at)
                } else {
                    Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED_NON_VARIABLE).at(at)
                });
            }
            NAME if above_kind == Some(PACKAGE_DECL) => self.ecj_identifier_expected(at),
            ENUM_CONSTANT => self.out.push(
                Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED_WITH_BRACKETS).at(at),
            ),
            VARIABLE_DECLARATOR if above_kind == Some(FIELD_DECL) => self.out.push(
                Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED_NON_VARIABLE).at(at),
            ),
            RECORD_COMPONENT => self.out.push(
                Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED_NON_VARIABLE).at(at),
            ),
            LABELED_STMT => self.out.push(
                Diagnostic::error(merapi_syntax::messages::INVALID_TOKEN)
                    .arg("_")
                    .arg("Label")
                    .at(at),
            ),
            PARAMETER
                if above_kind != Some(LAMBDA_PARAMETERS)
                    && above
                        .and_then(|l| l.parent())
                        .is_none_or(|l| l.kind() != LAMBDA_EXPR) =>
            {
                self.out.push(
                    Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED_NON_VARIABLE).at(at),
                )
            }
            _ => {}
        }
    }

    fn ecj_extra_dims(&self, g: &rowan::GreenNodeData) -> bool {
        self.lang.ecj
            && self.source >= 10
            && g.children().any(|c| {
                let kind = c.kind().0;
                kind == DIMS as u16 || kind == ELLIPSIS as u16
            })
    }

    fn ecj_var_array(&mut self, element: &SyntaxNode, end: TextSize) {
        if self.source >= 10
            && let Some(c) = ast::ClassType::cast(element.clone())
            && crate::attr::is_var(&c)
            && let Some(name) = c.name()
        {
            let range = TextRange::new(name.text_range().start(), end);
            self.out.push(
                Diagnostic::error(merapi_syntax::messages::RESTRICTED_TYPE_NOT_ALLOWED_ARRAY)
                    .arg("var")
                    .at(Span::new(self.file, range)),
            );
        }
    }

    fn ecj_identifier_expected(&mut self, at: Span) {
        self.out.push(
            Diagnostic::error(merapi_syntax::messages::EXPECTED)
                .arg("Identifier")
                .arg("`_`")
                .arg("_")
                .arg("Identifier")
                .at(at),
        );
    }

    fn underscore(&mut self, t: &SyntaxToken) {
        let pos = t.text_range().start();
        let at = Span::new(self.file, TextRange::empty(pos));
        let Some(parent) = t.parent() else {
            return;
        };
        let grand = parent.parent().map(|g| g.kind());
        if parent.kind() == MATCH_ALL_PATTERN {
            if self.case_underscore_rejected() {
                if grand == Some(CASE_PATTERN) {
                    self.out.push(
                        Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED_NON_VARIABLE)
                            .at(at),
                    );
                }
            } else {
                let next = std::iter::successors(t.next_token(), |x| x.next_token())
                    .find(|x| !x.kind().is_trivia())
                    .map_or(t.text_range().end(), |x| x.text_range().start());
                self.report(Feature::UnnamedVariables, next);
            }
            return;
        }
        let f = Feature::UnnamedVariables;
        let in_source = if f.preview_in(self.lang.javac) {
            self.source >= self.lang.javac
        } else {
            f.allowed_in(self.source)
        };
        let top_binding = parent.kind() == TYPE_PATTERN
            && matches!(grand, Some(CASE_PATTERN | INSTANCEOF_EXPR))
            && !in_source
            && self.lang.javac >= 27;
        if self.source < 9 {
            self.out
                .push(Diagnostic::warning(messages::UNDERSCORE_AS_IDENTIFIER_WARNING).at(at));
            if top_binding {
                self.out
                    .push(Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED).at(at));
            }
            return;
        }
        let first_field = parent.kind() == VARIABLE_DECLARATOR
            && grand == Some(FIELD_DECL)
            && parent.parent().and_then(|g| {
                g.children()
                    .find(|c| c.kind() == VARIABLE_DECLARATOR)
                    .map(|c| c == parent)
            }) == Some(true);
        let variable = !first_field
            && match parent.kind() {
                VARIABLE_DECLARATOR | TYPE_PATTERN | CATCH_PARAMETER | LAMBDA_PARAMETERS
                | LAMBDA_EXPR => true,
                PARAMETER => match grand {
                    Some(LAMBDA_PARAMETERS) => true,
                    Some(PARAMETER_LIST) => parent
                        .parent()
                        .and_then(|l| l.parent())
                        .is_some_and(|l| l.kind() == LAMBDA_EXPR),
                    _ => false,
                },
                _ => false,
            };
        let usable = if f.preview_in(self.lang.javac) {
            self.lang.preview && self.source >= self.lang.javac
        } else {
            f.allowed_in(self.source)
        };
        if !variable {
            let key = if !usable {
                messages::UNDERSCORE_AS_IDENTIFIER
            } else if f.preview_in(self.lang.javac) {
                messages::USE_OF_UNDERSCORE_NOT_ALLOWED
            } else {
                messages::USE_OF_UNDERSCORE_NOT_ALLOWED_NON_VARIABLE
            };
            self.out.push(Diagnostic::error(key).at(at));
            return;
        }
        if let Some(d) = self.lang.check(f, at) {
            let error = d.severity == merapi_diag::Severity::Error;
            let duplicate = !error
                && self.lang.is_preview_feature(f)
                && parent.kind() == TYPE_PATTERN
                && grand == Some(INSTANCEOF_EXPR);
            self.out.push(d);
            if duplicate && let Some(d) = self.lang.check(f, at) {
                self.out.push(d);
            }
            if error {
                if top_binding {
                    self.out
                        .push(Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED).at(at));
                }
                return;
            }
        }
        let bracket = std::iter::successors(t.next_token(), |x| x.next_token())
            .find(|x| !x.kind().is_trivia())
            .is_some_and(|x| x.kind() == L_BRACK);
        if bracket {
            self.out.push(
                Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED_WITH_BRACKETS).at(at),
            );
        } else if grand == Some(FIELD_DECL) && usable {
            self.out
                .push(Diagnostic::error(messages::USE_OF_UNDERSCORE_NOT_ALLOWED).at(at));
        }
    }

    fn top_level_var(&mut self, n: &SyntaxNode) {
        if let Some(ast::Type::ClassType(c)) =
            ast::TypePattern::cast(n.clone()).and_then(|p| p.ty())
            && crate::attr::is_var(&c)
        {
            let at = Span::new(self.file, c.syntax().text_range());
            self.out
                .push(Diagnostic::error(messages::VAR_NOT_ALLOWED_HERE).at(at));
        }
    }

    fn case_underscore_rejected(&self) -> bool {
        self.lang.javac >= 28 && Feature::UnnamedVariables.allowed_in(self.source)
    }

    fn rejects_local_enum(&self) -> bool {
        self.source < 16
            && !matches!(
                self.ancestor(1),
                Some(CLASS_BODY | ENUM_BODY | COMPILATION_UNIT) | None
            )
    }

    fn unrestricted(&self, name: &str) -> Option<(MessageKey, &'static str, &'static str)> {
        if self.lang.ecj {
            return None;
        }
        if !matches!(
            name.as_bytes().first(),
            Some(b'v' | b'y' | b'r' | b's' | b'p')
        ) {
            return None;
        }
        let later = messages::RESTRICTED_TYPE_NOT_ALLOWED_LATER;
        let preview = messages::RESTRICTED_TYPE_NOT_ALLOWED_PREVIEW;
        match name {
            "var" if self.source < 10 => Some((later, "var", "10")),
            "yield" if self.source < 14 => Some((later, "yield", "14")),
            "record" if self.source < 16 => Some((preview, "record", "14")),
            "sealed" if self.source < 17 => Some((preview, "sealed", "15")),
            "permits" if self.source < 17 => Some((preview, "permits", "15")),
            _ => None,
        }
    }

    fn warn_unrestricted(&mut self, name: &str, pos: TextSize) {
        if let Some((key, name, release)) = self.unrestricted(name) {
            let at = Span::new(self.file, TextRange::empty(pos));
            self.out
                .push(Diagnostic::warning(key).arg(name).arg(release).at(at));
        }
    }

    fn warn_decl_name(&mut self, n: &SyntaxNode) {
        if let Some(t) = child_token(n, IDENT) {
            self.warn_unrestricted(t.text(), t.text_range().start());
        }
    }

    fn allows(&self, f: Feature) -> bool {
        !self.lang.needs_check(f)
    }

    fn ancestor(&self, up: usize) -> Option<merapi_syntax::SyntaxKind> {
        self.stack
            .len()
            .checked_sub(1 + up)
            .map(|i| self.stack[i].0)
    }

    fn red(&mut self, depth: usize) -> SyntaxNode {
        if let Some(n) = &self.reds[depth] {
            return n.clone();
        }
        let parent = self.red(depth - 1);
        let n = parent
            .children_with_tokens()
            .nth(self.stack[depth].1)
            .and_then(|e| e.into_node())
            .expect("the green child is a node");
        self.reds[depth] = Some(n.clone());
        n
    }

    fn token_wanted(&self, token: &rowan::GreenTokenData) -> bool {
        let kind = token.kind().0;
        let escaped = |text: &str| text.as_bytes().contains(&b'\\') && text.contains("\\s");
        kind == UNDERSCORE as u16
            || self.want_text_block
                && (kind == TEXT_BLOCK as u16
                    || (kind == STRING_LITERAL as u16 || kind == CHAR_LITERAL as u16)
                        && escaped(token.text()))
    }

    fn node_wanted(&self, g: &rowan::GreenNodeData, kind: merapi_syntax::SyntaxKind) -> bool {
        match kind {
            VOID_TYPE => {
                !self.lang.ecj
                    && matches!(
                        self.ancestor(1),
                        Some(
                            LOCAL_VAR_DECL
                                | RECORD_COMPONENT
                                | CATCH_PARAMETER
                                | UNION_TYPE
                                | WILDCARD_TYPE
                                | TYPE_ARGUMENTS
                                | TYPE_BOUND
                        )
                    )
            }
            SWITCH_EXPR => self.check_switch_expr,
            IMPORT_DECL => self.check_module_import && has_token(g, MODULE_KW),
            TYPE_PATTERN if self.lang.ecj => {
                self.check_pattern_matching
                    || self.check_pattern_switch && self.ancestor(1) == Some(CASE_PATTERN)
            }
            TYPE_PATTERN => {
                matches!(self.ancestor(1), Some(INSTANCEOF_EXPR | CASE_PATTERN))
                    && (self.source >= 10 || self.check_pattern_matching)
            }
            RECORD_PATTERN => {
                self.check_record_patterns
                    || g.children().any(|c| {
                        c.as_node().is_some_and(|n| {
                            let k = n.kind().0;
                            let modifiers = MODIFIERS as u16;
                            let pattern_list = PATTERN_LIST as u16;
                            (k == modifiers && n.children().next().is_some())
                                || (k != pattern_list && k != modifiers && {
                                    let annotation = ANNOTATION as u16;
                                    let mut stack: Vec<&rowan::GreenNodeData> = vec![*n];
                                    let mut found = false;
                                    while let Some(x) = stack.pop() {
                                        if x.kind().0 == annotation {
                                            found = true;
                                            break;
                                        }
                                        stack.extend(x.children().filter_map(|c| c.into_node()));
                                    }
                                    found
                                })
                        })
                    })
            }
            STRING_TEMPLATE => self.check_string_templates || self.want_text_block,
            METHOD_CALL => g
                .children()
                .filter_map(|c| c.into_token())
                .find(|t| {
                    let k = t.kind().0;
                    k == IDENT as u16
                        || k == UNDERSCORE as u16
                        || k == THIS_KW as u16
                        || k == SUPER_KW as u16
                })
                .is_some_and(|t| t.text() == "yield"),
            CASE_PATTERN => self.check_pattern_switch,
            ARRAY_TYPE => {
                self.lang.ecj
                    && self.source >= 10
                    && !matches!(
                        self.ancestor(1),
                        Some(ARRAY_TYPE | FIELD_DECL | LOCAL_VAR_DECL)
                    )
            }
            PARAMETER | RECORD_COMPONENT | METHOD_DECL if self.ecj_extra_dims(g) => true,
            RECORD_DECL => {
                self.check_records
                    || (!self.lang.ecj
                        && self.source < 17
                        && g.children()
                            .filter_map(|c| c.into_token())
                            .find(|t| t.kind().0 == IDENT as u16)
                            .is_some_and(|t| self.unrestricted(t.text()).is_some()))
            }
            MODIFIERS => {
                (self.check_sealed && has_token2(g, SEALED_KW, NON_SEALED_KW))
                    || (self.check_value_classes && has_token(g, VALUE_KW))
                    || (self.check_private_interface
                        && self.ancestor(1) == Some(METHOD_DECL)
                        && self.ancestor(3) == Some(INTERFACE_DECL)
                        && has_token(g, PRIVATE_KW))
                    || (!self.lang.ecj
                        && self.header_variable()
                        && g.children().any(|c| {
                            c.as_token().is_some_and(|t| {
                                merapi_syntax::SyntaxKind::from_raw(t.kind().0)
                                    .is_reserved_keyword()
                                    && t.kind().0 != FINAL_KW as u16
                            })
                        }))
            }
            PERMITS_CLAUSE => self.check_sealed,
            ARRAY_CREATION_EXPR => {
                has_token(g, TYPE_ARGUMENTS)
                    || g.children().any(|c| {
                        c.as_node().is_some_and(|t| {
                            t.kind().0 == CLASS_TYPE as u16 && has_token(t, TYPE_ARGUMENTS)
                        })
                    })
            }
            RESOURCE => self.check_var_try && !has_token(g, VARIABLE_DECLARATOR),
            PARAMETER => {
                (self.source >= 10
                    && self.check_var_lambda
                    && self.ancestor(2) == Some(LAMBDA_EXPR))
                    || has_token(g, ELLIPSIS)
            }
            ENUM_DECL if self.rejects_local_enum() => true,
            CLASS_TYPE if self.lang.ecj => {
                self.source < 10
                    && {
                        let mut children = g.children();
                        matches!(children.next(), Some(rowan::NodeOrToken::Token(t)) if t.kind().0 == IDENT as u16 && t.text() == "var")
                            && children.next().is_none()
                    }
            }
            CLASS_TYPE => {
                if self.source >= 17 {
                    return false;
                }
                let mut children = g.children();
                let single = matches!(children.next(), Some(rowan::NodeOrToken::Token(t)) if t.kind().0 == IDENT as u16 && self.unrestricted(t.text()).is_some())
                    && children.next().is_none();
                single
                    && !matches!(
                        self.ancestor(1),
                        Some(THROWS_CLAUSE | NEW_EXPR | ARRAY_CREATION_EXPR | CLASS_TYPE)
                    )
                    && !(self.ancestor(1) == Some(TYPE_PATTERN)
                        && self.ancestor(2) == Some(INSTANCEOF_EXPR)
                        && self.check_pattern_matching)
                    && !(self.ancestor(1) == Some(TYPE_PATTERN)
                        && self.ancestor(2) == Some(PATTERN_LIST)
                        && g.children().any(|c| {
                            c.as_token()
                                .is_some_and(|t| t.kind().0 == IDENT as u16 && t.text() == "var")
                        }))
            }
            CLASS_DECL | INTERFACE_DECL | ENUM_DECL | ANNOTATION_TYPE_DECL | TYPE_PARAMETER => {
                !self.lang.ecj
                    && self.source < 17
                    && g.children()
                        .filter_map(|c| c.into_token())
                        .find(|t| t.kind().0 == IDENT as u16)
                        .is_some_and(|t| self.unrestricted(t.text()).is_some())
            }
            _ => false,
        }
    }

    fn value_type_name(
        &mut self,
        g: &rowan::GreenNodeData,
        kind: merapi_syntax::SyntaxKind,
        depth: usize,
    ) {
        let is_value = |n: &rowan::GreenNodeData| {
            n.children()
                .filter_map(|c| c.into_token())
                .any(|t| t.text() == "value")
        };
        let name = match kind {
            CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL
            | TYPE_PARAMETER => {
                if !is_value(g) {
                    return;
                }
                let n = self.red(depth);
                n.children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.text() == "value")
            }
            LOCAL_VAR_DECL => {
                let mut ty = g.children().find_map(|c| c.into_node());
                while let Some(t) = ty.filter(|t| t.kind().0 == ARRAY_TYPE as u16) {
                    ty = t.children().find_map(|c| c.into_node());
                }
                let declarators = g
                    .children()
                    .filter_map(|c| c.into_node())
                    .filter(|c| c.kind().0 == VARIABLE_DECLARATOR as u16)
                    .count();
                if declarators != 1
                    || !ty.is_some_and(|t| {
                        t.kind().0 == CLASS_TYPE as u16 && t.children().count() == 1 && is_value(t)
                    })
                {
                    return;
                }
                let n = self.red(depth);
                n.children()
                    .find(|c| c.kind() == VARIABLE_DECLARATOR)
                    .and_then(|d| child_token(&d, IDENT))
            }
            _ => None,
        };
        if let Some(t) = name {
            let at = Span::new(self.file, TextRange::empty(t.text_range().start()));
            self.out.push(
                Diagnostic::warning(messages::RESTRICTED_TYPE_NOT_ALLOWED_PREVIEW)
                    .arg("value")
                    .arg(self.lang.javac.to_string())
                    .at(at),
            );
        }
    }

    fn walk(&mut self, g: &rowan::GreenNodeData, index: usize) {
        let kind = kind_of(g.kind());
        let depth = self.stack.len();
        self.stack.push((kind, index));
        if depth == self.reds.len() {
            self.reds.push(None);
        } else if self.reds[depth].is_some() {
            self.reds[depth] = None;
        }
        if self.node_wanted(g, kind) {
            let n = self.red(depth);
            self.check(&n);
        }
        if self.check_value_names {
            self.value_type_name(g, kind, depth);
        }
        let rule = kind == SWITCH_RULE && self.check_switch_rules;
        let label = kind == SWITCH_LABEL && self.check_switch_label;
        for (j, child) in g.children().enumerate() {
            match child {
                rowan::NodeOrToken::Node(c) => {
                    self.walk(c, j);
                    if rule && c.kind().0 == SWITCH_LABEL as u16 {
                        let n = self.red(depth);
                        if let Some(arrow) = child_token(&n, ARROW) {
                            match self.lang.ecj {
                                true => self.ecj_switch_feature(em::ARROW_IN_CASE_STATEMENT, &n),
                                false => {
                                    self.report(Feature::SwitchRules, arrow.text_range().start())
                                }
                            }
                        }
                    }
                }
                rowan::NodeOrToken::Token(t) => {
                    let tk = t.kind().0;
                    if (label && tk == COMMA as u16) || self.token_wanted(t) {
                        let n = self.red(depth);
                        if let Some(t) =
                            n.children_with_tokens().nth(j).and_then(|e| e.into_token())
                        {
                            self.child_token(&n, &t);
                        }
                    }
                }
            }
        }
        self.stack.pop();
    }

    fn header_variable(&self) -> bool {
        match self.ancestor(1) {
            Some(RESOURCE | CATCH_PARAMETER) => true,
            Some(LOCAL_VAR_DECL) => !matches!(
                self.ancestor(2),
                None | Some(BLOCK | SWITCH_GROUP | SWITCH_RULE)
            ),
            _ => false,
        }
    }

    fn invalid_void_type(&mut self, n: &SyntaxNode) {
        let file = self.file;
        let annotated = n.children().any(|c| c.kind() == ANNOTATION);
        let void_at = n
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.kind() == VOID_KW)
            .map_or_else(|| n.text_range().start(), |t| t.text_range().start());
        let start = if annotated {
            n.text_range().start()
        } else {
            void_at
        };
        let Some(parent) = n.parent() else {
            return;
        };
        let at = |pos: TextSize| Span::new(file, TextRange::empty(pos));
        let illegal = |pos: TextSize| {
            Diagnostic::error(merapi_syntax::messages::ILLEGAL_START_OF_TYPE).at(at(pos))
        };
        let void_not = |pos: TextSize| Diagnostic::error(messages::VOID_NOT_ALLOWED).at(at(pos));
        match parent.kind() {
            LOCAL_VAR_DECL | RECORD_COMPONENT => self.out.push(void_not(void_at)),
            CATCH_PARAMETER => self.out.push(void_not(void_at)),
            UNION_TYPE => self.out.push(illegal(start)),
            WILDCARD_TYPE => {
                let question = parent
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == QUESTION)
                    .map_or_else(|| parent.text_range().start(), |t| t.text_range().start());
                self.out.push(illegal(question));
                self.out.push(void_not(void_at));
            }
            TYPE_ARGUMENTS | TYPE_BOUND => {
                self.out.push(illegal(start));
                if annotated {
                    self.out.push(void_not(void_at));
                }
            }
            _ => {}
        }
    }

    fn check(&mut self, n: &SyntaxNode) {
        if n.kind() == MODIFIERS && self.header_variable() && !self.lang.ecj {
            let flags = crate::enter::modifier_flags(ast::Modifiers::cast(n.clone()).as_ref()).0;
            let illegal = flags & 0xfff & !merapi_model::Flags::FINAL.0;
            if illegal != 0
                && let Some(ty) = n
                    .parent()
                    .and_then(|p| p.children().find_map(ast::Type::cast))
            {
                let pos = crate::attr::start(ty.syntax());
                self.out.push(
                    Diagnostic::error(messages::MOD_NOT_ALLOWED_HERE)
                        .arg(crate::enter::flag_set(illegal))
                        .at(Span::new(self.file, TextRange::empty(pos))),
                );
            }
        }
        if n.kind() == ARRAY_CREATION_EXPR {
            if let Some(args) = n.children().find(|c| c.kind() == TYPE_ARGUMENTS) {
                let pos = args
                    .children()
                    .next()
                    .map_or_else(|| args.text_range().start(), |a| a.text_range().start());
                self.out.push(
                    Diagnostic::error(messages::CANNOT_CREATE_ARRAY_WITH_TYPE_ARGUMENTS)
                        .at(Span::new(self.file, TextRange::empty(pos))),
                );
            }
            let diamond = n
                .children()
                .find_map(ast::ClassType::cast)
                .and_then(|t| t.type_arguments())
                .filter(|args| args.is_diamond() && !self.lang.ecj);
            if let Some(args) = diamond {
                let pos = args.syntax().text_range().start();
                self.out.push(
                    Diagnostic::error(messages::CANNOT_CREATE_ARRAY_WITH_DIAMOND)
                        .at(Span::new(self.file, TextRange::empty(pos))),
                );
            }
            return;
        }
        if n.kind() == PARAMETER && child_token(n, ELLIPSIS).is_some() {
            let after_name = child_token(n, IDENT).map(|t| t.text_range().end());
            if let Some(end) = after_name
                && let Some(b) = n
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == L_BRACK && t.text_range().start() >= end)
            {
                self.out.push(
                    Diagnostic::error(messages::VARARGS_AND_OLD_ARRAY_SYNTAX).at(Span::new(
                        self.file,
                        TextRange::empty(b.text_range().start()),
                    )),
                );
            }
        }
        if n.kind() == ENUM_DECL && self.rejects_local_enum() {
            if let Some(t) = child_token(n, ENUM_KW) {
                self.out
                    .push(Diagnostic::error(messages::LOCAL_ENUM).at(Span::new(
                        self.file,
                        TextRange::empty(t.text_range().start()),
                    )));
            }
            return;
        }
        match n.kind() {
            VOID_TYPE => self.invalid_void_type(n),
            SWITCH_EXPR => {
                if self.lang.ecj {
                    self.ecj_switch_feature(em::SWITCH_EXPRESSIONS_NOT_SUPPORTED, n);
                } else if let Some(t) = child_token(n, SWITCH_KW) {
                    self.report(Feature::SwitchExpressions, t.text_range().start());
                }
            }
            IMPORT_DECL => {
                if let Some(t) = child_token(n, MODULE_KW) {
                    self.report(Feature::ModuleImports, t.text_range().start());
                }
            }
            TYPE_PATTERN if self.lang.ecj => {
                if let Some(name) = ast::TypePattern::cast(n.clone()).and_then(|p| p.name()) {
                    self.report_in(Feature::PatternMatchingInstanceof, n, name.text_range());
                }
                self.ecj_case_pattern(n);
            }
            TYPE_PATTERN
                if self.source >= 10 && n.parent().is_some_and(|p| p.kind() == CASE_PATTERN) =>
            {
                self.top_level_var(n);
            }
            TYPE_PATTERN if n.parent().is_some_and(|p| p.kind() == INSTANCEOF_EXPR) => {
                if self.source >= 10 {
                    self.top_level_var(n);
                }
                if self.allows(Feature::PatternMatchingInstanceof) {
                    return;
                }
                if let Some(t) = n.children().find(|c| c.kind() == CLASS_TYPE)
                    && t.children().next().is_none()
                {
                    let name = t.text().to_string();
                    self.warn_unrestricted(name.trim(), t.text_range().start());
                }
                if let Some(name) = ast::TypePattern::cast(n.clone()).and_then(|p| p.name()) {
                    if name.kind() != UNDERSCORE {
                        self.report(
                            Feature::PatternMatchingInstanceof,
                            name.text_range().start(),
                        );
                    } else if self.source < 9 {
                        self.report(Feature::UnnamedVariables, name.text_range().start());
                    }
                }
            }
            RECORD_PATTERN => {
                if ast::RecordPattern::cast(n.clone()).is_some_and(|p| p.ty().is_none())
                    && n.children().any(|c| c.kind() == PATTERN_LIST)
                {
                    if n.parent().is_some_and(|p| p.kind() == INSTANCEOF_EXPR) {
                        self.report(Feature::PatternSwitch, first_token_pos(n));
                    }
                    return;
                }
                let paren = n
                    .children()
                    .find(|c| c.kind() == PATTERN_LIST)
                    .and_then(|l| child_token(&l, L_PAREN))
                    .or_else(|| child_token(n, L_PAREN));
                if let Some(t) = paren
                    && !self.allows(Feature::RecordPatterns)
                {
                    self.report_in(Feature::RecordPatterns, n, t.text_range());
                }
                if self.lang.ecj {
                    self.ecj_case_pattern(n);
                    return;
                }
                let mods = n.children().find(|c| c.kind() == MODIFIERS);
                if let Some(a) = mods
                    .as_ref()
                    .and_then(|m| m.children().find(|c| c.kind() == ANNOTATION))
                {
                    self.out.push(
                        Diagnostic::error(messages::RECORD_PATTERNS_ANNOTATIONS_NOT_ALLOWED)
                            .at(Span::new(self.file, TextRange::empty(first_token_pos(&a)))),
                    );
                }
                if mods
                    .as_ref()
                    .and_then(|m| child_token(m, FINAL_KW))
                    .is_some()
                {
                    self.out.push(
                        Diagnostic::error(messages::MOD_NOT_ALLOWED_HERE)
                            .arg("final")
                            .at(Span::new(self.file, TextRange::empty(first_token_pos(n)))),
                    );
                }
                for ty in n
                    .children()
                    .filter(|c| !matches!(c.kind(), MODIFIERS | PATTERN_LIST))
                {
                    for a in ty.descendants().filter(|d| d.kind() == ANNOTATION) {
                        let first = a.prev_sibling().is_none_or(|p| p.kind() != ANNOTATION);
                        if first {
                            self.out.push(
                                Diagnostic::error(
                                    messages::RECORD_PATTERNS_ANNOTATIONS_NOT_ALLOWED,
                                )
                                .at(Span::new(self.file, TextRange::empty(first_token_pos(&a)))),
                            );
                        }
                    }
                }
            }
            ARRAY_TYPE => {
                let mut element = n.clone();
                while element.kind() == ARRAY_TYPE {
                    let Some(e) = element.children().find_map(ast::Type::cast) else {
                        return;
                    };
                    element = e.syntax().clone();
                }
                self.ecj_var_array(&element, crate::unused::trimmed_range(n).end());
            }
            PARAMETER | RECORD_COMPONENT | METHOD_DECL if self.ecj_extra_dims(&n.green()) => {
                if let Some(ty) = n.children().find_map(ast::Type::cast) {
                    let end = crate::unused::trimmed_range(ty.syntax()).end();
                    self.ecj_var_array(ty.syntax(), end);
                }
            }
            METHOD_CALL => {
                if let Some(call) = ast::MethodCall::cast(n.clone())
                    && call.receiver().is_none()
                    && let Some(name) = call.name().filter(|t| t.text() == "yield")
                    && !self.lang.ecj
                {
                    let at = Span::new(self.file, name.text_range());
                    self.out
                        .push(if Feature::SwitchExpressions.allowed_in(self.source) {
                            Diagnostic::error(merapi_syntax::messages::INVALID_YIELD).at(at)
                        } else {
                            Diagnostic::warning(messages::INVALID_YIELD_FUTURE).at(at)
                        });
                }
            }
            CASE_PATTERN if self.lang.ecj => {}
            CASE_PATTERN => self.report(Feature::PatternSwitch, first_token_pos(n)),
            STRING_TEMPLATE => {
                if let Some(t) = ast::StringTemplate::cast(n.clone())
                    .and_then(|t| t.fragment_tokens().into_iter().next())
                {
                    if t.text().starts_with("\"\"\"") {
                        self.report(Feature::TextBlocks, t.text_range().start());
                    }
                    if t.kind() == TEMPLATE_BEGIN {
                        self.report(Feature::StringTemplates, t.text_range().start());
                    }
                    self.report(Feature::StringTemplates, t.text_range().start());
                }
            }
            RECORD_DECL => {
                if let Some(t) = child_token(n, RECORD_KW)
                    && !self.allows(Feature::Records)
                {
                    let pos = t.text_range().start();
                    self.report(Feature::Records, pos);
                    if self.lang.force_preview {
                        self.report(Feature::Records, pos);
                    }
                    self.warn_record(pos);
                }
                self.warn_decl_name(n);
            }
            CLASS_DECL | INTERFACE_DECL | ENUM_DECL | ANNOTATION_TYPE_DECL | TYPE_PARAMETER => {
                self.warn_decl_name(n);
            }
            MODIFIERS => {
                if let Some(t) = n
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| matches!(t.kind(), SEALED_KW | NON_SEALED_KW))
                {
                    let pos = t.text_range().start();
                    self.report(Feature::SealedClasses, pos);
                    if self.lang.force_preview && t.kind() == SEALED_KW {
                        self.report(Feature::SealedClasses, pos);
                    }
                }
                if let Some(t) = n
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == VALUE_KW)
                {
                    self.report(Feature::ValueClasses, t.text_range().start());
                }
                if n.children_with_tokens().any(|e| e.kind() == PRIVATE_KW)
                    && let Some(method) = n.parent().filter(|p| p.kind() == METHOD_DECL)
                    && method
                        .parent()
                        .and_then(|b| b.parent())
                        .is_some_and(|d| d.kind() == INTERFACE_DECL)
                    && let Some(paren) = method
                        .children()
                        .find(|c| c.kind() == PARAMETER_LIST)
                        .and_then(|l| child_token(&l, L_PAREN))
                {
                    self.report(Feature::PrivateInterfaceMethods, paren.text_range().start());
                }
            }
            RESOURCE => {
                let pos = std::iter::successors(n.last_token().and_then(|t| t.next_token()), |t| {
                    t.next_token()
                })
                .find(|t| !t.kind().is_trivia())
                .map_or_else(|| n.text_range().end(), |t| t.text_range().start());
                self.report(Feature::VarInTryWithResources, pos);
            }
            PERMITS_CLAUSE if !Feature::SealedClasses.allowed_in(self.source) => {
                let end = prev_significant(n)
                    .map(|t| t.text_range().end())
                    .unwrap_or_else(|| n.text_range().start());
                let at = Span::new(self.file, TextRange::empty(end));
                self.out.push(
                    Diagnostic::error(merapi_syntax::messages::EXPECTED)
                        .arg("'{'")
                        .arg("`permits`")
                        .arg("permits")
                        .arg("{")
                        .at(at),
                );
            }
            PERMITS_CLAUSE => {
                if let Some(t) = child_token(n, PERMITS_KW)
                    && self.lang.needs_check(Feature::SealedClasses)
                {
                    self.report(Feature::SealedClasses, t.text_range().start());
                }
            }
            CLASS_TYPE if self.lang.ecj => {
                let pos = match n.parent() {
                    Some(p) if p.kind() == LOCAL_VAR_DECL => p
                        .children()
                        .find(|c| c.kind() == VARIABLE_DECLARATOR)
                        .and_then(|d| child_token(&d, IDENT))
                        .map(|t| t.text_range().start()),
                    Some(p) if matches!(p.kind(), FIELD_DECL | TYPE_ARGUMENTS) => {
                        Some(n.text_range().start())
                    }
                    _ => None,
                };
                if let Some(pos) = pos {
                    let at = Span::new(self.file, TextRange::empty(pos));
                    self.out.push(
                        Diagnostic::warning(messages::RESTRICTED_TYPE_NOT_ALLOWED_LATER)
                            .arg("var")
                            .arg("10")
                            .at(at),
                    );
                }
            }
            CLASS_TYPE => {
                let mut top = n.clone();
                while let Some(p) = top.parent().filter(|p| p.kind() == ARRAY_TYPE) {
                    top = p;
                }
                let pos = match top.parent() {
                    Some(p) if matches!(p.kind(), LOCAL_VAR_DECL | RESOURCE) => p
                        .children()
                        .find(|c| c.kind() == VARIABLE_DECLARATOR)
                        .and_then(|d| child_token(&d, IDENT))
                        .map(|t| t.text_range().start())
                        .unwrap_or_else(|| n.text_range().start()),
                    _ => n.text_range().start(),
                };
                let name = n.text().to_string();
                let next_is_name = n
                    .last_token()
                    .and_then(|t| t.next_token())
                    .into_iter()
                    .flat_map(|t| std::iter::successors(Some(t), |t| t.next_token()))
                    .find(|t| !t.kind().is_trivia())
                    .is_some_and(|t| t.kind() == IDENT);
                if name.trim() == "record"
                    && top == *n
                    && next_is_name
                    && top.parent().is_some_and(|p| match p.kind() {
                        LOCAL_VAR_DECL => p.parent().is_some_and(|b| {
                            !matches!(b.kind(), FOR_INIT | FOR_STMT | FOREACH_STMT | RESOURCE)
                        }),
                        FIELD_DECL => true,
                        METHOD_DECL => !p.children().any(|c| c.kind() == TYPE_PARAMETERS),
                        _ => false,
                    })
                {
                    self.report(Feature::Records, n.text_range().start());
                }
                let annotated_after = |node: &SyntaxNode| {
                    node.descendants().any(|a| {
                        a.kind() == ANNOTATION && a.text_range().start() > n.text_range().start()
                    })
                };
                let annotated_dims = self.lang.javac <= 27
                    && top.parent().is_none_or(|p| p.kind() != LOCAL_VAR_DECL)
                    && (annotated_after(&top)
                        || top.parent().is_some_and(|p| {
                            p.kind() == PARAMETER
                                && p.parent()
                                    .and_then(|l| l.parent())
                                    .is_some_and(|l| l.kind() == LAMBDA_EXPR)
                                && annotated_after(&p)
                        }));
                if !annotated_dims && top.parent().is_none_or(|p| p.kind() != CLASS_LITERAL) {
                    self.warn_unrestricted(name.trim(), pos);
                }
            }
            PARAMETER
                if n.parent()
                    .and_then(|l| l.parent())
                    .is_some_and(|l| l.kind() == LAMBDA_EXPR) =>
            {
                let is_var = n
                    .children()
                    .find(|c| c.kind() == CLASS_TYPE)
                    .is_some_and(|t| t.text() == "var");
                if is_var
                    && self.source >= 10
                    && let Some(name) = child_token(n, IDENT)
                {
                    self.report(Feature::VarSyntaxImplicitLambdas, name.text_range().start());
                }
            }
            _ => {}
        }
    }

    fn child_token(&mut self, n: &SyntaxNode, t: &SyntaxToken) {
        if t.kind() == COMMA
            && n.kind() == SWITCH_LABEL
            && self.allows(Feature::SwitchMultipleCaseLabels)
        {
            let prev =
                std::iter::successors(t.prev_sibling_or_token(), |p| p.prev_sibling_or_token())
                    .find(|p| !p.kind().is_trivia());
            let next =
                std::iter::successors(t.next_sibling_or_token(), |p| p.next_sibling_or_token())
                    .find(|p| !p.kind().is_trivia());
            if !self.lang.ecj
                && prev.as_ref().is_some_and(|p| {
                    p.as_node()
                        .and_then(|p| p.first_token())
                        .is_some_and(|t| t.kind() == NULL_KW)
                })
                && let Some(next) = next.as_ref().filter(|p| p.kind() == DEFAULT_LABEL)
            {
                self.report(Feature::PatternSwitch, next.text_range().start());
            }
            if !self.lang.ecj
                && prev.is_some_and(|p| p.kind() == CASE_PATTERN)
                && let Some(next) = next.filter(|p| p.kind() == CASE_PATTERN)
            {
                self.report(Feature::UnnamedVariables, next.text_range().start());
            }
            self.token(t);
            return;
        }
        if t.kind() == COMMA
            && n.kind() == SWITCH_LABEL
            && std::iter::successors(t.prev_sibling_or_token(), |p| p.prev_sibling_or_token())
                .find(|p| !p.kind().is_trivia())
                .is_some_and(|p| p.kind() == CASE_CONSTANT || p.kind() == CASE_PATTERN)
        {
            let in_expr = n
                .ancestors()
                .find(|a| matches!(a.kind(), SWITCH_EXPR | SWITCH_STMT))
                .is_some_and(|a| a.kind() == SWITCH_EXPR);
            let pos = if in_expr {
                t.text_range().start()
            } else {
                std::iter::successors(t.next_token(), |x| x.next_token())
                    .find(|x| !x.kind().is_trivia())
                    .map_or(t.text_range().end(), |x| x.text_range().start())
            };
            if !self.lang.ecj {
                self.report(Feature::SwitchMultipleCaseLabels, pos);
            } else if child_token(n, COMMA).as_ref() == Some(t) {
                self.ecj_switch_feature(em::MULTI_CONSTANT_CASE_LABELS, n);
            }
        }
        self.token(t);
    }
}

pub(crate) fn implicit_broken(root: &SyntaxNode) -> bool {
    if root.children().any(|c| c.kind() == PACKAGE_DECL)
        && root
            .children()
            .any(|c| matches!(c.kind(), FIELD_DECL | METHOD_DECL | CONSTRUCTOR_DECL))
    {
        return true;
    }
    root.descendants().any(|n| {
        let bad = n.kind() == ERROR
            || (n.kind() == FIELD_DECL && !n.children_with_tokens().any(|e| e.kind() == SEMICOLON));
        if !bad {
            return false;
        }
        let field = if n.kind() == FIELD_DECL {
            Some(n.clone())
        } else {
            n.ancestors().skip(1).find(|a| a.kind() == FIELD_DECL)
        };
        match field {
            Some(f) => !f
                .ancestors()
                .skip(1)
                .take_while(|a| a.kind() != COMPILATION_UNIT)
                .any(|a| {
                    matches!(
                        a.kind(),
                        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
                    )
                }),
            None => n.parent().as_ref() == Some(root),
        }
    })
}

fn simple_type_token(ty: &ast::Type) -> Option<SyntaxToken> {
    match ty {
        ast::Type::PrimitiveType(_) | ast::Type::VoidType(_) => ty
            .syntax()
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| !t.kind().is_trivia()),
        ast::Type::ClassType(c)
            if c.qualifier().is_none()
                && c.type_arguments().is_none()
                && c.annotations().next().is_none() =>
        {
            c.name()
        }
        _ => None,
    }
}

fn simple_implicit_body(block: &ast::Block) -> bool {
    block.syntax().children().all(|s| match s.kind() {
        LOCAL_VAR_DECL | EMPTY_STMT | BLOCK => true,
        EXPR_STMT => s.children().any(|c| c.kind() == METHOD_CALL),
        _ => false,
    })
}

fn implicit_package_expected(
    member: &SyntaxNode,
    type_before: bool,
    empty_before: bool,
) -> Option<(SyntaxToken, merapi_syntax::SyntaxKind)> {
    match member.kind() {
        FIELD_DECL => {
            if type_before || empty_before {
                return None;
            }
            let field = ast::FieldDecl::cast(member.clone())?;
            if let Some(mods) = field.modifiers()
                && (mods.annotations().next().is_some() || mods.keywords().next().is_some())
            {
                return None;
            }
            let tok = simple_type_token(&field.ty()?)?;
            let mut decls = field.declarators();
            let decl = decls.next()?;
            if decls.next().is_some() || decl.dims() != 0 || decl.initializer().is_some() {
                return None;
            }
            if !member.children_with_tokens().any(|e| e.kind() == SEMICOLON) {
                return None;
            }
            Some((tok, IMPORT_KW))
        }
        METHOD_DECL => {
            if type_before {
                return None;
            }
            let method = ast::MethodDecl::cast(member.clone())?;
            if method.type_parameters().is_some()
                || method.throws_clause().is_some()
                || method.extra_dims() != 0
                || method.default_value().is_some()
            {
                return None;
            }
            let tok = simple_type_token(&method.return_type()?)?;
            method.name()?;
            let block = method.body()?;
            if !simple_implicit_body(&block) {
                return None;
            }
            Some((tok, RECORD_KW))
        }
        _ => None,
    }
}

pub(crate) fn implicit_package_diagnostics(file: FileId, root: &SyntaxNode) -> Vec<Diagnostic> {
    let Some(cu) = ast::CompilationUnit::cast(root.clone()) else {
        return Vec::new();
    };
    let Some(pkg) = cu.package() else {
        return Vec::new();
    };
    let mut end = pkg.syntax().text_range().end();
    for imp in cu.imports() {
        end = end.max(imp.syntax().text_range().end());
    }
    let mut bare: Vec<SyntaxNode> = Vec::new();
    let mut type_before = false;
    let mut empty_before = 0usize;
    let mut empty_end = end;
    for child in root.children() {
        match child.kind() {
            FIELD_DECL | METHOD_DECL | CONSTRUCTOR_DECL => bare.push(child),
            _ => {
                if bare.is_empty() {
                    match child.kind() {
                        CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL
                        | ANNOTATION_TYPE_DECL => {
                            type_before = true;
                            end = end.max(child.text_range().end());
                        }
                        EMPTY_DECL => {
                            empty_before += 1;
                            empty_end = empty_end.max(child.text_range().end());
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    if bare.is_empty() {
        return Vec::new();
    }
    if bare.len() == 1
        && bare[0].kind() != CONSTRUCTOR_DECL
        && let Some((tok, kind)) =
            implicit_package_expected(&bare[0], type_before, empty_before > 0)
    {
        let text = tok.text().to_string();
        return vec![
            Diagnostic::error(merapi_syntax::messages::EXPECTED)
                .arg(kind.javac_name().to_string())
                .arg(format!("`{text}`"))
                .arg(text)
                .arg(kind.text().unwrap_or("token").to_string())
                .at(Span::new(file, tok.text_range())),
        ];
    }
    if bare.len() == 1 && bare[0].kind() == CONSTRUCTOR_DECL {
        return Vec::new();
    }
    if empty_before >= 2 {
        end = end.max(empty_end);
    }
    if let Some(mods) = bare[0].children().find(|c| c.kind() == MODIFIERS) {
        for ann in mods.children() {
            if ann.kind() == ANNOTATION {
                end = end.max(ann.text_range().end());
            }
        }
    }
    vec![
        Diagnostic::error(merapi_syntax::messages::MISPLACED_CONSTRUCTS).at(Span::new(
            file,
            TextRange::new(pkg.syntax().text_range().start(), end),
        )),
    ]
}

fn child_token(n: &SyntaxNode, kind: merapi_syntax::SyntaxKind) -> Option<SyntaxToken> {
    n.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == kind)
}

fn prev_significant(n: &SyntaxNode) -> Option<SyntaxToken> {
    std::iter::successors(n.first_token().and_then(|t| t.prev_token()), |t| {
        t.prev_token()
    })
    .find(|t| !t.kind().is_trivia())
}

fn first_token_pos(n: &SyntaxNode) -> TextSize {
    crate::attr::start(n)
}

#[cold]
pub fn package_of_implicit_class(
    file: FileId,
    root: &SyntaxNode,
    javac: u32,
) -> Option<Diagnostic> {
    let package = ast::CompilationUnit::cast(root.clone())?.package()?;
    let keyword = child_token(package.syntax(), PACKAGE_KW)?;
    let key = match javac {
        21 => messages::UNNAMED_CLASS_PACKAGE,
        _ => messages::IMPLICIT_CLASS_PACKAGE,
    };
    Some(Diagnostic::error(key).at(Span::new(file, keyword.text_range())))
}

fn module_header(scan: &mut Scan, module: &ast::ModuleDecl) {
    let mut tokens = module.syntax().children_with_tokens();
    let Some(keyword) = tokens.find(|e| e.kind() == merapi_syntax::SyntaxKind::MODULE_KW) else {
        return;
    };
    let at = keyword.text_range().start();
    let flags = crate::enter::modifier_flags(module.modifiers().as_ref()).0;
    if flags != 0 {
        scan.out.push(
            Diagnostic::error(messages::MOD_NOT_ALLOWED_HERE)
                .arg(crate::enter::flag_set(flags.isolate_lowest_one()))
                .at(Span::new(scan.file, TextRange::empty(at))),
        );
    }
    if scan.lang.needs_check(Feature::Modules) {
        scan.report(Feature::Modules, at);
    }
}

pub fn source_diagnostics(
    file: FileId,
    root: &SyntaxNode,
    lang: Lang,
    implicit_class: Option<TextSize>,
) -> Vec<Diagnostic> {
    let mut scan = Scan {
        file,
        source: lang.source,
        lang,
        out: Vec::new(),
        stack: vec![(root.kind(), 0)],
        reds: vec![Some(root.clone())],
        want_text_block: lang.needs_check(Feature::TextBlocks),
        check_value_names: lang.javac >= 28 && !lang.value_classes() && !lang.ecj,
        check_switch_expr: lang.needs_check(Feature::SwitchExpressions),
        check_module_import: lang.needs_check(Feature::ModuleImports),
        check_records: lang.needs_check(Feature::Records),
        check_record_patterns: lang.needs_check(Feature::RecordPatterns),
        check_pattern_matching: lang.needs_check(Feature::PatternMatchingInstanceof),
        check_pattern_switch: lang.needs_check(Feature::PatternSwitch),
        check_sealed: lang.needs_check(Feature::SealedClasses),
        check_value_classes: lang.needs_check(Feature::ValueClasses),
        check_private_interface: lang.needs_check(Feature::PrivateInterfaceMethods) && !lang.ecj,
        check_var_try: lang.needs_check(Feature::VarInTryWithResources),
        check_var_lambda: lang.needs_check(Feature::VarSyntaxImplicitLambdas),
        check_string_templates: lang.needs_check(Feature::StringTemplates),
        check_switch_rules: lang.needs_check(Feature::SwitchRules),
        check_switch_label: lang.needs_check(Feature::SwitchMultipleCaseLabels)
            || lang.needs_check(Feature::UnnamedVariables),
    };
    let cu = ast::CompilationUnit::cast(root.clone());
    let implicit = cu
        .as_ref()
        .is_some_and(|c| lang.ecj && c.is_implicitly_declared_class());
    let first_member = cu
        .as_ref()
        .filter(|_| implicit)
        .and_then(|c| c.members().next())
        .map(|m| m.syntax().clone());
    let first_member = first_member.filter(|m| m.parent().as_ref() == Some(root));
    if scan.lang.ecj && implicit {
        scan.out.extend(implicit_package_diagnostics(file, root));
    }
    if !lang.ecj
        && let Some(module) = cu.as_ref().and_then(ast::CompilationUnit::module)
    {
        module_header(&mut scan, &module);
    }
    let green = root.green();
    for (i, child) in green.children().enumerate() {
        match child {
            rowan::NodeOrToken::Node(c) => {
                scan.walk(c, i);
                if let Some(member) = &first_member
                    && member.index() == i
                    && !Feature::ImplicitClasses.allowed_in(scan.source)
                    && !implicit_broken(root)
                {
                    scan.out.push(
                        Diagnostic::error(messages::JAVA_FEATURE_NOT_SUPPORTED)
                            .arg("Compact Source Files and Instance Main Methods")
                            .arg("25")
                            .arg(scan.source.to_string())
                            .at(Span::new(scan.file, TextRange::empty(TextSize::from(0)))),
                    );
                }
            }
            rowan::NodeOrToken::Token(t) => {
                if scan.token_wanted(t)
                    && let Some(t) = root
                        .children_with_tokens()
                        .nth(i)
                        .and_then(|e| e.into_token())
                {
                    scan.token(&t);
                }
            }
        }
    }
    if let Some(at) = implicit_class
        && !lang.ecj
    {
        let others = scan.out.len();
        scan.report(Feature::ImplicitClasses, at);
        if scan.out.len() > others {
            let start = |d: &Diagnostic| d.primary.as_ref().map(|l| l.span.range.start());
            let before = scan.out[..others]
                .iter()
                .take_while(|d| start(d) < Some(at))
                .count();
            scan.out[before..].rotate_right(1);
        }
    }
    scan.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use merapi_span::SourceMap;

    #[test]
    fn forced_preview_treats_features_as_preview() {
        let source = "record R() {}";
        let map = SourceMap::new();
        let file = map.add("A.java", source);
        let parse = merapi_syntax::parse(source);
        let (green, _, _) = parse.into_parts();
        let root = SyntaxNode::new_root(green);
        let forced = source_diagnostics(file, &root, Lang::new(27, 27, true, true), None);
        let is_preview = |d: &&Diagnostic| {
            d.key == messages::PREVIEW_FEATURE_USE || d.key == messages::PREVIEW_FEATURE_USE_PLURAL
        };
        let preview: Vec<_> = forced.iter().filter(is_preview).collect();
        assert_eq!(preview.len(), 2);
        assert!(preview.iter().all(|d| d.lint == Some("preview")));
        let plain = source_diagnostics(file, &root, Lang::new(27, 27, true, false), None);
        assert!(!plain.iter().any(|d| {
            d.key == messages::PREVIEW_FEATURE_USE || d.key == messages::PREVIEW_FEATURE_USE_PLURAL
        }));
    }

    #[test]
    fn forced_preview_reports_sealed_permits_and_patterns() {
        let source = "class Outer {\n\
            sealed interface I permits A {}\n\
            static final class A implements I {}\n\
            void m(Object o) {\n\
                var x = switch (o) { case String s -> 1; default -> 2; };\n\
            }\n\
        }\n";
        let map = SourceMap::new();
        let file = map.add("A.java", source);
        let parse = merapi_syntax::parse(source);
        let (green, _, _) = parse.into_parts();
        let root = SyntaxNode::new_root(green);
        let forced = source_diagnostics(file, &root, Lang::new(27, 27, true, true), None);
        let count = |name: &str| {
            forced
                .iter()
                .filter(|d| {
                    (d.key == messages::PREVIEW_FEATURE_USE
                        || d.key == messages::PREVIEW_FEATURE_USE_PLURAL)
                        && d.args.first().map(String::as_str) == Some(name)
                })
                .count()
        };
        assert_eq!(count("sealed classes"), 3);
        assert_eq!(count("switch expressions"), 1);
        assert_eq!(count("patterns in switch statements"), 1);
        assert_eq!(count("switch rules"), 2);
        assert_eq!(count("records"), 0);
    }
}
