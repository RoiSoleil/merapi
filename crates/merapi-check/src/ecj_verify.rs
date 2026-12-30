use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, MethodId, Type, Wildcard};
use merapi_span::{Span, Symbol, TextRange};
use merapi_syntax::ast::{self, AstNode};
use merapi_types::{MethodType, Warner};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::attr::ClassCx;
use crate::ecj_messages as em;
use crate::enter::MethodSource;

#[derive(Clone)]
struct Mb {
    id: MethodId,
    name: Symbol,
    decl: Type,
    sig: MethodType,
    flags: Flags,
    generic: Option<bool>,
}

fn selector_order(names: &[Symbol]) -> Vec<usize> {
    fn hash(s: &str) -> usize {
        let mut h: i32 = 1;
        for c in s.encode_utf16() {
            h = h.wrapping_mul(31).wrapping_add(c as i32);
        }
        (h & 0x7FFF_FFFF) as usize
    }
    fn table(size: usize) -> (usize, Vec<Option<usize>>) {
        let mut extra = (size as f32 * 1.75) as usize;
        if extra == size {
            extra += 1;
        }
        (size, vec![None; extra.max(1)])
    }
    fn put(slots: &mut [Option<usize>], key: usize, h: usize) {
        let len = slots.len();
        let mut index = h % len;
        while slots[index].is_some() {
            index = (index + 1) % len;
        }
        slots[index] = Some(key);
    }
    let hashes: Vec<usize> = names.iter().map(|n| hash(n.as_str())).collect();
    let (mut threshold, mut slots) = table(51);
    for (count, key) in (0..names.len()).enumerate() {
        put(&mut slots, key, hashes[key]);
        if count + 1 > threshold {
            let (t, mut fresh) = table((count + 1) * 2);
            for k in slots.iter().rev().flatten() {
                put(&mut fresh, *k, hashes[*k]);
            }
            threshold = t;
            slots = fresh;
        }
    }
    slots.into_iter().rev().flatten().collect()
}

pub struct Reporting {
    pub at: Span,
    pub shown: String,
    pub constant: Option<String>,
}

struct EcjGraph {
    superclass: Option<Type>,
    interfaces: Box<[Type]>,
    methods: std::sync::Arc<[MethodId]>,
    plain: bool,
}

#[derive(Default)]
pub(crate) struct EcjCache {
    graph: parking_lot::RwLock<FxHashMap<ClassId, std::sync::Arc<EcjGraph>>>,
    collide: parking_lot::RwLock<FxHashMap<ClassId, bool>>,
}

pub(crate) struct Checked {
    pub id: MethodId,
    pub decl: Type,
    pub overridden: bool,
    pub bridge: Vec<Diagnostic>,
}

pub(crate) type CurrentPlans = Vec<(usize, Vec<Diagnostic>, Vec<Checked>)>;

struct Verifier<'c, 'a> {
    cx: &'c ClassCx<'a>,
    mt: &'a merapi_types::Types<'a>,
    this: Type,
    superclass: Option<Type>,
    interfaces: Vec<Type>,
    is_interface: bool,
    is_abstract: bool,
    rep: Reporting,
    out: Vec<Diagnostic>,
}

impl<'a> ClassCx<'a> {
    pub fn ecj_verify_methods(&self, rep: Reporting) -> Vec<Diagnostic> {
        if self.info.flags.contains(Flags::ANNOTATION) {
            return Vec::new();
        }
        let Some(mut v) = self.ecj_verifier(rep) else {
            return Vec::new();
        };
        v.is_abstract = v.class_is_abstract(self.class);
        v.verify();
        v.verify_type_variables();
        v.out
    }

    pub(crate) fn ecj_current_plan(&self, index: usize) -> Option<(&[Diagnostic], &[Checked])> {
        self.ecj_current_plans()
            .iter()
            .find(|(i, _, _)| *i == index)
            .map(|(_, clashes, checked)| (clashes.as_slice(), checked.as_slice()))
    }

    pub(crate) fn ecj_current_plans(&self) -> &CurrentPlans {
        self.ecj_plan.get_or_init(|| {
            let at = self
                .sources
                .class_node(self.index)
                .and_then(|n| crate::check::ecj_type_name_range(&n))
                .map_or_else(
                    || {
                        Span::new(
                            self.file,
                            TextRange::empty(self.sources.class_pos(self.index)),
                        )
                    },
                    |r| Span::new(self.file, r),
                );
            match self.ecj_verifier(Reporting {
                at,
                shown: String::new(),
                constant: None,
            }) {
                Some(mut v) => v.current_plans(),
                None => Vec::new(),
            }
        })
    }

    fn ecj_verifier<'c>(&'c self, rep: Reporting) -> Option<Verifier<'c, 'a>> {
        let mt = self.types.mt?;
        let this = mt.declared_type(self.class);
        let is_interface = self.info.is_interface();
        let reset_wildcard_superclass = !is_interface
            && matches!(
                self.sources.classes()[self.index].kind,
                crate::enter::NestKind::Anonymous
            )
            && self
                .info
                .superclass
                .as_ref()
                .is_some_and(crate::sealed::has_direct_wildcard);
        let superclass = if is_interface || reset_wildcard_superclass {
            Some(Type::class(self.syms.object))
        } else {
            mt.supertype(&this)
        };
        Some(Verifier {
            cx: self,
            mt,
            interfaces: if reset_wildcard_superclass {
                Vec::new()
            } else {
                mt.interfaces(&this)
            },
            this,
            superclass,
            is_interface,
            is_abstract: false,
            rep,
            out: Vec::new(),
        })
    }
}

impl ClassCx<'_> {
    pub fn ecj_supertype_collisions(
        &self,
        class_node: &merapi_syntax::SyntaxNode,
    ) -> Vec<Diagnostic> {
        self.ecj_collisions(class_node, None)
    }

    pub fn ecj_method_bound_collisions(
        &self,
        node: &merapi_syntax::SyntaxNode,
        vars: &[merapi_model::TypeVarId],
    ) -> Vec<Diagnostic> {
        if vars.is_empty() || !self.sources.options.ecj.active {
            return Vec::new();
        }
        self.ecj_collisions(node, Some(vars))
    }

    pub fn ecj_cast_collision(&self, comps: &[Type], at: Span) -> Option<Diagnostic> {
        let v = self.ecj_verifier(Reporting {
            at,
            shown: String::new(),
            constant: None,
        })?;
        let special = Flags::INTERFACE | Flags::ENUM;
        let is_class = |t: &&Type| {
            let class = t.class_id();
            class.is_some_and(|c| !v.mt.class_flags(c).intersects(special))
        };
        let superclass = comps.first().filter(is_class);
        let mut interfaces: Vec<&Type> = comps.iter().collect();
        if superclass.is_some() {
            interfaces.remove(0);
        } else {
            interfaces.sort_by_cached_key(|t| {
                let name = t.class_id().map(|c| self.model.class_name(c));
                let name = name.map(|n| n.as_str().replace(['/', '$'], "."));
                (name, self.types.display(t))
            });
        }
        let above = superclass.and_then(|s| v.ecj_supers(s).0);
        let mut kept: Vec<&Type> = Vec::new();
        for one in interfaces {
            let found = above
                .iter()
                .find_map(|s| v.erased_collision(s, one))
                .or_else(|| kept.iter().find_map(|two| v.erased_collision(one, two)));
            if let Some(found) = found {
                return Some(self.collision(&v, &found, at));
            }
            kept.push(one);
        }
        None
    }

    fn collision(&self, v: &Verifier<'_, '_>, (one, two): &(Type, Type), at: Span) -> Diagnostic {
        let name = one.class_id().map(|c| self.types.class_display(c));
        let name = name.unwrap_or_default();
        let name = name.rsplit('.').next().unwrap_or_default().to_string();
        Diagnostic::error(em::SUPERINTERFACES_COLLIDE)
            .arg(v.short_type(one))
            .arg(v.short_type(two))
            .arg(name)
            .at(at)
    }

    fn ecj_collisions(
        &self,
        node: &merapi_syntax::SyntaxNode,
        method_vars: Option<&[merapi_model::TypeVarId]>,
    ) -> Vec<Diagnostic> {
        let at = Span::new(
            self.file,
            crate::check::ecj_type_name_range(node).unwrap_or_else(|| node.text_range()),
        );
        let Some(v) = self.ecj_verifier(Reporting {
            at,
            shown: String::new(),
            constant: None,
        }) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let report = |out: &mut Vec<Diagnostic>, found: (Type, Type), at: Span| {
            out.push(self.collision(&v, &found, at));
        };
        if method_vars.is_none() {
            for c in v.class_collisions(self.class) {
                report(&mut out, c, at);
            }
        }
        let vars = method_vars.unwrap_or(&self.info.type_params);
        let params = node
            .children()
            .filter(|n| n.kind() == merapi_syntax::SyntaxKind::TYPE_PARAMETERS)
            .flat_map(|n| n.children().filter_map(ast::TypeParameter::cast));
        for (param, &var) in params.zip(vars) {
            let Some(info) = self.model.type_var_info(var) else {
                continue;
            };
            let refs = param.bounds();
            let declared: Vec<Type> = info.bounds().cloned().collect();
            if refs.len() < 2 || declared.len() != refs.len() {
                continue;
            }
            let superclass = match &info.class_bound {
                Some(t @ Type::Class(_)) => t.clone(),
                _ => v.mt.object_type(),
            };
            let check_superclass = info.class_bound.as_ref() == Some(&superclass);
            'bound: for (bound, typeref) in declared.iter().zip(refs.iter()).skip(1) {
                if check_superclass && let Some(c) = v.erased_collision(bound, &superclass) {
                    report(
                        &mut out,
                        c,
                        crate::sealed::type_ref_span(self.file, typeref),
                    );
                    break 'bound;
                }
                for other in info.interface_bounds.iter().rev() {
                    if let Some(c) = v.erased_collision(bound, other) {
                        report(
                            &mut out,
                            c,
                            crate::sealed::type_ref_span(self.file, typeref),
                        );
                        break 'bound;
                    }
                }
            }
        }
        out
    }
}

impl Verifier<'_, '_> {
    fn class_is_abstract(&self, c: ClassId) -> bool {
        let Ok(info) = self.cx.model.complete(c) else {
            return false;
        };
        if info.is_interface() || info.flags.contains(Flags::ABSTRACT) {
            return true;
        }
        if !info.flags.contains(Flags::ENUM) {
            return false;
        }
        let own_abstract = info
            .methods
            .iter()
            .any(|m| m.flags.contains(Flags::ABSTRACT));
        if own_abstract {
            return true;
        }
        let Some(index) = self.cx.sources.class_index(c) else {
            return false;
        };
        let constants = self.cx.sources.enum_constants(index);
        !constants.is_empty()
            && !info.interfaces.is_empty()
            && constants.iter().all(|k| k.body().is_some())
    }

