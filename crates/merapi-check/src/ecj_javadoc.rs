use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, Nesting};
use merapi_span::{Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxNode, SyntaxToken};

use crate::ecj_analyses::Analysis;
use crate::ecj_messages as em;
use crate::enter::Sources;
use crate::ir::ClassUnit;
use crate::unused::{header_end, method_id, overridden};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Visibility {
    Private,
    Default,
    Protected,
    #[default]
    Public,
}

impl Visibility {
    pub fn named(name: &str) -> Visibility {
        match name {
            "private" => Visibility::Private,
            "default" => Visibility::Default,
            "protected" => Visibility::Protected,
            _ => Visibility::Public,
        }
    }

    fn of(flags: Flags) -> Visibility {
        match () {
            () if flags.contains(Flags::PUBLIC) => Visibility::Public,
            () if flags.contains(Flags::PROTECTED) => Visibility::Protected,
            () if flags.contains(Flags::PRIVATE) => Visibility::Private,
            () => Visibility::Default,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Visibility::Private => "private",
            Visibility::Default => "default",
            Visibility::Protected => "protected",
            Visibility::Public => "public",
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct MissingComments {
    pub enabled: bool,
    pub overriding: bool,
    pub visibility: Visibility,
}

pub(crate) fn comment_of(decl: &SyntaxNode) -> Option<SyntaxToken> {
    let modifiers = decl.children().find(|n| n.kind() == MODIFIERS);
    let annotated: Vec<TextRange> = modifiers
        .iter()
        .flat_map(|m| m.children())
        .filter(|n| n.kind() == ANNOTATION)
        .map(|n| n.text_range())
        .collect();
    let first = decl
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| {
            !t.kind().is_trivia() && !annotated.iter().any(|r| r.contains_range(t.text_range()))
        })?;
    std::iter::successors(first.prev_token(), |t| t.prev_token())
        .take_while(|t| {
            t.kind().is_trivia() || annotated.iter().any(|r| r.contains_range(t.text_range()))
        })
        .find(|t| t.kind() == DOC_COMMENT)
}

pub fn missing_module_comments(sources: &Sources) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (index, file) in sources.files.iter().enumerate() {
        let info = file.path.file_name();
        if info.is_none_or(|name| name != "module-info.java") {
            continue;
        }
        let root = sources.root(index);
        let modules = root.syntax().children().filter(|n| n.kind() == MODULE_DECL);
        for module in modules.filter(|m| comment_of(m).is_none()) {
            let tokens = module
                .descendants_with_tokens()
                .filter_map(|e| e.into_token());
            let tokens: Vec<_> = tokens.filter(|t| !t.kind().is_trivia()).collect();
            let body = tokens.iter().find(|t| t.kind() == L_BRACE);
            if let (Some(start), Some(body)) = (tokens.first(), body) {
                let range = TextRange::new(start.text_range().start(), body.text_range().start());
                out.push(
                    Diagnostic::warning(em::JAVADOC_MISSING)
                        .arg("module")
                        .at(Span::new(file.file, range)),
                );
            }
        }
    }
    out
}

impl Analysis<'_> {
    fn declared_visibility(&self, class: ClassId) -> Visibility {
        let modifiers = self
            .class_node(class)
            .and_then(|n| n.children().find_map(ast::Modifiers::cast));
        let has = |kind| modifiers.as_ref().is_some_and(|m| m.has(kind));
        match () {
            () if has(PUBLIC_KW) => Visibility::Public,
            () if has(PROTECTED_KW) => Visibility::Protected,
            () if has(PRIVATE_KW) => Visibility::Private,
            () => Visibility::Default,
        }
    }

    fn outermost_visibility(&self, class: ClassId) -> Option<Visibility> {
        let mut visibility = Visibility::Public;
        let mut current = class;
        loop {
            visibility = visibility.min(self.declared_visibility(current));
            match self.types.model.complete(current).ok()?.nesting {
                Nesting::TopLevel => return Some(visibility),
                Nesting::Member { outer } => current = outer,
                Nesting::Local { .. } | Nesting::Anonymous { .. } => return None,
            }
        }
    }

