use merapi_model::{ClassId, MethodId, Type, TypeVarId, TypeVarOwner, Wildcard};
use merapi_syntax::ast::{self, AstNode};

use crate::enter::{MethodSource, Sources, TypeScope};
use crate::types::Types;

struct Printer<'a> {
    types: &'a Types<'a>,
    scope: TypeScope<'a>,
}

fn declared(types: &Types<'_>, sources: &Sources, id: MethodId) -> Option<(usize, ast::Member)> {
    let index = sources.class_index(id.class)?;
    let header = sources.header(types.model, index)?;
    match header.methods.get(id.index as usize)? {
        MethodSource::Declared { member } => {
            let mut members = sources.members(index);
            (*member < members.len()).then(|| (index, members.swap_remove(*member)))
        }
        _ => None,
    }
}

pub(crate) fn parameters(
    types: &Types<'_>,
    sources: &Sources,
    class: usize,
    method: u32,
) -> Option<String> {
    let id = MethodId {
        class: ClassId::from_index(class),
        index: method,
    };
    let (index, member) = declared(types, sources, id)?;
    let list = match member {
        ast::Member::MethodDecl(m) => m.parameters(),
        ast::Member::ConstructorDecl(c) => c.parameters(),
        _ => None,
    }?;
    let nodes: Vec<ast::Parameter> = list.params().collect();
    let info = types.model.method(id)?;
    let annotated = |p: &ast::Parameter| {
        let mut below = p.syntax().descendants();
        below.any(|n| ast::Annotation::can_cast(n.kind()))
    };
    if nodes.len() != info.params.len() || !nodes.iter().any(annotated) {
        return None;
    }
    let printer = Printer {
        types,
        scope: sources.type_scope(types.model, index),
    };
    let shown = nodes.iter().zip(&info.params).map(|(node, ty)| {
        let leading = node.modifiers().map(|m| m.annotations().collect());
        match node.ty() {
            Some(declared) if node.dims() == 0 => {
                let element = match ty {
                    Type::Array(e) if node.is_varargs() => e,
                    ty => ty,
                };
                let mut text = printer.shown(element, &declared, leading.unwrap_or_default());
                if node.is_varargs() {
                    text.push_str("[]");
                }
                text
            }
            _ => types.display(ty),
        }
    });
    let shown = shown.collect::<Vec<_>>().join(",");
    Some(crate::types::method_args(shown, info.is_varargs()))
}

pub(crate) fn bounds(
    types: &Types<'_>,
    sources: &Sources,
    class: usize,
    index: u32,
) -> Option<String> {
    if types.syms.javac != 21 {
        return None;
    }
    let var = TypeVarId {
        class: ClassId::from_index(class),
        index,
    };
    let info = types.model.type_var_info(var)?;
    let (class_index, params, first) = match info.owner {
        TypeVarOwner::Class(c) => {
            let at = sources.class_index(c)?;
            (at, sources.decl_type_params(at)?, 0)
        }
        TypeVarOwner::Method(m) => {
            let (at, member) = declared(types, sources, m)?;
            let params = match member {
                ast::Member::MethodDecl(m) => m.type_parameters(),
                ast::Member::ConstructorDecl(c) => c.type_parameters(),
                _ => None,
            }?;
            let own = types.model.method(m)?;
            (at, params, own.type_params.first()?.index)
        }
    };
    let param = params.params().nth(index.checked_sub(first)? as usize)?;
    let nodes = param.bounds();
    let all: Vec<&Type> = info.bounds().collect();
    if nodes.is_empty() || nodes.len() != all.len() {
        return None;
    }
    let printer = Printer {
        types,
        scope: sources.type_scope(types.model, class_index),
    };
    let shown = all.iter().zip(&nodes);
    let shown = shown.map(|(ty, node)| printer.shown(ty, node, Vec::new()));
    Some(shown.collect::<Vec<_>>().join(","))
}

impl Printer<'_> {
    fn annotation(&self, a: &ast::Annotation) -> Option<String> {
        if a.syntax().children().count() > 1 {
            return None;
        }
        let name = a.name()?;
        let segments = crate::enter::green_name_texts(name.syntax());
        let class = self.scope.resolve_dotted(&segments, a.syntax())?;
        let info = self.types.model.complete(class).ok()?;
        let targets = info.annotation_meta.targets.as_deref()?;
        targets
            .iter()
            .any(|t| t.as_str() == "TYPE_USE")
            .then(|| format!("@{} ", self.types.raw_class_name(class)))
    }

    fn shown(&self, ty: &Type, node: &ast::Type, mut leading: Vec<ast::Annotation>) -> String {
        let plain = || self.types.display(ty);
        let base = match (ty, node) {
            (Type::Array(element), ast::Type::ArrayType(array)) => {
                let Some(inner) = array.element() else {
                    return plain();
                };
                return format!("{}[]", self.shown(element, &inner, leading));
            }
            (Type::Wildcard(w), ast::Type::WildcardType(node)) => {
                return match (&**w, node.bound()) {
                    (Wildcard::Extends(b), Some(n)) => {
                        format!("? extends {}", self.shown(b, &n, Vec::new()))
                    }
                    (Wildcard::Super(b), Some(n)) => {
                        format!("? super {}", self.shown(b, &n, Vec::new()))
                    }
                    _ => plain(),
                };
            }
            (Type::Class(c), ast::Type::ClassType(node)) => {
                if c.outer.is_some() || self.scope.names_type_var(node) {
                    return plain();
                }
                leading.extend(node.annotations());
                let nodes: Vec<ast::Type> = match node.type_arguments() {
                    Some(args) => args.args().collect(),
                    None => Vec::new(),
                };
                if nodes.len() != c.args.len() {
                    return plain();
                }
                let mut base = self.types.display(&Type::class(c.class));
                if !nodes.is_empty() {
                    let args = c.args.iter().zip(&nodes);
                    let args = args.map(|(t, n)| self.shown(t, n, Vec::new()));
                    base.push_str(&format!("<{}>", args.collect::<Vec<_>>().join(",")));
                }
                base
            }
            (Type::TypeVar(_), ast::Type::ClassType(node)) => {
                leading.extend(node.annotations());
                plain()
            }
            (Type::Primitive(_), _) => plain(),
            _ => return plain(),
        };
        let mut out: String = leading.iter().filter_map(|a| self.annotation(a)).collect();
        out.push_str(&base);
        out
    }
}
