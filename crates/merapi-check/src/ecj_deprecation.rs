use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{AccessKind, AccessRestriction, ClassId, Flags, MethodId, Type};
use merapi_span::{Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::{
    ANNOTATION, ANNOTATION_PAIR, ARG_LIST, ARRAY_TYPE, CAST_EXPR, CLASS_BODY, CLASS_TYPE,
    COMPILATION_UNIT, CONSTRUCTOR_DECL, DO_STMT, DOT, ELLIPSIS, ENUM_CONSTANT, FIELD_ACCESS,
    FIELD_DECL, IDENT, IF_STMT, METHOD_DECL, METHOD_REF, MODIFIERS, NAME, NAME_EXPR, PAREN_EXPR,
    STRING_LITERAL, SUPER_KW, SWITCH_EXPR, SWITCH_STMT, SYNCHRONIZED_STMT, THIS_KW, WHILE_STMT,
};
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use merapi_types::MethodType;

use crate::attr::Attr;
use crate::ecj_messages as em;
use crate::generics::TypeOps;
use crate::resolve::Cand;

pub(crate) enum DeprecatedUse {
    Type,
    Parameterized,
    Field(String),
    Method(String, String),
    Constructor(String),
}

const LATEST_LEVEL: u32 = 27;

pub(crate) fn flagged(flags: Flags) -> bool {
    flags.intersects(Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0))
}

fn parameterized(flags: Flags) -> Flags {
    match flags.contains(Flags::DEPRECATED_REMOVAL) {
        true => Flags(flags.0 & !Flags::DEPRECATED_REMOVAL.0 | Flags::DEPRECATED.0),
        false => flags,
    }
}

type Keys = [MessageKey; 4];

const TYPE: Keys = [
    em::DEPRECATED_TYPE,
    em::DEPRECATED_TYPE_SINCE,
    em::REMOVED_TYPE,
    em::REMOVED_TYPE_SINCE,
];
const FIELD: Keys = [
    em::DEPRECATED_FIELD,
    em::DEPRECATED_FIELD_SINCE,
    em::REMOVED_FIELD,
    em::REMOVED_FIELD_SINCE,
];
const METHOD: Keys = [
    em::DEPRECATED_METHOD,
    em::DEPRECATED_METHOD_SINCE,
    em::REMOVED_METHOD,
    em::REMOVED_METHOD_SINCE,
];
const CONSTRUCTOR: Keys = [
    em::DEPRECATED_CONSTRUCTOR,
    em::DEPRECATED_CONSTRUCTOR_SINCE,
    em::REMOVED_CONSTRUCTOR,
    em::REMOVED_CONSTRUCTOR_SINCE,
];

fn modifiers(node: &SyntaxNode) -> Option<ast::Modifiers> {
    node.children().find_map(ast::Modifiers::cast)
}

fn deprecated(node: &SyntaxNode) -> bool {
    crate::enter::decl_deprecation(node, modifiers(node).as_ref(), true) != 0
}

pub(crate) fn since_of(
    sources: &crate::enter::Sources,
    model: &merapi_model::Model,
    owner: ClassId,
    member: Option<(&str, Option<&str>)>,
    params: usize,
) -> Option<String> {
    if sources.options.source < 9 {
        return None;
    }
    let Some(index) = sources.class_index(owner) else {
        return model.deprecated_since(owner, member);
    };
    let node = sources.class_node(index)?;
    let Some((name, _)) = member else {
        return since_in(&node);
    };
    let body = node
        .children()
        .find(|n| n.children().any(|m| is_member(&m)))?;
    let mut members = body.children().filter(|m| match m.kind() {
        METHOD_DECL => ast::MethodDecl::cast(m.clone()).is_some_and(|d| {
            let count = d.parameters().map_or(0, |p| p.params().count());
            count == params && d.name().is_some_and(|n| n.text() == name)
        }),
        CONSTRUCTOR_DECL => {
            name == "<init>"
                && ast::ConstructorDecl::cast(m.clone())
                    .is_some_and(|d| d.parameters().map_or(0, |p| p.params().count()) == params)
        }
        FIELD_DECL => ast::FieldDecl::cast(m.clone()).is_some_and(|d| {
            let mut all = d.declarators();
            all.any(|v| v.name().is_some_and(|n| n.text() == name))
        }),
        ENUM_CONSTANT => ast::EnumConstant::cast(m.clone())
            .and_then(|c| c.name())
            .is_some_and(|n| n.text() == name),
        _ => false,
    });
    members.find_map(|m| since_in(&m))
}

