use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{ClassId, Flags, MethodId, MethodInfo, PrimitiveType, Type, TypeVarId};
use merapi_span::{Span, Symbol, TextRange, TextSize};
use merapi_syntax::SyntaxKind::{
    BLOCK, CLASS_BODY, COMPACT_CONSTRUCTOR_DECL, CONSTRUCTOR_DECL, ENUM_BODY, EXPR_STMT,
    LAMBDA_EXPR, METHOD_CALL, METHOD_DECL, RETURN_STMT, TYPE_PARAMETER, TYPE_PARAMETERS,
};
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::ClassCx;
use crate::bridges::{MethodIndex, Query, candidates_in, signature};
use crate::enter::{MethodSource, node_span};
use crate::generics::TypeOps;
use crate::ir::*;
use crate::messages;
use merapi_types::{MethodType, Warner};
use rustc_hash::FxHashSet;

#[derive(Clone, Copy)]
struct OverrideCheck {
    unchecked_warning: bool,
    ecj_unsafe_return: bool,
}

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
    sym_query: Query<'t>,
    sym_key: &'static str,
    sym_ty: Option<(Type, std::sync::Arc<MethodType>)>,
    done: rustc_hash::FxHashMap<MethodId, bool>,
}

impl<'t> SubSig<'t> {
    fn new(mt: &'t merapi_types::Types<'t>, m: &Meth<'t>) -> Self {
        SubSig {
            mt,
            sym: m.id(),
            sym_plain: plain_method(m.info),
            sym_query: Query::new(mt.model(), m.info.name, &m.info.params, true),
            sym_key: erased_params(m.info),
            sym_ty: None,
            done: rustc_hash::FxHashMap::default(),
        }
    }

    fn get(&mut self, c: MethodId, cinfo: &MethodInfo) -> bool {
        if c == self.sym {
            return true;
        }
        if cinfo.params.len() != self.sym_query.arity() {
            return false;
        }
        if self.sym_plain && plain_method(cinfo) {
            return erased_params(cinfo) == self.sym_key;
        }
        if !self.sym_query.may_match(&cinfo.params) {
            return false;
        }
        if let Some(&r) = self.done.get(&c) {
            return r;
        }
        let (mt, sym) = (self.mt, self.sym);
        let (site, sym_ty) = self.sym_ty.get_or_insert_with(|| {
            let site = mt.declared_type(sym.class);
            let ty = mt.method_type(&site, sym);
            (site, ty)
        });
        let r = mt.is_sub_signature(sym_ty, &mt.method_type(site, c));
        self.done.insert(c, r);
        r
    }
}

fn erased_params(info: &MethodInfo) -> &'static str {
    let descriptor = info.descriptor;
    ERASED_PARAMS_CACHE.with(|cache| {
        if let Some(&key) = cache.borrow().get(&descriptor) {
            return key;
        }
        let d = descriptor.as_str();
        let key = &d[..d.find(')').unwrap_or(d.len())];
        let mut cache = cache.borrow_mut();
        if cache.len() >= 4096 {
            cache.clear();
        }
        cache.insert(descriptor, key);
        key
    })
}

thread_local! {
    static ERASED_PARAMS_CACHE: std::cell::RefCell<rustc_hash::FxHashMap<Symbol, &'static str>> =
        std::cell::RefCell::new(rustc_hash::FxHashMap::default());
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

struct CandidateIndex<'m> {
    entries: Vec<IndexedCandidate<'m>>,
    methods: MethodIndex,
}

struct IndexedCandidate<'m> {
    erased: &'static str,
    cand: Meth<'m>,
    inherited: std::cell::RefCell<Option<(u64, bool)>>,
    ty: std::cell::RefCell<Option<(u64, std::sync::Arc<MethodType>)>>,
    no_formals: std::cell::Cell<Option<bool>>,
}

struct SiteMethodTypes<'a> {
    mt: &'a merapi_types::Types<'a>,
    class: ClassId,
    site: std::cell::RefCell<Type>,
    cache: std::cell::RefCell<rustc_hash::FxHashMap<MethodId, std::sync::Arc<MethodType>>>,
    failures: std::cell::Cell<u64>,
}

impl<'a> SiteMethodTypes<'a> {
    fn new(mt: &'a merapi_types::Types<'a>, class: ClassId) -> Self {
        let failures = merapi_model::transient_failures();
        let site = mt.declared_type(class);
        SiteMethodTypes {
            mt,
            class,
            site: std::cell::RefCell::new(site),
            cache: std::cell::RefCell::new(rustc_hash::FxHashMap::default()),
            failures: std::cell::Cell::new(failures),
        }
    }

    fn get(&self, id: MethodId) -> std::sync::Arc<MethodType> {
        if self.mt.model().completion_reads_tracked() {
            let site = self.mt.declared_type(self.class);
            return self.mt.method_type(&site, id);
        }
        let failures = merapi_model::transient_failures();
        if failures != self.failures.get() {
            self.failures.set(failures);
            let site = self.mt.declared_type(self.class);
            *self.site.borrow_mut() = site;
            self.cache.borrow_mut().clear();
        }
        if let Some(found) = self.cache.borrow().get(&id) {
            return found.clone();
        }
        let site = self.site.borrow().clone();
        let result = self.mt.method_type(&site, id);
        if merapi_model::transient_failures() == failures {
            self.cache.borrow_mut().insert(id, result.clone());
        }
        result
    }
}

