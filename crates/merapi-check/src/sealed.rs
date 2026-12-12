use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, ModuleId, Type};
use merapi_span::Span;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::ClassCx;
use crate::enter::{NestKind, decl_name, node_span, token_span};
use crate::messages;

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
            return node_span(cx.file, crate::attr::start(t.syntax()), t.syntax());
        }
    }
    fallback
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
    if sources.is_sealed(index) {
        let permitted = sources.permitted(model, index);
        if permitted.is_empty() && sources.permits_clause(index).is_none() {
            out.push(
                Diagnostic::error(messages::SEALED_CLASS_MUST_HAVE_SUBCLASSES)
                    .arg(cx.types.simple_name(cx.class))
                    .at(at_name),
            );
        }
        if let Some(clause) = sources.permits_clause(index) {
            let scope = sources.type_scope(model, index);
            let mut seen: Vec<ClassId> = Vec::new();
            for t in clause.types() {
                let Some(sub) = scope.resolve_type(&t, &mut Vec::new()).class_id() else {
                    let name = qualified_permitted_name(&t);
                    let dot_follows = sources
                        .decl(index)
                        .is_some_and(|decl| permits_dot_follows(&decl, &clause, &t));
                    if ecj && !name.is_empty() && !dot_follows {
                        out.push(
                            Diagnostic::error(messages::CANT_RESOLVE_TYPE)
                                .arg(name)
                                .arg(sources.location(model, cx.class))
                                .at(node_span(
                                    cx.file,
                                    crate::attr::start(t.syntax()),
                                    t.syntax(),
                                )),
                        );
                    }
                    continue;
                };
                let at = node_span(cx.file, crate::attr::start(t.syntax()), t.syntax());
                if ecj && let Some(diagnostic) = proximity_diagnostic(cx, sub, at) {
                    out.push(diagnostic);
                }
                if seen.contains(&sub) {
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
                    }
                } else {
                    seen.push(sub);
                }
                let direct = model.complete(sub).is_ok_and(|i| {
                    i.superclass
                        .iter()
                        .chain(i.interfaces.iter())
                        .any(|s| s.class_id() == Some(cx.class))
                });
                if !direct {
                    let detail = if sources.options.javac < 25 {
                        format!(
                            "subclass {} must extend sealed class",
                            cx.types.class_display(sub)
                        )
                    } else if cx.info.is_interface() {
                        format!(
                            "{} {} must extend sealed interface",
                            cx.types.kind_name(sub),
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
                            .arg(crate::lints::qualified_name(model, cx.class))
                            .at(at),
                    );
                }
            }
        }
    } else if ecj {
        if let Some(clause) = sources.permits_clause(index) {
            let scope = sources.type_scope(model, index);
            for t in clause.types() {
                let Some(sub) = scope.resolve_type(&t, &mut Vec::new()).class_id() else {
                    continue;
                };
                let at = node_span(cx.file, crate::attr::start(t.syntax()), t.syntax());
                if let Some(diagnostic) = proximity_diagnostic(cx, sub, at) {
                    out.push(diagnostic);
                }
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
    for s in &supers {
        let Some(sup) = s.class_id() else {
            continue;
        };
        let Ok(info) = model.complete(sup) else {
            continue;
        };
        if !info.flags.contains(Flags::SEALED) || info.flags.contains(Flags::ENUM) {
            continue;
        }
        sealed_super = true;
        let permitted = match sources.class_index(sup) {
            Some(i) => sources.permitted(model, i),
            None => info.permitted_subclasses.to_vec(),
        };
        let sup_short = sup_short(cx, s, sup, &sub_simple);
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
    if sources.is_non_sealed(index) && !sealed_super {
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
