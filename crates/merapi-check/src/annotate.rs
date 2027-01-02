use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, PrimitiveType, Type};
use merapi_span::{Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};
use merapi_syntax::stack::{RED_ZONE, STACK_SEGMENT};

use crate::attr::{Attr, ClassCx, pref, start};
use crate::enter::{FieldSource, MethodSource, ident_segments, node_span};
use crate::ir::{Const, ExprKind};
use crate::messages;

#[derive(Clone, Debug, PartialEq)]
pub enum AValue {
    Const { tag: u8, value: Const },
    Enum { ty: ClassId, name: Symbol },
    Class(Type),
    Annotation(Compound),
    Array(Vec<AValue>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Compound {
    pub ty: ClassId,
    pub values: Vec<(Symbol, AValue)>,
}

const WARNING_TOKENS: [&str; 29] = [
    "all",
    "boxing",
    "cast",
    "deprecation",
    "dep-ann",
    "exports",
    "fallthrough",
    "finally",
    "hiding",
    "incomplete-switch",
    "javadoc",
    "module",
    "nls",
    "null",
    "preview",
    "rawtypes",
    "resource",
    "restriction",
    "removal",
    "serial",
    "static-access",
    "static-method",
    "synthetic-access",
    "super",
    "sync-override",
    "unused",
    "unchecked",
    "unqualified-field-access",
    "unlikely-arg-type",
];

pub type TypeAnno = (Compound, Vec<(u8, u8)>, u8, u8);
pub type PathAnno = (Compound, Vec<(u8, u8)>, u32);

const COMPACT_PARAMETER_TYPES_AS_FIELDS_UNTIL: u32 = 26;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeTarget {
    ClassTypeParameter(u8),
    MethodTypeParameter(u8),
    Supertype(u16),
    ClassTypeParameterBound(u8, u8),
    MethodTypeParameterBound(u8, u8),
    Field,
    Return,
    Receiver,
    Parameter(u8),
    Throws(u16),
}

impl TypeTarget {
    pub fn code(self) -> u8 {
        match self {
            TypeTarget::ClassTypeParameter(_) => 0x00,
            TypeTarget::MethodTypeParameter(_) => 0x01,
            TypeTarget::Supertype(_) => 0x10,
            TypeTarget::ClassTypeParameterBound(..) => 0x11,
            TypeTarget::MethodTypeParameterBound(..) => 0x12,
            TypeTarget::Field => 0x13,
            TypeTarget::Return => 0x14,
            TypeTarget::Receiver => 0x15,
            TypeTarget::Parameter(_) => 0x16,
            TypeTarget::Throws(_) => 0x17,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeCompound {
    pub anno: Compound,
    pub target: TypeTarget,
    pub path: Vec<(u8, u8)>,
}

#[derive(Clone, Debug)]
pub struct MemberAnnotations {
    pub field: bool,
    pub name: Symbol,
    pub descriptor: Symbol,
    pub pos: TextSize,
    pub decl: Vec<Compound>,
    pub types: Vec<TypeCompound>,
    pub params: Vec<Vec<Compound>>,
    pub default: Option<AValue>,
}

impl Default for MemberAnnotations {
    fn default() -> MemberAnnotations {
        MemberAnnotations {
            field: false,
            name: Symbol::intern(""),
            descriptor: Symbol::intern(""),
            pos: TextSize::from(0),
            decl: Vec::new(),
            types: Vec::new(),
            params: Vec::new(),
            default: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ClassAnnotations {
    pub bridges: Vec<(Symbol, Symbol, crate::ir::MemberRef)>,
    pub inherited: Vec<(Symbol, Symbol, MemberAnnotations)>,
    pub package_annotated: bool,
    pub class: Vec<Compound>,
    pub class_types: Vec<TypeCompound>,
    pub members: Vec<MemberAnnotations>,
    pub components: Vec<MemberAnnotations>,
}

impl ClassAnnotations {
    pub fn field(&self, name: Symbol, descriptor: Symbol) -> Option<&MemberAnnotations> {
        self.members
            .iter()
            .find(|m| m.field && m.name == name && m.descriptor == descriptor)
    }

    pub fn method(
        &self,
        name: Symbol,
        descriptor: Symbol,
        pos: TextSize,
        record: bool,
    ) -> Option<&MemberAnnotations> {
        let mut members = self.members.iter().filter(|m| !m.field && m.name == name);
        if name.as_str() != "<init>" {
            return members.find(|m| m.descriptor == descriptor);
        }
        let placed = members.clone().find(|m| m.pos == pos);
        placed.or_else(|| members.find(|m| record && m.descriptor == descriptor))
    }

    pub fn inherited(&self, name: Symbol, descriptor: Symbol) -> Option<&MemberAnnotations> {
        self.inherited
            .iter()
            .find(|(n, d, _)| *n == name && *d == descriptor)
            .map(|(_, _, m)| m)
    }

    pub fn component(&self, name: Symbol) -> Option<&MemberAnnotations> {
        self.components.iter().find(|m| m.name == name)
    }

    pub fn is_empty(&self) -> bool {
        self.class.is_empty() && self.members.is_empty() && self.components.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DeclKind {
    Type { annotation: bool },
    Field,
    EnumConstant,
    Method { void: bool },
    Constructor,
    Parameter,
    VarParameter,
    Local { var: bool },
    Package,
    Module,
    RecordComponent,
}

const DEFAULT_TARGETS: [&str; 10] = [
    "PACKAGE",
    "TYPE",
    "FIELD",
    "METHOD",
    "CONSTRUCTOR",
    "ANNOTATION_TYPE",
    "LOCAL_VARIABLE",
    "PARAMETER",
    "RECORD_COMPONENT",
    "MODULE",
];

pub(crate) struct Annotated {
    pub decl: Vec<Compound>,
    pub types: Vec<(Compound, bool)>,
}

struct Occurrence {
    compound: Compound,
    pos: TextSize,
    node: SyntaxNode,
    is_type: bool,
    is_decl: bool,
    on_result: bool,
    applicable: bool,
}

fn type_parameters_end(a: &ast::Annotation) -> Option<TextSize> {
    a.syntax()
        .ancestors()
        .find(|n| n.kind() == METHOD_DECL)
        .and_then(|m| m.children().find(|c| c.kind() == TYPE_PARAMETERS))
        .map(|p| p.text_range().end())
}

fn decl_applicable(target: &str, kind: DeclKind) -> bool {
    match target {
        "TYPE" => matches!(kind, DeclKind::Type { .. }),
        "FIELD" => matches!(
            kind,
            DeclKind::Field | DeclKind::EnumConstant | DeclKind::RecordComponent
        ),
        "RECORD_COMPONENT" => matches!(kind, DeclKind::RecordComponent),
        "METHOD" => matches!(kind, DeclKind::Method { .. }),
        "PARAMETER" => matches!(kind, DeclKind::Parameter | DeclKind::VarParameter),
        "CONSTRUCTOR" => matches!(kind, DeclKind::Constructor),
        "ANNOTATION_TYPE" => matches!(kind, DeclKind::Type { annotation: true }),
        "PACKAGE" => matches!(kind, DeclKind::Package),
        "MODULE" => matches!(kind, DeclKind::Module),
        "LOCAL_VARIABLE" => matches!(kind, DeclKind::Local { .. }),
        _ => false,
    }
}

fn type_use_on_field(names: &TargetSet<'_>, kind: DeclKind, ecj: bool) -> bool {
    kind == DeclKind::Field
        && !ecj
        && names.any(|t| t == "TYPE_USE")
        && names.any(|t| t == "RECORD_COMPONENT")
}

fn checks_varargs_element(cx: &ClassCx<'_>) -> bool {
    let options = &cx.sources.options;
    options.ecj.active || options.javac >= 21
}

fn owned_by_field(node: &SyntaxNode) -> bool {
    node.ancestors()
        .find(|n| {
            matches!(
                n.kind(),
                LAMBDA_EXPR
                    | FIELD_DECL
                    | ENUM_CONSTANT
                    | CLASS_BODY
                    | ENUM_BODY
                    | METHOD_DECL
                    | INITIALIZER
            )
        })
        .is_some_and(|n| matches!(n.kind(), FIELD_DECL | ENUM_CONSTANT))
}

fn type_use_applicable(kind: DeclKind, javac: u32, source: u32) -> bool {
    match kind {
        DeclKind::Type { .. }
        | DeclKind::Field
        | DeclKind::EnumConstant
        | DeclKind::Parameter
        | DeclKind::RecordComponent
        | DeclKind::Constructor => true,
        DeclKind::Method { void } => !void,
        DeclKind::Local { var } => !var,
        DeclKind::VarParameter => javac < 27 || source <= 19,
        DeclKind::Package | DeclKind::Module => false,
    }
}

fn separates(kind: DeclKind) -> bool {
    !matches!(
        kind,
        DeclKind::Type { .. } | DeclKind::EnumConstant | DeclKind::Package
    )
}

fn targets<'a>(cx: &ClassCx<'a>, c: ClassId) -> Option<&'a [Symbol]> {
    cx.model
        .complete(c)
        .ok()
        .and_then(|i| i.annotation_meta.targets.as_deref())
}

enum TargetSet<'a> {
    Default,
    Explicit(&'a [Symbol]),
}

impl TargetSet<'_> {
    fn any(&self, pred: impl Fn(&str) -> bool) -> bool {
        match self {
            TargetSet::Default => DEFAULT_TARGETS.iter().any(|t| pred(t)),
            TargetSet::Explicit(list) => list.iter().any(|t| pred(t.as_str())),
        }
    }
}

fn unknown_target(targets: &[Symbol]) -> Option<Symbol> {
    targets.iter().copied().find(|t| {
        !matches!(
            t.as_str(),
            "TYPE"
                | "FIELD"
                | "METHOD"
                | "PARAMETER"
                | "CONSTRUCTOR"
                | "LOCAL_VARIABLE"
                | "ANNOTATION_TYPE"
                | "PACKAGE"
                | "TYPE_PARAMETER"
                | "TYPE_USE"
                | "MODULE"
                | "RECORD_COMPONENT"
        )
    })
}

fn target_set<'a>(cx: &ClassCx<'a>, c: ClassId) -> TargetSet<'a> {
    match targets(cx, c) {
        Some(t) => TargetSet::Explicit(t),
        None => TargetSet::Default,
    }
}

thread_local! {
    static DEFERRED: std::cell::RefCell<Vec<Diagnostic>> = const { std::cell::RefCell::new(Vec::new()) };
    static VALIDATION: std::cell::RefCell<Vec<Diagnostic>> = const { std::cell::RefCell::new(Vec::new()) };
    static LATE: std::cell::RefCell<Vec<Diagnostic>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn annotation_has_value(a: &ast::Annotation) -> bool {
    for child in a.syntax().green().children() {
        if let Some(node) = child.as_node()
            && node.kind().0 == ANNOTATION_ARGS as u16
        {
            for value in node.children() {
                if value.as_node().is_some() {
                    return true;
                }
            }
            return false;
        }
    }
    false
}

impl Attr<'_, '_> {
    pub(crate) fn var_rules(&self) -> u32 {
        match self.syms().ecj {
            true => u32::MAX,
            false => self.cx.sources.options.javac,
        }
    }

    pub(crate) fn source_rules(&self) -> u32 {
        match self.syms().ecj {
            true => u32::MAX,
            false => self.cx.sources.options.source,
        }
    }

    fn not_applicable_at(
        &self,
        a: &ast::Annotation,
        pos: TextSize,
        ty: ClassId,
    ) -> (merapi_span::Span, Vec<String>) {
        if !self.cx.sources.options.ecj.active {
            return (self.span_at(pos, a.syntax()), Vec::new());
        }
        let at = match a.name() {
            Some(name) => self.span_at(pos, name.syntax()),
            None => self.span_at(pos, a.syntax()),
        };
        (at, vec![self.display(&Type::class(ty))])
    }

    fn validation_error(
        &mut self,
        key: merapi_diag::MessageKey,
        at: merapi_span::Span,
        args: &[String],
    ) {
        let mark = self.diags.len();
        self.error(key, at, args);
        let moved: Vec<Diagnostic> = self.diags.drain(mark..).collect();
        VALIDATION.with(|v| v.borrow_mut().extend(moved));
    }

    pub(crate) fn resolve_annotation_type(&mut self, a: &ast::Annotation) -> Option<ClassId> {
        let name = a.name()?;
        let segments = crate::enter::green_name_texts(name.syntax());
        let ranges = crate::enter::green_name_ranges(name.syntax());
        let first_range = *ranges.first()?;
        let parent = a.syntax().parent();
        let on_type_param = parent
            .as_ref()
            .is_some_and(|p| ast::TypeParameter::cast(p.clone()).is_some());
        let on_method_type_param = on_type_param
            && parent
                .as_ref()
                .and_then(|p| p.parent())
                .and_then(|ps| ps.parent())
                .is_some_and(|owner| {
                    matches!(
                        owner.kind(),
                        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
                    )
                });
        let declaration_annotation = !on_method_type_param
            && parent.as_ref().is_some_and(|parent| {
                ast::TypeParameter::cast(parent.clone()).is_some()
                    || ast::TypeDecl::cast(parent.clone()).is_some()
                    || (parent.kind() == MODIFIERS
                        && parent
                            .parent()
                            .is_some_and(|owner| ast::TypeDecl::cast(owner).is_some()))
            });
        let ecj = self.cx.sources.options.ecj.active;
        let enum_constant = a
            .syntax()
            .ancestors()
            .any(|anc| anc.kind() == ENUM_CONSTANT);
        let class = (!ecj).then(|| self.scope.resolve_dotted(&segments, a.syntax()));
        if matches!(class, Some(None)) && self.scope.imported_in_error(&segments[0]) {
            return None;
        }
        let names_parameter = segments.len() == 1
            && (segments[0].len() <= 2 || matches!(class, Some(None)))
            && a.syntax()
                .ancestors()
                .any(|anc| crate::enter::type_param_named(&anc, &segments[0]));
        let type_var = (names_parameter || ecj)
            .then(|| self.scope.lookup_type_in_scope(&segments[0], a.syntax()));
        if matches!(type_var, Some(crate::enter::Lookup::TypeVar(_, true)))
            || (ecj
                && (declaration_annotation || enum_constant)
                && self
                    .scope
                    .ecj_declaration_type_var(&segments[0], a.syntax()))
        {
            let at = crate::enter::span(self.cx.file, first_range.start(), first_range.end());
            self.error(messages::NON_STATIC_TYPE_VAR, at, &[segments[0].clone()]);
            return None;
        }
        if segments.len() == 1
            && !(ecj && declaration_annotation)
            && let Some(crate::enter::Lookup::TypeVar(var, false)) = type_var
        {
            let at = node_span(self.cx.file, first_range.start(), name.syntax());
            let shown = self.display(&Type::TypeVar(var));
            if ecj {
                self.error(messages::NOT_ANNOTATION_TYPE, at, &[shown]);
            } else {
                let annotation = self.model().find("java/lang/annotation/Annotation");
                let subtype = annotation.is_some_and(|a| {
                    self.types()
                        .is_subtype(&Type::TypeVar(var), &Type::class(a))
                });
                if subtype {
                    self.error(messages::NOT_ANNOTATION_TYPE, at, &[shown]);
                } else {
                    let named = annotation.map(|a| self.display(&Type::class(a)));
                    let args = [shown, named.unwrap_or_else(|| "Annotation".to_string())];
                    self.error(messages::INCOMPATIBLE_TYPES, at, &args);
                }
            }
            return None;
        }
        if ecj && on_method_type_param && segments.len() == 1 {
            let is_method_param = a
                .syntax()
                .ancestors()
                .find_map(|anc| {
                    let tps = anc.children().find_map(ast::TypeParameters::cast)?;
                    if matches!(
                        anc.kind(),
                        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
                    ) {
                        Some(tps)
                    } else {
                        None
                    }
                })
                .is_some_and(|tps| {
                    tps.params()
                        .any(|p| p.name().is_some_and(|t| ast::token_name(&t) == segments[0]))
                });
            if is_method_param {
                let at = node_span(self.cx.file, first_range.start(), name.syntax());
                self.error(messages::NOT_ANNOTATION_TYPE, at, &[segments[0].clone()]);
                return None;
            }
        }
        if !declaration_annotation {
            match self.scope.ecj_type_var_path(&segments, &ranges, a.syntax()) {
                crate::enter::EcjTypeVarPath::Unbounded(var) => {
                    let at = node_span(self.cx.file, first_range.start(), name.syntax());
                    self.error(messages::ILLEGAL_ACCESS_FROM_TYPE_VARIABLE, at, &[var]);
                    return None;
                }
                crate::enter::EcjTypeVarPath::Missing { shown, end } => {
                    let at = crate::enter::span(self.cx.file, first_range.start(), end);
                    self.error(messages::CANT_RESOLVE_TYPE, at, &[shown]);
                    return None;
                }
                crate::enter::EcjTypeVarPath::Ambiguous { shown, end } => {
                    let at = crate::enter::span(self.cx.file, first_range.start(), end);
                    self.error(messages::AMBIGUOUS_TYPE, at, &[shown]);
                    return None;
                }
                crate::enter::EcjTypeVarPath::NotVisible { shown, end, .. } => {
                    let at = crate::enter::span(self.cx.file, first_range.start(), end);
                    self.error(messages::ECJ_TYPE_NOT_VISIBLE, at, &[shown]);
                    return None;
                }
                crate::enter::EcjTypeVarPath::Resolved(c, shown) => {
                    let class = c.class_id()?;
                    if !self.is_annotation_type(class) {
                        let at = node_span(self.cx.file, first_range.start(), name.syntax());
                        self.error(messages::NOT_ANNOTATION_TYPE, at, &[shown]);
                        return None;
                    }
                    return Some(class);
                }
                crate::enter::EcjTypeVarPath::Not => {}
            }
        }
        let class = class.unwrap_or_else(|| self.scope.resolve_dotted(&segments, a.syntax()));
        if let Some(c) = class {
            if !ecj
                && crate::enter::is_bad_class_file(self.model(), c)
                && let Some(d) = self.bad_annotation_class(a, c, &segments, first_range, &name)
            {
                self.diags.push(d);
                return None;
            }
            self.check_annotation_type_access(c, &segments, first_range, &name);
            return Some(c);
        }
        let first = first_range.start();
        let file = self.cx.file;
        if let crate::enter::Lookup::Ambiguous(c1, c2) =
            self.scope.lookup_type(&segments[0], a.syntax())
        {
            let at = node_span(file, first, name.syntax());
            let (key, args) = self
                .cx
                .sources
                .type_ambiguity(self.model(), &segments[0], c1, c2);
            self.error(key, at, &args);
            return None;
        }
        if segments.len() == 1 {
            let at = node_span(file, first, name.syntax());
            if let Some(d) = self.scope.rejected_import(&segments[0], at) {
                self.diags.push(d);
                return None;
            }
            let (key, args) = self.cant_resolve_annotation(a, &segments[0]);
            self.error(key, at, &args);
        } else if self.cx.sources.options.ecj.active {
            if let Some((shown, at)) =
                self.scope
                    .ecj_missing_annotation_type(&segments, &ranges, a.syntax())
            {
                self.error(messages::CANT_RESOLVE_TYPE_NO_LOCATION, at, &[shown]);
            }
        } else {
            let dot = crate::enter::green_token_range_last(name.syntax(), |k| k == DOT)
                .map(|r| r.start())
                .unwrap_or(first);
            let at = node_span(file, dot, name.syntax());
            let prefix = segments[..segments.len() - 1].join(".");
            self.error(messages::PACKAGE_DOES_NOT_EXIST, at, &[prefix]);
        }
        None
    }

    fn check_annotation_type_access(
        &mut self,
        c: ClassId,
        segments: &[String],
        first_range: TextRange,
        name: &ast::Name,
    ) {
        let sources = self.cx.sources;
        if !sources.options.ecj.active && sources.outer_class(self.model(), c).is_none() {
            return;
        }
        let mut hidden = None;
        let mut current = Some(c);
        let mut visible = segments.len();
        for i in (0..segments.len()).rev() {
            let Some(x) = current else { break };
            let outer = sources.outer_class(self.model(), x);
            let private = sources
                .type_access_flags(self.model(), x)
                .is_some_and(|f| f.contains(Flags::PRIVATE));
            if private && outer.is_some_and(|o| self.outside_header(o)) {
                hidden = Some(x);
                visible = i + 1;
            }
            current = outer;
        }
        if hidden.is_none() && !self.scope.inaccessible_member_type(&Type::class(c)) {
            return;
        }
        if self.cx.sources.options.ecj.active {
            let ranges = crate::enter::green_name_ranges(name.syntax());
            let end = ranges
                .get(visible - 1)
                .map_or(first_range.end(), |r| r.end());
            let at = crate::enter::span(self.cx.file, first_range.start(), end);
            self.error(
                messages::ECJ_TYPE_NOT_VISIBLE,
                at,
                &[segments[..visible].join(".")],
            );
            return;
        }
        let found = hidden.unwrap_or(c);
        let Some(owner) = sources.outer_class(self.model(), found) else {
            return;
        };
        let flags = sources.type_access_flags(self.model(), found);
        let dot = name
            .syntax()
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == DOT)
            .nth(visible.saturating_sub(2))
            .filter(|_| visible > 1)
            .map_or(first_range.start(), |t| t.text_range().start());
        let at = node_span(self.cx.file, dot, name.syntax());
        let shown = [
            self.types().class_display(found),
            self.types().class_symbol(owner),
        ];
        let key = Self::access_error_key(flags.unwrap_or(Flags(0)));
        self.error(key, at, &shown);
    }

    fn bad_annotation_class(
        &self,
        a: &ast::Annotation,
        c: ClassId,
        segments: &[String],
        first_range: TextRange,
        name: &ast::Name,
    ) -> Option<Diagnostic> {
        let file = self.cx.file;
        let model = self.model();
        if segments.len() > 1 {
            let dot = crate::enter::green_token_range_last(name.syntax(), |k| k == DOT)?;
            let at = node_span(file, dot.start(), name.syntax());
            let sources = self.cx.sources;
            return crate::enter::bad_member_class_file(
                model,
                c,
                at,
                messages::CANT_RESOLVE_TYPE,
                |outer| sources.location(model, outer),
            );
        }
        let at = node_span(file, first_range.start(), name.syntax());
        let simple = Symbol::intern(&segments[0]);
        let single = self
            .cx
            .sources
            .scope(model, self.cx.scope.file_index)
            .single
            .get(&simple)
            == Some(&c);
        if single {
            return crate::enter::bad_class_file(model, c, at);
        }
        let mut d = crate::enter::bad_class_file(model, c, at)?;
        let (key, args) = self.cant_resolve_annotation(a, &segments[0]);
        let fallback = args
            .into_iter()
            .fold(Diagnostic::error(key), |f, arg| f.arg(arg));
        d.fallback = vec![fallback.at(at)];
        Some(d)
    }

    fn cant_resolve_annotation(
        &self,
        a: &ast::Annotation,
        simple: &str,
    ) -> (merapi_diag::MessageKey, Vec<String>) {
        match self.header_annotation_outer(a) {
            Some(None) => (
                messages::CANT_RESOLVE_TYPE_NO_LOCATION,
                vec![simple.to_string()],
            ),
            Some(Some(outer)) => (
                messages::CANT_RESOLVE_TYPE,
                vec![
                    simple.to_string(),
                    self.cx.sources.site_location(self.cx.model, outer),
                ],
            ),
            None => (
                messages::CANT_RESOLVE_TYPE,
                vec![simple.to_string(), self.location()],
            ),
        }
    }

    fn header_annotation_outer(&self, a: &ast::Annotation) -> Option<Option<ClassId>> {
        if self.cx.sources.options.ecj.active {
            return None;
        }
        let parent = a.syntax().parent()?;
        let decl = if parent.kind() == MODIFIERS {
            parent.parent()?
        } else if parent.kind() == TYPE_PARAMETER {
            parent.parent()?.parent()?
        } else {
            let mut node = parent;
            loop {
                let kind = node.kind();
                if kind == TYPE_PARAMETER {
                    break node.parent()?.parent()?;
                }
                if matches!(
                    kind,
                    CLASS_TYPE
                        | ARRAY_TYPE
                        | WILDCARD_TYPE
                        | INTERSECTION_TYPE
                        | UNION_TYPE
                        | PRIMITIVE_TYPE
                        | VOID_TYPE
                        | TYPE_ARGUMENTS
                        | TYPE_BOUND
                        | DIMS
                        | ANNOTATION
                        | ANNOTATION_ARGS
                        | ANNOTATION_PAIR
                        | ELEMENT_VALUE_ARRAY
                ) || ast::Expr::can_cast(kind)
                {
                    node = node.parent()?;
                } else {
                    return None;
                }
            }
        };
        if !ast::TypeDecl::can_cast(decl.kind()) {
            return None;
        }
        let sources = self.cx.sources;
        let index = sources.class_at(self.cx.scope.file_index, &decl)?;
        Some(
            sources.classes()[index]
                .outer
                .map(|o| sources.classes()[o].id),
        )
    }

    fn is_annotation_type(&self, c: ClassId) -> bool {
        self.model()
            .complete(c)
            .is_ok_and(|i| i.flags.contains(Flags::ANNOTATION))
    }

    #[cold]
    fn values_of_missing_annotation(&mut self, a: &ast::Annotation) {
        let args: Vec<SyntaxNode> = a
            .args()
            .iter()
            .flat_map(|args| args.syntax().children())
            .collect();
        for arg in &args {
            let value = match arg.kind() {
                ANNOTATION_PAIR => arg.children().last(),
                _ => Some(arg.clone()),
            };
            if args.len() > 1 && arg.kind() != ANNOTATION_PAIR {
                let at = self.attribute_span(arg);
                self.error(messages::ANNOTATION_VALUE_MUST_BE_NAME_VALUE, at, &[]);
            }
            if let Some(value) = value {
                let _ = self.element_value(&Type::Error, &value);
            }
        }
    }

    #[cold]
    fn annotation_of_missing_type(&mut self, a: &ast::Annotation) {
        if self.syms().ecj {
            let _ = self.compound(a, None);
            return;
        }
        let _ = self.resolve_annotation_type(a);
        self.values_of_missing_annotation(a);
    }

    pub(crate) fn lint_type_annotations(&mut self, ty: &SyntaxNode) {
        if self.speculative {
            return;
        }
        for a in ty.descendants().filter_map(ast::Annotation::cast) {
            let mark = self.diags.len();
            let found = self.resolve_annotation_type(&a);
            self.diags.truncate(mark);
            if let Some(class) = found {
                self.lint_annotation_type(class, &a);
            }
        }
    }

    fn ecj_deprecated_element(
        &mut self,
        annotation: ClassId,
        name: Symbol,
        flags: Flags,
        pos: TextSize,
    ) {
        if !self.cx.sources.options.ecj.deprecation || !crate::ecj_deprecation::flagged(flags) {
            return;
        }
        let shown = self.ecj_short_type(&Type::class(annotation));
        let what = crate::ecj_deprecation::DeprecatedUse::Method(name.to_string(), String::new());
        let range = TextRange::at(pos, TextSize::of(name.as_str()));
        let model = self.model();
        let methods = model.methods_named(annotation, name.as_str());
        let mut methods = methods.unwrap_or_default().into_iter();
        let descriptor = methods.find_map(|m| {
            let method = model.method(m).filter(|m| m.params.is_empty());
            method.map(|m| m.descriptor)
        });
        let signature = (descriptor.as_ref().map(|d| d.as_str()), 0);
        self.ecj_deprecated(what, flags, annotation, shown, signature, range);
    }

    #[inline]
    fn lint_annotation_type(&mut self, class: ClassId, a: &ast::Annotation) {
        if !self.speculative
            && !self.model().was_unreported(class)
            && crate::lints::is_reported_class(self.cx, class)
        {
            self.lint_reported_annotation(class, a);
        }
    }

    #[cold]
    fn lint_reported_annotation(&mut self, class: ClassId, a: &ast::Annotation) {
        let Some(name) = a.name() else {
            return;
        };
        let node = name.syntax();
        match node.green().children().len() {
            1 => self.check_class_ref(class, start(node), node),
            _ => self.lint_deprecated_name(class, node),
        }
    }

    pub(crate) fn compound(
        &mut self,
        a: &ast::Annotation,
        expected: Option<ClassId>,
    ) -> Option<Compound> {
        let Some(ty) = self.resolve_annotation_type(a) else {
            if !self.syms().ecj {
                self.values_of_missing_annotation(a);
            }
            return None;
        };
        if !self.syms().ecj {
            self.lint_annotation_type(ty, a);
        }
        let name_node = a.name().map(|n| n.syntax().clone());
        let name_at = match &name_node {
            Some(n) => self.span_at(start(n), n),
            None => self.span_at(start(a.syntax()), a.syntax()),
        };
        if let Some(e) = expected
            && e != ty
        {
            let shown = self.display(&Type::class(ty));
            if !self.syms().ecj && self.types().is_subclass(ty, e) && !self.is_annotation_type(ty) {
                self.error(messages::NOT_ANNOTATION_TYPE, name_at, &[shown]);
            } else {
                let args = [shown, self.display(&Type::class(e))];
                self.error(messages::INCOMPATIBLE_TYPES, name_at, &args);
            }
            if !self.syms().ecj {
                self.values_of_missing_annotation(a);
            }
            return None;
        }
        if !self.is_annotation_type(ty) {
            let shown = self.display(&Type::class(ty));
            if self.cx.sources.options.ecj.active {
                self.error(messages::NOT_ANNOTATION_TYPE, name_at, &[shown]);
            } else {
                let annotation = self.model().find("java/lang/annotation/Annotation");
                let subtype = annotation.is_some_and(|a| self.types().is_subclass(ty, a));
                if subtype {
                    self.error(messages::NOT_ANNOTATION_TYPE, name_at, &[shown]);
                } else {
                    let named = annotation.map(|a| self.display(&Type::class(a)));
                    let args = [shown, named.unwrap_or_else(|| "Annotation".to_string())];
                    self.error(messages::INCOMPATIBLE_TYPES, name_at, &args);
                }
                self.values_of_missing_annotation(a);
            }
            return None;
        }
        if self.syms().ecj
            && let Some(name) = &name_node
        {
            match name.green().children().len() {
                1 => self.ecj_deprecated_class(ty, start(name), name),
                _ => self.lint_deprecated_name(ty, name),
            }
        }
        let args: Vec<SyntaxNode> = a
            .args()
            .map(|args| args.syntax().children().collect())
            .unwrap_or_default();
        let elided = args.len() == 1 && args[0].kind() != ANNOTATION_PAIR;
        let mut values = Vec::new();
        let mut assigned: Vec<(Symbol, SyntaxNode, merapi_span::Span, Symbol)> = Vec::new();
        let mut ok = true;
        for arg in &args {
            let (name, name_pos, value) = if elided {
                (Symbol::intern("value"), start(arg), arg.clone())
            } else if let Some(pair) = ast::AnnotationPair::cast(arg.clone()) {
                let Some(name_tok) = crate::enter::green_name_tok(pair.syntax()) else {
                    continue;
                };
                let Some(value) = pair.syntax().children().last() else {
                    continue;
                };
                (
                    Symbol::intern(name_tok.as_str()),
                    name_tok.range.start(),
                    value,
                )
            } else {
                let at = self.span_of(arg);
                self.error(messages::ANNOTATION_VALUE_MUST_BE_NAME_VALUE, at, &[]);
                if !self.syms().ecj {
                    let _ = self.element_value(&Type::Error, arg);
                }
                ok = false;
                continue;
            };
            let name_at = if self.syms().ecj {
                if elided {
                    match ast::Annotation::cast(arg.clone())
                        .and_then(|inner| inner.name())
                        .map(|n| n.syntax().clone())
                    {
                        Some(n) => self.span_at(start(arg), &n),
                        None => self.span_at(name_pos, arg),
                    }
                } else {
                    let pair = ast::AnnotationPair::cast(arg.clone());
                    match pair.and_then(|p| crate::enter::green_name_tok(p.syntax())) {
                        Some(tok) => merapi_span::Span::new(self.cx.file, tok.range),
                        None => self.span_at(name_pos, arg),
                    }
                }
            } else if elided {
                self.attribute_span(arg)
            } else {
                self.span_at(name_pos, arg)
            };
            let Some((element_ty, deprecated, descriptor)) =
                self.annotation_element(ty, name, name_at)
            else {
                ok = false;
                if !self.syms().ecj {
                    let _ = self.element_value(&Type::Error, &value);
                }
                continue;
            };
            if self.syms().ecj {
                self.ecj_deprecated_element(ty, name, deprecated, name_pos);
            } else if self.cx.sources.options.javac >= 21
                && deprecated.intersects(Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0))
            {
                self.check_deprecated_where(
                    deprecated,
                    ty,
                    format!("{name}()"),
                    String::new(),
                    name_at,
                );
            }
            if self.syms().ecj {
                for (_, _, at, _) in assigned.iter().filter(|(n, _, _, _)| *n == name) {
                    let shown = self.display(&Type::class(ty));
                    self.validation_error(
                        messages::DUPLICATE_ANNOTATION_MEMBER_VALUE,
                        *at,
                        &[name.as_str().to_string(), shown.clone()],
                    );
                    self.validation_error(
                        messages::DUPLICATE_ANNOTATION_MEMBER_VALUE,
                        name_at,
                        &[name.as_str().to_string(), shown.clone()],
                    );
                    ok = false;
                }
            } else if assigned.iter().any(|(n, _, _, _)| *n == name) {
                let shown = self.display(&Type::class(ty));
                self.validation_error(
                    messages::DUPLICATE_ANNOTATION_MEMBER_VALUE,
                    name_at,
                    &[name.as_str().to_string(), shown.clone()],
                );
                ok = false;
            }
            assigned.push((name, value.clone(), name_at, descriptor));
            let mark = self.diags.len();
            let found = self.element_value(&element_ty, &value);
            if self.syms().ecj && self.diags.len() > mark {
                self.name_attribute(mark, ty, name, &element_ty);
            }
            match found {
                Some(v) => values.push((name, v)),
                None => ok = false,
            }
        }
        let missing: Vec<String> = self
            .model()
            .complete(ty)
            .map(|info| {
                info.methods
                    .iter()
                    .filter(|m| {
                        !m.flags.contains(Flags::STATIC)
                            && !m.flags.contains(Flags::ANNOTATION_DEFAULT)
                            && !m.is_constructor()
                            && !m.is_static_init()
                            && if self.syms().ecj {
                                m.params.is_empty()
                                    && !assigned.iter().any(|(n, _, _, _)| *n == m.name)
                            } else {
                                !assigned.iter().any(|(_, _, _, d)| *d == m.descriptor)
                                    && !crate::enter::is_erroneous_type(self.model(), &m.ret)
                            }
                    })
                    .map(|m| m.name.as_str().to_string())
                    .collect()
            })
            .unwrap_or_default();
        if !missing.is_empty() {
            let shown = self.display(&Type::class(ty));
            let at = if self.syms().ecj {
                match a.name() {
                    Some(name) => self.span_at(start(a.syntax()), name.syntax()),
                    None => self.span_at(start(a.syntax()), a.syntax()),
                }
            } else {
                self.span_at(start(a.syntax()), a.syntax())
            };
            if missing.len() == 1 {
                self.validation_error(
                    messages::ANNOTATION_MISSING_DEFAULT_VALUE,
                    at,
                    &[shown, missing[0].clone()],
                );
            } else {
                self.validation_error(
                    messages::ANNOTATION_MISSING_DEFAULT_VALUE_1,
                    at,
                    &[shown, missing.join(",")],
                );
            }
            if self.syms().ecj {
                ok = false;
            }
        }
        if self.model().class_name(ty).as_str() == "java/lang/annotation/Target"
            && let Some((_, value, _, _)) = assigned.first()
            && value.kind() == ELEMENT_VALUE_ARRAY
        {
            let mut seen: Vec<String> = Vec::new();
            for elem in value.children() {
                let text = ident_segments(&elem).last().cloned().unwrap_or_default();
                if seen.contains(&text) {
                    let at = self.span_of(&elem);
                    if self.syms().ecj {
                        self.validation_error(
                            messages::REPEATED_ANNOTATION_TARGET,
                            at,
                            std::slice::from_ref(&text),
                        );
                    } else {
                        self.validation_error(messages::REPEATED_ANNOTATION_TARGET, at, &[]);
                    }
                    ok = false;
                } else {
                    seen.push(text);
                }
            }
        }
        if self.syms().ecj
            && !self.speculative
            && self.model().class_name(ty).as_str() == "java/lang/SuppressWarnings"
        {
            self.ecj_warning_tokens(&assigned, &values);
        }
        ok.then_some(Compound { ty, values })
    }

    fn ecj_warning_tokens(
        &mut self,
        assigned: &[(Symbol, SyntaxNode, merapi_span::Span, Symbol)],
        values: &[(Symbol, AValue)],
    ) {
        let (Some((_, node, _, _)), Some((_, value))) = (assigned.first(), values.first()) else {
            return;
        };
        let array = node.kind() == ELEMENT_VALUE_ARRAY;
        let tokens: Vec<(SyntaxNode, &AValue)> = match value {
            AValue::Array(all) if array => node.children().zip(all).collect(),
            AValue::Array(all) => all.iter().map(|v| (node.clone(), v)).collect(),
            one => vec![(node.clone(), one)],
        };
        let mut known: Vec<String> = Vec::new();
        for (node, token) in tokens {
            let AValue::Const {
                value: Const::String(units),
                ..
            } = token
            else {
                continue;
            };
            let token = String::from_utf16_lossy(units);
            let key = if !WARNING_TOKENS.contains(&token.as_str()) {
                crate::ecj_messages::UNHANDLED_WARNING_TOKEN
            } else if known.iter().any(|k| *k == token || k == "all") {
                crate::ecj_messages::UNUSED_WARNING_TOKEN
            } else {
                known.push(token);
                continue;
            };
            let at = merapi_span::Span::new(self.cx.file, crate::unused::trimmed_range(&node));
            let d = Diagnostic::warning(key).arg(token).at(at);
            let reported = |known: &Diagnostic| {
                let place = known.primary.as_ref().map(|l| l.span);
                known.key == key && place == Some(at)
            };
            if !self.diags.iter().any(reported) {
                self.diags.push(d);
            }
        }
    }

    fn annotation_element(
        &mut self,
        ty: ClassId,
        name: Symbol,
        at: merapi_span::Span,
    ) -> Option<(Type, Flags, Symbol)> {
        let model = self.model();
        if let Ok(info) = model.complete(ty)
            && let Some(m) = info
                .methods
                .iter()
                .find(|m| m.name == name && !m.flags.contains(Flags::STATIC) && m.params.is_empty())
                .or_else(|| {
                    (!self.syms().ecj).then(|| {
                        info.methods.iter().find(|m| {
                            m.name == name
                                && !m.flags.contains(Flags::STATIC)
                                && m.params.len() == 1
                                && m.flags.contains(Flags::VARARGS)
                        })
                    })?
                })
        {
            return Some((m.ret.clone(), m.flags, m.descriptor));
        }
        let inherited = self
            .model()
            .methods_named(ty, name.as_str())
            .unwrap_or_default()
            .into_iter()
            .chain(
                self.model()
                    .methods_named(self.syms().object, name.as_str())
                    .unwrap_or_default(),
            )
            .any(|m| self.model().method(m).is_some_and(|i| i.params.is_empty()));
        if inherited || self.syms().ecj {
            let shown = self.display(&Type::class(ty));
            self.error(
                messages::NO_ANNOTATION_MEMBER,
                at,
                &[name.as_str().to_string(), shown.clone()],
            );
        } else {
            let location = self.types().location(ty);
            let simple = self.types().class_symbol(ty);
            self.error(
                messages::CANT_RESOLVE_METHOD,
                at,
                &[name.as_str().to_string(), String::new(), location, simple],
            );
        }
        None
    }

    fn allowed_value_tree(e: &ast::Expr) -> bool {
        match e {
            ast::Expr::Literal(_) | ast::Expr::NameExpr(_) | ast::Expr::ClassLiteral(_) => true,
            ast::Expr::FieldAccess(f) => f.receiver().is_none_or(|r| {
                matches!(&r, ast::Expr::ThisExpr(_) | ast::Expr::SuperExpr(_))
                    || Self::allowed_value_tree(&r)
            }),
            ast::Expr::ParenExpr(p) => p.expr().is_none_or(|e| Self::allowed_value_tree(&e)),
            ast::Expr::CastExpr(c) => c.expr().is_none_or(|e| Self::allowed_value_tree(&e)),
            ast::Expr::PrefixExpr(p) => {
                matches!(p.op(), Some(PLUS | MINUS | BANG | TILDE))
                    && p.operand().is_none_or(|e| Self::allowed_value_tree(&e))
            }
            ast::Expr::BinaryExpr(b) => {
                matches!(
                    b.op(),
                    Some(
                        PLUS | MINUS
                            | STAR
                            | SLASH
                            | PERCENT
                            | SHL
                            | SHR
                            | USHR
                            | LT
                            | LTEQ
                            | GT
                            | GTEQ
                            | EQ2
                            | NEQ
                            | AMP
                            | CARET
                            | PIPE
                            | AMP2
                            | PIPE2
                    )
                ) && b.lhs().is_none_or(|e| Self::allowed_value_tree(&e))
                    && b.rhs().is_none_or(|e| Self::allowed_value_tree(&e))
            }
            ast::Expr::ConditionalExpr(c) => {
                c.condition().is_none_or(|e| Self::allowed_value_tree(&e))
                    && c.then_expr().is_none_or(|e| Self::allowed_value_tree(&e))
                    && c.else_expr().is_none_or(|e| Self::allowed_value_tree(&e))
            }
            _ => false,
        }
    }

    #[cold]
    fn created_elements(&mut self, creation: &ast::ArrayCreationExpr, element: &Type) {
        let initializer = creation.initializer();
        for value in initializer.iter().flat_map(|i| i.syntax().children()) {
            let _ = self.element_value(element, &value);
        }
    }

    fn ecj_element_value(&mut self, expected: &Type, node: &SyntaxNode) -> Option<AValue> {
        self.ecj_element_value_inner(expected, node, false)
    }

    fn ecj_element_value_inner(
        &mut self,
        expected: &Type,
        node: &SyntaxNode,
        array_scalar: bool,
    ) -> Option<AValue> {
        let leaf_expected = match expected {
            Type::Array(element) => element.as_ref(),
            other => other,
        };
        if matches!(expected, Type::Array(_)) {
            if node.kind() == ELEMENT_VALUE_ARRAY {
                let mut out = Vec::new();
                let mut ok = true;
                let children: Vec<SyntaxNode> = node.children().collect();
                let mut member_leaf = leaf_expected;
                while let Type::Array(inner) = member_leaf {
                    member_leaf = inner;
                }
                let scalar = member_leaf.class_id() == Some(self.syms().string)
                    || matches!(member_leaf, Type::Primitive(_));
                for e in &children {
                    match self.ecj_element_value_inner(leaf_expected, e, scalar) {
                        Some(v) => out.push(v),
                        None => ok = false,
                    }
                }
                if scalar {
                    for child in &children {
                        if child.kind() == ELEMENT_VALUE_ARRAY {
                            let at = self.attribute_span(child);
                            self.error(messages::ATTRIBUTE_VALUE_MUST_BE_CONSTANT, at, &[]);
                            ok = false;
                        }
                    }
                }
                return ok.then_some(AValue::Array(out));
            }
            if let Some(expr) = ast::Expr::cast(node.clone())
                && matches!(expr, ast::Expr::ArrayCreationExpr(_))
            {
                let at = self.attribute_span(node);
                self.error(
                    messages::ANNOTATION_VALUE_MUST_BE_ARRAY_INITIALIZER,
                    at,
                    &[],
                );
                let _ = self.expr(&expr);
                return None;
            }
        }
        if let Some(annotation) = ast::Annotation::cast(node.clone()) {
            if let Some(c) = expected.class_id().filter(|&c| self.is_annotation_type(c)) {
                return self.compound(&annotation, Some(c)).map(AValue::Annotation);
            }
            if let Type::Array(leaf) = expected
                && let Some(c) = leaf.class_id().filter(|&c| self.is_annotation_type(c))
            {
                return self
                    .compound(&annotation, Some(c))
                    .map(|a| AValue::Array(vec![AValue::Annotation(a)]));
            }
            let at = self.attribute_span(node);
            let shown = self.display(expected);
            self.error(messages::ANNOTATION_NOT_VALID_FOR_TYPE, at, &[shown]);
            self.annotation_of_missing_type(&annotation);
            return None;
        }
        if node.kind() == ELEMENT_VALUE_ARRAY {
            let inferred = self.ecj_initializer_type(node);
            if let Some(ty) = inferred {
                let args = [self.display(&ty), self.display(expected)];
                let at = self.attribute_span(node);
                self.error(messages::INCOMPATIBLE_TYPES, at, &args);
            }
            return None;
        }
        let expr = ast::Expr::cast(node.clone())?;
        let mark = self.diags.len();
        let v = match self.ecj_declared_local_value(&expr, node) {
            Some(v) => v,
            None => self.expr(&expr),
        };
        let errored = v.is_error() || matches!(v.ty, Type::Error);
        if matches!(expected, Type::Array(_)) {
            if errored {
                if leaf_expected.class_id() == Some(self.syms().class)
                    && !matches!(
                        crate::lambda::strip_parens(&expr),
                        ast::Expr::ClassLiteral(_)
                    )
                {
                    let at = self.attribute_span(node);
                    self.error(messages::ANNOTATION_VALUE_MUST_BE_CLASS_LITERAL, at, &[]);
                }
                return None;
            }
            let array_value = matches!(v.ty, Type::Array(_));
            let scalar_ok = !array_value
                && (matches!(v.ty, Type::Null)
                    || self.conversion_error(&v, leaf_expected).is_none());
            if scalar_ok {
                let scalar = self.ecj_leaf_value(leaf_expected, node, Some(&expr), &v)?;
                return Some(AValue::Array(vec![scalar]));
            }
            if array_value && self.conversion_error(&v, expected).is_none() {
                self.ecj_array_leaf_error(leaf_expected, node, &expr, &v);
                return None;
            }
            self.ecj_value_mismatch(leaf_expected, expected, node, &v);
            return None;
        }
        if errored {
            if leaf_expected.class_id() == Some(self.syms().class) {
                let inner = crate::lambda::strip_parens(&expr);
                if !matches!(inner, ast::Expr::ClassLiteral(_)) {
                    let at = self.attribute_span(node);
                    self.error(messages::ANNOTATION_VALUE_MUST_BE_CLASS_LITERAL, at, &[]);
                } else if matches!(leaf_expected, Type::Class(c) if !c.args.is_empty())
                    && self.diags[mark..].iter().any(|d| {
                        d.key == messages::CANT_RESOLVE_TYPE
                            || d.key == messages::CANT_RESOLVE_TYPE_NO_LOCATION
                    })
                    && let ast::Expr::ClassLiteral(cl) = &inner
                {
                    let type_text = cl
                        .class_type()
                        .map(|t| t.syntax().text().to_string())
                        .unwrap_or_default();
                    let shown = format!("Class<{type_text}>");
                    let at = self.attribute_span(node);
                    self.error(messages::CANT_RESOLVE_TYPE, at, &[shown, self.location()]);
                }
            }
            return None;
        }
        if leaf_expected.class_id() == Some(self.syms().string)
            && !matches!(v.ty, Type::Null)
            && v.ty.class_id() != Some(self.syms().string)
        {
            self.ecj_value_mismatch(leaf_expected, expected, node, &v);
            return None;
        }
        if self.conversion_error(&v, expected).is_some() {
            self.ecj_value_mismatch(leaf_expected, expected, node, &v);
            if array_scalar
                && (matches!(leaf_expected, Type::Primitive(_))
                    || leaf_expected.class_id() == Some(self.syms().string))
                && v.constant.is_none()
            {
                let at = self.attribute_span(node);
                self.error(messages::ATTRIBUTE_VALUE_MUST_BE_CONSTANT, at, &[]);
            }
            return None;
        }
        self.ecj_leaf_value(leaf_expected, node, Some(&expr), &v)
    }

    fn ecj_declared_local_value(
        &mut self,
        expr: &ast::Expr,
        node: &SyntaxNode,
    ) -> Option<crate::ir::Expr> {
        let ast::Expr::NameExpr(n) = crate::lambda::strip_parens(expr) else {
            return None;
        };
        let name_tok = n.name()?;
        let name = ast::token_name(&name_tok).to_string();
        let decl_node = node.ancestors().find(|n| n.kind() == LOCAL_VAR_DECL)?;
        if !decl_node
            .children()
            .any(|c| c.kind() == MODIFIERS && c.text_range().contains_range(node.text_range()))
        {
            return None;
        }
        let decl = ast::LocalVarDecl::cast(decl_node)?;
        let declarator = decl.declarators().find(|d| {
            crate::enter::green_name_tok(d.syntax()).is_some_and(|t| t.as_str() == name)
        })?;
        let ty_node = decl.ty()?;
        let resolved = self.scope.resolve_type(&ty_node, &mut Vec::new());
        let mut ty = resolved;
        for _ in 0..declarator.dims() {
            ty = Type::array(ty);
        }
        let is_final = decl.modifiers().is_some_and(|m| m.has(FINAL_KW));
        let constant = if is_final {
            declarator
                .initializer()
                .and_then(|e| self.expr(&e).constant)
        } else {
            None
        };
        let pos = start(node);
        Some(match constant {
            Some(c) => crate::ir::Expr::constant(c, ty, pos),
            None => crate::ir::Expr::new(crate::ir::ExprKind::Const, ty, pos),
        })
    }

    fn ecj_initializer_type(&mut self, node: &SyntaxNode) -> Option<Type> {
        let children: Vec<SyntaxNode> = node.children().collect();
        if children.is_empty() {
            let object = Type::class(self.syms().object);
            return Some(Type::array(object));
        }
        let mut dims = 1usize;
        let mut current = children[0].clone();
        let mut leaf = None;
        loop {
            if current.kind() == ELEMENT_VALUE_ARRAY {
                dims += 1;
                let Some(next) = current.children().next() else {
                    break;
                };
                current = next;
                continue;
            }
            if let Some(expr) = ast::Expr::cast(current.clone()) {
                let v = self.expr(&expr);
                if !v.is_error() && !matches!(v.ty, Type::Error) {
                    leaf = Some(v.ty);
                }
            }
            break;
        }
        for child in children.iter().skip(1) {
            if child.kind() == ELEMENT_VALUE_ARRAY {
                self.ecj_initializer_type(child);
            } else if let Some(expr) = ast::Expr::cast(child.clone()) {
                let _ = self.expr(&expr);
            }
        }
        let mut ty = leaf.unwrap_or_else(|| Type::class(self.syms().object));
        for _ in 0..dims {
            ty = Type::array(ty);
        }
        Some(ty)
    }

    fn ecj_value_mismatch(
        &mut self,
        leaf: &Type,
        expected: &Type,
        node: &SyntaxNode,
        v: &crate::ir::Expr,
    ) {
        if self.is_annotation_leaf(leaf) && !self.is_annotation_leaf(&v.ty) {
            let at = self.attribute_span(node);
            self.error(messages::ANNOTATION_VALUE_MUST_BE_ANNOTATION, at, &[]);
            return;
        }
        let at = self.attribute_span(node);
        let found = self.ecj_found_display(&self.shown_type(v), node);
        let found = crate::ecj_spans::capture_marks(&found);
        let required = crate::ecj_spans::capture_marks(&self.display(expected));
        self.error(messages::INCOMPATIBLE_TYPES, at, &[found, required]);
    }

    fn ecj_array_leaf_error(
        &mut self,
        leaf: &Type,
        node: &SyntaxNode,
        expr: &ast::Expr,
        _v: &crate::ir::Expr,
    ) {
        let at = self.attribute_span(node);
        if leaf.class_id() == Some(self.syms().string) || matches!(leaf, Type::Primitive(_)) {
            self.error(
                messages::ANNOTATION_VALUE_MUST_BE_ARRAY_INITIALIZER,
                at,
                &[],
            );
            return;
        }
        if leaf.class_id() == Some(self.syms().class) {
            self.error(messages::ANNOTATION_VALUE_MUST_BE_CLASS_LITERAL, at, &[]);
            return;
        }
        if leaf.class_id().is_some_and(|c| self.is_annotation_type(c)) {
            self.error(messages::ANNOTATION_VALUE_MUST_BE_ANNOTATION, at, &[]);
            return;
        }
        if let Some(c) = leaf.class_id()
            && self.is_enum_class(c)
        {
            let named = matches!(
                crate::lambda::strip_parens(expr),
                ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_)
            );
            if named {
                self.error(
                    messages::ANNOTATION_VALUE_MUST_BE_ARRAY_INITIALIZER,
                    at,
                    &[],
                );
            } else {
                self.error(messages::ENUM_ANNOTATION_MUST_BE_ENUM_CONSTANT, at, &[]);
            }
        }
    }

    fn is_annotation_leaf(&self, ty: &Type) -> bool {
        let mut ty = ty;
        while let Type::Array(e) = ty {
            ty = e;
        }
        ty.class_id().is_some_and(|c| self.is_annotation_type(c))
    }

    fn ecj_leaf_value(
        &mut self,
        leaf: &Type,
        node: &SyntaxNode,
        expr: Option<&ast::Expr>,
        v: &crate::ir::Expr,
    ) -> Option<AValue> {
        let at = self.attribute_span(node);
        if matches!(leaf, Type::Primitive(_)) || leaf.class_id() == Some(self.syms().string) {
            let Some(c) = v.constant.clone() else {
                self.error(messages::ATTRIBUTE_VALUE_MUST_BE_CONSTANT, at, &[]);
                return None;
            };
            return match leaf {
                Type::Primitive(p) => {
                    let value = convert_const(c, *p)?;
                    let tag = match p {
                        PrimitiveType::Byte => b'B',
                        PrimitiveType::Char => b'C',
                        PrimitiveType::Double => b'D',
                        PrimitiveType::Float => b'F',
                        PrimitiveType::Int => b'I',
                        PrimitiveType::Long => b'J',
                        PrimitiveType::Short => b'S',
                        PrimitiveType::Boolean => b'Z',
                    };
                    Some(AValue::Const { tag, value })
                }
                _ => Some(AValue::Const {
                    tag: b's',
                    value: c,
                }),
            };
        }
        if leaf.class_id() == Some(self.syms().class) {
            let class_literal = expr.is_some_and(|e| {
                matches!(crate::lambda::strip_parens(e), ast::Expr::ClassLiteral(_))
            });
            if !class_literal {
                self.error(messages::ANNOTATION_VALUE_MUST_BE_CLASS_LITERAL, at, &[]);
                return None;
            }
            if let crate::ir::ExprKind::ClassLit(t) = &v.kind {
                return Some(AValue::Class(self.types().erasure(t)));
            }
            return None;
        }
        if let Some(c) = leaf.class_id()
            && self.is_annotation_type(c)
        {
            self.error(messages::ANNOTATION_VALUE_MUST_BE_ANNOTATION, at, &[]);
            return None;
        }
        if let Some(c) = leaf.class_id()
            && self.is_enum_class(c)
        {
            if matches!(v.ty, Type::Null) {
                self.error(messages::ENUM_ANNOTATION_MUST_BE_ENUM_CONSTANT, at, &[]);
                return None;
            }
            let named = expr.is_some_and(|e| {
                matches!(
                    crate::lambda::strip_parens(e),
                    ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_)
                )
            });
            if let crate::ir::ExprKind::StaticField { field, .. } = &v.kind
                && named
                && self.is_enum_class(field.owner)
            {
                return Some(AValue::Enum {
                    ty: field.owner,
                    name: field.name,
                });
            }
            if named
                && let crate::ir::ExprKind::StaticField { field, .. } = &v.kind
                && let Ok(Some(f)) = self
                    .model()
                    .declared_field(field.owner, field.name.as_str())
                && self
                    .model()
                    .field(f)
                    .is_some_and(|f| matches!(f.ty, Type::Array(_)))
            {
                self.error(
                    messages::ANNOTATION_VALUE_MUST_BE_ARRAY_INITIALIZER,
                    at,
                    &[],
                );
                return None;
            }
            self.error(messages::ENUM_ANNOTATION_MUST_BE_ENUM_CONSTANT, at, &[]);
            return None;
        }
        None
    }

    pub(crate) fn element_value(&mut self, expected: &Type, node: &SyntaxNode) -> Option<AValue> {
        if self.syms().ecj {
            return self.ecj_element_value(expected, node);
        }
        if let Type::Array(elem) = expected {
            let elems: Vec<SyntaxNode> = match node.kind() {
                ELEMENT_VALUE_ARRAY => node.children().collect(),
                _ => {
                    if let Some(ast::Expr::ArrayCreationExpr(n)) = ast::Expr::cast(node.clone()) {
                        let at = match n.element_type() {
                            Some(t) => self.span_at(start(t.syntax()), t.syntax()),
                            None => self.attribute_span(node),
                        };
                        self.error(messages::NEW_NOT_ALLOWED_IN_ANNOTATION, at, &[]);
                        if !self.syms().ecj {
                            self.created_elements(&n, elem);
                        }
                        return None;
                    }
                    vec![node.clone()]
                }
            };
            let mut out = Vec::new();
            let mut ok = true;
            for e in elems {
                match self.element_value(elem, &e) {
                    Some(v) => out.push(v),
                    None => ok = false,
                }
            }
            return ok.then_some(AValue::Array(out));
        }
        let error_ty = matches!(expected, Type::Error)
            || !self.syms().ecj
                && expected
                    .class_id()
                    .is_some_and(|c| crate::enter::is_unresolved_class(self.model(), c));
        if node.kind() == ELEMENT_VALUE_ARRAY {
            if !error_ty {
                let at = self.attribute_span(node);
                self.error(messages::ANNOTATION_VALUE_NOT_ALLOWABLE_TYPE, at, &[]);
            }
            for e in node.children() {
                let _ = self.element_value(&Type::Error, &e);
            }
            return None;
        }
        let expected_annotation = expected.class_id().filter(|&c| self.is_annotation_type(c));
        if let Some(c) = expected_annotation {
            if let Some(a) = ast::Annotation::cast(node.clone()) {
                return self.compound(&a, Some(c)).map(AValue::Annotation);
            }
            let at = self.attribute_span(node);
            self.error(messages::ANNOTATION_VALUE_MUST_BE_ANNOTATION, at, &[]);
            if !self.syms().ecj {
                let _ = self.element_value(&Type::Error, node);
            }
            return None;
        }
        if let Some(a) = ast::Annotation::cast(node.clone()) {
            if !error_ty {
                let at = self.attribute_span(node);
                let shown = self.display(expected);
                self.error(messages::ANNOTATION_NOT_VALID_FOR_TYPE, at, &[shown]);
            }
            self.annotation_of_missing_type(&a);
            return None;
        }
        let expr = ast::Expr::cast(node.clone())?;
        if let ast::Expr::NameExpr(n) = &expr
            && let Some(tok) = n.name()
            && self
                .untyped_var(Symbol::intern(&ast::token_name(&tok)))
                .is_some()
        {
            let at = self.attribute_span(node);
            let string = self.syms().string_type();
            if matches!(expected, Type::Primitive(_)) || *expected == string {
                self.error(messages::ATTRIBUTE_VALUE_MUST_BE_CONSTANT, at, &[]);
            } else if expected.class_id() == Some(self.syms().class) {
                self.error(messages::ANNOTATION_VALUE_MUST_BE_CLASS_LITERAL, at, &[]);
            } else if let Some(c) = expected.class_id()
                && self
                    .model()
                    .complete(c)
                    .is_ok_and(|i| i.flags.contains(Flags::ENUM))
            {
                self.error(messages::ENUM_ANNOTATION_MUST_BE_ENUM_CONSTANT, at, &[]);
            } else {
                self.error(messages::ATTRIBUTE_VALUE_MUST_BE_CONSTANT, at, &[]);
            }
            return None;
        }
        if !self.syms().ecj
            && let ast::Expr::ArrayCreationExpr(n) = &expr
        {
            if !error_ty {
                let at = self.attribute_span(node);
                self.error(messages::ANNOTATION_VALUE_NOT_ALLOWABLE_TYPE, at, &[]);
            }
            let at = match n.element_type() {
                Some(t) => self.span_at(start(t.syntax()), t.syntax()),
                None => self.attribute_span(node),
            };
            self.error(messages::NEW_NOT_ALLOWED_IN_ANNOTATION, at, &[]);
            self.created_elements(n, &Type::Error);
            return None;
        }
        let this = !self.syms().ecj
            && matches!(
                crate::lambda::strip_parens(&expr),
                ast::Expr::ThisExpr(_) | ast::Expr::SuperExpr(_)
            );
        if !this && !Self::allowed_value_tree(&expr) {
            let at = self.attribute_span(node);
            self.error(
                messages::EXPRESSION_NOT_ALLOWABLE_AS_ANNOTATION_VALUE,
                at,
                &[],
            );
            return None;
        }
        if error_ty {
            let _ = self.value(&expr);
            return None;
        }
        let string = self.syms().string_type();
        if let Type::Primitive(p) = expected {
            return self.constant_value(&expr, expected, Some(*p));
        }
        if *expected == string {
            return self.constant_value(&expr, expected, None);
        }
        if expected.class_id() == Some(self.syms().class) {
            let v = self.expr_to(&expr, expected);
            if v.is_error() {
                return None;
            }
            let inner = crate::lambda::strip_parens(&expr);
            return match (&v.kind, inner) {
                (ExprKind::ClassLit(t), ast::Expr::ClassLiteral(_)) => {
                    Some(AValue::Class(self.types().erasure(t)))
                }
                _ => {
                    let at = self.attribute_span(node);
                    self.error(messages::ANNOTATION_VALUE_MUST_BE_CLASS_LITERAL, at, &[]);
                    None
                }
            };
        }
        if let Some(c) = expected.class_id()
            && self
                .model()
                .complete(c)
                .is_ok_and(|i| i.flags.contains(Flags::ENUM))
        {
            let v = self.expr_to(&expr, expected);
            if v.is_error() {
                return None;
            }
            let inner = crate::lambda::strip_parens(&expr);
            let syntax_ok = match &inner {
                ast::Expr::NameExpr(_) => true,
                ast::Expr::FieldAccess(f) => f.receiver().is_some_and(|r| {
                    matches!(
                        crate::lambda::strip_parens(&r),
                        ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_)
                    )
                }),
                _ => false,
            };
            if let ExprKind::StaticField { field, .. } = &v.kind
                && syntax_ok
                && self
                    .model()
                    .declared_field(field.owner, field.name.as_str())
                    .ok()
                    .flatten()
                    .and_then(|f| self.model().field(f))
                    .is_some_and(|f| match self.syms().ecj {
                        true => self.is_enum_class(field.owner),
                        false => f.flags.contains(Flags::ENUM),
                    })
            {
                return Some(AValue::Enum {
                    ty: field.owner,
                    name: field.name,
                });
            }
            let at = self.attribute_span(node);
            self.error(messages::ENUM_ANNOTATION_MUST_BE_ENUM_CONSTANT, at, &[]);
            return None;
        }
        let at = self.attribute_span(node);
        self.error(messages::ANNOTATION_VALUE_NOT_ALLOWABLE_TYPE, at, &[]);
        let _ = self.value(&expr);
        None
    }

    fn attribute_span(&self, node: &SyntaxNode) -> merapi_span::Span {
        match self.syms().ecj {
            true => merapi_span::Span::new(self.cx.file, crate::unused::trimmed_range(node)),
            false => self.span_of(node),
        }
    }
    fn annotation_name_span(&self, pos: TextSize, node: &SyntaxNode) -> merapi_span::Span {
        if self.syms().ecj
            && let Some(name) = ast::Annotation::cast(node.clone()).and_then(|a| a.name())
        {
            return self.span_at(pos, name.syntax());
        }
        self.span_at(pos, node)
    }

    fn name_attribute(&mut self, mark: usize, annotation: ClassId, name: Symbol, expected: &Type) {
        let keys = [
            messages::ANNOTATION_VALUE_NOT_ALLOWABLE_TYPE,
            messages::NEW_NOT_ALLOWED_IN_ANNOTATION,
            messages::ANNOTATION_VALUE_MUST_BE_ANNOTATION,
            messages::EXPRESSION_NOT_ALLOWABLE_AS_ANNOTATION_VALUE,
            messages::ATTRIBUTE_VALUE_MUST_BE_CONSTANT,
            messages::ANNOTATION_VALUE_MUST_BE_CLASS_LITERAL,
            messages::ENUM_ANNOTATION_MUST_BE_ENUM_CONSTANT,
            messages::ANNOTATION_VALUE_MUST_BE_ARRAY_INITIALIZER,
        ];
        let owner = self.ecj_short_type(&Type::class(annotation));
        let mut leaf = expected;
        while let Type::Array(e) = leaf {
            leaf = e;
        }
        let expected_short = leaf
            .class_id()
            .map(|c| self.ecj_short_type(&Type::class(c)));
        for d in self.diags.iter_mut().skip(mark) {
            if !keys.contains(&d.key) {
                continue;
            }
            if d.key == messages::ANNOTATION_VALUE_MUST_BE_ANNOTATION {
                if d.args.is_empty()
                    && let Some(leaf) = &expected_short
                {
                    d.args = vec![owner.clone(), name.as_str().to_string(), leaf.clone()];
                }
            } else if d.args.is_empty() {
                d.args = vec![owner.clone(), name.as_str().to_string()];
            }
        }
    }

    fn constant_value(
        &mut self,
        expr: &ast::Expr,
        expected: &Type,
        prim: Option<PrimitiveType>,
    ) -> Option<AValue> {
        let v = self.expr_to(expr, expected);
        if v.is_error() || matches!(v.ty, Type::Error) {
            return None;
        }
        let Some(c) = v.constant.clone() else {
            let at = self.attribute_span(expr.syntax());
            if self.syms().ecj
                && let crate::ir::ExprKind::Unbox { expr: boxed, .. } = &v.kind
            {
                let args = [self.ecj_short_type(&boxed.ty), self.ecj_short_type(&v.ty)];
                self.error(messages::INCOMPATIBLE_TYPES, at, &args);
                return None;
            }
            self.error(messages::ATTRIBUTE_VALUE_MUST_BE_CONSTANT, at, &[]);
            return None;
        };
        let (tag, value) = match prim {
            None => (b's', c),
            Some(p) => {
                let value = convert_const(c, p)?;
                let tag = match p {
                    PrimitiveType::Byte => b'B',
                    PrimitiveType::Char => b'C',
                    PrimitiveType::Double => b'D',
                    PrimitiveType::Float => b'F',
                    PrimitiveType::Int => b'I',
                    PrimitiveType::Long => b'J',
                    PrimitiveType::Short => b'S',
                    PrimitiveType::Boolean => b'Z',
                };
                (tag, value)
            }
        };
        Some(AValue::Const { tag, value })
    }

    pub(crate) fn annotate(
        &mut self,
        mods: Option<&ast::Modifiers>,
        kind: DeclKind,
        element: &str,
    ) -> Annotated {
        let list: Vec<ast::Annotation> =
            mods.map(|m| m.annotations().collect()).unwrap_or_default();
        self.annotate_list(list, kind, element)
    }

    pub(crate) fn annotate_list(
        &mut self,
        list: Vec<ast::Annotation>,
        kind: DeclKind,
        element: &str,
    ) -> Annotated {
        let mut out = Annotated {
            decl: Vec::new(),
            types: Vec::new(),
        };
        let mut occurrences: Vec<Occurrence> = Vec::new();
        let place = match list.first() {
            Some(a)
                if matches!(kind, DeclKind::Local { .. })
                    && !self.syms().ecj
                    && owned_by_field(a.syntax()) =>
            {
                DeclKind::Field
            }
            _ => kind,
        };
        let parameters_end = list
            .first()
            .filter(|_| self.syms().ecj && matches!(kind, DeclKind::Method { .. }))
            .and_then(type_parameters_end);
        for a in list {
            let pos = start(a.syntax());
            let saved_no_var_location = self.no_var_location;
            if !self.syms().ecj
                && annotation_has_value(&a)
                && self.header_annotation_outer(&a) == Some(None)
            {
                self.no_var_location = true;
            }
            let class_annotation_type = if !self.syms().ecj
                && matches!(kind, DeclKind::Type { .. })
                && self.cx.sources.class_erroneous(self.cx.index)
            {
                a.name().and_then(|name| {
                    let segments = crate::enter::green_name_texts(name.syntax());
                    let ty = self.scope.resolve_dotted(&segments, a.syntax())?;
                    self.is_annotation_type(ty).then_some(ty)
                })
            } else {
                None
            };
            let compound = self.compound(&a, None);
            self.no_var_location = saved_no_var_location;
            if let Some(ty) = class_annotation_type {
                occurrences.push(Occurrence {
                    compound: compound.unwrap_or(Compound {
                        ty,
                        values: Vec::new(),
                    }),
                    pos,
                    node: a.syntax().clone(),
                    is_type: false,
                    is_decl: false,
                    on_result: false,
                    applicable: false,
                });
                continue;
            }
            let Some(compound) = compound else {
                continue;
            };
            let names = target_set(self.cx, compound.ty);
            if !self.syms().ecj
                && let TargetSet::Explicit(targets) = &names
                && let Some(target) = unknown_target(targets)
            {
                let at = self.span_at(pos, a.syntax());
                let shown = self.display(&Type::class(compound.ty));
                self.validation_error(
                    messages::UNKNOWN_ANNOTATION_TARGET,
                    at,
                    &[shown, target.to_string()],
                );
                continue;
            }
            let on_result =
                parameters_end.is_some_and(|end| end <= a.syntax().text_range().start());
            if on_result
                && (self.type_use(&a, false).is_none() || kind == DeclKind::Method { void: true })
            {
                continue;
            }
            if self.syms().ecj
                && kind == DeclKind::EnumConstant
                && names.any(|t| t == "TYPE_USE")
                && !names.any(|t| t == "FIELD")
            {
                let at = self.span_at(pos, a.syntax());
                self.error(
                    merapi_syntax::messages::TYPE_ANNOTATIONS_ILLEGAL_HERE,
                    at,
                    &[],
                );
                continue;
            }
            if self.syms().ecj
                && matches!(kind, DeclKind::Method { void: true })
                && names.any(|t| t == "TYPE_USE")
                && !names.any(|t| t == "METHOD")
            {
                let at = self.span_at(pos, a.syntax());
                self.error(
                    crate::ecj_messages::ILLEGAL_USAGE_OF_TYPE_ANNOTATIONS,
                    at,
                    &[],
                );
                continue;
            }
            let mut is_decl = names.any(|t| decl_applicable(t, place))
                || type_use_on_field(&names, place, self.syms().ecj);
            let mut is_type = names.any(|t| t == "TYPE_USE")
                && type_use_applicable(kind, self.var_rules(), self.source_rules());
            if !separates(kind) && is_type {
                is_decl = true;
                is_type = false;
            }
            if kind == DeclKind::RecordComponent {
                let applies = names.any(|t| {
                    matches!(
                        t,
                        "FIELD" | "PARAMETER" | "METHOD" | "TYPE_USE" | "RECORD_COMPONENT"
                    )
                });
                if !applies {
                    let (at, args) = self.not_applicable_at(&a, pos, compound.ty);
                    self.validation_error(messages::ANNOTATION_TYPE_NOT_APPLICABLE, at, &args);
                    continue;
                }
                is_decl = true;
            } else if !is_decl && !is_type {
                if self.syms().ecj {
                    let (at, args) = self.not_applicable_at(&a, pos, compound.ty);
                    if matches!(kind, DeclKind::Method { void: true })
                        && names.any(|t| t == "TYPE_USE")
                    {
                        self.validation_error(
                            crate::ecj_messages::ILLEGAL_TYPE_ANNOTATION_FOR_VOID_METHOD,
                            at,
                            &[],
                        );
                    } else {
                        self.validation_error(messages::ANNOTATION_TYPE_NOT_APPLICABLE, at, &args);
                    }
                    continue;
                }
                if !type_use_applicable(kind, self.var_rules(), self.source_rules())
                    && !names.any(|t| decl_applicable(t, place))
                {
                    occurrences.push(Occurrence {
                        compound,
                        pos,
                        node: a.syntax().clone(),
                        is_type: false,
                        is_decl: false,
                        on_result,
                        applicable: false,
                    });
                    continue;
                }
                let (at, args) = self.not_applicable_at(&a, pos, compound.ty);
                self.validation_error(messages::ANNOTATION_TYPE_NOT_APPLICABLE, at, &args);
                continue;
            }
            let functional =
                self.model().class_name(compound.ty).as_str() == "java/lang/FunctionalInterface";
            if functional
                && matches!(kind, DeclKind::Type { .. })
                && (!self.cx.info.is_interface() || self.cx.info.flags.contains(Flags::ANNOTATION))
            {
                let index = self.cx.sources.class_index(self.cx.class);
                let named = index.filter(|_| self.syms().ecj).and_then(|i| {
                    let decl = self
                        .cx
                        .sources
                        .class_node(i)
                        .and_then(ast::TypeDecl::cast)?;
                    let name = crate::enter::decl_name(&decl)?;
                    let shown = self.cx.sources.ecj_short_readable(self.model(), i, true);
                    Some((
                        merapi_span::Span::new(self.cx.file, name.text_range()),
                        shown,
                    ))
                });
                let (at, simple) = named.unwrap_or_else(|| {
                    let simple = self.display(&Type::class(self.cx.class));
                    (self.span_at(pos, a.syntax()), simple)
                });
                let args = [format!("{simple} is not a functional interface"), simple];
                self.validation_error(messages::BAD_FUNCTIONAL_INTF_ANNO, at, &args);
            }
            if functional && !matches!(kind, DeclKind::Type { .. }) {
                let at = self.span_at(pos, a.syntax());
                self.validation_error(messages::BAD_FUNCTIONAL_INTF_ANNO_NOT_TYPE, at, &[]);
            }
            occurrences.push(Occurrence {
                compound,
                pos,
                node: a.syntax().clone(),
                is_type,
                is_decl,
                on_result,
                applicable: true,
            });
        }
        if let [o] = occurrences.as_slice() {
            if !o.is_decl && !o.is_type {
                self.validation_error(
                    messages::ANNOTATION_TYPE_NOT_APPLICABLE,
                    self.span_at(o.pos, &o.node),
                    &[],
                );
                return out;
            }
            if o.is_decl {
                out.decl.push(o.compound.clone());
            }
            if o.is_type {
                out.types.push((o.compound.clone(), !o.is_decl));
            }
            return out;
        }
        let mut order: Vec<(ClassId, bool)> = Vec::new();
        for o in &occurrences {
            if !order.contains(&(o.compound.ty, o.on_result)) {
                order.push((o.compound.ty, o.on_result));
            }
        }
        let mut containers: Vec<(ClassId, ClassId, TextSize, SyntaxNode)> = Vec::new();
        for (ty, on_result) in order {
            let group: Vec<&Occurrence> = occurrences
                .iter()
                .filter(|o| o.compound.ty == ty && o.on_result == on_result)
                .collect();
            if group.len() == 1 {
                let o = group[0];
                if !o.is_decl && !o.is_type {
                    self.validation_error(
                        messages::ANNOTATION_TYPE_NOT_APPLICABLE,
                        self.span_at(o.pos, &o.node),
                        &[],
                    );
                    continue;
                }
                if o.is_decl {
                    out.decl.push(o.compound.clone());
                }
                if o.is_type {
                    out.types.push((o.compound.clone(), !o.is_decl));
                }
                continue;
            }
            if self.syms().ecj {
                self.ecj_repeatable_with_container_warning(ty, &occurrences);
            }
            let skipped = !self.syms().ecj && group.iter().all(|o| !o.is_decl && !o.is_type);
            let container = self.repeated_container(&group, kind, element, None);
            if skipped {
                let meta = self
                    .model()
                    .complete(ty)
                    .map(|i| i.annotation_meta.clone())
                    .unwrap_or_default();
                let targets: &[&Occurrence] = if container.is_some() {
                    &group[1..]
                } else if meta.repeatable.is_none() && !meta.repeatable_present {
                    &group[..1]
                } else if meta.repeatable == Some(ty) {
                    &group[..]
                } else {
                    &[]
                };
                let spans: Vec<_> = targets.iter().map(|o| (o.pos, o.node.clone())).collect();
                for (pos, node) in spans {
                    self.validation_error(
                        messages::ANNOTATION_TYPE_NOT_APPLICABLE,
                        self.span_at(pos, &node),
                        &[],
                    );
                }
            }
            if let Some(container) = container {
                if skipped {
                    continue;
                }
                let first = group[0];
                containers.push((container.ty, ty, first.pos, first.node.clone()));
                let names = target_set(self.cx, container.ty);
                let c_decl = names.any(|t| decl_applicable(t, kind))
                    || kind == DeclKind::RecordComponent
                    || (!separates(kind) && names.any(|t| t == "TYPE_USE"));
                let c_type = separates(kind)
                    && names.any(|t| t == "TYPE_USE")
                    && type_use_applicable(kind, self.var_rules(), self.source_rules());
                if first.is_decl && c_decl {
                    out.decl.push(container.clone());
                }
                if first.is_type && c_type {
                    out.types.push((container, !first.is_decl));
                }
            }
        }
        for (container, repeatable, pos, node) in &containers {
            if let Some(manual) = occurrences.iter().find(|o| o.compound.ty == *container) {
                let container_shown = self.display(&Type::class(*container));
                if self.syms().ecj {
                    let at = self.annotation_name_span(*pos, node);
                    let repeatable_shown = self.display(&Type::class(*repeatable));
                    self.error(
                        messages::INVALID_REPEATABLE_ANNOTATION_REPEATED_AND_CONTAINER_PRESENT,
                        at,
                        &[repeatable_shown, container_shown],
                    );
                } else {
                    let at = self.span_at(manual.pos, &manual.node);
                    self.error(
                        messages::INVALID_REPEATABLE_ANNOTATION_REPEATED_AND_CONTAINER_PRESENT,
                        at,
                        &[container_shown],
                    );
                }
            }
        }
        out
    }

    fn ecj_repeatable_with_container_warning(
        &mut self,
        repeated: ClassId,
        occurrences: &[Occurrence],
    ) {
        let Ok(info) = self.model().complete(repeated) else {
            return;
        };
        let values: Vec<_> = info
            .methods
            .iter()
            .filter(|m| m.name.as_str() == "value" && m.params.is_empty())
            .collect();
        let [method] = values.as_slice() else {
            return;
        };
        let Type::Array(element) = &method.ret else {
            return;
        };
        if matches!(**element, Type::Array(_)) {
            return;
        }
        let Some(element) = element.class_id() else {
            return;
        };
        if !self.is_annotation_type(element)
            || self
                .model()
                .complete(element)
                .is_ok_and(|i| i.annotation_meta.repeatable.is_none())
        {
            return;
        }
        let Some(occurrence) = occurrences.iter().find(|o| o.compound.ty == element) else {
            return;
        };
        let at = self.annotation_name_span(occurrence.pos, &occurrence.node);
        let args = [
            self.display(&Type::class(element)),
            self.display(&Type::class(repeated)),
        ];
        let d = Diagnostic::warning(crate::ecj_messages::REPEATABLE_WITH_REPEATING_CONTAINER)
            .arg(args[0].clone())
            .arg(args[1].clone())
            .at(at);
        self.diags.push(d);
    }

    fn repeated_container(
        &mut self,
        group: &[&Occurrence],
        kind: DeclKind,
        element: &str,
        type_use: Option<bool>,
    ) -> Option<Compound> {
        let ty = group[0].compound.ty;
        let shown = self.display(&Type::class(ty));
        let meta = self
            .model()
            .complete(ty)
            .map(|i| i.annotation_meta.clone())
            .unwrap_or_default();
        if !self.syms().ecj && meta.repeatable_present && meta.repeatable.is_none() {
            for o in group {
                let at = self.span_at(o.pos, &o.node);
                self.error(
                    messages::INVALID_REPEATABLE_ANNOTATION,
                    at,
                    std::slice::from_ref(&shown),
                );
            }
            self.suppress_missing_defaults(group);
            return None;
        }
        let container = match meta.repeatable {
            Some(container) if container == ty && !self.syms().ecj => {
                return None;
            }
            Some(container) if container != ty => container,
            _ => {
                let items: &[&Occurrence] = if self.syms().ecj { group } else { &group[1..] };
                for o in items {
                    let at = self.annotation_name_span(o.pos, &o.node);
                    if self.syms().ecj {
                        self.validation_error(
                            messages::DUPLICATE_ANNOTATION_MISSING_CONTAINER,
                            at,
                            std::slice::from_ref(&shown),
                        );
                    } else {
                        self.error(
                            messages::DUPLICATE_ANNOTATION_MISSING_CONTAINER,
                            at,
                            std::slice::from_ref(&shown),
                        );
                    }
                }
                return None;
            }
        };
        let container_result = self.model().complete(container);
        if !self.syms().ecj
            && container_result
                .as_ref()
                .is_err_and(|e| e.kind == merapi_model::ErrorKind::NotFound && e.detail.is_none())
        {
            let first = group[0];
            let at = self.span_at(first.pos, &first.node);
            let d = crate::enter::missing_class_file(self.model(), container, at);
            self.diags.push(d);
            let container_shown = self.display(&Type::class(container));
            for o in &group[1..] {
                let at = self.span_at(o.pos, &o.node);
                self.error(
                    messages::INVALID_REPEATABLE_ANNOTATION_NO_VALUE,
                    at,
                    std::slice::from_ref(&container_shown),
                );
            }
            return None;
        }
        if container == ty {
            return None;
        }
        let value = container_result.ok().and_then(|info| {
            info.methods
                .iter()
                .find(|m| m.name.as_str() == "value" && m.params.is_empty())
                .map(|m| m.ret.clone())
        });
        let expected = Type::array(Type::class(ty));
        let container_shown = self.display(&Type::class(container));
        let mut valid = true;
        let items: &[&Occurrence] = if self.syms().ecj { &group[..1] } else { group };
        for o in items {
            let at = self.annotation_name_span(o.pos, &o.node);
            match &value {
                None => {
                    self.error(
                        messages::INVALID_REPEATABLE_ANNOTATION_NO_VALUE,
                        at,
                        std::slice::from_ref(&container_shown),
                    );
                    valid = false;
                }
                Some(ret) if *ret != expected => {
                    let args = [
                        container_shown.clone(),
                        self.display(ret),
                        self.display(&expected),
                    ];
                    self.error(
                        messages::INVALID_REPEATABLE_ANNOTATION_VALUE_RETURN,
                        at,
                        &args,
                    );
                    valid = false;
                }
                _ => {}
            }
        }
        if !valid {
            if !self.syms().ecj {
                self.suppress_missing_defaults(group);
            }
            return None;
        }
        let compound = Compound {
            ty: container,
            values: vec![(
                Symbol::intern("value"),
                AValue::Array(
                    group
                        .iter()
                        .map(|o| AValue::Annotation(o.compound.clone()))
                        .collect(),
                ),
            )],
        };
        let first = group[0];
        let at = self.annotation_name_span(first.pos, &first.node);
        let names = target_set(self.cx, container);
        match type_use {
            Some(type_param) => {
                let applicable = match names {
                    TargetSet::Default => type_param && self.annotates_type_parameters_by_default(),
                    _ => names.any(|t| t == "TYPE_USE" || (type_param && t == "TYPE_PARAMETER")),
                };
                if !applicable && type_param {
                    let args = if self.syms().ecj {
                        vec![shown.clone(), container_shown.clone()]
                    } else {
                        vec![container_shown.clone(), element.to_string()]
                    };
                    self.error(
                        messages::INVALID_REPEATABLE_ANNOTATION_NOT_APPLICABLE,
                        at,
                        &args,
                    );
                } else if !applicable {
                    let args = if self.syms().ecj {
                        vec![shown.clone(), container_shown.clone()]
                    } else {
                        vec![container_shown.clone()]
                    };
                    self.error(
                        messages::INVALID_REPEATABLE_ANNOTATION_NOT_APPLICABLE_IN_CONTEXT,
                        at,
                        &args,
                    );
                }
            }
            None => {
                let applicable = group.iter().all(|o| o.applicable)
                    && (names.any(|t| decl_applicable(t, kind))
                        || (names.any(|t| t == "TYPE_USE")
                            && type_use_applicable(kind, self.var_rules(), self.source_rules())));
                if !applicable && kind != DeclKind::RecordComponent {
                    let args = if self.syms().ecj {
                        vec![shown.clone(), container_shown.clone()]
                    } else {
                        vec![container_shown.clone(), element.to_string()]
                    };
                    self.error(
                        messages::INVALID_REPEATABLE_ANNOTATION_NOT_APPLICABLE,
                        at,
                        &args,
                    );
                }
            }
        }
        let missing = self.model().complete(container).is_ok_and(|info| {
            info.methods.iter().any(|m| {
                m.name.as_str() != "value"
                    && m.params.is_empty()
                    && !m.flags.contains(Flags::STATIC)
                    && !m.flags.contains(Flags::ANNOTATION_DEFAULT)
                    && !m.is_constructor()
                    && !m.is_static_init()
            })
        });
        if missing {
            self.error(
                messages::DUPLICATE_ANNOTATION_INVALID_REPEATED,
                at,
                &[shown],
            );
        }
        Some(compound)
    }

    fn suppress_missing_defaults(&self, group: &[&Occurrence]) {
        let positions: Vec<TextSize> = group.iter().map(|o| o.pos).collect();
        VALIDATION.with(|v| {
            v.borrow_mut().retain(|d| {
                let key = d.key;
                let missing = key == messages::ANNOTATION_MISSING_DEFAULT_VALUE
                    || key == messages::ANNOTATION_MISSING_DEFAULT_VALUE_1;
                if !missing {
                    return true;
                }
                let at = d.primary.as_ref().map(|l| l.span);
                !at.is_some_and(|span| {
                    span.file == self.cx.file && positions.contains(&span.range.start())
                })
            });
        });
    }
}

fn convert_const(c: Const, p: PrimitiveType) -> Option<Const> {
    let as_f64 = |c: &Const| -> f64 {
        match c {
            Const::Int(v) => *v as f64,
            Const::Long(v) => *v as f64,
            Const::Float(v) => *v as f64,
            Const::Double(v) => *v,
            Const::String(_) => 0.0,
        }
    };
    let as_i64 = |c: &Const| -> i64 {
        match c {
            Const::Int(v) => *v as i64,
            Const::Long(v) => *v,
            Const::Float(v) => *v as i64,
            Const::Double(v) => *v as i64,
            Const::String(_) => 0,
        }
    };
    if matches!(c, Const::String(_)) {
        return None;
    }
    Some(match p {
        PrimitiveType::Long => Const::Long(as_i64(&c)),
        PrimitiveType::Float => Const::Float(as_f64(&c) as f32),
        PrimitiveType::Double => match c {
            Const::Float(v) => Const::Double(v as f64),
            other => Const::Double(as_f64(&other)),
        },
        PrimitiveType::Byte => Const::Int(as_i64(&c) as i8 as i32),
        PrimitiveType::Short => Const::Int(as_i64(&c) as i16 as i32),
        PrimitiveType::Char => Const::Int(as_i64(&c) as u16 as i32),
        PrimitiveType::Int | PrimitiveType::Boolean => Const::Int(as_i64(&c) as i32),
    })
}

fn inner_depth(cx: &ClassCx<'_>, mut c: ClassId) -> usize {
    let mut depth = 0;
    while cx.sources.has_outer_instance(cx.model, c) {
        let Some(o) = cx.sources.outer_class(cx.model, c) else {
            break;
        };
        depth += 1;
        c = o;
        if depth > 64 {
            break;
        }
    }
    depth
}

pub(crate) enum TypePath {
    Path(Vec<(u8, u8)>),
    Qualified(String, Vec<(u8, u8)>),
    None,
}

fn qualified_type_position(ty: &ast::Type) -> Option<TextSize> {
    let mut leaf = Some(ty.clone());
    while let Some(ast::Type::ArrayType(a)) = &leaf {
        leaf = a.element();
    }
    match &leaf {
        Some(ast::Type::ClassType(ct)) if ct.type_arguments().is_some() => {
            ct.type_arguments().map(|a| a.syntax().text_range().start())
        }
        Some(ast::Type::ClassType(ct)) => {
            if let Some(a) = green_annotation_nodes(ct.syntax()).into_iter().next() {
                return Some(a.text_range().start());
            }
            ct.syntax()
                .children_with_tokens()
                .filter_map(|t| t.into_token())
                .find(|t| t.kind() == DOT)
                .map(|t| t.text_range().start())
        }
        _ => None,
    }
}

pub(crate) fn type_path(
    cx: &ClassCx<'_>,
    syntax: Option<&ast::Type>,
    ty: &Type,
    extra_dims: usize,
) -> TypePath {
    let mut path = Vec::new();
    let mut t = ty.clone();
    while let Type::Array(e) = t {
        path.push((0u8, 0u8));
        t = (*e).clone();
    }
    let _ = extra_dims;
    let Some(c) = t.class_id() else {
        return TypePath::Path(path);
    };
    let mut element = syntax.cloned();
    while let Some(ast::Type::ArrayType(a)) = &element {
        element = a.element();
    }
    let qualifier = match &element {
        Some(ast::Type::ClassType(ct)) => ct.qualifier(),
        _ => None,
    };
    let mut current = c;
    let mut q = qualifier;
    let qualifier_name = match cx.sources.outer_class(cx.model, c) {
        Some(outer) => cx.types.member_class_name(outer),
        None => cx
            .model
            .package_name(cx.model.class_package(c))
            .as_str()
            .replace('/', "."),
    };
    while let Some(outer_syntax) = q {
        if !cx.sources.has_outer_instance(cx.model, current) {
            for _ in 0..inner_depth(cx, current) {
                path.push((1, 0));
            }
            return TypePath::Qualified(qualifier_name, path);
        }
        let Some(o) = cx.sources.outer_class(cx.model, current) else {
            return TypePath::None;
        };
        current = o;
        q = outer_syntax.qualifier();
    }
    for _ in 0..inner_depth(cx, current) {
        path.push((1, 0));
    }
    TypePath::Path(path)
}

impl Attr<'_, '_> {
    pub(crate) fn body_annotations(
        &mut self,
        mods: Option<&ast::Modifiers>,
        ty: Option<&ast::Type>,
        kind: DeclKind,
        name: &str,
    ) -> Vec<Compound> {
        let mut decl = Vec::new();
        if mods.is_some_and(|m| m.annotations().next().is_some()) {
            decl = self.annotate(mods, kind, name).decl;
            let moved = VALIDATION.with(|v| std::mem::take(&mut *v.borrow_mut()));
            self.diags.extend(moved);
        }
        let mut out = Vec::new();
        if let Some(t) = ty
            && green_has_annotation(&t.syntax().green())
        {
            let mark = self.diags.len();
            let saved = self.no_static_fallback;
            self.no_static_fallback = true;
            self.validate_annotated_type(t);
            self.inner_type_annotations(t, &Type::Error, Vec::new(), &mut out);
            self.no_static_fallback = saved;
            self.defer_type_annotation_diags(mark);
        }
        decl
    }

