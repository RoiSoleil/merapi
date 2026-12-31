use std::cell::Cell;

use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{ClassId, Flags, MethodId, Nesting, Type};
use merapi_span::{Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::{SyntaxNode, SyntaxToken};

use crate::attr::Attr;
use crate::ecj_doc_parser::{
    self, Argument, Doc, Name, Param, Problem, Range, Reference, Target, TypeName,
};
use crate::ecj_javadoc::{Visibility, comment_of};
use crate::ecj_messages as em;
use crate::enter::Lookup;
use crate::generics::TypeOps;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Descriptions {
    None,
    #[default]
    Return,
    All,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct InvalidDocs {
    pub enabled: bool,
    pub tags: bool,
    pub deprecated: bool,
    pub hidden: bool,
    pub visibility: Visibility,
    pub descriptions: Descriptions,
}

#[derive(Clone)]
struct Context {
    node: SyntaxNode,
    base: usize,
    flags: Visibility,
    around: Visibility,
    clean: Cell<usize>,
    package: bool,
}

enum Found {
    Class(ClassId),
    Variable(Type),
    Primitive(Type),
    Package,
    Missing,
}

#[derive(Clone)]
struct Method {
    id: MethodId,
    params: Vec<Type>,
    declared: Vec<Type>,
    varargs: bool,
    flags: Flags,
}

fn in_declaration(kind: merapi_syntax::SyntaxKind) -> bool {
    matches!(
        kind,
        METHOD_DECL
            | CONSTRUCTOR_DECL
            | COMPACT_CONSTRUCTOR_DECL
            | FIELD_DECL
            | ENUM_CONSTANT
            | INITIALIZER
    )
}

impl Attr<'_, '_> {
    fn docs(&self) -> InvalidDocs {
        self.cx.sources.options.ecj.invalid_docs
    }

    fn doc_report(&mut self, cx: &Context, key: MessageKey, args: &[&str], range: Range) {
        let at = |i: usize| TextSize::from((cx.base + i) as u32);
        let range = TextRange::new(at(range.0), at(range.1.max(range.0) + 1));
        let mut d = Diagnostic::warning(key).at(Span::new(self.cx.file, range));
        d.args = args.iter().map(|a| a.to_string()).collect();
        self.diags.push(d);
    }

    fn doc_visible(&self, found: Visibility) -> bool {
        found >= self.docs().visibility
    }

    fn doc_reference_problem(
        &mut self,
        cx: &Context,
        key: MessageKey,
        args: &[&str],
        range: Range,
    ) {
        if self.docs().tags && self.doc_visible(cx.flags) {
            self.doc_report(cx, key, args, range);
        }
    }

    pub(crate) fn ecj_invalid_docs(&mut self) {
        let sources = self.cx.sources;
        let Some(class) = sources.class_node(self.cx.index) else {
            return;
        };
        let around = self.doc_type_visibility(&class);
        if !matches!(class.kind(), CLASS_BODY) {
            let flags = match self.cx.info.flags {
                f if f.contains(Flags::PUBLIC) => Visibility::Public,
                f if f.contains(Flags::PROTECTED) => Visibility::Protected,
                f if f.contains(Flags::PRIVATE) => Visibility::Private,
                _ => Visibility::Default,
            };
            self.invalid_doc(&class, flags, around, false);
        }
        let bodies = std::iter::once(class.clone())
            .chain(class.children())
            .filter(|n| matches!(n.kind(), CLASS_BODY | ENUM_BODY));
        for member in bodies.flat_map(|b| b.children().collect::<Vec<_>>()) {
            if in_declaration(member.kind()) {
                let flags = self.doc_member_visibility(&class, &member);
                self.invalid_doc(&member, flags, around, true);
            }
        }
    }

    fn doc_type_visibility(&self, class: &SyntaxNode) -> Visibility {
        let kind = |n: &SyntaxNode| crate::enter::class_decl_kind(n.kind());
        let mut types: Vec<SyntaxNode> = class.ancestors().filter(kind).collect();
        types.pop();
        types
            .iter()
            .map(|n| match n.ancestors().skip(1).find(kind) {
                Some(outer) => self.doc_member_visibility(&outer, n),
                None => written_visibility(n),
            })
            .min()
            .unwrap_or_default()
    }

    fn doc_member_visibility(&self, class: &SyntaxNode, member: &SyntaxNode) -> Visibility {
        let written = written_visibility(member);
        let interface = matches!(class.kind(), INTERFACE_DECL | ANNOTATION_TYPE_DECL);
        match member.kind() {
            ENUM_CONSTANT => Visibility::Public,
            CONSTRUCTOR_DECL if class.kind() == ENUM_DECL => Visibility::Private,
            _ if interface && written == Visibility::Default => Visibility::Public,
            _ => written,
        }
    }

    fn invalid_doc(
        &mut self,
        decl: &SyntaxNode,
        flags: Visibility,
        around: Visibility,
        member: bool,
    ) {
        let Some(comment) = comment_of(decl).filter(|c| !c.text().starts_with("///")) else {
            return;
        };
        let implicit = self.cx.info.simple_name.to_string();
        let implicit = match crate::enter::class_decl_kind(decl.kind()) {
            true => decl
                .ancestors()
                .skip(1)
                .find(|n| crate::enter::class_decl_kind(n.kind()))
                .and_then(ast::TypeDecl::cast)
                .and_then(|d| crate::enter::decl_name(&d))
                .map(|n| n.text().to_string())
                .or_else(|| {
                    let path = &self.cx.sources.files[self.cx.scope.file_index].path;
                    Some(path.file_stem()?.to_string_lossy().into_owned())
                })
                .unwrap_or_default(),
            false => implicit,
        };
        let level = self.cx.sources.options.source.min(255) as u8;
        let doc = ecj_doc_parser::parse(comment.text(), &implicit, level);
        let package = decl.kind() == PACKAGE_DECL;
        let (flags, around) = match package {
            true => (Visibility::Default, Visibility::Default),
            false => (flags, around),
        };
        let inner = decl
            .children()
            .filter(|n| n.kind() != MODIFIERS)
            .last()
            .unwrap_or_else(|| decl.clone());
        let cx = Context {
            node: inner,
            base: usize::from(comment.text_range().start()),
            flags,
            around: match member {
                true => around.min(flags),
                false => around,
            },
            clean: Cell::new(0),
            package,
        };
        self.doc_syntax(&cx, written_visibility(decl), &comment, &doc);
        let record = |n: SyntaxNode| n.kind() == RECORD_DECL;
        if decl.kind() == INITIALIZER
            || decl.kind() == FIELD_DECL && decl.ancestors().nth(2).is_some_and(record)
        {
            return;
        }
        for reference in &doc.references {
            self.doc_reference(&cx, decl, reference);
        }
        match decl.kind() {
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                self.doc_method(&cx, decl, &doc)
            }
            kind => {
                let class = crate::enter::class_decl_kind(kind);
                let record = kind == RECORD_DECL;
                for range in &doc.inherited {
                    self.doc_report(&cx, em::JAVADOC_UNEXPECTED_TAG, &[], *range);
                }
                if record {
                    let components = decl.children().filter(|n| n.kind() == RECORD_HEADER);
                    let components = components.flat_map(|h| h.children());
                    let names = components.filter_map(|c| last_name(&c)).collect();
                    self.doc_params(&cx, &doc.params, names);
                } else {
                    for param in &doc.params {
                        self.doc_report(&cx, em::JAVADOC_UNEXPECTED_TAG, &[], param.tag);
                    }
                }
                match class {
                    true => self.doc_type_params(&cx, decl, &doc.type_params),
                    false => {
                        for param in &doc.type_params {
                            self.doc_report(&cx, em::JAVADOC_UNEXPECTED_TAG, &[], param.tag);
                        }
                    }
                }
                if let Some((range, _)) = doc.returns {
                    self.doc_report(&cx, em::JAVADOC_UNEXPECTED_TAG, &[], range);
                }
                for name in &doc.throws {
                    self.doc_report(&cx, em::JAVADOC_UNEXPECTED_TAG, &[], name.tag);
                }
            }
        }
    }

    fn doc_syntax(&mut self, cx: &Context, written: Visibility, text: &SyntaxToken, doc: &Doc) {
        let options = self.docs();
        for &(problem, range) in &doc.problems {
            if problem.follows_visibility() && !self.doc_visible(written) {
                continue;
            }
            let (key, tags) = match problem {
                Problem::InvalidTag => (em::JAVADOC_INVALID_TAG, false),
                Problem::UnexpectedTag => (em::JAVADOC_UNEXPECTED_TAG, false),
                Problem::UnterminatedInlineTag => (em::JAVADOC_UNTERMINATED_TAG, false),
                Problem::MissingTagDescription | Problem::EmptyTag(_)
                    if options.descriptions != Descriptions::All =>
                {
                    continue;
                }
                Problem::MissingTagDescription => (em::JAVADOC_MISSING_DESCRIPTION, false),
                Problem::EmptyTag(name) => {
                    self.doc_report(cx, em::JAVADOC_EMPTY_TAG, &[name], range);
                    continue;
                }
                Problem::DuplicateReturn => (em::JAVADOC_DUPLICATE_RETURN, false),
                Problem::MissingParamName => (em::JAVADOC_MISSING_PARAM_NAME, true),
                Problem::InvalidParamName => (em::JAVADOC_INVALID_PARAM_NAME, false),
                Problem::InvalidParamTypeParameter => (em::JAVADOC_INVALID_TYPE_PARAM, false),
                Problem::MissingThrowsName => (em::JAVADOC_MISSING_THROWS_NAME, true),
                Problem::InvalidThrowsClass => (em::JAVADOC_INVALID_THROWS_CLASS, false),
                Problem::MissingUsesName => (em::JAVADOC_MISSING_USES_NAME, false),
                Problem::InvalidUsesClass => (em::JAVADOC_INVALID_USES, false),
                Problem::MissingProvidesName => (em::JAVADOC_MISSING_PROVIDES_NAME, false),
                Problem::InvalidProvidesClass => (em::JAVADOC_INVALID_PROVIDES, false),
                Problem::MissingReference => (em::JAVADOC_MISSING_REFERENCE, true),
                Problem::InvalidReference => (em::JAVADOC_INVALID_REFERENCE, false),
                Problem::InvalidUrlReference => (em::JAVADOC_INVALID_URL, false),
                Problem::InvalidHref => (em::JAVADOC_INVALID_HREF, false),
                Problem::InvalidArguments => (em::JAVADOC_INVALID_ARGUMENTS, false),
                Problem::MalformedReference => (em::JAVADOC_MALFORMED_REFERENCE, false),
                Problem::MissingHash => {
                    let bytes = text.text().as_bytes();
                    let end = (range.1 + 1).min(bytes.len());
                    let shown = String::from_utf8_lossy(&bytes[range.0..end]).into_owned();
                    self.doc_report(cx, em::JAVADOC_MISSING_HASH, &[&shown], range);
                    continue;
                }
                Problem::UnexpectedText => (em::JAVADOC_UNEXPECTED_TEXT, false),
                Problem::InvalidValueReference => (em::JAVADOC_INVALID_VALUE, true),
                Problem::InvalidMemberQualification => (em::JAVADOC_MEMBER_QUALIFICATION, true),
                Problem::InvalidSnippet => (em::JAVADOC_INVALID_SNIPPET, false),
            };
            if !tags || options.tags {
                self.doc_report(cx, key, &[], range);
            }
        }
    }

    fn doc_params(&mut self, cx: &Context, params: &[Param], declared: Vec<String>) {
        let mut seen: Vec<&str> = Vec::new();
        for param in params {
            let name = param.name.text.as_str();
            if !declared.iter().any(|d| d == name) {
                self.doc_reference_problem(
                    cx,
                    em::JAVADOC_UNDECLARED_PARAM,
                    &[name],
                    param.name.range,
                );
            } else if seen.contains(&name) {
                self.doc_reference_problem(
                    cx,
                    em::JAVADOC_DUPLICATE_PARAM,
                    &[name],
                    param.name.range,
                );
            } else {
                seen.push(name);
            }
        }
    }

    fn doc_type_params(&mut self, cx: &Context, decl: &SyntaxNode, params: &[Param]) {
        let entries: Vec<Option<String>> = decl
            .children()
            .filter(|n| n.kind() == TYPE_PARAMETERS)
            .flat_map(|n| n.children())
            .filter_map(ast::TypeParameter::cast)
            .map(|p| p.name().map(|t| t.text().to_string()))
            .collect();
        let malformed = entries.iter().any(Option::is_none);
        let method = matches!(
            decl.kind(),
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
        );
        let declared: Vec<String> = match malformed {
            true if method => Vec::new(),
            true => entries
                .iter()
                .take_while(|e| e.is_some())
                .flatten()
                .cloned()
                .collect(),
            false => entries.into_iter().flatten().collect(),
        };
        if declared.is_empty() {
            for param in params {
                self.doc_report(cx, em::JAVADOC_UNEXPECTED_TAG, &[], param.tag);
            }
            return;
        }
        let mut seen: Vec<&str> = Vec::new();
        for param in params {
            let name = param.name.text.as_str();
            let range = param.name.range;
            if declared.iter().any(|d| d == name) {
                match seen.contains(&name) {
                    true => {
                        self.doc_reference_problem(cx, em::JAVADOC_DUPLICATE_PARAM, &[name], range)
                    }
                    false => seen.push(name),
                }
                continue;
            }
            if malformed {
                self.doc_reference_problem(cx, em::JAVADOC_UNDEFINED_TYPE, &[name], range);
                continue;
            }
            let written = TypeName {
                module: Vec::new(),
                names: vec![param.name.clone()],
                tag: param.tag,
            };
            match self.doc_type(cx, &written, true) {
                Found::Missing | Found::Package => {}
                _ => self.doc_reference_problem(cx, em::JAVADOC_UNDECLARED_PARAM, &[name], range),
            }
        }
    }

    fn doc_method(&mut self, cx: &Context, decl: &SyntaxNode, doc: &Doc) {
        let parameters = decl.children().filter(|n| n.kind() == PARAMETER_LIST);
        let names: Vec<String> = match decl.kind() {
            COMPACT_CONSTRUCTOR_DECL => decl
                .ancestors()
                .find(|n| n.kind() == RECORD_DECL)
                .into_iter()
                .flat_map(|r| r.children())
                .filter(|n| n.kind() == RECORD_HEADER)
                .flat_map(|h| h.children())
                .filter_map(|c| last_name(&c))
                .collect(),
            _ => parameters
                .flat_map(|l| l.children())
                .filter(|p| p.kind() == PARAMETER)
                .filter_map(|p| last_name(&p))
                .collect(),
        };
        let id = self.doc_method_id(decl);
        if !doc.inherited.is_empty() {
            let accessor = decl.kind() == METHOD_DECL
                && names.is_empty()
                && ast::MethodDecl::cast(decl.clone())
                    .and_then(|d| d.name())
                    .is_some_and(|n| {
                        let components = &self.cx.info.record_components;
                        components.iter().any(|c| c.name.as_str() == n.text())
                    });
            let overriding = accessor
                || !ast::has_modifier(decl, STATIC_KW)
                    && id.zip(self.types().mt).is_some_and(|(id, mt)| {
                        crate::unused::overridden(self.model(), mt, id) != (false, false)
                    });
            if !overriding {
                for range in &doc.inherited {
                    self.doc_report(cx, em::JAVADOC_UNEXPECTED_TAG, &[], *range);
                }
            }
        }
        self.doc_params(cx, &doc.params, names);
        self.doc_type_params(cx, decl, &doc.type_params);
        if let Some((range, empty)) = doc.returns {
            let result = decl.children().find_map(ast::Type::cast);
            let returns = decl.kind() == METHOD_DECL
                && !matches!(result, None | Some(ast::Type::VoidType(_)));
            if !returns {
                self.doc_report(cx, em::JAVADOC_UNEXPECTED_TAG, &[], range);
            } else if empty
                && self.docs().descriptions != Descriptions::None
                && self.doc_visible(cx.flags)
            {
                self.doc_report(cx, em::JAVADOC_EMPTY_TAG, &["return"], range);
            }
        }
        self.doc_throws(cx, decl, id, doc);
    }

    fn doc_method_id(&self, decl: &SyntaxNode) -> Option<MethodId> {
        let index = self.cx.header.methods.iter().position(|m| {
            let crate::enter::MethodSource::Declared { member } = m else {
                return false;
            };
            let member = self.cx.members().get(*member);
            member.is_some_and(|m| m.syntax() == decl)
        })?;
        Some(MethodId {
            class: self.cx.class,
            index: index as u32,
        })
    }

    fn doc_throws(&mut self, cx: &Context, decl: &SyntaxNode, id: Option<MethodId>, doc: &Doc) {
        let thrown: Vec<Type> = id
            .and_then(|id| self.model().method(id).map(|m| m.throws.to_vec()))
            .unwrap_or_default();
        let _ = decl;
        let mut unmatched: Vec<Option<Type>> = thrown
            .iter()
            .map(|t| Some(self.types().erasure(t)))
            .collect();
        for name in &doc.throws {
            let class = match self.doc_type(cx, name, true) {
                Found::Class(class) => class,
                Found::Variable(ty) => {
                    let syms = self.syms();
                    let bound = self.types().erasure(&ty).class_id();
                    let unchecked = bound.is_some_and(|bound| {
                        [syms.runtime_exception, syms.error]
                            .iter()
                            .any(|c| self.types().is_subclass(bound, *c))
                    });
                    if !unchecked && !thrown.iter().any(|t| self.types().is_subtype(&ty, t)) {
                        self.doc_reference_problem(
                            cx,
                            em::JAVADOC_UNDECLARED_EXCEPTION,
                            &[&self.ecj_short_type(&ty)],
                            name.range(),
                        );
                    }
                    continue;
                }
                _ => continue,
            };
            let other = self.model().complete(class);
            if other.is_ok_and(|i| i.is_interface() || i.flags.contains(Flags::ENUM)) {
                continue;
            }
            let ty = Type::class(class);
            let same = |t: &&mut Option<Type>| t.as_ref().and_then(Type::class_id) == Some(class);
            if let Some(found) = unmatched.iter_mut().find(same) {
                *found = None;
                continue;
            }
            let syms = self.syms();
            let unchecked = [syms.runtime_exception, syms.error]
                .iter()
                .any(|c| self.types().is_subclass(class, *c));
            let allowed = thrown.iter().any(|t| self.types().is_subtype(&ty, t));
            if !unchecked && !allowed {
                let shown = self
                    .model()
                    .complete(class)
                    .map(|i| i.simple_name.to_string());
                let shown = shown.unwrap_or_default();
                self.doc_reference_problem(
                    cx,
                    em::JAVADOC_UNDECLARED_EXCEPTION,
                    &[&shown],
                    name.range(),
                );
            }
        }
    }

    fn doc_lookup(&self, cx: &Context, name: &str) -> Found {
        let parameter = cx.node.ancestors().take_while(|n| {
            matches!(n.kind(), METHOD_DECL | CONSTRUCTOR_DECL) || !in_declaration(n.kind())
        });
        for decl in parameter {
            if !matches!(decl.kind(), METHOD_DECL | CONSTRUCTOR_DECL) {
                continue;
            }
            let mut names = decl
                .children()
                .filter(|n| n.kind() == TYPE_PARAMETERS)
                .flat_map(|n| n.children())
                .filter_map(|n| ast::TypeParameter::cast(n)?.name());
            if names.any(|n| n.text() == name) {
                let info = self
                    .doc_method_id(&decl)
                    .and_then(|id| self.model().method(id));
                let var = info.and_then(|m| {
                    let named = |v: &&merapi_model::TypeVarId| {
                        self.model()
                            .type_var_info(**v)
                            .is_some_and(|i| i.name.as_str() == name)
                    };
                    m.type_params.iter().find(named).copied()
                });
                return var.map_or(Found::Missing, |v| Found::Variable(Type::TypeVar(v)));
            }
            break;
        }
        match self.cx.scope.lookup_type_in_scope(name, &cx.node) {
            Lookup::Found(class) => {
                self.doc_member_import(class);
                Found::Class(class)
            }
            Lookup::TypeVar(v, _) => Found::Variable(Type::TypeVar(v)),
            _ => self
                .doc_hidden_lookup(cx, name)
                .map_or(Found::Missing, Found::Class),
        }
    }

    fn doc_member_import(&self, class: ClassId) {
        let model = self.model();
        let Ok(info) = model.complete(class) else {
            return;
        };
        if !matches!(info.nesting, merapi_model::Nesting::Member { .. }) {
            return;
        }
        let (package, types, top) = self.doc_compound(class);
        if self.outermost(top) == self.outermost(self.cx.class) {
            return;
        }
        let full: Vec<&str> = package.iter().chain(&types).map(String::as_str).collect();
        let file_index = self.cx.scope.file_index;
        let file = self.cx.sources.files[file_index].file;
        for import in self.cx.sources.root(file_index).imports() {
            if import.is_static() {
                continue;
            }
            let Some(name) = import.name() else {
                continue;
            };
            let texts: Vec<String> = name
                .segments()
                .map(|t| ast::token_name(&t).to_string())
                .collect();
            let written: Vec<&str> = texts.iter().map(String::as_str).collect();
            let matched = if import.is_on_demand() {
                written.len() + 1 == full.len() && full[..written.len()] == written[..]
            } else {
                written == full
            };
            if !matched {
                continue;
            }
            let key = if import.is_on_demand() {
                crate::unused::ImportUse::OnDemand(merapi_span::Symbol::intern(&texts.join("/")))
            } else {
                crate::unused::ImportUse::Single(merapi_span::Symbol::intern(
                    written.last().copied().unwrap_or(""),
                ))
            };
            self.cx.sources.record_use(
                crate::unused::Used::Import(file, key),
                file,
                TextSize::from(0),
            );
            break;
        }
    }

    fn doc_hidden_lookup(&self, cx: &Context, name: &str) -> Option<ClassId> {
        let model = self.model();
        let sources = self.cx.sources;
        let file_index = self.cx.scope.file_index;
        for anc in cx.node.ancestors() {
            if let Some(idx) = sources.class_at(file_index, &anc)
                && let Some(class) =
                    sources.find_member_type_doc(model, sources.classes()[idx].id, name)
            {
                return Some(class);
            }
        }
        let scope = sources.scope(model, file_index);
        let file = &sources.files[file_index];
        for &(is_static, i) in &scope.star_order {
            let candidate = if is_static {
                sources.find_member_type_doc(model, scope.static_on_demand[i], name)
            } else {
                let package = scope.on_demand[i];
                match sources.find(model, file_index, package.as_str()) {
                    Some(owner) => sources.find_member_type_doc(model, owner, name),
                    None => {
                        sources.find(model, file_index, &format!("{}/{}", package.as_str(), name))
                    }
                }
            };
            let Some(class) = candidate else {
                continue;
            };
            if is_static && !sources.static_member_type(model, class) {
                continue;
            }
            if !self.site_class_accessible(class)
                || !sources.import_accessible(model, class, file.package, file.module)
            {
                return Some(class);
            }
        }
        None
    }

    fn doc_type(&mut self, cx: &Context, written: &TypeName, reports: bool) -> Found {
        let range = written.range();
        let names: Vec<&str> = written.names.iter().map(|n| n.text.as_str()).collect();
        let Some(first) = names.first() else {
            return Found::Package;
        };
        if names.len() == 1
            && let Some(primitive) = primitive(first)
        {
            return Found::Primitive(primitive);
        }
        let missing = |this: &mut Self, shown: &str| {
            if reports {
                this.doc_reference_problem(cx, em::JAVADOC_UNDEFINED_TYPE, &[shown], range);
            }
            Found::Missing
        };
        let mut at = 1;
        let mut class = match self.doc_lookup(cx, first) {
            Found::Class(class) => class,
            Found::Variable(ty) if names.len() == 1 => return Found::Variable(ty),
            Found::Variable(_) => return missing(self, &names[..2].join(".")),
            _ => {
                let mut found = None;
                let mut known = 0;
                for length in 1..=names.len() {
                    let package = names[..length].join("/");
                    if length > 1
                        && let Some(class) =
                            self.model().find_class(self.doc_file_module(), &package)
                    {
                        found = Some((class, length));
                        break;
                    }
                    if !self.doc_package(&package) {
                        break;
                    }
                    known = length;
                }
                match found {
                    Some((class, length)) => {
                        at = length;
                        class
                    }
                    None if known == names.len() => return Found::Package,
                    None => {
                        let module = names.join(".");
                        if self.doc_module(&module) {
                            return Found::Package;
                        }
                        return missing(self, &names[..=known.min(names.len() - 1)].join("."));
                    }
                }
            }
        };
        if !self.site_class_accessible(class) {
            if reports && self.docs().hidden {
                let shown = names[..at].join(".");
                self.doc_reference_problem(cx, em::JAVADOC_HIDDEN_TYPE, &[&shown], range);
            }
            return Found::Missing;
        }
        self.doc_deprecated_type(cx, class, (range.0, written.names[at - 1].range.1), reports);
        while at < names.len() {
            let sources = self.cx.sources;
            let Some(member) = sources.find_member_type_doc(self.model(), class, names[at]) else {
                return missing(self, &names[..=at].join("."));
            };
            class = member;
            at += 1;
            if !self.site_class_accessible(class) {
                if reports && self.docs().hidden {
                    let shown = names[..at].join(".");
                    self.doc_reference_problem(cx, em::JAVADOC_HIDDEN_TYPE, &[&shown], range);
                }
                return Found::Missing;
            }
            self.doc_deprecated_type(cx, class, (range.0, written.names[at - 1].range.1), reports);
        }
        Found::Class(class)
    }

    fn doc_file_module(&self) -> merapi_model::ModuleId {
        self.cx.sources.files[self.cx.scope.file_index].module
    }

    fn doc_package(&self, name: &str) -> bool {
        let sources = self.cx.sources;
        sources.package_reachable(self.model(), self.doc_file_module(), name)
            || sources.files.iter().any(|f| {
                let rest = f.package.as_str().strip_prefix(name);
                rest.is_some_and(|r| r.is_empty() || r.starts_with('/'))
            })
    }

    fn doc_module(&self, name: &str) -> bool {
        self.model().module(name).is_some()
    }

    fn doc_deprecated_type(&mut self, cx: &Context, class: ClassId, range: Range, reports: bool) {
        let options = self.docs();
        if !reports
            || !options.deprecated
            || !options.tags
            || !crate::ecj_deprecation::flagged(self.class_deprecation(class))
            || !self.doc_deprecation_counts(cx, class, self.class_deprecation(class), false)
            || !self.doc_visible(cx.flags)
        {
            return;
        }
        let ty = self.types().this_type(class);
        self.doc_report(
            cx,
            em::JAVADOC_DEPRECATED_TYPE,
            &[&self.ecj_short_type(&ty)],
            range,
        );
    }

    fn doc_raw(&self, class: ClassId) -> bool {
        let Ok(info) = self.model().complete(class) else {
            return false;
        };
        match info.nesting {
            Nesting::TopLevel => !info.type_params.is_empty(),
            Nesting::Member { outer } => {
                !info.flags.contains(Flags::STATIC) && !info.is_interface() && self.doc_raw(outer)
            }
            _ => false,
        }
    }

    fn doc_deprecation_counts(
        &self,
        cx: &Context,
        owner: ClassId,
        flags: Flags,
        raw: bool,
    ) -> bool {
        let everywhere = self.cx.sources.options.ecj.deprecation_everywhere
            || flags.contains(Flags::DEPRECATED_REMOVAL);
        let start = cx.node.text_range().start();
        (self.outermost(owner) != self.outermost(self.cx.class) || raw)
            && (everywhere || !self.ecj_inside_deprecated(start))
    }

    fn doc_compound(&self, class: ClassId) -> (Vec<String>, Vec<String>, ClassId) {
        let mut types = Vec::new();
        let mut current = class;
        while let Ok(info) = self.model().complete(current) {
            types.insert(0, info.simple_name.to_string());
            match info.nesting {
                Nesting::Member { outer } => current = outer,
                _ => break,
            }
        }
        let package = self
            .model()
            .package_name(self.model().class_package(current));
        let package = package.as_str().split('/').filter(|p| !p.is_empty());
        (package.map(str::to_string).collect(), types, current)
    }

    fn doc_verify(
        &mut self,
        cx: &Context,
        reference: Range,
        receiver: Option<&TypeName>,
        member: usize,
        class: ClassId,
        flags: Option<Flags>,
    ) {
        if self.diags.len() > cx.clean.get() {
            return;
        }
        let start = receiver.map_or(member, |r| r.range().0);
        let options = self.docs();
        let of = |f: Flags| match f {
            f if f.contains(Flags::PUBLIC) => Visibility::Public,
            f if f.contains(Flags::PROTECTED) => Visibility::Protected,
            f if f.contains(Flags::PRIVATE) => Visibility::Private,
            _ => Visibility::Default,
        };
        let owner = self
            .model()
            .complete(class)
            .map(|i| i.flags)
            .unwrap_or_default();
        let hides = |v: Visibility| v < options.visibility;
        let hidden = match flags.map(of) {
            Some(v) if hides(v) => Some((v, reference.1)),
            _ if hides(of(owner)) => {
                let end = match flags {
                    Some(_) => receiver.map_or(member, |r| r.range().1),
                    None => reference.1,
                };
                Some((of(owner), end))
            }
            _ => None,
        };
        if let Some((found, end)) = hidden {
            if options.tags && options.hidden && !hides(cx.around) {
                let args = [options.visibility.name(), found.name()];
                self.doc_report(cx, em::JAVADOC_HIDDEN_REFERENCE, &args, (start, end));
            }
            return;
        }
        let Some(receiver) = receiver else {
            return;
        };
        self.doc_member_type(cx, receiver, class);
        if cx.package && receiver.names.len() == 1 && !self.doc_compound(class).0.is_empty() {
            self.doc_report(cx, em::JAVADOC_INVALID_REFERENCE, &[], receiver.range());
        }
    }

    fn doc_member_type(&mut self, cx: &Context, receiver: &TypeName, class: ClassId) {
        let nested = self
            .model()
            .complete(class)
            .is_ok_and(|i| matches!(i.nesting, Nesting::Member { .. }));
        if !nested {
            return;
        }
        let (package, types, top) = self.doc_compound(class);
        let same_unit = self.outermost(top) == self.outermost(self.cx.class);
        let valid = if receiver.names.len() == 1 {
            same_unit || self.doc_imports(&package, &types)
        } else if same_unit {
            true
        } else {
            let written: Vec<&str> = receiver.names.iter().map(|n| n.text.as_str()).collect();
            let full: Vec<&str> = package.iter().chain(&types).map(String::as_str).collect();
            let same_package =
                self.model().class_package(top) == self.model().class_package(self.cx.class);
            written == full || same_package && written == types
        };
        if !valid {
            self.doc_reference_problem(cx, em::JAVADOC_MEMBER_QUALIFICATION, &[], receiver.range());
        }
    }

    fn doc_imports(&self, package: &[String], types: &[String]) -> bool {
        let full: Vec<&str> = package.iter().chain(types).map(String::as_str).collect();
        let full_name = full.join(".");
        let prefix = full[..full.len() - 1].join(".");
        let root = self.cx.sources.root(self.cx.scope.file_index);
        root.syntax()
            .children()
            .filter(|n| n.kind() == IMPORT_DECL)
            .any(|n| {
                let written: String = n
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .filter(|t| {
                        !t.kind().is_trivia()
                            && !matches!(t.kind(), IMPORT_KW | STATIC_KW | SEMICOLON)
                    })
                    .map(|t| t.text().to_string())
                    .collect();
                match written.strip_suffix(".*") {
                    Some(on_demand) => on_demand == prefix,
                    None => written == full_name,
                }
            })
    }

    fn doc_reference(&mut self, cx: &Context, decl: &SyntaxNode, reference: &Reference) {
        if reference
            .receiver
            .as_ref()
            .is_some_and(|r| !r.module.is_empty())
        {
            return;
        }
        cx.clean.set(self.diags.len());
        let receiver = match &reference.receiver {
            None => Found::Class(self.cx.class),
            Some(written) => self.doc_type(cx, written, true),
        };
        let written = reference.receiver.as_ref();
        match &reference.target {
            Target::Type => match receiver {
                Found::Class(class) => {
                    self.doc_verify(cx, reference.range, written, reference.member, class, None)
                }
                Found::Variable(_) => {
                    self.doc_report(cx, em::JAVADOC_INVALID_REFERENCE, &[], reference.range)
                }
                _ => {}
            },
            Target::Field(name) => {
                if let Found::Class(class) = receiver {
                    self.doc_field(cx, reference, class, name);
                }
            }
            Target::Method(name, arguments) => {
                self.doc_call(cx, decl, reference, receiver, name, arguments, None)
            }
            Target::Constructor(names, arguments) => {
                let Some(last) = names.last() else {
                    return;
                };
                self.doc_call(
                    cx,
                    decl,
                    reference,
                    receiver,
                    last,
                    arguments,
                    Some(names.len()),
                )
            }
        }
    }

    fn doc_value_problem(&mut self, cx: &Context, range: Range) {
        let clean = self.diags.len() == cx.clean.get();
        self.doc_reference_problem(cx, em::JAVADOC_INVALID_VALUE, &[], range);
        if clean {
            cx.clean.set(self.diags.len());
        }
    }

    fn doc_enclosing(&self, class: ClassId) -> Option<ClassId> {
        match self.model().complete(class).ok()?.nesting {
            Nesting::Member { outer } => Some(outer),
            Nesting::Local { enclosing } | Nesting::Anonymous { enclosing } => Some(enclosing),
            Nesting::TopLevel => None,
        }
    }

    fn doc_field(&mut self, cx: &Context, reference: &Reference, class: ClassId, name: &Name) {
        let mut around = Some(class);
        let mut hidden = None;
        while let Some(c) = around {
            let (found, inaccessible) = self.lookup_accessible_field(c, &name.text, c);
            if let merapi_model::FieldLookup::Found(id)
            | merapi_model::FieldLookup::Ambiguous(id, _) = found
            {
                let Some(field) = self.model().field(id) else {
                    return;
                };
                let flags = field.flags;
                if reference.value && !flags.contains(Flags::STATIC) {
                    self.doc_value_problem(cx, name.range);
                }
                let options = self.docs();
                if options.deprecated
                    && options.tags
                    && crate::ecj_deprecation::flagged(flags)
                    && self.doc_deprecation_counts(cx, id.class, flags, self.doc_raw(class))
                    && self.doc_visible(cx.flags)
                {
                    let owner = self.ecj_short_type(&self.types().this_type(id.class));
                    let args = [owner.as_str(), name.text.as_str()];
                    self.doc_report(cx, em::JAVADOC_DEPRECATED_FIELD, &args, name.range);
                    return;
                }
                self.doc_verify(
                    cx,
                    reference.range,
                    reference.receiver.as_ref(),
                    reference.member,
                    class,
                    Some(flags),
                );
                return;
            }
            hidden = hidden.or(inaccessible);
            around = match reference.receiver {
                None => self.doc_enclosing(c),
                Some(_) => None,
            };
        }
        let mut around = Some(class);
        while let Some(c) = around {
            if !self.doc_methods(c, &name.text).is_empty() || self.doc_named(c, &name.text) {
                if reference.value {
                    self.doc_reference_problem(cx, em::JAVADOC_INVALID_VALUE, &[], name.range);
                }
                return;
            }
            around = match reference.receiver {
                None => self.doc_enclosing(c),
                Some(_) => None,
            };
        }
        if reference.receiver.is_none()
            && let Some(field) = self.doc_static_import(&name.text)
        {
            if reference.value && !field {
                self.doc_reference_problem(cx, em::JAVADOC_INVALID_VALUE, &[], name.range);
            }
            return;
        }
        if hidden.is_some() {
            if self.docs().hidden {
                let args = [name.text.as_str()];
                self.doc_reference_problem(cx, em::JAVADOC_HIDDEN_FIELD, &args, name.range);
            }
            return;
        }
        let args = [name.text.as_str()];
        self.doc_reference_problem(cx, em::JAVADOC_UNDEFINED_FIELD, &args, name.range);
    }

    fn doc_static_import(&self, name: &str) -> Option<bool> {
        let scope = self
            .cx
            .sources
            .scope(self.model(), self.cx.scope.file_index);
        let single = scope
            .static_single
            .iter()
            .filter(|(_, n)| n.as_str() == name);
        let owners = single
            .map(|(class, _)| class)
            .chain(&scope.static_on_demand);
        owners.copied().find_map(|class| {
            let (field, _) = self.lookup_accessible_field(class, name, class);
            match field {
                merapi_model::FieldLookup::Found(_) | merapi_model::FieldLookup::Ambiguous(..) => {
                    Some(true)
                }
                _ => (!self.doc_methods(class, name).is_empty()).then_some(false),
            }
        })
    }

    fn doc_named(&self, class: ClassId, name: &str) -> bool {
        self.model()
            .complete(class)
            .is_ok_and(|i| i.simple_name.as_str() == name)
    }

    fn doc_raw_class(&self, class: ClassId) -> Type {
        fn strip(t: &Type) -> Type {
            match t {
                Type::Class(c) => {
                    Type::parameterized(c.class, Vec::new(), c.outer.as_ref().map(strip))
                }
                _ => t.clone(),
            }
        }
        strip(&self.model().declared_type(class))
    }

    fn doc_erase_class_vars(&self, t: &Type) -> Type {
        self.doc_erase_vars(t, false)
    }

    fn doc_erase_raw_vars(&self, t: &Type) -> Type {
        self.doc_erase_vars(t, true)
    }

    fn doc_erase_vars(&self, t: &Type, methods: bool) -> Type {
        match t {
            Type::TypeVar(v)
                if methods
                    || self.model().type_var_info(*v).is_some_and(|i| {
                        matches!(i.owner, merapi_model::TypeVarOwner::Class(_))
                    }) =>
            {
                self.types().erasure(t)
            }
            Type::Array(e) => Type::array(self.doc_erase_vars(e, methods)),
            Type::Wildcard(w) => Type::Wildcard(std::sync::Arc::new(match &**w {
                merapi_model::Wildcard::Unbounded => merapi_model::Wildcard::Unbounded,
                merapi_model::Wildcard::Extends(b) => {
                    merapi_model::Wildcard::Extends(self.doc_erase_vars(b, methods))
                }
                merapi_model::Wildcard::Super(b) => {
                    merapi_model::Wildcard::Super(self.doc_erase_vars(b, methods))
                }
            })),
            Type::Class(c) => Type::parameterized(
                c.class,
                c.args
                    .iter()
                    .map(|a| self.doc_erase_vars(a, methods))
                    .collect(),
                c.outer.as_ref().map(|o| self.doc_erase_vars(o, methods)),
            ),
            _ => t.clone(),
        }
    }

    fn doc_methods(&self, class: ClassId, name: &str) -> Vec<Method> {
        let mut out: Vec<Method> = Vec::new();
        let Some(mt) = self.types().mt else {
            return out;
        };
        let constructors = name == "<init>";
        let declared = mt.declared_type(class);
        let site = declared.clone();
        let raw = self.types().is_generic(class);
        let mut supers: Vec<ClassId> = match constructors {
            true => vec![class],
            false => mt
                .closure(&declared)
                .iter()
                .filter_map(Type::class_id)
                .collect(),
        };
        let interface = |c: ClassId| self.model().complete(c).is_ok_and(|i| i.is_interface());
        supers.sort_by_key(|c| interface(*c) && *c != class);
        if interface(class) && !constructors {
            supers.push(self.model().object_class());
        }
        for sup in supers {
            let Ok(info) = self.model().complete(sup) else {
                continue;
            };
            for (i, m) in info.methods.iter().enumerate() {
                if m.name.as_str() != name || m.flags.contains(Flags::SYNTHETIC) {
                    continue;
                }
                let id = MethodId {
                    class: sup,
                    index: i as u32,
                };
                let params_raw: Vec<Type> = match constructors {
                    true => m.params.to_vec(),
                    false => mt.method_type(&site, id).params.to_vec(),
                };
                let shown: Vec<Type> = params_raw
                    .iter()
                    .map(|p| match raw {
                        true => self.doc_erase_raw_vars(p),
                        false => self.doc_erase_class_vars(p),
                    })
                    .collect();
                let params: Vec<Type> = shown.iter().map(|p| self.types().erasure(p)).collect();
                if out.iter().any(|o| o.params == params) {
                    continue;
                }
                out.push(Method {
                    id,
                    declared: shown,
                    params,
                    varargs: m.is_varargs(),
                    flags: m.flags,
                });
            }
        }
        out
    }

    fn doc_argument(&mut self, cx: &Context, argument: &Argument) -> Option<Type> {
        let before = self.diags.len();
        let found = self.doc_type(cx, &argument.ty, true);
        let dims = "[]".repeat(argument.dims);
        if argument.dims > 0
            && self.diags.len() > before
            && self
                .diags
                .last()
                .is_some_and(|d| d.key == em::JAVADOC_UNDEFINED_TYPE)
            && let Some(last) = self.diags.last_mut()
        {
            for arg in &mut last.args {
                arg.push_str(&dims);
            }
        }
        let mut ty = match found {
            Found::Class(class) => {
                if argument.ty.names.len() > 1
                    && let Some(last) = self.diags.last().filter(|_| self.diags.len() > before)
                    && last.key == em::JAVADOC_DEPRECATED_TYPE
                    && crate::ecj_deprecation::flagged(self.class_deprecation(class))
                {
                    let mut again = last.clone();
                    again.args = vec![self.ecj_short_type(&Type::class(class))];
                    self.diags.push(again);
                }
                let (package, types, _) = self.doc_compound(class);
                let written = argument.ty.names.len();
                if written > 1
                    && types.len() > 1
                    && written != types.len()
                    && written != types.len() + package.len()
                {
                    self.doc_reference_problem(
                        cx,
                        em::JAVADOC_MEMBER_QUALIFICATION,
                        &[],
                        argument.ty.range(),
                    );
                }
                Type::class(class)
            }
            Found::Variable(ty) | Found::Primitive(ty) => ty,
            Found::Package => {
                let shown: Vec<&str> = argument.ty.names.iter().map(|n| n.text.as_str()).collect();
                if self.diags.len() == before {
                    let shown = format!("{}{}", shown.join("."), dims);
                    self.doc_reference_problem(
                        cx,
                        em::JAVADOC_UNDEFINED_TYPE,
                        &[&shown],
                        argument.ty.range(),
                    );
                }
                return None;
            }
            Found::Missing => return None,
        };
        for _ in 0..argument.dims {
            ty = Type::Array(std::sync::Arc::new(ty));
        }
        Some(ty)
    }

    fn doc_accessible(&self, m: &Method, site: ClassId) -> bool {
        let site = match self.types().is_subclass(self.cx.class, site)
            && m.flags.contains(Flags::PROTECTED)
        {
            true => self.cx.class,
            false => site,
        };
        self.accessible(m.id.class, m.flags, site)
    }

    fn doc_inferred(&self, m: &Method, arguments: &[Type]) -> Vec<Type> {
        let vars = self.model().method(m.id).map(|i| i.type_params.to_vec());
        let vars = vars.unwrap_or_default();
        let applicable = m.params.len() == arguments.len()
            && std::iter::zip(arguments, &m.params).all(|(a, p)| self.doc_accepts(a, p));
        let Some(mt) = self.types().mt.filter(|_| applicable && !vars.is_empty()) else {
            return m.declared.clone();
        };
        let from: Vec<Type> = vars.into_iter().map(Type::TypeVar).collect();
        let inferred = |v: &Type| {
            let given = m.declared.iter().position(|p| p == v);
            given.map_or_else(|| self.types().erasure(v), |i| arguments[i].clone())
        };
        let to: Vec<Type> = from.iter().map(inferred).collect();
        mt.subst_all(&m.declared, &from, &to)
    }

    fn doc_accepts(&self, argument: &Type, parameter: &Type) -> bool {
        if let Type::Primitive(p) = argument
            && !matches!(parameter, Type::Primitive(_))
        {
            return self.types().is_subtype(&self.syms().boxed(*p), parameter);
        }
        self.types().is_subtype(argument, parameter)
    }

    fn doc_closest(&self, methods: &[Method], arguments: &[Type]) -> usize {
        let applicable = |m: &Method| {
            m.params.len() == arguments.len()
                && std::iter::zip(arguments, &m.params).all(|(a, p)| self.doc_accepts(a, p))
        };
        if let Some(found) = methods.iter().position(applicable) {
            return found;
        }
        let applicable_varargs = |m: &Method| {
            if !m.varargs || arguments.len() + 1 < m.params.len() {
                return false;
            }
            let fixed = m.params.len().saturating_sub(1);
            if arguments.len() < fixed
                || !std::iter::zip(&arguments[..fixed], &m.params[..fixed])
                    .all(|(a, p)| self.doc_accepts(a, p))
            {
                return false;
            }
            let Some(last) = m.params.last() else {
                return false;
            };
            if arguments.len() == m.params.len()
                && self.doc_accepts(&arguments[arguments.len() - 1], last)
            {
                return true;
            }
            if let Type::Array(element) = last {
                arguments[fixed..]
                    .iter()
                    .all(|a| self.doc_accepts(a, element))
            } else {
                false
            }
        };
        let mut best_varargs = None;
        for (i, m) in methods.iter().enumerate() {
            if !applicable_varargs(m) {
                continue;
            }
            best_varargs = match best_varargs {
                None => Some(i),
                Some(best) => {
                    let more = self.doc_more_specific(m, &methods[best], arguments);
                    let reverse = self.doc_more_specific(&methods[best], m, arguments);
                    match more && !reverse {
                        true => Some(i),
                        false => Some(best),
                    }
                }
            };
        }
        if let Some(found) = best_varargs {
            return found;
        }
        let mut best = 0;
        let mut best_matches = -1i32;
        for (i, m) in methods.iter().enumerate() {
            let mut matches = 0;
            for (a, argument) in arguments.iter().enumerate() {
                if (a.saturating_sub(1)..=a).any(|p| m.params.get(p) == Some(argument)) {
                    matches += 1;
                }
            }
            if matches < best_matches {
                continue;
            }
            let distance = |length: usize| match length < arguments.len() {
                true => 2 * (arguments.len() - length),
                false => length - arguments.len(),
            };
            if matches == best_matches
                && distance(m.params.len()) >= distance(methods[best].params.len())
            {
                continue;
            }
            best_matches = matches;
            best = i;
        }
        best
    }

    fn doc_effective_param<'a>(&self, m: &'a Method, i: usize) -> Option<&'a Type> {
        if m.varargs {
            let last = m.declared.len().checked_sub(1)?;
            if i >= last {
                return match m.declared.get(last)? {
                    Type::Array(element) => Some(element),
                    other => Some(other),
                };
            }
        }
        m.declared.get(i)
    }

    fn doc_vararg_element<'a>(&self, m: &'a Method) -> Option<&'a Type> {
        match m.declared.last()? {
            Type::Array(element) => Some(element),
            _ => None,
        }
    }

    fn doc_more_specific(&self, a: &Method, b: &Method, arguments: &[Type]) -> bool {
        for (i, _) in arguments.iter().enumerate() {
            match (
                self.doc_effective_param(a, i),
                self.doc_effective_param(b, i),
            ) {
                (Some(s), Some(t)) if s != t => {
                    if !self.types().is_subtype(s, t) {
                        return false;
                    }
                }
                (Some(_), None) => {}
                (None, Some(_)) => return false,
                _ => {}
            }
        }
        if a.varargs
            && b.varargs
            && let (Some(ea), Some(eb)) = (self.doc_vararg_element(a), self.doc_vararg_element(b))
            && ea != eb
            && self.types().is_subtype(eb, ea)
        {
            return false;
        }
        true
    }

    fn doc_params_shown(&self, params: &[Type], varargs: bool) -> String {
        let last = params.len().wrapping_sub(1);
        let shown: Vec<String> = params
            .iter()
            .enumerate()
            .map(|(i, p)| match p {
                Type::Array(e) if varargs && i == last => {
                    format!("{}...", self.ecj_short_type(e))
                }
                _ => self.ecj_short_type(p),
            })
            .collect();
        shown.join(", ")
    }

    #[allow(clippy::too_many_arguments)]
    fn doc_call(
        &mut self,
        cx: &Context,
        decl: &SyntaxNode,
        reference: &Reference,
        receiver: Found,
        name: &Name,
        arguments: &[Argument],
        constructor: Option<usize>,
    ) {
        let _ = decl;
        let mut types = Vec::new();
        let mut failed = false;
        for argument in arguments {
            match self.doc_argument(cx, argument) {
                Some(ty) => types.push(ty),
                None => failed = true,
            }
        }
        let Found::Class(class) = receiver else {
            return;
        };
        if failed {
            return;
        }
        let variable = types.iter().any(|t| matches!(t, Type::TypeVar(_)));
        let erased: Vec<Type> = types.iter().map(|t| self.types().erasure(t)).collect();
        let shown = self.doc_params_shown(&types, false);
        let selector = match constructor {
            Some(_) => "<init>",
            None => name.text.as_str(),
        };
        let exact = |ms: &[Method], this: &Self, site: ClassId| {
            ms.iter()
                .position(|m| m.params == erased && this.doc_accessible(m, site))
        };
        let first = self.doc_methods(class, selector);
        let mut methods = self.doc_methods(class, selector);
        let mut found = exact(&methods, self, class);
        let mut around = self.doc_enclosing(class);
        while found.is_none()
            && let Some(outer) = around
        {
            let selector = match constructor {
                Some(_) => "<init>",
                None => selector,
            };
            let others = self.doc_methods(outer, selector);
            if let Some(i) = exact(&others, self, outer) {
                methods = others;
                found = Some(i);
            }
            around = self.doc_enclosing(outer);
        }
        if found.is_none() {
            let mut around = Some(class);
            while let Some(c) = around {
                if self.doc_named(c, &name.text) {
                    let other = match constructor {
                        Some(_) => name.text.as_str(),
                        None => "<init>",
                    };
                    let others = self.doc_methods(c, other);
                    if let Some(i) = exact(&others, self, c) {
                        methods = others;
                        found = Some(i);
                        break;
                    }
                }
                around = self.doc_enclosing(c);
            }
        }
        let generic = !self.types().type_params(class).is_empty();
        if found.is_none() && constructor.is_some() && !generic {
            let accepts = |m: &Method| {
                m.params.len() == erased.len()
                    && self.doc_accessible(m, class)
                    && std::iter::zip(&erased, &m.params).all(|(a, p)| self.doc_accepts(a, p))
            };
            found = first.iter().position(accepts);
            if found.is_some() {
                methods = self.doc_methods(class, selector);
            }
        }
        let owner = |this: &Self, c: ClassId| this.ecj_short_type(&this.doc_raw_class(c));
        let Some(index) = found.filter(|_| !variable) else {
            let range = reference.range;
            if constructor.is_some() {
                let hidden = first.iter().any(|m| m.params == erased);
                let args = [owner(self, class), shown];
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                match hidden && !variable {
                    true if self.docs().hidden => {
                        self.doc_reference_problem(cx, em::JAVADOC_HIDDEN_CONSTRUCTOR, &args, range)
                    }
                    true => {}
                    false => self.doc_reference_problem(
                        cx,
                        em::JAVADOC_UNDEFINED_CONSTRUCTOR,
                        &args,
                        range,
                    ),
                }
                return;
            }
            let range = name.range;
            if first.is_empty() {
                let args = [owner(self, class), name.text.clone(), shown];
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                self.doc_reference_problem(cx, em::JAVADOC_UNDEFINED_METHOD, &args, range);
                return;
            }
            let candidates: Vec<Method> = first
                .iter()
                .filter(|m| !(m.id.class != class && m.flags.contains(Flags::PRIVATE)))
                .cloned()
                .collect();
            if candidates.is_empty() {
                let mut hidden = first
                    .iter()
                    .filter(|m| m.id.class != class && m.flags.contains(Flags::PRIVATE));
                if let Some(m) = hidden.next()
                    && hidden.next().is_none()
                {
                    if self.docs().hidden {
                        let params = self.doc_params_shown(&m.declared, m.varargs);
                        let args = [owner(self, m.id.class), name.text.clone(), params];
                        let args: Vec<&str> = args.iter().map(String::as_str).collect();
                        self.doc_reference_problem(cx, em::JAVADOC_HIDDEN_METHOD, &args, range);
                    }
                    return;
                }
                let args = [owner(self, class), name.text.clone(), shown];
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                self.doc_reference_problem(cx, em::JAVADOC_UNDEFINED_METHOD, &args, range);
                return;
            }
            if let Some(m) = candidates.iter().find(|m| m.params == erased && !variable) {
                if self.docs().hidden {
                    let params = self.doc_params_shown(&m.declared, m.varargs);
                    let args = [owner(self, m.id.class), name.text.clone(), params];
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    self.doc_reference_problem(cx, em::JAVADOC_HIDDEN_METHOD, &args, range);
                }
                return;
            }
            let m = &candidates[self.doc_closest(&candidates, &erased)];
            let params = self.doc_params_shown(&self.doc_inferred(m, &erased), m.varargs);
            let args = [owner(self, m.id.class), name.text.clone(), params, shown];
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            self.doc_reference_problem(cx, em::JAVADOC_MISMATCHED_METHOD, &args, range);
            return;
        };
        let m = &methods[index];
        let (flags, id) = (m.flags, m.id);
        let params = self.doc_params_shown(&self.doc_inferred(m, &erased), m.varargs);
        if let Some(length) = constructor.filter(|l| *l > 1) {
            let (_, types, _) = self.doc_compound(class);
            let written = reference.receiver.as_ref().map(|r| r.names.len());
            let Target::Constructor(names, _) = &reference.target else {
                return;
            };
            let same = names.len() == types.len()
                && std::iter::zip(names, &types).all(|(n, t)| n.text == *t);
            if types.len() > 1 && (written.is_some_and(|w| w > 1 && w != length) || !same) {
                self.doc_reference_problem(
                    cx,
                    em::JAVADOC_MEMBER_QUALIFICATION,
                    &[],
                    (reference.member + 1, reference.range.1),
                );
            }
        }
        let options = self.docs();
        if options.deprecated
            && options.tags
            && crate::ecj_deprecation::flagged(flags)
            && self.doc_deprecation_counts(cx, id.class, flags, self.doc_raw(class))
            && self.doc_visible(cx.flags)
        {
            let owner = owner(self, id.class);
            let (key, args) = match self.model().method(id).is_some_and(|m| m.is_constructor()) {
                true => (em::JAVADOC_DEPRECATED_CONSTRUCTOR, vec![owner, params]),
                false => (
                    em::JAVADOC_DEPRECATED_METHOD,
                    vec![owner, name.text.clone(), params],
                ),
            };
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            self.doc_report(cx, key, &args, reference.range);
            return;
        }
        if reference.value {
            self.doc_value_problem(cx, reference.range);
        }
        self.doc_verify(
            cx,
            reference.range,
            reference.receiver.as_ref(),
            reference.member,
            class,
            Some(flags),
        );
    }
}

fn written_visibility(decl: &SyntaxNode) -> Visibility {
    match () {
        () if ast::has_modifier(decl, PUBLIC_KW) => Visibility::Public,
        () if ast::has_modifier(decl, PROTECTED_KW) => Visibility::Protected,
        () if ast::has_modifier(decl, PRIVATE_KW) => Visibility::Private,
        () => Visibility::Default,
    }
}

fn last_name(node: &SyntaxNode) -> Option<String> {
    node.children_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == IDENT)
        .last()
        .map(|t| t.text().to_string())
}

fn primitive(name: &str) -> Option<Type> {
    use merapi_model::PrimitiveType::*;
    Some(match name {
        "void" => Type::Void,
        "boolean" => Type::Primitive(Boolean),
        "byte" => Type::Primitive(Byte),
        "char" => Type::Primitive(Char),
        "short" => Type::Primitive(Short),
        "int" => Type::Primitive(Int),
        "long" => Type::Primitive(Long),
        "float" => Type::Primitive(Float),
        "double" => Type::Primitive(Double),
        _ => return None,
    })
}
