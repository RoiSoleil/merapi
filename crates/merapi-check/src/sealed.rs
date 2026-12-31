use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, Model, ModuleId, Type};
use merapi_span::{Span, TextRange};
use merapi_syntax::ast::{self, AstNode};

use crate::attr::ClassCx;
use crate::enter::{Lookup, NestKind, TypeScope, decl_modifiers, decl_name, node_span, token_span};
use crate::messages;

fn modifier_token_span(cx: &ClassCx<'_>, kind: merapi_syntax::SyntaxKind) -> Option<Span> {
    let decl = cx.sources.decl(cx.index)?;
    decl_modifiers(&decl)?
        .keywords()
        .find(|t| t.kind() == kind)
        .map(|t| token_span(cx.file, &t))
}

fn name_span(cx: &ClassCx<'_>, fallback: Span) -> Span {
    cx.sources
        .decl(cx.index)
        .and_then(|d| decl_name(&d))
        .map(|t| token_span(cx.file, &t))
        .unwrap_or(fallback)
}

fn sup_short(cx: &ClassCx<'_>, ty: &Type, sup: ClassId, sub_simple: &str) -> String {
    let short = crate::unused::Short(cx.model).short_type(ty);
    if short == sub_simple {
        crate::lints::qualified_name(cx.model, sup)
    } else {
        short
    }
}

fn qualified_permitted_name(t: &ast::Type) -> String {
    let Some(mut current) = crate::cycles::class_type(t) else {
        return String::new();
    };
    let mut segments = Vec::new();
    loop {
        let segment = crate::cycles::class_type_name(&current).unwrap_or_default();
        if segment.is_empty() {
            return String::new();
        }
        segments.push(segment);
        match current.qualifier() {
            Some(q) => current = q,
            None => break,
        }
    }
    segments.reverse();
    segments.join(".")
}

fn permits_dot_follows(decl: &ast::TypeDecl, clause: &ast::PermitsClause, t: &ast::Type) -> bool {
    let mut after = false;
    for element in clause.syntax().children_with_tokens() {
        match element {
            rowan::NodeOrToken::Node(node) if !after => {
                after = node.text_range() == t.syntax().text_range();
            }
            rowan::NodeOrToken::Node(_) => return true,
            rowan::NodeOrToken::Token(token) if after && !token.kind().is_trivia() => {
                return token.kind() == merapi_syntax::SyntaxKind::DOT;
            }
            rowan::NodeOrToken::Token(_) => {}
        }
    }
    if t.syntax().text_range().end() != clause.syntax().text_range().end() {
        return false;
    }
    let mut after_clause = false;
    for element in decl.syntax().children_with_tokens() {
        match element {
            rowan::NodeOrToken::Node(node) if !after_clause => {
                after_clause = node.text_range() == clause.syntax().text_range();
            }
            rowan::NodeOrToken::Node(node) => {
                for element in node.children_with_tokens() {
                    match element {
                        rowan::NodeOrToken::Node(_) => return true,
                        rowan::NodeOrToken::Token(token) if !token.kind().is_trivia() => {
                            return token.kind() == merapi_syntax::SyntaxKind::DOT;
                        }
                        rowan::NodeOrToken::Token(_) => {}
                    }
                }
                return false;
            }
            rowan::NodeOrToken::Token(token) if after_clause && !token.kind().is_trivia() => {
                return token.kind() == merapi_syntax::SyntaxKind::DOT;
            }
            rowan::NodeOrToken::Token(_) => {}
        }
    }
    false
}

fn permits_declarer_name(model: &Model, class: ClassId) -> String {
    let params = match model.complete(class) {
        Ok(info) if !info.type_params.is_empty() => {
            let names: Vec<String> = info
                .type_params
                .iter()
                .filter_map(|id| model.type_var_info(*id))
                .map(|info| info.name.to_string())
                .collect();
            if names.is_empty() {
                String::new()
            } else {
                format!("<{}>", names.join(", "))
            }
        }
        _ => String::new(),
    };
    let flat = model.class_name(class).as_str().replace('/', ".");
    if let Ok(merapi_model::Nesting::Member { outer }) = model.complete(class).map(|i| i.nesting) {
        let outer_flat = model.class_name(outer).as_str().replace('/', ".");
        if let Some(simple) = flat.strip_prefix(&format!("{outer_flat}$")) {
            return format!(
                "{}.{}{}",
                permits_declarer_name(model, outer),
                simple,
                params
            );
        }
    }
    format!("{flat}{params}")
}

fn permits_segments(t: &ast::Type) -> Option<(Vec<String>, Vec<TextRange>)> {
    let mut current = Some(crate::cycles::class_type(t)?);
    let mut segments = Vec::new();
    let mut ranges = Vec::new();
    while let Some(part) = current {
        let tok = part.name()?;
        segments.push(ast::token_name(&tok).to_string());
        ranges.push(tok.text_range());
        current = part.qualifier();
    }
    segments.reverse();
    ranges.reverse();
    Some((segments, ranges))
}