    pub(crate) fn collect_type_annos(
        &mut self,
        parent: &SyntaxNode,
        ty: &ast::Type,
        resolved: &Type,
    ) -> Vec<PathAnno> {
        self.collect_type_annos_with_base(parent, ty, resolved, Vec::new())
    }

    pub(crate) fn collect_type_annos_with_base(
        &mut self,
        parent: &SyntaxNode,
        ty: &ast::Type,
        resolved: &Type,
        base: Vec<(u8, u8)>,
    ) -> Vec<PathAnno> {
        self.collect_type_annos_parts(parent, ty, resolved, base).0
    }

    pub(crate) fn inner_path(&self, ty: &Type) -> Vec<(u8, u8)> {
        let depth = ty.class_id().map_or(0, |c| inner_depth(self.cx, c));
        vec![(1u8, 0u8); depth]
    }

    pub(crate) fn preceding_path(&self, ty: &ast::Type, resolved: &Type) -> Vec<(u8, u8)> {
        let dims = type_array_depth(Some(ty));
        let mut path = vec![(0u8, 0u8); dims];
        if let TypePath::Path(inner) | TypePath::Qualified(_, inner) =
            type_path(self.cx, Some(ty), &strip_arrays(resolved, dims), 0)
        {
            path.extend(inner);
        }
        path
    }

