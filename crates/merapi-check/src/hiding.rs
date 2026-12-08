use merapi_diag::Diagnostic;
use merapi_model::{ClassId, FieldId, FieldLookup, Flags, Type};
use merapi_span::{Span, Symbol, TextRange, TextSize};

use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::{Attr, ClassCx};
use crate::ecj_messages as em;
use crate::enter::Lookup;
use crate::ir::VarKind;
use crate::unused::Short;

enum Hidden {
    Local,
    Field(ClassId, FieldId),
}

impl Attr<'_, '_> {
    fn field_valid(&self, f: FieldId, instance: bool) -> bool {
        self.model()
            .field(f)
            .is_some_and(|i| i.flags.contains(Flags::STATIC) || instance)
    }

    fn hidden_in_outers(
        &self,
        name: Symbol,
        mut instance: impl FnMut(bool) -> bool,
    ) -> Option<Hidden> {
        for level in &self.cx.outers {
            if level.locals.iter().any(|l| l.name == name) {
                return Some(Hidden::Local);
            }
            match self
                .lookup_accessible_field(level.class, name.as_str(), level.class)
                .0
            {
                FieldLookup::Found(f) => {
                    return self
                        .field_valid(f, instance(level.instance && !level.early))
                        .then_some(Hidden::Field(level.class, f));
                }
                FieldLookup::Ambiguous(..) => return None,
                FieldLookup::NotFound => {}
            }
        }
        None
    }

    fn hidden_variable(&self, name: Symbol) -> Option<Hidden> {
        if !self.class_header {
            match self
                .lookup_accessible_field(self.cx.class, name.as_str(), self.cx.class)
                .0
            {
                FieldLookup::Found(f) => {
                    return self
                        .field_valid(f, !self.is_static)
                        .then_some(Hidden::Field(self.cx.class, f));
                }
                FieldLookup::Ambiguous(..) => return None,
                FieldLookup::NotFound => {}
            }
        }
        let is_static = self.is_static;
        self.hidden_in_outers(name, |instance| instance && !is_static)
    }

    fn field_owner_name(&self, site: ClassId, f: FieldId) -> String {
        let short = Short(self.model());
        if f.class == site {
            return short.short_class(site);
        }
        let this = if site == self.cx.class {
            self.cx.this_type.clone()
        } else {
            self.cx
                .outers
                .iter()
                .find(|l| l.class == site)
                .map_or(Type::Error, |l| l.this_type.clone())
        };
        match self.types().mt.and_then(|mt| mt.as_super(&this, f.class)) {
            Some(t @ Type::Class(_)) => short.short_type(&t),
            _ => short.short_class(f.class),
        }
    }

    pub(crate) fn ecj_site_name(&self, site: &Type, class: ClassId) -> String {
        if !self.cx.sources.options.ecj.active {
            return self.types().class_symbol(class);
        }
        let short = Short(self.model());
        match site {
            Type::Class(_) => short.short_type(site),
            _ => short.short_class(class),
        }
    }

    pub(crate) fn check_local_hiding(&self, name: Symbol, kind: VarKind, pos: TextSize) {
        let checks = self.cx.sources.options.ecj;
        if !checks.local_hiding || name.as_str() == "_" || self.lookup_local(name).is_some() {
            return;
        }
        let parameter = matches!(
            kind,
            VarKind::Param | VarKind::CatchParam | VarKind::MultiCatchParam
        );
        let d = match self.hidden_variable(name) {
            None => return,
            Some(Hidden::Local) => Diagnostic::warning(if parameter {
                em::ARGUMENT_HIDING_LOCAL
            } else {
                em::LOCAL_HIDING_LOCAL
            })
            .arg(name.as_str()),
            Some(Hidden::Field(site, f)) => {
                if self.method_params && !checks.special_param_hiding {
                    let model = self.model();
                    let record_component = model
                        .field(f)
                        .is_some_and(|i| !i.flags.contains(Flags::STATIC))
                        && model
                            .complete(f.class)
                            .is_ok_and(|c| c.flags.contains(Flags::RECORD));
                    let (kind, owner) = &self.owner_desc;
                    if *kind == "constructor" || (!record_component && owner.starts_with("set")) {
                        return;
                    }
                }
                Diagnostic::warning(if parameter {
                    em::ARGUMENT_HIDING_FIELD
                } else {
                    em::LOCAL_HIDING_FIELD
                })
                .arg(name.as_str())
                .arg(self.field_owner_name(site, f))
            }
        };
        let at = Span::new(
            self.cx.file,
            TextRange::at(pos, TextSize::of(name.as_str())),
        );
        self.cx.sources.ecj_warn(d.at(at));
    }