fn permits_typevar_diagnostic(
    cx: &ClassCx<'_>,
    model: &Model,
    scope: &TypeScope<'_>,
    index: usize,
    t: &ast::Type,
) -> Option<Diagnostic> {
    let (segments, ranges) = permits_segments(t)?;
    let first = &segments[0];
    let whole = node_span(cx.file, crate::attr::start(t.syntax()), t.syntax());
    let first_span = crate::enter::span(cx.file, ranges[0].start(), ranges[0].end());
    if matches!(
        scope.lookup_type_in_scope(first, t.syntax()),
        Lookup::TypeVar(_, true)
    ) {
        return Some(
            Diagnostic::error(messages::NON_STATIC_TYPE_VAR)
                .arg(first.clone())
                .at(first_span),
        );
    }
    let decl_node = cx.sources.decl(index)?.syntax().clone();
    match scope.ecj_permits_lookup(first, &decl_node, cx.class) {
        Lookup::TypeVar(var, _) if var.class != cx.class => {
            if segments.len() == 1 {
                let detail = if cx.info.is_interface() {
                    format!("interface {first} must extend sealed interface")
                } else {
                    format!("class {first} must extend sealed class")
                };
                let key = if cx.info.is_interface() {
                    messages::INVALID_PERMITS_CLAUSE_INTERFACE
                } else {
                    messages::INVALID_PERMITS_CLAUSE
                };
                Some(
                    Diagnostic::error(key)
                        .arg(detail)
                        .arg(first.clone())
                        .arg(permits_declarer_name(model, cx.class))
                        .at(whole),
                )
            } else {
                match scope.ecj_type_var_path_permits(&segments, &ranges, t.syntax()) {
                    crate::enter::EcjTypeVarPath::Unbounded(name) => Some(
                        Diagnostic::error(messages::ILLEGAL_ACCESS_FROM_TYPE_VARIABLE)
                            .arg(name)
                            .at(whole),
                    ),
                    crate::enter::EcjTypeVarPath::Missing { shown, end } => Some(
                        Diagnostic::error(messages::CANT_RESOLVE_TYPE_NO_LOCATION)
                            .arg(shown)
                            .at(crate::enter::span(
                                cx.file,
                                crate::attr::start(t.syntax()),
                                end,
                            )),
                    ),
                    crate::enter::EcjTypeVarPath::Ambiguous { shown, end } => {
                        Some(Diagnostic::error(messages::AMBIGUOUS_TYPE).arg(shown).at(
                            crate::enter::span(cx.file, crate::attr::start(t.syntax()), end),
                        ))
                    }
                    crate::enter::EcjTypeVarPath::NotVisible { shown, end, .. } => Some(
                        Diagnostic::error(messages::ECJ_TYPE_NOT_VISIBLE)
                            .arg(shown)
                            .at(crate::enter::span(
                                cx.file,
                                crate::attr::start(t.syntax()),
                                end,
                            )),
                    ),
                    _ => None,
                }
            }
        }
        Lookup::Found(_) => None,
        _ if cx
            .sources
            .class_vars(index)
            .iter()
            .any(|(n, _)| n.as_str() == first.as_str()) =>
        {
            Some(
                Diagnostic::error(messages::CANT_RESOLVE_TYPE_NO_LOCATION)
                    .arg(first.clone())
                    .at(first_span),
            )
        }
        _ => None,
    }
}

fn ecj_permitted_type_arguments(cx: &ClassCx<'_>, t: &ast::Type, out: &mut Vec<Diagnostic>) {
    let mut found = Vec::new();
    let mut current = crate::cycles::class_type(t);
    while let Some(part) = current {
        if let Some(args) = part.type_arguments() {
            let list: Vec<ast::Type> = args.args().collect();
            if let (Some(first), Some(last)) = (list.first(), list.last()) {
                found.push(node_span(
                    cx.file,
                    crate::attr::start(first.syntax()),
                    last.syntax(),
                ));
            }
        }
        current = part.qualifier();
    }
    for at in found.into_iter().rev() {
        out.push(Diagnostic::error(messages::ECJ_TYPE_ARGUMENTS_NOT_ALLOWED_HERE).at(at));
    }
}

fn ecj_permitted_arity(scope: &TypeScope<'_>, t: &ast::Type, out: &mut Vec<Diagnostic>) -> bool {
    let mut diagnostics = Vec::new();
    scope.resolve_type(t, &mut diagnostics);
    let mut found = false;
    for d in diagnostics {
        if d.key == messages::WRONG_NUMBER_TYPE_ARGS || d.key == messages::TYPE_DOESNT_TAKE_PARAMS {
            out.push(d);
            found = true;
        }
    }
    found
}

pub(crate) fn type_ref_span(file: merapi_span::FileId, t: &ast::Type) -> Span {
    let start = crate::attr::start(t.syntax());
    let end = match t {
        ast::Type::ClassType(ct) => ct.name().map_or_else(
            || t.syntax().text_range().end(),
            |tok| tok.text_range().end(),
        ),
        _ => t.syntax().text_range().end(),
    };
    crate::enter::span(file, start, end)
}

pub(crate) fn has_direct_wildcard(ty: &Type) -> bool {
    match ty {
        Type::Class(c) => c.args.iter().any(|a| matches!(a, Type::Wildcard(_))),
        _ => false,
    }
}

fn anon_ref_span(cx: &ClassCx<'_>, fallback: Span) -> Span {
    let Some(node) = cx.sources.class_node(cx.index) else {
        return fallback;
    };
    for anc in node.ancestors() {
        if anc.kind() == merapi_syntax::SyntaxKind::NEW_EXPR
            && let Some(n) = ast::NewExpr::cast(anc.clone())
            && let Some(t) = n.ty()
        {
            return type_ref_span(cx.file, &ast::Type::ClassType(t));
        }
    }
    fallback
}

