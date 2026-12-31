pub mod ast;
mod ecj_scan;
mod grammar;
pub mod lexer;
pub mod literals;
pub mod messages;
mod parser;
mod repair;
pub mod stack;
mod syntax_kind;
pub mod unicode;

use merapi_diag::{Diagnostic, MessageKey};
use merapi_span::{FileId, Span, TextRange, TextSize};

pub use lexer::{LexError, Lexed, tokenize};
pub use repair::{Repair, RepairPlace};
pub use syntax_kind::{
    JavaLanguage, KeywordMatch, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxNodeChildren,
    SyntaxToken,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub range: TextRange,
    pub key: MessageKey,
    pub args: Vec<String>,
}

impl SyntaxError {
    pub fn to_diagnostic(&self, file: FileId) -> Diagnostic {
        let mut diagnostic = Diagnostic::error(self.key).at(Span::new(file, self.range));
        diagnostic.args = self.args.clone();
        diagnostic
    }
}

#[derive(Clone, Debug)]
pub struct Parse {
    green: rowan::GreenNode,
    errors: Vec<SyntaxError>,
    depth: usize,
    load: usize,
    implicit_class: Option<TextSize>,
}

const DEEP_TREE: usize = 1000;

pub fn drop_deep_tree(green: rowan::GreenNode, depth: usize) {
    if depth > DEEP_TREE {
        let bytes = depth * 2048 + 1024 * 1024;
        stacker::maybe_grow(bytes, bytes, move || drop(green));
    } else {
        drop(green);
    }
}

fn empty_green() -> rowan::GreenNode {
    rowan::GreenNode::new(SyntaxKind::COMPILATION_UNIT.into(), std::iter::empty())
}

impl Drop for Parse {
    fn drop(&mut self) {
        if self.depth > DEEP_TREE && !self.is_too_deep() {
            let green = std::mem::replace(&mut self.green, empty_green());
            drop_deep_tree(green, self.depth);
        }
    }
}

impl Parse {
    fn too_deep(depth: usize) -> Parse {
        Parse {
            green: empty_green(),
            errors: Vec::new(),
            depth,
            load: depth,
            implicit_class: None,
        }
    }

    pub fn load(&self) -> usize {
        self.load
    }

    pub fn is_too_deep(&self) -> bool {
        self.depth > stack::MAX_DEPTH
    }

    pub fn green(&self) -> &rowan::GreenNode {
        &self.green
    }