    pub(crate) fn collect_type_annos_parts(
        &mut self,
        parent: &SyntaxNode,
        ty: &ast::Type,
        resolved: &Type,
        base: Vec<(u8, u8)>,
    ) -> (Vec<PathAnno>, usize) {
        let _ = parent;
        let mut preceding: Vec<ast::Annotation> = Vec::new();
        let mut mods_annos: Vec<ast::Annotation> = Vec::new();
        let mut node = ty.syntax().clone();
        'climb: loop {
            let mut cur = node.prev_sibling();
            let mut climbed = false;
            while let Some(sib) = cur {
                if sib.kind() == MODIFIERS {
                    mods_annos.extend(sib.children().filter_map(ast::Annotation::cast));
                    break 'climb;
                }
                match ast::Annotation::cast(sib.clone()) {
                    Some(a) => preceding.push(a),
                    None => break 'climb,
                }
                cur = sib.prev_sibling();
                climbed = true;
            }
            let _ = climbed;
            match node.parent() {
                Some(p) if p.kind() != ty.syntax().kind() => {
                    node = p;
                }
                _ => break,
            }
        }
        preceding.reverse();
        let declared = !mods_annos.is_empty();
        mods_annos.extend(preceding);
        let preceding = mods_annos;
        let preceding_nodes: Vec<SyntaxNode> =
            preceding.iter().map(|a| a.syntax().clone()).collect();
        if preceding.is_empty() && !green_has_annotation(&ty.syntax().green()) {
            return (Vec::new(), 0);
        }
        let mark = self.diags.len();
        let queues = snapshot_queues();
        let mut out = Vec::new();
        let saved = self.scope.hidden_body;
        if !matches!(
            parent.kind(),
            LOCAL_VAR_DECL | RESOURCE | CATCH_PARAMETER | TYPE_PATTERN | PARAMETER
        ) {
            self.hide_body_names(ty.syntax());
        }
        if !preceding.is_empty() {
            let mut path = base.clone();
            let options = &self.cx.sources.options;
            if declared
                && options.javac < 21
                && !options.ecj.active
                && matches!(resolved, Type::Array(_))
            {
                path.extend(vec![(0u8, 0u8); type_array_depth(Some(ty))]);
            } else {
                path.extend(self.preceding_path(ty, &strip_arrays(resolved, base.len())));
            }
            out.extend(
                self.type_use_list(preceding, false, "")
                    .into_iter()
                    .map(|c| (c, path.clone(), 0)),
            );
        }
        let preceding_len = out.len();
        let stripped = strip_arrays(resolved, base.len());
        self.inner_type_annotations(ty, &stripped, base, &mut out);
        self.scope.hidden_body = saved;
        let mut kept: Vec<Diagnostic> = self
            .diags
            .drain(mark..)
            .filter(|d| d.key == messages::ILLEGAL_TYPE_ANNOTATIONS_IN_STATIC_MEMBER_ACCESS)
            .collect();
        self.diags.truncate(mark);
        restore_queues(queues);
        self.diags.append(&mut kept);
        if matches!(
            parent.kind(),
            LOCAL_VAR_DECL | RESOURCE | CATCH_PARAMETER | TYPE_PATTERN | PARAMETER
        ) {
            let kind = match parent.kind() {
                PARAMETER => DeclKind::Parameter,
                CATCH_PARAMETER if !self.syms().ecj => DeclKind::Parameter,
                _ => DeclKind::Local { var: false },
            };
            self.check_preceding_qualified(&preceding_nodes, ty, &stripped, kind);
        }
        if parent.kind() != INSTANCEOF_EXPR {
            self.check_preceding_static(&preceding_nodes, ty, &stripped);
        }
        (out, preceding_len)
    }

