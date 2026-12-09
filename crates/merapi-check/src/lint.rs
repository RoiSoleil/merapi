use merapi_diag::{Diagnostic, MessageKey};
use merapi_syntax::SyntaxKind::STRING_LITERAL;
use merapi_syntax::ast::{self, AstNode};

pub type LintSet = u64;

pub struct Category {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub suppressible: bool,
    pub default: bool,
}

const fn category(name: &'static str, suppressible: bool, default: bool) -> Category {
    Category {
        name,
        aliases: &[],
        suppressible,
        default,
    }
}

pub const CATEGORIES: &[Category] = &[
    category("auxiliaryclass", true, false),
    category("cast", true, false),
    category("classfile", false, false),
    category("dangling-doc-comments", true, false),
    category("deprecation", true, false),
    category("dep-ann", true, true),
    category("divzero", true, false),
    category("empty", true, false),
    category("exports", true, false),
    category("fallthrough", true, false),
    category("finally", true, false),
    Category {
        name: "identity",
        aliases: &["synchronization"],
        suppressible: true,
        default: true,
    },
    category("incubating", false, true),
    category("lossy-conversions", true, false),
    category("missing-explicit-ctor", true, false),
    category("module", true, true),
    category("opens", true, true),
    category("options", false, false),
    category("output-file-clash", false, false),
    category("overloads", true, false),
    category("overrides", true, false),
    category("path", false, false),
    category("processing", false, false),
    category("rawtypes", true, false),
    category("removal", true, true),
    category("requires-automatic", true, false),
    category("requires-transitive-automatic", true, true),
    category("serial", true, false),
    category("static", true, false),
    category("strictfp", true, true),
    category("text-blocks", true, false),
    category("this-escape", true, false),
    category("try", true, false),
    category("unchecked", true, false),
    category("varargs", true, false),
    category("preview", true, true),
    category("restricted", true, false),
];

pub const ALL: LintSet = (1 << CATEGORIES.len()) - 1;

pub fn index(name: &str) -> Option<usize> {
    CATEGORIES
        .iter()
        .position(|c| c.name == name || c.aliases.contains(&name))
}

pub fn category_bit(name: &str) -> LintSet {
    index(name).map_or(0, |i| 1 << i)
}

pub fn get(bit: LintSet) -> Option<&'static Category> {
    (bit != 0 && bit.is_power_of_two())
        .then(|| CATEGORIES.get(bit.trailing_zeros() as usize))
        .flatten()
}

pub fn suppressible(name: &str) -> bool {
    index(name).is_some_and(|i| CATEGORIES[i].suppressible)
}

pub fn defaults(source: u32, preview: bool) -> LintSet {
    let mut set = 0;
    for (i, c) in CATEGORIES.iter().enumerate() {
        let on = match c.name {
            "dep-ann" => source >= 9,
            "strictfp" => source >= 17,
            "preview" => !preview,
            _ => c.default,
        };
        if on {
            set |= 1 << i;
        }
    }
    set
}

pub const UNCHECKED: LintSet = 1 << 33;
pub const RAWTYPES: LintSet = 1 << 23;
pub const DEPRECATION: LintSet = 1 << 4;
pub const REMOVAL: LintSet = 1 << 24;
pub const OPTIONS: LintSet = 1 << 17;
pub const MODULE: LintSet = 1 << 15;
pub const INCUBATING: LintSet = 1 << 12;
pub const PREVIEW: LintSet = 1 << 35;
pub const IDENTITY: LintSet = 1 << 11;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiagFlags {
    pub aggregate: bool,
    pub mandatory: bool,
    pub default_enabled: bool,
    pub strict: bool,
    pub root: bool,
    pub secondary_lint: bool,
}