    fn superclass_of(&self, c: ClassId) -> Option<ClassId> {
        self.cx
            .model
            .complete(c)
            .ok()
            .and_then(|i| i.superclass_id())
    }

    fn is_iface(&self, c: ClassId) -> bool {
        self.cx.types.is_interface(c)
    }

    fn has_any_flag(&self, id: MethodId, flags: Flags) -> bool {
        let info = self.cx.model.method(id);
        info.is_some_and(|m| m.flags.intersects(flags))
    }

    fn make(&self, decl: &Type, id: MethodId) -> Option<Mb> {
        let info = self.cx.model.method(id)?;
        Some(Mb {
            id,
            name: info.name,
            decl: decl.clone(),
            sig: self.plain_sig((*self.mt.method_type(decl, id)).clone()),
            flags: info.flags,
            generic: None,
        })
    }

    fn plain(&self, t: &Type) -> Type {
        match t {
            Type::Class(c) if !c.args.is_empty() => {
                let args: Box<[Type]> = if self.mt.is_generic(c.class) {
                    c.args.iter().map(|a| self.plain(a)).collect()
                } else {
                    Box::new([])
                };
                Type::Class(std::sync::Arc::new(merapi_model::ClassType {
                    class: c.class,
                    args,
                    outer: c.outer.clone(),
                    union: false,
                }))
            }
            Type::Array(e) => Type::Array(std::sync::Arc::new(self.plain(e))),
            _ => t.clone(),
        }
    }