    fn ecj_static_access_open(&self) -> bool {
        self.cx.sources.options.ecj.active && !self.speculative
    }

    fn static_chain(&self, leaf: ClassId) -> Vec<ClassId> {
        let mut chain = vec![leaf];
        while chain.len() < 64 {
            let Some(outer) = self
                .cx
                .sources
                .outer_class(self.cx.model, *chain.last().unwrap())
            else {
                break;
            };
            if chain.contains(&outer) {
                break;
            }
            chain.push(outer);
        }
        chain
    }

    fn syntax_chain(&self, leaf_seg: &ast::ClassType) -> Vec<ClassId> {
        let mut segs = vec![leaf_seg.clone()];
        while let Some(q) = segs.last().and_then(|s| s.qualifier()) {
            segs.push(q);
        }
        let mut names: Vec<String> = Vec::new();
        for s in segs.iter().rev() {
            let Some(tok) = crate::enter::green_name_tok(s.syntax()) else {
                return Vec::new();
            };
            names.push(tok.as_str().to_string());
        }
        self.scope
            .resolve_dotted(&names, leaf_seg.syntax())
            .map(|leaf| self.static_chain(leaf))
            .unwrap_or_default()
    }

    fn is_static_member(&self, class: ClassId) -> bool {
        self.cx.sources.outer_class(self.cx.model, class).is_some()
            && !self.cx.sources.has_outer_instance(self.cx.model, class)
    }

