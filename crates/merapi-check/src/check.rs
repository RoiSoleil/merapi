use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{ClassId, Flags, MethodId, MethodInfo, Type, TypeVarId};
use merapi_span::{Span, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::{
    BLOCK, CLASS_BODY, COMPACT_CONSTRUCTOR_DECL, CONSTRUCTOR_DECL, ENUM_BODY, EXPR_STMT,
    LAMBDA_EXPR, METHOD_CALL, METHOD_DECL, RETURN_STMT, TYPE_PARAMETER, TYPE_PARAMETERS,
};
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::ClassCx;
use crate::enter::{MethodSource, node_span};
use crate::generics::TypeOps;
use crate::ir::*;
use crate::messages;
use merapi_types::{MethodType, Warner};
use rustc_hash::FxHashSet;

struct Meth<'m> {
    owner: ClassId,
    index: usize,
    info: &'m MethodInfo,
}

impl Meth<'_> {
    fn id(&self) -> MethodId {
        MethodId {
            class: self.owner,
            index: self.index as u32,
        }
    }
}

fn protection(flags: Flags) -> u8 {
    if flags.contains(Flags::PRIVATE) {
        3
    } else if flags.contains(Flags::PROTECTED) {
        1
    } else if flags.contains(Flags::PUBLIC) {
        0
    } else {
        2
    }
}

struct SubSig<'t> {
    mt: &'t merapi_types::Types<'t>,
    sym: MethodId,
    sym_plain: bool,
    sym_arity: usize,
    sym_key: &'static str,
    sym_ty: Option<(Type, MethodType)>,
    done: Vec<(MethodId, bool)>,
}

impl<'t> SubSig<'t> {
    fn new(mt: &'t merapi_types::Types<'t>, m: &Meth<'_>) -> Self {
        SubSig {
            mt,
            sym: m.id(),
            sym_plain: plain_method(m.info),
            sym_arity: m.info.params.len(),
            sym_key: erased_params(m.info),
            sym_ty: None,
            done: Vec::new(),
        }
    }

    fn get(&mut self, c: MethodId, cinfo: &MethodInfo) -> bool {
        if c == self.sym {
            return true;
        }
        if cinfo.params.len() != self.sym_arity {
            return false;
        }
        if self.sym_plain && plain_method(cinfo) {
            return erased_params(cinfo) == self.sym_key;
        }
        if let Some(&(_, r)) = self.done.iter().find(|(id, _)| *id == c) {
            return r;
        }
        let (mt, sym) = (self.mt, self.sym);
        let (site, sym_ty) = self.sym_ty.get_or_insert_with(|| {
            let site = mt.declared_type(sym.class);
            let ty = mt
                .declared_method_type(sym)
                .unwrap_or_else(|| mt.method_type(&site, sym));
            (site, ty)
        });
        let r = mt.is_sub_signature(sym_ty, &mt.method_type(site, c));
        self.done.push((c, r));
        r
    }
}

fn erased_params(info: &MethodInfo) -> &'static str {
    let d = info.descriptor.as_str();
    &d[..d.find(')').unwrap_or(d.len())]
}

fn plain(t: &Type) -> bool {
    match t {
        Type::Primitive(_) => true,
        Type::Class(c) => c.args.is_empty() && c.outer.as_ref().is_none_or(plain),
        Type::Array(e) => plain(e),
        _ => false,
    }
}

fn plain_method(m: &MethodInfo) -> bool {
    m.type_params.is_empty() && m.params.iter().all(plain)
}

pub(crate) fn type_params_prefix(types: &crate::types::Types<'_>, tvars: &[TypeVarId]) -> String {
    if tvars.is_empty() {
        return String::new();
    }
    let tvars: Vec<Type> = tvars.iter().map(|&v| Type::TypeVar(v)).collect();
    format!("<{}>", types.display_list(&tvars))
}