pub(crate) fn since_in(node: &SyntaxNode) -> Option<String> {
    let mods = node.children().find(|n| n.kind() == MODIFIERS)?;
    let mut all = mods.children().filter(|n| n.kind() == ANNOTATION);
    let annotation = all.find(|a| {
        let name = a.children().next().map(|n| n.text().to_string());
        name.is_some_and(|n| n == "Deprecated" || n == "java.lang.Deprecated")
    })?;
    let mut pairs = annotation
        .descendants()
        .filter(|n| n.kind() == ANNOTATION_PAIR);
    let pair = pairs.find(|p| {
        let mut tokens = p.descendants_with_tokens().filter_map(|e| e.into_token());
        tokens
            .find(|t| t.kind() == IDENT)
            .is_some_and(|t| t.text() == "since")
    })?;
    let mut tokens = pair
        .descendants_with_tokens()
        .filter_map(|e| e.into_token());
    let value = tokens.find(|t| t.kind() == STRING_LITERAL)?;
    Some(value.text().trim_matches('"').to_string())
}

pub(crate) fn name_range(node: &SyntaxNode, pos: TextSize) -> TextRange {
    let mut tokens = node
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| !t.kind().is_trivia() && t.text_range().start() >= pos);
    let first = tokens.next();
    let named = match first {
        Some(t) if t.kind() == DOT => tokens.find(|t| t.kind() == IDENT),
        other => other,
    };
    named.map_or_else(|| TextRange::empty(pos), |t| t.text_range())
}

pub(crate) fn preview_range(node: &SyntaxNode, pos: TextSize) -> TextRange {
    if matches!(node.kind(), NAME_EXPR | FIELD_ACCESS) {
        let dotted = node.ancestors().skip(1);
        let whole = dotted.take_while(|n| n.kind() == FIELD_ACCESS).last();
        let whole = whole.as_ref().unwrap_or(node);
        let parens = whole.ancestors().skip(1);
        let outer = parens.take_while(|n| {
            let statement = |p: &SyntaxNode| {
                matches!(
                    p.kind(),
                    IF_STMT | WHILE_STMT | DO_STMT | SWITCH_STMT | SWITCH_EXPR | SYNCHRONIZED_STMT
                )
            };
            n.kind() == PAREN_EXPR && !n.parent().is_some_and(|p| statement(&p))
        });
        let outer = outer.last();
        return crate::unused::trimmed_range(outer.as_ref().unwrap_or(whole));
    }
    if node.kind() == NAME {
        return crate::unused::trimmed_range(node);
    }
    if node.kind() != CLASS_TYPE {
        return name_range(node, pos);
    }
    let names = node.ancestors().take_while(|n| n.kind() == CLASS_TYPE);
    let whole = names.last().unwrap_or_else(|| node.clone());
    let tokens = whole.children_with_tokens().filter_map(|e| e.into_token());
    let name = tokens.filter(|t| t.kind() == IDENT).last();
    let range = crate::unused::trimmed_range(&whole);
    let named = name.map_or(range, |t| {
        TextRange::new(range.start(), t.text_range().end())
    });
    let arrays = whole.ancestors().skip(1);
    let array = arrays.take_while(|n| n.kind() == ARRAY_TYPE).last();
    let holder = array.as_ref().unwrap_or(&whole).parent();
    let mut tokens = holder.iter().flat_map(|p| p.children_with_tokens());
    match tokens.find(|t| t.kind() == ELLIPSIS) {
        Some(dots) => TextRange::new(range.start(), dots.text_range().end()),
        None if holder
            .as_ref()
            .is_some_and(|p| matches!(p.kind(), CAST_EXPR | METHOD_REF)) =>
        {
            array.map_or(range, |a| crate::unused::trimmed_range(&a))
        }
        None => array.map_or(named, |a| crate::unused::trimmed_range(&a)),
    }
}

fn constant_name(node: &SyntaxNode) -> Option<TextRange> {
    let mut tokens = node.children_with_tokens().filter_map(|e| e.into_token());
    let name = tokens.find(|t| t.kind() == IDENT)?;
    Some(name.text_range())
}

