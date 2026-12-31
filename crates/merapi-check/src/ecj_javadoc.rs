use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, MethodId, Nesting, Type};
use merapi_span::{Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxNode, SyntaxToken};

use crate::ecj_analyses::{Analysis, type_name_range};
use crate::ecj_doc_parser::{self, Argument, Doc, Param, Target, TypeName};
use crate::ecj_messages as em;
use crate::enter::Sources;
use crate::ir::ClassUnit;
use crate::unused::{header_end, method_id, overridden, trimmed_range};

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

#[derive(Clone, Copy, Default)]
pub struct MissingTags {
    pub enabled: bool,
    pub overriding: bool,
    pub type_parameters: bool,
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

fn name_of(node: &SyntaxNode) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == IDENT)
        .last()
}

fn type_parameter_names(decl: &SyntaxNode) -> Vec<SyntaxToken> {
    decl.children()
        .filter(|n| n.kind() == TYPE_PARAMETERS)
        .flat_map(|n| n.children())
        .filter_map(|n| ast::TypeParameter::cast(n)?.name())
        .collect()
}

fn overrides(modifiers: &SyntaxNode) -> bool {
    modifiers
        .children()
        .filter(|n| n.kind() == ANNOTATION)
        .filter_map(|a| a.children().next())
        .any(|n| {
            matches!(
                n.text().to_string().trim(),
                "Override" | "java.lang.Override"
            )
        })
}

fn dotted(nodes: impl Iterator<Item = SyntaxToken>) -> String {
    nodes
        .filter(|t| !t.kind().is_trivia())
        .map(|t| t.text().to_string())
        .collect()
}