    fn pure_type_use(&self, class: ClassId) -> bool {
        matches!(targets(self.cx, class), Some(t) if !t.is_empty() && t.iter().all(|n| n.as_str() == "TYPE_USE"))
    }

    fn anno_class(&self, a: &ast::Annotation) -> Option<ClassId> {
        let name = a.name()?;
        let segments = crate::enter::green_name_texts(name.syntax());
        self.scope.resolve_dotted(&segments, a.syntax())
    }

    fn reject_static_qualifier_annos(&mut self, annos: &[SyntaxNode], next: ClassId) {
        if !self.ecj_static_access_open()
            || annos.is_empty()
            || !self.is_static_member(next)
            || self.scope.inaccessible_member_type(&Type::class(next))
        {
            return;
        }
        let at = self.span_at(start(&annos[0]), annos.last().unwrap());
        self.error(
            messages::ILLEGAL_TYPE_ANNOTATIONS_IN_STATIC_MEMBER_ACCESS,
            at,
            &[],
        );
    }

    fn names_top_level_type(&self, syntax: &ast::Type, ty: &Type) -> bool {
        match (syntax, ty) {
            (ast::Type::ArrayType(a), Type::Array(e)) => a
                .element()
                .is_some_and(|s| self.names_top_level_type(&s, e)),
            (_, Type::Array(e)) => self.names_top_level_type(syntax, e),
            _ => {
                let class = ty.class_id();
                class.is_some_and(|c| self.cx.sources.outer_class(self.cx.model, c).is_none())
            }
        }
    }

    fn check_preceding_qualified(
        &mut self,
        annos: &[SyntaxNode],
        ty: &ast::Type,
        resolved: &Type,
        kind: DeclKind,
    ) {
        if annos.is_empty() || self.speculative {
            return;
        }
        let mut resolved = resolved;
        while let Type::Array(e) = resolved {
            resolved = e;
        }
        let TypePath::Qualified(..) = type_path(self.cx, Some(ty), resolved, 0) else {
            return;
        };
        let ecj = self.syms().ecj;
        let place =
            match matches!(kind, DeclKind::Local { .. }) && !ecj && owned_by_field(&annos[0]) {
                true => DeclKind::Field,
                false => kind,
            };
        if ecj && self.ecj_static_chain(resolved, Some(ty)) == Some(false) {
            return;
        }
        let only: Vec<(SyntaxNode, ClassId)> = annos
            .iter()
            .filter_map(|n| {
                let c = self.anno_class(&ast::Annotation::cast(n.clone())?)?;
                let names = target_set(self.cx, c);
                let applies =
                    names.any(|t| t == "TYPE_USE") && !names.any(|t| decl_applicable(t, place));
                applies.then(|| (n.clone(), c))
            })
            .collect();
        if only.is_empty() {
            return;
        }
        let shown: Vec<String> = only
            .iter()
            .map(|(_, c)| format!("@{}", self.display(&Type::class(*c))))
            .collect();
        let what = match shown.len() {
            1 => format!("type annotation {} is", shown[0]),
            _ => format!("type annotations {} are", shown.join(",")),
        };
        let dot = qualified_type_position(ty);
        let qualifier = resolved
            .class_id()
            .map(|c| match self.cx.sources.outer_class(self.cx.model, c) {
                Some(outer) => self.types().member_class_name(outer),
                None => self
                    .model()
                    .package_name(self.model().class_package(c))
                    .as_str()
                    .replace('/', "."),
            })
            .unwrap_or_default();
        let simple = self.display(resolved);
        let args = [what, qualifier, format!("{} {}", shown.join(" "), simple)];
        let key = messages::TYPE_ANNOTATION_INADMISSIBLE;
        let first = self.span_at(start(&only[0].0), &only[0].0);
        if ecj
            && self
                .diags
                .iter()
                .any(|d| d.key == key && d.primary.as_ref().is_some_and(|l| l.span == first))
        {
            return;
        }
        if ecj {
            for (n, _) in &only {
                let at = self.annotation_name_span(start(n), n);
                self.error(messages::TYPE_ANNOTATION_INADMISSIBLE, at, &args);
            }
        } else {
            let pos = dot.unwrap_or_else(|| start(ty.syntax()));
            let at = self.span_at(pos, ty.syntax());
            self.error(messages::TYPE_ANNOTATION_INADMISSIBLE, at, &args);
        }
    }

    fn check_preceding_static(&mut self, annos: &[SyntaxNode], ty: &ast::Type, resolved: &Type) {
        if !self.ecj_static_access_open() || annos.is_empty() {
            return;
        }
        let mut node = Some(ty.clone());
        while let Some(ast::Type::ArrayType(a)) = &node {
            node = a.element();
        }
        let Some(ast::Type::ClassType(ct)) = &node else {
            return;
        };
        if ct.qualifier().is_none() {
            return;
        }
        let chain = match resolved.class_id() {
            Some(leaf) => self.static_chain(leaf),
            None => self.syntax_chain(ct),
        };
        if !chain.iter().any(|&c| self.is_static_member(c))
            || chain
                .iter()
                .any(|&c| self.scope.inaccessible_member_type(&Type::class(c)))
        {
            return;
        }
        for n in annos {
            let Some(a) = ast::Annotation::cast(n.clone()) else {
                continue;
            };
            let Some(c) = self.anno_class(&a) else {
                continue;
            };
            if self.pure_type_use(c) {
                let at = self.span_at(start(a.syntax()), a.syntax());
                self.error(
                    messages::ILLEGAL_TYPE_ANNOTATIONS_IN_STATIC_MEMBER_ACCESS,
                    at,
                    &[],
                );
            }
        }
    }

    fn ecj_static_chain(&self, ty: &Type, syntax: Option<&ast::Type>) -> Option<bool> {
        let mut t = ty;
        while let Type::Array(e) = t {
            t = e;
        }
        let Some(mut node) = syntax.cloned() else {
            let chain = self.static_chain(t.class_id()?);
            return chain
                .iter()
                .any(|&c| self.is_static_member(c))
                .then_some(false);
        };
        while let ast::Type::ArrayType(a) = &node {
            node = a.element()?;
        }
        let ast::Type::ClassType(ct) = &node else {
            return None;
        };
        let chain = match t.class_id() {
            Some(leaf) => self.static_chain(leaf),
            None => self.syntax_chain(ct),
        };
        if !chain.iter().any(|&c| self.is_static_member(c)) {
            return None;
        }
        let mut segs = 1usize;
        let mut q = ct.qualifier();
        while let Some(qq) = q {
            segs += 1;
            q = qq.qualifier();
        }
        Some(segs > chain.len())
    }

    fn decl_anno_nodes(
        &self,
        target: TypeTarget,
        syntax: Option<&ast::Type>,
        node: &SyntaxNode,
    ) -> Vec<SyntaxNode> {
        let mods = if matches!(target, TypeTarget::Receiver) {
            syntax
                .and_then(|s| {
                    s.syntax()
                        .ancestors()
                        .find(|a| a.kind() == RECEIVER_PARAMETER)
                })
                .and_then(|r| r.children().find(|c| c.kind() == MODIFIERS))
        } else {
            node.children().find(|c| c.kind() == MODIFIERS)
        };
        mods.map(|m| m.children().filter(|c| c.kind() == ANNOTATION).collect())
            .unwrap_or_default()
    }

    pub(crate) fn check_first_segment_annos(
        &mut self,
        annos: &[SyntaxNode],
        ty: &ast::Type,
        resolved: &Type,
    ) {
        if !self.ecj_static_access_open() || annos.is_empty() {
            return;
        }
        let mut node = Some(ty.clone());
        while let Some(ast::Type::ArrayType(a)) = &node {
            node = a.element();
        }
        let Some(ast::Type::ClassType(ct)) = &node else {
            return;
        };
        let mut segs = 1usize;
        let mut q = ct.qualifier();
        while let Some(qq) = q {
            segs += 1;
            q = qq.qualifier();
        }
        if segs < 2 {
            return;
        }
        let chain = match resolved.class_id() {
            Some(leaf) => self.static_chain(leaf),
            None => self.syntax_chain(ct),
        };
        let Some(&next) = chain.get(segs - 2) else {
            return;
        };
        if !self.is_static_member(next) {
            return;
        }
        let at = self.span_at(start(&annos[0]), annos.last().unwrap());
        self.error(
            messages::ILLEGAL_TYPE_ANNOTATIONS_IN_STATIC_MEMBER_ACCESS,
            at,
            &[],
        );
    }

    pub(crate) fn receiver_declaration_annotations(&mut self, mods: &ast::Modifiers) {
        self.non_type_use_annotations(mods.annotations());
    }

    pub(crate) fn non_type_use_annotations(&mut self, list: impl Iterator<Item = ast::Annotation>) {
        for a in list {
            let Some(name) = a.name() else {
                continue;
            };
            let segments = crate::enter::green_name_texts(name.syntax());
            let Some(c) = self.scope.resolve_dotted(&segments, a.syntax()) else {
                continue;
            };
            let at = self.span_at(start(a.syntax()), a.syntax());
            let shown = self.display(&Type::class(c));
            if self.syms().ecj {
                match targets(self.cx, c) {
                    None => self.error(messages::EXPLICIT_ANNOTATION_TARGET_REQUIRED, at, &[shown]),
                    Some(t) if !t.iter().any(|n| n.as_str() == "TYPE_USE") => self.error(
                        messages::ANNOTATION_TYPE_NOT_APPLICABLE_TO_TYPE,
                        at,
                        &[shown],
                    ),
                    _ => {}
                }
            } else {
                let type_use =
                    targets(self.cx, c).is_some_and(|t| t.iter().any(|n| n.as_str() == "TYPE_USE"));
                if !type_use {
                    self.error(
                        messages::ANNOTATION_TYPE_NOT_APPLICABLE_TO_TYPE,
                        at,
                        &[shown],
                    );
                }
            }
        }
    }

    fn annotates_type_parameters_by_default(&self) -> bool {
        let options = &self.cx.sources.options;
        self.syms().ecj || options.source >= 14 && options.javac >= 21
    }

    fn type_use(&mut self, a: &ast::Annotation, type_param: bool) -> Option<Compound> {
        self.type_use_checked(a, type_param)
            .and_then(|(c, ok)| ok.then_some(c))
    }

    fn type_use_checked(
        &mut self,
        a: &ast::Annotation,
        type_param: bool,
    ) -> Option<(Compound, bool)> {
        let c = self.compound(a, None)?;
        let found = targets(self.cx, c.ty);
        if !self.syms().ecj
            && let Some(target) = found.and_then(unknown_target)
        {
            let at = self.span_at(start(a.syntax()), a.syntax());
            let shown = self.display(&Type::class(c.ty));
            self.validation_error(
                messages::UNKNOWN_ANNOTATION_TARGET,
                at,
                &[shown, target.to_string()],
            );
            return Some((c, false));
        }
        let ok = match found {
            Some(t) => t.iter().any(|n| {
                n.as_str() == "TYPE_USE" || (type_param && n.as_str() == "TYPE_PARAMETER")
            }),
            None => type_param && self.annotates_type_parameters_by_default(),
        };
        if !ok {
            let suppressed = a.syntax().parent().is_some_and(|p| {
                p.kind() == CLASS_TYPE
                    && !p.parent().is_some_and(|gp| gp.kind() == CLASS_TYPE)
                    && self
                        .cx
                        .sources
                        .javac_erroneous_ref(self.cx.index, p.text_range().start())
            });
            if !suppressed {
                let at = if self.cx.sources.options.ecj.active {
                    match a.name() {
                        Some(name) => self.span_at(start(a.syntax()), name.syntax()),
                        None => self.span_at(start(a.syntax()), a.syntax()),
                    }
                } else {
                    self.span_at(start(a.syntax()), a.syntax())
                };
                let shown = self.display(&Type::class(c.ty));
                let annotation_method_header = self.syms().ecj
                    && a.syntax()
                        .ancestors()
                        .find(|n| n.kind() == METHOD_DECL)
                        .is_some_and(|m| {
                            m.ancestors().any(|n| n.kind() == ANNOTATION_TYPE_DECL)
                                && m.children()
                                    .find(|n| n.kind() == TYPE_PARAMETERS)
                                    .is_some_and(|tps| {
                                        let start = start(a.syntax());
                                        let after_tps = start >= tps.text_range().end();
                                        let before_ret =
                                            m.children().find_map(ast::Type::cast).is_none_or(
                                                |t| start <= t.syntax().text_range().start(),
                                            );
                                        after_tps && before_ret
                                    })
                        });
                if annotation_method_header {
                    self.validation_error(
                        merapi_syntax::messages::TYPE_ANNOTATIONS_ILLEGAL_HERE,
                        at,
                        &[],
                    );
                } else {
                    let key = if found.is_none() {
                        messages::EXPLICIT_ANNOTATION_TARGET_REQUIRED
                    } else {
                        messages::ANNOTATION_TYPE_NOT_APPLICABLE_TO_TYPE
                    };
                    self.validation_error(key, at, &[shown]);
                }
            }
            return self.syms().ecj.then_some((c, false));
        }
        Some((c, true))
    }

    pub(crate) fn direct_annotations(
        &mut self,
        node: &SyntaxNode,
        path: &[(u8, u8)],
        out: &mut Vec<PathAnno>,
    ) {
        let list: Vec<ast::Annotation> = green_annotation_nodes(node)
            .into_iter()
            .filter_map(ast::Annotation::cast)
            .collect();
        for c in self.type_use_list(list, false, "") {
            out.push((c, path.to_vec(), 0));
        }
    }

    pub(crate) fn dims_annotations(&mut self, parent: &SyntaxNode, offset: usize) -> Vec<PathAnno> {
        let dims_node = if parent.kind() == DIMS {
            Some(parent.clone())
        } else {
            let base = parent.text_range().start();
            let green = parent.green();
            let mut pos = base;
            let mut found = None;
            for child in green.children() {
                if let Some(node) = child.as_node()
                    && node.kind().0 == DIMS as u16
                {
                    let range = TextRange::at(pos, node.text_len());
                    found = child_node_at(parent, range);
                    break;
                }
                pos += child.text_len();
            }
            found
        };
        let Some(dims_node) = dims_node else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut group: Vec<ast::Annotation> = Vec::new();
        let mut k = 0usize;
        let base = dims_node.text_range().start();
        let green = dims_node.green();
        let mut pos = base;
        for child in green.children() {
            match child {
                rowan::NodeOrToken::Node(node) => {
                    if node.kind().0 == ANNOTATION as u16
                        && let Some(n) =
                            child_node_at(&dims_node, TextRange::at(pos, node.text_len()))
                        && let Some(a) = ast::Annotation::cast(n)
                    {
                        group.push(a);
                    }
                }
                rowan::NodeOrToken::Token(token) if token.kind().0 == L_BRACK as u16 => {
                    if !group.is_empty() {
                        let path = vec![(0u8, 0u8); offset + k];
                        for c in self.type_use_list(std::mem::take(&mut group), false, "") {
                            out.push((c, path.clone(), 0));
                        }
                    }
                    k += 1;
                }
                _ => {}
            }
            pos += child.text_len();
        }
        out
    }

    pub(crate) fn type_use_list(
        &mut self,
        list: Vec<ast::Annotation>,
        type_param: bool,
        element: &str,
    ) -> Vec<Compound> {
        let mut occurrences = Vec::new();
        for a in list {
            let saved_no_var_location = self.no_var_location;
            if !self.syms().ecj
                && annotation_has_value(&a)
                && self.header_annotation_outer(&a) == Some(None)
            {
                self.no_var_location = true;
            }
            let checked = self.type_use_checked(&a, type_param);
            self.no_var_location = saved_no_var_location;
            if let Some((compound, applicable)) = checked {
                occurrences.push(Occurrence {
                    compound,
                    pos: start(a.syntax()),
                    node: a.syntax().clone(),
                    is_type: true,
                    is_decl: false,
                    on_result: false,
                    applicable,
                });
            }
        }
        let mut order: Vec<ClassId> = Vec::new();
        for o in &occurrences {
            if !order.contains(&o.compound.ty) {
                order.push(o.compound.ty);
            }
        }
        let mut out = Vec::new();
        for ty in order {
            let group: Vec<&Occurrence> =
                occurrences.iter().filter(|o| o.compound.ty == ty).collect();
            if group.len() == 1 {
                if group[0].applicable {
                    out.push(group[0].compound.clone());
                }
            } else if let Some(container) = self.repeated_container(
                &group,
                DeclKind::Local { var: false },
                element,
                Some(type_param),
            ) && group.iter().all(|o| o.applicable)
            {
                out.push(container);
            }
        }
        out
    }

    pub(crate) fn qualified_name_annotations(
        &mut self,
        name: &SyntaxNode,
        ty: &Type,
    ) -> Vec<PathAnno> {
        if self.speculative || !green_has_annotation(&name.green()) {
            return Vec::new();
        }
        let mut depth = ty.class_id().map_or(0, |c| inner_depth(self.cx, c));
        let mut out = Vec::new();
        let saved = self.scope.hidden_body;
        self.hide_body_names(name);
        let mut segment = Some(name.clone());
        while let Some(node) = segment.filter(|n| n.kind() == FIELD_ACCESS) {
            let list: Vec<ast::Annotation> =
                node.children().filter_map(ast::Annotation::cast).collect();
            let path = vec![(1u8, 0u8); depth];
            out.extend(
                self.type_use_list(list, false, "")
                    .into_iter()
                    .map(|c| (c, path.clone(), 0)),
            );
            depth = depth.saturating_sub(1);
            segment = node.children().next();
        }
        self.scope.hidden_body = saved;
        out
    }

    pub(crate) fn expr_type_annotations(&mut self, node: &SyntaxNode, ty: &Type) -> Vec<PathAnno> {
        self.attributed_type_annotations(node, ty, false)
    }

    fn attributed_type_annotations(
        &mut self,
        node: &SyntaxNode,
        ty: &Type,
        single: bool,
    ) -> Vec<PathAnno> {
        if self.speculative || (node.kind() != ANNOTATION && !green_has_annotation(&node.green())) {
            return Vec::new();
        }
        let mark = self.diags.len();
        let mut out = Vec::new();
        let saved = self.scope.hidden_body;
        self.hide_body_names(node);
        match ast::Type::cast(node.clone()) {
            Some(t) => {
                let saved = self.no_static_fallback;
                self.no_static_fallback = true;
                self.inner_type_annotations(&t, ty, Vec::new(), &mut out);
                self.no_static_fallback = saved;
                if !single {
                    self.repeat_warnings(mark);
                }
            }
            None => {
                let mut group = Vec::new();
                let mut idx = 0usize;
                for e in node.children_with_tokens() {
                    match e {
                        rowan::NodeOrToken::Node(n) => {
                            if let Some(a) = ast::Annotation::cast(n.clone()) {
                                group.push(a);
                            } else if n.kind() == DIM_EXPR {
                                let path = vec![(0u8, 0u8); idx];
                                self.direct_annotations(&n, &path, &mut out);
                                idx += 1;
                            } else if n.kind() == DIMS {
                                let count = n
                                    .children_with_tokens()
                                    .filter(|e| e.kind() == L_BRACK)
                                    .count();
                                let dims_mark = self.diags.len();
                                out.extend(self.dims_annotations(&n, idx));
                                self.repeat_warnings(dims_mark);
                                idx += count;
                            }
                        }
                        rowan::NodeOrToken::Token(t) => {
                            if t.kind() == L_BRACK {
                                if !group.is_empty() {
                                    let list = std::mem::take(&mut group);
                                    let path = vec![(0u8, 0u8); idx];
                                    out.extend(
                                        self.type_use_list(list, false, "")
                                            .into_iter()
                                            .map(|c| (c, path.clone(), 0)),
                                    );
                                }
                                idx += 1;
                            }
                        }
                    }
                }
                if !group.is_empty() {
                    out.extend(
                        self.type_use_list(group, false, "")
                            .into_iter()
                            .map(|c| (c, Vec::new(), 0)),
                    );
                    self.repeat_warnings(mark);
                }
            }
        }
        self.scope.hidden_body = saved;
        self.defer_type_annotation_diags(mark);
        out
    }

    fn repeat_warnings(&mut self, mark: usize) {
        if self.syms().ecj || self.diags.len() == mark {
            return;
        }
        let warnings = self.diags[mark..].iter();
        let warnings = warnings.filter(|d| d.severity == merapi_diag::Severity::Warning);
        let again: Vec<Diagnostic> = warnings.cloned().collect();
        self.diags.extend(again);
    }

    pub(crate) fn declared_type_annotations(&mut self, ty: &ast::Type) -> bool {
        let annotated = green_has_annotation(&ty.syntax().green());
        if annotated {
            let mark = self.diags.len();
            self.validate_annotated_type(ty);
            self.defer_type_annotation_diags(mark);
        }
        annotated
    }

    pub(crate) fn created_type_annotations(&mut self, ct: &ast::ClassType, single: bool) {
        if green_has_annotation(&ct.syntax().green()) {
            self.validate_annotated_type(&ast::Type::ClassType(ct.clone()));
            self.attributed_type_annotations(ct.syntax(), &Type::Error, single);
        }
    }

    pub(crate) fn array_creation_annotations(
        &mut self,
        node: &SyntaxNode,
        element: &ast::Type,
    ) -> Vec<PathAnno> {
        if !green_has_annotation(&node.green()) {
            return Vec::new();
        }
        let start = LATE.with(|d| d.borrow().len());
        let out = self.expr_type_annotations(node, &Type::Error);
        let middle = LATE.with(|d| d.borrow().len());
        if green_has_annotation(&element.syntax().green()) {
            self.validate_annotated_type(element);
        }
        self.expr_type_annotations(element.syntax(), &Type::Error);
        LATE.with(|d| d.borrow_mut()[start..].rotate_left(middle - start));
        out
    }

    pub(crate) fn validate_annotated_type(&mut self, syntax: &ast::Type) {
        if self.speculative || self.syms().ecj {
            return;
        }
        match syntax {
            ast::Type::ArrayType(a) => {
                if let Some(e) = a.element() {
                    self.validate_annotated_type(&e);
                }
            }
            ast::Type::WildcardType(w) => {
                if let Some(b) = w.bound() {
                    self.validate_annotated_type(&b);
                }
            }
            ast::Type::IntersectionType(i) => {
                for t in i.types() {
                    self.validate_annotated_type(&t);
                }
            }
            ast::Type::UnionType(u) => {
                for t in u.types() {
                    self.validate_annotated_type(&t);
                }
            }
            ast::Type::ClassType(ct) => self.validate_annotated_class(ct),
            _ => {}
        }
    }