    fn is_plain(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) if !c.args.is_empty() => {
                self.mt.is_generic(c.class) && c.args.iter().all(|a| self.is_plain(a))
            }
            Type::Array(e) => self.is_plain(e),
            _ => true,
        }
    }

    fn plain_sig(&self, mut sig: MethodType) -> MethodType {
        for t in sig.params.iter_mut().chain(std::iter::once(&mut sig.ret)) {
            if !self.is_plain(t) {
                *t = self.plain(t);
            }
        }
        sig
    }

    fn concrete_first(inherited: Vec<Mb>) -> Vec<Mb> {
        if inherited.first().is_some_and(|m| !Self::abstract_(m)) {
            return inherited;
        }
        let (abstracts, mut methods): (Vec<Mb>, Vec<Mb>) =
            inherited.into_iter().partition(Self::abstract_);
        methods.extend(abstracts);
        methods
    }

    fn original(&self, m: &Mb) -> Mb {
        let decl = self.mt.declared_type(m.id.class);
        Mb {
            sig: self
                .mt
                .declared_method_type(m.id)
                .map_or_else(|| m.sig.clone(), |s| self.plain_sig(s)),
            decl,
            generic: None,
            ..m.clone()
        }
    }

    fn same(&self, a: &Mb, b: &Mb) -> bool {
        a.id == b.id
            && a.decl == b.decl
            && a.generic.is_some() == b.generic.is_some()
            && a.sig.params == b.sig.params
    }

    fn is_original(&self, m: &Mb) -> bool {
        m.generic.is_none() && m.decl == self.mt.declared_type(m.id.class)
    }

    fn is_raw(&self, t: &Type) -> bool {
        self.mt.is_raw(t)
    }

    fn is_parameterized_actual(&self, t: &Type) -> bool {
        matches!(t, Type::Class(c) if !c.args.is_empty())
            && *t
                != self
                    .mt
                    .declared_type(t.class_id().unwrap_or(self.cx.syms.object))
    }

    fn is_parameterized_type(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) => {
                !self.is_raw(t)
                    && (!c.args.is_empty()
                        || c.outer
                            .as_ref()
                            .is_some_and(|outer| self.is_parameterized_type(outer)))
            }
            _ => false,
        }
    }

    fn abstract_(m: &Mb) -> bool {
        m.flags.contains(Flags::ABSTRACT)
    }

    fn default_method(m: &Mb) -> bool {
        m.flags.contains(Flags::DEFAULT)
    }

    fn static_(m: &Mb) -> bool {
        m.flags.contains(Flags::STATIC)
    }

    fn package_private(m: &Mb) -> bool {
        !m.flags.intersects(Flags(
            Flags::PUBLIC.0 | Flags::PROTECTED.0 | Flags::PRIVATE.0,
        ))
    }

    fn same_type(&self, a: &Type, b: &Type) -> bool {
        a == b || self.mt.is_same_type(a, b)
    }

    fn leaf(t: &Type) -> &Type {
        match t {
            Type::Array(e) => Self::leaf(e),
            _ => t,
        }
    }

    fn dims(t: &Type) -> usize {
        match t {
            Type::Array(e) => 1 + Self::dims(e),
            _ => 0,
        }
    }

    fn params_equal(&self, one: &Mb, two: &Mb) -> bool {
        let (a, b) = (&one.sig.params, &two.sig.params);
        if a.len() != b.len() {
            return false;
        }
        let raw_equiv = |x: &Type, y: &Type| {
            let lx = Self::leaf(x);
            self.is_raw(lx)
                && Self::dims(x) == Self::dims(y)
                && lx.class_id().is_some()
                && lx.class_id() == Self::leaf(y).class_id()
        };
        let mut i = 0;
        let mut raw_mode = false;
        while i < a.len() {
            if !self.same_type(&a[i], &b[i]) {
                if raw_equiv(&a[i], &b[i]) {
                    if !one.sig.tvars.is_empty() {
                        return false;
                    }
                    if a[..i]
                        .iter()
                        .any(|p| self.is_parameterized_actual(Self::leaf(p)))
                    {
                        return false;
                    }
                    raw_mode = true;
                    break;
                }
                return false;
            }
            i += 1;
        }
        if raw_mode {
            for j in i + 1..a.len() {
                if !self.same_type(&a[j], &b[j]) {
                    if raw_equiv(&a[j], &b[j]) {
                        continue;
                    }
                    return false;
                } else if self.is_parameterized_actual(Self::leaf(&a[j])) {
                    return false;
                }
            }
        }
        true
    }

    fn erasures_equal(&self, a: &Mb, b: &Mb) -> bool {
        a.sig.params.len() == b.sig.params.len()
            && a.sig
                .params
                .iter()
                .zip(b.sig.params.iter())
                .all(|(x, y)| self.mt.erasure(x) == self.mt.erasure(y))
    }

    fn has_substituted_params(&self, m: &Mb) -> bool {
        if let Some(base) = m.generic {
            return base;
        }
        if self.is_original(m) {
            return false;
        }
        let Some(orig) = self.mt.declared_method_type(m.id) else {
            return false;
        };
        orig.params
            .iter()
            .zip(m.sig.params.iter())
            .any(|(a, b)| a != b)
    }

    fn has_params(t: &Type) -> bool {
        match t {
            Type::Class(c) => !c.args.is_empty() || c.outer.as_ref().is_some_and(Self::has_params),
            _ => false,
        }
    }

    fn has_generic_signature(&self, m: &Mb) -> bool {
        let Some(d) = self.mt.declared_method_type(m.id) else {
            return false;
        };
        let generic = |t: &Type| -> bool {
            match Self::leaf(t) {
                Type::TypeVar(_) => true,
                t @ Type::Class(_) => Self::has_params(t),
                _ => false,
            }
        };
        !d.tvars.is_empty()
            || d.params.iter().any(generic)
            || generic(&d.ret)
            || d.throws.iter().any(generic)
    }

    fn has_generic_parameter(&self, m: &Mb) -> bool {
        if !self.has_generic_signature(m) {
            return false;
        }
        m.sig.params.iter().any(|p| match Self::leaf(p) {
            Type::TypeVar(_) => true,
            t @ Type::Class(_) => Self::has_params(t),
            _ => false,
        })
    }

    fn raw_argument(&self, t: &Type) -> Type {
        if let Type::TypeVar(v) = t {
            let bounds = self.mt.type_var_bounds(*v);
            if bounds.len() > 1 {
                let components: Vec<Type> = bounds.iter().map(|b| self.raw_argument(b)).collect();
                return self.mt.make_intersection(components);
            }
        }
        self.mt.erasure(t)
    }

    fn as_raw_method(&self, m: &Mb) -> Mb {
        let from = m.sig.tvar_types();
        let to: Vec<Type> = from.iter().map(|t| self.raw_argument(t)).collect();
        self.substituted(m, &from, &to)
    }

    fn substituted(&self, m: &Mb, from: &[Type], to: &[Type]) -> Mb {
        let sig = MethodType {
            tvars: Box::new([]),
            bounds: None,
            params: m
                .sig
                .params
                .iter()
                .map(|p| self.mt.subst(p, from, to))
                .collect(),
            ret: self.mt.subst(&m.sig.ret, from, to),
            throws: m
                .sig
                .throws
                .iter()
                .map(|p| self.mt.subst(p, from, to))
                .collect(),
        };
        Mb {
            sig,
            generic: Some(self.has_substituted_params(m)),
            ..m.clone()
        }
    }

    fn compute_substitute(&self, inherited: &Mb, current: &Mb) -> Option<Mb> {
        if current.sig.params.len() != inherited.sig.params.len() {
            return None;
        }
        let itv = &inherited.sig.tvars;
        if itv.is_empty() {
            return Some(inherited.clone());
        }
        let ctv = &current.sig.tvars;
        if ctv.is_empty() {
            return Some(self.as_raw_method(inherited));
        }
        if ctv.len() != itv.len() {
            return Some(inherited.clone());
        }
        let from = inherited.sig.tvar_types();
        let to = current.sig.tvar_types();
        let object = Type::class(self.cx.syms.object);
        for i in 0..itv.len() {
            let inherited_bounds = self.mt.tvar_bounds_in(&inherited.sig, i);
            let current_bounds = self.mt.tvar_bounds_in(&current.sig, i);
            let first_kind = |bounds: &[Type]| -> Option<bool> {
                if bounds.len() == 1 && bounds[0] == object {
                    return None;
                }
                match &bounds[0] {
                    Type::Class(_) => Some(self.is_iface(bounds[0].class_id()?)),
                    _ => None,
                }
            };
            if let (Some(a), Some(b)) = (first_kind(&inherited_bounds), first_kind(&current_bounds))
                && a != b
            {
                return Some(inherited.clone());
            }
            let ib: Vec<Type> = inherited_bounds
                .iter()
                .map(|b| self.mt.subst(b, &from, &to))
                .collect();
            let cb = current_bounds;
            let norm =
                |v: Vec<Type>| -> Vec<Type> { v.into_iter().filter(|t| *t != object).collect() };
            let (ib, cb) = (norm(ib), norm(cb));
            if ib.len() != cb.len() || !ib.iter().all(|x| cb.iter().any(|y| self.same_type(x, y))) {
                return Some(inherited.clone());
            }
        }
        Some(self.substituted(inherited, &from, &to))
    }

    fn is_subst_param_subsig(&self, method: &Mb, sub: &Mb) -> bool {
        if !self.params_equal(method, sub) {
            if self.has_substituted_params(sub) && self.erasures_equal(method, sub) {
                return method.sig.tvars.is_empty() && !self.has_generic_parameter(method);
            }
            if self.is_raw(&method.decl)
                && self.is_raw(&sub.decl)
                && self.has_substituted_params(method)
                && self.has_substituted_params(sub)
            {
                return self.methods_compatible(method, sub);
            }
            return false;
        }
        if sub.generic.is_some() {
            if !method.sig.tvars.is_empty() {
                return true;
            }
            return !self.has_generic_parameter(method);
        }
        method.sig.tvars.is_empty()
    }

    fn is_param_subsig(&self, method: &Mb, inherited: &Mb) -> bool {
        self.compute_substitute(inherited, method)
            .is_some_and(|s| self.is_subst_param_subsig(method, &s))
    }

    fn find_original_inherited(&self, one: &Mb, inherited: &Mb) -> Option<Mb> {
        let orig = self.original(inherited);
        let sup = self.super_type_originating_from(&one.decl, orig.id.class)?;
        if sup == orig.decl {
            return Some(orig);
        }
        self.make(&sup, orig.id)
    }

    fn methods_compatible(&self, one: &Mb, two: &Mb) -> bool {
        let one = self.original(one);
        let Some(two) = self.find_original_inherited(&one, two) else {
            return false;
        };
        self.is_param_subsig(&one, &two)
    }

    fn compatible(&self, t: &Type, s: &Type) -> bool {
        if self.same_type(t, s) {
            return true;
        }
        if t.is_primitive() || s.is_primitive() {
            return false;
        }
        self.mt.is_subtype_unchecked(t, s, &mut Warner::new())
    }

    fn return_types_compatible(&self, one: &Mb, two: &Mb) -> bool {
        if self.same_type(&one.sig.ret, &two.sig.ret) {
            return true;
        }
        if one.sig.ret.is_primitive() {
            return false;
        }
        if one.id.class == self.cx.syms.object {
            return self.return_compatible(two, &one.sig.ret);
        }
        self.return_compatible(one, &two.sig.ret)
    }

    fn return_compatible(&self, method: &Mb, target: &Type) -> bool {
        let ret = &method.sig.ret;
        if ret.is_primitive() || matches!(ret, Type::Void) {
            return self.compatible(ret, target);
        }
        let sources: Vec<Type> = match ret {
            Type::Wildcard(wildcard) => {
                let formal = match &self.original(method).sig.ret {
                    Type::TypeVar(var) => self.mt.type_var_bounds(*var),
                    _ => Vec::new(),
                };
                let bound = match &**wildcard {
                    Wildcard::Extends(bound) => Some(bound.clone()),
                    _ => None,
                };
                bound
                    .into_iter()
                    .chain(formal)
                    .chain([self.mt.object_type()])
                    .collect()
            }
            _ => vec![ret.clone()],
        };
        match target {
            Type::Wildcard(wildcard) => match &**wildcard {
                Wildcard::Unbounded => true,
                Wildcard::Extends(bound) | Wildcard::Super(bound) => {
                    sources.iter().any(|source| self.compatible(source, bound))
                }
            },
            _ => sources.iter().any(|source| self.compatible(source, target)),
        }
    }

    fn acceptable_return_type_override(&self, current: &Mb, inherited: &Mb) -> bool {
        if self.is_raw(&inherited.decl) {
            return true;
        }
        let original = self.original(inherited);
        let inherited_ret = Self::leaf(&original.sig.ret);
        let current_ret = Self::leaf(&current.sig.ret);
        if matches!(inherited_ret, Type::Class(c) if !c.args.is_empty()) {
            return !self.is_raw(current_ret);
        }
        if matches!(current_ret, Type::TypeVar(_))
            && self.same_type(current_ret, Self::leaf(&inherited.sig.ret))
        {
            return true;
        }
        if let Type::TypeVar(v) = inherited_ret
            && original.sig.tvars.iter().any(|x| x == v)
        {
            return false;
        }
        true
    }

    fn unsafe_return_warning(&mut self, current: &Mb, inherited: &Mb) {
        let d = self.unsafe_return(current, inherited, self.rep.at);
        self.out.push(d);
    }

    fn unsafe_return(&self, current: &Mb, inherited: &Mb, at: Span) -> Diagnostic {
        let original = self.original(current);
        Diagnostic::warning(crate::lint_messages::OVERRIDE_UNCHECKED_RET)
            .arg(String::new())
            .arg(self.type_str(&current.sig.ret))
            .arg(self.type_str(&inherited.sig.ret))
            .arg(current.name.to_string())
            .arg(self.params_str(&original, &original.sig.params))
            .arg(self.short_type(&current.decl))
            .arg(self.short_type(&inherited.decl))
            .arg(String::new())
            .arg(self.type_str(&current.sig.ret))
            .arg(self.type_str(&inherited.sig.ret).replace(" & ", "&"))
            .at(at)
            .lint("unchecked")
    }

    fn varargs_conflict(&self, one: &Mb, two: &Mb, at: Span) -> Diagnostic {
        Diagnostic::warning(em::VARARGS_CONFLICT)
            .arg(one.name.to_string())
            .arg(self.params_str(one, &one.sig.params))
            .arg(self.type_str(&one.decl))
            .arg(self.params_str(two, &two.sig.params))
            .arg(self.type_str(&two.decl))
            .at(at)
    }

    fn package_of(&self, c: ClassId) -> merapi_model::PackageId {
        self.cx.model.class_package(c)
    }

    fn could_override(&self, method: &Mb, inherited: &Mb) -> bool {
        if method.name != inherited.name
            || self.same(method, inherited)
            || Self::static_(method)
            || Self::static_(inherited)
            || inherited.flags.contains(Flags::PRIVATE)
        {
            return false;
        }
        if Self::package_private(inherited)
            && self.package_of(method.id.class) != self.package_of(inherited.id.class)
        {
            return false;
        }
        if !method.flags.contains(Flags::PUBLIC) {
            if inherited.flags.contains(Flags::PUBLIC) {
                return false;
            }
            if inherited.flags.contains(Flags::PROTECTED)
                && !method.flags.contains(Flags::PROTECTED)
            {
                return false;
            }
        }
        method.sig.params.len() == inherited.sig.params.len()
    }

    fn does_override(&self, method: &Mb, inherited: &Mb) -> bool {
        self.could_override(method, inherited) && self.methods_compatible(method, inherited)
    }

    fn implements_interface(&self, c: ClassId, iface: ClassId, hierarchy: bool) -> bool {
        if c == iface {
            return true;
        }
        let mut visit: Vec<ClassId> = Vec::new();
        let mut cur = Some(c);
        while let Some(k) = cur {
            if let Ok(info) = self.cx.model.complete(k) {
                for i in info.interfaces.iter().filter_map(Type::class_id) {
                    if !visit.contains(&i) {
                        visit.push(i);
                    }
                }
            }
            if !hierarchy {
                break;
            }
            cur = self.superclass_of(k);
        }
        let mut i = 0;
        while i < visit.len() {
            let k = visit[i];
            if k == iface {
                return true;
            }
            if let Ok(info) = self.cx.model.complete(k) {
                for s in info.interfaces.iter().filter_map(Type::class_id) {
                    if !visit.contains(&s) {
                        visit.push(s);
                    }
                }
            }
            i += 1;
        }
        false
    }

    fn interface_method_implemented(&self, inherited: &Mb, existing: &Mb) -> bool {
        if !self.is_original(inherited) && self.is_iface(existing.id.class) {
            return false;
        }
        let Some(inherited) = self.compute_substitute(inherited, existing) else {
            return false;
        };
        if !self.does_override(existing, &inherited) {
            return false;
        }
        self.same_type(&inherited.sig.ret, &existing.sig.ret)
            || (self.this != existing.decl
                && !self.is_iface(existing.id.class)
                && self.return_types_compatible(existing, &inherited))
    }

    fn can_differ_in_erasure(&self, overriding: &Mb, inherited: &Mb) -> bool {
        !self.erasures_equal(overriding, inherited) && !self.is_raw(&overriding.decl)
    }

    fn is_method_subsignature(&self, method: &Mb, inherited: &Mb) -> bool {
        if method.name != inherited.name {
            return false;
        }
        let method = if self.is_parameterized_type(&method.decl) {
            self.original(method)
        } else {
            method.clone()
        };
        let orig = self.find_original_inherited(&method, inherited);
        self.is_param_subsig(&method, orig.as_ref().unwrap_or(inherited))
    }

    fn current_plans(&mut self) -> CurrentPlans {
        let mut plans = CurrentPlans::default();
        let table = self.compute_inherited(false);
        self.out.clear();
        for (name, inherited) in table {
            let current = self.current_methods(name);
            if current.is_empty() {
                continue;
            }
            let inherited = Self::concrete_first(inherited);
            let mut found = vec![false; inherited.len()];
            let mut bridges: Vec<(Vec<Type>, Type)> = Vec::new();
            for cm in &current {
                let mut clashes = Vec::new();
                let mut matching: Vec<Mb> = Vec::new();
                let mut non_matching: Vec<Mb> = Vec::new();
                for (j, im) in inherited.iter().enumerate() {
                    let Some(sub) = self.compute_substitute(im, cm) else {
                        continue;
                    };
                    if !found[j] && self.is_subst_param_subsig(cm, &sub) {
                        found[j] = true;
                        matching.push(sub);
                    } else {
                        if let Some(d) = self.check_for_name_clash(cm, &sub) {
                            clashes.push(d);
                        }
                        if inherited.len() > 1 {
                            non_matching.push(sub);
                        }
                    }
                }
                if self.cx.info.flags.contains(Flags::ANNOTATION)
                    && let Some(last) = matching.last()
                {
                    clashes.push(
                        Diagnostic::error(crate::messages::INTF_ANNOTATION_MEMBER_CLASH)
                            .arg(format!(
                                "{}.{}({})",
                                self.short_type(&last.decl),
                                last.name,
                                self.params_str(last, &last.sig.params)
                            ))
                            .arg(self.short_type(&cm.decl))
                            .at(self.ecj_method_span(cm.id.index as usize)),
                    );
                    plans.push((cm.id.index as usize, clashes, Vec::new()));
                    continue;
                }
                let skip = self.overridden_inherited(&matching);
                let mut checked = Vec::new();
                for (m, overridden) in matching.iter().zip(skip).rev() {
                    let conflict = !overridden
                        && (Self::static_(cm) != Self::static_(m)
                            || (!self.return_types_compatible(cm, m)
                                && !self.unsafe_return_override(cm, m)));
                    let mut bridge = Vec::new();
                    if !conflict && !Self::static_(m) && !m.flags.contains(Flags::FINAL) {
                        if cm.flags.contains(Flags::VARARGS) != m.flags.contains(Flags::VARARGS) {
                            bridge.push(self.varargs_conflict(
                                cm,
                                m,
                                self.ecj_method_span(cm.id.index as usize),
                            ));
                        }
                        let original = self.original(m);
                        if !self.same_type(&original.sig.ret, &cm.sig.ret)
                            && !self.acceptable_return_type_override(cm, m)
                        {
                            bridge.push(self.unsafe_return(
                                cm,
                                &original,
                                self.ecj_return_span(cm.id.index as usize),
                            ));
                        }
                        bridge.extend(self.bridge_name_clash(
                            cm,
                            m,
                            &non_matching,
                            &current,
                            &mut bridges,
                        ));
                    }
                    if !overridden
                        && !conflict
                        && Self::static_(cm) == Self::static_(m)
                        && !self.return_types_compatible(cm, m)
                        && self.unsafe_return_override(cm, m)
                    {
                        bridge.push(self.unsafe_return(
                            cm,
                            m,
                            self.ecj_return_span(cm.id.index as usize),
                        ));
                    }
                    checked.push(Checked {
                        id: m.id,
                        decl: m.decl.clone(),
                        overridden,
                        bridge,
                    });
                }
                plans.push((cm.id.index as usize, clashes, checked));
            }
        }
        plans
    }

    fn bridge_name_clash(
        &self,
        current: &Mb,
        inherited: &Mb,
        non_matching: &[Mb],
        namesakes: &[Mb],
        bridges: &mut Vec<(Vec<Type>, Type)>,
    ) -> Option<Diagnostic> {
        let original = self.original(inherited);
        let ret = self.mt.erasure(&original.sig.ret);
        if ret == self.mt.erasure(&current.sig.ret) && self.erasures_equal(&original, current) {
            return None;
        }
        let params: Vec<Type> = original
            .sig
            .params
            .iter()
            .map(|p| self.mt.erasure(p))
            .collect();
        if bridges.iter().any(|(p, r)| *p == params && *r == ret) {
            return None;
        }
        bridges.push((params, ret.clone()));
        for other in non_matching {
            if let Some(d) = self.inherited_name_clash(&original, &self.original(other)) {
                return Some(d);
            }
        }
        for cm in namesakes.iter().rev() {
            if self.erasures_equal(cm, &original) && self.mt.erasure(&cm.sig.ret) == ret {
                let shown = if self.is_raw(&inherited.decl) {
                    inherited.clone()
                } else {
                    original
                };
                return Some(self.clash_diagnostic(cm, &shown, false));
            }
        }
        None
    }

    fn inherited_name_clash(&self, a: &Mb, b: &Mb) -> Option<Diagnostic> {
        if !self.erasures_equal(a, b) {
            return None;
        }
        if a.id.class != b.id.class
            && (self
                .super_type_originating_from(&a.decl, b.id.class)
                .is_some()
                || self
                    .super_type_originating_from(&b.decl, a.id.class)
                    .is_some())
        {
            return None;
        }
        Some(
            Diagnostic::error(em::INHERITED_NAME_CLASH)
                .arg(a.name.to_string())
                .arg(self.params_str(a, &a.sig.params))
                .arg(self.type_str(&a.decl))
                .arg(self.params_str(b, &b.sig.params))
                .arg(self.type_str(&b.decl))
                .at(self.rep.at),
        )
    }

    fn overridden_inherited(&self, methods: &[Mb]) -> Vec<bool> {
        let n = methods.len();
        let mut skip = vec![false; n];
        if n < 2 {
            return skip;
        }
        let mut i = 0;
        let first = methods[0].id.class;
        if !self.is_iface(first) {
            i = 1;
            while methods[i].id.class == first {
                i += 1;
                if i == n {
                    return skip;
                }
            }
            if !self.is_iface(methods[i].id.class) {
                if self.package_of(first) != self.package_of(methods[i].id.class)
                    && Self::package_private(&methods[i])
                {
                    return skip;
                }
                loop {
                    skip[i] = true;
                    i += 1;
                    if i == n {
                        return skip;
                    }
                    if self.is_iface(methods[i].id.class) {
                        break;
                    }
                }
            }
        }
        'next: while i < n {
            if skip[i] {
                i += 1;
                continue;
            }
            let a = methods[i].id.class;
            for j in i + 1..n {
                if skip[j] {
                    continue;
                }
                let b = methods[j].id.class;
                if a == b {
                    continue;
                }
                if self.implements_interface(a, b, true) {
                    skip[j] = true;
                } else if self.implements_interface(b, a, true) {
                    skip[i] = true;
                    i += 1;
                    continue 'next;
                }
            }
            i += 1;
        }
        skip
    }

    fn clash_diagnostic(&self, current: &Mb, inherited: &Mb, hidden: bool) -> Diagnostic {
        let at = self.ecj_method_span(current.id.index as usize);
        let current_params = self.params_str(current, &current.sig.params);
        let inherited_params = self.params_str(inherited, &inherited.sig.params);
        let name = current.name.to_string();
        if hidden {
            Diagnostic::error(crate::messages::NAME_CLASH_SAME_ERASURE_NO_HIDE)
                .arg(format!("{name}({current_params})"))
                .arg(self.short_type(&current.decl))
                .arg(format!("{name}({inherited_params})"))
                .arg(self.short_type(&inherited.decl))
                .arg(String::new())
                .at(at)
        } else {
            Diagnostic::error(crate::messages::NAME_CLASH_SAME_ERASURE_NO_OVERRIDE)
                .arg(name.clone())
                .arg(current_params)
                .arg(self.short_type(&current.decl))
                .arg(name)
                .arg(inherited_params)
                .arg(self.short_type(&inherited.decl))
                .arg(String::new())
                .at(at)
        }
    }

    fn check_for_name_clash(&self, current: &Mb, inherited: &Mb) -> Option<Diagnostic> {
        if Self::static_(inherited) || Self::static_(current) {
            let original = self.original(inherited);
            if !self.erasures_equal(current, &original) {
                return None;
            }
            let shown = if self.is_raw(&inherited.decl) {
                inherited.clone()
            } else {
                original
            };
            return Some(self.clash_diagnostic(current, &shown, true));
        }
        if let Some(d) = self.detect_name_clash(current, inherited, false) {
            return Some(d);
        }
        let (cp, ip) = (&current.sig.params, &inherited.sig.params);
        if cp.len() != ip.len() {
            return None;
        }
        for (c, i) in cp.iter().zip(ip.iter()) {
            if c != i && (c.is_primitive() != i.is_primitive() || !self.compatible(i, c)) {
                return None;
            }
        }
        let (mut superclass, mut visit) = self.ecj_supers(&inherited.decl);
        let mut seen = Vec::new();
        while let Some(t) = superclass {
            let Some(c) = t.class_id() else {
                break;
            };
            if seen.contains(&c) {
                break;
            }
            seen.push(c);
            if let Some(d) = self.bridge_clash(current, &t, c) {
                return Some(d);
            }
            let (sup, ifaces) = self.ecj_supers(&t);
            for i in ifaces {
                if !visit.contains(&i) {
                    visit.push(i);
                }
            }
            superclass = sup;
        }
        let mut k = 0;
        while k < visit.len() {
            let t = visit[k].clone();
            if let Some(c) = t.class_id() {
                if let Some(d) = self.bridge_clash(current, &t, c) {
                    return Some(d);
                }
                for i in self.ecj_supers(&t).1 {
                    if !visit.contains(&i) {
                        visit.push(i);
                    }
                }
            }
            k += 1;
        }
        None
    }

    fn bridge_clash(&self, current: &Mb, t: &Type, c: ClassId) -> Option<Diagnostic> {
        for id in self.methods_of(c).iter().copied() {
            let Some(m) = self.make(t, id) else {
                continue;
            };
            if m.name != current.name {
                continue;
            }
            if let Some(sub) = self.compute_substitute(&m, current)
                && !self.is_subst_param_subsig(current, &sub)
                && let Some(d) = self.detect_name_clash(current, &sub, true)
            {
                return Some(d);
            }
        }
        None
    }

    fn detect_name_clash(
        &self,
        current: &Mb,
        inherited: &Mb,
        synthetic: bool,
    ) -> Option<Diagnostic> {
        let original = self.original(inherited);
        if !self.erasures_equal(current, &original) {
            return None;
        }
        let mut checked = inherited.clone();
        if !synthetic {
            let namesakes = self.current_methods(inherited.name);
            if namesakes.len() > 1
                && let Some(o) = namesakes
                    .into_iter()
                    .find(|cm| !self.same(cm, current) && self.does_override(cm, inherited))
            {
                checked = o;
            }
        }
        if !self.erasures_equal(current, &self.original(&checked)) {
            return None;
        }
        let shown = if self.is_raw(&inherited.decl) {
            inherited.clone()
        } else {
            original
        };
        Some(self.clash_diagnostic(current, &shown, false))
    }

    fn ecj_original(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) => {
                c.args.is_empty()
                    && !self.mt.is_raw(t)
                    && c.outer.as_ref().is_none_or(|o| self.ecj_original(o))
            }
            _ => true,
        }
    }

    fn ecj_supers(&self, t: &Type) -> (Option<Type>, Vec<Type>) {
        let Some(class) = t.class_id() else {
            return (None, Vec::new());
        };
        match self.ecj_graph(class) {
            Some(g) => (
                self.graph_supertype(t, class, &g),
                self.graph_interfaces(t, class, &g),
            ),
            None => (None, Vec::new()),
        }
    }

    fn super_type_originating_from(&self, t: &Type, key: ClassId) -> Option<Type> {
        if t.class_id() == Some(key) {
            return Some(t.clone());
        }
        let mut seen = Vec::new();
        if !self.is_iface(key) {
            let mut current = self.ecj_supers(t).0;
            while let Some(c) = current {
                let id = c.class_id()?;
                if id == key {
                    return Some(c);
                }
                if seen.contains(&id) {
                    return None;
                }
                seen.push(id);
                current = self.ecj_supers(&c).0;
            }
            return None;
        }
        let mut visit: Vec<Type> = Vec::new();
        let mut current = Some(t.clone());
        while let Some(c) = current {
            let Some(id) = c.class_id() else {
                break;
            };
            if seen.contains(&id) {
                break;
            }
            seen.push(id);
            let (sup, ifaces) = self.ecj_supers(&c);
            for i in ifaces {
                if !visit.contains(&i) {
                    visit.push(i);
                }
            }
            current = sup;
        }
        let mut k = 0;
        while k < visit.len() {
            if visit[k].class_id() == Some(key) {
                return Some(visit[k].clone());
            }
            for i in self.ecj_supers(&visit[k].clone()).1 {
                if !visit.contains(&i) {
                    visit.push(i);
                }
            }
            k += 1;
        }
        None
    }

    fn erased_collision(&self, one: &Type, two: &Type) -> Option<(Type, Type)> {
        let (Some(one_class), Some(two_class)) = (one.class_id(), two.class_id()) else {
            return None;
        };
        let object = self.cx.syms.object;
        let mut invocations: FxHashMap<ClassId, Vec<Type>> = FxHashMap::default();
        let mut visit: Vec<Type> = vec![one.clone()];
        if !self.ecj_original(one) {
            invocations.insert(one_class, vec![one.clone()]);
        }
        let mut i = 0;
        while i < visit.len() {
            let (sup, ifaces) = self.ecj_supers(&visit[i].clone());
            for s in ifaces.into_iter().chain(sup) {
                if visit.contains(&s) {
                    continue;
                }
                if let Some(c) = s.class_id()
                    && !self.ecj_original(&s)
                {
                    invocations.insert(c, vec![s.clone()]);
                }
                visit.push(s);
            }
            i += 1;
        }
        let mut erased: Vec<Option<ClassId>> = visit.iter().map(Type::class_id).collect();
        let mut remaining = erased.len();
        let two_interface = self.is_iface(two_class);
        for slot in erased.iter_mut() {
            let Some(key) = *slot else {
                continue;
            };
            let found = if key == object && two_interface {
                Some(Type::class(object))
            } else {
                self.super_type_originating_from(two, key)
            };
            let Some(found) = found else {
                *slot = None;
                remaining -= 1;
                if remaining == 0 {
                    return None;
                }
                continue;
            };
            let entry = invocations.entry(key).or_default();
            if !entry.contains(&found) {
                entry.push(found);
            }
        }
        if remaining > 1 {
            for i in 0..erased.len() {
                let Some(a) = erased[i] else {
                    continue;
                };
                for (j, slot) in erased.iter_mut().enumerate() {
                    let Some(b) = *slot else {
                        continue;
                    };
                    if i == j || (b == object && self.is_iface(a)) {
                        continue;
                    }
                    if self.cx.model.is_subclass(a, b).unwrap_or(false) {
                        *slot = None;
                    }
                }
            }
        }
        erased
            .into_iter()
            .flatten()
            .find_map(|key| match invocations.get(&key) {
                Some(found) if found.len() > 1 => Some((found[0].clone(), found[1].clone())),
                _ => None,
            })
    }

    fn class_collisions(&self, class: ClassId) -> Vec<(Type, Type)> {
        let Ok(info) = self.cx.model.complete(class) else {
            return Vec::new();
        };
        let superclass = (!info.is_interface()).then(|| {
            info.superclass
                .clone()
                .unwrap_or_else(|| self.mt.object_type())
        });
        let mut out = Vec::new();
        'next: for (i, one) in info.interfaces.iter().enumerate() {
            if let Some(sc) = &superclass
                && let Some(c) = self.erased_collision(sc, one)
            {
                out.push(c);
                continue;
            }
            for two in &info.interfaces[..i] {
                if let Some(c) = self.erased_collision(one, two) {
                    out.push(c);
                    continue 'next;
                }
            }
        }
        out
    }

    fn hierarchy_collides(&self, class: ClassId) -> bool {
        let tracked = self.cx.model.completion_reads_tracked();
        if !tracked && let Some(&b) = self.cx.sources.ecj_cache.collide.read().get(&class) {
            return b;
        }
        let failures = merapi_model::transient_failures();
        let collides = matches!(
            self.cx.model.source(class),
            merapi_model::ClassSource::Source(_)
        ) && !self.class_collisions(class).is_empty();
        if !self.cx.model.completion_reads_tracked()
            && merapi_model::transient_failures() == failures
        {
            self.cx
                .sources
                .ecj_cache
                .collide
                .write()
                .insert(class, collides);
        }
        collides
    }

    fn superinterface_collisions(&self, interfaces: &[Type]) -> Vec<bool> {
        let mut skip = vec![false; interfaces.len()];
        let mut inconsistent = self.hierarchy_collides(self.cx.class);
        let mut current = self.superclass.clone();
        let mut seen = FxHashSet::default();
        while !inconsistent && let Some(t) = current {
            let Some(c) = t.class_id() else {
                break;
            };
            if !seen.insert(c) {
                break;
            }
            inconsistent |= self.ecj_original(&t) && self.hierarchy_collides(c);
            current = self.ecj_supers(&t).0;
        }
        inconsistent = inconsistent
            || interfaces.iter().any(|t| {
                self.ecj_original(t) && t.class_id().is_some_and(|c| self.hierarchy_collides(c))
            });
        if !inconsistent {
            return skip;
        }
        for i in 0..interfaces.len() {
            let erasure = interfaces[i].class_id();
            for j in i + 1..interfaces.len() {
                if interfaces[j].class_id() == erasure {
                    skip[i] = true;
                    skip[j] = true;
                }
            }
        }
        skip
    }

    fn ecj_graph(&self, c: ClassId) -> Option<std::sync::Arc<EcjGraph>> {
        let tracked = self.cx.model.completion_reads_tracked();
        if !tracked {
            let map = self.cx.sources.ecj_cache.graph.read();
            if let Some(g) = map.get(&c) {
                return Some(std::sync::Arc::clone(g));
            }
        }
        let Ok(info) = self.cx.model.complete(c) else {
            return None;
        };
        let superclass = if c == self.cx.syms.object {
            None
        } else if info.is_interface() {
            Some(self.mt.object_type())
        } else {
            Some(
                info.superclass
                    .clone()
                    .unwrap_or_else(|| self.mt.object_type()),
            )
        };
        let methods: Vec<MethodId> = info
            .methods
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                !m.is_constructor()
                    && !m.is_static_init()
                    && !m.flags.contains(Flags::BRIDGE)
                    && !crate::check::is_unentered_synthetic(m)
                    && !m.name.as_str().starts_with("lambda$")
            })
            .map(|(i, _)| MethodId {
                class: c,
                index: i as u32,
            })
            .collect();
        let plain = info.type_params.is_empty()
            && !matches!(info.nesting, merapi_model::Nesting::Member { .. });
        let graph = std::sync::Arc::new(EcjGraph {
            superclass,
            interfaces: info.interfaces.clone(),
            methods: std::sync::Arc::from(methods.into_boxed_slice()),
            plain,
        });
        if self.cx.model.completion_reads_tracked() {
            return Some(graph);
        }
        let mut map = self.cx.sources.ecj_cache.graph.write();
        Some(std::sync::Arc::clone(map.entry(c).or_insert(graph)))
    }

    fn instantiate_ecj(&self, t: &Type, class: ClassId, member: &Type) -> Type {
        if self.mt.is_raw(t) {
            return self.mt.erasure(member);
        }
        let formals = self.mt.formals(class);
        if formals.is_empty() {
            return member.clone();
        }
        let actuals = self.mt.allparams(&self.mt.class_bound(t));
        self.mt.subst(member, &formals, &actuals)
    }

    fn graph_supertype(&self, t: &Type, class: ClassId, g: &EcjGraph) -> Option<Type> {
        g.superclass.as_ref().map(|m| {
            if g.plain {
                m.clone()
            } else {
                self.instantiate_ecj(t, class, m)
            }
        })
    }

    fn graph_interfaces(&self, t: &Type, class: ClassId, g: &EcjGraph) -> Vec<Type> {
        if g.interfaces.is_empty() {
            return Vec::new();
        }
        if g.plain {
            return g.interfaces.to_vec();
        }
        g.interfaces
            .iter()
            .map(|i| self.instantiate_ecj(t, class, i))
            .collect()
    }

    fn ecj_interfaces(&self, t: &Type) -> Vec<Type> {
        let Some(class) = t.class_id() else {
            return self.mt.interfaces(t);
        };
        match self.ecj_graph(class) {
            Some(g) => self.graph_interfaces(t, class, &g),
            None => self.mt.interfaces(t),
        }
    }

    fn methods_of(&self, c: ClassId) -> std::sync::Arc<[MethodId]> {
        match self.ecj_graph(c) {
            Some(g) => std::sync::Arc::clone(&g.methods),
            None => std::sync::Arc::from(Vec::new()),
        }
    }

    fn collect_interfaces(&self, ifaces: &[Type], seen: &mut Vec<Type>) {
        for t in ifaces {
            if !seen.contains(t) {
                seen.push(t.clone());
                self.collect_interfaces(&self.ecj_interfaces(t), seen);
            }
        }
    }

    fn sort_types(&self, types: Vec<Type>) -> Vec<Type> {
        let mut input: Vec<Option<Type>> = types.into_iter().map(Some).collect();
        let mut output = Vec::new();
        let mut active = Vec::new();
        for i in 0..input.len() {
            self.sort_one(&mut input, i, &mut output, &mut active);
        }
        output
    }

    fn sort_one(
        &self,
        input: &mut Vec<Option<Type>>,
        i: usize,
        output: &mut Vec<Type>,
        active: &mut Vec<usize>,
    ) {
        if active.contains(&i) {
            return;
        }
        let Some(t) = input[i].clone() else {
            return;
        };
        active.push(i);
        let mut supers: Vec<Type> = Vec::new();
        if let Some(s) = self.mt.supertype(&t) {
            supers.push(s);
        }
        supers.extend(self.mt.interfaces(&t));
        for s in supers {
            if s.class_id() == Some(self.cx.syms.object) {
                continue;
            }
            if let Some(j) = input.iter().position(|x| x.as_ref() == Some(&s)) {
                self.sort_one(input, j, output, active);
            }
        }
        active.pop();
        if input[i].is_some() {
            output.push(t);
            input[i] = None;
        }
    }

    fn inherited_interfaces(&self) -> Vec<Type> {
        let list = self.collected_interfaces();
        if list.len() > 1 {
            self.sort_types(list)
        } else {
            list
        }
    }

    fn collected_interfaces(&self) -> Vec<Type> {
        let mut list = Vec::new();
        self.collect_interfaces(&self.interfaces, &mut list);
        let mut cur = self.superclass.clone();
        let mut seen = FxHashSet::default();
        while let Some(t) = cur {
            let Some(c) = t.class_id() else {
                break;
            };
            if c == self.cx.syms.object || !seen.insert(c) {
                break;
            }
            match self.ecj_graph(c) {
                Some(g) => {
                    self.collect_interfaces(&self.graph_interfaces(&t, c, &g), &mut list);
                    cur = self.graph_supertype(&t, c, &g);
                }
                None => {
                    self.collect_interfaces(&self.mt.interfaces(&t), &mut list);
                    cur = self.mt.supertype(&t);
                }
            }
        }
        list
    }

    fn compute_inherited(&mut self, type_variable: bool) -> Vec<(Symbol, Vec<Mb>)> {
        let mut table: Vec<(Symbol, Vec<Mb>)> = Vec::new();
        let mut non_visible: Vec<(Symbol, Vec<Mb>)> = Vec::new();
        let this_pkg = self.package_of(self.cx.class);
        let mut st = self.superclass.clone();
        let mut seen = FxHashSet::default();
        while let Some(t) = st {
            let Some(c) = t.class_id() else {
                break;
            };
            if !seen.insert(c) {
                break;
            }
            let graph = self.ecj_graph(c);
            let methods = match &graph {
                Some(g) => std::sync::Arc::clone(&g.methods),
                None => std::sync::Arc::from(Vec::new()),
            };
            'next: for id in methods.iter().rev().copied() {
                if self.has_any_flag(id, Flags::PRIVATE) {
                    continue;
                }
                let Some(m) = self.make(&t, id) else {
                    continue;
                };
                let slot = table.iter().position(|(n, _)| *n == m.name);
                if let Some(s) = slot {
                    for e in &table[s].1 {
                        if e.decl != m.decl
                            && self.methods_compatible(e, &m)
                            && !self.can_differ_in_erasure(e, &m)
                        {
                            if Self::package_private(&m) && Self::abstract_(&m) {
                                self.check_package_private_abstract_method(&m);
                            }
                            if Self::package_private(&m)
                                && !Self::abstract_(&m)
                                && self.package_of(e.id.class) != self.package_of(m.id.class)
                                && this_pkg == self.package_of(m.id.class)
                                && !self.return_types_compatible(&m, e)
                            {
                                continue;
                            }
                            continue 'next;
                        }
                    }
                }
                if !Self::package_private(&m)
                    || self.package_of(m.id.class) == this_pkg
                    || type_variable
                {
                    match slot {
                        Some(s) => table[s].1.push(m),
                        None => table.push((m.name, vec![m])),
                    }
                } else {
                    if let Some(s) = non_visible.iter().position(|(n, _)| *n == m.name) {
                        if Self::abstract_(&m)
                            && non_visible[s]
                                .1
                                .iter()
                                .any(|e| self.methods_compatible(e, &m))
                        {
                            continue 'next;
                        }
                        non_visible[s].1.push(m.clone());
                    } else {
                        non_visible.push((m.name, vec![m.clone()]));
                    }
                    if Self::abstract_(&m) && !self.is_abstract {
                        self.abstract_method_cannot_be_overridden(&m);
                    }
                    if !Self::static_(&m) {
                        let current = self.current_methods(m.name);
                        if let Some(local) = current
                            .iter()
                            .find(|c| !Self::static_(c) && self.methods_compatible(c, &m))
                        {
                            self.overriding_package_default_method(local, &m);
                        }
                    }
                }
            }
            st = match &graph {
                Some(g) => self.graph_supertype(&t, c, g),
                None => self.mt.supertype(&t),
            };
        }
        let sorted = self.inherited_interfaces();
        let skip = self.superinterface_collisions(&sorted);
        for (t, _) in sorted.iter().zip(skip).rev().filter(|(_, skip)| !skip) {
            let Some(c) = t.class_id() else {
                continue;
            };
            'next_i: for id in self.methods_of(c).iter().rev().copied() {
                if self.has_any_flag(id, Flags::PRIVATE | Flags::STATIC) {
                    continue;
                }
                let Some(m) = self.make(t, id) else {
                    continue;
                };
                match table.iter().position(|(n, _)| *n == m.name) {
                    None => table.push((m.name, vec![m])),
                    Some(s) => {
                        for e in &table[s].1 {
                            if self.interface_method_implemented(&m, e)
                                && !self.can_differ_in_erasure(e, &m)
                            {
                                continue 'next_i;
                            }
                        }
                        table[s].1.push(m);
                    }
                }
            }
        }
        table
    }

    fn verify_type_variables(&mut self) {
        let cx = self.cx;
        let Some(node) = cx.sources.class_node(cx.index) else {
            return;
        };
        let params: Vec<ast::TypeParameter> = node
            .children()
            .filter(|n| n.kind() == merapi_syntax::SyntaxKind::TYPE_PARAMETERS)
            .flat_map(|n| n.children().filter_map(ast::TypeParameter::cast))
            .collect();
        for (param, &var) in params.iter().zip(cx.info.type_params.iter()).rev() {
            let (Some(info), Some(name)) = (cx.model.type_var_info(var), param.name()) else {
                continue;
            };
            let superclass = match &info.class_bound {
                Some(t @ Type::Class(_)) => t.clone(),
                Some(t) => self.mt.erasure(t),
                None => self.mt.object_type(),
            };
            let object = superclass.class_id() == Some(cx.syms.object);
            if info.interface_bounds.len() < 1 + usize::from(object) {
                continue;
            }
            self.superclass = Some(superclass);
            self.interfaces = info.interface_bounds.to_vec();
            self.rep.at = Span::new(cx.file, name.text_range());
            self.check_type_variable_methods();
        }
    }

    fn check_type_variable_methods(&mut self) {
        let table = self.compute_inherited(true);
        let names: Vec<Symbol> = table.iter().map(|(n, _)| *n).collect();
        for s in selector_order(&names) {
            let mut inherited: Vec<Option<Mb>> = table[s].1.iter().cloned().map(Some).collect();
            for i in 0..inherited.len() {
                let Some(first) = inherited[i].clone() else {
                    continue;
                };
                let mut matching = vec![first];
                for slot in &mut inherited[i + 1..] {
                    let Some(other) = slot.as_ref() else {
                        continue;
                    };
                    if self.can_skip_pair(&matching[0], other) {
                        continue;
                    }
                    if let Some(sub) = self.compute_substitute(other, &matching[0])
                        && self.is_subst_param_subsig(&matching[0], &sub)
                    {
                        matching.push(sub);
                        *slot = None;
                    }
                }
                if !self.type_variable_returns_agree(&matching) {
                    self.incompatible_return_types(&matching, &vec![false; matching.len()]);
                    break;
                }
            }
        }
    }

    fn type_variable_returns_agree(&mut self, matching: &[Mb]) -> bool {
        let first = &matching[0];
        let first_interface = self.is_iface(first.id.class);
        for other in matching[1..].iter().rev() {
            let other_interface = self.is_iface(other.id.class);
            let pair = match (first_interface, other_interface) {
                (true, false) => Some((other, first)),
                (false, true) => Some((first, other)),
                _ => None,
            };
            if let Some((implementation, method)) = pair
                && !Self::abstract_(implementation)
                && !Self::as_visible(implementation, method)
            {
                let d = Diagnostic::error(em::INHERITED_METHOD_REDUCES_VISIBILITY)
                    .arg(self.qualified(implementation))
                    .arg(self.type_str(&method.decl))
                    .at(self.rep.at);
                self.out.push(d);
            }
            if !self.return_types_compatible(first, other)
                && !(first_interface
                    && other_interface
                    && self.return_types_compatible(other, first))
            {
                return false;
            }
        }
        true
    }

    fn as_visible(m: &Mb, inherited: &Mb) -> bool {
        if m.flags.contains(Flags::PUBLIC) {
            return true;
        }
        if inherited.flags.contains(Flags::PUBLIC) {
            return false;
        }
        m.flags.contains(Flags::PROTECTED) || !inherited.flags.contains(Flags::PROTECTED)
    }

    fn check_package_private_abstract_method(&mut self, m: &Mb) {
        let necessary = self.package_of(m.id.class);
        if necessary == self.package_of(self.cx.class) {
            return;
        }
        let mut sup = self.superclass.clone();
        let mut seen = Vec::new();
        loop {
            let Some(t) = sup else {
                return;
            };
            let Some(c) = t.class_id() else {
                return;
            };
            if seen.contains(&c) {
                return;
            }
            seen.push(c);
            if self.cx.model.complete(c).is_err() {
                return;
            }
            if !self.class_is_abstract(c) {
                return;
            }
            if necessary == self.package_of(c) {
                let found = self.methods_of(c).iter().copied().any(|id| {
                    let Some(info) = self.cx.model.method(id) else {
                        return false;
                    };
                    if info.name != m.name
                        || info.flags.contains(Flags::PRIVATE)
                        || info.is_constructor()
                    {
                        return false;
                    }
                    let Some(candidate) = self.make(&t, id) else {
                        return false;
                    };
                    self.methods_compatible(&candidate, m)
                });
                if found {
                    return;
                }
            }
            let next = self.mt.supertype(&t);
            match next {
                Some(n) if n.class_id() == Some(m.id.class) => break,
                Some(n) => sup = Some(n),
                None => return,
            }
        }
        self.abstract_method_cannot_be_overridden(m);
    }

    fn abstract_method_cannot_be_overridden(&mut self, m: &Mb) {
        let shown = match self.cx.info.nesting {
            merapi_model::Nesting::Anonymous { .. } => {
                let base = self
                    .cx
                    .info
                    .interfaces
                    .first()
                    .or(self.cx.info.superclass.as_ref())
                    .and_then(Type::class_id)
                    .map(|c| self.cx.types.class_display(c))
                    .unwrap_or_default();
                format!("new {base}(){{}}")
            }
            _ => self.cx.info.simple_name.to_string(),
        };
        let d = Diagnostic::error(em::ABSTRACT_METHOD_CANNOT_BE_OVERRIDDEN)
            .arg(shown)
            .arg(self.qualified(m))
            .at(self.rep.at);
        self.out.push(d);
    }

    fn overriding_package_default_method(&mut self, local: &Mb, inherited: &Mb) {
        let owner = match self.cx.info.nesting {
            merapi_model::Nesting::Anonymous { .. } => self.rep.shown.clone(),
            _ => self.short_type(&local.decl),
        };
        let d = Diagnostic::warning(em::OVERRIDING_PACKAGE_DEFAULT_METHOD)
            .arg(format!("{owner}.{}", self.readable(local)))
            .arg(self.short_type(&inherited.decl))
            .at(self.ecj_method_span(local.id.index as usize));
        self.out.push(d);
    }

    fn ecj_return_span(&self, index: usize) -> Span {
        let range = (|| {
            let MethodSource::Declared { member } = *self.cx.header.methods.get(index)? else {
                return None;
            };
            match self.cx.members().get(member)? {
                ast::Member::MethodDecl(d) => {
                    let ty = d.return_type()?;
                    let syntax = ty.syntax();
                    let range = crate::unused::trimmed_range(syntax);
                    let text = syntax.text().to_string();
                    let end = text.find('<').map_or(range.end(), |at| {
                        range.start() + merapi_span::TextSize::from(at as u32)
                    });
                    Some(TextRange::new(range.start(), end))
                }
                _ => None,
            }
        })();
        range.map_or(self.rep.at, |r| Span::new(self.cx.file, r))
    }

    fn ecj_method_span(&self, index: usize) -> Span {
        let range = (|| {
            let MethodSource::Declared { member } = *self.cx.header.methods.get(index)? else {
                return None;
            };
            match self.cx.members().get(member)? {
                ast::Member::MethodDecl(d) => {
                    let name = d.name()?;
                    let end = d
                        .throws_clause()
                        .map(|t| AstNode::syntax(&t).text_range().end())
                        .or_else(|| {
                            d.parameters()
                                .map(|p| AstNode::syntax(&p).text_range().end())
                        })?;
                    Some(TextRange::new(name.text_range().start(), end))
                }
                _ => None,
            }
        })();
        Span::new(
            self.cx.file,
            range.unwrap_or_else(|| TextRange::empty(self.cx.sources.class_pos(self.cx.index))),
        )
    }

    fn current_methods(&self, name: Symbol) -> Vec<Mb> {
        self.methods_of(self.cx.class)
            .iter()
            .rev()
            .copied()
            .filter_map(|id| {
                let info = self.cx.model.method(id)?;
                if info.name != name {
                    return None;
                }
                Some(Mb {
                    id,
                    name,
                    decl: self.this.clone(),
                    sig: self.plain_sig(self.mt.declared_method_type(id)?),
                    flags: info.flags,
                    generic: None,
                })
            })
            .collect()
    }

    fn can_skip_inherited(&self) -> bool {
        if let Some(s) = &self.superclass
            && let Some(c) = s.class_id()
            && (self.class_is_abstract(c) || self.is_parameterized_type(s))
        {
            return false;
        }
        self.interfaces.is_empty()
    }

    fn can_skip_pair(&self, one: &Mb, two: &Mb) -> bool {
        one.decl == two.decl && !self.is_parameterized_type(&one.decl)
    }

    fn must_implement_abstract_methods(&self) -> bool {
        !self.is_interface && !self.is_abstract
    }

    fn verify(&mut self) {
        let must_implement = self.must_implement_abstract_methods();
        let skip_inherited = must_implement && self.can_skip_inherited();
        let mut table: Vec<Option<(Symbol, Vec<Mb>)>> = self
            .compute_inherited(false)
            .into_iter()
            .map(Some)
            .collect();
        let names: Vec<Symbol> = table.iter().flatten().map(|(n, _)| *n).collect();
        for i in selector_order(&names) {
            let Some((name, inherited)) = table[i].take() else {
                continue;
            };
            let current = self.current_methods(name);
            let mut inherited = Self::concrete_first(inherited);
            if current.is_empty() && skip_inherited {
                continue;
            }
            if inherited.len() == 1 && current.is_empty() {
                if must_implement && Self::abstract_(&inherited[0]) {
                    self.check_abstract_method(&inherited[0]);
                }
                continue;
            }
            self.check_selector(&current, &mut inherited, must_implement);
        }
    }

    fn check_selector(&mut self, current: &[Mb], inherited: &mut [Mb], must_implement: bool) {
        let n = inherited.len();
        let mut matching: Vec<Mb> = Vec::new();
        let mut found: Vec<Option<usize>> = vec![None; n];
        let mut skip = vec![false; n];
        let mut overridden = vec![false; n];
        let mut is_inherited = vec![true; n];
        for (ci, cm) in current.iter().enumerate() {
            for j in 0..n {
                if let Some(im) = self.compute_substitute(&inherited[j], cm)
                    && found[j].is_none()
                    && self.is_subst_param_subsig(cm, &im)
                {
                    let o = self.could_override(cm, &im);
                    overridden[j] = o;
                    skip[j] = o;
                    found[j] = Some(ci);
                }
            }
        }
        for i in 0..n {
            let mm = found[i];
            for j in i + 1..n {
                if mm.is_some() && mm == found[j] {
                    continue;
                }
                if self.can_skip_pair(&inherited[i], &inherited[j]) {
                    continue;
                }
                if inherited[i].decl != inherited[j].decl {
                    if self.skippable_or_overridden(
                        &inherited[i],
                        &inherited[j],
                        &mut skip,
                        &mut overridden,
                        &mut is_inherited,
                        j,
                    ) {
                        continue;
                    }
                    if self.skippable_or_overridden(
                        &inherited[j],
                        &inherited[i],
                        &mut skip,
                        &mut overridden,
                        &mut is_inherited,
                        i,
                    ) {
                        continue;
                    }
                }
            }
        }
        for i in 0..n {
            let mm = found[i];
            if skip[i] {
                continue;
            }
            let im = inherited[i].clone();
            if mm.is_none() {
                matching.push(im.clone());
            }
            for j in i + 1..n {
                if found[j].is_some() {
                    continue;
                }
                let other = inherited[j].clone();
                if self.can_skip_pair(&im, &other) {
                    continue;
                }
                if let Some(r) = self.find_replaced(&im, &other) {
                    matching.push(r);
                    skip[j] = true;
                } else if let Some(r) = self.find_replaced(&other, &im) {
                    matching.push(r);
                    skip[j] = true;
                } else if mm.is_none() {
                    self.check_inherited_pair(&im, &other);
                }
            }
            if matching.is_empty() {
                continue;
            }
            if matching.len() > 1 {
                let (mo, mi) = if matching.len() != n {
                    let mut mo = vec![false; matching.len()];
                    let mut mi = vec![false; matching.len()];
                    for (j, m) in matching.iter().enumerate() {
                        if let Some(k) = inherited.iter().position(|x| self.same(x, m)) {
                            mo[j] = overridden[k];
                            mi[j] = is_inherited[k];
                        }
                    }
                    (mo, mi)
                } else {
                    (overridden.clone(), is_inherited.clone())
                };
                let methods = std::mem::take(&mut matching);
                self.check_inherited_methods(&methods, &mo, &mi);
            } else if must_implement && Self::abstract_(&matching[0]) && mm.is_none() {
                let m = matching[0].clone();
                self.check_abstract_method(&m);
            }
            matching.clear();
        }
    }

    fn skippable_or_overridden(
        &self,
        specific: &Mb,
        general: &Mb,
        skip: &mut [bool],
        overridden: &mut [bool],
        is_inherited: &mut [bool],
        idx: usize,
    ) -> bool {
        let si = self.is_iface(specific.id.class);
        let gi = self.is_iface(general.id.class);
        if !si && gi {
            if !Self::abstract_(specific) && self.is_param_subsig(specific, general) {
                is_inherited[idx] = false;
                return true;
            } else if self.interface_method_implemented(general, specific) {
                skip[idx] = true;
                overridden[idx] = true;
                return true;
            }
        } else if si == gi
            && self
                .cx
                .types
                .is_subclass(specific.id.class, general.id.class)
            && self.is_method_subsignature(specific, general)
        {
            skip[idx] = true;
            overridden[idx] = true;
            return true;
        }
        false
    }

    fn find_replaced(&self, specific: &Mb, general: &Mb) -> Option<Mb> {
        let sub = self.compute_substitute(general, specific)?;
        let concrete_enough = !Self::abstract_(specific)
            || Self::abstract_(general)
            || (Self::default_method(general) && !self.is_iface(specific.id.class));
        (concrete_enough && self.is_subst_param_subsig(specific, &sub)).then_some(sub)
    }

    fn check_inherited_pair(&mut self, a: &Mb, b: &Mb) {
        if Self::static_(a) {
            return;
        }
        let (a, b) = (self.original(a), self.original(b));
        if !self.erasures_equal(&a, &b) {
            return;
        }
        if a.id.class != b.id.class
            && (self.cx.types.is_subclass(a.id.class, b.id.class)
                || self.cx.types.is_subclass(b.id.class, a.id.class))
        {
            return;
        }
        let d = Diagnostic::error(em::INHERITED_NAME_CLASH)
            .arg(a.name.to_string())
            .arg(self.params_str(&a, &a.sig.params))
            .arg(self.type_str(&a.decl))
            .arg(self.params_str(&b, &b.sig.params))
            .arg(self.type_str(&b.decl))
            .at(self.rep.at);
        self.out.push(d);
    }

    fn check_inherited_methods(&mut self, methods: &[Mb], overridden: &[bool], inherited: &[bool]) {
        let mut cont = true;
        let mut concrete: Option<usize> = None;
        let abstract_super = methods
            .iter()
            .position(|m| !self.is_iface(m.id.class) && m.decl != self.this && Self::abstract_(m));
        let mut trump = false;
        for i in 0..methods.len() {
            if !(inherited[i] && !Self::abstract_(&methods[i])) {
                continue;
            }
            if Self::default_method(&methods[i])
                && abstract_super.is_some_and(|a| self.params_equal(&methods[a], &methods[i]))
                && concrete.is_none()
            {
                trump = true;
            } else {
                trump = false;
                if let Some(c) = concrete {
                    if overridden[i] && self.methods_compatible(&methods[c], &methods[i]) {
                        continue;
                    }
                    if methods[c].decl == methods[i].decl
                        && methods[c].sig.tvars.len() != methods[i].sig.tvars.len()
                    {
                        if methods[c].sig.tvars.is_empty()
                            && self.same(&self.original(&methods[c]), &methods[i])
                        {
                            continue;
                        }
                        if methods[i].sig.tvars.is_empty()
                            && self.same(&self.original(&methods[i]), &methods[c])
                        {
                            continue;
                        }
                    }
                    self.duplicate_inherited(&methods[c], &methods[i]);
                    cont = false;
                }
                concrete = Some(i);
            }
        }
        if !cont {
            return;
        }
        if trump {
            if !self.is_abstract
                && let Some(a) = abstract_super
            {
                self.must_implement(&methods[a]);
                return;
            }
        } else if concrete.is_some_and(|c| Self::default_method(&methods[c]))
            && !self.check_inherited_default_methods(methods, overridden)
        {
            return;
        }
        self.mv_check_inherited_methods(methods, overridden);
    }

    fn check_inherited_default_methods(&mut self, methods: &[Mb], overridden: &[bool]) -> bool {
        if methods.len() < 2 {
            return true;
        }
        let mut ok = true;
        'outer: for i in 0..methods.len() {
            if !Self::default_method(&methods[i]) || overridden[i] {
                continue;
            }
            for j in 0..methods.len() {
                if j == i || overridden[j] {
                    continue;
                }
                if self.is_method_subsignature(&methods[i], &methods[j])
                    && !self.does_override(&methods[i], &methods[j])
                    && !self.does_override(&methods[j], &methods[i])
                {
                    let d = Diagnostic::error(em::INHERITED_DEFAULT_CONFLICTS_WITH_OTHER)
                        .arg(self.readable(&methods[i]))
                        .arg(self.type_str(&methods[i].decl))
                        .arg(self.type_str(&methods[j].decl))
                        .at(self.rep.at);
                    self.out.push(d);
                    ok = false;
                    continue 'outer;
                }
            }
        }
        ok
    }

    fn mv_check_inherited_methods(&mut self, methods: &[Mb], overridden: &[bool]) {
        let len = methods.len();
        let concrete = !(self.is_interface || Self::abstract_(&methods[0]));
        if !concrete {
            let best = if len == 1 {
                Some(0)
            } else {
                self.find_best(methods)
            };
            let b = best.unwrap_or(0);
            if self.must_implement_abstract_method(methods[b].id.class) {
                if b == 0 || self.is_iface(methods[0].id.class) {
                    self.must_implement(&methods[b]);
                } else {
                    self.must_implement_over(&methods[b], &methods[0]);
                }
            } else if best.is_none() {
                self.incompatible_return_types(methods, overridden);
            }
            return;
        }
        if len < 2 {
            return;
        }
        let mut index = len;
        loop {
            index -= 1;
            if index == 0 || !self.check_inherited_return_types(&methods[0], &methods[index]) {
                break;
            }
        }
        if index > 0 {
            match self.find_best(methods) {
                None => self.incompatible_return_types(methods, overridden),
                Some(b) => self.must_implement_over(&methods[b], &methods[0]),
            }
            return;
        }
        let abstracts: Vec<Mb> = methods
            .iter()
            .enumerate()
            .filter(|(i, m)| Self::abstract_(m) || (*i != 0 && Self::default_method(m)))
            .map(|(_, m)| m.clone())
            .collect();
        if abstracts.is_empty() {
            return;
        }
        self.check_concrete_inherited(&methods[0], &abstracts);
    }

    fn check_inherited_return_types(&mut self, method: &Mb, other: &Mb) -> bool {
        if self.return_types_compatible(method, other) {
            return true;
        }
        if self.unsafe_return_override(method, other) {
            if !self.implements_interface(method.id.class, other.id.class, false) {
                self.unsafe_return_warning(method, other);
            }
            return true;
        }
        false
    }

    fn unsafe_return_override(&self, current: &Mb, inherited: &Mb) -> bool {
        if self.same_type(&current.sig.ret, &self.mt.erasure(&inherited.sig.ret))
            && current
                .sig
                .params
                .iter()
                .zip(inherited.sig.params.iter())
                .any(|(a, b)| !self.same_type(a, b))
        {
            return true;
        }
        let orig = self.original(inherited);
        if current.sig.tvars.is_empty() && !orig.sig.tvars.is_empty() {
            let (a, b) = (
                self.mt.erasure(&current.sig.ret).class_id(),
                self.mt.erasure(&inherited.sig.ret).class_id(),
            );
            if let (Some(a), Some(b)) = (a, b)
                && self.cx.types.is_subclass(a, b)
            {
                return true;
            }
        }
        false
    }

    fn find_best(&mut self, methods: &[Mb]) -> Option<usize> {
        'find: for (i, m) in methods.iter().enumerate() {
            if !(Self::abstract_(m) || Self::default_method(m)) {
                continue;
            }
            for (j, o) in methods.iter().enumerate() {
                if i == j {
                    continue;
                }
                if !self.check_inherited_return_types(m, o) {
                    if self.is_interface && o.id.class == self.cx.syms.object {
                        return Some(i);
                    }
                    continue 'find;
                }
            }
            return Some(i);
        }
        None
    }

    fn must_implement_abstract_method(&self, declaring: ClassId) -> bool {
        if !self.must_implement_abstract_methods() {
            return false;
        }
        let Some(mut sup) = self.superclass.as_ref().and_then(Type::class_id) else {
            return true;
        };
        if !self.is_iface(declaring) {
            while self.class_is_abstract(sup) && sup != declaring {
                match self.superclass_of(sup) {
                    Some(s) => sup = s,
                    None => break,
                }
            }
        } else {
            if self.implements_interface(self.cx.class, declaring, false)
                && !self.implements_interface(sup, declaring, true)
            {
                return true;
            }
            while self.class_is_abstract(sup) && !self.implements_interface(sup, declaring, false) {
                match self.superclass_of(sup) {
                    Some(s) => sup = s,
                    None => break,
                }
            }
        }
        self.class_is_abstract(sup)
    }

    fn check_abstract_method(&mut self, m: &Mb) {
        if self.must_implement_abstract_method(m.id.class) {
            self.must_implement(m);
        }
    }

    fn short_type(&self, t: &Type) -> String {
        if let Some(c) = t.class_id()
            && let Ok(info) = self.cx.model.complete(c)
            && let merapi_model::Nesting::Anonymous { .. } = info.nesting
        {
            let base = info
                .interfaces
                .first()
                .or(info.superclass.as_ref())
                .map(|t| self.type_str(t))
                .unwrap_or_default();
            return format!("new {base}(){{}}");
        }
        self.type_str(t)
    }

    fn type_str(&self, t: &Type) -> String {
        self.cx.types.display(t)
    }

    fn params_str(&self, m: &Mb, params: &[Type]) -> String {
        let n = params.len();
        params
            .iter()
            .enumerate()
            .map(|(i, p)| match p {
                Type::Array(e) if i + 1 == n && m.flags.contains(Flags::VARARGS) => {
                    format!("{}...", self.type_str(e))
                }
                _ => self.type_str(p),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn readable(&self, m: &Mb) -> String {
        format!("{}({})", m.name, self.params_str(m, &m.sig.params))
    }

    fn qualified(&self, m: &Mb) -> String {
        format!("{}.{}", self.short_type(&m.decl), self.readable(m))
    }

    fn must_implement(&mut self, m: &Mb) {
        let d = match &self.rep.constant {
            Some(name) => Diagnostic::error(em::ENUM_CONSTANT_MUST_IMPLEMENT_ABSTRACT)
                .arg(name.clone())
                .arg(self.readable(m)),
            None => Diagnostic::error(crate::messages::DOES_NOT_OVERRIDE_ABSTRACT)
                .arg(self.rep.shown.clone())
                .arg(self.readable(m))
                .arg(self.type_str(&m.decl)),
        };
        self.out.push(d.at(self.rep.at));
    }

    fn must_implement_over(&mut self, m: &Mb, concrete: &Mb) {
        let d = Diagnostic::error(em::MUST_IMPLEMENT_OVER_CONCRETE)
            .arg(self.rep.shown.clone())
            .arg(self.qualified(m))
            .arg(self.qualified(concrete))
            .at(self.rep.at);
        self.out.push(d);
    }

    fn incompatible_return_types(&mut self, methods: &[Mb], overridden: &[bool]) {
        let mut s = String::new();
        for i in (0..methods.len()).rev() {
            if overridden[i] {
                continue;
            }
            s.push_str(&self.qualified(&methods[i]));
            if i != 0 {
                s.push_str(", ");
            }
        }
        let d = Diagnostic::error(em::INHERITED_INCOMPATIBLE_RETURN_TYPE)
            .arg(s)
            .at(self.rep.at);
        self.out.push(d);
    }

    fn duplicate_inherited(&mut self, a: &Mb, b: &Mb) {
        let pa = self.params_str(a, &self.original(a).sig.params);
        let pb = self.params_str(b, &self.original(b).sig.params);
        let d = if a.decl != b.decl {
            let key = if Self::default_method(a) && Self::default_method(b) {
                em::DUPLICATE_INHERITED_DEFAULT_METHODS
            } else {
                em::DUPLICATE_INHERITED_METHODS
            };
            Diagnostic::error(key)
                .arg(a.name.to_string())
                .arg(pa)
                .arg(pb)
                .arg(self.type_str(&a.decl))
                .arg(self.type_str(&b.decl))
        } else {
            Diagnostic::error(em::DUPLICATE_PARAMETERIZED_METHODS)
                .arg(a.name.to_string())
                .arg(self.type_str(&a.decl))
                .arg(pa)
                .arg(pb)
        };
        self.out.push(d.at(self.rep.at));
    }

    fn check_concrete_inherited(&mut self, concrete: &Mb, abstracts: &[Mb]) {
        if self.cx.sources.options.ecj.null_types {
            let mut map = self.cx.sources.ecj_concrete_inherited.lock();
            let list = map.entry(self.cx.class).or_default();
            let entry = (
                concrete.id,
                concrete.decl.clone(),
                abstracts.iter().map(|a| (a.id, a.decl.clone())).collect(),
            );
            if !list.contains(&entry) {
                list.push(entry);
            }
        }
        if Self::static_(concrete) {
            let d = Diagnostic::error(em::STATIC_INHERITED_METHOD_CONFLICTS)
                .arg(self.readable(concrete))
                .arg(self.type_str(&abstracts[0].decl))
                .at(self.rep.at);
            self.out.push(d);
        }
        if !concrete.flags.contains(Flags::PUBLIC) {
            let index = if concrete.flags.contains(Flags::PROTECTED) {
                abstracts
                    .iter()
                    .position(|a| a.flags.contains(Flags::PUBLIC))
            } else if Self::package_private(concrete) {
                abstracts.iter().position(|a| !Self::package_private(a))
            } else {
                Some(0)
            };
            if index.is_some() {
                let d = Diagnostic::error(em::INHERITED_METHOD_REDUCES_VISIBILITY)
                    .arg(self.qualified(concrete))
                    .arg(self.type_str(&abstracts[0].decl))
                    .at(self.rep.at);
                self.out.push(d);
            }
        }
        if !concrete.sig.throws.is_empty() {
            for a in abstracts.iter().rev() {
                self.check_exceptions(concrete, a);
            }
        }
        for a in abstracts {
            if concrete.flags.contains(Flags::VARARGS) != a.flags.contains(Flags::VARARGS) {
                let d = self.varargs_conflict(concrete, a, self.rep.at);
                self.out.push(d);
            }
            let original = self.original(a);
            if !self.same_type(&original.sig.ret, &concrete.sig.ret)
                && !self.acceptable_return_type_override(concrete, a)
            {
                self.unsafe_return_warning(concrete, &original);
            }
        }
    }

    fn check_exceptions(&mut self, concrete: &Mb, inherited: &Mb) {
        let syms = self.cx.syms;
        for t in concrete.sig.throws.iter().rev() {
            let Some(c) = self.mt.erasure(t).class_id() else {
                continue;
            };
            let covered = inherited.sig.throws.iter().any(|o| {
                self.mt
                    .erasure(o)
                    .class_id()
                    .is_some_and(|oc| self.superclass_chain_has(c, oc))
            });
            if covered
                || self.superclass_chain_has(c, syms.runtime_exception)
                || self.superclass_chain_has(c, syms.error)
            {
                continue;
            }
            let simple = self.cx.types.class_display(c);
            let simple = simple.rsplit('.').next().unwrap_or(&simple).to_string();
            let owner = self.cx.types.class_display(concrete.id.class);
            let owner = owner.rsplit('.').next().unwrap_or(&owner).to_string();
            let d = Diagnostic::error(em::INHERITED_EXCEPTION_INCOMPATIBLE)
                .arg(simple)
                .arg(format!("{}.{}", owner, self.readable(concrete)))
                .arg(self.qualified(inherited))
                .at(self.rep.at);
            self.out.push(d);
        }
    }

    fn superclass_chain_has(&self, mut c: ClassId, base: ClassId) -> bool {
        let mut seen = Vec::new();
        loop {
            if c == base {
                return true;
            }
            if seen.contains(&c) {
                return false;
            }
            seen.push(c);
            match self.superclass_of(c) {
                Some(s) => c = s,
                None => return false,
            }
        }
    }
}