pub(crate) fn called_range(node: &SyntaxNode) -> Option<TextRange> {
    if node.children().any(|n| n.kind() == CLASS_TYPE) {
        return created_ranges(node)[0];
    }
    if node.kind() == ENUM_CONSTANT {
        return constant_name(node);
    }
    let mut tokens = node
        .descendants_with_tokens()
        .filter_map(|e| e.into_token());
    let called = tokens.find(|t| matches!(t.kind(), SUPER_KW | THIS_KW))?;
    Some(called.text_range())
}

pub(crate) fn created_ranges(node: &SyntaxNode) -> [Option<TextRange>; 2] {
    let whole = crate::unused::trimmed_range(node);
    let Some(class) = node.children().find(|n| n.kind() == CLASS_TYPE) else {
        let end = node
            .parent()
            .map(|p| crate::unused::trimmed_range(&p).end());
        return [
            Some(TextRange::new(whole.start(), end.unwrap_or(whole.end()))),
            None,
        ];
    };
    let tokens = class.children_with_tokens().filter_map(|e| e.into_token());
    let name = tokens.filter(|t| t.kind() == IDENT).last();
    let start = crate::unused::trimmed_range(&class).start();
    let named = name.map(|t| TextRange::new(start, t.text_range().end()));
    let body = node.children().any(|n| n.kind() == CLASS_BODY);
    let list = node.children().find(|n| n.kind() == ARG_LIST);
    let created = list
        .filter(|_| body)
        .map(|l| TextRange::new(start, crate::unused::trimmed_range(&l).end()));
    [named, created]
}

impl Attr<'_, '_> {
    pub(crate) fn ecj_deprecated_reference(
        &mut self,
        method: MethodId,
        site: &Type,
        inst: &MethodType,
        at: Span,
    ) {
        let Some(info) = self.model().method(method) else {
            return;
        };
        let (flags, name) = (info.flags, info.name.to_string());
        let count = info.params.len();
        let descriptor = info.descriptor;
        let shown: Vec<String> = info.params.iter().map(|p| self.ecj_short_type(p)).collect();
        let what = match info.is_constructor() {
            true => DeprecatedUse::Constructor(shown.join(", ")),
            false => DeprecatedUse::Method(name, shown.join(", ")),
        };
        let viewed = self.types().as_super(site, method.class);
        let owner = self.ecj_short_type(&viewed.unwrap_or_else(|| Type::class(method.class)));
        let signature = (Some(descriptor.as_str()), count);
        let node = self.cx.sources.class_node(self.cx.index);
        let root = node.and_then(|n| n.ancestors().last());
        let token = root.and_then(|r| r.token_at_offset(at.range.start()).right_biased());
        let reference = token.and_then(|t| t.parent_ancestors().find(|n| n.kind() == METHOD_REF));
        let range = reference.map_or(at.range, |n| crate::unused::trimmed_range(&n));
        if let Some(restriction) = self.ecj_restriction(method.class)
            && !self.implicit_member(method)
        {
            let params = inst.params.iter().map(|p| self.ecj_short_type(p));
            let params = params.collect::<Vec<_>>().join(", ");
            let (what, owner) = match &what {
                DeprecatedUse::Method(name, _) => {
                    (DeprecatedUse::Method(name.clone(), params), owner.clone())
                }
                _ => {
                    let created = match &inst.ret {
                        Type::Void => owner.clone(),
                        created => self.ecj_short_type(created),
                    };
                    (DeprecatedUse::Constructor(params), created)
                }
            };
            self.ecj_restricted(&what, restriction, &owner, range);
        }
        let member = Some((info.name.as_str(), descriptor.as_str()));
        self.ecj_preview_api(flags, method.class, member, range);
        self.ecj_deprecated(what, flags, method.class, owner, signature, range);
    }