    fn validate_annotated_class(&mut self, ct: &ast::ClassType) {
        if ct.qualifier().is_none() {
            for a in ct.type_arguments().iter().flat_map(|args| args.args()) {
                self.validate_annotated_type(&a);
            }
            return;
        }
        let ty = self.scope.resolve_generic_class(ct, &mut Vec::new()).0;
        let mut enclosing = ty.class_id();
        let mut segment = Some(ct.clone());
        let mut selected = false;
        while let Some(seg) = segment {
            if let Some(args) = seg.type_arguments() {
                for a in args.args() {
                    self.validate_annotated_type(&a);
                }
            }
            segment = seg.qualifier();
            if selected && enclosing.is_none() && !matches!(ty, Type::Error) {
                let mut annos: Vec<ast::Annotation> = green_annotation_nodes(seg.syntax())
                    .into_iter()
                    .filter_map(ast::Annotation::cast)
                    .collect();
                if segment.is_none() {
                    annos.extend(tested_type_annotations(seg.syntax()));
                }
                let used: Vec<ClassId> = annos
                    .iter()
                    .filter_map(|a| self.anno_class(a))
                    .filter(|&c| target_set(self.cx, c).any(|t| t == "TYPE_USE"))
                    .collect();
                if !used.is_empty()
                    && let Some(name) = crate::enter::green_name_tok(seg.syntax())
                {
                    let pos = segment
                        .as_ref()
                        .and_then(|_| crate::enter::green_token_range(seg.syntax(), |k| k == DOT))
                        .unwrap_or(name.range);
                    let at = merapi_span::Span::new(self.cx.file, pos);
                    let args = self.inadmissible_arguments(&used, &ty);
                    self.validation_error(messages::TYPE_ANNOTATION_INADMISSIBLE, at, &args);
                    return;
                }
            }
            selected = true;
            enclosing = enclosing
                .filter(|&c| self.cx.sources.has_outer_instance(self.cx.model, c))
                .and_then(|c| self.cx.sources.outer_class(self.cx.model, c));
        }
    }

    fn inadmissible_arguments(&self, annos: &[ClassId], ty: &Type) -> [String; 3] {
        let shown: Vec<String> = annos
            .iter()
            .map(|c| format!("@{}", self.display(&Type::class(*c))))
            .collect();
        let what = match shown.len() {
            1 => format!("type annotation {} is", shown[0]),
            _ => format!("type annotations {} are", shown.join(",")),
        };
        let outer = ty
            .class_id()
            .and_then(|c| self.cx.sources.outer_class(self.cx.model, c));
        let qualifier = match (outer, ty.class_id()) {
            (Some(outer), _) => self.types().member_class_name(outer),
            (None, Some(c)) => self
                .model()
                .package_name(self.model().class_package(c))
                .as_str()
                .replace('/', "."),
            _ => String::new(),
        };
        let named = self.display(ty);
        let shown = shown.join(" ");
        let annotated = match ty.class_id() {
            Some(c) if self.cx.sources.has_outer_instance(self.cx.model, c) => {
                let at = named.find('<').unwrap_or(named.len());
                match named[..at].rfind('.') {
                    Some(dot) => format!("{}.{shown} {}", &named[..dot], &named[dot + 1..]),
                    None => format!("{shown} {named}"),
                }
            }
            _ => format!("{shown} {named}"),
        };
        [what, qualifier, annotated]
    }

    fn hide_body_names(&mut self, node: &SyntaxNode) {
        if self.syms().ecj {
            return;
        }
        let mut prev = node.clone();
        for anc in node.ancestors().skip(1) {
            match anc.kind() {
                METHOD_DECL
                | CONSTRUCTOR_DECL
                | COMPACT_CONSTRUCTOR_DECL
                | INITIALIZER
                | FIELD_DECL => {
                    self.scope.hidden_body = Some(prev.text_range());
                    return;
                }
                CLASS_BODY | ENUM_BODY | COMPILATION_UNIT => return,
                _ => prev = anc,
            }
        }
    }

    pub(crate) fn flush_type_annotations(&mut self, at: usize) {
        if !self.syms().ecj {
            let flushed = DEFERRED.with(|d| std::mem::take(&mut *d.borrow_mut()));
            self.diags.splice(at..at, flushed);
        }
    }

    pub(crate) fn defer_type_annotation_diags(&mut self, mark: usize) {
        let moved: Vec<Diagnostic> = self.diags.drain(mark..).collect();
        DEFERRED.with(|d| d.borrow_mut().extend(moved));
        let late = VALIDATION.with(|v| std::mem::take(&mut *v.borrow_mut()));
        LATE.with(|d| d.borrow_mut().extend(late));
    }

    pub(crate) fn inner_type_annotations(
        &mut self,
        syntax: &ast::Type,
        ty: &Type,
        base: Vec<(u8, u8)>,
        out: &mut Vec<PathAnno>,
    ) {
        match syntax {
            ast::Type::ArrayType(_) => {
                let mut chain = Vec::new();
                let mut current = Some(syntax.clone());
                while let Some(ast::Type::ArrayType(a)) = &current {
                    chain.push(a.syntax().clone());
                    current = a.element();
                }
                let n = chain.len();
                for (k, node) in chain.iter().enumerate().rev() {
                    let mut path = base.clone();
                    path.extend(std::iter::repeat_n((0u8, 0u8), n - 1 - k));
                    self.direct_annotations(node, &path, out);
                }
                let mut elem_ty = ty.clone();
                for _ in 0..n {
                    if let Type::Array(e) = elem_ty {
                        elem_ty = (*e).clone();
                    }
                }
                if let Some(e) = current {
                    let mut path = base;
                    path.extend(std::iter::repeat_n((0u8, 0u8), n));
                    self.inner_type_annotations(&e, &elem_ty, path, out);
                }
            }
            ast::Type::PrimitiveType(p) => self.direct_annotations(p.syntax(), &base, out),
            ast::Type::WildcardType(w) => {
                self.direct_annotations(w.syntax(), &base, out);
                if let Some(bound) = w.bound() {
                    let bound_ty = match ty {
                        Type::Wildcard(wc) => match &**wc {
                            merapi_model::Wildcard::Extends(b)
                            | merapi_model::Wildcard::Super(b) => b.clone(),
                            merapi_model::Wildcard::Unbounded => Type::Error,
                        },
                        _ => Type::Error,
                    };
                    let mut path = base;
                    path.push((2, 0));
                    self.inner_type_annotations(&bound, &bound_ty, path, out);
                }
            }
            ast::Type::ClassType(ct) => {
                let mut segments = vec![ct.clone()];
                while let Some(q) = segments.last().and_then(|s| s.qualifier()) {
                    segments.push(q);
                }
                let chain: Vec<ClassId> = match ty.class_id() {
                    Some(leaf)
                        if self.cx.sources.options.ecj.active && !self.no_static_fallback =>
                    {
                        let resolved = self.static_chain(leaf);
                        if self.ecj_static_access_open() {
                            let syntax = self.syntax_chain(ct);
                            if !syntax.is_empty() && syntax != resolved {
                                syntax
                            } else {
                                resolved
                            }
                        } else {
                            resolved
                        }
                    }
                    None if self.ecj_static_access_open() && !self.no_static_fallback => {
                        self.syntax_chain(ct)
                    }
                    _ => Vec::new(),
                };
                let mut current = Some(ty.clone());
                for (k, seg) in segments.into_iter().enumerate() {
                    if k >= 1
                        && let Some(&next) = chain.get(k - 1)
                    {
                        let annos = green_annotation_nodes(seg.syntax());
                        self.reject_static_qualifier_annos(&annos, next);
                    }
                    let Some(t) = current.clone() else {
                        break;
                    };
                    let class = match &t {
                        Type::Class(c) => Some(c.class),
                        _ => None,
                    };
                    let mut path = base.clone();
                    if let Some(c) = class {
                        path.extend(std::iter::repeat_n((1u8, 0u8), inner_depth(self.cx, c)));
                    }
                    self.direct_annotations(seg.syntax(), &path, out);
                    if let Some(args) = seg.type_arguments() {
                        let arg_types: Vec<Type> = match &t {
                            Type::Class(c) => c.args.to_vec(),
                            _ => Vec::new(),
                        };
                        for (i, a) in args.args().enumerate() {
                            let mut p = path.clone();
                            p.push((3, i as u8));
                            let at = arg_types.get(i).cloned().unwrap_or(Type::Error);
                            self.inner_type_annotations(&a, &at, p, out);
                        }
                    }
                    let next = match (&t, class) {
                        (Type::Class(c), Some(id))
                            if self.cx.sources.has_outer_instance(self.cx.model, id) =>
                        {
                            c.outer.clone().or_else(|| {
                                self.cx
                                    .sources
                                    .outer_class(self.cx.model, id)
                                    .map(Type::class)
                            })
                        }
                        _ => None,
                    };
                    current = Some(next.unwrap_or_else(|| t.clone()));
                }
            }
            _ => {}
        }
    }
}

fn strip_arrays(ty: &Type, n: usize) -> Type {
    let mut t = ty.clone();
    for _ in 0..n {
        if let Type::Array(e) = t {
            t = (*e).clone();
        }
    }
    t
}

pub(crate) fn type_array_depth(syntax: Option<&ast::Type>) -> usize {
    let mut depth = 0usize;
    let mut current = syntax.cloned();
    while let Some(ast::Type::ArrayType(a)) = &current {
        depth += 1;
        current = a.element();
    }
    depth
}

pub(crate) fn rebase_dims(path: &mut Vec<(u8, u8)>, from: usize, to: usize) {
    if from != to && path.len() >= from {
        path.splice(..from, std::iter::repeat_n((0u8, 0u8), to));
    }
}

pub(crate) fn insert_varargs_level(list: &mut [PathAnno], at: usize, levels: usize) {
    for (_, path, _) in list.iter_mut() {
        if path.len() >= at && path[..at].iter().all(|step| *step == (0u8, 0u8)) {
            for _ in 0..levels {
                path.insert(at, (0u8, 0u8));
            }
        }
    }
}

fn with_target(list: Vec<PathAnno>, target: TypeTarget) -> Vec<TypeCompound> {
    list.into_iter()
        .map(|(anno, path, _)| TypeCompound { anno, target, path })
        .collect()
}

impl ClassCx<'_> {
    fn inner(
        &self,
        attr: &mut Attr<'_, '_>,
        syntax: Option<&ast::Type>,
        ty: &Type,
        dims: usize,
        target: TypeTarget,
    ) -> Vec<TypeCompound> {
        let Some(syntax) = syntax else {
            return Vec::new();
        };
        if !green_has_annotation(&syntax.syntax().green()) {
            return Vec::new();
        }
        if matches!(
            target,
            TypeTarget::Field | TypeTarget::Return | TypeTarget::Parameter(_)
        ) {
            attr.validate_annotated_type(syntax);
        }
        let mut out = Vec::new();
        let base = vec![(0u8, 0u8); dims];
        attr.inner_type_annotations(syntax, &strip_arrays(ty, dims), base, &mut out);
        with_target(out, target)
    }

    fn inner_varargs(
        &self,
        attr: &mut Attr<'_, '_>,
        syntax: Option<&ast::Type>,
        ty: &Type,
        dims: usize,
        varargs: usize,
        target: TypeTarget,
    ) -> Vec<TypeCompound> {
        let Some(syntax) = syntax else {
            return Vec::new();
        };
        if !green_has_annotation(&syntax.syntax().green()) {
            return Vec::new();
        }
        attr.validate_annotated_type(syntax);
        let depth = type_array_depth(Some(syntax));
        let mut out = Vec::new();
        let base = vec![(0u8, 0u8); dims];
        attr.inner_type_annotations(syntax, &strip_arrays(ty, dims + varargs), base, &mut out);
        insert_varargs_level(&mut out, dims + depth, varargs);
        with_target(out, target)
    }

    fn type_parameters(
        &self,
        attr: &mut Attr<'_, '_>,
        tps: Option<ast::TypeParameters>,
        vars: &[merapi_model::TypeVarId],
        class: bool,
        element: impl FnOnce() -> String,
    ) -> Vec<TypeCompound> {
        let mut out = Vec::new();
        let Some(tps) = tps else {
            return out;
        };
        let mut make_element = Some(element);
        let mut element: Option<String> = None;
        for (i, tp) in tps.params().enumerate() {
            let target = if class {
                TypeTarget::ClassTypeParameter(i as u8)
            } else {
                TypeTarget::MethodTypeParameter(i as u8)
            };
            let bound_validation_start = VALIDATION.with(|v| v.borrow().len());
            let mut bound_types = Vec::new();
            let info = vars
                .get(i)
                .and_then(|v| self.model.type_var_info(*v).cloned());
            let bounds: Vec<Type> = info
                .as_ref()
                .map(|i| i.bounds().cloned().collect())
                .unwrap_or_default();
            let shift = usize::from(info.as_ref().is_some_and(|i| i.class_bound.is_none()));
            for (b, bound) in tp.bounds().iter().enumerate() {
                let index = (b + shift) as u8;
                let target = if class {
                    TypeTarget::ClassTypeParameterBound(i as u8, index)
                } else {
                    TypeTarget::MethodTypeParameterBound(i as u8, index)
                };
                let bt = bounds.get(b).cloned().unwrap_or(Type::Error);
                bound_types.extend(self.inner(attr, Some(bound), &bt, 0, target));
            }
            let bound_validation = VALIDATION.with(|v| {
                let mut queue = v.borrow_mut();
                let at = bound_validation_start.min(queue.len());
                queue.split_off(at)
            });
            let annos: Vec<ast::Annotation> = tp.annotations().collect();
            if !annos.is_empty() {
                let shown = element.get_or_insert_with(|| (make_element.take().unwrap())());
                for c in attr.type_use_list(annos, true, shown.as_str()) {
                    out.push(TypeCompound {
                        anno: c,
                        target,
                        path: Vec::new(),
                    });
                }
            }
            out.extend(bound_types);
            VALIDATION.with(|v| v.borrow_mut().extend(bound_validation));
        }
        out
    }
}

fn member_display(cx: &ClassCx<'_>, name: Symbol, params: &[Type]) -> String {
    if name.as_str() == "<init>" {
        format!(
            "{}({})",
            cx.types.class_symbol(cx.class),
            cx.types.display_list(params)
        )
    } else {
        format!("{}({})", name, cx.types.display_list(params))
    }
}

impl ClassCx<'_> {
    #[allow(clippy::too_many_arguments)]
    fn type_compounds(
        &self,
        attr: &mut Attr<'_, '_>,
        types: Vec<(Compound, bool)>,
        target: TypeTarget,
        syntax: Option<&ast::Type>,
        ty: &Type,
        at: TextSize,
        node: &SyntaxNode,
    ) -> Vec<TypeCompound> {
        if types.is_empty() {
            return Vec::new();
        }
        let mut found = type_path(self, syntax, ty, 0);
        let options = &self.sources.options;
        if options.javac < 21
            && !options.ecj.active
            && let Type::Array(_) = ty
            && let TypePath::Path(path) | TypePath::Qualified(_, path) = &mut found
        {
            path.truncate(crate::check::array_dims(ty));
        }
        match found {
            TypePath::Path(path) => types
                .into_iter()
                .map(|(anno, _)| TypeCompound {
                    anno,
                    target,
                    path: path.clone(),
                })
                .collect(),
            TypePath::Qualified(_, path)
                if attr.syms().ecj
                    && node.kind() == RECORD_COMPONENT
                    && (types.iter().all(|(c, _)| annotates_declarations(self, c))
                        || syntax.is_some_and(|t| attr.names_top_level_type(t, ty))) =>
            {
                let compound = |(anno, _)| TypeCompound {
                    anno,
                    target,
                    path: path.clone(),
                };
                types.into_iter().map(compound).collect()
            }
            TypePath::Qualified(qualifier, path) => {
                let mixed: Vec<TypeCompound> = types
                    .iter()
                    .filter(|(_, only)| !*only)
                    .map(|(anno, _)| TypeCompound {
                        anno: anno.clone(),
                        target,
                        path: path.clone(),
                    })
                    .collect();
                let only: Vec<&Compound> = types
                    .iter()
                    .filter(|(_, only)| *only)
                    .map(|(c, _)| c)
                    .collect();
                if !only.is_empty() {
                    let shown: Vec<String> = only
                        .iter()
                        .map(|c| format!("@{}", attr.display(&Type::class(c.ty))))
                        .collect();
                    let what = if shown.len() == 1 {
                        format!("type annotation {} is", shown[0])
                    } else {
                        format!("type annotations {} are", shown.join(","))
                    };
                    let displayed: Vec<String> = types
                        .iter()
                        .map(|(c, _)| format!("@{}", attr.display(&Type::class(c.ty))))
                        .collect();
                    let mut leaf = ty;
                    while let Type::Array(e) = leaf {
                        leaf = e;
                    }
                    let simple = if attr.syms().ecj {
                        ty.class_id()
                            .map(|c| self.types.class_symbol(c))
                            .unwrap_or_default()
                    } else {
                        attr.display(leaf)
                    };
                    let at = syntax
                        .filter(|_| !attr.syms().ecj)
                        .and_then(qualified_type_position)
                        .unwrap_or(at);
                    let span = node_span(self.file, at, node);
                    let mut suppress = false;
                    if attr.ecj_static_access_open()
                        && let Some(pkg_prefix) = attr.ecj_static_chain(ty, syntax)
                    {
                        let only_classes: Vec<ClassId> = only.iter().map(|c| c.ty).collect();
                        let anno_nodes = attr.decl_anno_nodes(target, syntax, node);
                        if pkg_prefix {
                            let misplaced_span = anno_nodes
                                .iter()
                                .find_map(|n| ast::Annotation::cast(n.clone()))
                                .and_then(|a| {
                                    let c = attr.anno_class(&a)?;
                                    let container = attr
                                        .model()
                                        .complete(c)
                                        .ok()
                                        .and_then(|i| i.annotation_meta.repeatable);
                                    (only_classes.contains(&c)
                                        || container.is_some_and(|ct| only_classes.contains(&ct)))
                                    .then(|| {
                                        attr.annotation_name_span(start(a.syntax()), a.syntax())
                                    })
                                })
                                .unwrap_or(span);
                            attr.error(
                                messages::TYPE_ANNOTATION_INADMISSIBLE,
                                misplaced_span,
                                &[
                                    what.clone(),
                                    qualifier.clone(),
                                    format!("{} {}", displayed.join(" "), simple),
                                ],
                            );
                        }
                        let repeats = if matches!(target, TypeTarget::Parameter(_)) {
                            2
                        } else {
                            1
                        };
                        for n in anno_nodes {
                            let Some(a) = ast::Annotation::cast(n) else {
                                continue;
                            };
                            let Some(c) = attr.anno_class(&a) else {
                                continue;
                            };
                            let container = attr
                                .model()
                                .complete(c)
                                .ok()
                                .and_then(|i| i.annotation_meta.repeatable);
                            if !(only_classes.contains(&c)
                                || container.is_some_and(|ct| only_classes.contains(&ct)))
                                || !attr.pure_type_use(c)
                            {
                                continue;
                            }
                            let at = attr.span_at(start(a.syntax()), a.syntax());
                            for _ in 0..repeats {
                                attr.error(
                                    messages::ILLEGAL_TYPE_ANNOTATIONS_IN_STATIC_MEMBER_ACCESS,
                                    at,
                                    &[],
                                );
                            }
                        }
                        suppress = true;
                    }
                    if !suppress {
                        let written = match attr.syms().ecj {
                            true => attr.decl_anno_nodes(target, syntax, node),
                            false => Vec::new(),
                        };
                        let written = written.iter().find(|n| {
                            let anno = ast::Annotation::cast((*n).clone());
                            let class = anno.and_then(|a| attr.anno_class(&a));
                            class.is_some_and(|c| only.iter().any(|o| o.ty == c))
                        });
                        let span = written.map_or(span, |n| attr.annotation_name_span(start(n), n));
                        attr.error(
                            messages::TYPE_ANNOTATION_INADMISSIBLE,
                            span,
                            &[
                                what,
                                qualifier,
                                format!("{} {}", displayed.join(" "), simple),
                            ],
                        );
                    }
                }
                mixed
            }
            TypePath::None => Vec::new(),
        }
    }
}

pub fn compound_suppressions(
    model: &merapi_model::Model,
    compounds: &[Compound],
) -> crate::lint::LintSet {
    fn add(value: &AValue, out: &mut crate::lint::LintSet) {
        match value {
            AValue::Const {
                value: Const::String(units),
                ..
            } => {
                let name = String::from_utf16_lossy(units);
                if crate::lint::suppressible(&name) {
                    *out |= crate::lint::category_bit(&name);
                }
            }
            AValue::Array(items) => {
                for item in items {
                    add(item, out);
                }
            }
            _ => {}
        }
    }
    let mut out = 0;
    for compound in compounds {
        if model.class_name(compound.ty).as_str() != "java/lang/SuppressWarnings" {
            continue;
        }
        for (_, value) in &compound.values {
            add(value, &mut out);
        }
    }
    out
}

pub(crate) fn take_deferred() -> Vec<Diagnostic> {
    let mut out = DEFERRED.with(|d| std::mem::take(&mut *d.borrow_mut()));
    out.extend(LATE.with(|d| std::mem::take(&mut *d.borrow_mut())));
    out
}

pub(crate) fn suspend_deferred() -> [Vec<Diagnostic>; 2] {
    [&DEFERRED, &LATE].map(|queue| queue.with(|d| std::mem::take(&mut *d.borrow_mut())))
}

pub(crate) fn restore_deferred([deferred, late]: [Vec<Diagnostic>; 2]) {
    DEFERRED.with(|d| *d.borrow_mut() = deferred);
    LATE.with(|d| *d.borrow_mut() = late);
}

pub(crate) type Queues = [Vec<Diagnostic>; 3];

pub(crate) fn snapshot_queues() -> Queues {
    [
        DEFERRED.with(|d| d.borrow().clone()),
        VALIDATION.with(|d| d.borrow().clone()),
        LATE.with(|d| d.borrow().clone()),
    ]
}

pub(crate) fn restore_queues([deferred, validation, late]: Queues) {
    DEFERRED.with(|d| *d.borrow_mut() = deferred);
    VALIDATION.with(|d| *d.borrow_mut() = validation);
    LATE.with(|d| *d.borrow_mut() = late);
}

#[derive(Default)]
pub struct AnnotationDiagnostics {
    pub annotate: Vec<Diagnostic>,
    pub validate: Vec<Diagnostic>,
    pub attr: Vec<Diagnostic>,
}

pub fn class_annotations(cx: &ClassCx<'_>) -> (ClassAnnotations, AnnotationDiagnostics) {
    VALIDATION.with(|v| v.borrow_mut().clear());
    let mut attr = Attr::new(cx, false);
    let mut decl_diags = Vec::new();
    let out = collect_annotations(cx, &mut attr, &mut decl_diags);
    let validate = VALIDATION.with(|v| std::mem::take(&mut *v.borrow_mut()));
    (
        out,
        AnnotationDiagnostics {
            annotate: attr.diags,
            validate,
            attr: decl_diags,
        },
    )
}