fn sup_ref_span(cx: &ClassCx<'_>, sup: ClassId, fallback: Span) -> Span {
    let Some(decl) = cx.sources.decl(cx.index) else {
        return fallback;
    };
    let mut refs: Vec<ast::Type> = Vec::new();
    match &decl {
        ast::TypeDecl::ClassDecl(d) => {
            if let Some(clause) = d.extends_clause() {
                refs.extend(clause.types());
            }
            if let Some(clause) = d.implements_clause() {
                refs.extend(clause.types());
            }
        }
        ast::TypeDecl::InterfaceDecl(d) => {
            if let Some(clause) = d.extends_clause() {
                refs.extend(clause.types());
            }
        }
        ast::TypeDecl::EnumDecl(d) => {
            if let Some(clause) = d.implements_clause() {
                refs.extend(clause.types());
            }
        }
        ast::TypeDecl::RecordDecl(d) => {
            if let Some(clause) = d.implements_clause() {
                refs.extend(clause.types());
            }
        }
        ast::TypeDecl::AnnotationTypeDecl(_) => {}
    }
    let scope = cx.sources.type_scope(cx.model, cx.index);
    for t in &refs {
        if scope.resolve_type(t, &mut Vec::new()).class_id() == Some(sup) {
            return type_ref_span(cx.file, t);
        }
    }
    fallback
}

fn foreign_permitted(cx: &ClassCx<'_>, sub: ClassId, at: Span) -> Option<Diagnostic> {
    let model = cx.model;
    let module = model.class_module(cx.class);
    let declarer = cx.types.class_display(cx.class);
    if module == ModuleId::UNNAMED {
        let foreign = model.class_package(sub) != model.class_package(cx.class);
        let error = Diagnostic::error(messages::PERMITTED_IN_DIFFERENT_PACKAGE);
        return foreign.then(|| error.arg(declarer).at(at));
    }
    let foreign = model.class_module(sub) != module;
    let error = Diagnostic::error(messages::PERMITTED_IN_DIFFERENT_MODULE);
    foreign.then(|| {
        error
            .arg(declarer)
            .arg(model.module_name(module).as_str().to_string())
            .at(at)
    })
}

fn proximity_diagnostic(cx: &ClassCx<'_>, sub: ClassId, at: Span) -> Option<Diagnostic> {
    let model = cx.model;
    if model.class_package(sub) == model.class_package(cx.class) {
        return None;
    }
    let module = model.class_module(cx.class);
    let sub_name = cx.types.simple_name(sub);
    let sealed_name = cx.types.simple_name(cx.class);
    if module == ModuleId::UNNAMED {
        let package = model.package_name(model.class_package(cx.class));
        let package = if package.as_str().is_empty() {
            "default".to_string()
        } else {
            package.as_str().replace('/', ".")
        };
        Some(
            Diagnostic::error(messages::PERMITTED_TYPE_OUTSIDE_OF_PACKAGE)
                .arg(sub_name)
                .arg(package)
                .arg(sealed_name)
                .at(at),
        )
    } else if model.class_module(sub) != module {
        Some(
            Diagnostic::error(messages::PERMITTED_TYPE_OUTSIDE_OF_MODULE)
                .arg(sub_name)
                .arg(model.module_name(module).as_str().to_string())
                .arg(sealed_name)
                .at(at),
        )
    } else {
        None
    }
}