pub fn flags(d: &Diagnostic) -> DiagFlags {
    let key: &MessageKey = &d.key;
    if *key == crate::lint_messages::POSSIBLE_THIS_ESCAPE
        || *key == crate::lint_messages::POSSIBLE_THIS_ESCAPE_LOCATION
        || *key == crate::lint_messages::INCONSISTENT_WHITE_SPACE_INDENTATION_ROOT
        || *key == crate::lint_messages::TRAILING_WHITE_SPACE_WILL_BE_REMOVED_ROOT
    {
        return DiagFlags {
            root: true,
            ..DiagFlags::default()
        };
    }
    if *key == crate::messages::PREVIEW_FEATURE_USE
        || *key == crate::messages::PREVIEW_FEATURE_USE_PLURAL
    {
        return DiagFlags {
            aggregate: true,
            mandatory: true,
            default_enabled: true,
            root: true,
            ..DiagFlags::default()
        };
    }
    if *key == crate::lint_messages::ACCESS_TO_MEMBER_FROM_SERIALIZABLE_ELEMENT
        || *key == crate::lint_messages::ACCESS_TO_MEMBER_FROM_SERIALIZABLE_LAMBDA
    {
        return DiagFlags {
            default_enabled: true,
            ..DiagFlags::default()
        };
    }
    if *key == crate::lint_messages::DANGLING_DOC_COMMENT
        || *key == crate::lint_messages::ATTEMPT_TO_USE_VALUE_BASED_WHERE_IDENTITY_EXPECTED_DECL
    {
        return DiagFlags {
            secondary_lint: true,
            ..DiagFlags::default()
        };
    }
    if *key == crate::lint_messages::SUN_PROPRIETARY {
        return DiagFlags {
            strict: true,
            ..DiagFlags::default()
        };
    }
    match d.lint {
        Some("unchecked" | "removal" | "preview") => DiagFlags {
            aggregate: true,
            mandatory: true,
            default_enabled: true,
            strict: false,
            root: false,
            secondary_lint: false,
        },
        Some("deprecation")
            if *key != crate::lint_messages::DEPRECATED_ANNOTATION_HAS_NO_EFFECT =>
        {
            DiagFlags {
                aggregate: true,
                mandatory: true,
                default_enabled: true,
                strict: false,
                root: false,
                secondary_lint: false,
            }
        }
        Some("options") => DiagFlags {
            default_enabled: true,
            ..DiagFlags::default()
        },
        _ => DiagFlags::default(),
    }
}

pub fn decl_suppressions(
    decl: &merapi_syntax::SyntaxNode,
    mods: Option<&ast::Modifiers>,
) -> LintSet {
    let mut out = suppressions(mods);
    if crate::enter::javadoc_deprecated(decl) {
        out |= DEPRECATION;
    }
    out
}

pub fn suppressions(mods: Option<&ast::Modifiers>) -> LintSet {
    let deprecated = if crate::enter::deprecation_flags(mods) != 0 {
        DEPRECATION
    } else {
        0
    };
    deprecated | variable_suppressions(mods)
}

pub fn variable_suppressions(mods: Option<&ast::Modifiers>) -> LintSet {
    let Some(mods) = mods else {
        return 0;
    };
    let mut out = 0;
    for a in mods.annotations() {
        let is_suppress = a.name().is_some_and(|n| {
            let text = n.text();
            text == "SuppressWarnings" || text == "java.lang.SuppressWarnings"
        });
        if !is_suppress {
            continue;
        }
        for t in a
            .syntax()
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == STRING_LITERAL)
        {
            let name = t.text().trim_matches('"');
            if suppressible(name) {
                out |= category_bit(name);
            }
        }
    }
    out
}

pub fn is_proprietary(model: &merapi_model::Model, class: merapi_model::ClassId) -> bool {
    model.module_name(model.class_module(class)).as_str() == "jdk.unsupported"
        || model.is_internal_platform_package(model.package_name(model.class_package(class)))
}

pub fn proprietary_warning(simple: &str, at: merapi_span::Span) -> Diagnostic {
    Diagnostic::warning(crate::lint_messages::SUN_PROPRIETARY)
        .arg(simple)
        .at(at)
}

pub fn suppression_ranges(green: &rowan::GreenNode) -> Vec<(merapi_span::TextRange, LintSet)> {
    let root = merapi_syntax::SyntaxNode::new_root(green.clone());
    let mut out = Vec::new();
    use merapi_syntax::SyntaxKind::*;
    for node in root.descendants() {
        if node.kind() == MODIFIERS
            && let Some(decl) = node.parent()
        {
            let mods = ast::Modifiers::cast(node);
            let set = if matches!(
                decl.kind(),
                LOCAL_VAR_DECL | PARAMETER | RESOURCE | CATCH_PARAMETER | PACKAGE_DECL
            ) {
                variable_suppressions(mods.as_ref())
            } else {
                suppressions(mods.as_ref())
            };
            if set != 0 {
                out.push((decl.text_range(), set));
            }
        } else if matches!(
            node.kind(),
            CLASS_DECL
                | INTERFACE_DECL
                | ENUM_DECL
                | RECORD_DECL
                | ANNOTATION_TYPE_DECL
                | FIELD_DECL
                | METHOD_DECL
                | CONSTRUCTOR_DECL
                | ENUM_CONSTANT
        ) && crate::enter::javadoc_deprecated(&node)
        {
            out.push((node.text_range(), DEPRECATION));
        }
    }
    out
}

fn java_whitespace(c: char) -> bool {
    matches!(c, '\u{9}'..='\u{d}' | '\u{1c}'..='\u{1f}' | ' ')
        || (c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}'))
}

fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| java_whitespace(*c)).count()
}

fn blank(line: &str) -> bool {
    line.chars().all(java_whitespace)
}