pub fn missing_module_tags(sources: &Sources) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (index, file) in sources.files.iter().enumerate() {
        let info = file.path.file_name();
        if info.is_none_or(|name| name != "module-info.java") {
            continue;
        }
        let root = sources.root(index);
        let modules = root.syntax().children().filter(|n| n.kind() == MODULE_DECL);
        for module in modules {
            let Some(comment) = comment_of(&module).filter(|c| !c.text().starts_with("///")) else {
                continue;
            };
            let level = sources.options.source.min(255) as u8;
            let doc = ecj_doc_parser::parse(comment.text(), "", level);
            let directives = module
                .descendants()
                .filter(|n| matches!(n.kind(), USES_DIRECTIVE | PROVIDES_DIRECTIVE));
            for directive in directives {
                let uses = directive.kind() == USES_DIRECTIVE;
                let Some(service) = directive.children().next() else {
                    continue;
                };
                let tokens = service.descendants_with_tokens();
                let service = dotted(tokens.filter_map(|e| e.into_token()));
                let found = match uses {
                    true => &doc.uses,
                    false => &doc.provides,
                };
                let named = |t: &TypeName| {
                    let written: Vec<&str> = t.names.iter().map(|n| n.text.as_str()).collect();
                    let written = written.join(".");
                    written == service
                        || service.ends_with(&format!(".{written}"))
                        || written.ends_with(&format!(".{service}"))
                };
                if found.iter().any(named) {
                    continue;
                }
                let key = match uses {
                    true => em::JAVADOC_MISSING_USES,
                    false => em::JAVADOC_MISSING_PROVIDES,
                };
                let last = directive
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .filter(|t| !t.kind().is_trivia() && t.kind() != SEMICOLON)
                    .last();
                let start = trimmed_range(&directive).start();
                let end = last.map_or(start, |t| t.text_range().end());
                let range = TextRange::new(start, end);
                out.push(Diagnostic::warning(key).at(Span::new(file.file, range)));
            }
        }
    }
    out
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
        let sealed = self.sealed(&class);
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
            let Some(decl) = self
                .member(&class, m.pos)
                .filter(|d| comment_of(d).is_none())
            else {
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

    fn sealed(&self, class: &SyntaxNode) -> bool {
        let modifiers = class.children().find_map(ast::Modifiers::cast);
        modifiers.is_some_and(|m| m.has(SEALED_KW))
            || class
                .children()
                .filter(|n| n.kind() == ENUM_BODY)
                .flat_map(|b| b.children())
                .filter(|n| n.kind() == ENUM_CONSTANT)
                .any(|c| c.children().any(|n| n.kind() == CLASS_BODY))
    }

    fn document(&self, decl: &SyntaxNode, implicit: &str) -> Option<Doc> {
        let comment = comment_of(decl)?;
        if comment.text().starts_with("///") {
            return None;
        }
        let level = self.sources.options.source.min(255) as u8;
        Some(ecj_doc_parser::parse(comment.text(), implicit, level))
    }

    pub(crate) fn missing_tags(&mut self, unit: &ClassUnit, options: MissingTags) {
        let model = self.types.model;
        let (Some(class), Ok(info)) = (self.class_node(unit.class), model.complete(unit.class))
        else {
            return;
        };
        if self.tainted.unparsed.contains(&self.file) {
            return;
        }
        let simple = info.simple_name.to_string();
        let shown = |v: Visibility| v >= options.visibility;
        if let Some(doc) = self.document(&class, &simple) {
            if shown(Visibility::of(info.flags)) && (options.overriding || !self.sealed(&class)) {
                self.missing_params(&doc.type_params, type_parameter_names(&class));
            }
            let components = class.children().filter(|n| n.kind() == RECORD_HEADER);
            let components = components.flat_map(|h| h.children());
            let names: Vec<SyntaxToken> = components.filter_map(|c| name_of(&c)).collect();
            if shown(self.declared_visibility(unit.class)) {
                self.missing_params(&doc.params, names);
            }
        }
        let local = self.outermost_visibility(unit.class).is_none();
        for m in &unit.methods {
            let Some(decl) = self.member(&class, m.pos).filter(|_| !local) else {
                continue;
            };
            if !shown(Visibility::of(m.flags)) || decl.kind() == COMPACT_CONSTRUCTOR_DECL {
                continue;
            }
            let Some(doc) = self.document(&decl, &simple) else {
                continue;
            };
            let accessor =
                m.params.is_empty() && info.record_components.iter().any(|c| c.name == m.name);
            let id = method_id(model, unit, m).zip(self.types.mt);
            let overriding =
                accessor || id.is_some_and(|(id, mt)| overridden(model, mt, id) != (false, false));
            let instance = !m.flags.contains(Flags::STATIC);
            if overriding
                && (!options.overriding
                    || instance && !doc.inherited.is_empty()
                    || decl
                        .children()
                        .any(|c| c.kind() == MODIFIERS && overrides(&c)))
                || self.refers_to_super(&doc, unit, m, overriding && instance)
            {
                continue;
            }
            let parameters = decl.children().filter(|n| n.kind() == PARAMETER_LIST);
            let parameters = parameters.flat_map(|l| l.children());
            let names = parameters.filter(|p| p.kind() == PARAMETER);
            let names: Vec<SyntaxToken> = names.filter_map(|p| name_of(&p)).collect();
            self.missing_params(&doc.params, names);
            if options.type_parameters {
                self.missing_params(&doc.type_params, type_parameter_names(&decl));
            }
            if doc.returns.is_none()
                && !matches!(m.ret, Type::Void)
                && m.name.as_str() != "<init>"
                && !info.flags.contains(Flags::ANNOTATION)
                && let Some(ty) = decl.children().find(|n| ast::Type::can_cast(n.kind()))
            {
                let range = type_name_range(&ty);
                self.report(Diagnostic::warning(em::JAVADOC_MISSING_RETURN), range);
            }
            let clause = decl.children().find_map(ast::ThrowsClause::cast);
            let nodes: Vec<ast::Type> = clause.map(|c| c.types().collect()).unwrap_or_default();
            let mut thrown = m.throws.iter().peekable();
            for node in &nodes {
                let written = node.syntax().text().to_string();
                let simple = written
                    .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
                    .rfind(|s| !s.is_empty());
                let matches = thrown.peek().is_some_and(|ty| {
                    let shown = crate::unused::Short(model).short_type(ty);
                    let name = shown.rsplit('.').next().unwrap_or_default();
                    simple.is_some_and(|s| s.starts_with(name))
                });
                let ty = if matches {
                    match thrown.next() {
                        Some(ty) => ty,
                        None => continue,
                    }
                } else {
                    continue;
                };
                let variable = matches!(ty, Type::TypeVar(_));
                let shown = crate::unused::Short(model).short_type(ty);
                let name = shown.rsplit('.').next().unwrap_or_default().to_string();
                let named = |t: &TypeName| t.names.last().is_some_and(|n| n.text == name);
                if matches!(ty, Type::Error)
                    || matches!(ty, Type::Class(c)
                        if !self.types.is_subclass(c.class, self.types.syms.throwable))
                    || variable && !doc.throws.is_empty()
                    || doc.throws.iter().any(named)
                {
                    continue;
                }
                let d = Diagnostic::warning(em::JAVADOC_MISSING_THROWS).arg(name);
                self.report(d, trimmed_range(node.syntax()));
            }
        }
    }

    fn missing_params(&mut self, found: &[Param], declared: Vec<SyntaxToken>) {
        for name in declared {
            if !found.iter().any(|p| p.name.text == name.text()) {
                let d = Diagnostic::warning(em::JAVADOC_MISSING_PARAM).arg(name.text());
                self.report(d, name.text_range());
            }
        }
    }

    fn refers_to_super(
        &self,
        doc: &Doc,
        unit: &ClassUnit,
        m: &crate::ir::MethodUnit,
        overriding: bool,
    ) -> bool {
        let model = self.types.model;
        let Some(mt) = self.types.mt else {
            return false;
        };
        doc.references.iter().any(|r| {
            let (arguments, name) = match &r.target {
                Target::Method(name, arguments) if overriding && name.text == m.name.as_str() => {
                    (arguments, m.name.as_str())
                }
                Target::Constructor(_, arguments) if m.name.as_str() == "<init>" => {
                    (arguments, "<init>")
                }
                _ => return false,
            };
            let Some(receiver) = &r.receiver else {
                return false;
            };
            let current: Vec<Type> = m
                .params
                .iter()
                .map(|p| self.types.erasure(&m.locals[p.index()].ty))
                .collect();
            let site = mt.declared_type(unit.class);
            let supers = mt.closure(&site);
            let mut supers = supers.iter().filter_map(Type::class_id);
            supers.any(|sup| {
                let full = model.class_name(sup).as_str().replace(['/', '$'], ".");
                let written: Vec<&str> = receiver.names.iter().map(|n| n.text.as_str()).collect();
                let written = written.join(".");
                let same = full == written || full.ends_with(&format!(".{written}"));
                sup != unit.class
                    && same
                    && model.complete(sup).is_ok_and(|info| {
                        info.methods.iter().enumerate().any(|(i, o)| {
                            let id = MethodId {
                                class: sup,
                                index: i as u32,
                            };
                            let inherited = mt.method_type(&site, id);
                            o.name.as_str() == name
                                && o.params.len() == arguments.len()
                                && current.len() == arguments.len()
                                && inherited.params.len() == current.len()
                                && std::iter::zip(&o.params, arguments)
                                    .all(|(p, a)| self.same_written(p, a))
                                && std::iter::zip(&inherited.params, &current)
                                    .all(|(p, q)| self.types.erasure(p) == *q)
                        })
                    })
            })
        })
    }

    fn same_written(&self, declared: &Type, written: &Argument) -> bool {
        let mut element = declared;
        let mut dims = 0;
        while let Type::Array(e) = element {
            element = e;
            dims += 1;
        }
        let erased = self.types.erasure(element);
        let shown = crate::unused::Short(self.types.model).short_type(&erased);
        let shown = shown.split('<').next().unwrap_or_default();
        dims == written.dims
            && shown.rsplit('.').next() == written.ty.names.last().map(|n| n.text.as_str())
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