fn collect_annotations(
    cx: &ClassCx<'_>,
    attr: &mut Attr<'_, '_>,
    decl_diags: &mut Vec<Diagnostic>,
) -> ClassAnnotations {
    let mut out = ClassAnnotations::default();
    let info = cx.info;
    let sources = cx.sources;
    let index = cx.index;
    let class_node = sources.class_node(index);
    if let Some(node) = &class_node
        && node.kind() == PACKAGE_DECL
    {
        if let Some(pd) = ast::PackageDecl::cast(node.clone()) {
            out.package_annotated = pd
                .modifiers()
                .is_some_and(|m| m.annotations().next().is_some());
            let mark = attr.diags.len();
            let a = attr.annotate(pd.modifiers().as_ref(), DeclKind::Package, "");
            out.class = a.decl;
            if !attr.syms().ecj && attr.diags.len() > mark {
                hide_after_deprecated(attr, &pd, mark);
            }
            if crate::enter::deprecation_flags(pd.modifiers().as_ref()) != 0
                && let Some(name) = pd.name()
            {
                let saved = attr.suppress;
                attr.suppress = crate::lint::variable_suppressions(pd.modifiers().as_ref());
                let pos = name.syntax().text_range().start();
                let at = crate::enter::node_span(attr.cx.file, pos, name.syntax());
                attr.warn(
                    "deprecation",
                    crate::lint_messages::DEPRECATED_ANNOTATION_HAS_NO_EFFECT,
                    at,
                    &["package".to_string()],
                );
                attr.suppress = saved;
            }
        }
        return out;
    }
    if let Some(node) = &class_node
        && node.kind() == MODULE_DECL
    {
        if let Some(md) = ast::ModuleDecl::cast(node.clone()) {
            let a = attr.annotate(md.modifiers().as_ref(), DeclKind::Module, "");
            out.class = a.decl;
        }
        return out;
    }
    let decl = sources.decl(index);
    let is_annotation = info.flags.contains(Flags::ANNOTATION);
    if let Some(d) = &decl {
        let mods = crate::enter::decl_modifiers(d);
        let shown = cx.types.class_symbol(cx.class);
        attr.class_header = true;
        attr.outside_class = true;
        attr.scope.header = sources.classes()[index].kind == crate::enter::NestKind::Top;
        let a = attr.annotate(
            mods.as_ref(),
            DeclKind::Type {
                annotation: is_annotation,
            },
            &shown,
        );
        out.class = a.decl;
        attr.class_header &= !sources.options.ecj.active;
        attr.scope.header &= !sources.options.ecj.active;
        let tp_types = cx.type_parameters(
            attr,
            sources.decl_type_params(index),
            &info.type_params,
            true,
            || cx.types.class_symbol(cx.class),
        );
        attr.scope.header = false;
        let (superclass, interfaces): (Option<ast::Type>, Vec<ast::Type>) = match d {
            ast::TypeDecl::ClassDecl(c) => (
                c.extends_clause().and_then(|e| e.types().next()),
                c.implements_clause()
                    .map(|i| i.types().collect())
                    .unwrap_or_default(),
            ),
            ast::TypeDecl::InterfaceDecl(c) => (
                None,
                c.extends_clause()
                    .map(|e| e.types().collect())
                    .unwrap_or_default(),
            ),
            ast::TypeDecl::EnumDecl(c) => (
                None,
                c.implements_clause()
                    .map(|i| i.types().collect())
                    .unwrap_or_default(),
            ),
            ast::TypeDecl::RecordDecl(c) => (
                None,
                c.implements_clause()
                    .map(|i| i.types().collect())
                    .unwrap_or_default(),
            ),
            _ => (None, Vec::new()),
        };
        if let Some(t) = &superclass {
            let st = info.superclass.clone().unwrap_or(Type::Error);
            let found = cx.inner(attr, Some(t), &st, 0, TypeTarget::Supertype(u16::MAX));
            out.class_types.extend(found);
        }
        for (i, t) in interfaces.iter().enumerate() {
            let it = info.interfaces.get(i).cloned().unwrap_or(Type::Error);
            let found = cx.inner(attr, Some(t), &it, 0, TypeTarget::Supertype(i as u16));
            out.class_types.extend(found);
        }
        out.class_types.extend(tp_types);
        attr.outside_class = false;
        attr.class_header = false;
    } else if let Some(node) = &class_node
        && let Some(new) = node.ancestors().take(2).find_map(ast::NewExpr::cast)
        && let Some(ct) = new.ty()
        && green_has_annotation(&ct.syntax().green())
    {
        let (st, target) = match (&info.superclass, info.interfaces.first()) {
            (Some(s), Some(i)) if s.class_id() == Some(cx.syms.object) => {
                (i.clone(), TypeTarget::Supertype(0))
            }
            (Some(s), _) => (s.clone(), TypeTarget::Supertype(u16::MAX)),
            _ => (Type::Error, TypeTarget::Supertype(u16::MAX)),
        };
        let saved = attr.scope.hidden_body;
        if sources.options.javac >= 26 {
            attr.hide_body_names(ct.syntax());
        }
        let t = ast::Type::ClassType(ct);
        let found = cx.inner(attr, Some(&t), &st, 0, target);
        attr.scope.hidden_body = saved;
        out.class_types.extend(found);
    }
    if is_annotation && let Some(ast::TypeDecl::AnnotationTypeDecl(d)) = &decl {
        let mark = attr.diags.len();
        check_annotation_decl(cx, attr, d);
        decl_diags.extend(attr.diags.drain(mark..));
    }
    let members = cx.members();
    let header = cx.header;
    let mut constants: Option<Vec<ast::EnumConstant>> = None;
    let fields_mark = attr.diags.len();
    for (fi, source) in header.fields.iter().enumerate() {
        let Some(finfo) = info.fields.get(fi) else {
            continue;
        };
        let FieldSource { member, declarator } = *source;
        let mut raw: Option<(ast::Type, usize, Option<ast::VariableDeclarator>)> = None;
        let mut field_decls: Option<Vec<ast::VariableDeclarator>> = None;
        let (mods, syntax, decl_node, pos, kind) = if member == usize::MAX {
            let constants = constants.get_or_insert_with(|| sources.enum_constants(index));
            let Some(c) = constants.get(declarator) else {
                continue;
            };
            let pos = crate::enter::green_name_tok(c.syntax())
                .map(|t| t.range.start())
                .unwrap_or_else(|| start(c.syntax()));
            (
                c.modifiers(),
                None,
                c.syntax().clone(),
                pos,
                DeclKind::EnumConstant,
            )
        } else if member == usize::MAX - 1 {
            continue;
        } else {
            let Some(ast::Member::FieldDecl(f)) = members.get(member) else {
                continue;
            };
            let d = if f.declarators().count() == 1 {
                f.declarators().next()
            } else {
                let declarators: Vec<ast::VariableDeclarator> = f.declarators().collect();
                let d = declarators.get(declarator).cloned();
                field_decls = Some(declarators);
                d
            };
            let pos = d
                .as_ref()
                .and_then(|d| crate::enter::green_name_tok(d.syntax()))
                .map(|t| t.range.start())
                .unwrap_or_else(|| start(f.syntax()));
            let dims = d.as_ref().map_or(0, |d| d.dims());
            let f_ty = f.ty();
            let syntax = if dims > 0 { None } else { f_ty.clone() };
            raw = f_ty.map(|t| (t, dims, d.clone()));
            (
                f.modifiers(),
                syntax,
                f.syntax().clone(),
                pos,
                DeclKind::Field,
            )
        };
        attr.is_static = finfo.flags.contains(Flags::STATIC);
        if attr.cx.sources.options.ecj.active && kind == DeclKind::Field {
            attr.init_field = Some(Some(fi as u32));
        }
        let a = attr.annotate(mods.as_ref(), kind, finfo.name.as_str());
        attr.init_field = None;
        let type_at = syntax.as_ref().map(|t| start(t.syntax())).unwrap_or(pos);
        let element_types = cx.type_compounds(
            attr,
            a.types,
            TypeTarget::Field,
            syntax.as_ref(),
            &finfo.ty,
            type_at,
            &decl_node,
        );
        let mut types = Vec::new();
        if let Some((_, _, d)) = &raw
            && let Some(d) = d
        {
            types.extend(with_target(
                attr.dims_annotations(d.syntax(), 0),
                TypeTarget::Field,
            ));
        }
        if let Some((t, dims, _)) = &raw {
            let mut inner = cx.inner(attr, Some(t), &finfo.ty, *dims, TypeTarget::Field);
            if let Some(decls) = &field_decls
                && decls.len() > 1
            {
                let last = decls.last().map_or(0, |d| d.dims());
                for tc in &mut inner {
                    rebase_dims(&mut tc.path, *dims, last);
                }
            }
            types.extend(inner);
        }
        types.extend(element_types);
        if !a.decl.is_empty() || !types.is_empty() {
            out.members.push(MemberAnnotations {
                field: true,
                name: finfo.name,
                descriptor: finfo.descriptor,
                pos,
                decl: a.decl,
                types,
                ..MemberAnnotations::default()
            });
        }
    }
    if !attr.syms().ecj {
        single_warnings(&mut attr.diags, fields_mark);
    }
    attr.is_static = false;
    for (mi, source) in header.methods.iter().enumerate() {
        let MethodSource::Declared { member } = *source else {
            continue;
        };
        let Some(minfo) = info.methods.get(mi) else {
            continue;
        };
        let Some(m) = members.get(member) else {
            continue;
        };
        let vars_mark = attr.scope.vars.len();
        if attr.syms().ecj {
            for v in minfo.type_params.iter() {
                if let Some(var) = cx.model.type_var_info(*v) {
                    attr.scope.vars.push((var.name, *v, false));
                }
            }
        }
        let (mods, params_list, node) = match m {
            ast::Member::MethodDecl(d) => (d.modifiers(), d.parameters(), d.syntax().clone()),
            ast::Member::ConstructorDecl(d) => (d.modifiers(), d.parameters(), d.syntax().clone()),
            ast::Member::CompactConstructorDecl(d) => (d.modifiers(), None, d.syntax().clone()),
            _ => continue,
        };
        let extra_dims = match m {
            ast::Member::MethodDecl(d) => d.extra_dims(),
            _ => 0,
        };
        let method_ret = match m {
            ast::Member::MethodDecl(d) => d.return_type(),
            _ => None,
        };
        let ret_syntax = if extra_dims > 0 {
            None
        } else {
            method_ret.clone()
        };
        let tparams = match m {
            ast::Member::MethodDecl(d) => d.type_parameters(),
            ast::Member::ConstructorDecl(d) => d.type_parameters(),
            _ => None,
        };
        let throws = match m {
            ast::Member::MethodDecl(d) => d.throws_clause(),
            ast::Member::ConstructorDecl(d) => d.throws_clause(),
            _ => None,
        };
        attr.is_static = minfo.flags.contains(Flags::STATIC);
        let ctor = minfo.is_constructor();
        let kind = if ctor {
            DeclKind::Constructor
        } else {
            DeclKind::Method {
                void: matches!(minfo.ret, Type::Void),
            }
        };
        let pos = start(&node);
        let mut list: Vec<ast::Annotation> = mods
            .as_ref()
            .map(|m| m.annotations().collect())
            .unwrap_or_default();
        list.extend(
            green_annotation_nodes(&node)
                .into_iter()
                .filter_map(ast::Annotation::cast),
        );
        let shown = if list.is_empty() {
            String::new()
        } else {
            member_display(cx, minfo.name, &minfo.params)
        };
        let a = attr.annotate_list(list, kind, &shown);
        let ret_ty = if ctor {
            Type::class(cx.class)
        } else {
            minfo.ret.clone()
        };
        let type_at = ret_syntax
            .as_ref()
            .map(|t| start(t.syntax()))
            .unwrap_or(pos);
        let element_types = cx.type_compounds(
            attr,
            a.types,
            TypeTarget::Return,
            ret_syntax.as_ref(),
            &ret_ty,
            type_at,
            &node,
        );
        let raw_ret = match m {
            ast::Member::MethodDecl(_) => method_ret.map(|t| (t, extra_dims)),
            _ => None,
        };
        let mut ret_dims = Vec::new();
        if matches!(m, ast::Member::MethodDecl(_)) {
            ret_dims.extend(with_target(
                attr.dims_annotations(&node, 0),
                TypeTarget::Return,
            ));
        }
        let mut inner_ret = Vec::new();
        if let Some((t, dims)) = &raw_ret {
            inner_ret.extend(cx.inner(attr, Some(t), &ret_ty, *dims, TypeTarget::Return));
        }
        let saved_method_vars = if attr.syms().ecj {
            attr.scope.vars.split_off(vars_mark)
        } else {
            Vec::new()
        };
        let tp_types = cx.type_parameters(attr, tparams, &minfo.type_params, false, || {
            format!(
                "{}{}",
                crate::check::type_params_prefix(&cx.types, &minfo.type_params),
                member_display(cx, minfo.name, &minfo.params)
            )
        });
        attr.scope.vars.extend(saved_method_vars);
        let mut receiver_types = Vec::new();
        let mut receiver_inner = Vec::new();
        let mut param_elements: Vec<TypeCompound> = Vec::new();
        let mut param_rest: Vec<TypeCompound> = Vec::new();
        let mut param_annos = Vec::new();
        if let Some(list) = &params_list {
            if let Some(recv) = list.receiver() {
                let recv_mods = recv.syntax().children().find_map(ast::Modifiers::cast);
                let ra = attr.annotate(recv_mods.as_ref(), DeclKind::Parameter, "this");
                let recv_ty = match (m, &cx.this_type) {
                    (ast::Member::ConstructorDecl(_), Type::Class(c)) => {
                        c.outer.clone().or_else(|| {
                            let outer = cx.sources.outer_class(cx.types.model, c.class)?;
                            Some(Type::class(outer))
                        })
                    }
                    _ => None,
                };
                let recv_ty = recv_ty.unwrap_or_else(|| cx.this_type.clone());
                let rt = recv.syntax().children().find_map(ast::Type::cast);
                let at = rt.as_ref().map(|t| start(t.syntax())).unwrap_or(pos);
                let mut ts = ra.types;
                let (both, declared) = (ts.len(), ra.decl);
                for c in declared {
                    if !ts[..both].iter().any(|(t, _)| t.ty == c.ty) {
                        ts.push((c, true));
                    }
                }
                receiver_types.extend(cx.type_compounds(
                    attr,
                    ts,
                    TypeTarget::Receiver,
                    rt.as_ref(),
                    &recv_ty,
                    at,
                    &node,
                ));
                receiver_inner.extend(cx.inner(
                    attr,
                    rt.as_ref(),
                    &recv_ty,
                    0,
                    TypeTarget::Receiver,
                ));
            }
            let mut element_segments: Vec<Vec<TypeCompound>> = Vec::new();
            let mut rest_segments: Vec<Vec<TypeCompound>> = Vec::new();
            for (i, p) in list.params().enumerate() {
                let name_tok = crate::enter::green_name_tok(p.syntax());
                let name = name_tok.as_ref().map_or("", |t| t.as_str());
                let pmods = p.modifiers();
                let pa = attr.annotate(pmods.as_ref(), DeclKind::Parameter, name);
                let pty = minfo.params.get(i).cloned().unwrap_or(Type::Error);
                let dims = p.dims();
                let p_is_varargs = p.is_varargs();
                let pty_node = p.ty();
                let written = !p_is_varargs || checks_varargs_element(cx);
                let syntax = pty_node.clone().filter(|_| written);
                let at = pty_node.as_ref().map(|t| start(t.syntax())).unwrap_or(pos);
                element_segments.push(cx.type_compounds(
                    attr,
                    pa.types,
                    TypeTarget::Parameter(i as u8),
                    syntax.as_ref(),
                    &pty,
                    at,
                    p.syntax(),
                ));
                let varargs = usize::from(p_is_varargs);
                let va_path = if p_is_varargs {
                    vec![(0u8, 0u8); dims + type_array_depth(pty_node.as_ref())]
                } else {
                    Vec::new()
                };
                let mut rest = with_target(
                    attr.dims_annotations(p.syntax(), 0),
                    TypeTarget::Parameter(i as u8),
                );
                rest.extend(cx.inner_varargs(
                    attr,
                    pty_node.as_ref(),
                    &pty,
                    dims,
                    varargs,
                    TypeTarget::Parameter(i as u8),
                ));
                let mut va = Vec::new();
                attr.direct_annotations(p.syntax(), &va_path, &mut va);
                rest.extend(with_target(va, TypeTarget::Parameter(i as u8)));
                rest_segments.push(rest);
                param_annos.push(pa.decl);
            }
            param_elements.extend(element_segments.into_iter().flatten());
            param_rest.extend(rest_segments.into_iter().flatten());
        }
        let mut throws_types = Vec::new();
        for (i, t) in throws.iter().flat_map(|t| t.types()).enumerate() {
            let tt = minfo.throws.get(i).cloned().unwrap_or(Type::Error);
            throws_types.extend(cx.inner(attr, Some(&t), &tt, 0, TypeTarget::Throws(i as u16)));
        }
        let mut types = Vec::new();
        types.extend(ret_dims);
        types.extend(inner_ret);
        types.extend(tp_types);
        types.extend(throws_types);
        types.extend(element_types);
        types.extend(receiver_types);
        types.extend(param_elements);
        types.extend(receiver_inner);
        types.extend(param_rest);
        let default = match m {
            ast::Member::MethodDecl(_) => match m {
                ast::Member::MethodDecl(d) => d.default_value(),
                _ => None,
            }
            .and_then(|dv| {
                let value = dv.syntax().children().last()?;
                if !is_annotation {
                    let name_pos = match m {
                        ast::Member::MethodDecl(d) => d.name().map(|t| t.text_range().start()),
                        _ => None,
                    }
                    .unwrap_or(pos);
                    let at = node_span(cx.file, name_pos, &node);
                    let mark = attr.diags.len();
                    attr.error(messages::DEFAULT_ALLOWED_IN_INTF_ANNOTATION_MEMBER, at, &[]);
                    decl_diags.extend(attr.diags.drain(mark..));
                    return None;
                }
                let mark = attr.diags.len();
                let found = attr.element_value(&minfo.ret, &value);
                if attr.syms().ecj && attr.diags.len() > mark {
                    attr.name_attribute(mark, cx.class, minfo.name, &minfo.ret);
                }
                found
            }),
            _ => None,
        };
        let has_params = param_annos.iter().any(|p| !p.is_empty());
        if !a.decl.is_empty() || !types.is_empty() || has_params || default.is_some() {
            out.members.push(MemberAnnotations {
                field: false,
                name: minfo.name,
                descriptor: minfo.descriptor,
                pos: minfo_pos(m),
                decl: a.decl,
                types,
                params: if has_params { param_annos } else { Vec::new() },
                default,
            });
        }
        attr.scope.vars.truncate(vars_mark);
    }
    attr.is_static = false;
    record_annotations(cx, attr, &mut out);
    out
}

fn minfo_pos(m: &ast::Member) -> TextSize {
    let name = match m {
        ast::Member::ConstructorDecl(d) => d.name(),
        _ => None,
    };
    name.map_or_else(|| start(m.syntax()), |t| t.text_range().start())
}

fn hide_after_deprecated(attr: &mut Attr<'_, '_>, package: &ast::PackageDecl, mark: usize) {
    let modifiers = package.modifiers();
    let mut annotations = modifiers.iter().flat_map(|m| m.annotations());
    let deprecated = annotations.find(|a| {
        let name = a.name().and_then(|n| ident_segments(n.syntax()).pop());
        name.is_some_and(|n| n == "Deprecated")
    });
    let Some(end) = deprecated.map(|a| a.syntax().text_range().end()) else {
        return;
    };
    let mut kept = attr.diags.split_off(mark);
    kept.retain(|d| {
        d.lint != Some("deprecation")
            || d.primary
                .as_ref()
                .is_none_or(|label| label.span.range.start() < end)
    });
    attr.diags.extend(kept);
}

fn single_warnings(diags: &mut Vec<Diagnostic>, mark: usize) {
    if diags.len() < mark + 2 {
        return;
    }
    let mut seen: Vec<Diagnostic> = Vec::new();
    for d in diags.split_off(mark) {
        if d.severity == merapi_diag::Severity::Warning {
            if seen.contains(&d) {
                continue;
            }
            seen.push(d.clone());
        }
        diags.push(d);
    }
}

fn repeat_component_warnings(
    cx: &ClassCx<'_>,
    attr: &mut Attr<'_, '_>,
    components: &[ast::RecordComponent],
    warned: &[(usize, Diagnostic)],
    canonical: Option<usize>,
) {
    let methods = &cx.header.methods;
    let trees_only = cx.sources.options.defers_lints();
    let compact = canonical.is_some_and(|mi| methods[mi] != MethodSource::RecordCanonical);
    let in_type = |i: usize, d: &Diagnostic| {
        let range = components[i].ty().map(|t| t.syntax().text_range());
        d.primary
            .as_ref()
            .zip(range)
            .is_some_and(|(label, range)| range.contains(label.span.range.start()))
    };
    if canonical.is_some() && (!trees_only || compact) {
        let parameters = warned.iter().filter(|(i, d)| !trees_only || in_type(*i, d));
        attr.diags.extend(parameters.map(|(_, d)| d.clone()));
    }
    if !trees_only {
        let implicit = |i: usize| methods.contains(&MethodSource::RecordAccessor { component: i });
        let accessors = warned.iter().filter(|(i, _)| implicit(*i));
        attr.diags.extend(accessors.map(|(_, d)| d.clone()));
    }
}