pub fn text_block_checks(text: &str) -> (bool, bool) {
    let mut body = text.strip_prefix("\"\"\"").unwrap_or(text);
    body = body.trim_start_matches([' ', '\t', '\u{c}']);
    body = body.strip_prefix("\r").unwrap_or(body);
    body = body.strip_prefix('\n').unwrap_or(body);
    let content = body.strip_suffix("\"\"\"").unwrap_or(body);
    if content.is_empty() {
        return (false, false);
    }
    let opt_out = content.ends_with(['\n', '\r']);
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<Vec<char>> = normalized
        .split('\n')
        .map(|l| l.chars().collect())
        .collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let last: Vec<char> = lines.last().cloned().unwrap_or_default();
    let as_str = |l: &[char]| l.iter().collect::<String>();
    let mut outdent = 0;
    if !opt_out {
        outdent = indent_of(&as_str(&last));
        for line in &lines {
            let line = as_str(line);
            if !blank(&line) {
                outdent = outdent.min(indent_of(&line));
                if outdent == 0 {
                    break;
                }
            }
        }
    }
    let start = &last[..outdent.min(last.len())];
    let mut inconsistent = false;
    let mut trailing = false;
    for line in &lines {
        if !blank(&as_str(line)) && !line.starts_with(start) {
            inconsistent = true;
        }
        if outdent < line.len() && line.last().is_some_and(|c| java_whitespace(*c)) {
            trailing = true;
        }
    }
    (inconsistent, trailing)
}

pub fn text_block_warnings(
    file: merapi_span::FileId,
    root: &merapi_syntax::SyntaxNode,
    suppressible: bool,
) -> Vec<Diagnostic> {
    use merapi_syntax::SyntaxKind::{TEMPLATE_BEGIN, TEMPLATE_END, TEMPLATE_MID, TEXT_BLOCK};
    let mut out = Vec::new();
    let mut templates: Vec<Option<(merapi_syntax::SyntaxToken, String)>> = Vec::new();
    let mut blocks: Vec<(merapi_syntax::SyntaxToken, String)> = Vec::new();
    for t in root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
    {
        match t.kind() {
            TEXT_BLOCK => blocks.push((t.clone(), t.text().to_string())),
            TEMPLATE_BEGIN => templates.push(t.text().starts_with("\"\"\"").then(|| {
                let text = t.text().strip_suffix("\\{").unwrap_or(t.text());
                (t.clone(), format!("{text}\\{{}}"))
            })),
            TEMPLATE_MID => {
                if let Some(Some((_, text))) = templates.last_mut() {
                    let part = t.text().strip_prefix('}').unwrap_or(t.text());
                    text.push_str(part.strip_suffix("\\{").unwrap_or(part));
                    text.push_str("\\{}");
                }
            }
            TEMPLATE_END => {
                if let Some(Some((first, mut text))) = templates.pop() {
                    text.push_str(t.text().strip_prefix('}').unwrap_or(t.text()));
                    blocks.push((first, text));
                }
            }
            _ => {}
        }
    }
    blocks.sort_by_key(|(t, _)| t.text_range().start());
    for (t, text) in blocks {
        let (inconsistent, trailing) =
            text_block_checks(&merapi_syntax::unicode::decode_unicode_escapes(&text));
        let at =
            merapi_span::Span::new(file, merapi_span::TextRange::empty(t.text_range().start()));
        let keys = if suppressible {
            [
                crate::lint_messages::INCONSISTENT_WHITE_SPACE_INDENTATION,
                crate::lint_messages::TRAILING_WHITE_SPACE_WILL_BE_REMOVED,
            ]
        } else {
            [
                crate::lint_messages::INCONSISTENT_WHITE_SPACE_INDENTATION_ROOT,
                crate::lint_messages::TRAILING_WHITE_SPACE_WILL_BE_REMOVED_ROOT,
            ]
        };
        for (on, key) in [(inconsistent, keys[0]), (trailing, keys[1])] {
            if on {
                out.push(Diagnostic::warning(key).lint("text-blocks").at(at));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_match_names() {
        for (bit, name) in [
            (UNCHECKED, "unchecked"),
            (RAWTYPES, "rawtypes"),
            (DEPRECATION, "deprecation"),
            (REMOVAL, "removal"),
            (OPTIONS, "options"),
            (MODULE, "module"),
            (INCUBATING, "incubating"),
            (PREVIEW, "preview"),
            (IDENTITY, "identity"),
        ] {
            assert_eq!(category_bit(name), bit, "{name}");
        }
        assert_eq!(category_bit("synchronization"), category_bit("identity"));
        assert_eq!(category_bit("all"), 0);
        assert!(!suppressible("options"));
    }
}
