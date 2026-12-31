use merapi_diag::{Diagnostic, MessageKey, Mode};
use merapi_model::{Flags, Model, ModuleId, Type, TypeVarId, Wildcard};
use merapi_span::{FileId, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::{SyntaxKind, SyntaxNode};
use rustc_hash::{FxHashMap, FxHashSet};

use merapi_syntax::ast::{self, AstNode};

use crate::enter::{NestKind, Sources};
use crate::ir::{
    Block, ClassUnit, Const, Expr, ExprKind, MemberRef, MethodKind, MethodUnit, Stmt, StmtKind,
};
use crate::messages;
use crate::types::Symtab;

pub struct Problem {
    pub file: FileId,
    pub range: TextRange,
    pub message: String,
    pub mandatory: bool,
    pub syntax: bool,
    pub key: MessageKey,
    pub seq: usize,
}

pub fn problem_from(diagnostic: &Diagnostic, mandatory: bool, seq: usize) -> Option<Problem> {
    let label = diagnostic.primary.as_ref()?;
    let template = diagnostic.key.template(Mode::Ecj);
    let message = if template.is_empty() {
        merapi_diag::format_message(diagnostic.key.template(Mode::Javac), &diagnostic.args)
    } else {
        merapi_diag::format_message(template, &diagnostic.args)
    };
    Some(Problem {
        file: label.span.file,
        range: label.span.range,
        message,
        mandatory,
        syntax: merapi_syntax::breaks_the_syntax(diagnostic.key),
        key: diagnostic.key,
        seq,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ctx {
    File,
    Type(TextRange),
    Method(TextRange),
    Ctor {
        class: TextRange,
        implicit_only: bool,
    },
    None,
}

fn class_kind(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL
    )
}

fn innermost_class_at(root: &SyntaxNode, pos: TextSize) -> Option<TextRange> {
    let at = u32::from(pos);
    root.descendants()
        .filter(|n| class_kind(n.kind()))
        .filter(|n| {
            u32::from(n.text_range().start()) <= at && at <= u32::from(n.text_range().end())
        })
        .min_by_key(|n| u32::from(n.text_range().end()) - u32::from(n.text_range().start()))
        .map(|n| n.text_range())
}

fn untagged_import(root: &SyntaxNode, problem: &Problem) -> bool {
    const UNTAGGED: [&str; 6] = [
        "The import ",
        "The static import ",
        "Only a type can be imported",
        "The package {0} is not accessible",
        "The field ",
        "{0} cannot be resolved or is not a field",
    ];
    !problem.syntax
        && UNTAGGED.iter().any(|t| problem.key.ecj.starts_with(t))
        && root
            .token_at_offset(problem.range.start())
            .right_biased()
            .is_some_and(|t| t.parent_ancestors().any(|n| n.kind() == IMPORT_DECL))
}

fn context(root: &SyntaxNode, problem: &Problem) -> Ctx {
    let pos = problem.range.start();
    if problem.key == messages::UNREPORTED_EXCEPTION_DEFAULT_CTOR
        || problem.key == messages::VAR_NOT_INITIALIZED_IN_DEFAULT_CTOR
    {
        return match innermost_class_at(root, pos) {
            Some(class) => Ctx::Ctor {
                class,
                implicit_only: true,
            },
            None => Ctx::File,
        };
    }
    if problem.key == messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED
        || problem.key == messages::FIELD_MIGHT_NOT_HAVE_BEEN_INITIALIZED_HINT_MISSING_DEFAULT
    {
        return match innermost_class_at(root, pos) {
            Some(class) => Ctx::Ctor {
                class,
                implicit_only: false,
            },
            None => Ctx::File,
        };
    }
    if problem.key == messages::DUPLICATE_NESTED_TYPE {
        return match crate::unused::duplicate_type_context(root, pos) {
            Some(n) if class_kind(n.kind()) => Ctx::Type(n.text_range()),
            Some(n) => Ctx::Method(n.text_range()),
            None => Ctx::None,
        };
    }
    if problem.key == messages::ALREADY_DEFINED_METHOD
        || problem.key == messages::DUPLICATE_CLASS
        || problem.key == messages::CLASH_WITH_PKG_OF_SAME_NAME
        || problem.key == crate::ecj_messages::DUPLICATE_METHOD
        || problem.key == crate::ecj_messages::DUPLICATE_METHOD_ERASURE
        || problem.key == crate::ecj_messages::ENUM_SPECIAL_METHOD
    {
        return Ctx::None;
    }
    if problem.syntax && problem.message.contains("to complete ClassBody") {
        let at = u32::from(pos);
        return match root
            .descendants()
            .filter(|n| class_kind(n.kind()))
            .filter(|n| u32::from(n.text_range().start()) <= at)
            .max_by_key(|n| u32::from(n.text_range().start()))
            .map(|n| n.text_range())
        {
            Some(class) => Ctx::Type(class),
            None => Ctx::File,
        };
    }
    if problem.syntax && problem.message.contains("to complete MethodBody") {
        let at = u32::from(pos);
        let method = root
            .descendants()
            .filter(|n| {
                matches!(
                    n.kind(),
                    METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
                )
            })
            .filter(|n| u32::from(n.text_range().start()) <= at)
            .max_by_key(|n| u32::from(n.text_range().start()))
            .map(|n| n.text_range());
        return match method {
            Some(m) => Ctx::Method(m),
            None => Ctx::File,
        };
    }
    if u32::from(pos) >= u32::from(root.text_range().end()) {
        return match innermost_class_at(root, pos) {
            Some(class) => Ctx::Type(class),
            None => Ctx::File,
        };
    }
    let Some(token) = root
        .token_at_offset(pos)
        .right_biased()
        .or_else(|| root.token_at_offset(pos).left_biased())
    else {
        return Ctx::File;
    };
    if token.kind() == EOF {
        return match innermost_class_at(root, pos) {
            Some(class) => Ctx::Type(class),
            None => Ctx::File,
        };
    }
    let mut method: Option<TextRange> = None;
    let mut class: Option<TextRange> = None;
    let mut lambda = false;
    let mut in_body = false;
    let at = u32::from(pos);
    for anc in token.parent_ancestors() {
        match anc.kind() {
            LAMBDA_EXPR => {
                if method.is_none() && class.is_none() {
                    lambda = true;
                }
            }
            BLOCK => {
                if class.is_none()
                    && method.is_none()
                    && let Some(parent) = anc.parent()
                    && matches!(
                        parent.kind(),
                        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
                    )
                    && u32::from(anc.text_range().start()) < at
                    && at < u32::from(anc.text_range().end())
                {
                    in_body = true;
                }
            }
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                if method.is_none() && class.is_none() {
                    method = Some(anc.text_range());
                }
            }
            kind if class_kind(kind) && class.is_none() => {
                class = Some(anc.text_range());
            }
            _ => {}
        }
    }
    if problem.syntax {
        if in_body && let Some(m) = method {
            return Ctx::Method(m);
        }
        return match class {
            Some(c) => Ctx::Type(c),
            None => Ctx::File,
        };
    }
    if lambda {
        return match class {
            Some(c) => Ctx::Type(c),
            None => Ctx::File,
        };
    }
    if let Some(m) = method {
        return Ctx::Method(m);
    }
    match class {
        Some(c) => Ctx::Type(c),
        None => Ctx::File,
    }
}

fn method_name_pos(node: &SyntaxNode) -> Option<TextSize> {
    let token = match node.kind() {
        METHOD_DECL => ast::MethodDecl::cast(node.clone()).and_then(|d| d.name()),
        CONSTRUCTOR_DECL => ast::ConstructorDecl::cast(node.clone()).and_then(|d| d.name()),
        COMPACT_CONSTRUCTOR_DECL => {
            ast::CompactConstructorDecl::cast(node.clone()).and_then(|d| d.name())
        }
        _ => None,
    }?;
    Some(token.text_range().start())
}

struct MethodSyntax {
    pos: TextSize,
    range: TextRange,
    ret: Option<String>,
    params: Vec<String>,
    throws: Vec<String>,
    throws_ranges: Vec<TextRange>,
    has_throws: bool,
    signature: Vec<TextRange>,
    bounds: FxHashMap<String, String>,
    diamond: bool,
}

impl MethodSyntax {
    fn kept_throws(&self, info: &FileInfo) -> Vec<String> {
        self.throws
            .iter()
            .zip(&self.throws_ranges)
            .filter(|(_, r)| !info.arity_within(**r))
            .map(|(t, _)| t.clone())
            .collect()
    }

    fn unbound_signature(&self, info: &FileInfo) -> bool {
        self.signature
            .iter()
            .any(|r| info.arity_within(*r) || info.unresolved_within(*r))
    }
}

fn signature_ranges(node: &SyntaxNode) -> Vec<TextRange> {
    let mut out = Vec::new();
    match node.kind() {
        METHOD_DECL => {
            if let Some(m) = ast::MethodDecl::cast(node.clone()) {
                out.extend(m.return_type().map(|t| t.syntax().text_range()));
                if let Some(list) = m.parameters() {
                    out.extend(
                        list.params()
                            .filter_map(|p| p.ty())
                            .map(|t| t.syntax().text_range()),
                    );
                }
            }
        }
        CONSTRUCTOR_DECL => {
            if let Some(m) = ast::ConstructorDecl::cast(node.clone())
                && let Some(list) = m.parameters()
            {
                out.extend(
                    list.params()
                        .filter_map(|p| p.ty())
                        .map(|t| t.syntax().text_range()),
                );
            }
        }
        _ => {}
    }
    out
}

fn throws_syntax(clause: Option<ast::ThrowsClause>) -> (Vec<String>, Vec<TextRange>, bool) {
    let Some(clause) = clause else {
        return (Vec::new(), Vec::new(), false);
    };
    let (texts, ranges) = clause
        .types()
        .filter(|t| !bound_has_diamond(t))
        .map(|t| (t.syntax().text().to_string(), t.syntax().text_range()))
        .unzip();
    (texts, ranges, clause.types().next().is_some())
}

fn signature_diamond(node: &SyntaxNode) -> bool {
    let mut tys: Vec<ast::Type> = Vec::new();
    let mut params: Vec<ast::Parameter> = Vec::new();
    match node.kind() {
        METHOD_DECL => {
            if let Some(m) = ast::MethodDecl::cast(node.clone()) {
                if let Some(t) = m.return_type() {
                    tys.push(t);
                }
                if let Some(list) = m.parameters() {
                    params.extend(list.params());
                }
            }
        }
        CONSTRUCTOR_DECL => {
            if let Some(m) = ast::ConstructorDecl::cast(node.clone())
                && let Some(list) = m.parameters()
            {
                params.extend(list.params());
            }
        }
        _ => {}
    }
    tys.extend(params.iter().filter_map(|p| p.ty()));
    if tys.iter().any(bound_has_diamond) {
        return true;
    }
    let error_diamond = |n: &SyntaxNode| n.kind() == ERROR && n.text().to_string().contains("<>");
    node.children().any(|c| error_diamond(&c))
}

fn bound_has_diamond(ty: &ast::Type) -> bool {
    ty.syntax().descendants().any(|node| {
        (node.kind() == CLASS_TYPE
            && ast::ClassType::cast(node.clone())
                .is_some_and(|ct| ct.type_arguments().is_some_and(|args| args.is_diamond())))
            || (node.kind() == ERROR && node.text().to_string().contains("<>"))
    })
}

fn bound_kept_for_stub(ty: &ast::Type) -> bool {
    if !bound_has_diamond(ty) {
        return true;
    }
    matches!(
        ty,
        ast::Type::ClassType(ct)
            if ct.type_arguments().is_some_and(|args| args.is_diamond())
    )
}

fn type_bounds(params: ast::TypeParameters) -> FxHashMap<String, String> {
    let mut out = FxHashMap::default();
    for param in params.params() {
        if let Some(name) = param.name() {
            let bound = param
                .bounds()
                .into_iter()
                .find(bound_kept_for_stub)
                .map(|t| t.syntax().text().to_string());
            if let Some(bound) = bound {
                out.insert(name.text().to_string(), bound);
            }
        }
    }
    out
}

fn method_syntax(node: &SyntaxNode) -> MethodSyntax {
    let (ret, params, throws, bounds) = match node.kind() {
        METHOD_DECL => {
            let m = ast::MethodDecl::cast(node.clone());
            (
                m.as_ref()
                    .and_then(|m| m.return_type())
                    .map(|t| t.syntax().text().to_string()),
                m.as_ref()
                    .and_then(|m| m.parameters())
                    .map(|list| {
                        list.params()
                            .map(|p| {
                                p.ty()
                                    .map(|t| t.syntax().text().to_string())
                                    .unwrap_or_default()
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                throws_syntax(m.as_ref().and_then(|m| m.throws_clause())),
                m.as_ref()
                    .and_then(|m| m.type_parameters())
                    .map(type_bounds),
            )
        }
        CONSTRUCTOR_DECL => {
            let m = ast::ConstructorDecl::cast(node.clone());
            (
                None,
                m.as_ref()
                    .and_then(|m| m.parameters())
                    .map(|list| {
                        list.params()
                            .map(|p| {
                                p.ty()
                                    .map(|t| t.syntax().text().to_string())
                                    .unwrap_or_default()
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                throws_syntax(m.as_ref().and_then(|m| m.throws_clause())),
                m.as_ref()
                    .and_then(|m| m.type_parameters())
                    .map(type_bounds),
            )
        }
        COMPACT_CONSTRUCTOR_DECL => {
            let m = ast::CompactConstructorDecl::cast(node.clone());
            (
                None,
                Vec::new(),
                (Vec::new(), Vec::new(), false),
                m.as_ref()
                    .and_then(|m| m.type_parameters())
                    .map(type_bounds),
            )
        }
        _ => (None, Vec::new(), (Vec::new(), Vec::new(), false), None),
    };
    let (throws, throws_ranges, has_throws) = throws;
    MethodSyntax {
        pos: method_name_pos(node).unwrap_or_else(|| node.text_range().start()),
        range: node.text_range(),
        ret,
        params,
        throws,
        throws_ranges,
        has_throws,
        signature: signature_ranges(node),
        bounds: bounds.unwrap_or_default(),
        diamond: signature_diamond(node),
    }
}

fn method_nodes(decl: &SyntaxNode) -> Vec<MethodSyntax> {
    let mut out = Vec::new();
    for node in decl.descendants() {
        if !matches!(
            node.kind(),
            METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
        ) {
            continue;
        }
        let mut nested = false;
        for anc in node.ancestors().skip(1) {
            if anc == *decl {
                break;
            }
            if class_kind(anc.kind()) {
                nested = true;
                break;
            }
        }
        if nested || method_name_pos(&node).is_none() {
            continue;
        }
        out.push(method_syntax(&node));
    }
    out
}

#[derive(Default)]
struct Imports {
    single: FxHashMap<String, String>,
    wildcard: Vec<String>,
}

fn import_map(root: &SyntaxNode) -> Imports {
    let mut out = Imports::default();
    for node in root.descendants().filter(|n| n.kind() == IMPORT_DECL) {
        let text = node.text().to_string();
        let text = text.trim().trim_end_matches(';').trim();
        let text = text.strip_prefix("import").unwrap_or(text).trim();
        let text = text.strip_prefix("static ").unwrap_or(text).trim();
        if let Some(pkg) = text.strip_suffix(".*") {
            out.wildcard.push(pkg.replace('.', "/"));
            continue;
        }
        if let Some(simple) = text.rsplit('.').next() {
            out.single
                .insert(simple.to_string(), text.replace('.', "/"));
        }
    }
    out
}

fn base_type_text(text: &str, imports: &Imports) -> Option<String> {
    let mut cleaned = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '@' => {
                i += 1;
                while i < chars.len()
                    && (chars[i].is_alphanumeric() || chars[i] == '.' || chars[i] == '_')
                {
                    i += 1;
                }
                if i < chars.len() && chars[i] == '(' {
                    let mut depth = 0;
                    while i < chars.len() {
                        if chars[i] == '(' {
                            depth += 1;
                        } else if chars[i] == ')' {
                            depth -= 1;
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        }
                        i += 1;
                    }
                }
            }
            '<' => {
                let mut depth = 0;
                while i < chars.len() {
                    if chars[i] == '<' {
                        depth += 1;
                    } else if chars[i] == '>' {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    i += 1;
                }
            }
            c => {
                cleaned.push(c);
                i += 1;
            }
        }
    }
    let cleaned = cleaned.trim();
    let head = cleaned.split(['&', '|']).next().unwrap_or(cleaned).trim();
    let head = head.strip_suffix("...").map_or(head, str::trim_end);
    let mut dims = if cleaned.trim_end().ends_with("...") {
        1
    } else {
        0
    };
    let mut base = head.trim_end().to_string();
    loop {
        let trimmed = base.trim_end();
        if let Some(stripped) = trimmed.strip_suffix(']')
            && let Some(open) = stripped.rfind('[')
            && stripped[open + 1..].trim().is_empty()
        {
            dims += 1;
            base = stripped[..open].trim_end().to_string();
            continue;
        }
        break;
    }
    let base = base.trim().replace(' ', "");
    if base.is_empty() {
        return None;
    }
    let expanded = if !base.contains('.') {
        imports
            .single
            .get(&base)
            .cloned()
            .unwrap_or_else(|| base.clone())
    } else {
        base.replace('.', "/")
    };
    Some(format!("{}|{expanded}", "[".repeat(dims)))
}

fn syntax_erasure(imports: &Imports, text: &str, extra_dims: usize) -> Option<String> {
    let raw = base_type_text(text, imports)?;
    let (dims, internal) = raw.split_once('|')?;
    let dims = dims.len() + extra_dims;
    let primitive = match internal {
        "boolean" => Some("Z"),
        "byte" => Some("B"),
        "char" => Some("C"),
        "short" => Some("S"),
        "int" => Some("I"),
        "long" => Some("J"),
        "float" => Some("F"),
        "double" => Some("D"),
        "void" => Some("V"),
        _ => None,
    };
    if let Some(letter) = primitive {
        return Some(format!("{}{letter}", "[".repeat(dims)));
    }
    Some(format!("{}L{internal};", "[".repeat(dims)))
}

fn is_error_ty(model: &Model, ty: &Type) -> bool {
    is_error_ty_with(model, ty, &mut Vec::new())
}

fn is_error_ty_with(model: &Model, ty: &Type, visiting: &mut Vec<TypeVarId>) -> bool {
    match ty {
        Type::Error => true,
        Type::Array(inner) => is_error_ty_with(model, inner, visiting),
        Type::Class(c) => c.args.iter().any(|a| is_error_ty_with(model, a, visiting)),
        Type::TypeVar(id) => {
            if visiting.contains(id) {
                return false;
            }
            match model
                .type_var_info(*id)
                .and_then(|info| info.bounds().next())
            {
                Some(bound) => {
                    visiting.push(*id);
                    let found = is_error_ty_with(model, bound, visiting);
                    visiting.pop();
                    found
                }
                None => false,
            }
        }
        Type::Wildcard(w) => match &**w {
            Wildcard::Extends(bound) | Wildcard::Super(bound) => {
                is_error_ty_with(model, bound, visiting)
            }
            Wildcard::Unbounded => false,
        },
        Type::Captured(c) => is_error_ty_with(model, c.upper(), visiting),
        Type::Intersection(c) => c
            .components
            .iter()
            .any(|a| is_error_ty_with(model, a, visiting)),
        _ => false,
    }
}

fn peel_arrays(ty: &Type) -> &Type {
    let mut current = ty;
    while let Type::Array(inner) = current {
        current = inner;
    }
    current
}

fn bound_chain<'a>(name: &str, bounds: &'a FxHashMap<String, String>) -> Option<&'a str> {
    let mut seen: FxHashSet<String> = FxHashSet::default();
    let mut current = name.to_string();
    loop {
        if !seen.insert(current.clone()) {
            return None;
        }
        let bound = bounds.get(&current)?;
        let head = bound.trim();
        let head = head.split(['&', '|', '<', '[', ' ']).next().unwrap_or(head);
        if bounds.contains_key(head) && head != current {
            current = head.to_string();
            continue;
        }
        return Some(bound.as_str());
    }
}

fn needs_patch(
    model: &Model,
    imports: &Imports,
    package: &str,
    ty: &Type,
    bounds: &FxHashMap<String, String>,
) -> bool {
    if is_error_ty(model, ty) {
        return true;
    }
    let Type::TypeVar(id) = peel_arrays(ty) else {
        return false;
    };
    let Some(info) = model.type_var_info(*id) else {
        return false;
    };
    let Some(bound_text) = bound_chain(info.name.as_str(), bounds) else {
        return false;
    };
    let Some(raw) = base_type_text(bound_text, imports) else {
        return false;
    };
    let Some((_, internal)) = raw.split_once('|') else {
        return false;
    };
    if matches!(
        internal,
        "boolean" | "byte" | "char" | "short" | "int" | "long" | "float" | "double" | "void"
    ) {
        return false;
    }
    if let Some(head) = bound_head_segments(bound_text)
        && !matches!(
            head.segments[0].as_str(),
            "boolean" | "byte" | "char" | "short" | "int" | "long" | "float" | "double" | "void"
        )
    {
        if head.dims > 0 {
            return true;
        }
        if head.segments.len() == 1 && imports.single.contains_key(&head.segments[0]) {
            let Some(class) = simple_bound_class(model, imports, package, &head.segments[0]) else {
                return true;
            };
            if head.parameterized {
                let args = head.arg_counts.last().copied().flatten().unwrap_or(0);
                let params = model
                    .complete(class)
                    .map(|i| i.type_params.len())
                    .unwrap_or(0);
                if args != params {
                    return true;
                }
            }
        }
        if head.segments.len() >= 2
            && qualified_invisible_prefix(model, imports, package, &head.segments).is_some()
        {
            return true;
        }
        if head.parameterized
            && head.segments.len() >= 2
            && resolved_qualified_internal(model, imports, package, bound_text).is_none()
            && bound_candidate_groups(&head.segments, imports, package)
                .iter()
                .any(|group| {
                    name_combinations(group).into_iter().any(|candidate| {
                        model.find(&candidate).is_some()
                            && visible_from_package(model, &candidate, package)
                    })
                })
        {
            return true;
        }
    }
    model.find(internal).is_none()
        && (package.is_empty() || model.find(&format!("{package}/{internal}")).is_none())
        && model.find(&format!("java/lang/{internal}")).is_none()
}

fn simple_bound_class(
    model: &Model,
    imports: &Imports,
    package: &str,
    name: &str,
) -> Option<merapi_model::ClassId> {
    if let Some(imported) = imports.single.get(name) {
        let parts: Vec<String> = imported
            .split('/')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        for candidate in name_combinations(&parts) {
            if let Some(class) = model.find(&candidate) {
                let canonical = model.class_name(class);
                if visible_from_package(model, canonical.as_str(), package) {
                    return Some(class);
                }
                return None;
            }
        }
    }
    let mut candidates = Vec::new();
    if package.is_empty() {
        candidates.push(name.to_string());
    } else {
        candidates.push(format!("{package}/{name}"));
    }
    candidates.push(format!("java/lang/{name}"));
    for pkg in &imports.wildcard {
        candidates.push(format!("{pkg}/{name}"));
    }
    for candidate in candidates {
        if let Some(class) = model.find(&candidate) {
            return Some(class);
        }
    }
    None
}
struct BoundHead {
    segments: Vec<String>,
    parameterized: bool,
    arg_counts: Vec<Option<usize>>,
    dims: usize,
}

fn bound_head_segments(text: &str) -> Option<BoundHead> {
    let chars: Vec<char> = text.chars().collect();
    let mut cleaned = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '@' {
            i += 1;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '.' || chars[i] == '_')
            {
                i += 1;
            }
            let mut probe = i;
            while probe < chars.len() && chars[probe].is_whitespace() {
                probe += 1;
            }
            if probe < chars.len() && chars[probe] == '(' {
                let mut depth = 0;
                i = probe;
                while i < chars.len() {
                    if chars[i] == '(' {
                        depth += 1;
                    } else if chars[i] == ')' {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    i += 1;
                }
            }
            continue;
        }
        cleaned.push(chars[i]);
        i += 1;
    }
    let mut depth: usize = 0;
    let mut end = cleaned.len();
    for (index, ch) in cleaned.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            '&' | '|' if depth == 0 => {
                end = index;
                break;
            }
            _ => {}
        }
    }
    let mut head = cleaned[..end].trim().to_string();
    let mut head_dims = 0usize;
    loop {
        let trimmed = head.trim_end();
        if !trimmed.ends_with(']') {
            break;
        }
        let mut depth = 0;
        let mut open = None;
        for (index, ch) in trimmed.char_indices().rev() {
            match ch {
                ']' => depth += 1,
                '[' => {
                    depth -= 1;
                    if depth == 0 {
                        open = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(open) = open else {
            break;
        };
        head_dims += 1;
        head = trimmed[..open].trim_end().to_string();
    }
    let chars: Vec<char> = head.chars().collect();
    let mut segments = Vec::new();
    let mut arg_counts: Vec<Option<usize>> = Vec::new();
    let mut current = String::new();
    let mut current_args: Option<usize> = None;
    let mut arg_has_content = false;
    let mut parameterized = false;
    let mut angle: usize = 0;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '<' => {
                parameterized = true;
                if angle == 0 {
                    current_args = Some(1);
                    arg_has_content = false;
                }
                angle += 1;
            }
            '>' => {
                angle = angle.saturating_sub(1);
                if angle == 0 && !arg_has_content {
                    current_args = Some(0);
                }
            }
            ',' if angle == 1 => {
                if let Some(count) = current_args.as_mut() {
                    *count += 1;
                }
            }
            '.' if angle == 0 => {
                if current.is_empty() {
                    return None;
                }
                segments.push(std::mem::take(&mut current));
                arg_counts.push(current_args.take());
            }
            '[' if angle == 0 => break,
            c if angle == 0 && (c.is_alphanumeric() || c == '_' || c == '$') => current.push(c),
            c if angle >= 1 && !c.is_whitespace() => arg_has_content = true,
            _ => {}
        }
        i += 1;
    }
    if current.is_empty() {
        return None;
    }
    segments.push(current);
    arg_counts.push(current_args);
    Some(BoundHead {
        segments,
        parameterized,
        arg_counts,
        dims: head_dims,
    })
}

fn model_bound_internal(model: &Model, id: TypeVarId) -> Option<String> {
    let mut visiting: Vec<TypeVarId> = Vec::new();
    let mut current = id;
    loop {
        if visiting.contains(&current) {
            return None;
        }
        visiting.push(current);
        let info = model.type_var_info(current)?;
        let bound = info.bounds().next()?;
        match bound {
            Type::TypeVar(next) => current = *next,
            Type::Class(ct) => {
                let name = model.class_name(ct.class);
                if name.as_str() == "java/lang/Object" {
                    return None;
                }
                return Some(name.as_str().to_string());
            }
            Type::Intersection(c) => {
                let first = c.explicit_components().first()?;
                match first {
                    Type::TypeVar(next) => current = *next,
                    Type::Class(ct) => {
                        let name = model.class_name(ct.class);
                        if name.as_str() == "java/lang/Object" {
                            return None;
                        }
                        return Some(name.as_str().to_string());
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
}

fn name_combinations(parts: &[String]) -> Vec<String> {
    if parts.is_empty() {
        return Vec::new();
    }
    if parts.len() > 7 {
        return vec![parts.join("/")];
    }
    let mut out = vec![parts[0].clone()];
    for part in &parts[1..] {
        let mut next = Vec::with_capacity(out.len() * 2);
        for prefix in &out {
            next.push(format!("{prefix}/{part}"));
            next.push(format!("{prefix}${part}"));
        }
        out = next;
    }
    out
}

fn visible_from_package(model: &Model, candidate: &str, package: &str) -> bool {
    let candidate_package = candidate
        .rsplit_once('/')
        .map(|(parent, _)| parent)
        .unwrap_or("");
    if candidate_package == package {
        return true;
    }
    let mut end = candidate.len();
    while end > 0 {
        let prefix = &candidate[..end];
        if let Some(class) = model.find(prefix)
            && let Ok(info) = model.complete(class)
            && !info.flags.contains(Flags::PUBLIC)
        {
            return false;
        }
        match candidate[..end].rfind(['/', '$']) {
            Some(pos) => end = pos,
            None => break,
        }
    }
    true
}

fn bound_candidate_groups(
    segments: &[String],
    imports: &Imports,
    package: &str,
) -> Vec<Vec<String>> {
    let mut groups: Vec<Vec<String>> = vec![segments.to_vec()];
    if !package.is_empty() {
        let mut group = vec![package.to_string()];
        group.extend(segments.iter().cloned());
        groups.push(group);
    }
    let mut lang = vec!["java/lang".to_string()];
    lang.extend(segments.iter().cloned());
    groups.push(lang);
    if let Some(imported) = imports.single.get(&segments[0]) {
        let mut group = vec![imported.clone()];
        group.extend(segments[1..].iter().cloned());
        groups.push(group);
    }
    groups
}

fn qualified_invisible_prefix(
    model: &Model,
    imports: &Imports,
    package: &str,
    segments: &[String],
) -> Option<String> {
    for group in bound_candidate_groups(segments, imports, package) {
        for cut in 1..=group.len() {
            for candidate in name_combinations(&group[..cut]) {
                if model.find(&candidate).is_some()
                    && !visible_from_package(model, &candidate, package)
                {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn qualified_visible_prefix(
    model: &Model,
    imports: &Imports,
    package: &str,
    segments: &[String],
) -> bool {
    for group in bound_candidate_groups(segments, imports, package) {
        for cut in 1..group.len() {
            for candidate in name_combinations(&group[..cut]) {
                if model.find(&candidate).is_some()
                    && visible_from_package(model, &candidate, package)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn resolved_qualified_internal(
    model: &Model,
    imports: &Imports,
    package: &str,
    text: &str,
) -> Option<String> {
    let head = bound_head_segments(text)?;
    if head.segments.len() < 2 {
        return None;
    }
    let groups = bound_candidate_groups(&head.segments, imports, package);
    for group in &groups {
        for candidate in name_combinations(group) {
            let Some(class) = model.find(&candidate) else {
                continue;
            };
            if !visible_from_package(model, &candidate, package) {
                continue;
            }
            if let Some(Some(count)) = head.arg_counts.last() {
                if *count == 0 {
                    return None;
                }
                if let Ok(info) = model.complete(class) {
                    let params = info.type_params.len();
                    if params == 0 || params != *count {
                        return None;
                    }
                }
            }
            return Some(candidate);
        }
    }
    None
}

fn strip_type_annotations(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '@' {
            i += 1;
            while i < chars.len()
                && (chars[i].is_alphanumeric()
                    || chars[i] == '.'
                    || chars[i] == '_'
                    || chars[i] == '$')
            {
                i += 1;
            }
            let mut probe = i;
            while probe < chars.len() && chars[probe].is_whitespace() {
                probe += 1;
            }
            if probe < chars.len() && chars[probe] == '(' {
                i = probe;
                let mut depth = 0;
                while i < chars.len() {
                    if chars[i] == '(' {
                        depth += 1;
                    } else if chars[i] == ')' {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    i += 1;
                }
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn cut_bound_intersection(text: &str) -> &str {
    let mut depth = 0usize;
    for (i, ch) in text.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            '&' | '|' if depth == 0 => return &text[..i],
            _ => {}
        }
    }
    text
}

fn split_type_segments(text: &str) -> Option<Vec<(String, Option<Vec<String>>)>> {
    let chars: Vec<char> = text.chars().collect();
    let mut segments = Vec::new();
    let mut i = 0usize;
    loop {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '$')
        {
            i += 1;
        }
        if i == start {
            return None;
        }
        let name: String = chars[start..i].iter().collect();
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut args = None;
        if i < chars.len() && chars[i] == '<' {
            let mut depth = 0usize;
            let args_start = i + 1;
            let mut end = None;
            while i < chars.len() {
                match chars[i] {
                    '<' => depth += 1,
                    '>' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            end = Some(i);
                            i += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            let end = end?;
            let inner: Vec<char> = chars[args_start..end].to_vec();
            let mut parts = Vec::new();
            if !inner.iter().all(|c| c.is_whitespace()) {
                let mut depth = 0usize;
                let mut part_start = 0usize;
                for (j, ch) in inner.iter().enumerate() {
                    match ch {
                        '<' => depth += 1,
                        '>' => depth = depth.saturating_sub(1),
                        ',' if depth == 0 => {
                            parts.push(
                                inner[part_start..j]
                                    .iter()
                                    .collect::<String>()
                                    .trim()
                                    .to_string(),
                            );
                            part_start = j + 1;
                        }
                        _ => {}
                    }
                }
                parts.push(
                    inner[part_start..]
                        .iter()
                        .collect::<String>()
                        .trim()
                        .to_string(),
                );
            }
            args = Some(parts);
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
        }
        segments.push((name, args));
        if i >= chars.len() {
            break;
        }
        if chars[i] == '.' {
            i += 1;
            continue;
        }
        return None;
    }
    Some(segments)
}

fn bound_type_valid(
    model: &Model,
    imports: &Imports,
    package: &str,
    bounds: &FxHashMap<String, String>,
    text: &str,
    allow_primitive: bool,
) -> bool {
    let cleaned = strip_type_annotations(text);
    let t = cleaned.trim();
    if t.is_empty() {
        return false;
    }
    if let Some(inner) = t.strip_suffix("[]").or_else(|| t.strip_suffix("...")) {
        return bound_type_valid(model, imports, package, bounds, inner.trim_end(), true);
    }
    if matches!(
        t,
        "boolean" | "byte" | "char" | "short" | "int" | "long" | "float" | "double" | "void"
    ) {
        return allow_primitive;
    }
    if let Some(rest) = t.strip_prefix('?') {
        let rest = rest.trim();
        if rest.is_empty() {
            return true;
        }
        let rest = rest
            .strip_prefix("extends ")
            .or_else(|| rest.strip_prefix("super "));
        return match rest {
            Some(bound) => bound_type_valid(model, imports, package, bounds, bound, false),
            None => false,
        };
    }
    let t = cut_bound_intersection(t).trim();
    let Some(segments) = split_type_segments(t) else {
        return true;
    };
    if segments.is_empty() {
        return false;
    }
    let args_valid = |segments: &[(String, Option<Vec<String>>)]| -> bool {
        segments.iter().all(|(_, args)| match args {
            Some(list) => list
                .iter()
                .all(|a| bound_type_valid(model, imports, package, bounds, a, false)),
            None => true,
        })
    };
    if segments.len() == 1 {
        let (name, args) = &segments[0];
        if bounds.contains_key(name.as_str()) {
            return args.is_none();
        }
        if let Some(class) = simple_bound_class(model, imports, package, name) {
            return match args {
                None => true,
                Some(list) => {
                    if list.is_empty() {
                        return false;
                    }
                    let params = model
                        .complete(class)
                        .map(|i| i.type_params.len())
                        .unwrap_or(0);
                    if params == 0 || params != list.len() {
                        return false;
                    }
                    list.iter()
                        .all(|a| bound_type_valid(model, imports, package, bounds, a, false))
                }
            };
        }
        return match args {
            Some(list) if !list.is_empty() => list
                .iter()
                .all(|a| bound_type_valid(model, imports, package, bounds, a, false)),
            _ => true,
        };
    }
    let names: Vec<String> = segments.iter().map(|(n, _)| n.clone()).collect();
    if resolved_qualified_internal(model, imports, package, t).is_some() {
        return args_valid(&segments);
    }
    if qualified_invisible_prefix(model, imports, package, &names).is_some() {
        return args_valid(&segments);
    }
    if segments.iter().any(|(_, args)| args.is_some()) {
        return false;
    }
    !qualified_visible_prefix(model, imports, package, &names)
}

fn bound_ecj_null(
    model: &Model,
    imports: &Imports,
    package: &str,
    bounds: &FxHashMap<String, String>,
    text: &str,
) -> bool {
    !bound_type_valid(model, imports, package, bounds, text, false)
}

fn slot_erasure(
    model: &Model,
    imports: &Imports,
    package: &str,
    ty: &Type,
    text: &str,
    extra_dims: usize,
    bounds: &FxHashMap<String, String>,
) -> Option<String> {
    if let Type::TypeVar(id) = peel_arrays(ty)
        && let Some(info) = model.type_var_info(*id)
        && let Some(bound_text) = bound_chain(info.name.as_str(), bounds)
    {
        let base = base_type_text(text, imports)?;
        let (dims, _) = base.split_once('|')?;
        let prefix = "[".repeat(dims.len() + extra_dims);
        if let Some(BoundHead {
            segments,
            parameterized,
            arg_counts,
            dims: bound_dims,
        }) = bound_head_segments(bound_text)
            && !matches!(
                segments[0].as_str(),
                "boolean"
                    | "byte"
                    | "char"
                    | "short"
                    | "int"
                    | "long"
                    | "float"
                    | "double"
                    | "void"
            )
        {
            if bound_dims > 0 {
                return Some(format!("{prefix}Ljava/lang/Object;"));
            }
            if segments.len() == 1
                && imports.single.contains_key(&segments[0])
                && simple_bound_class(model, imports, package, &segments[0]).is_none()
            {
                return Some(format!("{prefix}L{};", segments[0]));
            }
            if let Some(internal) = model_bound_internal(model, *id) {
                return Some(format!("{prefix}L{internal};"));
            }
            if bound_ecj_null(model, imports, package, bounds, bound_text) {
                return Some(format!("{prefix}Ljava/lang/Object;"));
            }
            if segments.len() == 1 {
                return Some(
                    match simple_bound_class(model, imports, package, &segments[0]) {
                        Some(class) => {
                            if parameterized {
                                let count = arg_counts.last().copied().flatten();
                                if count == Some(0) {
                                    return Some(format!("{prefix}Ljava/lang/Object;"));
                                }
                                let args = count.unwrap_or(0);
                                let params = model
                                    .complete(class)
                                    .map(|i| i.type_params.len())
                                    .unwrap_or(0);
                                if args != params {
                                    return Some(format!("{prefix}Ljava/lang/Object;"));
                                }
                            }
                            let internal = model.class_name(class);
                            format!("{prefix}L{internal};")
                        }
                        None => format!("{prefix}L{};", segments[0]),
                    },
                );
            }
            if parameterized {
                if let Some(internal) =
                    resolved_qualified_internal(model, imports, package, bound_text)
                {
                    return Some(format!("{prefix}L{internal};"));
                }
                return Some(format!("{prefix}Ljava/lang/Object;"));
            }
            if let Some(internal) = resolved_qualified_internal(model, imports, package, bound_text)
            {
                return Some(format!("{prefix}L{internal};"));
            }
            if let Some(internal) = qualified_invisible_prefix(model, imports, package, &segments) {
                return Some(format!("{prefix}L{internal};"));
            }
            if qualified_visible_prefix(model, imports, package, &segments) {
                return Some(format!("{prefix}Ljava/lang/Object;"));
            }
        }
        let bound_erasure = syntax_erasure(imports, bound_text, 0)?;
        let inner = bound_erasure.trim_start_matches('[');
        return Some(format!("{prefix}{inner}"));
    }
    syntax_erasure(imports, text, extra_dims)
}

fn split_descriptor(descriptor: &str) -> Option<(Vec<String>, String)> {
    let inner = descriptor.strip_prefix('(')?;
    let close = inner.find(')')?;
    let params_text = &inner[..close];
    let ret = inner[close + 1..].to_string();
    let mut params = Vec::new();
    let chars: Vec<char> = params_text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        while i < chars.len() && chars[i] == '[' {
            i += 1;
        }
        if i >= chars.len() {
            return None;
        }
        match chars[i] {
            'L' => {
                while i < chars.len() && chars[i] != ';' {
                    i += 1;
                }
                if i >= chars.len() {
                    return None;
                }
                i += 1;
            }
            'T' => {
                while i < chars.len() && chars[i] != ';' {
                    i += 1;
                }
                if i >= chars.len() {
                    return None;
                }
                i += 1;
            }
            c if "BCDFIJSZV".contains(c) => i += 1,
            _ => return None,
        }
        params.push(chars[start..i].iter().collect());
    }
    Some((params, ret))
}

fn join_descriptor(params: &[String], ret: &str) -> String {
    format!("({}){ret}", params.concat())
}

fn field_syntax(decl: &SyntaxNode) -> FxHashMap<TextSize, (String, usize, bool)> {
    let mut out = FxHashMap::default();
    for node in decl.descendants() {
        let direct = node
            .ancestors()
            .skip(1)
            .take_while(|anc| anc != decl)
            .all(|anc| !class_kind(anc.kind()));
        if !direct {
            continue;
        }
        match node.kind() {
            FIELD_DECL => {
                let Some(field) = ast::FieldDecl::cast(node.clone()) else {
                    continue;
                };
                let Some(ty) = field.ty() else {
                    let error_child = field
                        .syntax()
                        .children()
                        .find(|c| c.kind() == ERROR && c.text().to_string().contains("<>"));
                    if let Some(error_child) = error_child {
                        let text = error_child.text().to_string();
                        for declarator in field.declarators() {
                            if let Some(name) = declarator.name() {
                                out.insert(
                                    name.text_range().start(),
                                    (text.clone(), declarator.dims(), true),
                                );
                            }
                        }
                    }
                    continue;
                };
                let text = ty.syntax().text().to_string();
                let diamond = bound_has_diamond(&ty);
                for declarator in field.declarators() {
                    if let Some(name) = declarator.name() {
                        out.insert(
                            name.text_range().start(),
                            (text.clone(), declarator.dims(), diamond),
                        );
                    }
                }
            }
            RECORD_COMPONENT => {
                let Some(component) = ast::RecordComponent::cast(node.clone()) else {
                    continue;
                };
                if let (Some(ty), Some(name)) = (component.ty(), component.name()) {
                    let diamond = bound_has_diamond(&ty);
                    out.insert(
                        name.text_range().start(),
                        (ty.syntax().text().to_string(), 0, diamond),
                    );
                }
            }
            _ => {}
        }
    }
    out
}

fn qualified_member_missing(model: &Model, imports: &Imports, package: &str, text: &str) -> bool {
    let Some(raw) = base_type_text(text, imports) else {
        return false;
    };
    let Some((_, internal)) = raw.split_once('|') else {
        return false;
    };
    if !internal.contains('/') {
        return false;
    }
    let mut candidates = vec![internal.to_string()];
    if !package.is_empty() {
        candidates.push(format!("{package}/{internal}"));
    }
    let member_exists = |candidate: &str| {
        let parts: Vec<&str> = candidate.split('/').collect();
        (1..parts.len()).any(|cut| {
            let mut name = parts[..cut].join("/");
            name.push('/');
            name.push_str(&parts[cut..].join("$"));
            model.find(&name).is_some()
        })
    };
    if candidates
        .iter()
        .any(|c| model.find(c).is_some() || member_exists(c))
    {
        return false;
    }
    for candidate in &candidates {
        let parts: Vec<&str> = candidate.split('/').collect();
        for cut in 1..parts.len() {
            if model.find(&parts[..cut].join("/")).is_some() {
                return true;
            }
        }
    }
    false
}

fn rebuild_throws(
    model: &Model,
    syms: &Symtab,
    imports: &Imports,
    package: &str,
    texts: &[String],
) -> Vec<Type> {
    let mut out = Vec::new();
    for text in texts {
        let Some(raw) = base_type_text(text, imports) else {
            continue;
        };
        let Some((dims, internal)) = raw.split_once('|') else {
            continue;
        };
        if !dims.is_empty() {
            continue;
        }
        let mut found = model.find(internal);
        if found.is_none() && !package.is_empty() {
            found = model.find(&format!("{package}/{internal}"));
        }
        if found.is_none() {
            found = model.find(&format!("java/lang/{internal}"));
        }
        match found {
            Some(class) => {
                if model.is_subclass(class, syms.throwable).unwrap_or(false)
                    && !out.contains(&Type::class(class))
                {
                    out.push(Type::class(class));
                }
            }
            None => {
                let phantom = model.enter_class(ModuleId::UNNAMED, internal);
                let ty = Type::class(phantom);
                if !out.contains(&ty) {
                    out.push(ty);
                }
            }
        }
    }
    out
}

fn patch_method_descriptor(
    model: &Model,
    imports: &Imports,
    package: &str,
    m: &mut MethodUnit,
    ms: &MethodSyntax,
    class_bounds: &FxHashMap<String, String>,
) {
    let Some((mut params, mut ret)) = split_descriptor(m.descriptor.as_str()) else {
        return;
    };
    let mut bounds = class_bounds.clone();
    bounds.extend(ms.bounds.iter().map(|(k, v)| (k.clone(), v.clone())));
    if ms.params.len() == params.len() {
        let slot_tys: Vec<Option<Type>> = m
            .params
            .iter()
            .map(|p| m.locals.get(p.index()).map(|l| l.ty.clone()))
            .collect();
        if slot_tys.len() == params.len() {
            for (i, text) in ms.params.iter().enumerate() {
                let Some(ty) = &slot_tys[i] else {
                    continue;
                };
                if text.is_empty() && matches!(ty, &Type::Error) {
                    params.truncate(i);
                    break;
                }
                if needs_patch(model, imports, package, ty, &bounds)
                    && let Some(seg) = slot_erasure(model, imports, package, ty, text, 0, &bounds)
                {
                    params[i] = seg;
                }
            }
        }
    }
    if let Some(ret_text) = &ms.ret
        && needs_patch(model, imports, package, &m.ret, &bounds)
    {
        let ret_ty = m.ret.clone();
        if let Some(seg) = slot_erasure(model, imports, package, &ret_ty, ret_text, 0, &bounds) {
            ret = seg;
        }
    }
    m.descriptor = Symbol::intern(&join_descriptor(&params, &ret));
}

fn problem_string(messages: &[String]) -> String {
    let mut out = if messages.len() > 1 {
        String::from("Unresolved compilation problems: \n")
    } else {
        String::from("Unresolved compilation problem: \n")
    };
    for message in messages {
        out.push('\t');
        out.push_str(message);
        out.push('\n');
    }
    out
}

fn problem_body(syms: &Symtab, message: String, pos: TextSize) -> Block {
    let error = syms.error;
    let ctor = MemberRef {
        owner: error,
        name: merapi_span::Symbol::intern("<init>"),
        descriptor: merapi_span::Symbol::intern("(Ljava/lang/String;)V"),
        owner_is_interface: false,
    };
    let arg = Expr::constant(Const::string(&message), syms.string_type(), pos);
    let new = Expr::new(
        ExprKind::New {
            class: error,
            ctor,
            args: vec![arg],
            thrown: Box::new([]),
            param_types: Box::new([syms.string_type()]),
            refs: Vec::new(),
        },
        merapi_model::Type::class(error),
        pos,
    );
    Block {
        stmts: vec![Stmt {
            kind: StmtKind::Throw(new),
            pos,
        }],
        end: pos,
    }
}

fn clear_problem_flags(flags: &mut Flags) {
    *flags = Flags(flags.0 & !Flags::ABSTRACT.0 & !Flags::NATIVE.0 & !Flags::STRICT.0);
}

fn is_ctor(m: &MethodUnit) -> bool {
    matches!(m.kind, MethodKind::Constructor { .. })
}

fn is_implicit_ctor(m: &MethodUnit) -> bool {
    matches!(m.kind, MethodKind::Constructor { implicit: true, .. })
}

fn unresolved_parameterized(root: &SyntaxNode, problems: &[&Problem]) -> FxHashSet<TextRange> {
    let mut out = FxHashSet::default();
    for problem in problems.iter().filter(|p| {
        p.key == messages::CANT_RESOLVE_TYPE || p.key == messages::CANT_RESOLVE_TYPE_NO_LOCATION
    }) {
        let Some(token) = root.token_at_offset(problem.range.start()).right_biased() else {
            continue;
        };
        let segments = token
            .parent_ancestors()
            .take_while(|n| matches!(n.kind(), CLASS_TYPE | NAME_EXPR));
        let types: Vec<ast::ClassType> = segments.filter_map(ast::ClassType::cast).collect();
        if let Some(outer) = types.last()
            && outer.qualified_name().contains('.')
            && types.iter().any(|t| t.type_arguments().is_some())
        {
            out.insert(outer.syntax().text_range());
        }
    }
    out
}

struct FileInfo {
    messages: Vec<String>,
    ranges: Vec<TextRange>,
    type_ranges: FxHashSet<TextRange>,
    method_ranges: FxHashSet<TextRange>,
    file_tagged: bool,
    ctor_implicit: FxHashSet<TextRange>,
    ctor_single: FxHashSet<TextRange>,
    arity: Vec<TextRange>,
    unresolved: FxHashSet<TextRange>,
    package_collides: bool,
}

impl FileInfo {
    fn arity_within(&self, range: TextRange) -> bool {
        self.arity.iter().any(|r| range.contains_range(*r))
    }

    fn unresolved_field(&self, decl: &SyntaxNode, name: TextSize) -> bool {
        !self.unresolved.is_empty()
            && decl
                .token_at_offset(name)
                .right_biased()
                .and_then(|t| t.parent_ancestors().find(|n| n.kind() == FIELD_DECL))
                .and_then(|n| ast::FieldDecl::cast(n)?.ty())
                .is_some_and(|t| self.unresolved_within(t.syntax().text_range()))
    }

    fn unresolved_within(&self, range: TextRange) -> bool {
        self.unresolved.iter().any(|r| range.contains_range(*r))
    }

    fn in_range(&self, range: TextRange) -> Vec<String> {
        let start = u32::from(range.start());
        let end = u32::from(range.end());
        self.ranges
            .iter()
            .zip(&self.messages)
            .filter(|(r, _)| u32::from(r.start()) >= start && u32::from(r.end()) <= end)
            .map(|(_, m)| m.clone())
            .collect()
    }

    fn first_pos(&self, range: Option<TextRange>, fallback: TextSize) -> TextSize {
        let found = match range {
            Some(range) => self
                .ranges
                .iter()
                .find(|r| {
                    u32::from(r.start()) >= u32::from(range.start())
                        && u32::from(r.end()) <= u32::from(range.end())
                })
                .map(|r| r.start()),
            None => self.ranges.first().map(|r| r.start()),
        };
        found.unwrap_or(fallback)
    }
}

pub fn stub_units(
    sources: &Sources,
    model: &Model,
    units: &mut Vec<ClassUnit>,
    problems: &[Problem],
    fatal_optional: bool,
) {
    let mut by_file: FxHashMap<FileId, Vec<&Problem>> = FxHashMap::default();
    for problem in problems {
        by_file.entry(problem.file).or_default().push(problem);
    }
    let mut infos: FxHashMap<FileId, FileInfo> = FxHashMap::default();
    for (file, mut list) in by_file {
        list.sort_by_key(|p| (u32::from(p.range.start()), p.seq));
        let Some(data) = sources.files.iter().find(|f| f.file == file) else {
            continue;
        };
        let root = SyntaxNode::new_root(data.green.clone());
        let mut info = FileInfo {
            messages: list.iter().map(|p| p.message.clone()).collect(),
            ranges: list.iter().map(|p| p.range).collect(),
            type_ranges: FxHashSet::default(),
            method_ranges: FxHashSet::default(),
            file_tagged: false,
            ctor_implicit: FxHashSet::default(),
            ctor_single: FxHashSet::default(),
            arity: list
                .iter()
                .filter(|p| {
                    p.key == messages::WRONG_NUMBER_TYPE_ARGS
                        || p.key == messages::TYPE_DOESNT_TAKE_PARAMS
                })
                .map(|p| p.range)
                .collect(),
            unresolved: unresolved_parameterized(&root, &list),
            package_collides: list
                .iter()
                .any(|p| p.key == messages::PKG_CLASHES_WITH_CLASS_OF_SAME_NAME),
        };
        for problem in &list {
            if !problem.mandatory && !fatal_optional {
                continue;
            }
            if untagged_import(&root, problem) {
                info.file_tagged |= fatal_optional;
                continue;
            }
            match context(&root, problem) {
                Ctx::File => info.file_tagged = true,
                Ctx::Type(range) => {
                    info.type_ranges.insert(range);
                }
                Ctx::Method(range) => {
                    info.method_ranges.insert(range);
                }
                Ctx::Ctor {
                    class,
                    implicit_only,
                } => {
                    if implicit_only {
                        info.ctor_implicit.insert(class);
                    } else {
                        info.ctor_single.insert(class);
                    }
                }
                Ctx::None => {}
            }
        }
        infos.insert(file, info);
    }
    if infos.is_empty() {
        return;
    }
    let syms = &sources.syms;
    let mut tainted_memo: FxHashMap<usize, bool> = FxHashMap::default();
    let mut visiting: FxHashSet<usize> = FxHashSet::default();
    fn type_tainted(
        sources: &Sources,
        infos: &FxHashMap<FileId, FileInfo>,
        memo: &mut FxHashMap<usize, bool>,
        visiting: &mut FxHashSet<usize>,
        index: usize,
    ) -> bool {
        if let Some(v) = memo.get(&index) {
            return *v;
        }
        if !visiting.insert(index) {
            return false;
        }
        let class = &sources.classes()[index];
        let file = sources.files[class.file].file;
        let own = infos.get(&file).is_some_and(|info| {
            info.file_tagged
                || sources
                    .class_node(index)
                    .is_some_and(|n| info.type_ranges.contains(&n.text_range()))
        });
        let promoted = matches!(class.kind, NestKind::Member)
            && class
                .outer
                .is_some_and(|outer| type_tainted(sources, infos, memo, visiting, outer));
        let value = own || promoted;
        memo.insert(index, value);
        visiting.remove(&index);
        value
    }
    let mut dropped: FxHashSet<usize> = FxHashSet::default();
    let mut decisions: FxHashMap<usize, bool> = FxHashMap::default();
    for (ui, unit) in units.iter().enumerate() {
        if unit.module.is_some() {
            if infos.contains_key(&unit.file) {
                dropped.insert(ui);
            }
            continue;
        }
        let Some(index) = sources.class_index(unit.class) else {
            continue;
        };
        let class = &sources.classes()[index];
        let Some(decl) = sources.class_node(index) else {
            continue;
        };
        let info = infos.get(&unit.file);
        let Some(info) = info else {
            continue;
        };
        if unit.name.as_str().ends_with("/package-info") {
            continue;
        }
        if info.package_collides {
            dropped.insert(ui);
            continue;
        }
        let tainted = type_tainted(sources, &infos, &mut tainted_memo, &mut visiting, index);
        if matches!(class.kind, NestKind::Local | NestKind::Anonymous) {
            let enclosing_method = decl
                .ancestors()
                .skip(1)
                .find(|n| {
                    matches!(
                        n.kind(),
                        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
                    )
                })
                .map(|n| n.text_range());
            let method_bad = enclosing_method.is_some_and(|r| info.method_ranges.contains(&r));
            let type_bad = class.outer.is_some_and(|outer| {
                type_tainted(sources, &infos, &mut tainted_memo, &mut visiting, outer)
            }) || info.file_tagged;
            if method_bad || type_bad {
                dropped.insert(ui);
                continue;
            }
        }
        let mut effective = tainted;
        if !effective && class.is_interface {
            let nodes = method_nodes(&decl);
            let by_pos: FxHashMap<TextSize, TextRange> =
                nodes.iter().map(|n| (n.pos, n.range)).collect();
            effective = unit.methods.iter().any(|m| {
                m.flags.contains(Flags::ABSTRACT)
                    && by_pos
                        .get(&m.pos)
                        .is_some_and(|r| info.method_ranges.contains(r))
            });
        }
        decisions.insert(ui, effective);
    }
    let mut by_class: FxHashMap<merapi_model::ClassId, usize> = FxHashMap::default();
    for (ui, unit) in units.iter().enumerate() {
        by_class.entry(unit.class).or_insert(ui);
    }
    let mut seen_names: FxHashSet<merapi_span::Symbol> = FxHashSet::default();
    let mut out: Vec<ClassUnit> = Vec::with_capacity(units.len());
    for (ui, mut unit) in std::mem::take(units).into_iter().enumerate() {
        if dropped.contains(&ui) {
            continue;
        }
        let duplicate_name = !seen_names.insert(unit.name);
        if duplicate_name && infos.contains_key(&unit.file) {
            continue;
        }
        if unit.module.is_some() {
            out.push(unit);
            continue;
        }
        let Some(info) = infos.get(&unit.file) else {
            out.push(unit);
            continue;
        };
        let info_view = info;
        if unit.name.as_str().ends_with("/package-info") {
            unit.annotations.class.clear();
            unit.annotations.class_types.clear();
            unit.annotations.members.clear();
            out.push(unit);
            continue;
        }
        let Some(index) = sources.class_index(unit.class) else {
            let host = unit.nest.host.unwrap_or(unit.class);
            let host_tainted = by_class
                .get(&host)
                .and_then(|host_ui| decisions.get(host_ui))
                .copied()
                .unwrap_or(false);
            if host_tainted {
                continue;
            }
            out.push(unit);
            continue;
        };
        let Some(decl) = sources.class_node(index) else {
            out.push(unit);
            continue;
        };
        let final_abstract = Flags::FINAL.0 | Flags::ABSTRACT.0;
        if unit.flags.0 & final_abstract == final_abstract {
            unit.flags = Flags(unit.flags.0 & !final_abstract);
        }
        let is_iface = sources.classes()[index].is_interface;
        let is_enum = unit.flags.contains(Flags::ENUM);
        let type_tainted_unit = decisions.get(&ui).copied().unwrap_or(false);
        let nodes = method_nodes(&decl);
        let node_by_pos: FxHashMap<TextSize, usize> =
            nodes.iter().enumerate().map(|(i, n)| (n.pos, i)).collect();
        let matched_range = |pos: TextSize| node_by_pos.get(&pos).map(|&i| nodes[i].range);
        let file_data = &sources.files[sources.classes()[index].file];
        let root = SyntaxNode::new_root(file_data.green.clone());
        let imports = import_map(&root);
        let package = file_data.package.as_str().to_string();
        let class_bounds = decl
            .children()
            .find(|n| n.kind() == TYPE_PARAMETERS)
            .and_then(ast::TypeParameters::cast)
            .map(type_bounds)
            .unwrap_or_default();
        let fields_by_pos = field_syntax(&decl);
        let mut kept_fields: Vec<crate::ir::FieldUnit> = Vec::new();
        for mut f in std::mem::take(&mut unit.fields) {
            if let Some((text, dims, diamond)) = fields_by_pos.get(&f.pos) {
                if *diamond
                    || info.unresolved_field(&decl, f.pos)
                    || qualified_member_missing(model, &imports, &package, text)
                {
                    continue;
                }
                if needs_patch(model, &imports, &package, &f.ty, &class_bounds)
                    && let Some(seg) =
                        slot_erasure(model, &imports, &package, &f.ty, text, *dims, &class_bounds)
                {
                    f.descriptor = Symbol::intern(&seg);
                }
            }
            kept_fields.push(f);
        }
        unit.fields = kept_fields;
        for m in unit.methods.iter_mut() {
            let Some(&ni) = node_by_pos.get(&m.pos) else {
                continue;
            };
            let ms = &nodes[ni];
            patch_method_descriptor(model, &imports, &package, m, ms, &class_bounds);
        }
        let methods_before = unit.methods.len();
        unit.methods.retain(|m| {
            node_by_pos
                .get(&m.pos)
                .is_none_or(|&ni| !nodes[ni].diamond && !nodes[ni].unbound_signature(info))
        });
        let diamond_method_dropped = unit.methods.len() != methods_before;
        if type_tainted_unit {
            unit.initializers.clear();
            unit.uses_assert = false;
            unit.assertions = None;
            if is_enum {
                unit.fields.retain(|f| {
                    !(f.name.as_str() == "$VALUES" && f.flags.contains(Flags::SYNTHETIC))
                });
            }
            let mut kept: Vec<MethodUnit> = Vec::new();
            let iface_clinit = is_iface && (!nodes.is_empty() || !fields_by_pos.is_empty());
            if iface_clinit {
                kept.push(MethodUnit {
                    name: merapi_span::Symbol::intern("<clinit>"),
                    descriptor: merapi_span::Symbol::intern("()V"),
                    flags: Flags(Flags::STATIC.0),
                    kind: MethodKind::Method,
                    ret: merapi_model::Type::Void,
                    params: Vec::new(),
                    locals: Vec::new(),
                    body: Some(problem_body(
                        syms,
                        problem_string(&info_view.messages),
                        info_view.first_pos(None, unit.decl_pos),
                    )),
                    pos: unit.decl_pos,
                    header_end: unit.decl_pos,
                    body_pos: unit.decl_pos,
                    throws: Vec::new(),
                    signature: None,
                    frame: 0,
                    param_flags: Vec::new(),
                    param_names: Vec::new(),
                    param_annos: Vec::new(),
                });
            }
            let mut seen_pos: FxHashSet<TextSize> = FxHashSet::default();
            for mut m in std::mem::take(&mut unit.methods) {
                let matched = matched_range(m.pos);
                if matched.is_none() && !is_implicit_ctor(&m) {
                    continue;
                }
                if let Some(&ni) = node_by_pos.get(&m.pos) {
                    let texts = nodes[ni].kept_throws(info);
                    if !texts.is_empty() || matched.is_some() {
                        m.throws = rebuild_throws(model, syms, &imports, &package, &texts);
                        if m.throws.is_empty() && nodes[ni].has_throws {
                            m.throws.push(Type::Error);
                        }
                    }
                }
                if matched.is_some() && !seen_pos.insert(m.pos) {
                    continue;
                }
                if is_ctor(&m) {
                    if let MethodKind::Constructor { calls_this, .. } = &mut m.kind {
                        *calls_this = true;
                    }
                    clear_problem_flags(&mut m.flags);
                    let pos = info_view.first_pos(None, m.pos);
                    m.body = Some(problem_body(syms, problem_string(&info_view.messages), pos));
                    kept.push(m);
                } else if m.flags.contains(Flags::ABSTRACT) {
                    m.body = None;
                    kept.push(m);
                } else {
                    let msgs = if is_iface {
                        Vec::new()
                    } else {
                        match matched {
                            Some(range) => info_view.in_range(range),
                            None => Vec::new(),
                        }
                    };
                    clear_problem_flags(&mut m.flags);
                    let pos = info_view.first_pos(matched, m.pos);
                    m.body = Some(problem_body(syms, problem_string(&msgs), pos));
                    kept.push(m);
                }
            }
            if iface_clinit
                && diamond_method_dropped
                && kept.iter().skip(1).all(|m| m.body.is_none())
            {
                kept.remove(0);
            }
            unit.methods = kept;
        } else {
            let decl_range = decl.text_range();
            let ctor_count = unit.methods.iter().filter(|m| is_ctor(m)).count();
            let tag_implicit = info.ctor_implicit.contains(&decl_range);
            let tag_single = info.ctor_single.contains(&decl_range) && ctor_count == 1;
            for m in unit.methods.iter_mut() {
                let matched = matched_range(m.pos);
                let mut tainted = matched.is_some_and(|r| info.method_ranges.contains(&r));
                if is_ctor(m) && is_implicit_ctor(m) && tag_implicit {
                    tainted = true;
                }
                if is_ctor(m) && tag_single {
                    tainted = true;
                }
                if !tainted {
                    continue;
                }
                if let MethodKind::Constructor { calls_this, .. } = &mut m.kind {
                    *calls_this = true;
                }
                clear_problem_flags(&mut m.flags);
                if let Some(&ni) = node_by_pos.get(&m.pos) {
                    let texts = nodes[ni].kept_throws(info);
                    m.throws = rebuild_throws(model, syms, &imports, &package, &texts);
                    if m.throws.is_empty() && nodes[ni].has_throws {
                        m.throws.push(Type::Error);
                    }
                }
                if is_ctor(m) {
                    let pos = info_view.first_pos(None, m.pos);
                    m.body = Some(problem_body(syms, problem_string(&info_view.messages), pos));
                } else {
                    let msgs = match matched {
                        Some(range) => info_view.in_range(range),
                        None => Vec::new(),
                    };
                    let pos = info_view.first_pos(matched, m.pos);
                    m.body = Some(problem_body(syms, problem_string(&msgs), pos));
                }
            }
        }
        dedupe_methods(&mut unit.methods);
        out.push(unit);
    }
    *units = out;
}

fn dedupe_methods(methods: &mut Vec<MethodUnit>) {
    let mut seen: FxHashSet<(merapi_span::Symbol, merapi_span::Symbol)> = FxHashSet::default();
    methods.retain(|m| seen.insert((m.name, m.descriptor)));
}