    pub(crate) fn ecj_inside_deprecated(&self, pos: TextSize) -> bool {
        let sources = self.cx.sources;
        let Some(class) = sources.class_node(self.cx.index) else {
            return false;
        };
        let root = class.ancestors().last().unwrap_or(class);
        let Some(token) = root.token_at_offset(pos).right_biased() else {
            return false;
        };
        token.parent_ancestors().any(|n| match n.kind() {
            FIELD_DECL => {
                let field = ast::FieldDecl::cast(n.clone());
                let initialized = field.iter().flat_map(|f| f.declarators()).any(|d| {
                    let value = d.initializer();
                    value.is_some_and(|v| v.syntax().text_range().contains(pos))
                });
                match initialized {
                    true => deprecated(&n),
                    false => crate::enter::ecj_javadoc_deprecated(&n),
                }
            }
            METHOD_DECL | CONSTRUCTOR_DECL | ENUM_CONSTANT => deprecated(&n),
            kind => crate::enter::class_decl_kind(kind) && deprecated(&n),
        })
    }

    fn ecj_since(
        &self,
        owner: ClassId,
        what: &DeprecatedUse,
        descriptor: Option<&str>,
        params: usize,
    ) -> Option<String> {
        let name = match what {
            DeprecatedUse::Type | DeprecatedUse::Parameterized => None,
            DeprecatedUse::Field(name) | DeprecatedUse::Method(name, _) => Some(name.as_str()),
            DeprecatedUse::Constructor(_) => Some("<init>"),
        };
        let member = name.map(|n| (n, descriptor));
        since_of(self.cx.sources, self.model(), owner, member, params)
    }

    pub(crate) fn parameterized_by_outermost(&self, class: ClassId) -> bool {
        let fixed = Flags(Flags::STATIC.0 | Flags::INTERFACE.0 | Flags::ENUM.0 | Flags::RECORD.0);
        let mut c = class;
        loop {
            let Ok(info) = self.model().complete(c) else {
                return false;
            };
            let outer = match info.nesting {
                merapi_model::Nesting::Member { outer } => outer,
                merapi_model::Nesting::Local { enclosing }
                | merapi_model::Nesting::Anonymous { enclosing } => enclosing,
                _ => return !self.types().type_params(c).is_empty(),
            };
            if info.flags.intersects(fixed) {
                return false;
            }
            c = outer;
        }
    }

    pub(crate) fn ecj_implicit_owner_name(&self, owner: ClassId) -> String {
        let classes = self.cx.sources.classes();
        let mut around = self.cx.sources.class_index(owner);
        let anonymous =
            around.is_some_and(|i| classes[i].kind == crate::enter::NestKind::Anonymous);
        while let Some(i) = around.filter(|_| anonymous) {
            let class = &classes[i];
            if !self.types().type_params(class.id).is_empty() {
                return String::new();
            }
            around = class.outer.filter(|_| class.has_outer_this);
        }
        crate::unused::Short(self.model()).short_type(&self.ecj_implicit_owner(owner))
    }

    pub(crate) fn ecj_implicit_owner(&self, owner: ClassId) -> Type {
        let mut c = self.cx.class;
        loop {
            if let Some(view) = self.types().as_super(&self.types().this_type(c), owner) {
                return view;
            }
            c = match self.model().complete(c).map(|i| i.nesting) {
                Ok(
                    merapi_model::Nesting::Member { outer: next }
                    | merapi_model::Nesting::Local { enclosing: next }
                    | merapi_model::Nesting::Anonymous { enclosing: next },
                ) => next,
                _ => return Type::class(owner),
            };
        }
    }

    pub(crate) fn ecj_preview_api(
        &mut self,
        flags: Flags,
        owner: ClassId,
        member: Option<(&str, &str)>,
        range: TextRange,
    ) {
        if self.speculative || self.constant_only || !flags.contains(Flags::PREVIEW_API) {
            return;
        }
        let substituted = member.is_some_and(|(name, descriptor)| {
            let Ok(info) = self.model().complete(owner) else {
                return true;
            };
            let mut methods = info.methods.iter();
            let declared =
                methods.find(|m| m.name.as_str() == name && m.descriptor.as_str() == descriptor);
            let generic = !self.types().type_params(owner).is_empty();
            declared.is_none_or(|m| {
                !m.type_params.is_empty() || generic && !m.flags.contains(Flags::STATIC)
            })
        });
        if substituted {
            return;
        }
        let Some(feature) = self.model().preview_feature(owner, member) else {
            return;
        };
        let reflective = flags.contains(Flags::PREVIEW_REFLECTIVE);
        let key = if self.cx.preview {
            self.cx.uses_preview.set(true);
            crate::ecj_messages::PREVIEW_API_USED
        } else if self.cx.sources.options.source < LATEST_LEVEL {
            crate::ecj_messages::PREVIEW_API_USED
        } else {
            crate::ecj_messages::PREVIEW_API_DISABLED
        };
        let mut d = Diagnostic::warning(key);
        if reflective {
            d.severity = merapi_diag::Severity::Info;
        }
        let d = d.arg(feature).at(Span::new(self.cx.file, range));
        self.diags.push(d);
    }