    pub(crate) fn check_field_hiding(&self, field: FieldId, at: Span) {
        if !self.cx.sources.options.ecj.field_hiding {
            return;
        }
        let model = self.model();
        let Some(info) = model.field(field) else {
            return;
        };
        let name = info.name;
        if self.serial_exempt(field) {
            return;
        }
        let short = Short(model);
        let me = short.short_class(self.cx.class);
        let superclass = model
            .complete(self.cx.class)
            .ok()
            .and_then(|c| c.superclass_id());
        if let Some(sup) = superclass
            && let FieldLookup::Found(f) = self
                .lookup_accessible_field(sup, name.as_str(), self.cx.class)
                .0
        {
            let d = Diagnostic::warning(em::FIELD_HIDING_FIELD)
                .arg(me)
                .arg(name.as_str())
                .arg(self.field_owner_name(self.cx.class, f));
            self.cx.sources.ecj_warn(d.at(at));
            return;
        }
        let d = match self.hidden_in_outers(name, |instance| instance) {
            None => return,
            Some(Hidden::Local) => Diagnostic::warning(em::FIELD_HIDING_LOCAL)
                .arg(me)
                .arg(name.as_str()),
            Some(Hidden::Field(site, f)) => Diagnostic::warning(em::FIELD_HIDING_FIELD)
                .arg(me)
                .arg(name.as_str())
                .arg(self.field_owner_name(site, f)),
        };
        self.cx.sources.ecj_warn(d.at(at));
    }

    fn serial_exempt(&self, field: FieldId) -> bool {
        let model = self.model();
        let Some(info) = model.field(field) else {
            return false;
        };
        let flags = Flags(Flags::STATIC.0 | Flags::PRIVATE.0 | Flags::FINAL.0);
        if !info.flags.contains(flags) {
            return false;
        }
        let shape = match info.name.as_str() {
            "serialVersionUID" => {
                matches!(info.ty, Type::Primitive(merapi_model::PrimitiveType::Long))
            }
            "serialPersistentFields" => matches!(&info.ty, Type::Array(e)
                if e.class_id().is_some_and(|c| model.class_name(c).as_str() == "java/io/ObjectStreamField")),
            _ => false,
        };
        shape
            && self.types().mt.is_some_and(|mt| {
                mt.closure(&self.cx.this_type).iter().any(|t| {
                    t.class_id()
                        .is_some_and(|c| model.class_name(c).as_str() == "java/io/Serializable")
                })
            })
    }
}

pub(crate) fn check_type_parameter_hiding(
    cx: &ClassCx<'_>,
    class_node: &SyntaxNode,
    members: &[ast::Member],
) {
    if !cx.sources.options.ecj.type_hiding {
        return;
    }
    let class_static = cx.info.flags.contains(Flags::STATIC)
        || !matches!(
            cx.info.nesting,
            merapi_model::Nesting::Member { .. }
                | merapi_model::Nesting::Local { .. }
                | merapi_model::Nesting::Anonymous { .. }
        );
    let class_params = class_node.children().find_map(ast::TypeParameters::cast);
    check_params(cx, class_node, class_params, class_static);
    for member in members {
        let (node, is_static) = match member {
            ast::Member::MethodDecl(m) => (
                m.syntax(),
                m.modifiers()
                    .is_some_and(|mods| mods.has(merapi_syntax::SyntaxKind::STATIC_KW)),
            ),
            ast::Member::ConstructorDecl(c) => (c.syntax(), false),
            _ => continue,
        };
        let params = node.children().find_map(ast::TypeParameters::cast);
        check_params(cx, node, params, is_static);
    }
}

fn check_params(
    cx: &ClassCx<'_>,
    decl: &SyntaxNode,
    params: Option<ast::TypeParameters>,
    static_context: bool,
) {
    let Some(params) = params else {
        return;
    };
    let short = Short(cx.model);
    for p in params.params() {
        let Some(tok) = p.name() else {
            continue;
        };
        let name = ast::token_name(&tok);
        let hidden = match cx.scope.lookup_type_in_scope(&name, decl) {
            Lookup::Found(c) => short.short_class(c),
            Lookup::TypeVar(v, _) if !static_context => short.type_var_name(v),
            _ => continue,
        };
        cx.sources.ecj_warn(
            Diagnostic::warning(em::TYPE_PARAMETER_HIDING)
                .arg(name.to_string())
                .arg(hidden)
                .at(Span::new(cx.file, tok.text_range())),
        );
    }
}