impl ClassCx<'_> {
    fn is_interface_class(&self, c: ClassId) -> bool {
        self.types.is_interface(c)
    }

    fn erased(&self, ts: &[Type]) -> Vec<Type> {
        ts.iter().map(|t| t.erasure(self.model)).collect()
    }

    fn overridable_in(&self, other: &Meth<'_>, origin: ClassId) -> bool {
        let f = other.info.flags;
        let origin_interface = self.is_interface_class(origin);
        if f.contains(Flags::PRIVATE) {
            false
        } else if f.contains(Flags::PUBLIC) {
            !self.is_interface_class(other.owner) || !f.contains(Flags::STATIC)
        } else if f.contains(Flags::PROTECTED) {
            !origin_interface
        } else {
            !origin_interface
                && self.model.class_package(other.owner) == self.model.class_package(origin)
        }
    }

    fn overrides(&self, m: &Meth<'_>, other: &Meth<'_>, origin: ClassId) -> bool {
        self.overrides_checked(m, other, origin, false)
    }

    fn overrides_checked(
        &self,
        m: &Meth<'_>,
        other: &Meth<'_>,
        origin: ClassId,
        check_result: bool,
    ) -> bool {
        if m.info.name != other.info.name
            || m.info.is_constructor()
            || other.info.is_constructor()
            || m.info.is_static_init()
            || other.info.is_static_init()
        {
            return false;
        }
        if m.owner == other.owner && std::ptr::eq(m.info, other.info) {
            return true;
        }
        if let Some(mt) = self.types.mt {
            return mt.overrides(m.id(), other.id(), origin, check_result);
        }
        if self.overridable_in(other, m.owner) && self.types.is_subclass(m.owner, other.owner) {
            return self.params_in(m, m.owner) == self.params_in(other, m.owner);
        }
        let same_params = self.params_in(m, origin) == self.params_in(other, origin);
        !m.info.flags.contains(Flags::ABSTRACT)
            && other
                .info
                .flags
                .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
            && self.overridable_in(other, origin)
            && self.is_member_of(m, origin)
            && same_params
    }

    fn is_member_of(&self, m: &Meth<'_>, c: ClassId) -> bool {
        if m.owner == c {
            return true;
        }
        if !self.types.is_subclass(c, m.owner) {
            return false;
        }
        let f = m.info.flags;
        if f.contains(Flags::PUBLIC) {
            true
        } else if f.contains(Flags::PRIVATE) {
            false
        } else if f.contains(Flags::PROTECTED) {
            !self.is_interface_class(c)
        } else {
            self.model.class_package(m.owner) == self.model.class_package(c)
                && !self.is_interface_class(c)
        }
    }

    fn params_in(&self, m: &Meth<'_>, site: ClassId) -> Vec<Type> {
        let params: Vec<&Type> = m.info.params.iter().collect();
        self.types
            .method_member_erasures(site, m.owner, &m.info.type_params, &params)
    }

    fn ret_in(&self, m: &Meth<'_>) -> Type {
        self.types
            .method_member_erasures(self.class, m.owner, &m.info.type_params, &[&m.info.ret])
            .remove(0)
    }

    fn method_desc(&self, m: &Meth<'_>) -> String {
        let tvars = type_params_prefix(&self.types, &m.info.type_params);
        let mut params = self.types.display_list(&m.info.params);
        if m.info.is_varargs() && params.ends_with("[]") {
            params.truncate(params.len() - 2);
            params.push_str("...");
        }
        if m.info.is_constructor() {
            format!("{tvars}{}({params})", self.types.class_symbol(m.owner))
        } else {
            format!("{tvars}{}({params})", m.info.name)
        }
    }

    fn cannot_override(&self, m: &Meth<'_>, other: &Meth<'_>, hide: bool) -> String {
        let verb = if hide {
            "cannot hide"
        } else if !self.is_interface_class(other.owner) {
            "cannot override"
        } else if !self.is_interface_class(m.owner) {
            "cannot implement"
        } else {
            "clashes with"
        };
        format!(
            "{} in {} {} {} in {}",
            self.method_desc(m),
            self.owner_name(m.owner),
            verb,
            self.method_desc(other),
            self.owner_name(other.owner)
        )
    }

    fn ecj_incompatible_return(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        other: &Meth<'_>,
    ) {
        let Some(mt) = self.types.mt else {
            return;
        };
        let site = mt.declared_type(self.class);
        let shown = |x: &Meth<'_>| {
            let owner = mt.as_super(&site, x.owner).map_or_else(
                || self.types.class_display(x.owner),
                |t| self.types.display(&t),
            );
            let params = mt
                .method_type(&site, x.id())
                .params
                .iter()
                .map(|p| self.types.display(p))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{owner}.{}({params})", x.info.name)
        };
        if m.owner == self.class {
            let range = self
                .sources
                .class_node(self.index)
                .and_then(|n| {
                    n.descendants()
                        .filter_map(ast::MethodDecl::cast)
                        .find(|d| d.name().is_some_and(|t| t.text_range().start() == pos))
                })
                .and_then(|d| d.return_type())
                .map_or_else(|| TextRange::empty(pos), |t| t.syntax().text_range());
            out.push(
                Diagnostic::error(crate::ecj_messages::INCOMPATIBLE_RETURN_TYPE)
                    .arg(shown(other))
                    .at(Span::new(self.file, range)),
            );
        } else if !m.info.flags.contains(Flags::ABSTRACT) {
            out.push(
                Diagnostic::error(crate::ecj_messages::INHERITED_INCOMPATIBLE_RETURN_TYPE)
                    .arg(format!("{}, {}", shown(other), shown(m)))
                    .at(Span::new(self.file, self.ecj_name_range())),
            );
        }
    }

    fn override_error(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        key: MessageKey,
        frag: String,
        extra: Vec<String>,
    ) {
        let mut d = Diagnostic::error(key).at(Span::new(self.file, TextRange::empty(pos)));
        d.args = vec![frag];
        d.args.extend(extra);
        out.push(d);
    }

    fn is_unchecked(&self, t: &Type) -> bool {
        let syms = self.syms;
        self.types
            .is_subtype(t, &Type::class(syms.runtime_exception))
            || self.types.is_subtype(t, &Type::class(syms.error))
    }

    fn check_override_pair(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        other: &Meth<'_>,
    ) {
        let mf = m.info.flags;
        let of = other.info.flags;
        if mf.intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
            || of.contains(Flags::SYNTHETIC)
        {
            return;
        }
        if mf.contains(Flags::STATIC) && !of.contains(Flags::STATIC) {
            let frag = self.cannot_override(m, other, false);
            self.override_error(out, pos, messages::OVERRIDE_STATIC, frag, vec![]);
            return;
        }
        if of.contains(Flags::FINAL) || (!mf.contains(Flags::STATIC) && of.contains(Flags::STATIC))
        {
            let mut set = Vec::new();
            if of.contains(Flags::STATIC) {
                set.push("static");
            }
            if of.contains(Flags::FINAL) {
                set.push("final");
            }
            let frag = self.cannot_override(m, other, false);
            self.override_error(out, pos, messages::OVERRIDE_METH, frag, vec![set.join(" ")]);
            return;
        }
        if protection(mf) > protection(of) {
            let was = if of.contains(Flags::PUBLIC) {
                "public"
            } else if of.contains(Flags::PROTECTED) {
                "protected"
            } else if of.contains(Flags::PRIVATE) {
                "private"
            } else {
                "package"
            };
            let frag = self.cannot_override(m, other, false);
            self.override_error(
                out,
                pos,
                messages::OVERRIDE_WEAKER_ACCESS,
                frag,
                vec![was.to_string()],
            );
            return;
        }
        let (ok, unchecked, mres, ores) = self.result_check_warned(m, other);
        if ok && unchecked {
            let verb = if !self.is_interface_class(other.owner) || self.is_interface_class(m.owner)
            {
                "overrides"
            } else {
                "implements"
            };
            let signature = |x: &Meth<'_>| {
                x.info
                    .type_params
                    .iter()
                    .map(|v| Type::TypeVar(*v))
                    .chain(x.info.params.iter().cloned())
                    .chain([x.info.ret.clone()])
                    .collect::<Vec<Type>>()
            };
            let mut where_types = signature(m);
            where_types.extend(signature(other));
            where_types.push(mres.clone());
            where_types.push(ores.clone());
            let (frag, shown_mres, shown_ores, where_clause) =
                self.types.with_distinct_type_vars(&where_types, || {
                    (
                        format!(
                            "{} in {} {verb} {} in {}",
                            self.method_desc(m),
                            self.owner_name(m.owner),
                            self.method_desc(other),
                            self.owner_name(other.owner)
                        ),
                        self.types.display(&mres),
                        self.types.display(&ores),
                        crate::attr::Attr::new(self, false).where_clause(&where_types),
                    )
                });
            out.push(
                Diagnostic::warning(crate::lint_messages::OVERRIDE_UNCHECKED_RET)
                    .arg(frag)
                    .arg(shown_mres)
                    .arg(shown_ores)
                    .arg(m.info.name.to_string())
                    .arg(self.types.display_list(&m.info.params))
                    .arg(self.ecj_owner_name(m.owner))
                    .arg(self.ecj_owner_name(other.owner))
                    .arg(where_clause)
                    .arg(self.types.display(&m.info.ret))
                    .arg(self.types.display(&other.info.ret))
                    .lint("unchecked")
                    .at(Span::new(self.file, TextRange::empty(pos))),
            );
        }
        if !ok && self.sources.options.ecj.active {
            self.ecj_incompatible_return(out, pos, m, other);
            return;
        }
        if !ok {
            let hide = mf.contains(Flags::STATIC) && of.contains(Flags::STATIC);
            let frag = self.cannot_override(m, other, hide);
            self.override_error(
                out,
                pos,
                messages::OVERRIDE_INCOMPATIBLE_RET,
                frag,
                vec![self.types.display(&mres), self.types.display(&ores)],
            );
            return;
        }
        let othrown = self.erased(&other.info.throws);
        let unhandled: Vec<Type> = self
            .erased(&m.info.throws)
            .into_iter()
            .filter(|t| {
                !matches!(t, Type::TypeVar(_))
                    && !self.is_unchecked(t)
                    && !othrown.iter().any(|o| self.types.is_subtype(t, o))
            })
            .collect();
        if let Some(t) = unhandled.last() {
            let frag = self.cannot_override(m, other, false);
            self.override_error(
                out,
                pos,
                messages::OVERRIDE_METH_DOESNT_THROW,
                frag,
                vec![self.types.display(t)],
            );
            return;
        }
        if let Some(mt) = self.types.mt {
            let origin = mt.declared_type(self.class);
            let mtype = mt.method_type(
                &origin,
                MethodId {
                    class: m.owner,
                    index: m.index as u32,
                },
            );
            let otype = mt.method_type(
                &origin,
                MethodId {
                    class: other.owner,
                    index: other.index as u32,
                },
            );
            let (mvars, ovars) = (mtype.tvar_types(), otype.tvar_types());
            let othrown: Vec<Type> = otype
                .throws
                .iter()
                .map(|t| {
                    if mvars.len() == ovars.len() {
                        mt.subst(t, &ovars, &mvars)
                    } else {
                        t.clone()
                    }
                })
                .collect();
            let unhandled =
                mtype.throws.iter().rev().find(|t| {
                    !self.is_unchecked(t) && !othrown.iter().any(|o| mt.is_subtype(t, o))
                });
            if let Some(t) = unhandled.filter(|_| !self.sources.options.ecj.active) {
                let frag = self.cannot_override(m, other, false);
                out.push(
                    Diagnostic::warning(crate::lint_messages::OVERRIDE_UNCHECKED_THROWN)
                        .arg(frag)
                        .arg(self.types.display(t))
                        .lint("unchecked")
                        .at(Span::new(self.file, TextRange::empty(pos))),
                );
            }
        }
        self.override_lints(out, pos, m, other);
    }

    fn override_lints(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        other: &Meth<'_>,
    ) {
        let at = Span::new(self.file, TextRange::empty(pos));
        let mf = m.info.flags;
        let of = other.info.flags;
        if mf.contains(Flags::VARARGS) != of.contains(Flags::VARARGS) {
            let desc = |x: &Meth<'_>| self.method_desc(x);
            let verb = if self.is_interface_class(other.owner) && !self.is_interface_class(m.owner)
            {
                "implements"
            } else {
                "overrides"
            };
            let frag = format!(
                "{} in {} {verb} {} in {}",
                desc(m),
                self.owner_name(m.owner),
                desc(other),
                self.owner_name(other.owner)
            );
            let key = if mf.contains(Flags::VARARGS) {
                crate::lint_messages::OVERRIDE_VARARGS_MISSING
            } else {
                crate::lint_messages::OVERRIDE_VARARGS_EXTRA
            };
            let d = Diagnostic::warning(key).arg(frag).at(at);
            if self.sources.options.javac >= 25 {
                out.push(d.lint("overrides"));
            } else {
                let bit = crate::lint::category_bit("overrides");
                if self.sources.options.lints & bit != 0 {
                    let green = &self.sources.files[self.sources.classes()[self.index].file].green;
                    let suppressed = crate::lint::suppression_ranges(green)
                        .iter()
                        .any(|(r, set)| set & bit != 0 && (r.start() == pos || r.contains(pos)));
                    if !suppressed {
                        out.push(d);
                    }
                }
            }
        }
        let removal = of.contains(Flags::DEPRECATED_REMOVAL);
        let deprecated = of.contains(Flags::DEPRECATED)
            && !mf.intersects(Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0));
        if !(removal || deprecated)
            || self.outermost_class(m.owner) == self.outermost_class(other.owner)
            || self.deprecated_override_ignorable(other)
        {
            return;
        }
        let (key, category) = if removal {
            (messages::HAS_BEEN_DEPRECATED_FOR_REMOVAL, "removal")
        } else {
            (messages::HAS_BEEN_DEPRECATED, "deprecation")
        };
        out.push(
            Diagnostic::warning(key)
                .arg(self.method_desc(other))
                .arg(self.types.class_symbol(other.owner))
                .lint(category)
                .at(at),
        );
    }

    fn outermost_class(&self, class: ClassId) -> ClassId {
        let mut c = class;
        for _ in 0..64 {
            match self.model.complete(c).map(|i| i.nesting) {
                Ok(merapi_model::Nesting::Member { outer }) => c = outer,
                Ok(
                    merapi_model::Nesting::Local { enclosing }
                    | merapi_model::Nesting::Anonymous { enclosing },
                ) => c = enclosing,
                _ => break,
            }
        }
        c
    }

    fn deprecated_override_ignorable(&self, other: &Meth<'_>) -> bool {
        let Some(st) = self.info.superclass_id() else {
            return true;
        };
        let stimpl = self.implementation(other, st);
        if self.is_interface_class(other.owner) {
            if self.direct_interfaces(self.class).contains(&other.owner) {
                false
            } else {
                stimpl.is_some()
            }
        } else {
            !stimpl.is_some_and(|i| i.owner == other.owner && std::ptr::eq(i.info, other.info))
        }
    }

    pub fn dimension_limits(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let mut report = |pos: TextSize| {
            out.push(
                Diagnostic::error(messages::LIMIT_DIMENSIONS)
                    .at(Span::new(self.file, TextRange::empty(pos))),
            );
        };
        for (i, f) in self.info.fields.iter().enumerate() {
            if array_dims(&f.ty) > 255
                && let Some(pos) = self.field_pos(i)
            {
                report(pos);
            }
        }
        for (i, m) in self.info.methods.iter().enumerate() {
            let Some(pos) = self.method_pos(i) else {
                continue;
            };
            let erased = |t: &Type| t.erasure(self.model);
            if array_dims(&erased(&m.ret)) > 255
                || m.params.iter().any(|p| array_dims(&erased(p)) > 255)
            {
                report(pos);
            }
        }
        out
    }

    fn method_pos(&self, index: usize) -> Option<TextSize> {
        let MethodSource::Declared { member } = *self.header.methods.get(index)? else {
            return None;
        };
        let m = self.members().get(member)?;
        match m {
            ast::Member::MethodDecl(d) => d.name().map(|t| t.text_range().start()),
            ast::Member::ConstructorDecl(d) => d.name().map(|t| t.text_range().start()),
            _ => None,
        }
    }

    fn ecj_name_range(&self) -> TextRange {
        self.sources
            .class_node(self.index)
            .and_then(|n| ecj_type_name_range(&n))
            .unwrap_or_else(|| TextRange::empty(self.class_pos()))
    }

    fn class_pos(&self) -> TextSize {
        self.sources.class_pos(self.index)
    }

    fn owner_name(&self, class: ClassId) -> String {
        self.types.class_display(class)
    }

    fn ecj_owner_name(&self, class: ClassId) -> String {
        match self.model.complete(class) {
            Ok(info) if matches!(info.nesting, merapi_model::Nesting::Anonymous { .. }) => {
                let base = info
                    .interfaces
                    .first()
                    .or(info.superclass.as_ref())
                    .map(|t| self.types.display(t))
                    .unwrap_or_default();
                format!("new {base}(){{}}")
            }
            Ok(info)
                if matches!(info.nesting, merapi_model::Nesting::Member { .. })
                    && info
                        .flags
                        .intersects(Flags(Flags::STATIC.0 | Flags::INTERFACE.0)) =>
            {
                let merapi_model::Nesting::Member { outer } = info.nesting else {
                    return String::new();
                };
                format!(
                    "{}.{}",
                    self.ecj_raw_name(outer),
                    self.types.display(&self.types.this_type(class))
                )
            }
            _ => self.types.display(&self.types.this_type(class)),
        }
    }

    fn ecj_raw_name(&self, class: ClassId) -> String {
        match self.model.complete(class).map(|i| i.nesting) {
            Ok(merapi_model::Nesting::Member { outer }) => {
                format!(
                    "{}.{}",
                    self.ecj_raw_name(outer),
                    self.types.simple_name(class)
                )
            }
            _ => self.types.simple_name(class),
        }
    }

    fn superclass_chain(&self, from: ClassId) -> Vec<ClassId> {
        let mut out = Vec::new();
        let mut c = Some(from);
        while let Some(id) = c {
            out.push(id);
            c = self.model.complete(id).ok().and_then(|i| i.superclass_id());
        }
        out
    }

    fn direct_interfaces(&self, c: ClassId) -> Vec<ClassId> {
        self.model
            .complete(c)
            .map(|i| i.interfaces.iter().filter_map(Type::class_id).collect())
            .unwrap_or_default()
    }

    fn implementation<'m>(&'m self, abs: &Meth<'_>, origin: ClassId) -> Option<Meth<'m>> {
        self.implementation_checked(abs, origin, false)
    }

    fn implementation_checked<'m>(
        &'m self,
        abs: &Meth<'_>,
        origin: ClassId,
        check_result: bool,
    ) -> Option<Meth<'m>> {
        for c in self.superclass_chain(origin) {
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            let mut best = None;
            for (index, m) in info.methods.iter().enumerate() {
                if m.flags
                    .intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
                {
                    continue;
                }
                let cand = Meth {
                    owner: c,
                    index,
                    info: m,
                };
                if self.overrides_checked(&cand, abs, origin, check_result) {
                    let concrete = !m.flags.contains(Flags::ABSTRACT);
                    best = Some(cand);
                    if concrete {
                        break;
                    }
                }
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }

    pub fn first_unimplemented_abstract(&self) -> Option<Option<(MethodId, ClassId)>> {
        let mt = self.types.mt?;
        let mut seen = FxHashSet::default();
        Some(self.unimplemented_in(mt, self.class, &mut seen))
    }

    fn unimplemented_in(
        &self,
        mt: &merapi_types::Types<'_>,
        c: ClassId,
        seen: &mut FxHashSet<ClassId>,
    ) -> Option<(MethodId, ClassId)> {
        if !seen.insert(c) {
            return None;
        }
        let info = self.model.complete(c).ok()?;
        if c != self.class
            && !info
                .flags
                .intersects(Flags(Flags::ABSTRACT.0 | Flags::INTERFACE.0))
        {
            return None;
        }
        let kinds = Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0 | Flags::PRIVATE.0);
        for (index, m) in info.methods.iter().enumerate() {
            if m.flags.0 & kinds.0 != Flags::ABSTRACT.0
                || m.flags.contains(Flags::STATIC)
                || is_unentered_synthetic(m)
            {
                continue;
            }
            let abs = Meth {
                owner: c,
                index,
                info: m,
            };
            let implemented = self
                .implementation_checked(&abs, self.class, true)
                .is_some_and(|i| i.id() != abs.id())
                || self.default_provides(mt, &abs);
            if !implemented {
                return Some((abs.id(), c));
            }
        }
        if let Some(sup) = info.superclass_id()
            && let Some(found) = self.unimplemented_in(mt, sup, seen)
        {
            return Some(found);
        }
        for iface in info.interfaces.iter().filter_map(Type::class_id) {
            if let Some(found) = self.unimplemented_in(mt, iface, seen) {
                return Some(found);
            }
        }
        None
    }

    fn default_provides(&self, mt: &merapi_types::Types<'_>, abs: &Meth<'_>) -> bool {
        let Ok(closure) = self.model.self_and_supertypes(self.class) else {
            return false;
        };
        let site = mt.declared_type(self.class);
        let abs_type = mt.method_type(&site, abs.id());
        let origin_interface = self.is_interface_class(self.class);
        let mut candidates = Vec::new();
        for c in closure {
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            for (index, m) in info.methods.iter().enumerate() {
                if m.name != abs.info.name
                    || m.is_constructor()
                    || m.flags.intersects(Flags(
                        Flags::SYNTHETIC.0 | Flags::BRIDGE.0 | Flags::STATIC.0,
                    ))
                {
                    continue;
                }
                let cand = Meth {
                    owner: c,
                    index,
                    info: m,
                };
                if !mt.is_inherited_in(cand.id(), self.class)
                    || !mt.override_equivalent(&mt.method_type(&site, cand.id()), &abs_type)
                {
                    continue;
                }
                if !origin_interface && !self.is_interface_class(c) {
                    return !m.flags.contains(Flags::ABSTRACT)
                        && self.overrides_checked(&cand, abs, self.class, true);
                }
                candidates.push(cand);
            }
        }
        let javac = !self.sources.options.ecj.active;
        candidates.iter().any(|cand| {
            !cand.info.flags.contains(Flags::ABSTRACT)
                && (!javac || self.types.is_subclass(cand.owner, abs.owner))
                && !candidates
                    .iter()
                    .any(|o| o.owner != cand.owner && self.types.is_subclass(o.owner, cand.owner))
                && self.overrides_checked(cand, abs, self.class, true)
        })
    }

    pub fn check_value_supertype(&self) -> Option<Diagnostic> {
        if !self.sources.options.value_classes() || !self.info.flags.contains(Flags::VALUE_CLASS) {
            return None;
        }
        let sup = self.info.superclass_id()?;
        let sinfo = self.model.complete(sup).ok()?;
        if sinfo.is_interface()
            || sinfo.flags.contains(Flags::VALUE_CLASS)
            || self.model.class_name(sup).as_str() == "java/lang/Object"
        {
            return None;
        }
        Some(
            Diagnostic::error(messages::VALUE_TYPE_HAS_IDENTITY_SUPER_TYPE)
                .arg(self.owner_name(self.class))
                .arg(self.owner_name(sup))
                .at(Span::new(self.file, TextRange::empty(self.class_pos()))),
        )
    }

    pub fn check_implementations(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let origin = self.class;
        let origin_interface = self.info.is_interface();
        let Ok(closure) = self.model.self_and_supertypes(origin) else {
            return out;
        };
        for lc in closure {
            let Ok(linfo) = self.model.complete(lc) else {
                continue;
            };
            if !linfo.flags.contains(Flags::ABSTRACT) {
                continue;
            }
            for (index, absm) in linfo.methods.iter().enumerate().rev() {
                if !absm
                    .flags
                    .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
                    || absm.flags.contains(Flags::STATIC)
                    || is_unentered_synthetic(absm)
                {
                    continue;
                }
                let abs = Meth {
                    owner: lc,
                    index,
                    info: absm,
                };
                let Some(imp) = self.implementation(&abs, origin) else {
                    continue;
                };
                if imp.owner == abs.owner && std::ptr::eq(imp.info, abs.info) {
                    continue;
                }
                if self.is_interface_class(imp.owner) != origin_interface
                    || (imp.owner == origin && absm.flags.contains(Flags::DEFAULT))
                {
                    continue;
                }
                let pos = if imp.owner == origin {
                    self.info
                        .methods
                        .iter()
                        .position(|m| std::ptr::eq(m, imp.info))
                        .and_then(|i| self.method_pos(i))
                        .unwrap_or_else(|| self.class_pos())
                } else {
                    self.class_pos()
                };
                self.check_override_pair(&mut out, pos, &imp, &abs);
            }
        }
        out
    }

    pub fn check_synthetic_implementations(
        &self,
        bounds: &[Type],
        pos: TextSize,
    ) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let Some(mt) = self.types.mt else {
            return out;
        };
        let sup = bounds
            .first()
            .and_then(Type::class_id)
            .filter(|&c| !self.is_interface_class(c))
            .unwrap_or(self.syms.object);
        let site = match bounds {
            [one] => one.clone(),
            _ => mt.make_intersection(bounds.to_vec()),
        };
        let closure: Vec<ClassId> = mt
            .closure(&site)
            .iter()
            .filter_map(Type::class_id)
            .collect();
        let chain = self.superclass_chain(sup);
        for lc in closure {
            let Ok(linfo) = self.model.complete(lc) else {
                continue;
            };
            if !linfo.flags.contains(Flags::ABSTRACT) {
                continue;
            }
            for (index, absm) in linfo.methods.iter().enumerate().rev() {
                if !absm
                    .flags
                    .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
                    || absm.flags.contains(Flags::STATIC)
                    || is_unentered_synthetic(absm)
                {
                    continue;
                }
                let abs = Meth {
                    owner: lc,
                    index,
                    info: absm,
                };
                let seen = |m: &Meth<'_>| -> Vec<Type> {
                    m.info
                        .params
                        .iter()
                        .map(|p| mt.member_type_of(&site, m.owner, p, false))
                        .collect()
                };
                let abs_params = seen(&abs);
                let abs_erased = mt.erasure_all(&abs_params);
                let imp = chain.iter().find_map(|&c| {
                    let info = self.model.complete(c).ok()?;
                    info.methods.iter().enumerate().find_map(|(index, m)| {
                        let cand = Meth {
                            owner: c,
                            index,
                            info: m,
                        };
                        (m.name == absm.name
                            && !m.is_constructor()
                            && !m.is_static_init()
                            && !m.flags.intersects(Flags(
                                Flags::SYNTHETIC.0 | Flags::BRIDGE.0 | Flags::ABSTRACT.0,
                            ))
                            && !m.flags.contains(Flags::PRIVATE)
                            && (c == sup || self.is_member_of(&cand, sup))
                            && {
                                let params = seen(&cand);
                                params == abs_params || params == abs_erased
                            })
                        .then_some(cand)
                    })
                });
                let Some(imp) = imp else {
                    continue;
                };
                if imp.owner == abs.owner && std::ptr::eq(imp.info, abs.info) {
                    continue;
                }
                self.check_override_pair(&mut out, pos, &imp, &abs);
            }
        }
        out
    }

    pub fn check_type_param_bounds(
        &self,
        vars: &[TypeVarId],
        decl: &SyntaxNode,
    ) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        if self.syms.ecj {
            return out;
        }
        let Some(params) = decl.children().find(|n| n.kind() == TYPE_PARAMETERS) else {
            return out;
        };
        for (&var, param) in vars
            .iter()
            .zip(params.children().filter(|n| n.kind() == TYPE_PARAMETER))
        {
            let Some(info) = self.model.type_var_info(var) else {
                continue;
            };
            if matches!(info.class_bound, Some(Type::TypeVar(_)))
                || info.class_bound.iter().count() + info.interface_bounds.len() < 2
            {
                continue;
            }
            let bounds: Vec<Type> = info
                .class_bound
                .iter()
                .chain(info.interface_bounds.iter())
                .cloned()
                .collect();
            out.extend(self.check_synthetic_implementations(&bounds, crate::attr::start(&param)));
        }
        out
    }

    pub fn check_compatible_supertypes(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let Some(mt) = self.types.mt else {
            return out;
        };
        let site = mt.declared_type(self.class);
        let mut supertypes: Vec<Type> = mt.interfaces(&site);
        if let Some(sup) = mt.supertype(&site)
            && let Some(c) = sup.class_id()
            && self
                .model
                .complete(c)
                .is_ok_and(|i| i.flags.contains(Flags::ABSTRACT))
        {
            supertypes.insert(0, sup);
        }
        for l in 0..supertypes.len() {
            let parameterized = matches!(&supertypes[l], Type::Class(c) if !c.args.is_empty());
            if parameterized
                && !self.compatible_abstracts(
                    mt,
                    &mut out,
                    &supertypes[l],
                    &supertypes[l],
                    &site,
                    None,
                    &supertypes,
                )
            {
                return out;
            }
            for m in 0..l {
                if !self.compatible_abstracts(
                    mt,
                    &mut out,
                    &supertypes[l],
                    &supertypes[m],
                    &site,
                    None,
                    &supertypes,
                ) {
                    return out;
                }
            }
        }
        self.check_compatible_concretes(mt, &mut out, &site);
        out
    }

    fn check_compatible_concretes(
        &self,
        mt: &merapi_types::Types<'_>,
        out: &mut Vec<Diagnostic>,
        site: &Type,
    ) {
        let Some(sup) = mt.supertype(site).filter(|t| matches!(t, Type::Class(_))) else {
            return;
        };
        let mut chain = Vec::new();
        let mut cur = Some(sup.clone());
        while let Some(t @ Type::Class(_)) = cur {
            cur = mt.supertype(&t);
            chain.push(t);
        }
        let generic = chain
            .iter()
            .take_while(|t| t.class_id().is_some_and(|c| !mt.formals(c).is_empty()))
            .count();
        if generic == 0 {
            return;
        }
        let skip = Flags(Flags::STATIC.0 | Flags::SYNTHETIC.0 | Flags::BRIDGE.0);
        let members: Vec<(usize, MethodId, &MethodInfo)> = chain
            .iter()
            .enumerate()
            .flat_map(|(k, t)| {
                t.class_id()
                    .map(|c| self.method_ids(c))
                    .unwrap_or_default()
                    .into_iter()
                    .rev()
                    .filter(|(_, m)| {
                        !m.flags.intersects(skip) && !m.is_constructor() && !m.is_static_init()
                    })
                    .map(move |(id, m)| (k, id, m))
            })
            .collect();
        let cache: std::cell::RefCell<rustc_hash::FxHashMap<MethodId, bool>> = Default::default();
        let inherited_impl = |id: MethodId, m: &MethodInfo| -> bool {
            if let Some(&known) = cache.borrow().get(&id) {
                return known;
            }
            let meth = Meth {
                owner: id.class,
                index: id.index as usize,
                info: m,
            };
            let known = mt.is_inherited_in(id, self.class)
                && self
                    .implementation_checked(&meth, self.class, true)
                    .is_some_and(|imp| imp.owner == id.class && std::ptr::eq(imp.info, m));
            cache.borrow_mut().insert(id, known);
            known
        };
        let mut by_name: rustc_hash::FxHashMap<(Symbol, usize), Vec<usize>> = Default::default();
        for (i, (_, _, m)) in members.iter().enumerate() {
            by_name.entry((m.name, m.params.len())).or_default().push(i);
        }
        let mut member_types: Vec<Option<MethodType>> = vec![None; members.len()];
        let mut conflicts: Vec<(usize, usize)> = Vec::new();
        for (i, &(k1, id1, s1)) in members.iter().enumerate() {
            if k1 >= generic {
                break;
            }
            let Some(same) = by_name
                .get(&(s1.name, s1.params.len()))
                .filter(|v| v.len() > 1)
            else {
                continue;
            };
            let st1 = member_types[i].get_or_insert_with(|| mt.method_type(&chain[k1], id1));
            if mt.declared_method_type(id1).is_some_and(|d| &d == st1) || !inherited_impl(id1, s1) {
                continue;
            }
            for &j in same {
                if j == i {
                    continue;
                }
                let (k2, id2, s2) = members[j];
                member_types[j].get_or_insert_with(|| mt.method_type(&chain[k2], id2));
                let (Some(st1), Some(st2)) = (&member_types[i], &member_types[j]) else {
                    continue;
                };
                if mt.override_equivalent(st1, st2) && inherited_impl(id2, s2) {
                    conflicts.push((i, j));
                }
            }
        }
        if self.syms.ecj {
            let mut pairs: Vec<(usize, usize)> = conflicts
                .iter()
                .map(|&(i, j)| (i.min(j), i.max(j)))
                .collect();
            pairs.sort_unstable();
            pairs.dedup();
            conflicts = pairs;
        }
        let at = self
            .sources
            .class_node(self.index)
            .filter(|_| self.syms.ecj)
            .and_then(ast::TypeDecl::cast)
            .and_then(|d| crate::enter::decl_name(&d))
            .map_or(TextRange::empty(self.class_pos()), |t| t.text_range());
        let params = |m: &MethodInfo| {
            m.params
                .iter()
                .map(|t| self.types.display(t))
                .collect::<Vec<_>>()
                .join(", ")
        };
        for (i, j) in conflicts {
            let (k1, id1, s1) = members[i];
            let (k2, id2, s2) = members[j];
            let m1 = Meth {
                owner: id1.class,
                index: id1.index as usize,
                info: s1,
            };
            let m2 = Meth {
                owner: id2.class,
                index: id2.index as usize,
                info: s2,
            };
            let key = if self.syms.ecj && k1 == k2 {
                messages::CONCRETE_INHERITANCE_CONFLICT_SAME_TYPE
            } else {
                messages::CONCRETE_INHERITANCE_CONFLICT
            };
            out.push(
                Diagnostic::error(key)
                    .arg(self.method_desc(&m1))
                    .arg(self.types.display(&chain[k1]))
                    .arg(self.method_desc(&m2))
                    .arg(self.types.display(&chain[k2]))
                    .arg(self.types.display(&sup))
                    .arg(s1.name.to_string())
                    .arg(params(s1))
                    .arg(params(s2))
                    .at(Span::new(self.file, at)),
            );
        }
    }

    fn type_closure(
        &self,
        mt: &merapi_types::Types<'_>,
        t: &Type,
        skip: &[(ClassId, Type)],
        map: &mut Vec<(ClassId, Type)>,
    ) {
        let Some(c) = t.class_id() else {
            return;
        };
        if !matches!(t, Type::Class(_))
            || skip.iter().any(|(k, _)| *k == c)
            || map.iter().any(|(k, _)| *k == c)
        {
            return;
        }
        map.push((c, t.clone()));
        if let Some(sup) = mt.supertype(t) {
            self.type_closure(mt, &sup, skip, map);
        }
        for i in mt.interfaces(t) {
            self.type_closure(mt, &i, skip, map);
        }
    }

    pub fn intersection_conflicts(&self, bounds: &[Type], name: TextRange) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let Some(mt) = self.types.mt else {
            return out;
        };
        if bounds.len() < 2 {
            return out;
        }
        let site = Type::Error;
        let ecj = self.sources.options.ecj.active;
        let bound = |t: &Type| if ecj { t.clone() } else { mt.capture(t) };
        for l in 0..bounds.len() {
            for m in 0..l {
                if !self.compatible_abstracts(
                    mt,
                    &mut out,
                    &bound(&bounds[l]),
                    &bound(&bounds[m]),
                    &site,
                    Some(name),
                    bounds,
                ) {
                    return out;
                }
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn compatible_abstracts(
        &self,
        mt: &merapi_types::Types<'_>,
        out: &mut Vec<Diagnostic>,
        t1: &Type,
        t2: &Type,
        site: &Type,
        compound: Option<TextRange>,
        roots: &[Type],
    ) -> bool {
        let mut closure1 = Vec::new();
        self.type_closure(mt, t1, &[], &mut closure1);
        let closure2 = if t1 == t2 {
            closure1.clone()
        } else {
            let mut c2 = Vec::new();
            self.type_closure(mt, t2, &closure1, &mut c2);
            c2
        };
        for (_, t3) in &closure1 {
            for (_, t4) in &closure2 {
                if self.direct_incompatibility(mt, out, t3, t4, site, compound, roots) {
                    return false;
                }
            }
        }
        true
    }

    fn method_ids(&self, c: ClassId) -> Vec<(MethodId, &MethodInfo)> {
        let Ok(info) = self.model.complete(c) else {
            return Vec::new();
        };
        info.methods
            .iter()
            .enumerate()
            .map(|(i, m)| {
                (
                    MethodId {
                        class: c,
                        index: i as u32,
                    },
                    m,
                )
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn direct_incompatibility(
        &self,
        mt: &merapi_types::Types<'_>,
        out: &mut Vec<Diagnostic>,
        t1: &Type,
        t2: &Type,
        site: &Type,
        compound: Option<TextRange>,
        roots: &[Type],
    ) -> bool {
        let pos = compound.map_or_else(|| self.class_pos(), |r| r.start());
        let common = |id1, id2, st1: &MethodType, st2: &MethodType| {
            compound.is_none() && self.common_overrider(mt, id1, id2, st1, st2, site)
        };
        let (Some(c1), Some(c2)) = (t1.class_id(), t2.class_id()) else {
            return false;
        };
        let usable = |id: MethodId, m: &MethodInfo| {
            !m.is_constructor()
                && !m.is_static_init()
                && !m.flags.contains(Flags::SYNTHETIC)
                && if compound.is_some() {
                    !m.flags.contains(Flags::PRIVATE)
                        && !(m.flags.contains(Flags::STATIC)
                            && self
                                .model
                                .complete(id.class)
                                .is_ok_and(|i| i.is_interface()))
                } else {
                    mt.is_inherited_in(id, self.class)
                }
        };
        for (id1, s1) in self.method_ids(c1) {
            if !usable(id1, s1) {
                continue;
            }
            let abs = Meth {
                owner: c1,
                index: id1.index as usize,
                info: s1,
            };
            if compound.is_none()
                && let Some(imp) = self.implementation(&abs, self.class)
                && !imp.info.flags.contains(Flags::ABSTRACT)
            {
                continue;
            }
            let st1 = mt.method_type(t1, id1);
            for (id2, s2) in self.method_ids(c2) {
                if id1 == id2 || s2.name != s1.name || !usable(id2, s2) {
                    continue;
                }
                let st2 = mt.method_type(t2, id2);
                if !mt.override_equivalent(&st1, &st2) {
                    let erased1: Vec<Type> =
                        s1.params.iter().map(|p| p.erasure(self.model)).collect();
                    let erased2: Vec<Type> =
                        s2.params.iter().map(|p| p.erasure(self.model)).collect();
                    if erased1 != erased2 || common(id1, id2, &st1, &st2) {
                        continue;
                    }
                    let p1 = mt
                        .method_type(if compound.is_some() { t1 } else { site }, id1)
                        .params;
                    let p2 = mt
                        .method_type(if compound.is_some() { t2 } else { site }, id2)
                        .params;
                    out.push(
                        Diagnostic::error(messages::NAME_CLASH_SAME_ERASURE_NO_OVERRIDE)
                            .arg(s1.name.to_string())
                            .arg(self.types.display_list(&p1))
                            .arg(self.types.class_display(c1))
                            .arg(s2.name.to_string())
                            .arg(self.types.display_list(&p2))
                            .arg(self.types.class_display(c2))
                            .at(Span::new(self.file, TextRange::empty(pos))),
                    );
                    return true;
                }
                let rt1 = mt.wild_upper_bound(&st1.ret);
                let rt2 =
                    mt.wild_upper_bound(&mt.subst(&st2.ret, &st2.tvar_types(), &st1.tvar_types()));
                let refs = !rt1.is_primitive()
                    && !matches!(rt1, Type::Void)
                    && !rt2.is_primitive()
                    && !matches!(rt2, Type::Void);
                let compat = mt.is_same_type(&rt1, &rt2)
                    || (refs
                        && (mt.covariant_return_type(&rt1, &rt2, &mut Warner::new())
                            || mt.covariant_return_type(&rt2, &rt1, &mut Warner::new())))
                    || common(id1, id2, &st1, &st2);
                if compat {
                    continue;
                }
                if self.sources.options.ecj.active && !mt.is_same_type(t1, t2) {
                    if compound.is_none()
                        && (s1.flags.contains(Flags::DEFAULT) || s2.flags.contains(Flags::DEFAULT))
                        && (!self.info.flags.contains(Flags::ABSTRACT)
                            || !self.ecj_class_trumps(
                                mt,
                                if s1.flags.contains(Flags::DEFAULT) {
                                    id1
                                } else {
                                    id2
                                },
                            ))
                    {
                        continue;
                    }
                    let range = compound.unwrap_or_else(|| self.ecj_name_range());
                    out.push(
                        Diagnostic::error(crate::ecj_messages::INHERITED_INCOMPATIBLE_RETURN_TYPE)
                            .arg(self.ecj_inherited_list(mt, roots, s1.name, &st1))
                            .at(Span::new(self.file, range)),
                    );
                    return true;
                }
                let params = self.types.display_list(&st2.params);
                let at = Span::new(self.file, TextRange::empty(pos));
                let d = if mt.is_same_type(t1, t2) {
                    Diagnostic::error(messages::INCOMPATIBLE_DIFF_RET_SAME_TYPE)
                        .arg(self.types.display(t1))
                        .arg(s2.name.to_string())
                        .arg(params)
                } else {
                    Diagnostic::error(messages::TYPES_INCOMPATIBLE)
                        .arg(self.types.display(t1))
                        .arg(self.types.display(t2))
                        .arg(format!(
                            "both define {}({}), but with unrelated return types",
                            s2.name, params
                        ))
                };
                out.push(d.at(at));
                return true;
            }
        }
        false
    }

    fn common_overrider(
        &self,
        mt: &merapi_types::Types<'_>,
        id1: MethodId,
        id2: MethodId,
        st1: &MethodType,
        st2: &MethodType,
        site: &Type,
    ) -> bool {
        let mut closure = Vec::new();
        self.type_closure(mt, site, &[], &mut closure);
        let name = self
            .method_ids(id1.class)
            .into_iter()
            .find(|(id, _)| *id == id1)
            .map(|(_, m)| m.name);
        for (c, _) in &closure {
            for (id3, s3) in self.method_ids(*c) {
                if id3 == id1
                    || id3 == id2
                    || Some(s3.name) != name
                    || s3.is_constructor()
                    || s3
                        .flags
                        .intersects(Flags(Flags::BRIDGE.0 | Flags::SYNTHETIC.0))
                {
                    continue;
                }
                let st3 = mt.method_type(site, id3);
                if mt.override_equivalent(&st3, st1)
                    && mt.override_equivalent(&st3, st2)
                    && mt.return_type_substitutable(&st3, st1)
                    && mt.return_type_substitutable(&st3, st2)
                {
                    return true;
                }
            }
        }
        false
    }

    fn ecj_inherited_list(
        &self,
        mt: &merapi_types::Types<'_>,
        roots: &[Type],
        name: Symbol,
        sig: &MethodType,
    ) -> String {
        let mut closure = Vec::new();
        for r in roots {
            self.type_closure(mt, r, &[], &mut closure);
        }
        let mut found: Vec<(ClassId, bool, String)> = Vec::new();
        let mut ids: Vec<MethodId> = Vec::new();
        for (c, t) in &closure {
            for (id, m) in self.method_ids(*c) {
                if ids.contains(&id) {
                    continue;
                }
                ids.push(id);
                if m.name != name
                    || m.is_constructor()
                    || m.flags.intersects(Flags(
                        Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::SYNTHETIC.0 | Flags::BRIDGE.0,
                    ))
                {
                    continue;
                }
                let st = mt.method_type(t, id);
                if !mt.override_equivalent(&st, sig) {
                    continue;
                }
                let params = st
                    .params
                    .iter()
                    .map(|p| self.types.display(p))
                    .collect::<Vec<_>>()
                    .join(", ");
                found.push((
                    *c,
                    m.flags.contains(Flags::DEFAULT),
                    format!("{}.{}({})", self.types.display(t), name, params),
                ));
            }
        }
        let kept: Vec<&(ClassId, bool, String)> = found
            .iter()
            .filter(|(c, _, _)| {
                !found
                    .iter()
                    .any(|(d, _, _)| d != c && self.types.is_subclass(*d, *c))
            })
            .collect();
        let order = self.ecj_interface_order(mt, roots);
        let rank = |c: ClassId| order.iter().position(|&x| x == c).unwrap_or(usize::MAX);
        let mut array: Vec<&(ClassId, bool, String)> = kept
            .iter()
            .filter(|(c, _, _)| !self.is_interface_class(*c))
            .copied()
            .collect();
        let mut ifaces: Vec<&(ClassId, bool, String)> = kept
            .iter()
            .filter(|(c, _, _)| self.is_interface_class(*c))
            .copied()
            .collect();
        ifaces.sort_by_key(|(c, _, _)| std::cmp::Reverse(rank(*c)));
        array.extend(ifaces);
        array.sort_by_key(|(_, default, _)| !*default);
        array
            .iter()
            .rev()
            .map(|(_, _, s)| s.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn ecj_interface_order(&self, mt: &merapi_types::Types<'_>, roots: &[Type]) -> Vec<ClassId> {
        let mut order = Vec::new();
        for pass_interfaces in [true, false] {
            for r in roots {
                let Some(c) = r.class_id() else {
                    continue;
                };
                if self.is_interface_class(c) != pass_interfaces {
                    continue;
                }
                let mut closure = Vec::new();
                self.type_closure(mt, r, &[], &mut closure);
                for (k, _) in closure {
                    if self.is_interface_class(k) && !order.contains(&k) {
                        order.push(k);
                    }
                }
            }
        }
        order
    }

    fn ecj_default_clash(
        &self,
        mt: &merapi_types::Types<'_>,
        site: &Type,
        name: Symbol,
        s1: MethodId,
        s2: MethodId,
        both_default: bool,
    ) -> Option<Diagnostic> {
        let at = Span::new(self.file, self.ecj_name_range());
        let owner = |c: ClassId| {
            mt.as_super(site, c)
                .map_or_else(|| self.types.class_display(c), |t| self.types.display(&t))
        };
        let shown = |id: MethodId| {
            self.model
                .method(id)
                .map(|m| {
                    m.params
                        .iter()
                        .map(|p| self.types.display(p))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default()
        };
        if both_default {
            let mut roots: Vec<Type> = mt.supertype(site).into_iter().collect();
            roots.extend(mt.interfaces(site));
            let order = self.ecj_interface_order(mt, &roots);
            let rank = |c: ClassId| order.iter().position(|&x| x == c).unwrap_or(usize::MAX);
            let (a, b) = if rank(s1.class) > rank(s2.class) {
                (s1, s2)
            } else {
                (s2, s1)
            };
            return Some(
                Diagnostic::error(crate::ecj_messages::DUPLICATE_INHERITED_DEFAULT_METHODS)
                    .arg(name.to_string())
                    .arg(shown(a))
                    .arg(shown(b))
                    .arg(owner(a.class))
                    .arg(owner(b.class))
                    .at(at),
            );
        }
        let generic_params = self.model.complete(s1.class).is_ok_and(|info| {
            !info.type_params.is_empty()
                && self.model.method(s1).is_some_and(|m| {
                    m.params
                        .iter()
                        .any(|p| info.type_params.iter().any(|v| mentions_type_var(p, *v)))
                })
        });
        if generic_params {
            return None;
        }
        Some(
            Diagnostic::error(crate::ecj_messages::INHERITED_DEFAULT_CONFLICTS_WITH_OTHER)
                .arg(format!("{}({})", name, shown(s1)))
                .arg(owner(s1.class))
                .arg(owner(s2.class))
                .at(at),
        )
    }

    pub fn check_default_method_clashes(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let Some(mt) = self.types.mt else {
            return out;
        };
        let site = mt.declared_type(self.class);
        let site_interface = self.info.is_interface();
        let members = self.clash_members(mt);
        let mut reported: Vec<(Symbol, Vec<Type>)> = Vec::new();
        let order = self.closure_order();
        let rank = |c: ClassId| order.iter().position(|&x| x == c).unwrap_or(usize::MAX);
        let ecj = self.sources.options.ecj.active;
        if ecj && self.ecj_skips_inherited() {
            return out;
        }
        for &(name, id, info) in members {
            if !info.flags.contains(Flags::DEFAULT) || info.is_constructor() {
                continue;
            }
            let mty = mt.method_type(&site, id);
            let mut cands: Vec<(MethodId, &MethodInfo)> = Vec::new();
            let mut class_wins = false;
            let mut ordered: Vec<(Symbol, MethodId, &MethodInfo)> = members
                .iter()
                .filter(|&&(n, _, _)| n == name)
                .copied()
                .collect();
            ordered.sort_by_key(|&(_, c, _)| rank(c.class));
            for (_, cid, cinfo) in ordered {
                let cty = mt.method_type(&site, cid);
                if !mt.override_equivalent(&cty, &mty) {
                    continue;
                }
                if !site_interface && !self.is_interface_class(cid.class) {
                    class_wins = true;
                    break;
                }
                if !cands.iter().any(|(c, _)| *c == cid) {
                    cands.push((cid, cinfo));
                }
            }
            if class_wins || cands.len() < 2 {
                continue;
            }
            let pruned: Vec<(MethodId, &MethodInfo)> = cands
                .iter()
                .filter(|(c1, _)| {
                    !cands.iter().any(|(c2, _)| {
                        c2.class != c1.class && self.types.is_subclass(c2.class, c1.class)
                    })
                })
                .copied()
                .collect();
            if pruned.len() < 2 {
                continue;
            }
            let mut defaults = Vec::new();
            let mut abstracts = Vec::new();
            for (cid, cinfo) in &pruned {
                if cinfo.flags.contains(Flags::DEFAULT) {
                    defaults.push(*cid);
                } else if cinfo.flags.contains(Flags::ABSTRACT) {
                    abstracts.push(*cid);
                }
                if defaults.is_empty() || defaults.len() + abstracts.len() < 2 {
                    continue;
                }
                let s1 = defaults[0];
                let (s2, verb) = if defaults.len() > 1 {
                    (defaults[1], "unrelated defaults")
                } else {
                    (abstracts[0], "abstract and default")
                };
                let key = (name, mty.params.to_vec());
                if ecj {
                    if !reported.contains(&key)
                        && let Some(d) =
                            self.ecj_default_clash(mt, &site, name, s1, s2, defaults.len() > 1)
                    {
                        reported.push(key);
                        out.push(d);
                    }
                } else if !reported.contains(&key) {
                    reported.push(key);
                    let kind = if self.info.flags.contains(Flags::ANNOTATION) {
                        self.types.kind_name(self.class)
                    } else {
                        self.types.symbol_kind_name(self.class)
                    };
                    let frag = format!(
                        "{} {} inherits {} for {}({}) from types {} and {}",
                        kind,
                        self.types.display(&site),
                        verb,
                        name,
                        self.types.display_list(&mty.params),
                        self.types.class_display(s1.class),
                        self.types.class_display(s2.class)
                    );
                    out.push(
                        Diagnostic::error(messages::TYPES_INCOMPATIBLE)
                            .arg(self.types.display(&mt.declared_type(s1.class)))
                            .arg(self.types.display(&mt.declared_type(s2.class)))
                            .arg(frag)
                            .at(Span::new(self.file, TextRange::empty(self.class_pos()))),
                    );
                }
                break;
            }
        }
        out
    }

    fn ecj_skips_inherited(&self) -> bool {
        if self.info.is_interface()
            || self.info.flags.contains(Flags::ABSTRACT)
            || !self.info.interfaces.is_empty()
        {
            return false;
        }
        match &self.info.superclass {
            Some(sup @ Type::Class(c)) => {
                !parameterized(sup)
                    && !self
                        .model
                        .complete(c.class)
                        .is_ok_and(|i| i.flags.contains(Flags::ABSTRACT))
            }
            _ => true,
        }
    }

    fn ecj_class_trumps(&self, mt: &merapi_types::Types<'_>, default: MethodId) -> bool {
        let Some(info) = self.model.method(default) else {
            return false;
        };
        let site = mt.declared_type(self.class);
        let wanted = mt.method_type(&site, default);
        for c in self.superclass_chain(self.class).into_iter().skip(1) {
            for (id, m) in self.method_ids(c) {
                if m.name != info.name
                    || m.is_constructor()
                    || m.flags.contains(Flags::STATIC)
                    || !mt.is_inherited_in(id, self.class)
                {
                    continue;
                }
                let st = mt.method_type(&site, id);
                let (from, to) = (st.tvar_types(), wanted.tvar_types());
                if st.params.len() == wanted.params.len()
                    && from.len() == to.len()
                    && st
                        .params
                        .iter()
                        .zip(wanted.params.iter())
                        .all(|(a, b)| mt.is_same_type(&mt.subst(a, &from, &to), b))
                {
                    return m.flags.contains(Flags::ABSTRACT);
                }
            }
        }
        false
    }

    fn closure_order(&self) -> Vec<ClassId> {
        let mut order = Vec::new();
        let mut stack = vec![self.class];
        while let Some(x) = stack.pop() {
            if order.contains(&x) {
                continue;
            }
            order.push(x);
            let Ok(info) = self.model.complete(x) else {
                continue;
            };
            let mut next: Vec<ClassId> = info.superclass_id().into_iter().collect();
            next.extend(info.interfaces.iter().filter_map(Type::class_id));
            stack.extend(next.into_iter().rev());
        }
        order
    }

    fn sites_for_override(&self) -> Vec<ClassId> {
        let mut sites = Vec::new();
        for (i, t) in self.superclass_chain(self.class).into_iter().enumerate() {
            if i > 0 && !sites.contains(&t) {
                sites.push(t);
            }
            for d in self.direct_interfaces(t) {
                if !sites.contains(&d) {
                    sites.push(d);
                }
            }
        }
        sites
    }

    fn clash_members(&self, mt: &merapi_types::Types<'_>) -> &[(Symbol, MethodId, &MethodInfo)] {
        self.clash_members.get_or_init(|| {
            let mut out = Vec::new();
            let mut seen = FxHashSet::default();
            let mut stack = vec![self.class];
            let site_interface = self.info.is_interface();
            while let Some(c) = stack.pop() {
                if !seen.insert(c) {
                    continue;
                }
                let Ok(info) = self.model.complete(c) else {
                    continue;
                };
                let owner_interface = info.is_interface();
                for (i, o) in info.methods.iter().enumerate().rev() {
                    let f = o.flags;
                    if o.is_constructor() || f.contains(Flags::SYNTHETIC) {
                        continue;
                    }
                    let id = MethodId {
                        class: c,
                        index: i as u32,
                    };
                    let inherited = if c == self.class {
                        true
                    } else if f.contains(Flags::PUBLIC) {
                        !owner_interface || !f.contains(Flags::STATIC)
                    } else if f.contains(Flags::PRIVATE) {
                        false
                    } else if f.contains(Flags::PROTECTED) {
                        !site_interface
                    } else {
                        mt.is_inherited_in(id, self.class)
                    };
                    if inherited {
                        out.push((o.name, id, o));
                    }
                }
                stack.extend(info.interfaces.iter().filter_map(Type::class_id));
                let sup = if info.is_interface() {
                    Some(self.syms.object)
                } else {
                    info.superclass_id()
                };
                stack.extend(sup);
            }
            out.sort_by_key(|&(name, _, _)| name);
            out
        })
    }

    fn clash_flagged(&self, index: usize) -> bool {
        if self.clashed.borrow().contains(&index) {
            return true;
        }
        let m = &self.info.methods[index];
        let key = erased_params(m);
        self.info.methods[..index]
            .iter()
            .any(|o| o.name == m.name && !o.is_constructor() && erased_params(o) == key)
    }

    fn check_clashes(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        sub: &mut SubSig<'_>,
    ) {
        let mt = sub.mt;
        let members = self.clash_members(mt);
        let name = m.info.name;
        let start = members.partition_point(|&(s, _, _)| s < name);
        let end = start + members[start..].partition_point(|&(s, _, _)| s == name);
        if end - start < 2 {
            return;
        }
        let cands: Vec<(MethodId, &MethodInfo)> = members[start..end]
            .iter()
            .filter(|&&(_, id, _)| id.class != self.class || !self.clash_flagged(id.index as usize))
            .map(|&(_, id, info)| (id, info))
            .collect();
        if cands.len() < 2 {
            return;
        }
        let n = cands.len();
        let key = erased_params(m.info);
        let keys: Vec<&str> = cands.iter().map(|(_, o)| erased_params(o)).collect();
        let is_static = m.info.flags.contains(Flags::STATIC);
        let sym = m.id();
        let needed: Vec<bool> = if is_static {
            (0..n)
                .map(|a| keys[a] == key && !self.is_interface_class(cands[a].0.class))
                .collect()
        } else {
            let paired: Vec<bool> = (0..n)
                .map(|a| (0..n).any(|b| b != a && keys[b] == keys[a]))
                .collect();
            if !paired.contains(&true) {
                return;
            }
            let erased: Vec<Type> = m
                .info
                .params
                .iter()
                .map(|p| p.erasure(self.model))
                .collect();
            let eligible: Vec<bool> = (0..n)
                .map(|a| {
                    let (c, cinfo) = cands[a];
                    c == sym
                        || (paired[a]
                            && cinfo.params.len() == erased.len()
                            && cinfo
                                .params
                                .iter()
                                .zip(&erased)
                                .all(|(p, e)| !plain(p) || p.erasure(self.model) == *e))
                })
                .collect();
            (0..n)
                .map(|a| paired[a] && (0..n).any(|b| eligible[b] && keys[b] == keys[a]))
                .collect()
        };
        if !needed.contains(&true) {
            return;
        }
        let subsig: Vec<bool> = (0..n)
            .map(|a| !needed[a] || sub.get(cands[a].0, cands[a].1))
            .collect();
        let at = Span::new(self.file, TextRange::empty(pos));
        if is_static {
            for (a, &(s, sinfo)) in cands.iter().enumerate() {
                if !needed[a] || subsig[a] {
                    continue;
                }
                let other = Meth {
                    owner: s.class,
                    index: s.index as usize,
                    info: sinfo,
                };
                let shown: Vec<Type> = [m.info, sinfo]
                    .into_iter()
                    .flat_map(|i| {
                        i.type_params
                            .iter()
                            .map(|v| Type::TypeVar(*v))
                            .chain(i.params.iter().cloned())
                    })
                    .collect();
                let (sym_desc, other_desc, where_clause) =
                    self.types.with_distinct_type_vars(&shown, || {
                        (
                            self.method_desc(m),
                            self.method_desc(&other),
                            crate::attr::Attr::new(self, false).where_clause(&shown),
                        )
                    });
                out.push(
                    Diagnostic::error(messages::NAME_CLASH_SAME_ERASURE_NO_HIDE)
                        .arg(sym_desc)
                        .arg(self.owner_name(m.owner))
                        .arg(other_desc)
                        .arg(self.owner_name(s.class))
                        .arg(where_clause)
                        .at(at),
                );
                return;
            }
            return;
        }
        for (a, &(m1, _)) in cands.iter().enumerate() {
            if !needed[a] || (m1 != sym && !(subsig[a] && mt.is_overridable_in(m1, self.class))) {
                continue;
            }
            for (b, &(m2, _)) in cands.iter().enumerate() {
                if b == a || keys[b] != keys[a] || subsig[b] {
                    continue;
                }
                let name = m.info.name.as_str();
                let d = if m1 == sym {
                    Diagnostic::error(messages::NAME_CLASH_SAME_ERASURE_NO_OVERRIDE)
                } else {
                    Diagnostic::error(messages::NAME_CLASH_SAME_ERASURE_NO_OVERRIDE_1)
                        .arg(if self.is_interface_class(self.class) {
                            "interface"
                        } else {
                            "class"
                        })
                        .arg(
                            if self.sources.classes()[self.index].anon_info().is_some() {
                                String::new()
                            } else {
                                self.types.class_symbol(self.class)
                            },
                        )
                };
                let site = mt.declared_type(self.class);
                let p1 = mt.method_type(&site, m1).params;
                let p2 = mt.method_type(&site, m2).params;
                let shown: Vec<Type> = p1.iter().chain(p2.iter()).cloned().collect();
                let (s1, s2, where_clause) = self.types.with_distinct_type_vars(&shown, || {
                    (
                        self.types.display_list(&p1),
                        self.types.display_list(&p2),
                        crate::attr::Attr::new(self, false).where_clause(&shown),
                    )
                });
                out.push(
                    d.arg(name)
                        .arg(s1)
                        .arg(self.owner_name(m1.class))
                        .arg(name)
                        .arg(s2)
                        .arg(self.owner_name(m2.class))
                        .arg(where_clause)
                        .at(at),
                );
                self.clashed.borrow_mut().push(m.index);
                return;
            }
        }
    }

    pub fn check_method_override(&self, index: usize, member: &ast::Member) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let Some(minfo) = self.info.methods.get(index) else {
            return out;
        };
        if minfo.is_constructor() {
            out.extend(self.sources.throws_diagnostics_in(
                self.model,
                self.header,
                Some(member.syntax().text_range()),
            ));
            return out;
        }
        let m = Meth {
            owner: self.class,
            index,
            info: minfo,
        };
        let pos = self.method_pos(index).unwrap_or_else(|| self.class_pos());
        if self.sources.options.value_classes()
            && self.info.flags.contains(Flags::VALUE_CLASS)
            && minfo.name.as_str() == "finalize"
            && minfo.params.is_empty()
            && !minfo.flags.contains(Flags::STATIC)
        {
            out.push(
                Diagnostic::error(messages::VALUE_FINALIZE)
                    .at(Span::new(self.file, TextRange::empty(pos))),
            );
        }
        let mut sub = self.types.mt.map(|mt| SubSig::new(mt, &m));
        if let Some(sub) = &mut sub {
            self.check_clashes(&mut out, pos, &m, sub);
        }
        let accessor = self.info.flags.contains(Flags::RECORD)
            && minfo.params.is_empty()
            && self
                .info
                .record_components
                .iter()
                .any(|rc| rc.name == minfo.name);
        for site in self.sites_for_override() {
            let Ok(sinfo) = self.model.complete(site) else {
                continue;
            };
            for (oindex, other) in sinfo.methods.iter().enumerate() {
                if other.name != minfo.name {
                    continue;
                }
                let other = Meth {
                    owner: site,
                    index: oindex,
                    info: other,
                };
                let overrides = match &mut sub {
                    Some(sub) => {
                        sub.mt.is_overridable_in(other.id(), self.class)
                            && sub.get(other.id(), other.info)
                    }
                    None => self.overrides(&m, &other, self.class),
                };
                if overrides && !other.info.flags.contains(Flags::ABSTRACT) {
                    self.check_override_pair(&mut out, pos, &m, &other);
                }
            }
        }
        let annotation = self.override_annotation(member);
        if let Some(at) = annotation
            && !minfo.flags.contains(Flags::STATIC)
            && !accessor
            && !self.is_overrider(&m)
        {
            out.push(
                Diagnostic::error(if self.sources.options.javac < 26 {
                    messages::METHOD_DOES_NOT_OVERRIDE_SUPERCLASS_LEGACY
                } else {
                    messages::METHOD_DOES_NOT_OVERRIDE_SUPERCLASS
                })
                .arg(self.method_desc(&m))
                .arg(self.types.class_display(self.class))
                .at(node_span(self.file, at, member.syntax())),
            );
        } else if annotation.is_none()
            && !minfo.flags.contains(Flags::PRIVATE)
            && self.sources.classes()[self.index]
                .anon_info()
                .is_some_and(|a| a.diamond)
            && !self.is_overrider(&m)
        {
            out.push(
                Diagnostic::error(messages::ANONYMOUS_DIAMOND_METHOD_DOES_NOT_OVERRIDE_SUPERCLASS)
                    .arg("(due to <>, every non-private method declared in this anonymous class must override or implement a method from a supertype)")
                    .arg(self.method_desc(&m))
                    .arg(self.types.type_class_display(self.class))
                    .at(Span::new(self.file, TextRange::empty(pos))),
            );
        } else if let Some(at) = annotation
            && minfo.flags.contains(Flags::STATIC)
        {
            out.push(
                Diagnostic::error(messages::STATIC_METHODS_CANNOT_BE_ANNOTATED_WITH_OVERRIDE)
                    .arg(self.method_desc(&m))
                    .arg(self.types.class_display(self.class))
                    .at(node_span(self.file, at, member.syntax())),
            );
        }
        out.extend(self.sources.throws_diagnostics_in(
            self.model,
            self.header,
            Some(member.syntax().text_range()),
        ));
        self.body_checks(index, member, pos, &mut out);
        out
    }

    fn body_checks(
        &self,
        index: usize,
        member: &ast::Member,
        pos: TextSize,
        out: &mut Vec<Diagnostic>,
    ) {
        let ast::Member::MethodDecl(decl) = member else {
            return;
        };
        let Some(minfo) = self.info.methods.get(index) else {
            return;
        };
        let at = Span::new(self.file, TextRange::empty(pos));
        let f = minfo.flags;
        match decl.body() {
            None => {
                if f.contains(Flags::DEFAULT)
                    || !f.intersects(Flags(Flags::ABSTRACT.0 | Flags::NATIVE.0))
                {
                    let m = Meth {
                        owner: self.class,
                        index,
                        info: minfo,
                    };
                    out.push(
                        Diagnostic::error(if self.sources.options.javac < 26 {
                            messages::MISSING_METHOD_BODY_LEGACY
                        } else {
                            messages::MISSING_METHOD_BODY
                        })
                        .arg(self.method_desc(&m))
                        .arg(self.types.class_symbol(self.class))
                        .at(at),
                    );
                }
            }
            Some(body) => {
                let abstract_only = f.contains(Flags::ABSTRACT)
                    && !f.intersects(Flags(Flags::DEFAULT.0 | Flags::PRIVATE.0));
                if abstract_only && self.info.is_interface() {
                    let body_pos = crate::attr::start(body.syntax());
                    out.push(
                        Diagnostic::error(messages::INTF_METH_CANT_HAVE_BODY)
                            .at(Span::new(self.file, TextRange::empty(body_pos))),
                    );
                } else if abstract_only {
                    out.push(Diagnostic::error(messages::ABSTRACT_METH_CANT_HAVE_BODY).at(at));
                } else if f.contains(Flags::NATIVE) {
                    out.push(Diagnostic::error(messages::NATIVE_METH_CANT_HAVE_BODY).at(at));
                }
            }
        }
    }

    fn result_check(&self, m: &Meth<'_>, other: &Meth<'_>) -> (bool, Type, Type) {
        let (ok, _, mres, ores) = self.result_check_warned(m, other);
        (ok, mres, ores)
    }

    fn result_check_warned(&self, m: &Meth<'_>, other: &Meth<'_>) -> (bool, bool, Type, Type) {
        let Some(mt) = self.types.mt else {
            return (
                self.return_substitutable(m, other),
                false,
                self.ret_in(m),
                self.ret_in(other),
            );
        };
        let site = mt.declared_type(self.class);
        let mty = mt.method_type(&site, m.id());
        let oty = mt.method_type(&site, other.id());
        let otres = mt.subst(&oty.ret, &oty.tvar_types(), &mty.tvar_types());
        let mut warn = Warner::new();
        let ok = mt.return_type_substitutable_with(&mty, &oty, &otres, &mut warn);
        (ok, warn.has_non_silent_unchecked(), mty.ret, otres)
    }

    fn return_substitutable(&self, m: &Meth<'_>, other: &Meth<'_>) -> bool {
        let mres = self.ret_in(m);
        let ores = self.ret_in(other);
        mres == ores
            || (!mres.is_primitive()
                && !ores.is_primitive()
                && !matches!(mres, Type::Void)
                && !matches!(ores, Type::Void)
                && self.types.is_subtype(&mres, &ores))
    }

    fn is_overrider(&self, m: &Meth<'_>) -> bool {
        let Ok(mut closure) = self.model.self_and_supertypes(self.class) else {
            return false;
        };
        if self.info.is_interface() && !closure.contains(&self.syms.object) {
            closure.push(self.syms.object);
        }
        for c in closure.into_iter().skip(1) {
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            for (index, o) in info.methods.iter().enumerate() {
                if o.name != m.info.name || o.flags.contains(Flags::STATIC) {
                    continue;
                }
                let other = Meth {
                    owner: c,
                    index,
                    info: o,
                };
                if !self.result_check(m, &other).0 {
                    continue;
                }
                let ok = if c == self.syms.object && self.info.is_interface() {
                    o.flags.contains(Flags::PUBLIC)
                        && self.erased(&m.info.params) == self.erased(&o.params)
                } else if self.types.mt.is_some() {
                    self.overrides_checked(m, &other, self.class, true)
                } else {
                    self.overrides(m, &other, self.class)
                };
                if ok {
                    return true;
                }
            }
        }
        false
    }

    fn override_annotation(&self, member: &ast::Member) -> Option<TextSize> {
        let mods = match member {
            ast::Member::MethodDecl(d) => d.modifiers()?,
            _ => return None,
        };
        for a in mods.annotations() {
            let Some(name) = a.name() else {
                continue;
            };
            let text = name.text();
            let found = match text.as_str() {
                "Override" => matches!(
                    self.scope.lookup_type("Override", a.syntax()),
                    crate::enter::Lookup::Found(c) if self.model.class_name(c).as_str() == "java/lang/Override"
                ),
                "java.lang.Override" => true,
                _ => false,
            };
            if found {
                return Some(crate::attr::start(a.syntax()));
            }
        }
        None
    }
}

struct Cycles<'a> {
    calls: &'a [(Symbol, Symbol, TextSize)],
    map: Vec<(Symbol, Symbol)>,
    locked: FxHashSet<Symbol>,
    acyclic: FxHashSet<Symbol>,
    out: Vec<Diagnostic>,
    file: merapi_span::FileId,
}

impl Cycles<'_> {
    fn check(&mut self, ctor: Option<Symbol>) {
        let Some(c) = ctor else {
            return;
        };
        if self.acyclic.contains(&c) {
            return;
        }
        if self.locked.contains(&c) {
            if let Some((_, _, pos)) = self.calls.iter().find(|(_, callee, _)| *callee == c) {
                self.out.push(
                    Diagnostic::error(messages::RECURSIVE_CTOR_INVOCATION)
                        .at(Span::new(self.file, TextRange::empty(*pos))),
                );
            }
        } else {
            self.locked.insert(c);
            let next = self
                .map
                .iter()
                .position(|(a, _)| *a == c)
                .map(|i| self.map.remove(i).1);
            self.check(next);
            self.locked.remove(&c);
        }
        self.acyclic.insert(c);
    }
}

pub fn cyclic_constructors(unit: &ClassUnit) -> Vec<Diagnostic> {
    let mut calls: Vec<(Symbol, Symbol, TextSize)> = Vec::new();
    let mut acyclic = FxHashSet::default();
    for m in &unit.methods {
        let MethodKind::Constructor { calls_this, .. } = m.kind else {
            continue;
        };
        let call = m
            .body
            .as_ref()
            .and_then(|b| b.stmts.first())
            .and_then(|first| match &first.kind {
                StmtKind::Expr(Expr {
                    kind: ExprKind::Invoke { method, .. },
                    ..
                }) => Some((method.descriptor, first.pos)),
                _ => None,
            });
        match call {
            Some((callee, pos)) if calls_this => calls.push((m.descriptor, callee, pos)),
            _ => {
                acyclic.insert(m.descriptor);
            }
        }
    }
    let mut c = Cycles {
        calls: &calls,
        map: calls.iter().map(|(a, b, _)| (*a, *b)).collect(),
        locked: FxHashSet::default(),
        acyclic,
        out: Vec::new(),
        file: unit.file,
    };
    for (caller, _, _) in &calls {
        c.check(Some(*caller));
    }
    c.out
}

pub(crate) fn is_unentered_synthetic(m: &merapi_model::MethodInfo) -> bool {
    m.flags.contains(Flags::SYNTHETIC)
        && !m.flags.contains(Flags::BRIDGE)
        && !m.name.as_str().starts_with("lambda$")
}

pub fn implicit_super_last(sources: &crate::enter::Sources, flags: Flags) -> bool {
    let options = &sources.options;
    let f = crate::features::Feature::ValueClasses;
    let allowed = f.allowed_in(options.source) && (!f.preview_in(options.javac) || options.preview);
    allowed && (flags.contains(Flags::VALUE_CLASS) || flags.contains(Flags::RECORD))
}

pub fn super_init_calls(
    file: merapi_span::FileId,
    class_node: &SyntaxNode,
    value: bool,
    flexible_source: Option<u32>,
) -> Vec<Diagnostic> {
    let body = if matches!(class_node.kind(), CLASS_BODY | ENUM_BODY) {
        Some(class_node.clone())
    } else {
        class_node
            .children()
            .find(|c| matches!(c.kind(), CLASS_BODY | ENUM_BODY))
    };
    let mut checker = SuperThisChecker {
        file,
        out: Vec::new(),
        value,
        flexible_source,
        constructor: false,
        first_statement: false,
        body: None,
        early_return: None,
        init_call: false,
    };
    if let Some(body) = body {
        for member in body.children() {
            match member.kind() {
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                    checker.method(&member)
                }
                _ => checker.scan(&member),
            }
        }
    }
    checker.out
}

struct SuperThisChecker {
    file: merapi_span::FileId,
    out: Vec<Diagnostic>,
    value: bool,
    flexible_source: Option<u32>,
    constructor: bool,
    first_statement: bool,
    body: Option<SyntaxNode>,
    early_return: Option<TextSize>,
    init_call: bool,
}

impl SuperThisChecker {
    fn method(&mut self, m: &SyntaxNode) {
        self.constructor = matches!(m.kind(), CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL);
        self.body = m.children().find(|c| c.kind() == BLOCK);
        if let Some(body) = self.body.clone() {
            self.first_statement = true;
            for stmt in body.children() {
                self.scan(&stmt);
                self.first_statement = false;
            }
        }
        self.first_statement = false;
        if self.constructor && self.value {
            self.init_call = true;
        }
        if self.constructor
            && self.init_call
            && let Some(pos) = self.early_return
        {
            self.error(messages::RETURN_BEFORE_SUPERCLASS_INITIALIZED, pos, &[]);
        }
        self.constructor = false;
        self.body = None;
        self.early_return = None;
        self.init_call = false;
    }

    fn error(&mut self, key: MessageKey, pos: TextSize, args: &[String]) {
        let mut d = Diagnostic::error(key).at(Span::new(self.file, TextRange::empty(pos)));
        d.args = args.to_vec();
        self.out.push(d);
    }

    fn scan(&mut self, n: &SyntaxNode) {
        let kind = n.kind();
        if crate::enter::class_decl_kind(kind) || kind == CLASS_BODY {
            return;
        }
        match kind {
            LAMBDA_EXPR => {
                let saved = (
                    self.constructor,
                    self.body.take(),
                    self.early_return.take(),
                    self.init_call,
                );
                self.constructor = false;
                self.init_call = false;
                for c in n.children() {
                    self.scan(&c);
                }
                (
                    self.constructor,
                    self.body,
                    self.early_return,
                    self.init_call,
                ) = saved;
                return;
            }
            RETURN_STMT => {
                if self.constructor && !self.init_call && self.early_return.is_none() {
                    self.early_return = Some(n.text_range().start());
                }
            }
            METHOD_CALL => {
                if let Some(mc) = ast::MethodCall::cast(n.clone())
                    && mc.is_constructor_invocation()
                {
                    let pos = mc
                        .args()
                        .map_or(n.text_range().end(), |a| a.syntax().text_range().start());
                    let top = n.parent().is_some_and(|p| {
                        p.kind() == EXPR_STMT
                            && p.parent().is_some_and(|b| Some(&b) == self.body.as_ref())
                    });
                    let name = mc.name().map(|t| t.text().to_string()).unwrap_or_default();
                    if !self.constructor {
                        self.error(messages::CALL_MUST_BE_FIRST, pos, &[name]);
                    } else if !top {
                        self.error(messages::CTOR_CALLS_NOT_ALLOWED_HERE, pos, &[]);
                    } else if self.init_call {
                        self.error(messages::REDUNDANT_SUPERCLASS_INIT, pos, &[]);
                    } else {
                        if !self.first_statement
                            && let Some(level) = self.flexible_source
                        {
                            self.out.push(
                                crate::features::Feature::FlexibleConstructors
                                    .diagnostic(level, Span::new(self.file, TextRange::empty(pos))),
                            );
                        }
                        self.init_call = true;
                    }
                }
            }
            _ => {}
        }
        for c in n.children() {
            self.scan(&c);
        }
    }
}

pub(crate) fn array_dims(t: &Type) -> usize {
    let mut n = 0;
    let mut t = t;
    while let Type::Array(c) = t {
        n += 1;
        t = c;
    }
    n
}

fn mentions_type_var(t: &Type, v: merapi_model::TypeVarId) -> bool {
    match t {
        Type::TypeVar(x) => *x == v,
        Type::Class(c) => {
            c.args.iter().any(|a| mentions_type_var(a, v))
                || c.outer.as_ref().is_some_and(|o| mentions_type_var(o, v))
        }
        Type::Array(e) => mentions_type_var(e, v),
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                mentions_type_var(b, v)
            }
            merapi_model::Wildcard::Unbounded => false,
        },
        _ => false,
    }
}

fn parameterized(t: &Type) -> bool {
    match t {
        Type::Class(c) => !c.args.is_empty() || c.outer.as_ref().is_some_and(parameterized),
        _ => false,
    }
}

pub(crate) fn ecj_type_name_range(n: &merapi_syntax::SyntaxNode) -> Option<TextRange> {
    n.children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| {
            matches!(
                t.kind(),
                merapi_syntax::SyntaxKind::IDENT | merapi_syntax::SyntaxKind::UNDERSCORE
            )
        })
        .map(|t| t.text_range())
        .or_else(|| {
            let new = n.parent().and_then(ast::NewExpr::cast)?;
            let ty = new.ty()?.syntax().text_range();
            let end = new
                .args()
                .map_or(ty.end(), |a| a.syntax().text_range().end());
            Some(TextRange::new(ty.start(), end))
        })
        .or_else(|| {
            n.parent()
                .and_then(ast::EnumConstant::cast)
                .and_then(|c| c.name())
                .map(|t| t.text_range())
        })
}