    pub(crate) fn ecj_restriction(&self, class: ClassId) -> Option<AccessRestriction> {
        let model = self.model();
        if !model.restricts_access() || self.speculative || self.constant_only {
            return None;
        }
        let sources = self.cx.sources;
        match sources.class_index(class) {
            Some(index) => {
                let file = sources.classes()[index].file;
                let implicit = file >= sources.options.explicit_files;
                let data = &sources.files[file];
                implicit
                    .then(|| model.source_access_restriction(&data.path, data.package.as_str()))?
            }
            None => model.class_access_restriction(class),
        }
    }

    fn implicit_member(&self, method: MethodId) -> bool {
        let sources = self.cx.sources;
        let index = sources.class_index(method.class);
        let header = index.and_then(|i| sources.header(self.model(), i));
        let source = header.and_then(|h| h.methods.get(method.index as usize));
        source.is_some_and(|s| {
            use crate::enter::MethodSource::{Declared, DefaultConstructor};
            !matches!(s, Declared { .. } | DefaultConstructor)
        })
    }

    pub(crate) fn ecj_restricted(
        &mut self,
        what: &DeprecatedUse,
        restriction: AccessRestriction,
        shown: &str,
        range: TextRange,
    ) {
        let used = match what {
            DeprecatedUse::Type | DeprecatedUse::Parameterized => format!("type '{shown}'"),
            DeprecatedUse::Field(name) => format!("field '{shown}.{name}'"),
            DeprecatedUse::Method(name, params) => {
                let params = params.replace("...", "[]");
                format!("method '{shown}.{name}({params})'")
            }
            DeprecatedUse::Constructor(params) => {
                format!("constructor '{shown}({})'", params.replace("...", "[]"))
            }
        };
        let (key, verdict) = match restriction.kind {
            AccessKind::Discouraged => (em::DISCOURAGED_REFERENCE, "API"),
            _ => (em::FORBIDDEN_REFERENCE, "accessible"),
        };
        let entry = restriction.entry.as_str();
        let text =
            format!("The {used} is not {verdict} (restriction on classpath entry '{entry}')");
        let at = Span::new(self.cx.file, range);
        self.diags.push(Diagnostic::warning(key).arg(text).at(at));
    }

    pub(crate) fn ecj_deprecated(
        &mut self,
        what: DeprecatedUse,
        flags: Flags,
        owner: ClassId,
        shown: String,
        signature: (Option<&str>, usize),
        range: TextRange,
    ) {
        let removal = flags.contains(Flags::DEPRECATED_REMOVAL);
        if self.speculative
            || self.constant_only
            || !removal && !flags.contains(Flags::DEPRECATED)
            || self.outermost(owner) == self.outermost(self.cx.class)
                && (matches!(what, DeprecatedUse::Type) || !self.parameterized_by_outermost(owner))
        {
            return;
        }
        let checks = &self.cx.sources.options.ecj;
        if !removal && !checks.deprecation_everywhere && self.ecj_inside_deprecated(range.start()) {
            return;
        }
        let mut since = self.ecj_since(owner, &what, signature.0, signature.1);
        if since.is_none() && matches!(what, DeprecatedUse::Constructor(_)) {
            since = self.ecj_since(owner, &DeprecatedUse::Type, None, 0);
        }
        let anonymous = matches!(
            self.model().complete(owner).map(|i| i.nesting),
            Ok(merapi_model::Nesting::Anonymous { .. })
        );
        let shown = if anonymous { String::new() } else { shown };
        let (keys, mut args) = match what {
            DeprecatedUse::Type | DeprecatedUse::Parameterized => (TYPE, vec![shown]),
            DeprecatedUse::Field(name) => (FIELD, vec![shown, name]),
            DeprecatedUse::Method(name, params) => (METHOD, vec![shown, name, params]),
            DeprecatedUse::Constructor(params) => (CONSTRUCTOR, vec![shown, params]),
        };
        let key = keys[2 * usize::from(removal) + usize::from(since.is_some())];
        args.extend(since);
        let at = Span::new(self.cx.file, range);
        let known =
            |d: &Diagnostic| d.key == key && d.primary.as_ref().is_some_and(|l| l.span == at);
        if !self.diags.iter().any(known) {
            let mut d = Diagnostic::warning(key).at(at);
            d.args = args;
            self.diags.push(d);
        }
    }

