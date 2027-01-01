use merapi_diag::{Diagnostic, MessageKey};
use merapi_syntax::SyntaxKind;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::stack::{RED_ZONE, STACK_SEGMENT};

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

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut i = 0;
    while i < a.len() && i < b.len() && a[i] == b[i] {
        i += 1;
    }
    i == a.len() && i == b.len()
}

pub const fn index(name: &str) -> Option<usize> {
    let mut i = 0;
    while i < CATEGORIES.len() {
        let mut found = same(CATEGORIES[i].name, name);
        let mut alias = 0;
        while alias < CATEGORIES[i].aliases.len() {
            found |= same(CATEGORIES[i].aliases[alias], name);
            alias += 1;
        }
        if found {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub const fn category_bit(name: &str) -> LintSet {
    match index(name) {
        Some(i) => 1 << i,
        None => 0,
    }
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
pub const WITHIN_DEPRECATED: LintSet = 1 << 63;
pub const DEPRECATED_RECORD_COMPONENT: LintSet = 1 << 62;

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
    if *key == merapi_diag::messages::HOST_MESSAGE {
        return DiagFlags {
            mandatory: true,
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
        out |= WITHIN_DEPRECATED;
    }
    out
}

pub fn suppressions(mods: Option<&ast::Modifiers>) -> LintSet {
    let Some(mods) = mods else {
        return 0;
    };
    let green = mods.syntax().green();
    crate::enter::green_suppressions_node(&green)
}

pub fn variable_suppressions(mods: Option<&ast::Modifiers>) -> LintSet {
    let Some(mods) = mods else {
        return 0;
    };
    let green = mods.syntax().green();
    crate::enter::green_variable_suppressions_node(&green)
}

pub fn is_proprietary(model: &merapi_model::Model, class: merapi_model::ClassId) -> bool {
    !model.symbol_file_ignored()
        && (model.module_name(model.class_module(class)).as_str() == "jdk.unsupported"
            || model.is_internal_platform_package(model.package_name(model.class_package(class))))
        && matches!(
            model.source(class),
            merapi_model::ClassSource::Platform | merapi_model::ClassSource::Bytes(_)
        )
}

pub fn proprietary_warning(simple: &str, at: merapi_span::Span) -> Diagnostic {
    Diagnostic::warning(crate::lint_messages::SUN_PROPRIETARY)
        .arg(simple)
        .at(at)
}

pub fn suppression_ranges(green: &rowan::GreenNode) -> Vec<(merapi_span::TextRange, LintSet)> {
    use SyntaxKind::*;
    fn walk(
        green: &rowan::GreenNodeData,
        offset: merapi_span::TextSize,
        parent: Option<SyntaxKind>,
        parent_range: Option<merapi_span::TextRange>,
        out: &mut Vec<(merapi_span::TextRange, LintSet)>,
    ) {
        fn go(
            green: &rowan::GreenNodeData,
            offset: merapi_span::TextSize,
            parent: Option<SyntaxKind>,
            parent_range: Option<merapi_span::TextRange>,
            out: &mut Vec<(merapi_span::TextRange, LintSet)>,
            depth: u32,
        ) {
            if depth != 0 && depth & 0xff == 0 {
                stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || {
                    go_inner(green, offset, parent, parent_range, out, depth)
                });
                return;
            }
            go_inner(green, offset, parent, parent_range, out, depth);
        }
        fn go_inner(
            green: &rowan::GreenNodeData,
            offset: merapi_span::TextSize,
            parent: Option<SyntaxKind>,
            parent_range: Option<merapi_span::TextRange>,
            out: &mut Vec<(merapi_span::TextRange, LintSet)>,
            depth: u32,
        ) {
            let kind = SyntaxKind::from_raw(green.kind().0);
            let range = merapi_span::TextRange::at(offset, green.text_len());
            if kind == MODIFIERS {
                if let Some(parent) = parent
                    && let Some(parent_range) = parent_range
                {
                    let mut set = if matches!(
                        parent,
                        LOCAL_VAR_DECL
                            | PARAMETER
                            | RESOURCE
                            | CATCH_PARAMETER
                            | PACKAGE_DECL
                            | TYPE_PATTERN
                    ) {
                        crate::enter::green_variable_suppressions_node(green)
                    } else {
                        crate::enter::green_suppressions_node(green)
                    };
                    if parent == RECORD_COMPONENT && set & WITHIN_DEPRECATED != 0 {
                        set |= DEPRECATED_RECORD_COMPONENT;
                    }
                    if set != 0 {
                        out.push((parent_range, set));
                    }
                }
            } else if matches!(
                kind,
                CLASS_DECL
                    | INTERFACE_DECL
                    | ENUM_DECL
                    | RECORD_DECL
                    | ANNOTATION_TYPE_DECL
                    | FIELD_DECL
                    | METHOD_DECL
                    | CONSTRUCTOR_DECL
                    | ENUM_CONSTANT
            ) && crate::enter::green_javadoc_deprecated_node(green)
            {
                out.push((range, WITHIN_DEPRECATED));
            }
            let mut child_offset = offset;
            for child in green.children() {
                if let rowan::NodeOrToken::Node(node) = child {
                    go(node, child_offset, Some(kind), Some(range), out, depth + 1);
                }
                child_offset += child.text_len();
            }
        }
        go(green, offset, parent, parent_range, out, 0);
    }
    let mut out = Vec::new();
    walk(green, 0.into(), None, None, &mut out);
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
    let normalized: std::borrow::Cow<'_, str> = if content.contains('\r') {
        std::borrow::Cow::Owned(content.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        std::borrow::Cow::Borrowed(content)
    };
    let mut lines: Vec<&str> = normalized.split('\n').collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let last = lines.last().copied().unwrap_or("");
    let mut outdent = 0;
    if !opt_out {
        outdent = indent_of(last);
        for line in &lines {
            if !blank(line) {
                outdent = outdent.min(indent_of(line));
                if outdent == 0 {
                    break;
                }
            }
        }
    }
    let last_chars = last.chars().count();
    let start_bytes = last
        .char_indices()
        .nth(outdent.min(last_chars))
        .map_or(last.len(), |(i, _)| i);
    let start = &last[..start_bytes];
    let mut inconsistent = false;
    let mut trailing = false;
    for line in &lines {
        if !blank(line) && !line.starts_with(start) {
            inconsistent = true;
        }
        if outdent < line.chars().count() && line.chars().last().is_some_and(java_whitespace) {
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
    fn walk(
        green: &rowan::GreenNodeData,
        offset: merapi_span::TextSize,
        templates: &mut Vec<Option<(merapi_span::TextSize, String)>>,
        blocks: &mut Vec<(merapi_span::TextSize, String)>,
        depth: u32,
    ) {
        if depth != 0 && depth & 0xff == 0 {
            stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || {
                walk_inner(green, offset, templates, blocks, depth)
            });
            return;
        }
        walk_inner(green, offset, templates, blocks, depth);
    }
    fn walk_inner(
        green: &rowan::GreenNodeData,
        offset: merapi_span::TextSize,
        templates: &mut Vec<Option<(merapi_span::TextSize, String)>>,
        blocks: &mut Vec<(merapi_span::TextSize, String)>,
        depth: u32,
    ) {
        let mut pos = offset;
        for child in green.children() {
            match child {
                rowan::NodeOrToken::Node(node) => {
                    walk(node, pos, templates, blocks, depth + 1);
                }
                rowan::NodeOrToken::Token(token) => {
                    let kind = merapi_syntax::SyntaxKind::from_raw(token.kind().0);
                    let text = token.text();
                    match kind {
                        TEXT_BLOCK => blocks.push((pos, text.to_string())),
                        TEMPLATE_BEGIN => templates.push(text.starts_with("\"\"\"").then(|| {
                            let body = text.strip_suffix("\\{").unwrap_or(text);
                            (pos, format!("{body}\\{{}}"))
                        })),
                        TEMPLATE_MID => {
                            if let Some(Some((_, acc))) = templates.last_mut() {
                                let part = text.strip_prefix('}').unwrap_or(text);
                                acc.push_str(part.strip_suffix("\\{").unwrap_or(part));
                                acc.push_str("\\{}");
                            }
                        }
                        TEMPLATE_END => {
                            if let Some(Some((first, mut acc))) = templates.pop() {
                                acc.push_str(text.strip_prefix('}').unwrap_or(text));
                                blocks.push((first, acc));
                            }
                        }
                        _ => {}
                    }
                }
            }
            pos += child.text_len();
        }
    }
    let mut out = Vec::new();
    let mut templates: Vec<Option<(merapi_span::TextSize, String)>> = Vec::new();
    let mut blocks: Vec<(merapi_span::TextSize, String)> = Vec::new();
    let green = root.green();
    walk(
        &green,
        root.text_range().start(),
        &mut templates,
        &mut blocks,
        0,
    );
    blocks.sort_by_key(|(start, _)| *start);
    for (start, text) in blocks {
        let (inconsistent, trailing) =
            text_block_checks(&merapi_syntax::unicode::decode_unicode_escapes(&text));
        let at = merapi_span::Span::new(file, merapi_span::TextRange::empty(start));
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