fn default_conflict(prov: &[Meth<'_>]) -> Option<(MethodId, MethodId, &'static str)> {
    let mut defaults = Vec::new();
    let mut abstracts = Vec::new();
    for cand in prov {
        if cand.info.flags.contains(Flags::DEFAULT) {
            defaults.push(cand.id());
        } else if cand.info.flags.contains(Flags::ABSTRACT) {
            abstracts.push(cand.id());
        }
        if !defaults.is_empty() && defaults.len() + abstracts.len() >= 2 {
            return Some(match defaults.get(1) {
                Some(&second) => (defaults[0], second, "unrelated defaults"),
                None => (defaults[0], abstracts[0], "abstract and default"),
            });
        }
    }
    None
}

pub(crate) fn type_params_prefix(types: &crate::types::Types<'_>, tvars: &[TypeVarId]) -> String {
    if tvars.is_empty() {
        return String::new();
    }
    let tvars: Vec<Type> = tvars.iter().map(|&v| Type::TypeVar(v)).collect();
    format!("<{}>", types.display_list(&tvars))
}

impl<'a> ClassCx<'a> {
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
            return self.sources.bridges.overrides(
                self.model,
                mt,
                m.id(),
                other.id(),
                origin,
                check_result,
            );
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
        let varargs = m.info.is_varargs();
        let params = self
            .types
            .method_params(Some(m.id()), &m.info.params, varargs);
        let ret = self.types.hidden(std::slice::from_ref(&m.info.ret));
        if m.info.is_constructor() {
            format!("{tvars}{}({params}){ret}", self.types.class_symbol(m.owner))
        } else {
            format!("{tvars}{}({params}){ret}", m.info.name)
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

    fn is_thrown_as(&self, t: &Type, inherited: &Type) -> bool {
        match self.types.mt {
            Some(mt) => mt.is_subtype(t, inherited),
            None => self.types.is_subtype(t, inherited),
        }
    }

    fn ecj_thrown_types(
        &self,
        m: &Meth<'_>,
        other: &Meth<'_>,
        site: Option<&Type>,
    ) -> (Vec<Type>, Vec<Type>) {
        let Some(mt) = self.types.mt.filter(|_| !m.info.throws.is_empty()) else {
            return (self.erased(&m.info.throws), self.erased(&other.info.throws));
        };
        let origin = match site {
            Some(site) => site.clone(),
            None => mt.declared_type(self.class),
        };
        let id = MethodId {
            class: other.owner,
            index: other.index as u32,
        };
        let inherited = mt.method_type(&origin, id);
        let (from, to) = (inherited.tvar_types(), &m.info.type_params);
        let othrown = match from.len() == to.len() {
            true => {
                let to: Vec<Type> = to.iter().map(|v| Type::TypeVar(*v)).collect();
                inherited
                    .throws
                    .iter()
                    .map(|t| mt.subst(t, &from, &to))
                    .collect()
            }
            false => mt.erasure_all(&inherited.throws),
        };
        (m.info.throws.to_vec(), othrown)
    }

    fn ecj_check_against_inherited(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        other: &Meth<'_>,
        site: Option<&Type>,
    ) {
        if m.owner != self.class {
            return;
        }
        let at = self.ecj_header_span_for(m.index, pos);
        let owner = self.ecj_inherited_owner_name(other, site);
        let (thrown, othrown) = self.ecj_thrown_types(m, other, site);
        for t in thrown.iter().rev() {
            let shown_type = match t {
                Type::Class(c) => crate::unused::Short(self.model).simple(c.class),
                Type::TypeVar(_) => self.types.display(t),
                _ => continue,
            };
            if self.is_unchecked(t)
                || othrown
                    .iter()
                    .any(|o| matches!(o, Type::Error) || self.is_thrown_as(t, o))
            {
                continue;
            }
            let shown = format!(
                "{owner}.{}({})",
                other.info.name,
                self.ecj_inherited_params(other, site)
            );
            let inherited =
                !self.is_interface_class(m.owner) || other.info.flags.contains(Flags::PUBLIC);
            let d = match inherited {
                true => {
                    Diagnostic::error(crate::ecj_messages::INCOMPATIBLE_EXCEPTION_IN_THROWS_CLAUSE)
                }
                false => {
                    Diagnostic::warning(crate::ecj_messages::INCOMPATIBLE_EXCEPTION_NON_INHERITED)
                }
            };
            out.push(d.arg(shown_type).arg(shown).at(at));
        }
        if other.info.flags.contains(Flags::FINAL) {
            out.push(
                Diagnostic::error(crate::ecj_messages::FINAL_METHOD_CANNOT_BE_OVERRIDDEN)
                    .arg(owner.clone())
                    .at(at),
            );
        }
        if protection(m.info.flags) > protection(other.info.flags) {
            out.push(
                Diagnostic::error(crate::ecj_messages::METHOD_REDUCES_VISIBILITY)
                    .arg(owner)
                    .at(at),
            );
        }
        if other.info.flags.contains(Flags::SYNCHRONIZED)
            && !m.info.flags.contains(Flags::SYNCHRONIZED)
        {
            out.push(
                Diagnostic::warning(crate::ecj_messages::MISSING_SYNCHRONIZED_ON_INHERITED)
                    .arg(self.ecj_owner_name(self.class))
                    .arg(m.info.name.as_str())
                    .arg(self.ecj_own_params(m))
                    .at(at),
            );
        }
        if self.sources.options.ecj.overriding_deprecated {
            self.ecj_overrides_deprecated(out, m, other, site, at);
        }
    }

    fn ecj_overrides_deprecated(
        &self,
        out: &mut Vec<Diagnostic>,
        m: &Meth<'_>,
        other: &Meth<'_>,
        site: Option<&Type>,
        at: Span,
    ) {
        use crate::ecj_messages::{
            OVERRIDES_DEPRECATED, OVERRIDES_DEPRECATED_SINCE, OVERRIDES_REMOVED,
            OVERRIDES_REMOVED_SINCE,
        };
        let flagged = crate::ecj_deprecation::flagged;
        let everywhere = self.sources.options.ecj.deprecation_everywhere;
        if !flagged(other.info.flags) || !everywhere && flagged(m.info.flags) {
            return;
        }
        let key = other.info.descriptor.as_str();
        let since = crate::ecj_deprecation::since_of(
            self.sources,
            self.model,
            other.owner,
            Some((other.info.name.as_str(), Some(key))),
            other.info.params.len(),
        );
        let removed = other.info.flags.contains(Flags::DEPRECATED_REMOVAL);
        let mut d = Diagnostic::warning(match (removed, since.is_some()) {
            (false, false) => OVERRIDES_DEPRECATED,
            (false, true) => OVERRIDES_DEPRECATED_SINCE,
            (true, false) => OVERRIDES_REMOVED,
            (true, true) => OVERRIDES_REMOVED_SINCE,
        })
        .arg(format!(
            "{}.{}({})",
            self.ecj_owner_name(self.class),
            m.info.name,
            self.ecj_own_params(m).replace("...", "[]")
        ))
        .arg(self.ecj_inherited_owner_name(other, site));
        d.args.extend(since);
        out.push(d.at(at));
    }

    fn ecj_override_kind(
        &self,
        m: &Meth<'_>,
        checked: &[crate::ecj_verify::Checked],
    ) -> (bool, bool) {
        let mut overriding = false;
        let mut implementing = false;
        let mf = m.info.flags;
        for c in checked.iter().filter(|c| !c.overridden) {
            let Some(o) = self.model.method(c.id) else {
                continue;
            };
            if o.flags.contains(Flags::STATIC) != mf.contains(Flags::STATIC) {
                continue;
            }
            let object_default = mf.contains(Flags::DEFAULT)
                && !o.flags.contains(Flags::FINAL)
                && c.id.class == self.syms.object;
            if o.flags.contains(Flags::ABSTRACT) {
                implementing = true;
                overriding |= !self.is_interface_class(c.id.class);
            } else if (o.flags.contains(Flags::PUBLIC) || !self.info.is_interface())
                && !object_default
            {
                if o.flags.contains(Flags::DEFAULT) {
                    implementing = true;
                } else {
                    overriding = true;
                }
            }
        }
        (overriding, implementing)
    }

    fn ecj_override_annotation(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        checked: Option<&[crate::ecj_verify::Checked]>,
        annotated: bool,
        accessor: bool,
    ) {
        if annotated && accessor {
            return;
        }
        if !annotated && m.info.ret == merapi_model::Type::Error {
            return;
        }
        let d = if accessor {
            Diagnostic::warning(crate::ecj_messages::RECORD_ACCESSOR_MISSING_OVERRIDE)
        } else {
            let (overriding, implementing) =
                checked.map_or((false, false), |c| self.ecj_override_kind(m, c));
            let instance = !m.info.flags.contains(Flags::STATIC);
            let overriding = overriding && instance;
            let interface = self.sources.options.ecj.override_interface;
            if annotated {
                if overriding || (implementing && instance) {
                    return;
                }
                Diagnostic::error(crate::ecj_messages::METHOD_MUST_OVERRIDE_OR_IMPLEMENT)
            } else if !self.info.is_interface() && overriding {
                Diagnostic::warning(crate::ecj_messages::MISSING_OVERRIDE_ANNOTATION)
            } else if interface && (implementing || (self.info.is_interface() && overriding)) {
                Diagnostic::warning(crate::ecj_messages::MISSING_OVERRIDE_ANNOTATION_INTERFACE)
            } else {
                return;
            }
        };
        out.push(
            d.arg(m.info.name.as_str())
                .arg(self.ecj_own_params(m))
                .arg(self.ecj_owner_name(self.class))
                .at(self.ecj_header_span_for(m.index, pos)),
        );
    }

    pub(crate) fn ecj_missing_super_invocation(&self, index: usize) -> Option<Diagnostic> {
        let minfo = self.info.methods.get(index)?;
        if minfo.is_constructor() {
            return None;
        }
        let m = Meth {
            owner: self.class,
            index,
            info: minfo,
        };
        let (overriding, implementing) = self
            .ecj_current_plan(index)
            .map_or((false, false), |(_, checked)| {
                self.ecj_override_kind(&m, checked)
            });
        let accessor = minfo.params.is_empty()
            && self
                .info
                .record_components
                .iter()
                .any(|c| c.name == minfo.name);
        if implementing || !overriding && !accessor {
            return None;
        }
        let params = minfo
            .params
            .iter()
            .map(|p| self.types.display(p))
            .collect::<Vec<_>>()
            .join(", ");
        let pos = self.method_pos(index).unwrap_or_else(|| self.class_pos());
        Some(
            Diagnostic::warning(crate::ecj_messages::OVERRIDING_WITHOUT_SUPER_INVOCATION)
                .arg(format!(
                    "{}.{}({params})",
                    self.ecj_owner_name(self.class),
                    minfo.name
                ))
                .at(self.ecj_header_span_for(index, pos)),
        )
    }

    fn ecj_own_params(&self, m: &Meth<'_>) -> String {
        let last = m.info.params.len().wrapping_sub(1);
        m.info
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| match p {
                Type::Array(e) if i == last && m.info.is_varargs() => {
                    format!("{}...", self.types.display(e))
                }
                _ => self.types.display(p),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn ecj_inherited_params(&self, other: &Meth<'_>, site: Option<&Type>) -> String {
        let Some(mt) = self.types.mt else {
            return self.types.display_list(&other.info.params);
        };
        let origin = site
            .cloned()
            .unwrap_or_else(|| mt.declared_type(self.class));
        mt.method_type(&origin, other.id())
            .params
            .iter()
            .map(|p| self.types.display(p))
            .collect::<Vec<_>>()
            .join(", ")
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
            let range = self.ecj_return_type_range(pos);
            let non_inherited =
                self.is_interface_class(m.owner) && !other.info.flags.contains(Flags::PUBLIC);
            let d = if non_inherited {
                Diagnostic::warning(crate::ecj_messages::INCOMPATIBLE_RETURN_TYPE_NON_INHERITED)
            } else {
                Diagnostic::error(crate::ecj_messages::INCOMPATIBLE_RETURN_TYPE)
            };
            out.push(d.arg(shown(other)).at(Span::new(self.file, range)));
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
        site: Option<&Type>,
    ) {
        self.check_override_pair_with(
            out,
            pos,
            m,
            other,
            site,
            OverrideCheck {
                unchecked_warning: true,
                ecj_unsafe_return: false,
            },
            None,
        );
    }

    fn ecj_replay_plan(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        clashes: &[Diagnostic],
        checked: &[crate::ecj_verify::Checked],
    ) {
        out.extend(clashes.iter().cloned());
        for c in checked {
            if !c.overridden
                && let Some(info) = self.model.method(c.id)
            {
                let other = Meth {
                    owner: c.id.class,
                    index: c.id.index as usize,
                    info,
                };
                let ecj_unsafe_return = c
                    .bridge
                    .iter()
                    .any(|d| d.key == crate::lint_messages::OVERRIDE_UNCHECKED_RET);
                self.check_override_pair_with(
                    out,
                    pos,
                    m,
                    &other,
                    Some(&c.decl),
                    OverrideCheck {
                        unchecked_warning: false,
                        ecj_unsafe_return,
                    },
                    None,
                );
            }
            out.extend(c.bridge.iter().cloned());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_override_pair_with(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        other: &Meth<'_>,
        site: Option<&Type>,
        check: OverrideCheck,
        m_throws: Option<&[Type]>,
    ) {
        let mf = m.info.flags;
        let of = other.info.flags;
        if mf.intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
            || of.contains(Flags::SYNTHETIC)
        {
            return;
        }
        if self.sources.options.ecj.active
            && mf.contains(Flags::STATIC) != of.contains(Flags::STATIC)
        {
            let key = if mf.contains(Flags::STATIC) {
                crate::ecj_messages::CANNOT_HIDE_INSTANCE_WITH_STATIC
            } else {
                crate::ecj_messages::CANNOT_OVERRIDE_STATIC_WITH_INSTANCE
            };
            let at = if m.owner == self.class {
                self.ecj_header_span_for(m.index, pos)
            } else {
                Span::new(self.file, TextRange::empty(pos))
            };
            out.push(
                Diagnostic::error(key)
                    .arg(self.ecj_inherited_owner_name(other, site))
                    .at(at),
            );
            return;
        }
        if mf.contains(Flags::STATIC) && !of.contains(Flags::STATIC) {
            let frag = self.cannot_override(m, other, false);
            self.override_error(out, pos, messages::OVERRIDE_STATIC, frag, vec![]);
            return;
        }
        let ecj = self.sources.options.ecj.active;
        let of_final = of.contains(Flags::FINAL) && !self.is_interface_class(other.owner);
        if !ecj && (of_final || (!mf.contains(Flags::STATIC) && of.contains(Flags::STATIC))) {
            let mut set = Vec::new();
            if of.contains(Flags::STATIC) {
                set.push("static");
            }
            if of_final {
                set.push("final");
            }
            let frag = self.cannot_override(m, other, false);
            self.override_error(out, pos, messages::OVERRIDE_METH, frag, vec![set.join(" ")]);
            return;
        }
        if !ecj && protection(mf) > protection(of) {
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
        let (ok, unchecked, mres, ores) = self.result_check_warned(m, other, site);
        if ok && unchecked && check.unchecked_warning {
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
            let raw_key = if !self.is_interface_class(other.owner) {
                "compiler.misc.unchecked.override"
            } else if !self.is_interface_class(m.owner) {
                "compiler.misc.unchecked.implement"
            } else {
                "compiler.misc.unchecked.clash.with"
            };
            let (frag, shown_mres, shown_ores, where_clause) =
                self.types.with_distinct_type_vars(&where_types, || {
                    (
                        merapi_diag::raw_fragment_ref(
                            raw_key,
                            format!(
                                "{} in {} {verb} {} in {}",
                                self.method_desc(m),
                                self.owner_name(m.owner),
                                self.method_desc(other),
                                self.owner_name(other.owner)
                            ),
                        ),
                        self.types.display(&mres),
                        self.types.display(&ores),
                        crate::attr::Attr::new(self, false).where_clause(&where_types),
                    )
                });
            let at = if self.sources.options.ecj.active {
                Span::new(self.file, self.ecj_return_type_range(pos))
            } else {
                Span::new(self.file, TextRange::empty(pos))
            };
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
                    .at(at),
            );
        }
        if ecj {
            if !ok && !check.ecj_unsafe_return {
                self.ecj_incompatible_return(out, pos, m, other);
                return;
            }
            self.ecj_check_against_inherited(out, pos, m, other, site);
            self.override_lints(out, pos, m, other);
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
        if let Some(mt) = self.types.mt {
            let origin = site
                .cloned()
                .unwrap_or_else(|| mt.declared_type(self.class));
            let mtype = mt.method_type(
                &origin,
                MethodId {
                    class: m.owner,
                    index: m.index as u32,
                },
            );
            let mtype_throws: Vec<Type> = match m_throws {
                Some(throws) => throws.to_vec(),
                None => mtype.throws.to_vec(),
            };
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
            let unhandled = |handled: &[Type]| {
                mtype_throws
                    .iter()
                    .rev()
                    .find(|t| !self.is_unchecked(t) && !handled.iter().any(|h| mt.is_subtype(t, h)))
                    .cloned()
            };
            let unerased = unhandled(&othrown);
            if unhandled(&mt.erasure_all(&othrown)).is_some()
                && let Some(t) = &unerased
            {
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
            if let Some(t) = &unerased {
                let frag = self.cannot_override(m, other, false);
                out.push(
                    Diagnostic::warning(crate::lint_messages::OVERRIDE_UNCHECKED_THROWN)
                        .arg(frag)
                        .arg(self.types.display(t))
                        .lint("unchecked")
                        .at(Span::new(self.file, TextRange::empty(pos))),
                );
                return;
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
            let raw_key = if !self.is_interface_class(other.owner) {
                "compiler.misc.varargs.override"
            } else if !self.is_interface_class(m.owner) {
                "compiler.misc.varargs.implement"
            } else {
                "compiler.misc.varargs.clash.with"
            };
            let frag = merapi_diag::raw_fragment_ref(
                raw_key,
                format!(
                    "{} in {} {verb} {} in {}",
                    desc(m),
                    self.owner_name(m.owner),
                    desc(other),
                    self.owner_name(other.owner)
                ),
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
                let bit = const { crate::lint::category_bit("overrides") };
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
            let generic = |c| {
                self.model
                    .complete(c)
                    .is_ok_and(|i| !i.type_params.is_empty())
            };
            let listed = self.direct_interfaces(self.class).contains(&other.owner);
            stimpl.is_some() && !(listed && !generic(other.owner))
        } else {
            !stimpl.is_some_and(|i| i.owner == other.owner && std::ptr::eq(i.info, other.info))
        }
    }

    pub fn dimension_limits(&self) -> Vec<Diagnostic> {
        let mut found: Vec<TextSize> = Vec::new();
        for (i, f) in self.info.fields.iter().enumerate() {
            if array_dims(&f.ty) > 255 {
                found.extend(self.field_pos(i).or_else(|| self.component_pos(i)));
            }
        }
        for (i, m) in self.info.methods.iter().enumerate() {
            let erased = |t: &Type| t.erasure(self.model);
            if array_dims(&erased(&m.ret)) <= 255
                && m.params.iter().all(|p| array_dims(&erased(p)) <= 255)
            {
                continue;
            }
            let implicit = matches!(
                self.header.methods.get(i),
                Some(MethodSource::RecordCanonical | MethodSource::RecordAccessor { .. })
            );
            found.extend(match self.method_pos(i) {
                None if implicit && !self.syms.ecj => Some(self.class_pos()),
                pos => pos,
            });
            if !self.syms.ecj {
                found.extend(self.deep_parameters(i, m));
            }
        }
        let mut known = rustc_hash::FxHashSet::default();
        found.retain(|pos| known.insert(*pos));
        let error = |pos| {
            Diagnostic::error(messages::LIMIT_DIMENSIONS)
                .at(Span::new(self.file, TextRange::empty(pos)))
        };
        found.into_iter().map(error).collect()
    }

    fn component_pos(&self, index: usize) -> Option<TextSize> {
        let node = self.sources.class_node(self.index)?;
        let header = ast::RecordDecl::cast(node)?.header()?;
        let name = header.components().nth(index)?.name()?;
        (!self.syms.ecj).then(|| name.text_range().start())
    }

    fn deep_parameters(&self, index: usize, m: &merapi_model::MethodInfo) -> Vec<TextSize> {
        let member = match self.header.methods.get(index) {
            Some(MethodSource::Declared { member }) => self.members().get(*member),
            _ => None,
        };
        let parameters = match member {
            Some(ast::Member::MethodDecl(d)) if d.body().is_some() => d.parameters(),
            Some(ast::Member::ConstructorDecl(d)) => d.parameters(),
            _ => None,
        };
        let listed = parameters.iter().flat_map(|list| list.params());
        let deep = listed.zip(&m.params).filter(|(_, ty)| array_dims(ty) > 255);
        deep.filter_map(|(p, _)| Some(p.name()?.text_range().start()))
            .collect()
    }

    pub fn parameter_limits(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        for (i, m) in self.info.methods.iter().enumerate() {
            if m.params.len() >= 126 {
                out.extend(self.parameter_limit(i, m));
            }
        }
        out
    }

    fn parameter_limit(&self, index: usize, m: &merapi_model::MethodInfo) -> Option<Diagnostic> {
        let ecj = self.syms.ecj;
        let outer = || self.sources.has_outer_instance(self.model, self.class);
        let first = match m.is_constructor() {
            true if ecj && self.info.flags.contains(Flags::ENUM) => 3,
            true => 1 + usize::from(outer()),
            false if ecj && m.flags.intersects(Flags::ABSTRACT | Flags::NATIVE) => 1,
            false => usize::from(!m.flags.contains(Flags::STATIC)),
        };
        let mut words = first;
        let exceeding = m.params.iter().position(|p| {
            words += match p {
                Type::Primitive(PrimitiveType::Long | PrimitiveType::Double) => 2,
                _ => 1,
            };
            words > 255
        })?;
        let source = *self.header.methods.get(index)?;
        let member = match source {
            MethodSource::Declared { member } => Some(self.members().get(member)?),
            MethodSource::RecordCanonical if !ecj => None,
            _ => return None,
        };
        if !ecj {
            let pos = match member {
                Some(ast::Member::CompactConstructorDecl(d)) => d.name()?.text_range().start(),
                Some(_) => self.method_pos(index)?,
                None => self.class_pos(),
            };
            let at = Span::new(self.file, TextRange::empty(pos));
            return Some(Diagnostic::error(messages::LIMIT_PARAMETERS).at(at));
        }
        let parameters = match member? {
            ast::Member::MethodDecl(d) => d.parameters(),
            ast::Member::ConstructorDecl(d) => d.parameters(),
            _ => None,
        };
        let (key, name) = match parameters {
            Some(list) => (
                messages::LIMIT_PARAMETERS,
                list.params().nth(exceeding)?.name()?,
            ),
            None => {
                let node = self.sources.class_node(self.index)?;
                let header = ast::RecordDecl::cast(node)?.header()?;
                let component = header.components().nth(exceeding)?;
                (messages::ECJ_LIMIT_SYNTHETIC_PARAMETERS, component.name()?)
            }
        };
        let at = Span::new(self.file, name.text_range());
        let shown = ast::token_name(&name).to_string();
        Some(Diagnostic::error(key).arg(shown).at(at))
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

    fn ecj_header_span(&self, member: &ast::Member) -> Span {
        match ecj_member_header_range(member) {
            Some(range) => Span::new(self.file, range),
            None => Span::new(self.file, TextRange::empty(self.class_pos())),
        }
    }

    fn ecj_header_span_for(&self, index: usize, fallback: TextSize) -> Span {
        let member = match self.header.methods.get(index) {
            Some(MethodSource::Declared { member }) => *member,
            _ => return Span::new(self.file, self.ecj_name_range()),
        };
        match self.members().get(member) {
            Some(m) => self.ecj_header_span(m),
            None => Span::new(self.file, TextRange::empty(fallback)),
        }
    }

    fn ecj_abstract_shown(&self) -> String {
        match self.model.complete(self.class) {
            Ok(info) if matches!(info.nesting, merapi_model::Nesting::Anonymous { .. }) => {
                self.ecj_owner_name(self.class)
            }
            _ => self.types.simple_name(self.class),
        }
    }

    fn ecj_enum_constant(&self) -> Option<String> {
        self.sources
            .class_node(self.index)?
            .parent()
            .and_then(ast::EnumConstant::cast)
            .and_then(|c| c.name())
            .map(|n| n.text().to_string())
    }

    fn ecj_declaring_abstract(&self) -> bool {
        if self.info.flags.contains(Flags::ABSTRACT) {
            return true;
        }
        if self.info.flags.contains(Flags::ENUM) && self.ecj_enum_constant().is_none() {
            return self
                .info
                .methods
                .iter()
                .any(|m| m.flags.contains(Flags::ABSTRACT));
        }
        false
    }

    fn ecj_method_modifier_checks(
        &self,
        out: &mut Vec<Diagnostic>,
        member: &ast::Member,
        minfo: &MethodInfo,
    ) {
        let f = minfo.flags;
        let declared = match member {
            ast::Member::MethodDecl(d) => crate::enter::modifier_flags(d.modifiers().as_ref()),
            _ => Flags(0),
        };
        let at = self.ecj_header_span(member);
        let selector = minfo.name.to_string();
        if self.info.is_interface() {
            if self.info.flags.contains(Flags::ANNOTATION) {
                return;
            }
            let java9 = self.sources.options.source >= 9;
            let private = java9 && declared.contains(Flags::PRIVATE);
            let default = f.contains(Flags::DEFAULT);
            let static_ = f.contains(Flags::STATIC);
            if let ast::Member::MethodDecl(d) = member
                && d.body().is_some()
                && !(private || default || static_)
            {
                out.push(Diagnostic::error(messages::INTF_METH_CANT_HAVE_BODY).at(at));
            }
            let abstract_ = f.contains(Flags::ABSTRACT)
                || (!java9 && declared.contains(Flags::PRIVATE) && !default && !static_);
            if abstract_ && f.contains(Flags::STRICT) {
                out.push(
                    Diagnostic::error(messages::ILLEGAL_STRICTFP_FOR_ABSTRACT_INTERFACE_METHOD)
                        .arg(&selector)
                        .at(at),
                );
            }
            if (default && static_) || (abstract_ && (default || static_)) {
                out.push(
                    Diagnostic::error(messages::ILLEGAL_MODIFIER_COMBINATION_FOR_INTERFACE_METHOD)
                        .arg(&selector)
                        .at(at),
                );
            }
            let mut expected = Flags::PUBLIC.0
                | Flags::ABSTRACT.0
                | Flags::STRICT.0
                | Flags::DEFAULT.0
                | Flags::STATIC.0;
            if java9 {
                expected |= Flags::PRIVATE.0;
            }
            let real = (declared.0 | (f.0 & (Flags::PUBLIC.0 | Flags::ABSTRACT.0)))
                & (Flags::PUBLIC.0
                    | Flags::PRIVATE.0
                    | Flags::PROTECTED.0
                    | Flags::STATIC.0
                    | Flags::FINAL.0
                    | Flags::SYNCHRONIZED.0
                    | Flags::VOLATILE.0
                    | Flags::TRANSIENT.0
                    | Flags::NATIVE.0
                    | Flags::ABSTRACT.0
                    | Flags::STRICT.0
                    | Flags::DEFAULT.0);
            if private
                && real & !expected == 0
                && (default || real & !(Flags::PRIVATE.0 | Flags::STATIC.0 | Flags::STRICT.0) != 0)
            {
                out.push(
                    Diagnostic::error(
                        messages::ILLEGAL_MODIFIER_COMBINATION_FOR_PRIVATE_INTERFACE_METHOD,
                    )
                    .arg(&selector)
                    .at(at),
                );
            }
            if real & !expected != 0 {
                out.push(
                    Diagnostic::error(if java9 {
                        messages::ILLEGAL_MODIFIER_FOR_INTERFACE_METHOD
                    } else {
                        messages::ILLEGAL_MODIFIER_FOR_INTERFACE_METHOD_18
                    })
                    .arg(&selector)
                    .at(at),
                );
            }
            return;
        }
        if self.info.flags.contains(Flags::ANNOTATION) {
            return;
        }
        if self.info.flags.contains(Flags::RECORD) && declared.contains(Flags::NATIVE) {
            out.push(
                Diagnostic::error(messages::ECJ_NATIVE_METHOD_IN_RECORD)
                    .arg(&selector)
                    .at(at),
            );
        }
        let abstract_ = f.contains(Flags::ABSTRACT);
        let native_strict = f.contains(Flags::NATIVE)
            && matches!(member, ast::Member::MethodDecl(d) if crate::enter::modifier_flags(d.modifiers().as_ref()).contains(Flags::STRICT));
        let mut eff = f.0;
        let access = eff & (Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0);
        let shown = self.ecj_abstract_shown();
        if access.count_ones() > 1 && (abstract_ || native_strict) {
            out.push(
                Diagnostic::error(messages::ILLEGAL_VISIBILITY_MODIFIER_COMBINATION_FOR_METHOD)
                    .arg(&shown)
                    .arg(&selector)
                    .at(at),
            );
            if eff & Flags::PUBLIC.0 != 0 {
                eff &= !(Flags::PROTECTED.0 | Flags::PRIVATE.0);
            } else {
                eff &= !Flags::PRIVATE.0;
            }
        }
        if abstract_ {
            if declared.intersects(Flags(
                Flags::TRANSIENT.0 | Flags::VOLATILE.0 | Flags::DEFAULT.0,
            )) || eff & Flags::INTERFACE.0 != 0
            {
                out.push(
                    Diagnostic::error(messages::ILLEGAL_MODIFIER_FOR_METHOD)
                        .arg(&selector)
                        .at(at),
                );
            }
            if eff
                & (Flags::PRIVATE.0
                    | Flags::STATIC.0
                    | Flags::FINAL.0
                    | Flags::SYNCHRONIZED.0
                    | Flags::NATIVE.0
                    | Flags::STRICT.0)
                != 0
            {
                out.push(
                    Diagnostic::error(messages::ILLEGAL_ABSTRACT_MODIFIER_COMBINATION_FOR_METHOD)
                        .arg(&shown)
                        .arg(&selector)
                        .at(at),
                );
            }
            if let Some(constant) = self.ecj_enum_constant() {
                out.push(
                    Diagnostic::error(messages::ABSTRACT_METHOD_IN_ENUM)
                        .arg(constant)
                        .arg(&selector)
                        .at(at),
                );
            } else if !self.ecj_declaring_abstract() {
                out.push(
                    Diagnostic::error(messages::ABSTRACT_METHOD_IN_ABSTRACT_CLASS)
                        .arg(&shown)
                        .arg(&selector)
                        .at(at),
                );
            }
            if self.info.flags.contains(Flags::ENUM)
                && self.ecj_enum_constant().is_none()
                && self.sources.enum_constants(self.index).is_empty()
            {
                out.push(
                    Diagnostic::error(messages::ENUM_ABSTRACT_METHOD_MUST_BE_IMPLEMENTED)
                        .arg(&selector)
                        .arg(self.types.display_list(&minfo.params))
                        .arg(self.types.class_display(self.class))
                        .at(at),
                );
            }
        }
        if native_strict {
            out.push(
                Diagnostic::error(messages::NATIVE_METHODS_CANNOT_BE_STRICTFP)
                    .arg(&shown)
                    .arg(&selector)
                    .at(at),
            );
        }
    }

    fn ecj_name_span(&self, member: &ast::Member) -> Option<Span> {
        let name = crate::enter::green_name_tok(member.syntax())?;
        Some(Span::new(self.file, name.range))
    }

    fn ecj_ctor_modifiers(&self, out: &mut Vec<Diagnostic>, member: &ast::Member, raw: Flags) {
        let expected = match self.info.flags.contains(Flags::ENUM) {
            true => Flags::PRIVATE.0,
            false => Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0,
        };
        if raw.0 & !expected == 0 && raw.0.count_ones() < 2 {
            return;
        }
        let at = match member {
            ast::Member::CompactConstructorDecl(_) => self.ecj_name_span(member),
            _ => None,
        }
        .unwrap_or_else(|| self.ecj_header_span(member));
        let selector = self.types.simple_name(self.class);
        let access = raw.0 & (Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0);
        if self.info.flags.contains(Flags::ENUM) {
            if raw.0 & !(Flags::PRIVATE.0 | Flags::STRICT.0) != 0 {
                out.push(Diagnostic::error(messages::ILLEGAL_MODIFIER_FOR_ENUM_CONSTRUCTOR).at(at));
            } else if raw.contains(Flags::STRICT) {
                out.push(
                    Diagnostic::error(messages::ILLEGAL_MODIFIER_FOR_CONSTRUCTOR)
                        .arg(&selector)
                        .at(at),
                );
            }
        } else if raw.0 & !(Flags::PUBLIC.0 | Flags::PRIVATE.0 | Flags::PROTECTED.0) != 0 {
            out.push(
                Diagnostic::error(messages::ILLEGAL_MODIFIER_FOR_CONSTRUCTOR)
                    .arg(&selector)
                    .at(at),
            );
        }
        if access.count_ones() > 1 {
            out.push(
                Diagnostic::error(messages::ILLEGAL_VISIBILITY_MODIFIER_COMBINATION_FOR_METHOD)
                    .arg(self.ecj_abstract_shown())
                    .arg(&selector)
                    .at(at),
            );
        }
    }

    fn ecj_ctor_checks(
        &self,
        out: &mut Vec<Diagnostic>,
        index: usize,
        member: &ast::Member,
        decl: &ast::ConstructorDecl,
        minfo: &MethodInfo,
    ) {
        let closed = decl
            .syntax()
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .any(|t| t.kind() == merapi_syntax::SyntaxKind::R_PAREN);
        if !closed {
            return;
        }
        let raw = crate::enter::modifier_flags(decl.modifiers().as_ref());
        self.ecj_ctor_modifiers(out, member, raw);
        if decl.body().is_none() && self.ends_with_semicolon(member) {
            let at = self.ecj_header_span(member);
            let m = Meth {
                owner: self.class,
                index,
                info: minfo,
            };
            out.push(
                Diagnostic::error(messages::MISSING_METHOD_BODY)
                    .arg(self.method_desc(&m))
                    .arg(self.types.class_symbol(self.class))
                    .at(at),
            );
        }
    }

    fn ecj_name_range(&self) -> TextRange {
        self.sources
            .class_node(self.index)
            .and_then(|n| ecj_type_name_range(&n))
            .unwrap_or_else(|| TextRange::empty(self.class_pos()))
    }

    fn ecj_return_type_range(&self, pos: TextSize) -> TextRange {
        self.sources
            .class_node(self.index)
            .and_then(|n| {
                n.descendants()
                    .filter_map(ast::MethodDecl::cast)
                    .find(|d| d.name().is_some_and(|t| t.text_range().start() == pos))
            })
            .and_then(|d| d.return_type().map(|t| t.syntax().text_range()))
            .unwrap_or_else(|| self.ecj_name_range())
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
                    .map(|t| self.ecj_short_type(t))
                    .unwrap_or_default();
                format!("new {base}(){{}}")
            }
            _ => self.types.display(&self.types.this_type(class)),
        }
    }

    fn ecj_inherited_owner_name(&self, other: &Meth<'_>, site: Option<&Type>) -> String {
        if let Some(mt) = self.types.mt {
            let origin = site
                .cloned()
                .unwrap_or_else(|| mt.declared_type(self.class));
            if let Some(t) = mt.as_super(&origin, other.owner) {
                let shown = self.types.display(&t);
                if let Ok(info) = self.model.complete(other.owner)
                    && matches!(info.nesting, merapi_model::Nesting::Member { .. })
                    && info
                        .flags
                        .intersects(Flags(Flags::STATIC.0 | Flags::INTERFACE.0))
                {
                    let merapi_model::Nesting::Member { outer } = info.nesting else {
                        return shown;
                    };
                    let prefix = self.ecj_raw_name(outer);
                    if shown == prefix || shown.starts_with(&format!("{prefix}.")) {
                        return shown;
                    }
                    return format!("{prefix}.{shown}");
                }
                return shown;
            }
        }
        self.ecj_owner_name(other.owner)
    }

    fn ecj_short_type(&self, t: &Type) -> String {
        self.types.display(t)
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

    fn override_query<'m>(&self, m: &Meth<'m>) -> Query<'m> {
        Query::new(
            self.model,
            m.info.name,
            &m.info.params,
            self.types.mt.is_some(),
        )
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
        let key = (abs.id(), origin);
        let tracked = self.model.completion_reads_tracked();
        let cached = if tracked {
            None
        } else {
            self.implementation_cache.borrow().get(&key).copied()
        };
        if let Some(found) = cached {
            return found.and_then(|id| {
                let info = self.model.complete(id.class).ok()?;
                let method = info.methods.get(id.index as usize)?;
                Some(Meth {
                    owner: id.class,
                    index: id.index as usize,
                    info: method,
                })
            });
        }
        let failures = merapi_model::transient_failures();
        let result = self.implementation_checked(abs, origin, false);
        if !tracked && merapi_model::transient_failures() == failures {
            self.implementation_cache
                .borrow_mut()
                .insert(key, result.as_ref().map(|found| found.id()));
        }
        result
    }

    fn implementation_checked<'m>(
        &'m self,
        abs: &Meth<'_>,
        origin: ClassId,
        check_result: bool,
    ) -> Option<Meth<'m>> {
        let mut origin = origin;
        loop {
            let found = self.implementation_in(abs, origin, check_result);
            if found.is_some() || self.sources.options.ecj.active {
                return found;
            }
            origin = self
                .sources
                .bridges
                .raw_superclass(self.model, self.types.mt?, origin)?;
        }
    }

    pub(crate) fn implementation_in_site(&self, m: MethodId, site: ClassId) -> Option<MethodId> {
        let method = Meth {
            owner: m.class,
            index: m.index as usize,
            info: self.model.method(m)?,
        };
        self.implementation_checked(&method, site, true)
            .map(|found| found.id())
    }

    fn implementation_in<'m>(
        &'m self,
        abs: &Meth<'_>,
        origin: ClassId,
        check_result: bool,
    ) -> Option<Meth<'m>> {
        let query = self.override_query(abs);
        let ecj = self.sources.options.ecj.active;
        let not_concrete = Flags(Flags::ABSTRACT.0 | if ecj { 0 } else { Flags::DEFAULT.0 });
        let mut found = Vec::new();
        let mut current = Some(origin);
        while let Some(c) = current {
            let info = self.model.complete(c).ok()?;
            let mut best = None;
            self.sources.bridges.candidates(c, info, &query, &mut found);
            if !ecj && found.len() > 1 {
                found.reverse();
            }
            for index in found.iter().map(|&i| i as usize) {
                let m = &info.methods[index];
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
                    let concrete = !m.flags.intersects(not_concrete);
                    best = Some(cand);
                    if concrete {
                        break;
                    }
                }
            }
            if best.is_some() {
                return best;
            }
            current = info.superclass_id();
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
            && !info.flags.intersects(Flags(
                Flags::ABSTRACT.0 | Flags::INTERFACE.0 | Flags::ENUM.0,
            ))
        {
            return None;
        }
        let kinds = Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0 | Flags::PRIVATE.0);
        for (index, m) in info.methods.iter().enumerate().rev() {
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
        if !self.sources.options.ecj.active {
            return self.default_provides_javac(mt, abs);
        }
        self.default_provides_any(mt, abs)
    }

    fn members_closure_order(&self, site: ClassId) -> Vec<ClassId> {
        self.members_closure_from(&[site])
    }

    fn members_closure_from(&self, roots: &[ClassId]) -> Vec<ClassId> {
        fn visit(
            cx: &ClassCx<'_>,
            c: ClassId,
            seen: &mut FxHashSet<ClassId>,
            out: &mut Vec<ClassId>,
        ) {
            if !seen.insert(c) {
                return;
            }
            out.push(c);
            if let Ok(info) = cx.model.complete(c) {
                if let Some(sup) = info.superclass_id() {
                    visit(cx, sup, seen, out);
                }
                for iface in info.interfaces.iter().filter_map(Type::class_id).rev() {
                    visit(cx, iface, seen, out);
                }
            }
        }
        let mut out = Vec::new();
        let mut seen = FxHashSet::default();
        for &root in roots {
            visit(self, root, &mut seen, &mut out);
        }
        out
    }

    fn prune_interface_candidates<'m>(&self, discovered: Vec<Meth<'m>>) -> Vec<Meth<'m>> {
        if discovered.len() <= 1 {
            return discovered;
        }
        let mut unique: Vec<Meth<'m>> = Vec::with_capacity(discovered.len());
        let mut seen = FxHashSet::default();
        for cand in discovered {
            if seen.insert(cand.id()) {
                unique.push(cand);
            }
        }
        unique.reverse();
        let mut owners: Vec<ClassId> = Vec::new();
        let mut seen_owners = FxHashSet::default();
        for cand in &unique {
            if seen_owners.insert(cand.owner) {
                owners.push(cand.owner);
            }
        }
        let kept: FxHashSet<ClassId> = owners
            .iter()
            .copied()
            .filter(|&c1| {
                !owners
                    .iter()
                    .any(|&c2| c2 != c1 && self.types.is_subclass(c2, c1))
            })
            .collect();
        unique
            .into_iter()
            .filter(|c| kept.contains(&c.owner))
            .collect()
    }

    fn interface_candidates(&self, mt: &merapi_types::Types<'_>, abs: &Meth<'_>) -> Vec<Meth<'_>> {
        let site = mt.declared_type(self.class);
        let abs_type = mt.method_type(&site, abs.id());
        let site_interface = self.is_interface_class(self.class);
        let mut discovered: Vec<Meth<'_>> = Vec::new();
        let query = self.override_query(abs);
        let mut found = Vec::new();
        for c in self.members_closure_order(self.class) {
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            self.sources.bridges.candidates(c, info, &query, &mut found);
            for index in found.iter().rev().map(|&i| i as usize) {
                let m = &info.methods[index];
                if m.is_constructor()
                    || m.flags
                        .intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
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
                if !site_interface && !self.is_interface_class(c) {
                    return vec![cand];
                }
                discovered.push(cand);
            }
        }
        self.prune_interface_candidates(discovered)
    }

    fn interface_candidate_index(
        &self,
        names: &FxHashSet<Symbol>,
        closure: &[ClassId],
    ) -> Option<CandidateIndex<'a>> {
        let failures = merapi_model::transient_failures();
        let model: &'a merapi_model::Model = self.model;
        let mut index: Vec<IndexedCandidate<'a>> = Vec::new();
        for &c in closure {
            let Ok(info) = model.complete(c) else {
                continue;
            };
            for (index_in_class, m) in info.methods.iter().enumerate().rev() {
                if !names.contains(&m.name)
                    || m.is_constructor()
                    || m.flags
                        .intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
                {
                    continue;
                }
                index.push(IndexedCandidate {
                    erased: erased_params(m),
                    cand: Meth {
                        owner: c,
                        index: index_in_class,
                        info: m,
                    },
                    inherited: std::cell::RefCell::new(None),
                    ty: std::cell::RefCell::new(None),
                    no_formals: std::cell::Cell::new(None),
                });
            }
        }
        if merapi_model::transient_failures() != failures {
            return None;
        }
        let methods = MethodIndex::new(index.iter().map(|entry| signature(entry.cand.info)));
        Some(CandidateIndex {
            entries: index,
            methods,
        })
    }

    fn interface_candidates_indexed<'m>(
        &self,
        mt: &merapi_types::Types<'_>,
        abs: &Meth<'_>,
        index: &CandidateIndex<'m>,
        types_at: Option<&SiteMethodTypes<'_>>,
    ) -> Vec<Meth<'m>> {
        let site = types_at.is_none().then(|| mt.declared_type(self.class));
        let site_interface = self.is_interface_class(self.class);
        let mut discovered: Vec<Meth<'m>> = Vec::new();
        let mut found = Vec::new();
        index.methods.candidates(
            &self.override_query(abs),
            |i| signature(index.entries[i].cand.info),
            &mut found,
        );
        let tracked = mt.model().completion_reads_tracked();
        let abs_no_formals = !tracked && !mt.is_generic(abs.owner);
        let abs_erased = if abs_no_formals {
            erased_params(abs.info)
        } else {
            ""
        };
        let mut abs_type: Option<std::sync::Arc<MethodType>> = None;
        for entry in found.iter().map(|&i| &index.entries[i as usize]) {
            if abs_no_formals {
                let cand_no_formals = match entry.no_formals.get() {
                    Some(value) => value,
                    None => {
                        let value = !mt.is_generic(entry.cand.owner);
                        entry.no_formals.set(Some(value));
                        value
                    }
                };
                if cand_no_formals && entry.erased != abs_erased {
                    continue;
                }
            }
            let cached_path = types_at.is_some() && !tracked;
            let failures = merapi_model::transient_failures();
            let inherited = if cached_path {
                let cached = {
                    let cached = entry.inherited.borrow();
                    match *cached {
                        Some((epoch, value)) if epoch == failures => Some(value),
                        _ => None,
                    }
                };
                match cached {
                    Some(value) => value,
                    None => {
                        let value = mt.is_inherited_in(entry.cand.id(), self.class);
                        if merapi_model::transient_failures() == failures {
                            *entry.inherited.borrow_mut() = Some((failures, value));
                        }
                        value
                    }
                }
            } else {
                mt.is_inherited_in(entry.cand.id(), self.class)
            };
            if !inherited {
                continue;
            }
            let cached_ty = if cached_path {
                let cached = entry.ty.borrow();
                match &*cached {
                    Some((epoch, arc)) if *epoch == failures => Some(arc.clone()),
                    _ => None,
                }
            } else {
                None
            };
            let equivalent = if entry.cand.id() == abs.id() {
                true
            } else {
                let abs_type = abs_type.get_or_insert_with(|| match types_at {
                    Some(types) => types.get(abs.id()),
                    None => mt.method_type(site.as_ref().unwrap(), abs.id()),
                });
                match types_at {
                    Some(types) if cached_path => match cached_ty {
                        Some(arc) => mt.override_equivalent(&arc, abs_type),
                        None => {
                            let arc = types.get(entry.cand.id());
                            let result = mt.override_equivalent(&arc, abs_type);
                            if merapi_model::transient_failures() == failures {
                                *entry.ty.borrow_mut() = Some((failures, arc.clone()));
                            }
                            result
                        }
                    },
                    Some(types) => mt.override_equivalent(&types.get(entry.cand.id()), abs_type),
                    None => mt.override_equivalent(
                        &mt.method_type(site.as_ref().unwrap(), entry.cand.id()),
                        abs_type,
                    ),
                }
            };
            if !equivalent {
                continue;
            }
            if !site_interface && !self.is_interface_class(entry.cand.owner) {
                return vec![Meth {
                    owner: entry.cand.owner,
                    index: entry.cand.index,
                    info: entry.cand.info,
                }];
            }
            discovered.push(Meth {
                owner: entry.cand.owner,
                index: entry.cand.index,
                info: entry.cand.info,
            });
        }
        self.prune_interface_candidates(discovered)
    }

    fn default_provides_javac(&self, mt: &merapi_types::Types<'_>, abs: &Meth<'_>) -> bool {
        let candidates = self.interface_candidates(mt, abs);
        let Some(head) = candidates.first() else {
            return false;
        };
        if head.id() == abs.id() {
            return false;
        }
        if self.types.is_subclass(head.owner, abs.owner)
            && self.overrides_checked(head, abs, head.owner, true)
        {
            return true;
        }
        !head.info.flags.contains(Flags::ABSTRACT)
            && !head.info.flags.contains(Flags::DEFAULT)
            && self.overrides_checked(head, abs, self.class, true)
    }

    fn default_provides_any(&self, mt: &merapi_types::Types<'_>, abs: &Meth<'_>) -> bool {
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

    fn acyclic_hierarchy(
        &self,
        class: ClassId,
        path: &mut Vec<ClassId>,
        done: &mut FxHashSet<ClassId>,
    ) -> bool {
        if done.contains(&class) {
            return true;
        }
        if path.contains(&class) {
            return false;
        }
        let Ok(info) = self.model.complete(class) else {
            return true;
        };
        path.push(class);
        let supers = info
            .superclass_id()
            .into_iter()
            .chain(info.interfaces.iter().filter_map(Type::class_id));
        for sup in supers {
            if !self.acyclic_hierarchy(sup, path, done) {
                return false;
            }
        }
        path.pop();
        done.insert(class);
        true
    }

    pub fn check_implementations(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let origin = self.class;
        let origin_interface = self.info.is_interface();
        if self.sources.options.ecj.active {
            for (index, clashes, checked) in self.ecj_current_plans() {
                if matches!(
                    self.header.methods.get(*index),
                    Some(crate::enter::MethodSource::Declared { .. })
                ) {
                    continue;
                }
                let Some(info) = self.info.methods.get(*index) else {
                    continue;
                };
                let m = Meth {
                    owner: origin,
                    index: *index,
                    info,
                };
                let pos = self.method_pos(*index).unwrap_or_else(|| self.class_pos());
                self.ecj_replay_plan(&mut out, pos, &m, clashes, checked);
            }
            return out;
        }
        let closure = match self.types.mt {
            Some(mt)
                if self.acyclic_hierarchy(origin, &mut Vec::new(), &mut FxHashSet::default()) =>
            {
                mt.closure(&mt.declared_type(origin))
                    .iter()
                    .filter_map(Type::class_id)
                    .collect()
            }
            _ => match self.model.self_and_supertypes(origin) {
                Ok(closure) => closure,
                Err(_) => return out,
            },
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
                if (imp.owner == abs.owner && std::ptr::eq(imp.info, abs.info))
                    || self.is_interface_class(imp.owner) != origin_interface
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
                let from = out.len();
                self.check_override_pair(&mut out, pos, &imp, &abs, None);
                for d in &mut out[from..] {
                    if matches!(d.lint, Some("unchecked" | "overrides")) {
                        d.declared_at = Some(self.class_pos());
                    }
                }
            }
        }
        out
    }

    pub fn check_synthetic_implementations(
        &self,
        bounds: &[Type],
        pos: TextSize,
        desc: Option<MethodId>,
    ) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let Some(mt) = self.types.mt else {
            return out;
        };
        let site = match bounds {
            [one] => one.clone(),
            _ => mt.make_intersection(bounds.to_vec()),
        };
        let closure: Vec<ClassId> = mt
            .closure(&site)
            .iter()
            .filter_map(Type::class_id)
            .collect();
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
                let desc_imp = desc.and_then(|d| {
                    let info = self.model.method(d)?;
                    (info.name == absm.name
                        && !info.is_constructor()
                        && !info.is_static_init()
                        && self.types.is_subclass(d.class, lc)
                        && {
                            let params: Vec<Type> = info
                                .params
                                .iter()
                                .map(|p| mt.member_type_of(&site, d.class, p, false))
                                .collect();
                            params == abs_params || params == abs_erased
                        })
                    .then_some(Meth {
                        owner: d.class,
                        index: d.index as usize,
                        info,
                    })
                });
                let merged_throws = desc_imp.is_some()
                    && desc.is_some_and(|d| {
                        mt.find_descriptor_type(&site)
                            .is_ok_and(|t| t.throws != mt.method_type(&site, d).throws)
                    });
                let synthetic = if desc_imp.is_none() {
                    desc.and_then(|d| {
                        let info = self.model.method(d)?;
                        let params_ok = info.name == absm.name
                            && !info.is_constructor()
                            && !info.is_static_init()
                            && {
                                let params: Vec<Type> = info
                                    .params
                                    .iter()
                                    .map(|p| mt.member_type_of(&site, d.class, p, false))
                                    .collect();
                                params == abs_params || params == abs_erased
                            };
                        params_ok.then_some(Meth {
                            owner: d.class,
                            index: d.index as usize,
                            info,
                        })
                    })
                } else {
                    None
                };
                let synthetic_throws = synthetic.as_ref().and_then(|_| {
                    let class = site.class_id().or_else(|| {
                        mt.closure(&site)
                            .iter()
                            .filter_map(|t| t.class_id())
                            .find(|&c| mt.find_descriptor_symbol(c).ok() == desc)
                    });
                    if let Some(class) = class {
                        let declared = mt.declared_type(class);
                        mt.find_descriptor_type(&declared)
                            .ok()
                            .map(|t| t.throws.into_vec())
                    } else {
                        mt.find_descriptor_type(&site)
                            .ok()
                            .map(|t| t.throws.into_vec())
                    }
                });
                let desc_imp_present = desc_imp.is_some();
                let imp = desc_imp
                    .or(synthetic)
                    .or_else(|| self.intersection_implementation(mt, &site, &abs, false));
                let Some(imp) = imp else {
                    continue;
                };
                if imp.owner == abs.owner && std::ptr::eq(imp.info, abs.info) {
                    continue;
                }
                let start = out.len();
                if desc_imp_present {
                    self.check_override_pair(&mut out, pos, &imp, &abs, Some(&site));
                    if merged_throws {
                        let added = out.split_off(start);
                        out.extend(
                            added
                                .into_iter()
                                .filter(|d| d.key != messages::OVERRIDE_METH_DOESNT_THROW),
                        );
                    }
                } else {
                    self.check_override_pair_with(
                        &mut out,
                        pos,
                        &imp,
                        &abs,
                        Some(&site),
                        OverrideCheck {
                            unchecked_warning: true,
                            ecj_unsafe_return: false,
                        },
                        synthetic_throws.as_deref(),
                    );
                }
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
            let missing = info
                .class_bound
                .iter()
                .chain(info.interface_bounds.iter())
                .filter_map(Type::class_id)
                .map(|b| crate::enter::javac_noncyclic_missing(self.model, b))
                .find(|m| !m.is_empty());
            if let Some(missing) = missing {
                let at = Span::new(self.file, TextRange::empty(crate::attr::start(&param)));
                out.extend(crate::enter::missing_lookup_access(
                    self.model, &missing, at,
                ));
            }
            let count = info.class_bound.iter().count() + info.interface_bounds.len();
            if count < 2 || info.bound_diagnosed {
                continue;
            }
            let bounds: Vec<Type> = info
                .class_bound
                .iter()
                .chain(info.interface_bounds.iter())
                .cloned()
                .collect();
            let pos = crate::attr::start(&param);
            if ast::TypeParameter::cast(param).is_some_and(|p| p.bounds().len() == count) {
                out.extend(self.check_intersection(&bounds, pos));
            }
        }
        for (&var, param) in vars
            .iter()
            .zip(params.children().filter_map(ast::TypeParameter::cast))
        {
            if self
                .model
                .type_var_info(var)
                .is_none_or(|info| info.bound_diagnosed)
            {
                continue;
            }
            let at = Span::new(
                self.file,
                TextRange::empty(crate::attr::start(param.syntax())),
            );
            self.report_class_bounds(&mut out, &Type::TypeVar(var), at);
        }
        out
    }

    pub(crate) fn check_intersection(&self, bounds: &[Type], pos: TextSize) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let Some(mt) = self.types.mt else {
            return out;
        };
        if bounds.len() < 2 || !bounds.iter().all(|t| matches!(t, Type::Class(_))) {
            return out;
        }
        let site = mt.make_intersection(bounds.to_vec());
        self.check_intersection_supertypes(mt, &mut out, &site, pos);
        self.check_intersection_defaults(mt, &mut out, &site, pos);
        let at = Span::new(self.file, TextRange::empty(pos));
        self.report_class_bounds(&mut out, &site, at);
        out.extend(self.check_synthetic_implementations(bounds, pos, None));
        out
    }

    pub(crate) fn report_class_bounds(&self, out: &mut Vec<Diagnostic>, ty: &Type, at: Span) {
        let Some(mt) = self.types.mt else {
            return;
        };
        for (class, old, new) in mt.class_bound_conflicts(ty) {
            out.push(
                Diagnostic::error(messages::CANT_INHERIT_DIFF_ARG)
                    .arg(self.types.class_display(class))
                    .arg(self.plain_type_list(&old))
                    .arg(self.plain_type_list(&new))
                    .at(at),
            );
        }
    }

    fn plain_type_list(&self, types: &[Type]) -> String {
        merapi_diag::names::qualified(&self.types.display_list(types), Some(&self.types))
            .into_owned()
    }

    fn check_intersection_supertypes(
        &self,
        mt: &merapi_types::Types<'_>,
        out: &mut Vec<Diagnostic>,
        site: &Type,
        pos: TextSize,
    ) {
        let mut supertypes = mt.interfaces(site);
        if let Some(sup) = mt.supertype(site)
            && sup.class_id().is_some_and(|c| {
                self.model
                    .complete(c)
                    .is_ok_and(|i| i.flags.contains(Flags::ABSTRACT))
            })
        {
            supertypes.insert(0, sup);
        }
        let mut inherited = rustc_hash::FxHashMap::default();
        let mut incompat_cache = rustc_hash::FxHashMap::default();
        for l in 0..supertypes.len() {
            let parameterized = matches!(&supertypes[l], Type::Class(c) if !c.args.is_empty());
            let others = parameterized.then_some(l).into_iter().chain(0..l);
            for m in others {
                let known = out.len();
                let first = mt.capture(&supertypes[l]);
                if m == l && first != supertypes[l] {
                    continue;
                }
                let second = mt.capture(&supertypes[m]);
                if !self.compatible_abstracts(
                    mt,
                    out,
                    &first,
                    &second,
                    site,
                    Some(pos),
                    &mut inherited,
                    &mut incompat_cache,
                ) {
                    for d in &mut out[known..] {
                        d.where_clause = self.types.take_capture_where();
                    }
                    return;
                }
            }
        }
        self.check_compatible_concretes(mt, out, site, pos);
    }

    fn check_intersection_defaults(
        &self,
        mt: &merapi_types::Types<'_>,
        out: &mut Vec<Diagnostic>,
        site: &Type,
        pos: TextSize,
    ) {
        let closure = self.intersection_closure(mt, site);
        let mut found = Vec::new();
        for &c in &closure {
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            for (index, m) in info.methods.iter().enumerate().rev() {
                let abs = Meth {
                    owner: c,
                    index,
                    info: m,
                };
                if !m.flags.contains(Flags::DEFAULT) || !self.intersection_inherits(site, abs.id())
                {
                    continue;
                }
                let abs_type = mt.method_type(site, abs.id());
                let query = self.override_query(&abs);
                let mut discovered = Vec::new();
                'candidates: for &owner in &closure {
                    let Ok(info) = self.model.complete(owner) else {
                        continue;
                    };
                    self.sources
                        .bridges
                        .candidates(owner, info, &query, &mut found);
                    for index in found.iter().rev().map(|&i| i as usize) {
                        let cand = Meth {
                            owner,
                            index,
                            info: &info.methods[index],
                        };
                        if cand
                            .info
                            .flags
                            .intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
                            || !self.intersection_inherits(site, cand.id())
                            || !mt.override_equivalent(&mt.method_type(site, cand.id()), &abs_type)
                        {
                            continue;
                        }
                        if !self.is_interface_class(owner) {
                            discovered.clear();
                            break 'candidates;
                        }
                        discovered.push(cand);
                    }
                }
                let prov = self.prune_interface_candidates(discovered);
                let Some((s1, s2, verb)) = default_conflict(&prov) else {
                    continue;
                };
                let first = mt.declared_type(s1.class);
                let second = mt.declared_type(s2.class);
                out.push(
                    Diagnostic::error(messages::TYPES_INCOMPATIBLE)
                        .arg(self.types.display(&first))
                        .arg(self.types.display(&second))
                        .arg(format!(
                            "class {} inherits {verb} for {}({}) from types {} and {}",
                            self.types.display(site),
                            m.name,
                            self.types.display_list(&abs_type.params),
                            self.types.class_display(s1.class),
                            self.types.class_display(s2.class)
                        ))
                        .at(Span::new(self.file, TextRange::empty(pos))),
                );
                return;
            }
        }
    }

    pub(crate) fn intersection_members(
        &self,
        mt: &merapi_types::Types<'_>,
        site: &Type,
    ) -> Vec<MethodId> {
        self.intersection_closure(mt, site)
            .into_iter()
            .flat_map(|c| self.method_ids(c).into_iter().rev())
            .map(|(id, _)| id)
            .filter(|&id| self.intersection_inherits(site, id))
            .collect()
    }

    pub(crate) fn preempts_in_intersection(
        &self,
        mt: &merapi_types::Types<'_>,
        site: &Type,
        a: MethodId,
        b: MethodId,
    ) -> bool {
        let meth = |id: MethodId| {
            self.model.method(id).map(|info| Meth {
                owner: id.class,
                index: id.index as usize,
                info,
            })
        };
        a != b
            && meth(a).zip(meth(b)).is_some_and(|(a, b)| {
                a.info.name == b.info.name
                    && self.overrides_in_intersection(mt, site, &a, &b, false)
            })
    }

    fn intersection_closure(&self, mt: &merapi_types::Types<'_>, site: &Type) -> Vec<ClassId> {
        let mut roots: Vec<ClassId> = mt
            .supertype(site)
            .iter()
            .filter_map(Type::class_id)
            .collect();
        roots.extend(mt.interfaces(site).iter().rev().filter_map(Type::class_id));
        self.members_closure_from(&roots)
    }

    fn intersection_superclass(&self, site: &Type) -> ClassId {
        match site {
            Type::Intersection(i) => i.components.first().and_then(Type::class_id),
            _ => None,
        }
        .filter(|&c| !self.is_interface_class(c))
        .unwrap_or(self.syms.object)
    }

    fn intersection_inherits(&self, site: &Type, id: MethodId) -> bool {
        let (Some(mt), Some(m)) = (self.types.mt, self.model.method(id)) else {
            return false;
        };
        !m.is_constructor()
            && !m.is_static_init()
            && !m.flags.contains(Flags::PRIVATE)
            && mt.is_inherited_in(id, self.intersection_superclass(site))
            && !(m.flags.contains(Flags::STATIC) && self.is_interface_class(id.class))
    }

    fn intersection_implementation<'m>(
        &'m self,
        mt: &merapi_types::Types<'_>,
        site: &Type,
        ms: &Meth<'_>,
        check_result: bool,
    ) -> Option<Meth<'m>> {
        let sup = self.intersection_superclass(site);
        let not_concrete = Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0);
        let query = self.override_query(ms);
        let mut found = Vec::new();
        for c in self.superclass_chain(sup) {
            let info = self.model.complete(c).ok()?;
            self.sources.bridges.candidates(c, info, &query, &mut found);
            let mut best = None;
            for index in found.iter().rev().map(|&i| i as usize) {
                let cand = Meth {
                    owner: c,
                    index,
                    info: &info.methods[index],
                };
                if cand
                    .info
                    .flags
                    .intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
                    || !self.overrides_in_intersection(mt, site, &cand, ms, check_result)
                {
                    continue;
                }
                let concrete = !cand.info.flags.intersects(not_concrete);
                best = Some(cand);
                if concrete {
                    break;
                }
            }
            if best.is_some() {
                return best;
            }
        }
        let raw = |t: &Type| {
            mt.is_raw(t)
                || t.class_id()
                    .is_some_and(|c| crate::bridges::derived_raw(self.model, mt, c))
        };
        match site {
            Type::Intersection(i) if i.components.iter().any(raw) => {
                self.implementation_checked(ms, sup, check_result)
            }
            _ => None,
        }
    }

    fn overrides_in_intersection(
        &self,
        mt: &merapi_types::Types<'_>,
        site: &Type,
        m: &Meth<'_>,
        other: &Meth<'_>,
        check_result: bool,
    ) -> bool {
        if m.id() == other.id() {
            return true;
        }
        if m.info.is_constructor() || other.info.is_constructor() {
            return false;
        }
        if self.types.is_subclass(m.owner, other.owner)
            && self.overrides_checked(m, other, m.owner, check_result)
        {
            return true;
        }
        if m.info.flags.contains(Flags::ABSTRACT)
            || !other
                .info
                .flags
                .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
            || !other
                .info
                .flags
                .intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
            || !self.intersection_inherits(site, m.id())
        {
            return false;
        }
        let mine = mt.method_type(site, m.id());
        let theirs = mt.method_type(site, other.id());
        mt.is_sub_signature(&mine, &theirs)
            && (!check_result || mt.result_subtype(&mine, &theirs, &mut Warner::new()))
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
        let mut inherited = rustc_hash::FxHashMap::default();
        let mut incompat_cache = rustc_hash::FxHashMap::default();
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
                    &mut inherited,
                    &mut incompat_cache,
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
                    &mut inherited,
                    &mut incompat_cache,
                ) {
                    return out;
                }
            }
        }
        self.check_compatible_concretes(mt, &mut out, &site, self.class_pos());
        out
    }

    fn check_compatible_concretes(
        &self,
        mt: &merapi_types::Types<'_>,
        out: &mut Vec<Diagnostic>,
        site: &Type,
        pos: TextSize,
    ) {
        let Some(sup) = mt.supertype(site).filter(|t| matches!(t, Type::Class(_))) else {
            return;
        };
        let mut chain = Vec::new();
        let mut seen = FxHashSet::default();
        let mut cur = Some(sup.clone());
        while let Some(t @ Type::Class(_)) = cur {
            if !seen.insert(t.class_id()) {
                break;
            }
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
            let imp = match site {
                Type::Intersection(_) => self
                    .intersection_inherits(site, id)
                    .then(|| self.intersection_implementation(mt, site, &meth, true))
                    .flatten(),
                _ => mt
                    .is_inherited_in(id, self.class)
                    .then(|| self.implementation_checked(&meth, self.class, true))
                    .flatten(),
            };
            let known = imp.is_some_and(|imp| imp.owner == id.class && std::ptr::eq(imp.info, m));
            cache.borrow_mut().insert(id, known);
            known
        };
        let index = MethodIndex::new(members.iter().map(|&(_, _, m)| signature(m)));
        let mut same = Vec::new();
        let mut member_types: Vec<Option<std::sync::Arc<MethodType>>> = vec![None; members.len()];
        let mut conflicts: Vec<(usize, usize)> = Vec::new();
        for (i, &(k1, id1, s1)) in members.iter().enumerate() {
            if k1 >= generic {
                break;
            }
            let query = Query::new(self.model, s1.name, &s1.params, true);
            index.candidates(&query, |j| signature(members[j].2), &mut same);
            same.retain(|&j| members[j as usize].2.params.len() == s1.params.len());
            if same.len() <= 1 {
                continue;
            }
            let st1 = member_types[i].get_or_insert_with(|| mt.method_type(&chain[k1], id1));
            let unchanged = if mt.is_raw(&chain[k1]) {
                let kept = |t: &Type| {
                    let mut t = t;
                    while let Type::Array(element) = t {
                        t = element;
                    }
                    matches!(t, Type::Primitive(_) | Type::Void)
                };
                s1.type_params.is_empty()
                    && s1.throws.is_empty()
                    && s1.params.iter().chain([&s1.ret]).all(kept)
            } else {
                mt.declared_method_type(id1).is_some_and(|d| d == **st1)
            };
            if unchanged || !inherited_impl(id1, s1) {
                continue;
            }
            for j in same.iter().map(|&j| j as usize) {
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
        let at = TextRange::empty(pos);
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
            let key = messages::CONCRETE_INHERITANCE_CONFLICT;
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
        self.type_closure_in(mt, t, false, skip, map);
    }

    fn type_closure_in(
        &self,
        mt: &merapi_types::Types<'_>,
        t: &Type,
        erased: bool,
        skip: &[(ClassId, Type)],
        map: &mut Vec<(ClassId, Type)>,
    ) {
        let Some(c) = t.class_id() else {
            return;
        };
        if !matches!(t, Type::Class(_)) || skip.iter().any(|(k, _)| *k == c) {
            return;
        }
        let javac = !self.sources.options.ecj.active;
        if let Some(slot) = map.iter_mut().find(|(k, _)| *k == c) {
            if javac {
                slot.1 = t.clone();
            }
            return;
        }
        map.push((c, t.clone()));
        let erased = javac && (erased || mt.is_raw(t));
        let lower = |s: Type| if erased { mt.erasure(&s) } else { s };
        if let Some(sup) = mt.supertype(t) {
            self.type_closure_in(mt, &lower(sup), erased, skip, map);
        }
        for i in mt.interfaces(t) {
            self.type_closure_in(mt, &lower(i), erased, skip, map);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compatible_abstracts(
        &self,
        mt: &merapi_types::Types<'_>,
        out: &mut Vec<Diagnostic>,
        t1: &Type,
        t2: &Type,
        site: &Type,
        compound: Option<TextSize>,
        inherited: &mut rustc_hash::FxHashMap<MethodId, (u64, bool)>,
        incompat_cache: &mut rustc_hash::FxHashMap<(Type, Type), (u64, bool)>,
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
        for (c3, t3) in &closure1 {
            for (c4, t4) in &closure2 {
                let cacheable = !mt.model().completion_reads_tracked();
                if cacheable && self.sources.bridges.unrelated(*c3, *c4) {
                    continue;
                }
                let failures = merapi_model::transient_failures();
                if cacheable
                    && let Some(&(epoch, _)) = incompat_cache.get(&(t3.clone(), t4.clone()))
                    && epoch == failures
                {
                    continue;
                }
                if self.direct_incompatibility(mt, out, t3, t4, site, compound, inherited) {
                    return false;
                }
                if cacheable
                    && !mt.model().completion_reads_tracked()
                    && merapi_model::transient_failures() == failures
                {
                    incompat_cache.insert((t3.clone(), t4.clone()), (failures, false));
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
        compound: Option<TextSize>,
        inherited: &mut rustc_hash::FxHashMap<MethodId, (u64, bool)>,
    ) -> bool {
        let pos = compound.unwrap_or_else(|| self.class_pos());
        let common = |id1, id2, st1: &MethodType, st2: &MethodType| {
            self.common_overrider(mt, id1, id2, st1, st2, site)
        };
        let (Some(c1), Some(c2)) = (t1.class_id(), t2.class_id()) else {
            return false;
        };
        let mut usable = |id: MethodId, m: &MethodInfo| {
            !m.is_constructor()
                && !m.is_static_init()
                && !m.flags.contains(Flags::SYNTHETIC)
                && if compound.is_some() {
                    self.intersection_inherits(site, id)
                } else if mt.model().completion_reads_tracked() {
                    mt.is_inherited_in(id, self.class)
                } else {
                    let failures = merapi_model::transient_failures();
                    if let Some(&(epoch, value)) = inherited.get(&id)
                        && epoch == failures
                    {
                        value
                    } else {
                        let value = mt.is_inherited_in(id, self.class);
                        if merapi_model::transient_failures() == failures {
                            inherited.insert(id, (failures, value));
                        }
                        value
                    }
                }
        };
        let Ok(info1) = self.model.complete(c1) else {
            return false;
        };
        let Ok(info2) = self.model.complete(c2) else {
            return false;
        };
        let mut usable2: Option<Vec<u8>> = None;
        let mut types2: Option<Vec<Option<std::sync::Arc<MethodType>>>> = None;
        let index2 = self.sources.bridges.index(c2, info2);
        let mut name_indices = Vec::new();
        let mut related = false;
        for (i1, s1) in info1.methods.iter().enumerate().rev() {
            let query = Query::new(self.model, s1.name, &s1.params, true);
            candidates_in(info2, index2.as_deref(), &query, &mut name_indices);
            if c1 == c2 {
                name_indices.retain(|&i2| i2 as usize != i1);
            }
            if name_indices.is_empty() {
                continue;
            }
            related = true;
            name_indices.reverse();
            let id1 = MethodId {
                class: c1,
                index: i1 as u32,
            };
            if !usable(id1, s1) {
                continue;
            }
            let abs = Meth {
                owner: c1,
                index: i1,
                info: s1,
            };
            let mut implemented = false;
            let mut implement_checked = false;
            let mut st1 = None;
            for &i2 in &name_indices {
                let i2 = i2 as usize;
                let s2 = &info2.methods[i2];
                let id2 = MethodId {
                    class: c2,
                    index: i2 as u32,
                };
                if id1 == id2 {
                    continue;
                }
                let usable2 = usable2.get_or_insert_with(|| vec![0; info2.methods.len()]);
                let ok2 = match usable2[i2] {
                    0 => {
                        let r = usable(id2, s2);
                        usable2[i2] = if r { 2 } else { 1 };
                        r
                    }
                    1 => false,
                    _ => true,
                };
                if !ok2 {
                    continue;
                }
                if s1.params.len() != s2.params.len() {
                    continue;
                }
                if !implement_checked {
                    implement_checked = true;
                    let imp = match compound {
                        None => self.implementation(&abs, self.class),
                        Some(_) => self.intersection_implementation(mt, site, &abs, false),
                    };
                    if let Some(imp) = imp
                        && !imp
                            .info
                            .flags
                            .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
                    {
                        implemented = true;
                        break;
                    }
                }
                let types2 = types2.get_or_insert_with(|| vec![None; info2.methods.len()]);
                let st1 = &*st1.get_or_insert_with(|| mt.method_type(t1, id1));
                let st2 = types2[i2].get_or_insert_with(|| mt.method_type(t2, id2));
                if !mt.override_equivalent(st1, st2) {
                    let same_erasure = s1
                        .params
                        .iter()
                        .zip(&s2.params)
                        .all(|(p, q)| p.erasure(self.model) == q.erasure(self.model));
                    if !same_erasure || common(id1, id2, st1, st2) {
                        continue;
                    }
                    let p1 = mt.method_type(site, id1).params.clone();
                    let p2 = mt.method_type(site, id2).params.clone();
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
                let covariant = refs
                    && (mt.covariant_return_type(&rt1, &rt2, &mut Warner::new())
                        || mt.covariant_return_type(&rt2, &rt1, &mut Warner::new()));
                let compat = mt.is_same_type(&rt1, &rt2) || covariant || common(id1, id2, st1, st2);
                if compat {
                    continue;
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
            if implemented {
                continue;
            }
        }
        if !related && !mt.model().completion_reads_tracked() {
            self.sources.bridges.note_unrelated(c1, c2);
        }
        false
    }

    fn common_overrider(
        &self,
        mt: &merapi_types::Types<'_>,
        id1: MethodId,
        id2: MethodId,
        _st1: &MethodType,
        _st2: &MethodType,
        site: &Type,
    ) -> bool {
        let st1 = mt.method_type(site, id1);
        let st2 = mt.method_type(site, id2);
        let mut closure = Vec::new();
        match site {
            Type::Intersection(i) => {
                for t in i.components.iter() {
                    self.type_closure(mt, t, &[], &mut closure);
                }
            }
            _ => self.type_closure(mt, site, &[], &mut closure),
        }
        let Some(name) = self.model.method(id1).map(|m| m.name) else {
            return false;
        };
        for (c, _) in &closure {
            let Ok(info) = self.model.complete(*c) else {
                continue;
            };
            for (index, s3) in info.methods.iter().enumerate() {
                let id3 = MethodId {
                    class: *c,
                    index: index as u32,
                };
                if id3 == id1
                    || id3 == id2
                    || s3.name != name
                    || s3.is_constructor()
                    || s3
                        .flags
                        .intersects(Flags(Flags::BRIDGE.0 | Flags::SYNTHETIC.0))
                {
                    continue;
                }
                let st3 = mt.method_type(site, id3);
                if mt.override_equivalent(&st3, &st1)
                    && mt.override_equivalent(&st3, &st2)
                    && mt.return_type_substitutable(&st3, &st1)
                    && mt.return_type_substitutable(&st3, &st2)
                {
                    return true;
                }
            }
        }
        false
    }

    pub fn check_default_method_clashes(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let Some(mt) = self.types.mt else {
            return out;
        };
        let site = mt.declared_type(self.class);
        let mut reported: Vec<(Symbol, Vec<Type>)> = Vec::new();
        let mut seen = FxHashSet::default();
        let mut default_methods: Vec<Meth<'_>> = Vec::new();
        let closure = self.members_closure_order(self.class);
        for &c in &closure {
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            for (index_in_class, m) in info.methods.iter().enumerate().rev() {
                if !m.flags.contains(Flags::DEFAULT) || m.is_constructor() {
                    continue;
                }
                let id = MethodId {
                    class: c,
                    index: index_in_class as u32,
                };
                if !seen.insert(id) || !mt.is_inherited_in(id, self.class) {
                    continue;
                }
                default_methods.push(Meth {
                    owner: c,
                    index: index_in_class,
                    info: m,
                });
            }
        }
        let index = if default_methods.len() > 2 {
            let names: FxHashSet<Symbol> = default_methods.iter().map(|m| m.info.name).collect();
            self.interface_candidate_index(&names, &closure)
        } else {
            None
        };
        let types_at = if index.is_some() && !mt.model().completion_reads_tracked() {
            Some(SiteMethodTypes::new(mt, self.class))
        } else {
            None
        };
        for abs in default_methods {
            let prov = match &index {
                Some(found) => {
                    self.interface_candidates_indexed(mt, &abs, found, types_at.as_ref())
                }
                None => self.interface_candidates(mt, &abs),
            };
            if prov.len() < 2 {
                continue;
            }
            let mty = match &types_at {
                Some(types) => types.get(abs.id()),
                None => mt.method_type(&site, abs.id()),
            };
            let Some((s1, s2, verb)) = default_conflict(&prov) else {
                continue;
            };
            let key = (abs.info.name, mty.params.to_vec());
            if !reported.contains(&key) {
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
                    abs.info.name,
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
        }
        out
    }

    fn sites_for_override(&self) -> &[ClassId] {
        self.override_sites.get_or_init(|| {
            let mut sites = Vec::new();
            let mut seen = FxHashSet::default();
            for (i, t) in self.superclass_chain(self.class).into_iter().enumerate() {
                if i > 0 && seen.insert(t) {
                    sites.push(t);
                }
                for d in self.direct_interfaces(t) {
                    if seen.insert(d) {
                        sites.push(d);
                    }
                }
            }
            sites
        })
    }

    fn override_methods_by_name(
        &self,
    ) -> &rustc_hash::FxHashMap<Symbol, Vec<(MethodId, &'a MethodInfo)>> {
        self.override_methods.get_or_init(|| {
            let model: &'a merapi_model::Model = self.model;
            let mut index: rustc_hash::FxHashMap<Symbol, Vec<(MethodId, &'a MethodInfo)>> =
                rustc_hash::FxHashMap::default();
            for &site in self.sites_for_override() {
                let Ok(info) = model.complete(site) else {
                    continue;
                };
                for (oindex, other) in info.methods.iter().enumerate().rev() {
                    index.entry(other.name).or_default().push((
                        MethodId {
                            class: site,
                            index: oindex as u32,
                        },
                        other,
                    ));
                }
            }
            index
        })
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
            let mut signatures = FxHashSet::default();
            let mut shadowed = Vec::new();
            for (index, method) in self.info.methods.iter().enumerate() {
                if !method.is_constructor()
                    && !signatures.insert((method.name, erased_params(method)))
                {
                    shadowed.push(index as u32);
                }
            }
            if !shadowed.is_empty() {
                out.retain(|&(_, id, _)| {
                    id.class != self.class || shadowed.binary_search(&id.index).is_err()
                });
            }
            out.sort_by_key(|&(name, _, _)| name);
            out
        })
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
        let slice = &members[start..end];
        let cands: Vec<(MethodId, &MethodInfo)> = {
            let clashed = self.clashed.borrow();
            let clashed_empty = clashed.is_empty();
            slice
                .iter()
                .filter(|&&(_, id, _)| {
                    id.class != self.class
                        || clashed_empty
                        || !clashed.contains(&(id.index as usize))
                })
                .map(|&(_, id, info)| (id, info))
                .collect()
        };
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
            let mut groups: rustc_hash::FxHashMap<&str, (u32, bool)> =
                rustc_hash::FxHashMap::default();
            for &key in &keys {
                groups.entry(key).or_default().0 += 1;
            }
            let paired: Vec<bool> = keys.iter().map(|key| groups[key].0 > 1).collect();
            if !paired.contains(&true) {
                return;
            }
            let erased: Vec<Type> = m
                .info
                .params
                .iter()
                .map(|p| p.erasure(self.model))
                .collect();
            for (a, &(c, cinfo)) in cands.iter().enumerate() {
                if c == sym
                    || (paired[a]
                        && cinfo.params.len() == erased.len()
                        && cinfo
                            .params
                            .iter()
                            .zip(&erased)
                            .all(|(p, e)| !plain(p) || p.erasure(self.model) == *e))
                {
                    groups.entry(keys[a]).or_default().1 = true;
                }
            }
            (0..n).map(|a| paired[a] && groups[keys[a]].1).collect()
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
                let (sym_desc, other_desc, owner1, owner2, where_clause) =
                    self.types.with_distinct_type_vars(&shown, || {
                        (
                            self.method_desc(m),
                            self.method_desc(&other),
                            self.owner_name(m.owner),
                            self.owner_name(s.class),
                            crate::attr::Attr::new(self, false).where_clause(&shown),
                        )
                    });
                out.push(
                    Diagnostic::error(messages::NAME_CLASH_SAME_ERASURE_NO_HIDE)
                        .arg(sym_desc)
                        .arg(owner1)
                        .arg(other_desc)
                        .arg(owner2)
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
                                self.types.simple_name(self.class)
                            },
                        )
                };
                let site = mt.declared_type(self.class);
                let p1 = mt.method_type(&site, m1).params.clone();
                let p2 = mt.method_type(&site, m2).params.clone();
                let shown: Vec<Type> = p1.iter().chain(p2.iter()).cloned().collect();
                let (s1, s2, o1, o2, where_clause) =
                    self.types.with_distinct_type_vars(&shown, || {
                        (
                            self.types.display_list(&p1),
                            self.types.display_list(&p2),
                            self.owner_name(m1.class),
                            self.owner_name(m2.class),
                            crate::attr::Attr::new(self, false).where_clause(&shown),
                        )
                    });
                out.push(
                    d.arg(name)
                        .arg(s1)
                        .arg(o1)
                        .arg(name)
                        .arg(s2)
                        .arg(o2)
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
            if self.sources.options.ecj.active {
                match member {
                    ast::Member::ConstructorDecl(decl) => {
                        self.ecj_ctor_checks(&mut out, index, member, decl, minfo);
                    }
                    ast::Member::CompactConstructorDecl(decl) => {
                        let raw = crate::enter::modifier_flags(decl.modifiers().as_ref());
                        self.ecj_ctor_modifiers(&mut out, member, raw);
                    }
                    _ => {}
                }
            }
            if let ast::Member::ConstructorDecl(decl) = member
                && !self.sources.options.ecj.active
                && decl
                    .syntax()
                    .green()
                    .children()
                    .last()
                    .is_some_and(|c| c.kind().0 == merapi_syntax::SyntaxKind::SEMICOLON as u16)
                && decl.body().is_none()
                && let Some(name) = decl.name()
            {
                let at = Span::new(self.file, TextRange::empty(name.text_range().start()));
                self.missing_body(index, minfo, at, &mut out);
            }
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
        if self.sources.options.ecj.active {
            self.ecj_method_modifier_checks(&mut out, member, minfo);
        }
        let enum_finalize = !self.sources.options.ecj.active
            && self.info.flags.contains(Flags::ENUM)
            && minfo.name.as_str() == "finalize"
            && minfo.params.is_empty()
            && minfo.type_params.is_empty();
        if enum_finalize {
            out.push(
                Diagnostic::error(messages::ENUM_NO_FINALIZE)
                    .at(Span::new(self.file, TextRange::empty(pos))),
            );
        }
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
        let ecj_plan = if self.sources.options.ecj.active {
            self.ecj_current_plan(index)
        } else {
            None
        };
        if let Some((clashes, checked)) = ecj_plan {
            self.ecj_replay_plan(&mut out, pos, &m, clashes, checked);
        } else if let Some(sub) = &mut sub
            && !self.sources.options.ecj.active
        {
            self.check_clashes(&mut out, pos, &m, sub);
        }
        let accessor = self.info.flags.contains(Flags::RECORD)
            && minfo.params.is_empty()
            && self
                .info
                .record_components
                .iter()
                .any(|rc| rc.name == minfo.name);
        if self.sources.options.ecj.active {
            self.ecj_override_annotation(
                &mut out,
                pos,
                &m,
                ecj_plan.map(|(_, checked)| checked),
                self.override_annotation(member).is_some(),
                accessor,
            );
        }
        if !enum_finalize
            && !self.sources.options.ecj.active
            && let Some(methods) = self.override_methods_by_name().get(&minfo.name)
        {
            for &(id, other_info) in methods {
                let other = Meth {
                    owner: id.class,
                    index: id.index as usize,
                    info: other_info,
                };
                let overrides = match &mut sub {
                    Some(sub) => {
                        sub.mt.is_overridable_in(other.id(), self.class)
                            && sub.get(other.id(), other.info)
                    }
                    None => self.overrides(&m, &other, self.class),
                };
                let skipped = Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0);
                if overrides && !other.info.flags.intersects(skipped) {
                    self.check_override_pair(&mut out, pos, &m, &other, None);
                }
            }
        }
        let annotation = self.override_annotation(member);
        let ecj = self.sources.options.ecj.active;
        if let Some(at) = annotation
            && !ecj
            && !enum_finalize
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
                    .arg(match ecj {
                        true => self.ecj_owner_name(self.class),
                        false => self.types.type_class_display(self.class),
                    })
                    .at(match ecj {
                        true => self.ecj_header_span_for(m.index, pos),
                        false => Span::new(self.file, TextRange::empty(pos)),
                    }),
            );
        } else if let Some(at) = annotation
            && !ecj
            && minfo.flags.contains(Flags::STATIC)
        {
            out.push(
                Diagnostic::error(if self.sources.options.javac < 26 {
                    messages::STATIC_METHODS_CANNOT_BE_ANNOTATED_WITH_OVERRIDE_LEGACY
                } else {
                    messages::STATIC_METHODS_CANNOT_BE_ANNOTATED_WITH_OVERRIDE
                })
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

    fn ends_with_semicolon(&self, member: &ast::Member) -> bool {
        let mut parts = member.syntax().children_with_tokens();
        !self.sources.options.ecj.active
            || parts.any(|c| {
                c.kind() == merapi_syntax::SyntaxKind::SEMICOLON && !c.text_range().is_empty()
            })
    }

    fn missing_body(&self, index: usize, minfo: &MethodInfo, at: Span, out: &mut Vec<Diagnostic>) {
        let m = Meth {
            owner: self.class,
            index,
            info: minfo,
        };
        let key = match self.sources.options.javac < 26 {
            true => messages::MISSING_METHOD_BODY_LEGACY,
            false => messages::MISSING_METHOD_BODY,
        };
        out.push(
            Diagnostic::error(key)
                .arg(self.method_desc(&m))
                .arg(self.types.class_symbol(self.class))
                .at(at),
        );
    }

    fn body_checks(
        &self,
        index: usize,
        member: &ast::Member,
        pos: TextSize,
        out: &mut Vec<Diagnostic>,
    ) {
        let Some(minfo) = self.info.methods.get(index) else {
            return;
        };
        let ast::Member::MethodDecl(decl) = member else {
            return;
        };
        let at = if self.sources.options.ecj.active {
            self.ecj_header_span(member)
        } else {
            Span::new(self.file, TextRange::empty(pos))
        };
        if self.sources.options.ecj.active
            && self
                .model
                .class_name(self.class)
                .as_str()
                .ends_with(minfo.name.as_str())
            && *minfo.name.as_str() == *self.types.simple_name(self.class)
            && !self
                .sources
                .root(self.sources.classes()[self.index].file)
                .is_implicitly_declared_class()
        {
            out.push(Diagnostic::warning(crate::ecj_messages::METHOD_WITH_CONSTRUCTOR_NAME).at(at));
        }
        let f = minfo.flags;
        match decl.body() {
            None if !self.info.is_interface()
                && f.intersects(Flags(Flags::ABSTRACT.0 | Flags::NATIVE.0))
                && !self.ends_with_semicolon(member) =>
            {
                out.push(Diagnostic::error(messages::ABSTRACT_METH_CANT_HAVE_BODY).at(at));
            }
            None => {
                let ecj_iface_abstract = self.sources.options.ecj.active
                    && self.info.is_interface()
                    && (f.contains(Flags::ABSTRACT)
                        || (self.sources.options.source < 9
                            && f.contains(Flags::PRIVATE)
                            && !f.intersects(Flags(Flags::DEFAULT.0 | Flags::STATIC.0))));
                if !ecj_iface_abstract
                    && (f.contains(Flags::DEFAULT)
                        || !f.intersects(Flags(Flags::ABSTRACT.0 | Flags::NATIVE.0)))
                    && self.ends_with_semicolon(member)
                {
                    self.missing_body(index, minfo, at, out);
                }
            }
            Some(_)
                if self.sources.options.ecj.active
                    && self.info.is_interface()
                    && !self.info.flags.contains(Flags::ANNOTATION) => {}
            Some(body) => {
                let abstract_only = f.contains(Flags::ABSTRACT)
                    && !f.intersects(Flags(Flags::DEFAULT.0 | Flags::PRIVATE.0));
                if abstract_only && self.info.is_interface() {
                    let span = if self.sources.options.ecj.active {
                        at
                    } else {
                        let body_pos = crate::attr::start(body.syntax());
                        Span::new(self.file, TextRange::empty(body_pos))
                    };
                    out.push(Diagnostic::error(messages::INTF_METH_CANT_HAVE_BODY).at(span));
                } else if abstract_only {
                    out.push(Diagnostic::error(messages::ABSTRACT_METH_CANT_HAVE_BODY).at(at));
                } else if f.contains(Flags::NATIVE) {
                    out.push(Diagnostic::error(messages::NATIVE_METH_CANT_HAVE_BODY).at(at));
                }
            }
        }
    }

    fn result_check(&self, m: &Meth<'_>, other: &Meth<'_>) -> (bool, Type, Type) {
        let (ok, _, mres, ores) = self.result_check_warned(m, other, None);
        (ok, mres, ores)
    }

    fn result_check_warned(
        &self,
        m: &Meth<'_>,
        other: &Meth<'_>,
        site: Option<&Type>,
    ) -> (bool, bool, Type, Type) {
        let (mres, ores) = (self.ret_in(m), self.ret_in(other));
        if self.sources.options.ecj.active {
            if crate::enter::is_erroneous_type(self.model, &m.info.ret) {
                return (true, false, mres, ores);
            }
            if crate::enter::is_erroneous_type(self.model, &other.info.ret) {
                return (false, false, mres, ores);
            }
        } else if crate::enter::mentions_unresolved_class(self.model, &m.info.ret)
            || crate::enter::mentions_unresolved_class(self.model, &other.info.ret)
        {
            return (true, false, mres, ores);
        }
        let Some(mt) = self.types.mt else {
            return (
                self.return_substitutable(m, other),
                false,
                self.ret_in(m),
                self.ret_in(other),
            );
        };
        let site = site
            .cloned()
            .unwrap_or_else(|| mt.declared_type(self.class));
        let mty = mt.method_type(&site, m.id());
        let oty = mt.method_type(&site, other.id());
        let otres = mt.subst(&oty.ret, &oty.tvar_types(), &mty.tvar_types());
        let mut warn = Warner::new();
        let ok = if self.sources.options.ecj.active {
            mt.return_type_substitutable_with_ecj(&mty, &oty, &otres, &mut warn)
        } else {
            mt.return_type_substitutable_with(&mty, &oty, &otres, &mut warn)
        };
        (ok, warn.has_non_silent_unchecked(), mty.ret.clone(), otres)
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
        let query = self.override_query(m);
        let mut found = Vec::new();
        for c in closure.into_iter().skip(1) {
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            self.sources.bridges.candidates(c, info, &query, &mut found);
            for index in found.iter().map(|&i| i as usize) {
                let o = &info.methods[index];
                if o.flags.contains(Flags::STATIC) {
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
    declared: Vec<(Symbol, TextSize)>,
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
            let declared = self.declared.iter().find(|(d, _)| *d == c).map(|(_, p)| p);
            let called = || {
                let mut calls = self.calls.iter();
                calls.find(|(_, callee, _)| *callee == c).map(|(_, _, p)| p)
            };
            if let Some(pos) = declared.or_else(called) {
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

pub fn ecj_cyclic_constructors(cx: &crate::attr::ClassCx<'_>, unit: &ClassUnit) -> Vec<Diagnostic> {
    let feature = crate::features::Feature::FlexibleConstructors;
    let flexible = feature.allowed_in(cx.sources.options.source);
    let (calls, _) = constructor_calls(unit, if flexible { usize::MAX } else { 1 });
    let next = |d: Symbol| calls.iter().find(|(c, _, _)| *c == d).map(|(_, n, _)| *n);
    let model = cx.model;
    let short = crate::unused::Short(model);
    let mut out = Vec::new();
    for &(caller, callee, pos) in &calls {
        let cycle = std::iter::successors(Some(callee), |c| next(*c))
            .take(calls.len())
            .any(|c| c == caller);
        let Some(method) = cycle.then_some(()).and_then(|()| {
            let info = model.complete(unit.class).ok()?;
            let index = info
                .methods
                .iter()
                .position(|m| m.is_constructor() && m.descriptor == callee)?;
            Some(MethodId {
                class: unit.class,
                index: index as u32,
            })
        }) else {
            continue;
        };
        out.push(
            Diagnostic::error(messages::RECURSIVE_CTOR_INVOCATION)
                .arg(short.short_type(&cx.this_type))
                .arg(short.params(method))
                .at(Span::new(unit.file, TextRange::empty(pos))),
        );
    }
    out
}

type ConstructorCalls = Vec<(Symbol, Symbol, TextSize)>;

fn constructor_calls(unit: &ClassUnit, searched: usize) -> (ConstructorCalls, FxHashSet<Symbol>) {
    let mut calls: Vec<(Symbol, Symbol, TextSize)> = Vec::new();
    let mut acyclic = FxHashSet::default();
    for m in &unit.methods {
        let MethodKind::Constructor { calls_this, .. } = m.kind else {
            continue;
        };
        let call = m
            .body
            .as_ref()
            .and_then(|b| {
                let mut searched = b.stmts.iter().take(searched);
                searched.find(|s| crate::lower::is_super_call(s))
            })
            .and_then(|call| match &call.kind {
                StmtKind::Expr(Expr {
                    kind: ExprKind::Invoke { method, .. },
                    ..
                }) => Some((method.descriptor, call.pos)),
                _ => None,
            });
        match call {
            Some((callee, pos)) if calls_this => calls.push((m.descriptor, callee, pos)),
            _ => {
                acyclic.insert(m.descriptor);
            }
        }
    }
    (calls, acyclic)
}

pub fn cyclic_constructors(unit: &ClassUnit, javac: u32) -> Vec<Diagnostic> {
    let searched = if javac < 22 { 1 } else { usize::MAX };
    let (calls, acyclic) = constructor_calls(unit, searched);
    let mut c = Cycles {
        declared: match javac < 21 && !calls.is_empty() {
            true => {
                let ctors = unit.methods.iter().filter(|m| m.name.as_str() == "<init>");
                ctors.map(|m| (m.descriptor, m.pos)).collect()
            }
            false => Vec::new(),
        },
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
    flexible: Option<crate::features::Lang>,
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
        flexible,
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

const SHORTEST_CONSTRUCTOR_CALL: u32 = "this()".len() as u32;

struct SuperThisChecker {
    file: merapi_span::FileId,
    out: Vec<Diagnostic>,
    value: bool,
    flexible: Option<crate::features::Lang>,
    constructor: bool,
    first_statement: bool,
    body: Option<SyntaxNode>,
    early_return: Option<TextSize>,
    init_call: bool,
}

impl SuperThisChecker {
    fn may_call_constructor(node: &rowan::GreenNodeData, depth: u8) -> bool {
        use merapi_syntax::SyntaxKind::{self, SUPER_KW, THIS_KW};
        if depth == 64 {
            return true;
        }
        let call = SyntaxKind::from_raw(node.kind().0) == METHOD_CALL;
        node.children().any(|child| match child {
            rowan::NodeOrToken::Node(n) => {
                u32::from(n.text_len()) >= SHORTEST_CONSTRUCTOR_CALL
                    && Self::may_call_constructor(n, depth + 1)
            }
            rowan::NodeOrToken::Token(t) => {
                call && matches!(SyntaxKind::from_raw(t.kind().0), THIS_KW | SUPER_KW)
            }
        })
    }

    fn method(&mut self, m: &SyntaxNode) {
        if m.kind() == METHOD_DECL && !Self::may_call_constructor(&m.green(), 0) {
            return;
        }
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
                            && let Some(lang) = self.flexible
                            && let Some(d) = lang.check(
                                crate::features::Feature::FlexibleConstructors,
                                Span::new(self.file, TextRange::empty(pos)),
                            )
                        {
                            self.out.push(d);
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

pub fn array_dims(t: &Type) -> usize {
    let mut n = 0;
    let mut t = t;
    while let Type::Array(c) = t {
        n += 1;
        t = c;
    }
    n
}

pub(crate) fn ecj_member_header_range(member: &ast::Member) -> Option<TextRange> {
    let (name, body_start) = match member {
        ast::Member::MethodDecl(d) => (d.name(), d.body().map(|b| b.syntax().text_range().start())),
        ast::Member::ConstructorDecl(d) => {
            (d.name(), d.body().map(|b| b.syntax().text_range().start()))
        }
        _ => (None, None),
    };
    let name = name?;
    let start = name.text_range().start();
    let limit = body_start.unwrap_or_else(|| member.syntax().text_range().end());
    let end = member
        .syntax()
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .take_while(|t| t.text_range().start() < limit)
        .filter(|t| !t.kind().is_trivia() && t.kind() != merapi_syntax::SyntaxKind::SEMICOLON)
        .map(|t| t.text_range().end())
        .max()
        .unwrap_or_else(|| name.text_range().end());
    Some(TextRange::new(start, end))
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