    pub(crate) fn ecj_deprecated_diamond(
        &mut self,
        class: ClassId,
        created: &Type,
        range: TextRange,
    ) {
        let raw = match created {
            Type::Class(c) => match &c.outer {
                Some(outer) => {
                    let outer = self.ecj_short_type(outer);
                    Some(format!("{outer}.{}", self.types().simple_name(class)))
                }
                None => None,
            },
            _ => None,
        };
        let shown = raw.unwrap_or_else(|| self.ecj_short_type(&Type::class(class)));
        if let Some(restriction) = self.ecj_restriction(class) {
            self.ecj_restricted(&DeprecatedUse::Type, restriction, &shown, range);
        }
        let flags = parameterized(self.class_deprecation(class));
        self.ecj_deprecated(
            DeprecatedUse::Parameterized,
            flags,
            class,
            shown,
            (None, 0),
            range,
        );
    }

    pub(crate) fn ecj_deprecated_constant(&mut self, class: ClassId, name: &str, range: TextRange) {
        let model = self.model();
        let Ok(merapi_model::FieldLookup::Found(field)) = model.find_field(class, name) else {
            return;
        };
        let flags = model.field(field).map(|f| f.flags).unwrap_or_default();
        let shown = self.ecj_short_type(&Type::class(class));
        let what = DeprecatedUse::Field(name.to_string());
        if let Some(restriction) = self.ecj_restriction(class) {
            self.ecj_restricted(&what, restriction, &shown, range);
        }
        self.ecj_deprecated(what, flags, class, shown, (None, 0), range);
    }

    pub(crate) fn ecj_name_type(&mut self, class: ClassId, ty: &Type) {
        let deprecation = self.cx.sources.options.ecj.deprecation;
        if deprecation || self.model().restricts_access() {
            let warned = deprecation && flagged(self.class_deprecation(class))
                || self.ecj_restriction(class).is_some();
            self.ecj_named_type = warned.then(|| ty.clone());
        }
    }

    fn qualifies_parameterized(&self, class: ClassId, node: &SyntaxNode) -> bool {
        let names = node.ancestors().take_while(|n| n.kind() == CLASS_TYPE);
        let whole = names.last().and_then(ast::ClassType::cast);
        whole.is_some_and(|w| w.type_arguments().is_some())
            && !self.types().type_params(class).is_empty()
    }

    fn deprecated_too_late(&self, class: ClassId, ty: &Type) -> bool {
        let sources = self.cx.sources;
        let node = sources
            .class_index(class)
            .and_then(|i| sources.class_node(i));
        node.is_some_and(|n| !crate::enter::ecj_javadoc_deprecated(&n))
            && sources.ecj_named_in_header(self.model(), ty)
    }

    pub(crate) fn ecj_deprecated_class(
        &mut self,
        class: ClassId,
        pos: TextSize,
        node: &SyntaxNode,
    ) {
        let mut flags = Flags::default();
        if self.cx.sources.options.ecj.deprecation {
            flags = self.class_deprecation(class);
        }
        let mut deprecated = flagged(flags);
        let restriction = self.ecj_restriction(class);
        if !deprecated && restriction.is_none() {
            return;
        }
        let named = &mut self.ecj_named_type;
        let mut what = DeprecatedUse::Type;
        let ty = match named.take_if(|t| t.class_id() == Some(class)) {
            Some(ty) if crate::enter::needs_signature(&ty) => {
                deprecated = deprecated && !self.deprecated_too_late(class, &ty);
                flags = parameterized(flags);
                if ty != self.types().this_type(class)
                    || !self.types().type_params(class).is_empty()
                {
                    what = DeprecatedUse::Parameterized;
                }
                ty
            }
            None if self.qualifies_parameterized(class, node) => {
                flags = parameterized(flags);
                Type::class(class)
            }
            _ => self.types().this_type(class),
        };
        let shown = self.ecj_short_type(&ty);
        if let Some(restriction) = restriction {
            let range = preview_range(node, pos);
            self.ecj_restricted(&DeprecatedUse::Type, restriction, &shown, range);
        }
        if !deprecated {
            return;
        }
        let range = match node.kind() {
            NAME_EXPR | FIELD_ACCESS => name_range(node, crate::attr::start(node)),
            _ => name_range(node, pos),
        };
        self.ecj_deprecated(what, flags, class, shown, (None, 0), range);
    }