fn record_annotations(cx: &ClassCx<'_>, attr: &mut Attr<'_, '_>, out: &mut ClassAnnotations) {
    let Some(record) = &cx.header.record else {
        return;
    };
    let Some(ast::TypeDecl::RecordDecl(d)) = cx.sources.decl(cx.index) else {
        return;
    };
    let Some(h) = d.header() else {
        return;
    };
    let syntax: Vec<ast::RecordComponent> = h.components().collect();
    let info = cx.info;
    let header = cx.header;
    let mut canonical_params: Vec<Vec<Compound>> = Vec::new();
    let mut canonical_types: Vec<TypeCompound> = Vec::new();
    let mut canonical_elements: Vec<Vec<TypeCompound>> = Vec::new();
    let mut canonical_rest: Vec<Vec<TypeCompound>> = Vec::new();
    let canonical = header
        .methods
        .iter()
        .position(|m| *m == MethodSource::RecordCanonical)
        .or_else(|| {
            record
                .canonical
                .and_then(|(mi, k)| (k == crate::enter::CanonicalKind::Compact).then_some(mi))
        });
    let mut warned: Vec<(usize, Diagnostic)> = Vec::new();
    for (i, (name, ty, pos)) in record.components.iter().enumerate() {
        let Some(c) = syntax.get(i) else {
            continue;
        };
        let mark = attr.diags.len();
        let mods = c.modifiers();
        let a = attr.annotate(mods.as_ref(), DeclKind::RecordComponent, name.as_str());
        let mut constant_attr = Vec::new();
        let mut field = Vec::new();
        let mut method = Vec::new();
        let mut param = Vec::new();
        for compound in &a.decl {
            let names = target_set(cx, compound.ty);
            if names.any(|t| t == "RECORD_COMPONENT") {
                constant_attr.push(compound.clone());
            }
            if names.any(|t| t == "FIELD") {
                field.push(compound.clone());
            }
            if names.any(|t| t == "METHOD") {
                method.push(compound.clone());
            }
            if names.any(|t| t == "PARAMETER") {
                param.push(compound.clone());
            }
        }
        let syntax_ty = c
            .ty()
            .filter(|_| !c.is_varargs() || checks_varargs_element(cx));
        let qualified = matches!(
            type_path(cx, syntax_ty.as_ref(), ty, 0),
            TypePath::Qualified(..)
        ) && !(attr.syms().ecj
            && syntax_ty
                .as_ref()
                .is_some_and(|t| attr.names_top_level_type(t, ty)));
        let ecj = attr.syms().ecj;
        let type_annos = |report: bool| -> Vec<(Compound, bool)> {
            a.decl
                .iter()
                .filter_map(|c| {
                    let names = target_set(cx, c.ty);
                    let only = ["FIELD", "METHOD", "PARAMETER"]
                        .iter()
                        .any(|p| !names.any(|t| t == *p));
                    let hybrid = ecj && annotates_declarations(cx, c);
                    (names.any(|t| t == "TYPE_USE") && (report || !only || !qualified || hybrid))
                        .then(|| (c.clone(), only))
                })
                .collect()
        };
        let at = c.ty().map(|t| start(t.syntax())).unwrap_or(*pos);
        let varargs = usize::from(c.is_varargs());
        let mut ellipsis = Vec::new();
        if c.is_varargs() {
            attr.direct_annotations(
                c.syntax(),
                &vec![(0u8, 0u8); type_array_depth(c.ty().as_ref())],
                &mut ellipsis,
            );
        }
        let element_types = cx.type_compounds(
            attr,
            type_annos(true),
            TypeTarget::Field,
            syntax_ty.as_ref(),
            ty,
            at,
            c.syntax(),
        );
        let mut field_types =
            cx.inner_varargs(attr, c.ty().as_ref(), ty, 0, varargs, TypeTarget::Field);
        field_types.extend(with_target(ellipsis.clone(), TypeTarget::Field));
        let first = if attr.syms().ecj {
            0
        } else {
            field_types.len()
        };
        field_types.splice(first..first, element_types);
        if let Some(f) = info.fields.get(i)
            && (!field.is_empty() || !field_types.is_empty())
        {
            out.members.push(MemberAnnotations {
                field: true,
                name: f.name,
                descriptor: f.descriptor,
                pos: *pos,
                decl: field,
                types: field_types.clone(),
                ..MemberAnnotations::default()
            });
        }
        if !constant_attr.is_empty() || !field_types.is_empty() {
            out.components.push(MemberAnnotations {
                field: true,
                name: *name,
                decl: constant_attr,
                types: field_types,
                ..MemberAnnotations::default()
            });
        }
        if let Some(mi) = header
            .methods
            .iter()
            .position(|m| *m == MethodSource::RecordAccessor { component: i })
            && let Some(m) = info.methods.get(mi)
        {
            let element_types = cx.type_compounds(
                attr,
                type_annos(false),
                TypeTarget::Return,
                syntax_ty.as_ref(),
                ty,
                at,
                c.syntax(),
            );
            let mut types =
                cx.inner_varargs(attr, c.ty().as_ref(), ty, 0, varargs, TypeTarget::Return);
            types.extend(with_target(ellipsis.clone(), TypeTarget::Return));
            let first = if attr.syms().ecj { 0 } else { types.len() };
            types.splice(first..first, element_types);
            if !method.is_empty() || !types.is_empty() {
                out.members.push(MemberAnnotations {
                    field: false,
                    name: m.name,
                    descriptor: m.descriptor,
                    pos: *pos,
                    decl: method,
                    types,
                    ..MemberAnnotations::default()
                });
            }
        }
        let mut rest = cx.inner_varargs(
            attr,
            c.ty().as_ref(),
            ty,
            0,
            varargs,
            TypeTarget::Parameter(i as u8),
        );
        rest.extend(with_target(
            ellipsis.clone(),
            TypeTarget::Parameter(i as u8),
        ));
        canonical_rest.push(rest);
        canonical_elements.push(cx.type_compounds(
            attr,
            type_annos(false),
            TypeTarget::Parameter(i as u8),
            syntax_ty.as_ref(),
            ty,
            at,
            c.syntax(),
        ));
        canonical_params.push(param);
        if !attr.syms().ecj && attr.diags.len() > mark {
            single_warnings(&mut attr.diags, mark);
            let warnings = attr.diags[mark..].iter();
            let warnings = warnings.filter(|d| d.severity == merapi_diag::Severity::Warning);
            warned.extend(warnings.map(|d| (i, d.clone())));
        }
    }
    if !warned.is_empty() {
        repeat_component_warnings(cx, attr, &syntax, &warned, canonical);
    }
    canonical_types.extend(canonical_elements.into_iter().flatten());
    let as_field = !cx.syms.ecj
        && cx.sources.options.javac <= COMPACT_PARAMETER_TYPES_AS_FIELDS_UNTIL
        && canonical.is_some_and(|mi| {
            let kind = crate::records::canonical_kind(cx, mi);
            kind == Some(crate::enter::CanonicalKind::Compact)
        });
    canonical_types.extend(canonical_rest.into_iter().flatten().map(|mut t| {
        if as_field {
            t.target = TypeTarget::Field;
        }
        t
    }));
    let Some(mi) = canonical else {
        return;
    };
    let Some(m) = info.methods.get(mi) else {
        return;
    };
    let has_params = canonical_params.iter().any(|p| !p.is_empty());
    if !has_params && canonical_types.is_empty() {
        return;
    }
    if let Some(existing) = out
        .members
        .iter_mut()
        .find(|e| !e.field && e.name == m.name && e.descriptor == m.descriptor)
    {
        if has_params {
            existing.params = canonical_params;
        }
        existing.types.extend(canonical_types);
        return;
    }
    out.members.push(MemberAnnotations {
        field: false,
        name: m.name,
        descriptor: m.descriptor,
        pos: TextSize::from(u32::MAX),
        params: if has_params {
            canonical_params
        } else {
            Vec::new()
        },
        types: canonical_types,
        ..MemberAnnotations::default()
    });
}

fn annotates_declarations(cx: &ClassCx<'_>, anno: &Compound) -> bool {
    target_set(cx, anno.ty).any(|t| t != "TYPE_USE" && t != "TYPE_PARAMETER")
}

fn valid_element_type(cx: &ClassCx<'_>, t: &Type, top: bool) -> bool {
    match t {
        Type::Primitive(_) => true,
        Type::Array(e) => top && valid_element_type(cx, e, false),
        Type::Class(c) => {
            if c.class == cx.syms.string || c.class == cx.syms.class {
                return true;
            }
            if !cx.syms.ecj && crate::enter::is_unresolved_class(cx.model, c.class) {
                return true;
            }
            cx.model
                .complete(c.class)
                .is_ok_and(|i| i.flags.intersects(Flags::ENUM | Flags::ANNOTATION))
        }
        Type::Error => true,
        _ => false,
    }
}

fn check_annotation_decl(cx: &ClassCx<'_>, attr: &mut Attr<'_, '_>, d: &ast::AnnotationTypeDecl) {
    let file = cx.file;
    if let Some(ext) = d.extends_clause()
        && let Some(t) = ext.types().next()
    {
        let at = match (cx.sources.options.ecj.active, d.name()) {
            (true, Some(name)) => merapi_span::Span::new(file, name.text_range()),
            _ => node_span(file, start(t.syntax()), t.syntax()),
        };
        attr.error(messages::CANT_EXTEND_INTF_ANNOTATION, at, &[]);
    }
    if let Some(tps) = d.type_parameters()
        && let Some(p) = tps.params().next()
    {
        let last = tps
            .params()
            .last()
            .unwrap_or_else(|| tps.params().next().unwrap());
        let at = node_span(file, start(p.syntax()), last.syntax());
        let cyclic = !cx.sources.options.ecj.active
            && cx.header.diagnostics.iter().any(|diag| {
                diag.key == messages::CYCLIC_INHERITANCE
                    && diag.primary.as_ref().is_some_and(|label| {
                        label.span.file == at.file && label.span.range.start() == at.range.start()
                    })
            });
        if !cyclic {
            let shown = cx.types.class_symbol(cx.class);
            attr.error(
                messages::INTF_ANNOTATION_CANT_HAVE_TYPE_PARAMS,
                at,
                &[shown],
            );
        }
    }
    let members = cx.members();
    let mut cyclic_pending = Vec::new();
    for m in members {
        let ast::Member::MethodDecl(md) = m else {
            continue;
        };
        let Some(name_tok) = md.name() else {
            continue;
        };
        let name_at = node_span(file, name_tok.text_range().start(), md.syntax());
        if let Some(list) = md.parameters() {
            let first = list
                .params()
                .next()
                .map(|p| p.syntax().clone())
                .or_else(|| list.receiver().map(|r| r.syntax().clone()));
            if let Some(p) = first {
                let pos = p
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| matches!(t.kind(), IDENT | UNDERSCORE | THIS_KW))
                    .map(|t| t.text_range().start())
                    .unwrap_or_else(|| pref(&p));
                let at = if cx.sources.options.ecj.active {
                    node_span(file, name_tok.text_range().start(), list.syntax())
                } else {
                    node_span(file, pos, &p)
                };
                attr.error(messages::INTF_ANNOTATION_MEMBERS_CANT_HAVE_PARAMS, at, &[]);
            }
        }
        if let Some(t) = md.throws_clause().and_then(|t| t.types().next()) {
            let at = node_span(file, start(t.syntax()), t.syntax());
            attr.error(messages::THROWS_NOT_ALLOWED_IN_INTF_ANNOTATION, at, &[]);
        }
        let type_params = md.type_parameters().and_then(|t| t.params().next());
        if !cx.sources.options.ecj.active
            && let Some(p) = type_params.as_ref()
        {
            let at = node_span(file, start(p.syntax()), p.syntax());
            attr.error(
                messages::INTF_ANNOTATION_MEMBERS_CANT_HAVE_TYPE_PARAMS,
                at,
                &[],
            );
        }
        let name = ast::token_name(&name_tok).to_string();
        let ret = cx
            .info
            .methods
            .iter()
            .find(|mi| mi.name.as_str() == name && mi.params.is_empty())
            .map(|mi| mi.ret.clone())
            .unwrap_or(Type::Error);
        if let Some(rt) = md.return_type()
            && !valid_element_type(cx, &ret, true)
        {
            let at = if cx.sources.options.ecj.active {
                node_span(file, start(rt.syntax()), rt.syntax())
            } else {
                node_span(file, type_tree_pos(rt.syntax()), rt.syntax())
            };
            let shown_type = cx.types.display(&ret);
            let mut shown_decl = cx.types.class_symbol(cx.class);
            if !cx.info.type_params.is_empty() {
                let params: Vec<&str> = cx
                    .info
                    .type_params
                    .iter()
                    .map(|v| cx.info.type_vars[v.index as usize].name.as_str())
                    .collect();
                shown_decl.push('<');
                shown_decl.push_str(&params.join(", "));
                shown_decl.push('>');
            }
            attr.error(
                messages::INVALID_ANNOTATION_MEMBER_TYPE,
                at,
                &[shown_type, name.clone(), shown_decl],
            );
        }
        if cx.sources.options.ecj.active
            && let Some(p) = type_params.as_ref()
        {
            let end = md
                .parameters()
                .map(|l| l.syntax().text_range().end())
                .unwrap_or_else(|| p.syntax().text_range().end());
            let at =
                merapi_span::Span::new(file, TextRange::new(name_tok.text_range().start(), end));
            attr.error(
                messages::INTF_ANNOTATION_MEMBERS_CANT_HAVE_TYPE_PARAMS,
                at,
                &[],
            );
        }
        let has_params = md.parameters().is_some_and(|l| l.params().next().is_some());
        if !has_params && !cx.sources.options.ecj.active {
            let annotation = cx.model.find("java/lang/annotation/Annotation");
            for owner in annotation.into_iter().chain([cx.syms.object]) {
                let clash = cx
                    .model
                    .declared_methods(owner, &name)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|id| cx.model.method(id))
                    .find(|i| {
                        i.params.is_empty() && i.flags.intersects(Flags::PUBLIC | Flags::PROTECTED)
                    })
                    .map(|i| format!("{}()", i.name));
                if let Some(sig) = clash {
                    let shown = cx.types.display(&Type::class(owner));
                    attr.error(
                        messages::INTF_ANNOTATION_MEMBER_CLASH,
                        name_at,
                        &[sig, shown],
                    );
                }
            }
        }
        if cx.sources.options.ecj.active {
            let mut leaf = &ret;
            while let Type::Array(e) = leaf {
                leaf = e;
            }
            if let Some(c) = leaf.class_id()
                && cx
                    .model
                    .complete(c)
                    .is_ok_and(|i| i.flags.contains(Flags::ANNOTATION))
            {
                let at = match md.return_type() {
                    Some(rt) => {
                        merapi_span::Span::new(file, crate::unused::trimmed_range(rt.syntax()))
                    }
                    None => name_at,
                };
                let current = ecj_annotation_name(cx, cx.class);
                if c == cx.class {
                    attr.error(messages::CYCLIC_ANNOTATION_ELEMENT, at, &[current]);
                } else if annotation_reaches(cx, c, cx.class, &mut Vec::new()) {
                    let target = ecj_annotation_name(cx, c);
                    attr.error(
                        crate::ecj_messages::ANNOTATION_CIRCULARITY,
                        at,
                        &[current, target],
                    );
                }
            }
        } else {
            let mut visiting = vec![cx.class];
            if let Some(cycle) = element_cycle(cx, &ret, &mut visiting)
                && !cycle
                    .iter()
                    .any(|c| cx.sources.class_index(*c).is_some_and(|i| i < cx.index))
            {
                let shown = cx.types.display(&Type::class(cx.class));
                cyclic_pending.push((name_at, shown));
            }
        }
    }
    let meta = &cx.info.annotation_meta;
    if let Some(container) = meta.repeatable {
        let mods = d.modifiers();
        if let Some(repeatable) = mods.as_ref().and_then(|m| {
            m.annotations()
                .find(|a| a.name().is_some_and(|n| n.text().ends_with("Repeatable")))
        }) {
            let value = repeatable
                .args()
                .filter(|_| attr.syms().ecj)
                .and_then(|args| args.syntax().children().last())
                .map(|v| match child_token_kind(&v, EQ) {
                    true => v.children().last().unwrap_or(v),
                    false => v,
                });
            let at = match value {
                Some(v) => merapi_span::Span::new(file, crate::unused::trimmed_range(&v)),
                None => node_span(file, start(repeatable.syntax()), repeatable.syntax()),
            };
            validate_repeatable(cx, attr, container, at);
        }
    }
    for (at, shown) in cyclic_pending {
        attr.error(messages::CYCLIC_ANNOTATION_ELEMENT, at, &[shown]);
    }
}

pub(crate) fn type_tree_pos(node: &SyntaxNode) -> TextSize {
    let token = match node.kind() {
        ARRAY_TYPE => node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.kind() == L_BRACK),
        CLASS_TYPE => node
            .children()
            .find(|n| n.kind() == TYPE_ARGUMENTS)
            .and_then(|n| n.first_token())
            .filter(|t| t.kind() == LT),
        _ => None,
    };
    token
        .map(|t| t.text_range().start())
        .unwrap_or_else(|| start(node))
}

fn ecj_annotation_name(cx: &ClassCx<'_>, c: ClassId) -> String {
    cx.sources.class_index(c).map_or_else(
        || cx.types.display(&Type::class(c)),
        |i| cx.sources.ecj_short_readable(cx.model, i, true),
    )
}

fn annotation_reaches(
    cx: &ClassCx<'_>,
    from: ClassId,
    target: ClassId,
    seen: &mut Vec<ClassId>,
) -> bool {
    if from == target {
        return true;
    }
    if seen.contains(&from) {
        return false;
    }
    let Ok(info) = cx.model.complete(from) else {
        return false;
    };
    if !info.flags.contains(Flags::ANNOTATION) {
        return false;
    }
    seen.push(from);
    for m in &info.methods {
        let mut leaf = &m.ret;
        while let Type::Array(e) = leaf {
            leaf = e;
        }
        let Some(c) = leaf.class_id() else {
            continue;
        };
        if annotation_reaches(cx, c, target, seen) {
            seen.pop();
            return true;
        }
    }
    seen.pop();
    false
}

fn element_cycle(cx: &ClassCx<'_>, t: &Type, visiting: &mut Vec<ClassId>) -> Option<Vec<ClassId>> {
    match t {
        Type::Array(e) => element_cycle(cx, e, visiting),
        Type::Class(c) => {
            let info = cx.model.complete(c.class).ok()?;
            if !info.flags.contains(Flags::ANNOTATION) {
                return None;
            }
            if visiting.contains(&c.class) {
                return Some(visiting.clone());
            }
            visiting.push(c.class);
            let found = info
                .methods
                .iter()
                .find_map(|m| element_cycle(cx, &m.ret, visiting));
            visiting.pop();
            found
        }
        _ => None,
    }
}

fn child_token_kind(node: &SyntaxNode, kind: merapi_syntax::SyntaxKind) -> bool {
    node.children_with_tokens()
        .any(|c| c.as_token().is_some_and(|t| t.kind() == kind))
}

fn ecj_missing_targets(container: &TargetSet<'_>, contained: &TargetSet<'_>) -> Vec<&'static str> {
    const TARGETS: [(&str, u32); 12] = [
        ("TYPE", 1 << 0),
        ("FIELD", 1 << 1),
        ("METHOD", 1 << 2),
        ("PARAMETER", 1 << 3),
        ("CONSTRUCTOR", 1 << 4),
        ("LOCAL_VARIABLE", 1 << 5),
        ("ANNOTATION_TYPE", 1 << 6),
        ("PACKAGE", 1 << 7),
        ("TYPE_PARAMETER", 1 << 8),
        ("TYPE_USE", 1 << 9),
        ("MODULE", 1 << 10),
        ("RECORD_COMPONENT", 1 << 11),
    ];
    const DECLARATION: u32 = !(1 << 9);
    let mask = |set: &TargetSet<'_>| match set {
        TargetSet::Default => DECLARATION,
        TargetSet::Explicit(list) => list.iter().fold(0, |m, t| {
            TARGETS
                .iter()
                .find(|(name, _)| *name == t.as_str())
                .map_or(m, |(_, bit)| m | bit)
        }),
    };
    let container_mask = mask(container);
    let contained_mask = mask(contained);
    let missing = container_mask & !contained_mask;
    let mut out = Vec::new();
    for (name, bit) in TARGETS {
        if missing & bit == 0 {
            continue;
        }
        if (name == "TYPE" || name == "TYPE_PARAMETER") && contained_mask & (1 << 9) != 0 {
            continue;
        }
        if name == "ANNOTATION_TYPE" && contained_mask & ((1 << 6) | (1 << 0) | (1 << 9)) != 0 {
            continue;
        }
        out.push(name);
    }
    out
}
fn validate_repeatable(
    cx: &ClassCx<'_>,
    attr: &mut Attr<'_, '_>,
    container: ClassId,
    at: merapi_span::Span,
) {
    let model = cx.model;
    let contained = cx.class;
    let Ok(cinfo) = model.complete(container) else {
        return;
    };
    if attr.syms().ecj && !cinfo.flags.contains(Flags::ANNOTATION) {
        return;
    }
    let cname = cx.types.display(&Type::class(container));
    let shown = cx.types.display(&Type::class(contained));
    let expected = Type::array(Type::class(contained));
    match cinfo
        .methods
        .iter()
        .find(|m| m.name.as_str() == "value" && m.params.is_empty())
    {
        Some(m) if m.ret != expected => {
            let args = [
                cname.clone(),
                cx.types.display(&m.ret),
                cx.types.display(&expected),
            ];
            attr.error(
                messages::INVALID_REPEATABLE_ANNOTATION_VALUE_RETURN,
                at,
                &args,
            );
        }
        Some(_) => {}
        None => attr.error(
            messages::INVALID_REPEATABLE_ANNOTATION_NO_VALUE,
            at,
            std::slice::from_ref(&cname),
        ),
    }
    let mine = &cx.info.annotation_meta;
    let theirs = &cinfo.annotation_meta;
    if theirs.retention() < mine.retention() {
        let args = if attr.syms().ecj {
            vec![
                shown.clone(),
                mine.retention().name().to_string(),
                cname.clone(),
                theirs.retention().name().to_string(),
            ]
        } else {
            vec![
                cname.clone(),
                theirs.retention().name().to_string(),
                shown.clone(),
                mine.retention().name().to_string(),
            ]
        };
        attr.error(messages::INVALID_REPEATABLE_ANNOTATION_RETENTION, at, &args);
    }
    if mine.documented && !theirs.documented {
        let args = if attr.syms().ecj {
            vec![shown.clone(), cname.clone()]
        } else {
            vec![cname.clone(), shown.clone()]
        };
        attr.error(
            messages::INVALID_REPEATABLE_ANNOTATION_NOT_DOCUMENTED,
            at,
            &args,
        );
    }
    if mine.inherited && !theirs.inherited {
        let args = if attr.syms().ecj {
            vec![shown.clone(), cname.clone()]
        } else {
            vec![cname.clone(), shown.clone()]
        };
        attr.error(
            messages::INVALID_REPEATABLE_ANNOTATION_NOT_INHERITED,
            at,
            &args,
        );
    }
    let container_targets = target_set(cx, container);
    let contained_targets = target_set(cx, contained);
    let subset = match &container_targets {
        TargetSet::Default => DEFAULT_TARGETS.iter().all(|n2| {
            contained_targets.any(|n1| {
                n1 == *n2
                    || (n1 == "TYPE" && *n2 == "ANNOTATION_TYPE")
                    || (n1 == "TYPE_USE"
                        && matches!(*n2, "TYPE" | "ANNOTATION_TYPE" | "TYPE_PARAMETER"))
            })
        }),
        TargetSet::Explicit(list) => list.iter().all(|n2| {
            let n2 = n2.as_str();
            contained_targets.any(|n1| {
                n1 == n2
                    || (n1 == "TYPE" && n2 == "ANNOTATION_TYPE")
                    || (n1 == "TYPE_USE"
                        && matches!(n2, "TYPE" | "ANNOTATION_TYPE" | "TYPE_PARAMETER"))
            })
        }),
    };
    if attr.syms().ecj {
        let missing = ecj_missing_targets(&container_targets, &contained_targets);
        if !missing.is_empty() {
            attr.error(
                crate::ecj_messages::REPEATABLE_TARGET_MISMATCH,
                at,
                &[cname.clone(), shown.clone(), missing.join(", ")],
            );
        }
    } else if !subset {
        attr.error(
            messages::INVALID_REPEATABLE_ANNOTATION_INCOMPATIBLE_TARGET,
            at,
            &[cname.clone(), shown.clone()],
        );
    }
    for m in cinfo.methods.iter() {
        if m.name.as_str() != "value"
            && m.params.is_empty()
            && !m.flags.contains(Flags::STATIC)
            && !m.flags.contains(Flags::ANNOTATION_DEFAULT)
            && !m.is_constructor()
            && !m.is_static_init()
        {
            let element = if attr.syms().ecj {
                m.name.as_str().to_string()
            } else {
                format!("{}()", m.name)
            };
            attr.error(
                messages::INVALID_REPEATABLE_ANNOTATION_ELEM_NONDEFAULT,
                at,
                &[cname.clone(), element],
            );
        }
    }
}

fn green_annotation_nodes(node: &SyntaxNode) -> Vec<SyntaxNode> {
    let mut out = Vec::new();
    let base = node.text_range().start();
    let green = node.green();
    let mut pos = base;
    for child in green.children() {
        if let Some(n) = child.as_node()
            && n.kind().0 == ANNOTATION as u16
            && let Some(node) = child_node_at(node, TextRange::at(pos, n.text_len()))
        {
            out.push(node);
        }
        pos += child.text_len();
    }
    out
}

fn child_node_at(parent: &SyntaxNode, range: TextRange) -> Option<SyntaxNode> {
    match parent.child_or_token_at_range(range)? {
        rowan::NodeOrToken::Node(node) => Some(node),
        rowan::NodeOrToken::Token(_) => None,
    }
}

pub(crate) fn annotated(node: &SyntaxNode) -> bool {
    node.green()
        .children()
        .any(|c| c.as_node().is_some_and(|n| n.kind().0 == ANNOTATION as u16))
}

pub(crate) fn annotates_reference(leftmost: &SyntaxNode) -> bool {
    leftmost
        .ancestors()
        .find(|a| !ast::Type::can_cast(a.kind()))
        .is_some_and(|a| a.kind() == METHOD_REF)
}

pub(crate) fn tested_type_annotations(
    leftmost: &SyntaxNode,
) -> impl Iterator<Item = ast::Annotation> + use<> {
    leftmost
        .ancestors()
        .find(|a| !ast::Type::can_cast(a.kind()))
        .filter(|a| a.kind() == INSTANCEOF_EXPR)
        .and_then(|a| a.children().find(|c| c.kind() == MODIFIERS))
        .into_iter()
        .flat_map(|m| m.children().filter_map(ast::Annotation::cast))
}

pub(crate) fn green_has_annotation(g: &rowan::GreenNodeData) -> bool {
    fn go(g: &rowan::GreenNodeData, depth: u32) -> bool {
        if depth != 0 && depth & 0xff == 0 {
            return stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, || go_inner(g, depth));
        }
        go_inner(g, depth)
    }
    fn go_inner(g: &rowan::GreenNodeData, depth: u32) -> bool {
        g.children().any(|c| match c {
            rowan::NodeOrToken::Node(n) => {
                merapi_syntax::SyntaxKind::from_raw(n.kind().0) == ANNOTATION || go(n, depth + 1)
            }
            rowan::NodeOrToken::Token(_) => false,
        })
    }
    go_inner(g, 0)
}