    pub(crate) fn missing_comments(&mut self, unit: &ClassUnit, options: MissingComments) {
        let model = self.types.model;
        let (Some(class), Some(around), Ok(info)) = (
            self.class_node(unit.class),
            self.outermost_visibility(unit.class),
            model.complete(unit.class),
        ) else {
            return;
        };
        if self.tainted.unparsed.contains(&self.file) {
            return;
        }
        let own = Visibility::of(info.flags);
        let enclosing = match info.nesting {
            Nesting::Member { outer } => self.outermost_visibility(outer),
            _ => None,
        };
        let modifiers = class.children().find_map(ast::Modifiers::cast);
        let sealed = modifiers.is_some_and(|m| m.has(SEALED_KW))
            || class
                .children()
                .filter(|n| n.kind() == ENUM_BODY)
                .flat_map(|b| b.children())
                .filter(|n| n.kind() == ENUM_CONSTANT)
                .any(|c| c.children().any(|n| n.kind() == CLASS_BODY));
        if comment_of(&class).is_none()
            && (options.overriding || !sealed)
            && let Some(name) = crate::check::ecj_type_name_range(&class)
        {
            self.missing_comment(own.min(enclosing.unwrap_or_default()), name, options);
        }
        let bodies = class
            .children()
            .filter(|n| matches!(n.kind(), CLASS_BODY | ENUM_BODY));
        for member in bodies.flat_map(|b| b.children()) {
            if !matches!(member.kind(), FIELD_DECL | ENUM_CONSTANT) {
                continue;
            }
            let field = member.kind() == FIELD_DECL;
            let documented = match class.kind() {
                RECORD_DECL if field && comment_of(&class).is_some() => continue,
                RECORD_DECL if field => false,
                _ => comment_of(&member).is_some(),
            };
            let constant = ast::EnumConstant::cast(member.clone()).and_then(|c| c.name());
            let fields: Vec<_> = ast::FieldDecl::cast(member)
                .map(|f| f.declarators().filter_map(|d| d.name()).collect())
                .unwrap_or_default();
            for name in constant.into_iter().chain(fields).skip(documented.into()) {
                let field = info.fields.iter().find(|f| f.name.as_str() == name.text());
                if let Some(field) = field {
                    let visibility = Visibility::of(field.flags).min(around);
                    self.missing_comment(visibility, name.text_range(), options);
                }
            }
        }
        for m in &unit.methods {
            let Some(decl) = self.member(m.pos).filter(|d| comment_of(d).is_none()) else {
                continue;
            };
            let overrides = || {
                let accessor =
                    m.params.is_empty() && info.record_components.iter().any(|c| c.name == m.name);
                if accessor {
                    return true;
                }
                let id = method_id(model, unit, m);
                let found = id.zip(self.types.mt);
                found.is_some_and(|(id, mt)| overridden(model, mt, id) != (false, false))
            };
            if !options.overriding && overrides() {
                continue;
            }
            let range = self.header(&decl, m.pos);
            self.missing_comment(Visibility::of(m.flags).min(around), range, options);
        }
    }

    pub(crate) fn header(&self, decl: &SyntaxNode, name: TextSize) -> TextRange {
        let token = self.root.token_at_offset(name).right_biased();
        let end = header_end(decl).or_else(|| token.map(|t| t.text_range().end()));
        TextRange::new(name, end.unwrap_or(name))
    }

    fn missing_comment(&mut self, found: Visibility, range: TextRange, options: MissingComments) {
        if found >= options.visibility {
            let d = Diagnostic::warning(em::JAVADOC_MISSING).arg(found.name());
            self.report(d, range);
        }
    }
}