    pub(crate) fn ecj_shown_params(&self, cand: &Cand) -> String {
        let last = cand.params.len().wrapping_sub(1);
        let params = cand.params.iter().enumerate().map(|(i, p)| match p {
            Type::Array(e) if cand.varargs && i == last => {
                format!("{}...", self.ecj_short_type(e))
            }
            p => self.ecj_short_type(p),
        });
        params.collect::<Vec<_>>().join(", ")
    }

    pub(crate) fn ecj_deprecated_cand(
        &mut self,
        cand: &Cand,
        site: Option<&Type>,
        range: TextRange,
    ) {
        if !flagged(cand.flags) {
            return;
        }
        let (what, shown) = self.ecj_shown_cand(cand, site);
        let count = cand
            .method
            .and_then(|m| self.model().method(m))
            .map_or(cand.params.len(), |m| m.params.len());
        let descriptor = cand.descriptor;
        let signature = (Some(descriptor.as_str()), count);
        self.ecj_deprecated(what, cand.flags, cand.owner, shown, signature, range);
    }

    pub(crate) fn ecj_constant_range(&self, at: Span) -> Option<TextRange> {
        let node = self.cx.sources.class_node(self.cx.index)?;
        let root = node.ancestors().last()?;
        let token = root.token_at_offset(at.range.start()).right_biased()?;
        let mut parents = token.parent_ancestors();
        let constant = parents.find(|n| matches!(n.kind(), ENUM_CONSTANT | CLASS_BODY))?;
        constant_name(&constant).filter(|_| constant.kind() == ENUM_CONSTANT)
    }