pub fn check(cx: &ClassCx<'_>) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let sources = cx.sources;
    let index = cx.index;
    let model = cx.model;
    let ecj = sources.options.ecj.active;
    let class = &sources.classes()[index];
    let Some(node) = sources.class_node(index) else {
        return out;
    };
    let pos = sources.class_pos(index);
    let at = node_span(cx.file, pos, &node);
    let at_name = if ecj { name_span(cx, at) } else { at };
    let sub_simple = cx.types.simple_name(cx.class);
    let sealed = sources.is_sealed(index);
    let non_sealed = sources.is_non_sealed(index);
    let decl = sources.decl(index);
    let is_enum_decl = matches!(decl, Some(ast::TypeDecl::EnumDecl(_)));
    let is_record_decl = matches!(decl, Some(ast::TypeDecl::RecordDecl(_)));
    let is_annotation_decl = matches!(decl, Some(ast::TypeDecl::AnnotationTypeDecl(_)));
    let mut flagged = false;
    if ecj && is_record_decl && !(sealed || non_sealed) {
        let declared =
            crate::enter::modifier_flags(decl.as_ref().and_then(decl_modifiers).as_ref());
        let expected = match class.kind {
            NestKind::Member => {
                Flags::PUBLIC.0
                    | Flags::PRIVATE.0
                    | Flags::PROTECTED.0
                    | Flags::STATIC.0
                    | Flags::FINAL.0
                    | Flags::STRICT.0
            }
            NestKind::Local => Flags::FINAL.0 | Flags::STRICT.0,
            _ => Flags::PUBLIC.0 | Flags::FINAL.0 | Flags::STRICT.0,
        };
        let flags = Flags::PUBLIC.0
            | Flags::PRIVATE.0
            | Flags::PROTECTED.0
            | Flags::STATIC.0
            | Flags::FINAL.0
            | Flags::SYNCHRONIZED.0
            | Flags::VOLATILE.0
            | Flags::TRANSIENT.0
            | Flags::NATIVE.0
            | Flags::ABSTRACT.0
            | Flags::STRICT.0;
        if declared.0 & flags & !expected != 0 {
            let key = match class.kind {
                NestKind::Local if declared.contains(Flags::STATIC) => {
                    crate::ecj_messages::STATIC_LOCAL_RECORD
                }
                NestKind::Local => messages::ILLEGAL_MODIFIER_FOR_LOCAL_RECORD,
                NestKind::Member => messages::ILLEGAL_MODIFIER_FOR_INNER_RECORD,
                _ => messages::ILLEGAL_MODIFIER_FOR_RECORD,
            };
            out.push(Diagnostic::error(key).arg(sub_simple.clone()).at(at_name));
            flagged = true;
        }
    }
    if ecj
        && !is_record_decl
        && (matches!(class.kind, NestKind::Member | NestKind::Top)
            || class.kind == NestKind::Local
                && !(sealed || non_sealed)
                && sources.options.source >= 16
                && matches!(
                    decl,
                    Some(ast::TypeDecl::EnumDecl(_) | ast::TypeDecl::InterfaceDecl(_))
                ))
        && !(is_enum_decl && (sealed || non_sealed))
    {
        let declared =
            crate::enter::modifier_flags(decl.as_ref().and_then(decl_modifiers).as_ref());
        let member = class.kind == NestKind::Member;
        let nested = Flags::PRIVATE.0 | Flags::PROTECTED.0 | Flags::STATIC.0;
        let local = class.kind == NestKind::Local;
        let (expected, key) = match decl {
            Some(ast::TypeDecl::EnumDecl(_)) if local => {
                (Flags::STRICT.0, messages::ILLEGAL_MODIFIER_FOR_LOCAL_ENUM)
            }
            _ if local => (
                Flags::ABSTRACT.0 | Flags::STRICT.0,
                messages::ILLEGAL_MODIFIER_FOR_LOCAL_INTERFACE,
            ),
            Some(ast::TypeDecl::InterfaceDecl(_)) if member => (
                Flags::PUBLIC.0 | Flags::ABSTRACT.0 | Flags::STRICT.0 | nested,
                messages::ECJ_ILLEGAL_MODIFIER_FOR_MEMBER_INTERFACE,
            ),
            Some(ast::TypeDecl::InterfaceDecl(_)) => (
                Flags::PUBLIC.0 | Flags::ABSTRACT.0 | Flags::STRICT.0,
                messages::ECJ_ILLEGAL_MODIFIER_FOR_INTERFACE,
            ),
            Some(ast::TypeDecl::AnnotationTypeDecl(_)) if member => (
                Flags::PUBLIC.0 | Flags::ABSTRACT.0 | Flags::STRICT.0 | nested,
                messages::ECJ_ILLEGAL_MODIFIER_FOR_MEMBER_ANNOTATION_TYPE,
            ),
            Some(ast::TypeDecl::AnnotationTypeDecl(_)) => (
                Flags::PUBLIC.0 | Flags::ABSTRACT.0 | Flags::STRICT.0,
                messages::ECJ_ILLEGAL_MODIFIER_FOR_ANNOTATION_TYPE,
            ),
            Some(ast::TypeDecl::EnumDecl(_)) if member => (
                Flags::PUBLIC.0 | Flags::STRICT.0 | nested,
                messages::ILLEGAL_MODIFIER_FOR_MEMBER_ENUM,
            ),
            Some(ast::TypeDecl::EnumDecl(_)) => (
                Flags::PUBLIC.0 | Flags::STRICT.0,
                messages::ILLEGAL_MODIFIER_FOR_ENUM,
            ),
            _ if member => (
                Flags::PUBLIC.0 | Flags::ABSTRACT.0 | Flags::FINAL.0 | Flags::STRICT.0 | nested,
                messages::ECJ_ILLEGAL_MODIFIER_FOR_MEMBER_CLASS,
            ),
            _ => (
                Flags::PUBLIC.0 | Flags::ABSTRACT.0 | Flags::FINAL.0 | Flags::STRICT.0,
                messages::ECJ_ILLEGAL_MODIFIER_FOR_CLASS,
            ),
        };
        let modifiers = Flags::PUBLIC.0
            | Flags::PRIVATE.0
            | Flags::PROTECTED.0
            | Flags::STATIC.0
            | Flags::FINAL.0
            | Flags::SYNCHRONIZED.0
            | Flags::VOLATILE.0
            | Flags::TRANSIENT.0
            | Flags::NATIVE.0
            | Flags::ABSTRACT.0
            | Flags::STRICT.0;
        if declared.0 & modifiers & !expected != 0 {
            out.push(Diagnostic::error(key).arg(sub_simple.clone()).at(at_name));
            flagged = true;
        }
    }
    if ecj
        && matches!(decl, Some(ast::TypeDecl::ClassDecl(_)))
        && crate::enter::modifier_flags(decl.as_ref().and_then(decl_modifiers).as_ref())
            .contains(Flags(Flags::ABSTRACT.0 | Flags::FINAL.0))
    {
        out.push(
            Diagnostic::error(messages::ECJ_FINAL_ABSTRACT_CLASS)
                .arg(sub_simple.clone())
                .at(at_name),
        );
        flagged = true;
    }
    if ecj && class.kind == NestKind::Member {
        let declared =
            crate::enter::modifier_flags(decl.as_ref().and_then(decl_modifiers).as_ref());
        let access = declared.0 & (Flags::PUBLIC.0 | Flags::PROTECTED.0 | Flags::PRIVATE.0);
        let outer_interface = matches!(
            class.outer.and_then(|o| sources.decl(o)),
            Some(ast::TypeDecl::InterfaceDecl(_)) | Some(ast::TypeDecl::AnnotationTypeDecl(_))
        );
        let key = if outer_interface {
            (access & (Flags::PROTECTED.0 | Flags::PRIVATE.0) != 0)
                .then_some(messages::ECJ_INTERFACE_MEMBER_TYPE_VISIBILITY)
        } else {
            (access.count_ones() > 1).then_some(messages::ECJ_MEMBER_TYPE_VISIBILITY_COMBINATION)
        };
        if let Some(key) = key {
            out.push(Diagnostic::error(key).arg(sub_simple.clone()).at(at_name));
            flagged = true;
        }
    }
    if ecj && (sealed || non_sealed) {
        if !is_annotation_decl {
            let explicit_final = decl
                .as_ref()
                .and_then(decl_modifiers)
                .is_some_and(|m| m.has(merapi_syntax::SyntaxKind::FINAL_KW));
            if sealed as u8 + non_sealed as u8 + explicit_final as u8 > 1 {
                out.push(
                    Diagnostic::error(messages::ILLEGAL_MODIFIER_COMBINATION_FOR_TYPE)
                        .arg(sub_simple.clone())
                        .at(at_name),
                );
            }
        }
        let key = if is_enum_decl {
            Some(match class.kind {
                NestKind::Local => messages::ILLEGAL_MODIFIER_FOR_LOCAL_ENUM,
                NestKind::Member => messages::ILLEGAL_MODIFIER_FOR_MEMBER_ENUM,
                _ => messages::ILLEGAL_MODIFIER_FOR_ENUM,
            })
        } else if is_record_decl {
            Some(match class.kind {
                NestKind::Local => messages::ILLEGAL_MODIFIER_FOR_LOCAL_RECORD,
                NestKind::Member => messages::ILLEGAL_MODIFIER_FOR_INNER_RECORD,
                _ => messages::ILLEGAL_MODIFIER_FOR_RECORD,
            })
        } else if is_annotation_decl {
            None
        } else if matches!(class.kind, NestKind::Local) {
            match decl {
                Some(ast::TypeDecl::InterfaceDecl(_)) => {
                    Some(messages::ILLEGAL_MODIFIER_FOR_LOCAL_INTERFACE)
                }
                Some(ast::TypeDecl::ClassDecl(_)) => {
                    Some(messages::ILLEGAL_MODIFIER_FOR_LOCAL_CLASS)
                }
                _ => None,
            }
        } else {
            None
        };
        if let Some(key) = key {
            out.push(Diagnostic::error(key).arg(sub_simple.clone()).at(at_name));
            flagged = true;
        } else if is_annotation_decl && !matches!(class.kind, NestKind::Local) {
            if sealed {
                if let Some(at_token) =
                    modifier_token_span(cx, merapi_syntax::SyntaxKind::SEALED_KW)
                {
                    let mod_tokens: Vec<merapi_syntax::SyntaxToken> = decl
                        .as_ref()
                        .and_then(decl_modifiers)
                        .map(|m| {
                            m.syntax()
                                .descendants_with_tokens()
                                .filter_map(|e| e.into_token())
                                .filter(|t| !t.kind().is_trivia())
                                .collect()
                        })
                        .unwrap_or_default();
                    let sealed_positions: Vec<usize> = mod_tokens
                        .iter()
                        .enumerate()
                        .filter(|(_, t)| t.kind() == merapi_syntax::SyntaxKind::SEALED_KW)
                        .map(|(i, _)| i)
                        .collect();
                    let first_sealed_start = sealed_positions
                        .first()
                        .map(|&i| mod_tokens[i].text_range().start());
                    let token_before_first_sealed =
                        sealed_positions.first().is_some_and(|&i| i > 0);
                    let final_after_sealed = first_sealed_start.is_some_and(|start| {
                        mod_tokens.iter().any(|t| {
                            t.kind() == merapi_syntax::SyntaxKind::FINAL_KW
                                && t.text_range().start() > start
                        })
                    });
                    let decl_toks: Vec<merapi_syntax::SyntaxToken> = decl
                        .as_ref()
                        .map(|d| {
                            d.syntax()
                                .descendants_with_tokens()
                                .filter_map(|e| e.into_token())
                                .filter(|t| !t.kind().is_trivia())
                                .collect()
                        })
                        .unwrap_or_default();
                    let adjacent_interface = |start: merapi_span::TextSize| {
                        decl_toks
                            .iter()
                            .position(|t| {
                                t.kind() == merapi_syntax::SyntaxKind::SEALED_KW
                                    && t.text_range().start() == start
                            })
                            .is_some_and(|i| {
                                decl_toks
                                    .get(i + 1)
                                    .is_some_and(|t| t.kind() == merapi_syntax::SyntaxKind::AT)
                                    && decl_toks.get(i + 2).is_some_and(|t| {
                                        t.kind() == merapi_syntax::SyntaxKind::INTERFACE_KW
                                    })
                            })
                    };
                    let pair_second_span = if sealed_positions.len() == 2
                        && sealed_positions[1] == sealed_positions[0] + 1
                    {
                        let second = &mod_tokens[sealed_positions[1]];
                        adjacent_interface(second.text_range().start())
                            .then(|| token_span(cx.file, second))
                    } else {
                        None
                    };
                    let permits_gate = matches!(
                        &decl,
                        Some(ast::TypeDecl::AnnotationTypeDecl(d))
                            if d.permits_clause().is_some()
                    ) && decl_toks
                        .iter()
                        .position(|t| t.kind() == merapi_syntax::SyntaxKind::PERMITS_KW)
                        .is_some_and(|i| {
                            decl_toks
                                .get(i + 1)
                                .is_some_and(|t| t.kind() == merapi_syntax::SyntaxKind::IDENT)
                        });
                    let member_sealed = matches!(class.kind, NestKind::Member)
                        && !non_sealed
                        && !sources.inside_local(index);
                    let adjacent_first = first_sealed_start.is_some_and(adjacent_interface);
                    let member_cascade = member_sealed
                        && adjacent_first
                        && sealed_positions.len() == 1
                        && !final_after_sealed
                        && !permits_gate;
                    if member_sealed {
                        if let Some(second_span) = pair_second_span {
                            let outer_decl = class.outer.and_then(|o| sources.decl(o));
                            let outer_is_interface_or_annotation = matches!(
                                outer_decl,
                                Some(ast::TypeDecl::InterfaceDecl(_))
                                    | Some(ast::TypeDecl::AnnotationTypeDecl(_))
                            );
                            out.push(
                                Diagnostic::error(if outer_is_interface_or_annotation {
                                    merapi_syntax::messages::INSERT_SEMI_TO_COMPLETE_FIELD_DECLARATION
                                } else {
                                    merapi_syntax::messages::INSERT_SEMI_TO_COMPLETE_CLASS_BODY_DECLARATIONS
                                })
                                .at(second_span),
                            );
                        } else if member_cascade {
                            let outer_decl = class.outer.and_then(|o| sources.decl(o));
                            let outer_is_annotation =
                                matches!(outer_decl, Some(ast::TypeDecl::AnnotationTypeDecl(_)));
                            let outer_is_interface =
                                matches!(outer_decl, Some(ast::TypeDecl::InterfaceDecl(_)));
                            out.push(
                            Diagnostic::error(
                                merapi_syntax::messages::INSERT_IDENT_TO_COMPLETE_METHOD_HEADER_NAME,
                            )
                            .at(at_token),
                        );
                            out.push(
                            Diagnostic::error(if outer_is_annotation {
                                merapi_syntax::messages::INSERT_PAREN_TO_COMPLETE_ANNOTATION_METHOD_HEADER
                            } else {
                                merapi_syntax::messages::INSERT_PAREN_TO_COMPLETE_METHOD_DECLARATION
                            })
                            .at(at_token),
                        );
                            out.push(
                            Diagnostic::error(if outer_is_annotation {
                                merapi_syntax::messages::INSERT_SEMI_TO_COMPLETE_ANNOTATION_TYPE_MEMBER_DECLARATION
                            } else if outer_is_interface {
                                merapi_syntax::messages::INSERT_SEMI_TO_COMPLETE_METHOD_DECLARATION
                            } else {
                                merapi_syntax::messages::INSERT_SEMI_TO_COMPLETE_CLASS_BODY_DECLARATIONS
                            })
                            .at(at_token),
                        );
                        } else if !adjacent_first
                            && !token_before_first_sealed
                            && sealed_positions.len() == 1
                        {
                            out.push(
                                Diagnostic::error(
                                    merapi_syntax::messages::SEALED_INVALID_MODIFIERS_TOKEN,
                                )
                                .at(at_token),
                            );
                        } else {
                            out.push(
                                Diagnostic::error(messages::SEALED_BEFORE_ANNOTATION_TOKEN)
                                    .at(at_token),
                            );
                        }
                    } else {
                        out.push(
                            Diagnostic::error(messages::SEALED_BEFORE_ANNOTATION_TOKEN)
                                .at(at_token),
                        );
                    }
                }
            } else if let Some(at_token) =
                modifier_token_span(cx, merapi_syntax::SyntaxKind::NON_SEALED_KW)
            {
                if matches!(class.kind, NestKind::Top)
                    && let Some(pkg) = sources.root(class.file).package()
                {
                    out.push(
                        Diagnostic::error(messages::MISPLACED_PACKAGE_TOKEN).at(node_span(
                            cx.file,
                            pkg.syntax().text_range().start(),
                            pkg.syntax(),
                        )),
                    );
                }
                out.push(
                    Diagnostic::error(messages::NON_SEALED_BEFORE_ANNOTATION_TOKENS).at(at_token),
                );
            }
            flagged = true;
        }
    }
    if sources.is_sealed(index) {
        let permitted = sources.permitted(model, index);
        let local = ecj && sources.inside_local(index);
        let none = permitted.iter().all(|&p| sources.enters_after(index, p));
        if none && sources.permits_clause(index).is_none() && !flagged && !local {
            out.push(
                Diagnostic::error(messages::SEALED_CLASS_MUST_HAVE_SUBCLASSES)
                    .arg(cx.types.simple_name(cx.class))
                    .at(at_name),
            );
        }
        if let Some(clause) = sources.permits_clause(index) {
            let mut scope = sources.type_scope(model, index);
            scope.header = sources.permits_outside();
            let mut seen: Vec<ClassId> = Vec::new();
            for t in clause.types() {
                if scope.header {
                    let mut found = Vec::new();
                    scope.resolve_type(&t, &mut found);
                    found.retain(|d| d.key == messages::PRIVATE_ACCESS);
                    if !found.is_empty() {
                        out.extend(found);
                        continue;
                    }
                }
                let mut arity = false;
                if ecj {
                    ecj_permitted_type_arguments(cx, &t, &mut out);
                    arity = ecj_permitted_arity(&scope, &t, &mut out);
                    if arity && permits_segments(&t).is_some_and(|(s, _)| s.len() == 1) {
                        continue;
                    }
                }
                if ecj
                    && let Some(diagnostic) =
                        permits_typevar_diagnostic(cx, model, &scope, index, &t)
                {
                    out.push(diagnostic);
                    continue;
                }
                let mut resolve_diags = Vec::new();
                let mut sub_found = scope.resolve_type(&t, &mut resolve_diags).class_id();
                for d in resolve_diags {
                    if !ecj && sub_found.is_none() || d.key == messages::ECJ_TYPE_NOT_VISIBLE {
                        out.push(d);
                    }
                }
                if ecj
                    && sub_found.is_none()
                    && let Some((segments, _)) = permits_segments(&t)
                    && let Some(decl) = sources.decl(index)
                    && let Lookup::Found(first_class) =
                        scope.ecj_permits_lookup(&segments[0], decl.syntax(), cx.class)
                {
                    let mut cur = first_class;
                    let mut ok = true;
                    for segment in &segments[1..] {
                        match scope.member_type(cur, segment) {
                            Some(next) => cur = next,
                            None => {
                                ok = false;
                                break;
                            }
                        }
                    }
                    if ok {
                        sub_found = Some(cur);
                    }
                }
                let Some(sub) = sub_found else {
                    let name = qualified_permitted_name(&t);
                    let dot_follows = sources
                        .decl(index)
                        .is_some_and(|decl| permits_dot_follows(&decl, &clause, &t));
                    if ecj && !name.is_empty() && !dot_follows {
                        let missing = crate::cycles::class_type(&t)
                            .and_then(|ct| scope.ecj_missing_type(&ct));
                        out.push(match missing {
                            Some((shown, at)) => {
                                Diagnostic::error(messages::CANT_RESOLVE_TYPE_NO_LOCATION)
                                    .arg(shown)
                                    .at(at)
                            }
                            None => Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                .arg(name)
                                .arg(sources.location(model, cx.class))
                                .at(node_span(
                                    cx.file,
                                    crate::attr::start(t.syntax()),
                                    t.syntax(),
                                )),
                        });
                    }
                    continue;
                };
                let at = if ecj {
                    type_ref_span(cx.file, &t)
                } else {
                    node_span(
                        cx.file,
                        crate::enter::javac_type_pos(t.syntax()),
                        t.syntax(),
                    )
                };
                if ecj
                    && !arity
                    && let Some(diagnostic) = proximity_diagnostic(cx, sub, at)
                {
                    out.push(diagnostic);
                }
                if seen.contains(&sub) && !arity {
                    if ecj {
                        out.push(
                            Diagnostic::error(messages::DUPLICATE_PERMITTED_TYPE)
                                .arg(format!(
                                    "must not contain duplicates: {}",
                                    cx.types.simple_name(sub)
                                ))
                                .arg(crate::unused::Short(model).short_class(sub))
                                .at(at),
                        );
                    } else {
                        out.push(
                            Diagnostic::error(messages::INVALID_PERMITS_CLAUSE)
                                .arg(format!(
                                    "must not contain duplicates: {}",
                                    cx.types.class_display(sub)
                                ))
                                .at(at),
                        );
                    }
                } else if !arity {
                    seen.push(sub);
                }
                if !ecj {
                    out.extend(foreign_permitted(cx, sub, at));
                }
                let direct = model.complete(sub).is_ok_and(|i| {
                    i.superclass
                        .iter()
                        .chain(i.interfaces.iter())
                        .any(|s| s.class_id() == Some(cx.class))
                });
                if !ecj && cx.types.is_subclass(cx.class, sub) {
                    let detail = match sub == cx.class {
                        true => "illegal self-reference in permits clause".to_string(),
                        false => {
                            format!(
                                "illegal reference to supertype {}",
                                cx.types.class_display(sub)
                            )
                        }
                    };
                    out.push(
                        Diagnostic::error(messages::INVALID_PERMITS_CLAUSE)
                            .arg(detail)
                            .at(at),
                    );
                    continue;
                }
                if !direct
                    && !(ecj && (sources.class_is_cyclic(cx.class) || sources.class_is_cyclic(sub)))
                {
                    let detail = if sources.options.javac < 25 {
                        format!(
                            "subclass {} must extend sealed class",
                            cx.types.class_display(sub)
                        )
                    } else if cx.info.is_interface() {
                        format!(
                            "{} {} must extend sealed interface",
                            cx.types.javac_kind_name(sub),
                            cx.types.class_display(sub)
                        )
                    } else {
                        format!(
                            "class {} must extend sealed class",
                            cx.types.class_display(sub)
                        )
                    };
                    let key = if cx.info.is_interface() {
                        messages::INVALID_PERMITS_CLAUSE_INTERFACE
                    } else {
                        messages::INVALID_PERMITS_CLAUSE
                    };
                    out.push(
                        Diagnostic::error(key)
                            .arg(detail)
                            .arg(cx.types.simple_name(sub))
                            .arg(permits_declarer_name(model, cx.class))
                            .at(at),
                    );
                }
            }
        }
    } else if ecj && let Some(clause) = sources.permits_clause(index) {
        let scope = sources.type_scope(model, index);
        for t in clause.types() {
            ecj_permitted_type_arguments(cx, &t, &mut out);
            if ecj_permitted_arity(&scope, &t, &mut out) {
                continue;
            }
            if let Some(diagnostic) = permits_typevar_diagnostic(cx, model, &scope, index, &t) {
                out.push(diagnostic);
                continue;
            }
            let Some(sub) = scope.resolve_type(&t, &mut Vec::new()).class_id() else {
                continue;
            };
            let at = node_span(cx.file, crate::attr::start(t.syntax()), t.syntax());
            if let Some(diagnostic) = proximity_diagnostic(cx, sub, at) {
                out.push(diagnostic);
            }
        }
    }
    let supers: Vec<Type> = cx
        .info
        .superclass
        .iter()
        .chain(cx.info.interfaces.iter())
        .cloned()
        .collect();
    let mut sealed_super = false;
    let mut local_reported = false;
    let is_local_ecj =
        ecj && (matches!(class.kind, NestKind::Local) || sources.inside_local(index));
    for s in &supers {
        let Some(sup) = s.class_id() else {
            continue;
        };
        let Ok(info) = model.complete(sup) else {
            continue;
        };
        let direct_wildcard = ecj && has_direct_wildcard(s);
        if ecj && matches!(class.kind, NestKind::Anonymous) {
            let sup_short = sup_short(cx, s, sup, &sub_simple);
            let anon_at = anon_ref_span(cx, at);
            let wildcard = || {
                Diagnostic::error(messages::SUPER_TYPE_USING_WILDCARD)
                    .arg(sup_short.clone())
                    .arg(format!("new {}(){{}}", cx.types.simple_name(sup)))
                    .at(anon_at)
            };
            let sealed_diag = || {
                Diagnostic::error(messages::ANONYMOUS_CLASS_CANNOT_SUBCLASS_SEALED_TYPE)
                    .arg(sup_short.clone())
                    .at(anon_at)
            };
            if info.is_interface() {
                if direct_wildcard {
                    out.push(wildcard());
                }
                if info.flags.contains(Flags::SEALED) && !info.flags.contains(Flags::ENUM) {
                    out.push(sealed_diag());
                }
                continue;
            }
            if info.flags.intersects(Flags::FINAL | Flags::RECORD) {
                continue;
            }
            if direct_wildcard {
                out.push(wildcard());
                continue;
            }
            if info.flags.contains(Flags::SEALED) && !info.flags.contains(Flags::ENUM) {
                out.push(sealed_diag());
            }
            continue;
        }
        if !info.flags.contains(Flags::SEALED) || info.flags.contains(Flags::ENUM) {
            continue;
        }
        if !direct_wildcard || info.is_interface() {
            sealed_super = true;
        }
        if direct_wildcard {
            continue;
        }
        let sup_short = sup_short(cx, s, sup, &sub_simple);
        let permitted = match sources.class_index(sup) {
            Some(i) => sources.permitted(model, i),
            None => info.permitted_subclasses.to_vec(),
        };
        if is_local_ecj {
            out.push(
                Diagnostic::error(messages::LOCAL_TYPE_MAY_NOT_HAVE_SEALED_SUPERTYPE)
                    .arg(sub_simple.clone())
                    .arg(sup_short.clone())
                    .at(sup_ref_span(cx, sup, at)),
            );
            continue;
        }
        if !ecj
            && !std::mem::replace(&mut local_reported, true)
            && !is_enum_decl
            && !matches!(class.kind, NestKind::Anonymous)
            && (matches!(class.kind, NestKind::Local) || sources.inside_local(index))
        {
            out.push(Diagnostic::error(messages::LOCAL_EXTENDS_SEALED).at(at));
        }
        if !permitted.contains(&cx.class) {
            let key = if info.is_interface() {
                messages::CANT_INHERIT_FROM_SEALED_INTERFACE
            } else {
                messages::CANT_INHERIT_FROM_SEALED
            };
            let keyword = if cx.info.is_interface() {
                "extends"
            } else {
                "implements"
            };
            out.push(
                Diagnostic::error(key)
                    .arg(cx.types.class_display(sup))
                    .arg(sub_simple.clone())
                    .arg(sup_short.clone())
                    .arg(keyword)
                    .at(if ecj { sup_ref_span(cx, sup, at) } else { at }),
            );
        }
        let ok = cx.info.flags.intersects(Flags::FINAL | Flags::SEALED)
            || sources.is_non_sealed(index)
            || matches!(class.kind, NestKind::Anonymous)
            || cx.info.flags.contains(Flags::RECORD);
        if !ok {
            let key = if cx.info.is_interface() {
                messages::NON_SEALED_SEALED_OR_FINAL_EXPECTED_INTERFACE
            } else {
                messages::NON_SEALED_SEALED_OR_FINAL_EXPECTED
            };
            out.push(
                Diagnostic::error(key)
                    .arg(sup_short)
                    .arg(sub_simple.clone())
                    .at(at_name),
            );
        }
    }
    if sources.is_non_sealed(index) && !sealed_super && !(ecj && (flagged || sealed)) {
        let key = if cx.info.is_interface() {
            messages::NON_SEALED_WITH_NO_SEALED_SUPERTYPE_INTERFACE
        } else {
            messages::NON_SEALED_WITH_NO_SEALED_SUPERTYPE
        };
        out.push(
            Diagnostic::error(key)
                .arg(cx.types.class_display(cx.class))
                .arg(sub_simple)
                .at(at_name),
        );
    }
    if ecj
        && !sources.is_sealed(index)
        && matches!(class.kind, NestKind::Top | NestKind::Member)
        && !sources.inside_local(index)
        && sources.permits_clause(index).is_some()
        && sources.decl(index).and_then(|d| decl_name(&d)).is_some()
    {
        let what = if cx.info.is_interface() {
            "interface"
        } else {
            "class"
        };
        out.push(
            Diagnostic::error(merapi_syntax::messages::INVALID_PERMITS_CLAUSE)
                .arg(format!("{what} must be sealed"))
                .arg(cx.types.simple_name(cx.class))
                .at(at_name),
        );
    }
    let _ = ast::Member::cast;
    out
}
