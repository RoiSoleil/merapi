use merapi_diag::Diagnostic;
use merapi_model::{Flags, Type};
use merapi_syntax::ast::{self, AstNode};

use crate::attr::ClassCx;
use crate::enter::{NestKind, node_span};
use crate::messages;

pub fn check(cx: &ClassCx<'_>) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let sources = cx.sources;
    let index = cx.index;
    let model = cx.model;
    let class = &sources.classes()[index];
    let Some(node) = sources.class_node(index) else {
        return out;
    };
    let pos = sources.class_pos(index);
    let at = node_span(cx.file, pos, &node);
    if sources.is_sealed(index) {
        let permitted = sources.permitted(model, index);
        if permitted.is_empty() && sources.permits_clause(index).is_none() {
            out.push(Diagnostic::error(messages::SEALED_CLASS_MUST_HAVE_SUBCLASSES).at(at));
        }
        if let Some(clause) = sources.permits_clause(index) {
            let scope = sources.type_scope(model, index);
            for t in clause.types() {
                let Some(sub) = scope.resolve_type(&t, &mut Vec::new()).class_id() else {
                    continue;
                };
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
                    out.push(
                        Diagnostic::error(messages::INVALID_PERMITS_CLAUSE)
                            .arg(detail)
                            .at(node_span(
                                cx.file,
                                crate::attr::start(t.syntax()),
                                t.syntax(),
                            )),
                    );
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
        if !permitted.contains(&cx.class) {
            out.push(
                Diagnostic::error(messages::CANT_INHERIT_FROM_SEALED)
                    .arg(cx.types.class_display(sup))
                    .at(at),
            );
            continue;
        }
        let ok = cx.info.flags.intersects(Flags::FINAL | Flags::SEALED)
            || sources.is_non_sealed(index)
            || matches!(class.kind, NestKind::Anonymous)
            || cx.info.flags.contains(Flags::RECORD);
        if !ok {
            out.push(Diagnostic::error(messages::NON_SEALED_SEALED_OR_FINAL_EXPECTED).at(at));
        }
    }
    if sources.is_non_sealed(index) && !sealed_super {
        out.push(
            Diagnostic::error(messages::NON_SEALED_WITH_NO_SEALED_SUPERTYPE)
                .arg(cx.types.class_display(cx.class))
                .at(at),
        );
    }
    let _ = ast::Member::cast;
    out
}