    pub(crate) fn ecj_same_parameter(&self, a: &Type, b: &Type) -> bool {
        use merapi_model::Wildcard;
        let object = self.syms().object;
        let unbounded = |t: &Type| match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => true,
                Wildcard::Extends(bound) => bound.class_id() == Some(object),
                Wildcard::Super(_) => false,
            },
            _ => false,
        };
        match (a, b) {
            (Type::Class(x), Type::Class(y)) => {
                x.class == y.class
                    && x.args.len() == y.args.len()
                    && std::iter::zip(x.args.iter(), y.args.iter())
                        .all(|(p, q)| unbounded(p) && unbounded(q) || self.ecj_same_parameter(p, q))
            }
            _ => a == b,
        }
    }

    pub(crate) fn ecj_implicit_range(&self, at: Span) -> Option<TextRange> {
        let node = self.cx.sources.class_node(self.cx.index)?;
        let root = node.ancestors().last()?;
        let token = root.token_at_offset(at.range.start()).right_biased()?;
        for n in token.parent_ancestors() {
            match n.kind() {
                CONSTRUCTOR_DECL => {
                    let member = ast::Member::cast(n)?;
                    return crate::check::ecj_member_header_range(&member);
                }
                ENUM_CONSTANT | CLASS_BODY => return None,
                kind if crate::enter::class_decl_kind(kind) => {
                    return crate::check::ecj_type_name_range(&n);
                }
                _ => {}
            }
        }
        None
    }

    pub(crate) fn ecj_restricted_cand(
        &mut self,
        cand: &Cand,
        site: Option<&Type>,
        range: TextRange,
    ) {
        if let Some(restriction) = self.ecj_restriction(cand.owner)
            && !cand.method.is_some_and(|m| self.implicit_member(m))
        {
            let (what, shown) = self.ecj_shown_cand(cand, site);
            self.ecj_restricted(&what, restriction, &shown, range);
        }
    }

    fn ecj_shown_cand(&self, cand: &Cand, site: Option<&Type>) -> (DeprecatedUse, String) {
        let params = self.ecj_shown_params(cand);
        let shown = match site {
            Some(site) => {
                let viewed = self.types().as_super(site, cand.owner);
                self.ecj_captured_type(&viewed.unwrap_or_else(|| Type::class(cand.owner)))
            }
            None => self.ecj_short_type(&Type::class(cand.owner)),
        };
        let what = match cand.name.as_str() {
            "<init>" => DeprecatedUse::Constructor(params),
            name => DeprecatedUse::Method(name.to_string(), params),
        };
        (what, shown)
    }

    pub(crate) fn ecj_deprecated_imports(&mut self) {
        let sources = self.cx.sources;
        let Some(node) = sources.class_node(self.cx.index) else {
            return;
        };
        let unit = node.parent().filter(|p| p.kind() == COMPILATION_UNIT);
        let mut types = unit.iter().flat_map(|u| u.children());
        let first = types.find(|c| crate::enter::class_decl_kind(c.kind()));
        if first.as_ref() != Some(&node) {
            return;
        }
        let file_index = self.cx.scope.file_index;
        let everywhere = sources.options.ecj.deprecation_everywhere;
        for import in sources.root(file_index).imports() {
            if import.is_module() || import.is_static() || import.is_on_demand() {
                continue;
            }
            let Some(name) = import.name() else {
                continue;
            };
            let segments = name.segments();
            let texts: Vec<String> = segments.map(|t| ast::token_name(&t).to_string()).collect();
            let named = (0..texts.len()).find_map(|i| {
                let top = sources.find(self.model(), file_index, &texts[..=i].join("/"))?;
                let mut rest = texts[i + 1..].iter();
                rest.try_fold(top, |c, t| sources.find_member_type(self.model(), c, t))
            });
            let Some(class) = named else {
                continue;
            };
            let restriction = self.ecj_restriction(class);
            let shown = self.ecj_short_type(&self.types().this_type(class));
            let range = crate::unused::trimmed_range(name.syntax());
            if let Some(restriction) = restriction {
                self.ecj_restricted(&DeprecatedUse::Type, restriction, &shown, range);
            }
            let flags = self.class_deprecation(class);
            let hidden = !flags.contains(Flags::DEPRECATED_REMOVAL) && !everywhere;
            if !flagged(flags) || hidden && deprecated(&node) {
                continue;
            }
            self.ecj_deprecated(DeprecatedUse::Type, flags, class, shown, (None, 0), range);
        }
    }

    pub(crate) fn ecj_deprecated_type_members(&mut self) {
        let sources = self.cx.sources;
        let Some(node) = sources.class_node(self.cx.index) else {
            return;
        };
        let annotated =
            |n: &SyntaxNode| crate::enter::deprecation_flags(modifiers(n).as_ref()) != 0;
        if !annotated(&node) || node.kind() == merapi_syntax::SyntaxKind::ANNOTATION_TYPE_DECL {
            return;
        }
        let owner = self.ecj_short_type(&self.types().this_type(self.cx.class));
        let mut found = Vec::new();
        for body in node.children() {
            for m in body.children().filter(is_member) {
                let private = modifiers(&m).is_some_and(|mods| {
                    let mut tokens = mods.syntax().children_with_tokens();
                    tokens.any(|t| t.kind() == merapi_syntax::SyntaxKind::PRIVATE_KW)
                });
                let implicit = m.kind() == CONSTRUCTOR_DECL
                    && node.kind() == merapi_syntax::SyntaxKind::ENUM_DECL;
                if private || implicit || annotated(&m) {
                    continue;
                }
                match crate::unused::member_names(&m) {
                    names if names.is_empty() => {}
                    names => found.extend(names),
                }
            }
        }
        for range in found {
            let at = Span::new(self.cx.file, range);
            let d = Diagnostic::warning(em::MEMBER_OF_DEPRECATED_TYPE);
            self.diags.push(d.arg(owner.clone()).at(at));
        }
    }
}

fn is_member(n: &SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::COMPACT_CONSTRUCTOR_DECL;
    let constructor = matches!(n.kind(), CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL);
    let variable = matches!(n.kind(), FIELD_DECL | ENUM_CONSTANT);
    constructor || variable || n.kind() == METHOD_DECL || crate::enter::class_decl_kind(n.kind())
}