    pub fn syntax_node(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    pub fn tree(&self) -> ast::CompilationUnit {
        ast::CompilationUnit::cast_root(self.syntax_node())
    }

    pub fn errors(&self) -> &[SyntaxError] {
        &self.errors
    }

    pub fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    pub fn diagnostics(&self, file: FileId) -> Vec<Diagnostic> {
        self.errors.iter().map(|e| e.to_diagnostic(file)).collect()
    }

    pub fn implicit_class_start(&self) -> Option<TextSize> {
        self.implicit_class
    }

    pub fn depth(&self) -> usize {
        self.depth
    }

    pub fn into_parts(mut self) -> (rowan::GreenNode, Vec<SyntaxError>, usize) {
        let green = std::mem::replace(&mut self.green, empty_green());
        let errors = std::mem::take(&mut self.errors);
        let depth = std::mem::take(&mut self.depth);
        (green, errors, depth)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParseOptions {
    pub module_info: bool,
    pub reject_module_decl: bool,
    pub no_yield_statements: bool,
    pub no_var_type: bool,
    pub no_records: bool,
    pub string_templates: bool,
    pub no_value_classes: bool,
    pub value_restricted: bool,
    pub source_level: u32,
    pub ecj: bool,
    pub restricted_array_bracket: bool,
    pub javac: u32,
    pub modified_locals: bool,
    pub no_line_doc_comments: bool,
}

impl ParseOptions {
    pub fn for_path(path: &std::path::Path) -> ParseOptions {
        ParseOptions {
            module_info: path.file_name().is_some_and(|n| n == "module-info.java"),
            reject_module_decl: false,
            no_yield_statements: false,
            no_var_type: false,
            no_records: false,
            string_templates: false,
            no_value_classes: false,
            value_restricted: false,
            source_level: 0,
            ecj: false,
            restricted_array_bracket: false,
            javac: 0,
            modified_locals: false,
            no_line_doc_comments: false,
        }
    }
}

pub fn parse(text: &str) -> Parse {
    parse_with(text, ParseOptions::default())
}

pub fn parse_with(text: &str, options: ParseOptions) -> Parse {
    let mut lexed =
        Lexed::with_templates_recycled(text, options.string_templates, options.javac, options.ecj);
    if options.ecj && lexed.has_errors() {
        lexed = Lexed::ecj(text, &[]);
    }
    let parse = parse_lexed(lexed, options);
    let digit = messages::ILLEGAL_DIGIT_IN_BINARY_LITERAL;
    if options.ecj && parse.errors.iter().any(|e| e.key == digit) {
        return parse_lexed(Lexed::ecj(text, &[]), options);
    }
    parse
}

pub fn parse_repaired(text: &str, mut options: ParseOptions, repairs: &[Repair]) -> Parse {
    options.modified_locals = true;
    let lexed = match options.ecj {
        true => Lexed::ecj(text, repairs),
        false => Lexed::repaired_with_javac(text, options.string_templates, repairs, options.javac),
    };
    parse_lexed(lexed, options)
}

fn parse_lexed(mut lexed: Lexed<'_>, options: ParseOptions) -> Parse {
    if !options.ecj {
        lexed.expose_unclosed_comment();
    }
    if options.no_line_doc_comments {
        lexed.disable_line_doc_comments();
    }
    if matches!(options.javac, 1..26) && !options.ecj && lexed.has_errors() {
        lexed.end_at_eoi();
    }
    let input = parser::Input::new(&lexed);
    let (events, parse_errors, implicit_class) = {
        let mut p = parser::Parser::new(&input, &lexed);
        p.module_info = options.module_info;
        p.reject_module_decl = options.reject_module_decl;
        p.no_yield_statements = options.no_yield_statements;
        p.no_var_type = options.no_var_type;
        p.no_records = options.no_records;
        p.string_templates = options.string_templates;
        p.no_value_classes = options.no_value_classes;
        p.value_restricted = options.value_restricted;
        p.source_level = options.source_level;
        p.ecj = options.ecj;
        p.restricted_array_bracket = options.restricted_array_bracket;
        p.javac = options.javac;
        p.modified_locals = options.modified_locals;
        grammar::compilation_unit(&mut p);
        if p.gave_up {
            return Parse::too_deep(stack::MAX_DEPTH + 1);
        }
        let events = std::mem::take(&mut p.events);
        (events, std::mem::take(&mut p.errors), p.implicit_class)
    };
    if matches!(options.javac, 1..22)
        && let Some((_, error)) = parse_errors.iter().find(|(_, e)| {
            e.key == messages::ILLEGAL_DIGIT_IN_OCTAL_LITERAL
                || e.key == messages::ILLEGAL_DIGIT_IN_BINARY_LITERAL
        })
        && lexed.split_literal(error.range.start().into())
    {
        return parse_lexed(lexed, options);
    }
    let lex_errors = lexed.take_errors();
    let deletions: Vec<TextRange> = parse_errors
        .iter()
        .filter(|(_, e)| e.key == messages::DELETE_TOKENS)
        .map(|(_, e)| e.range)
        .collect();
    let mut ordered: Vec<(u32, u8, SyntaxError)> = lex_errors
        .into_iter()
        .filter(|e| {
            e.key != messages::ILLEGAL_CHAR
                || !deletions
                    .iter()
                    .any(|d| d.start() <= e.range.start() && d.end() >= e.range.end())
        })
        .map(|e| {
            let offset: usize = e.range.start().into();
            let mut lo = 0;
            let mut hi = lexed.len();
            while lo < hi {
                let mid = (lo + hi) / 2;
                if lexed.text_start(mid) <= offset {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            let raw = lo.saturating_sub(1);
            let order = input.token_index_for_raw(raw) as u32;
            (
                order,
                0,
                SyntaxError {
                    range: e.range,
                    key: e.key,
                    args: e.args,
                },
            )
        })
        .collect();
    drop(input);
    let (green, depth, mut load) = parser::build_tree(&lexed, events);
    if options.ecj {
        load = depth + depth / 4;
    }
    lexed.recycle();
    if depth > stack::MAX_DEPTH {
        drop_deep_tree(green, stack::MAX_DEPTH);
        return Parse::too_deep(depth);
    }
    ordered.extend(parse_errors.into_iter().map(|(order, e)| (order, 1, e)));
    ordered.sort_by_key(|(order, source, _)| (*order, *source));
    let errors = ordered.into_iter().map(|(_, _, e)| e).collect();
    Parse {
        green,
        errors,
        depth,
        load,
        implicit_class,
    }
}

pub fn lexical(key: MessageKey) -> bool {
    use messages::*;
    [
        UNCLOSED_STR_LIT,
        UNCLOSED_CHAR_LIT,
        UNCLOSED_COMMENT,
        UNCLOSED_TEXT_BLOCK,
        ILLEGAL_ESC_CHAR,
        ILLEGAL_UNICODE_ESC,
        MALFORMED_FP_LIT,
        INVALID_HEX_NUMBER,
        INVALID_BINARY_NUMBER,
        ILLEGAL_UNDERSCORE,
    ]
    .contains(&key)
}

pub fn breaks_the_syntax(key: MessageKey) -> bool {
    key.ecj.starts_with("Syntax error")
        && key != messages::ILLEGAL_MODIFIERS
        && key != messages::TYPE_ANNOTATIONS_ILLEGAL_HERE
        && key != messages::ILLEGAL_MODIFIERS_FOR_ELIDED_TYPE
}

pub fn debug_tree(node: &SyntaxNode) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for event in node.preorder_with_tokens() {
        match event {
            rowan::WalkEvent::Enter(element) => {
                for _ in 0..depth {
                    out.push_str("  ");
                }
                match element {
                    rowan::NodeOrToken::Node(n) => {
                        out.push_str(&format!("{:?}@{:?}\n", n.kind(), n.text_range()));
                    }
                    rowan::NodeOrToken::Token(t) => {
                        out.push_str(&format!(
                            "{:?}@{:?} {:?}\n",
                            t.kind(),
                            t.text_range(),
                            t.text()
                        ));
                    }
                }
                depth += 1;
            }
            rowan::WalkEvent::Leave(_) => depth -= 1,
        }
    }
    out
}
