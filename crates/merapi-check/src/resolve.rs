use std::rc::Rc;
use std::sync::Arc;

use merapi_diag::MessageKey;
use merapi_model::{
    ClassId, ConstValue, FieldId, FieldLookup, Flags, MethodId, MethodInfo, PrimitiveType, Type,
    TypeVarId,
};

use crate::generics::{Conversion, TypeOps};
use merapi_span::{Span, Symbol, TextSize};
use merapi_syntax::SyntaxKind::{ASSIGN_EXPR, EQ, FIELD_ACCESS, METHOD_CALL, PAREN_EXPR};
use merapi_syntax::SyntaxNode;
use merapi_syntax::SyntaxToken;
use merapi_syntax::ast;
use merapi_syntax::ast::AstNode;

use crate::attr::{Attr, ClassCx};
use crate::enter::{Lookup, MemberType};
use crate::ir::*;
use crate::messages;
use crate::types::prim_widens;

pub enum Resolved {
    Value(Expr),
    Type(ClassId),
    TypeVar(TypeVarId),
    Package(String),
    Error,
}

pub(crate) fn array_bounded_site(mut e: Expr) -> Expr {
    if let Type::Captured(c) = &e.ty
        && let upper @ Type::Array(_) = c.upper()
    {
        e.ty = upper.clone();
    }
    e
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FieldProblemKind {
    UnresolvedName,
    UnresolvedVariable,
    UndefinedField,
}

type CachedCandidates = (Rc<Vec<Cand>>, Option<Rc<HiddenCands>>);
type PlainCacheKey = (ClassId, ClassId, Symbol, Option<Vec<Type>>, bool);
type FullCacheKey = (Type, ClassId, Symbol, Option<Vec<Type>>, bool);

#[derive(Default)]
pub(crate) struct CandidateCache {
    plain: rustc_hash::FxHashMap<PlainCacheKey, CachedCandidates>,
    full: rustc_hash::FxHashMap<FullCacheKey, CachedCandidates>,
}

fn ctor_symbol() -> Symbol {
    static INIT: std::sync::OnceLock<Symbol> = std::sync::OnceLock::new();
    *INIT.get_or_init(|| Symbol::intern("<init>"))
}

enum MemberMap<'a> {
    Clone,
    Erase(&'a merapi_types::Types<'a>),
    Subst {
        mt: &'a merapi_types::Types<'a>,
        formals: Arc<[Type]>,
        params: Vec<Type>,
    },
    Fallback,
}

pub(crate) const CAPTURE_RECEIVER: u32 = 1 << 30;
pub(crate) const CAPTURE_CLOSE: u32 = (1 << 30) - 2;
const CAPTURE_CANONICAL: u32 = (1 << 30) - 1;

fn has_wildcard_args(t: &Type) -> bool {
    match t {
        Type::Class(c) => {
            c.args.iter().any(|a| matches!(a, Type::Wildcard(_)))
                || c.outer.as_ref().is_some_and(has_wildcard_args)
        }
        _ => false,
    }
}

fn captured_pairs(from: &Type, to: &Type, out_from: &mut Vec<Type>, out_to: &mut Vec<Type>) {
    if let (Type::Class(f), Type::Class(t)) = (from, to) {
        for (a, b) in f.args.iter().zip(t.args.iter()) {
            if matches!(a, Type::Captured(_)) && a != b {
                out_from.push(a.clone());
                out_to.push(b.clone());
            }
        }
        if let (Some(fo), Some(to)) = (&f.outer, &t.outer) {
            captured_pairs(fo, to, out_from, out_to);
        }
    }
}

pub(crate) fn mentions_inference_state(t: &Type) -> bool {
    match t {
        Type::Infer(_) | Type::Captured(_) => true,
        Type::Class(c) => {
            c.args.iter().any(mentions_inference_state)
                || c.outer.as_ref().is_some_and(mentions_inference_state)
        }
        Type::Array(e) => mentions_inference_state(e),
        Type::Wildcard(w) => match &**w {
            merapi_model::Wildcard::Unbounded => false,
            merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                mentions_inference_state(b)
            }
        },
        Type::Intersection(i) => i.components.iter().any(mentions_inference_state),
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub struct Cand {
    pub owner: ClassId,
    pub name: Symbol,
    pub params: std::sync::Arc<[Type]>,
    pub unerased_params: Option<std::sync::Arc<[Type]>>,
    pub varargs: bool,
    pub flags: Flags,
    pub ret: Type,
    pub descriptor: Symbol,
    pub thrown: Box<[Type]>,
    pub infer: bool,
    pub raw_site: Option<Type>,
    pub erased_params_changed: bool,
    pub bad_type_args: Option<String>,
    pub bad_bound: Option<ClassId>,
    pub unchecked_targs: bool,
    pub unchecked_infer: bool,
    pub propagated: bool,
    pub unsolved_params: u64,
    pub equivalents: bool,
    pub inherited: bool,
    pub method: Option<MethodId>,
    pub via: Option<ClassId>,
    pub inaccessible: bool,
    pub unmerged: bool,
    pub overridden_varargs: Option<MethodId>,
    pub may_be_bad: std::cell::Cell<Option<bool>>,
}

fn distinct_primitive_arrays(s: &Type, t: &Type) -> bool {
    match (s, t) {
        (Type::Array(s), Type::Array(t)) => match (&**s, &**t) {
            (Type::Primitive(_), t) => **s != *t,
            (_, Type::Primitive(_)) => true,
            (s, t) => distinct_primitive_arrays(s, t),
        },
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub struct HiddenCands {
    pub flags: Flags,
    pub cands: Vec<Cand>,
    pub ecj_first: Option<Cand>,
}

#[derive(Clone)]
pub struct CandidateVec(Rc<Vec<Cand>>);

impl std::ops::Deref for CandidateVec {
    type Target = Vec<Cand>;

    fn deref(&self) -> &Vec<Cand> {
        &self.0
    }
}

impl std::ops::DerefMut for CandidateVec {
    fn deref_mut(&mut self) -> &mut Vec<Cand> {
        Rc::make_mut(&mut self.0)
    }
}

pub struct CandidateVecIntoIter {
    owned: Option<std::vec::IntoIter<Cand>>,
    shared: Option<(Rc<Vec<Cand>>, usize)>,
}

impl Iterator for CandidateVecIntoIter {
    type Item = Cand;

    fn next(&mut self) -> Option<Cand> {
        if let Some(owned) = &mut self.owned {
            return owned.next();
        }
        let (shared, index) = self.shared.as_mut()?;
        let cand = shared.get(*index).cloned();
        *index += 1;
        cand
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        if let Some(owned) = &self.owned {
            return owned.size_hint();
        }
        let Some((shared, index)) = &self.shared else {
            return (0, Some(0));
        };
        let len = shared.len().saturating_sub(*index);
        (len, Some(len))
    }
}

impl ExactSizeIterator for CandidateVecIntoIter {}

impl IntoIterator for CandidateVec {
    type Item = Cand;
    type IntoIter = CandidateVecIntoIter;

    fn into_iter(self) -> Self::IntoIter {
        match Rc::try_unwrap(self.0) {
            Ok(vec) => CandidateVecIntoIter {
                owned: Some(vec.into_iter()),
                shared: None,
            },
            Err(shared) => CandidateVecIntoIter {
                owned: None,
                shared: Some((shared, 0)),
            },
        }
    }
}

fn qualified_this(site: &SyntaxNode) -> bool {
    let mut site = site.clone();
    while site.kind() == merapi_syntax::SyntaxKind::PAREN_EXPR {
        match site.children().next() {
            Some(inner) => site = inner,
            None => return false,
        }
    }
    <ast::ThisExpr as ast::AstNode>::cast(site).is_some_and(|t| t.qualifier().is_some())
}

impl<'a> IntoIterator for &'a CandidateVec {
    type Item = &'a Cand;
    type IntoIter = std::slice::Iter<'a, Cand>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl Cand {
    pub(crate) fn solves_param(&self, at: usize) -> bool {
        let at = at.min(self.params.len().saturating_sub(1)).min(63);
        self.unsolved_params & 1 << at == 0
    }

    pub(crate) fn translated_params(
        &self,
        types: &crate::types::Types<'_>,
        site: Option<&Type>,
    ) -> Box<[Type]> {
        let mut params: Box<[Type]> = self.params.iter().cloned().collect();
        if self.unsolved_params == 0 {
            return params;
        }
        let model = types.model;
        let Some(info) = self.method.and_then(|m| model.method(m)) else {
            return params;
        };
        for (i, (param, declared)) in params.iter_mut().zip(info.params.iter()).enumerate() {
            if self.solves_param(i) {
                continue;
            }
            let (mut element, mut dims) = (declared, 0);
            while let Type::Array(e) = element {
                (element, dims) = (e, dims + 1);
            }
            while let Type::TypeVar(v) = element
                && let Some(var) = model.type_var_info(*v)
                && matches!(var.owner, merapi_model::TypeVarOwner::Method(_))
                && let Some(bound) = var.bounds().next()
            {
                element = bound;
            }
            let bound = site.map(|site| types.member_type(site, self.owner, element));
            let mut erased = types.erasure(bound.as_ref().unwrap_or(element));
            for _ in 0..dims {
                erased = Type::array(erased);
            }
            *param = erased;
        }
        params
    }

    pub fn is_static(&self) -> bool {
        self.flags.contains(Flags::STATIC)
    }

    pub fn vararg_param(&self, i: usize) -> Type {
        self.vararg_param_ref(i).cloned().unwrap_or(Type::Error)
    }

    pub fn vararg_param_ref(&self, i: usize) -> Option<&Type> {
        vararg_param(&self.params, i)
    }
}

fn vararg_param(params: &[Type], i: usize) -> Option<&Type> {
    if i + 1 < params.len() {
        return params.get(i);
    }
    match params.last() {
        Some(Type::Array(c)) => Some(c),
        last => last,
    }
}

pub enum Selection {
    Found(usize, u8),
    Ambiguous(usize, usize),
    None,
}

#[derive(Clone, PartialEq, Eq)]
enum Pick {
    Found(usize),
    Ambiguous(Vec<usize>),
}

fn sort_scope_order(cands: &[Cand], out: &mut [usize]) {
    out.sort_by_key(|&i| {
        let c = &cands[i];
        let rank = cands.iter().position(|x| x.owner == c.owner).unwrap_or(i);
        let index = c.method.map_or(u32::MAX, |m| m.index);
        (rank, std::cmp::Reverse((index, std::cmp::Reverse(i))))
    });
}

pub(crate) fn scope_order(cands: &[Cand], idx: &[usize]) -> Vec<usize> {
    let mut out = idx.to_vec();
    sort_scope_order(cands, &mut out);
    out
}

pub fn const_of_value(value: &ConstValue, ty: &Type) -> Option<Const> {
    Some(match value {
        ConstValue::Int(v) => match ty {
            Type::Primitive(PrimitiveType::Long) => Const::Long(*v as i64),
            _ => Const::Int(*v),
        },
        ConstValue::Long(v) => Const::Long(*v),
        ConstValue::Float(v) => Const::Float(*v),
        ConstValue::Double(v) => Const::Double(*v),
        ConstValue::String(s) => Const::string(s),
        ConstValue::StringUtf16(units) => Const::String(units.iter().copied().collect()),
    })
}

pub fn outermost_class(model: &merapi_model::Model, class: ClassId) -> ClassId {
    let mut current = class;
    for _ in 0..64 {
        let next = match model.complete(current).map(|i| i.nesting) {
            Ok(merapi_model::Nesting::Member { outer }) => outer,
            Ok(merapi_model::Nesting::Local { enclosing })
            | Ok(merapi_model::Nesting::Anonymous { enclosing }) => enclosing,
            _ => return current,
        };
        current = next;
    }
    current
}

pub fn first_unimplemented(cx: &ClassCx<'_>) -> Option<(String, ClassId)> {
    let model = cx.model;
    if let Some(found) = cx.first_unimplemented_abstract() {
        let (id, s) = found?;
        let m = model.method(id)?;
        let shown: Vec<Type> = m
            .params
            .iter()
            .map(|p| cx.types.member_type(&cx.this_type, s, p))
            .collect();
        return Some((
            format!(
                "{}{}({}){}",
                crate::check::type_params_prefix(&cx.types, &m.type_params),
                m.name,
                unimplemented_params(cx, id, &shown),
                cx.types
                    .hidden(&[cx.types.member_type(&cx.this_type, s, &m.ret)])
            ),
            s,
        ));
    }
    let supers = model.self_and_supertypes(cx.class).ok()?;
    for &s in supers.iter().skip(1) {
        let Ok(info) = model.complete(s) else {
            continue;
        };
        for (index, m) in info.methods.iter().enumerate().rev() {
            if !m.flags.contains(Flags::ABSTRACT)
                || m.flags.contains(Flags::STATIC)
                || crate::check::is_unentered_synthetic(m)
            {
                continue;
            }
            let erased: Vec<Type> = m
                .params
                .iter()
                .map(|p| cx.types.member_erasure(cx.class, s, p))
                .collect();
            let implemented = supers.iter().any(|&c| {
                model.complete(c).is_ok_and(|ci| {
                    ci.methods.iter().any(|o| {
                        o.name == m.name
                            && !o.flags.contains(Flags::ABSTRACT)
                            && !o.flags.contains(Flags::STATIC)
                            && o.params.len() == erased.len()
                            && (o
                                .params
                                .iter()
                                .zip(&erased)
                                .all(|(a, b)| cx.types.member_erasure(cx.class, c, a) == *b)
                                || (c != cx.class
                                    && cx.types.is_subclass(c, s)
                                    && o.params.iter().zip(m.params.iter()).all(|(a, b)| {
                                        cx.types.member_erasure(c, c, a)
                                            == cx.types.member_erasure(c, s, b)
                                    })))
                    })
                })
            });
            if !implemented {
                let shown: Vec<Type> = m
                    .params
                    .iter()
                    .map(|p| cx.types.member_type(&cx.this_type, s, p))
                    .collect();
                let id = MethodId {
                    class: s,
                    index: index as u32,
                };
                let ret = cx.types.member_type(&cx.this_type, s, &m.ret);
                let desc = format!(
                    "{}({}){}",
                    m.name,
                    unimplemented_params(cx, id, &shown),
                    cx.types.hidden(&[ret])
                );
                return Some((desc, s));
            }
        }
    }
    None
}

fn unimplemented_params(cx: &ClassCx<'_>, id: MethodId, shown: &[Type]) -> String {
    if cx.sources.options.ecj.active || !shown.iter().any(|t| matches!(t, Type::Error)) {
        return cx.types.display_list(shown);
    }
    let names = erroneous_param_names(cx, id).unwrap_or_default();
    shown
        .iter()
        .enumerate()
        .map(|(i, t)| match (t, names.get(i).cloned().flatten()) {
            (Type::Error, Some(name)) => name,
            _ => cx.types.display(t),
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn erroneous_param_names(cx: &ClassCx<'_>, id: MethodId) -> Option<Vec<Option<String>>> {
    let info = cx.model.complete(id.class).ok()?;
    let m = info.methods.get(id.index as usize)?;
    let ordinal = info.methods[..id.index as usize]
        .iter()
        .filter(|o| o.name == m.name && o.params.len() == m.params.len())
        .count();
    let decl = cx.sources.class_node(cx.sources.class_index(id.class)?)?;
    let method = decl
        .descendants()
        .filter_map(ast::MethodDecl::cast)
        .filter(|d| d.syntax().ancestors().skip(1).take(2).any(|a| a == decl))
        .filter(|d| {
            d.name()
                .is_some_and(|n| ast::token_name(&n) == m.name.as_str())
                && d.parameters()
                    .is_some_and(|p| p.params().count() == m.params.len())
        })
        .nth(ordinal)?;
    let type_vars: Vec<String> = info
        .type_params
        .iter()
        .chain(m.type_params.iter())
        .filter_map(|v| cx.model.type_var_info(*v))
        .map(|i| i.name.to_string())
        .collect();
    Some(
        method
            .parameters()?
            .params()
            .map(|p| match p.ty() {
                Some(ast::Type::ClassType(ct))
                    if p.dims() == 0
                        && !p.is_varargs()
                        && (cx.sources.options.javac >= 22 || ct.type_arguments().is_none())
                        && !(ct.qualifier().is_none()
                            && ct.name().is_some_and(|n| {
                                type_vars.contains(&ast::token_name(&n).to_string())
                            })) =>
                {
                    ct.name().map(|n| ast::token_name(&n).to_string())
                }
                _ => None,
            })
            .collect(),
    )
}

impl Attr<'_, '_> {
    fn ecj_ambiguous_field(&mut self, name: &str, node: &SyntaxNode) {
        let whole = crate::unused::trimmed_range(node);
        let text = node.text().to_string();
        let (shown, range) = match crate::ecjcast::qualified_name(node) {
            true => (text.chars().filter(|c| !c.is_whitespace()).collect(), whole),
            false => {
                let start = whole.end() - merapi_span::TextSize::of(name);
                let range = merapi_span::TextRange::new(start, whole.end());
                (name.to_string(), range)
            }
        };
        let at = Span::new(self.cx.file, range);
        self.error(crate::ecj_messages::AMBIGUOUS_FIELD, at, &[shown]);
    }

    fn ecj_cast_bounds(&self, bounds: impl Iterator<Item = ClassId>) -> Vec<ClassId> {
        let types = self.types();
        let mut kept: Vec<ClassId> = Vec::new();
        for bound in bounds {
            let related = kept.iter().position(|&prior| {
                types.is_interface(prior)
                    && (types.is_subclass(bound, prior) || types.is_subclass(prior, bound))
            });
            match related {
                Some(i) if types.is_subclass(bound, kept[i]) => kept[i] = bound,
                Some(_) => {}
                None => kept.push(bound),
            }
        }
        kept
    }

    fn site_field(&self, site: &Type, class: ClassId, name: &str) -> (FieldLookup, ClassId) {
        let bounds = match self.upper_intersection(site) {
            Some(_) => self.receiver_components(site),
            None => return (self.lookup_field(class, name, class), class),
        };
        let mut hidden = None;
        let mut best = FieldLookup::NotFound;
        let mut through = class;
        let bounds = bounds.iter().filter_map(Type::class_id);
        let bounds = match site {
            Type::Intersection(_) if self.syms().ecj => self.ecj_cast_bounds(bounds),
            _ => bounds.collect(),
        };
        for bound in bounds {
            let (mut found, inaccessible) = self.lookup_accessible_field(bound, name, bound);
            hidden = hidden.or(inaccessible);
            if let FieldLookup::Found(f) = found
                && let Some(info) = self.model().field(f)
                && info.flags.contains(Flags::PRIVATE)
            {
                hidden = hidden.or(Some(f));
                found = FieldLookup::NotFound;
            }
            best = match (best, found) {
                (FieldLookup::Found(a), FieldLookup::Found(b)) if a.class != b.class => {
                    FieldLookup::Ambiguous(a, b)
                }
                (FieldLookup::Found(a), FieldLookup::Ambiguous(b, _)) => {
                    FieldLookup::Ambiguous(a, b)
                }
                (FieldLookup::NotFound, other) => other,
                (current, _) => current,
            };
            match best {
                FieldLookup::Found(f) if !self.types().is_subclass(class, f.class) => {
                    if !self.syms().ecj {
                        through = f.class;
                    } else if through == class {
                        through = bound;
                    }
                }
                FieldLookup::Ambiguous(..) => break,
                _ => {}
            }
        }
        match (best, hidden) {
            (FieldLookup::NotFound, Some(f)) => (FieldLookup::Found(f), class),
            _ => (best, through),
        }
    }

    fn ambiguous_field(&mut self, a: FieldId, b: FieldId, name: &str, at: Span, node: &SyntaxNode) {
        if self.syms().ecj {
            self.ecj_ambiguous_field(name, node);
            return;
        }
        let first = self.types().class_symbol(a.class);
        let second = self.types().class_symbol(b.class);
        let var = format!("variable {name}");
        self.error(
            messages::REF_AMBIGUOUS,
            at,
            &[name.to_string(), var.clone(), first, var, second],
        );
    }

    pub fn lookup_field(&self, class: ClassId, name: &str, site: ClassId) -> FieldLookup {
        self.lookup_field_sym(class, Symbol::intern(name), site)
    }

    fn lookup_field_sym(&self, class: ClassId, name: Symbol, site: ClassId) -> FieldLookup {
        match self.lookup_accessible_field_sym(class, name, site) {
            (FieldLookup::NotFound, inaccessible) => {
                inaccessible.map_or(FieldLookup::NotFound, FieldLookup::Found)
            }
            (found, _) => found,
        }
    }

    pub fn lookup_accessible_field(
        &self,
        class: ClassId,
        name: &str,
        site: ClassId,
    ) -> (FieldLookup, Option<FieldId>) {
        self.lookup_accessible_field_sym(class, Symbol::intern(name), site)
    }

    fn lookup_accessible_field_sym(
        &self,
        class: ClassId,
        name: Symbol,
        site: ClassId,
    ) -> (FieldLookup, Option<FieldId>) {
        let mut inaccessible = None;
        let found = self.lookup_field_in(class, name, site, 0, &mut inaccessible);
        (found, inaccessible)
    }

    fn lookup_field_in(
        &self,
        class: ClassId,
        name: Symbol,
        site: ClassId,
        depth: u32,
        inaccessible: &mut Option<FieldId>,
    ) -> FieldLookup {
        let model = self.model();
        let Ok(info) = model.complete(class) else {
            return FieldLookup::NotFound;
        };
        if depth > 256 {
            return FieldLookup::NotFound;
        }
        if let Some(index) = info
            .fields
            .iter()
            .position(|f| f.name == name && !f.flags.contains(Flags::SYNTHETIC) && !f.unresolved)
        {
            let f = FieldId {
                class,
                index: index as u32,
            };
            if self.accessible(class, info.fields[index].flags, site) {
                return FieldLookup::Found(f);
            }
            inaccessible.get_or_insert(f);
            return FieldLookup::NotFound;
        }
        let mut best = FieldLookup::NotFound;
        if let Some(sup) = info.superclass_id() {
            best = self.lookup_field_in(sup, name, site, depth + 1, inaccessible);
        }
        for iface in info.interfaces.iter().filter_map(|t| t.class_id()) {
            if matches!(best, FieldLookup::Ambiguous(..)) {
                break;
            }
            let found = self.lookup_field_in(iface, name, site, depth + 1, inaccessible);
            best = match (best, found) {
                (FieldLookup::Found(a), FieldLookup::Found(b)) if a.class != b.class => {
                    FieldLookup::Ambiguous(a, b)
                }
                (FieldLookup::Found(a), FieldLookup::Ambiguous(b, _)) => {
                    FieldLookup::Ambiguous(a, b)
                }
                (FieldLookup::NotFound, other) => other,
                (current, _) => current,
            };
        }
        best
    }

    pub(crate) fn outside_header(&self, owner: ClassId) -> bool {
        self.scope.header && outermost_class(self.model(), owner) == self.cx.class
    }

    pub fn accessible(&self, owner: ClassId, flags: Flags, site: ClassId) -> bool {
        let model = self.model();
        let me = self.cx.class;
        if flags.contains(Flags::PRIVATE) {
            return owner == site
                && !self.outside_header(owner)
                && (owner == me || outermost_class(model, owner) == outermost_class(model, me));
        }
        let package_private = !flags.intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0));
        if package_private && !self.package_inherited(owner, site) {
            return false;
        }
        if flags.contains(Flags::PUBLIC) || owner == me {
            return true;
        }
        let same_package = model.class_package(owner) == model.class_package(me);
        if same_package {
            return true;
        }
        if !flags.contains(Flags::PROTECTED) {
            return false;
        }
        if self.select_super && !flags.contains(Flags::STATIC) {
            return true;
        }
        let interface = |c: ClassId| model.complete(c).is_ok_and(|i| i.is_interface());
        std::iter::once(me)
            .chain(self.cx.outers.iter().map(|l| l.class))
            .any(|c| {
                self.types().is_subclass(c, owner)
                    && !interface(c)
                    && (flags.contains(Flags::STATIC) || self.types().is_subclass(site, c))
            })
    }

    pub(crate) fn unambiguous_member_type(
        &mut self,
        owner: ClassId,
        name: &str,
        at: impl FnOnce(&Self) -> (String, Span),
    ) -> Result<Option<ClassId>, ()> {
        match self.cx.scope.checked_member_type(owner, name) {
            MemberType::NotFound => Ok(None),
            MemberType::Found(c) => Ok(Some(c)),
            MemberType::Ambiguous(a, b) => {
                if !self.constant_only {
                    let (shown, at) = at(self);
                    let (key, args) = self.cx.sources.type_ambiguity(self.model(), &shown, a, b);
                    self.error(key, at, &args);
                }
                Err(())
            }
        }
    }

    pub(crate) fn selected_member_type(
        &mut self,
        owner: ClassId,
        site: &SyntaxNode,
        tok: &SyntaxToken,
        at: Span,
    ) -> Result<Option<ClassId>, ()> {
        let name = ast::token_name(tok);
        self.unambiguous_member_type(owner, &name, |cx| {
            if !cx.cx.sources.options.ecj.active {
                return (name.to_string(), at);
            }
            let start = crate::unused::trimmed_range(site).start();
            let range = merapi_span::TextRange::new(start, tok.text_range().end());
            let site: String = site
                .text()
                .to_string()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            (format!("{site}.{name}"), Span::new(cx.cx.file, range))
        })
    }

    fn member_type_access_error(&mut self, m: ClassId, owner: ClassId, flags: Flags, at: Span) {
        if !self.constant_only {
            let shown = [
                self.types().class_display(m),
                self.types().class_symbol(owner),
            ];
            self.error(Self::access_error_key(flags), at, &shown);
        }
    }

    pub(crate) fn check_synthetic_type(&mut self, t: &Type, at: Option<Span>) -> bool {
        match t {
            Type::Array(e) => self.check_synthetic_type(e, at),
            Type::Intersection(i) => {
                let mut found = false;
                for c in i.explicit_components() {
                    found |= self.check_synthetic_type(c, at);
                }
                found
            }
            _ => self.check_accessible_type(t, at, false),
        }
    }

    pub(crate) fn check_accessible_type(
        &mut self,
        t: &Type,
        at: Option<Span>,
        args_first: bool,
    ) -> bool {
        match t {
            Type::Array(e) => self.check_accessible_type(e, at, args_first),
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                    self.check_accessible_type(b, at, args_first)
                }
                merapi_model::Wildcard::Unbounded => false,
            },
            Type::Class(c) => {
                let mut found = false;
                if args_first {
                    for a in c.args.iter() {
                        found |= self.check_accessible_type(a, at, args_first);
                    }
                }
                if !c.union && !self.site_class_accessible(c.class) {
                    found = true;
                    self.type_access_error(c.class, at);
                }
                if !args_first {
                    for a in c.args.iter() {
                        found |= self.check_accessible_type(a, at, args_first);
                    }
                }
                found
            }
            _ => false,
        }
    }

    pub(crate) fn ecj_kosher_descriptor(
        &mut self,
        target: &Type,
        desc: &merapi_types::MethodType,
        at: Span,
    ) {
        let mut seen = rustc_hash::FxHashSet::default();
        let mut types = vec![desc.ret.clone()];
        types.extend(desc.params.iter().cloned());
        types.extend(desc.throws.iter().cloned());
        types.push(target.clone());
        for t in &types {
            self.ecj_descriptor_visibility(t, at, &mut seen);
        }
    }

    fn ecj_descriptor_visibility(
        &mut self,
        t: &Type,
        at: Span,
        seen: &mut rustc_hash::FxHashSet<Type>,
    ) {
        if !seen.insert(t.clone()) {
            return;
        }
        match t {
            Type::Array(e) => self.ecj_descriptor_visibility(e, at, seen),
            Type::Wildcard(w) => match &**w {
                merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                    self.ecj_descriptor_visibility(b, at, seen)
                }
                merapi_model::Wildcard::Unbounded => {}
            },
            Type::Class(c) => {
                if !self.site_class_accessible(c.class) {
                    let shown = crate::unused::Short(self.model()).short_type(t);
                    self.error(messages::ECJ_DESCRIPTOR_NOT_VISIBLE, at, &[shown]);
                }
                if let Some(o) = &c.outer {
                    self.ecj_descriptor_visibility(o, at, seen);
                }
                for a in c.args.iter() {
                    self.ecj_descriptor_visibility(a, at, seen);
                }
            }
            Type::Intersection(i) => {
                for component in i.components.iter() {
                    self.ecj_descriptor_visibility(component, at, seen);
                }
            }
            _ => {}
        }
    }

    fn type_access_error(&mut self, class: ClassId, at: Option<Span>) {
        if self.constant_only {
            return;
        }
        let model = self.model();
        let Ok(info) = model.complete(class) else {
            return;
        };
        let shown = self.types().class_display(class);
        let (key, location) = match info.nesting {
            merapi_model::Nesting::Member { outer } => {
                let key = if info.flags.contains(Flags::PUBLIC) {
                    messages::NOT_DEF_ACCESS_CLASS_INTF
                } else {
                    Self::access_error_key(info.flags)
                };
                (key, self.types().class_symbol(outer))
            }
            _ => {
                let package = model
                    .package_name(model.class_package(class))
                    .to_string()
                    .replace('/', ".");
                (messages::NOT_PUBLIC_ACCESS, package)
            }
        };
        let mut d = merapi_diag::Diagnostic::error(key).arg(shown).arg(location);
        match at {
            Some(at) => d = d.at(at),
            None => d.nopos_file = Some(self.cx.file),
        }
        self.diags.push(d);
    }

    pub(crate) fn inaccessible_member_type(
        &self,
        member: ClassId,
        site: ClassId,
    ) -> Option<(ClassId, Flags)> {
        let info = self.model().complete(member).ok()?;
        let merapi_model::Nesting::Member { outer } = info.nesting else {
            return None;
        };
        let flags = info.flags;
        let as_type = Flags(flags.0 | Flags::STATIC.0);
        (!self.accessible(outer, as_type, site)).then_some((outer, flags))
    }

    pub(crate) fn package_inherited(&self, owner: ClassId, site: ClassId) -> bool {
        if site == owner || !self.types().is_subclass(site, owner) {
            return true;
        }
        let model = self.model();
        let package = model.class_package(owner);
        let mut c = site;
        for _ in 0..64 {
            if c == owner {
                return true;
            }
            if model.class_package(c) != package {
                return false;
            }
            match model
                .complete(c)
                .ok()
                .and_then(|i| i.superclass.as_ref().and_then(|t| t.class_id()))
            {
                Some(s) => c = s,
                None => return true,
            }
        }
        true
    }

    pub(crate) fn intersection_site(&self, site: &Type) -> bool {
        self.upper_intersection(site).is_some()
    }

    pub(crate) fn upper_intersection(&self, site: &Type) -> Option<Type> {
        self.types().upper_intersection(site)
    }

    fn read_as_value(&self, at: Span) -> bool {
        let root = self.cx.sources.root(self.cx.scope.file_index);
        let found = root.syntax().covering_element(at.range);
        let inside = |n: &SyntaxNode| {
            let first = n.first_child();
            first.is_some_and(|f| f.text_range().contains_range(at.range))
        };
        let selected = |n: SyntaxNode| {
            matches!(n.kind(), ASSIGN_EXPR | FIELD_ACCESS | METHOD_CALL)
                && n.text_range() != at.range
                && inside(&n)
        };
        let mut outer = found.ancestors().filter(|n| n.text_range() != at.range);
        !outer.find(|n| n.kind() != PAREN_EXPR).is_some_and(selected)
    }

    pub(crate) fn call_receiver_qualifier(&mut self, r: &ast::Expr) -> Resolved {
        let prev = self.ecj_undefined_name;
        self.ecj_undefined_name = match r {
            ast::Expr::NameExpr(n) => n.name().map(|tok| (self.cx.file, tok.text_range().start())),
            _ => None,
        };
        let q = self.qualifier(r, true, false);
        self.ecj_undefined_name = prev;
        q
    }

    pub fn type_var_bound_classes(&self, v: TypeVarId) -> Vec<ClassId> {
        let mut out: Vec<ClassId> = TypeOps::type_var_bounds(self.types(), v)
            .iter()
            .filter_map(|b| self.types().erasure(b).class_id())
            .collect();
        if out.is_empty() {
            out.push(self.syms().object);
        }
        out
    }

    pub(crate) fn non_static_field(&self, class: ClassId) -> MessageKey {
        let info = self.model().complete(class);
        match info.is_ok_and(|i| i.flags.contains(Flags::RECORD)) && !self.syms().ecj {
            true => messages::NON_STATIC_COMPONENT,
            false => messages::NON_STATIC_VAR,
        }
    }

    pub fn access_error_key(flags: Flags) -> MessageKey {
        if flags.contains(Flags::PRIVATE) {
            messages::PRIVATE_ACCESS
        } else if flags.contains(Flags::PROTECTED) {
            messages::PROTECTED_ACCESS
        } else {
            messages::NOT_PUBLIC_ACCESS
        }
    }

    pub fn site_type_accessible(&self, ty: &Type) -> bool {
        let mut current = ty.clone();
        for _ in 0..64 {
            current = match &current {
                Type::Array(element) => (**element).clone(),
                Type::Class(c) => return c.union || self.site_class_accessible(c.class),
                Type::TypeVar(_) | Type::Captured(_) => match self.types().mt {
                    Some(mt) => mt.upper_bound(&current),
                    None => return true,
                },
                _ => return true,
            };
        }
        true
    }

    pub(crate) fn visible_receiver(
        &mut self,
        node: &ast::Expr,
        resolve: impl FnOnce(&mut Self) -> Resolved,
    ) -> Resolved {
        let resolved = resolve(self);
        let Resolved::Value(e) = &resolved else {
            return resolved;
        };
        let Some(shown) = self.ecj_hidden_intersection(&e.ty) else {
            return resolved;
        };
        let at = Span::new(self.cx.file, crate::unused::trimmed_range(node.syntax()));
        self.error(messages::ECJ_TYPE_NOT_VISIBLE, at, &[shown]);
        Resolved::Value(Expr::error(e.pos))
    }

    pub(crate) fn ecj_hidden_intersection(&self, mut ty: &Type) -> Option<String> {
        if !self.syms().ecj {
            return None;
        }
        while let Type::Array(element) = ty {
            ty = element;
        }
        let Type::Intersection(i) = ty else {
            return None;
        };
        i.components
            .iter()
            .filter_map(Type::class_id)
            .any(|c| !self.site_class_accessible(c))
            .then(|| {
                let shown: Vec<String> = i
                    .components
                    .iter()
                    .map(|c| self.ecj_short_type(c))
                    .collect();
                shown.join(" & ")
            })
    }

    pub fn receiver_type_accessible(&self, ty: &Type) -> bool {
        match ty {
            Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_) => true,
            _ => self.site_type_accessible(ty),
        }
    }

    pub fn hidden_cast_receiver(&self, receiver: &crate::ir::Expr) -> bool {
        self.cx.sources.options.ecj.active
            && matches!(receiver.kind, crate::ir::ExprKind::CheckCast(_))
            && receiver.ty.is_parameterized()
            && self.inaccessible_member_class(&receiver.ty).is_some()
    }

    pub fn site_class_accessible(&self, class: ClassId) -> bool {
        let model = self.model();
        let Ok(info) = model.complete(class) else {
            return true;
        };
        let flags = info.flags;
        let same_package = model.class_package(class) == model.class_package(self.cx.class);
        match info.nesting {
            merapi_model::Nesting::TopLevel => {
                flags.contains(Flags::PUBLIC) || same_package || self.class_accessible(class)
            }
            merapi_model::Nesting::Member { outer } => {
                let in_interface = model.complete(outer).is_ok_and(|o| o.is_interface());
                if flags.contains(Flags::PUBLIC) || in_interface {
                    true
                } else if flags.contains(Flags::PRIVATE) {
                    outermost_class(model, class) == outermost_class(model, self.cx.class)
                } else if flags.contains(Flags::PROTECTED) {
                    same_package
                        || std::iter::once(self.cx.class)
                            .chain(self.cx.outers.iter().map(|l| l.class))
                            .any(|c| self.types().is_subclass(c, outer))
                } else {
                    same_package
                }
            }
            merapi_model::Nesting::Local { .. } | merapi_model::Nesting::Anonymous { .. } => true,
        }
    }

    pub fn class_accessible(&self, class: ClassId) -> bool {
        let file = &self.cx.sources.files[self.cx.scope.file_index];
        self.cx
            .sources
            .class_visible(self.model(), class, file.module, file.package)
    }

    pub(crate) fn class_accessible_at_run_time(&self, class: ClassId) -> bool {
        let model = self.model();
        let file = &self.cx.sources.files[self.cx.scope.file_index];
        let package = model.class_package(class);
        if package == model.lookup_package(file.module, file.package.as_str()) {
            return true;
        }
        model.complete(class).is_ok_and(|info| {
            info.flags
                .intersects(Flags(Flags::PUBLIC.0 | Flags::PROTECTED.0))
        }) && package == model.lookup_package(file.module, model.package_name(package).as_str())
    }

    pub fn field_constant(&self, field: FieldId, ty: &Type) -> Option<Const> {
        let model = self.model();
        let info = model.field(field)?;
        if !info.flags.contains(Flags::FINAL) {
            return None;
        }
        if let Some(index) = self.cx.sources.class_index(field.class) {
            return crate::body::source_field_constant(
                model,
                self.cx.sources,
                index,
                field.index as usize,
            );
        }
        info.constant.as_ref().and_then(|c| const_of_value(c, ty))
    }

    fn check_ecj_missing_field_type(
        &mut self,
        missing_type_names: &[Symbol],
        missing_type_problem: bool,
        field_name: Symbol,
        kind: FieldProblemKind,
        name_at: Span,
        whole_at: Span,
    ) {
        if self.cx.sources.options.ecj.active
            && !self.speculative
            && !self.constant_only
            && !crate::find::active()
        {
            if missing_type_problem {
                match kind {
                    FieldProblemKind::UndefinedField => {
                        self.error(
                            messages::CANT_RESOLVE_VAR_NO_LOCATION,
                            name_at,
                            &[field_name.to_string()],
                        );
                    }
                    FieldProblemKind::UnresolvedName => {
                        self.error(messages::UNDEFINED_NAME, name_at, &[field_name.to_string()]);
                    }
                    FieldProblemKind::UnresolvedVariable => {
                        let location = self.location();
                        self.error(
                            messages::CANT_RESOLVE_VAR,
                            name_at,
                            &[field_name.to_string(), location],
                        );
                    }
                }
                return;
            }
            for missing in missing_type_names {
                self.error(
                    messages::CANT_RESOLVE_TYPE,
                    whole_at,
                    &[missing.to_string()],
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn field_expr(
        &mut self,
        site: ClassId,
        field: FieldId,
        receiver: Option<Expr>,
        pos: TextSize,
        at: Span,
        whole_at: Span,
        kind: FieldProblemKind,
        name_at: Span,
        explicit_type: bool,
        receiver_at: Option<Span>,
    ) -> Expr {
        let model = self.model();
        let Some(info) = model.field(field) else {
            return Expr::error(pos);
        };
        let name = info.name;
        let is_static = info.flags.contains(Flags::STATIC);
        let flags = info.flags;
        let descriptor = info.descriptor;
        let declared = info.ty.clone();
        let missing_type_names = info.missing_type_names.clone();
        let missing_type_problem = info.missing_type_problem;
        let mut problem_reported = false;
        if missing_type_problem {
            self.check_ecj_missing_field_type(
                &missing_type_names,
                true,
                name,
                kind,
                name_at,
                whole_at,
            );
            problem_reported = true;
        }
        if self.cx.sources.options.ecj.active
            && !missing_type_problem
            && let Some(r) = &receiver
            && !self.receiver_type_accessible(&r.ty)
        {
            if self.hidden_cast_receiver(r) {
                return Expr::error(pos);
            }
            let shown = self.ecj_site_name(&r.ty, field.class);
            let at = receiver_at.unwrap_or(at);
            self.error(
                messages::NOT_DEF_ACCESS_CLASS_INTF,
                at,
                &[name.to_string(), shown],
            );
            return Expr::error(pos);
        }
        if let Some(r) = &receiver
            && !self.cx.sources.options.ecj.active
            && !flags.contains(Flags::PRIVATE)
            && !missing_type_problem
            && !self.site_type_accessible(&r.ty)
        {
            let owner = self.types().class_symbol(field.class);
            self.error(
                messages::NOT_DEF_ACCESS_CLASS_INTF,
                at,
                &[name.to_string(), owner],
            );
            return Expr::error(pos);
        }
        let ty = if is_static {
            declared.clone()
        } else {
            let site_ty = match &receiver {
                Some(r) => self.site_capture(r.pos, CAPTURE_RECEIVER, &r.ty),
                None if site == self.cx.class => self.cx.this_type.clone(),
                None => Type::class(site),
            };
            let types = self.types();
            let member = types.member_type(&site_ty, field.class, &declared);
            if matches!(member, Type::Wildcard(_)) {
                types.upper_bound(&member)
            } else {
                member
            }
        };
        let is_super = receiver.as_ref().is_some_and(|r| match r.kind {
            ExprKind::This => r.ty != self.cx.this_type,
            ExprKind::OuterThis { class } => r.ty.class_id() != Some(class),
            _ => false,
        });
        let prev = std::mem::replace(&mut self.select_super, is_super);
        let accessible = self.accessible(field.class, flags, site);
        let ok = accessible
            && !(flags.contains(Flags::PRIVATE)
                && receiver
                    .as_ref()
                    .is_some_and(|r| private_hidden_by_site(&r.ty)));
        self.select_super = prev;
        if !ok && !missing_type_problem {
            let declared = self.model().field(field).map(|i| i.ty.clone());
            let hidden_type = match (declared, receiver.as_ref()) {
                (Some(ty), Some(r)) if matches!(r.ty, Type::Class(_)) => {
                    crate::generics::TypeOps::member_type(self.types(), &r.ty, field.class, &ty)
                }
                (ty, _) => ty.unwrap_or(Type::Error),
            };
            let captured_site = accessible
                && !self.cx.sources.options.ecj.active
                && receiver.as_ref().is_some_and(|r| {
                    matches!(r.ty, Type::Captured(_)) && !captured_upper_is_intersection(&r.ty)
                });
            let key = if captured_site
                || receiver
                    .as_ref()
                    .is_some_and(|r| !self.site_type_accessible(&r.ty))
            {
                messages::NOT_DEF_ACCESS_CLASS_INTF
            } else {
                Self::access_error_key(flags)
            };
            if self.cx.sources.options.ecj.active && key != messages::NOT_DEF_ACCESS_CLASS_INTF {
                let shown = match &receiver {
                    Some(r) => self.ecj_owner_display(&r.ty, field.class),
                    None if explicit_type => self.ecj_short_type(&Type::class(field.class)),
                    None => self.ecj_owner_display(&self.cx.this_type.clone(), field.class),
                };
                self.error(
                    messages::ECJ_FIELD_NOT_VISIBLE,
                    name_at,
                    &[shown, name.to_string()],
                );
                return Expr::error(pos);
            }
            let owner = self.types().class_symbol(field.class);
            self.error(key, at, &[name.to_string(), owner]);
            let constant = self.field_constant(field, &hidden_type);
            let mut e = Expr::new(ExprKind::Error, hidden_type, pos);
            e.constant = constant;
            return e;
        }
        if !missing_type_problem {
            let warned = crate::ecj_deprecation::flagged(flags);
            let component = || {
                self.cx.sources.class_index(field.class).is_some()
                    && !flags.contains(merapi_model::Flags::STATIC)
                    && self
                        .model()
                        .complete(field.class)
                        .is_ok_and(|i| i.flags.contains(merapi_model::Flags::RECORD))
            };
            let restriction = self.ecj_restriction(field.class).filter(|_| !component());
            if (warned || restriction.is_some()) && self.syms().ecj {
                let selected = site;
                let site = receiver.as_ref().map(|r| r.ty.clone());
                let shown = match &site {
                    Some(site) => {
                        let viewed = self.types().as_super(site, field.class);
                        let viewed = viewed.unwrap_or_else(|| Type::class(field.class));
                        let captured = self.types().mt.map(|mt| mt.capture(&viewed));
                        self.ecj_captured_type(&captured.unwrap_or(viewed))
                    }
                    None if explicit_type && whole_at.range != name_at.range => {
                        let through = Some(Type::class(selected));
                        let through = through.filter(|_| selected != field.class);
                        let viewed = through.and_then(|t| self.types().as_super(&t, field.class));
                        self.ecj_short_type(&viewed.unwrap_or_else(|| Type::class(field.class)))
                    }
                    None => self.ecj_short_type(&self.ecj_implicit_owner(field.class)),
                };
                let what = crate::ecj_deprecation::DeprecatedUse::Field(name.to_string());
                let signature = (Some(descriptor.as_str()), 0);
                if let Some(restriction) = restriction {
                    self.ecj_restricted(&what, restriction, &shown, name_at.range);
                }
                self.ecj_deprecated(what, flags, field.class, shown, signature, name_at.range);
            } else if warned {
                self.check_deprecated(flags, field.class, name.to_string(), at);
            } else if !self.syms().ecj {
                self.check_preview_api(flags, field.class, name.to_string(), at);
            }
            let (fname, fpublic) = match self.model().field(field) {
                Some(info) => (
                    info.name.to_string(),
                    info.flags.contains(merapi_model::Flags::PUBLIC),
                ),
                None => (String::new(), false),
            };
            let lambda = self.serializable_lambda;
            self.warn_serializable_access(field.class, &fname, fpublic, at, lambda);
        }
        if self.cx.sources.options.ecj.unqualified_field
            && whole_at.range == name_at.range
            && !is_static
        {
            let shown = self.ecj_implicit_owner_name(field.class);
            self.diags.push(
                merapi_diag::Diagnostic::warning(crate::ecj_messages::UNQUALIFIED_FIELD_ACCESS)
                    .arg(shown)
                    .arg(name.as_str())
                    .at(name_at),
            );
        }
        self.cx
            .sources
            .record_use(crate::unused::Used::Field(field), at.file, pos);
        let owner = match receiver.is_some()
            && !is_super
            && field.class != site
            && self.types().is_interface(field.class)
            && hides_field(model, site, field)
        {
            true => field.class,
            false => site,
        };
        let owner_is_interface = self.types().is_interface(owner);
        let member = MemberRef {
            owner,
            name,
            descriptor,
            owner_is_interface,
        };
        if !self.syms().ecj
            && field.class != self.cx.class
            && let Some(class) = self.missing_value_class(&declared)
            && self.read_as_value(whole_at)
        {
            return self.missing_result(class, at);
        }
        let constant = self.field_constant(field, &declared);
        let this_type = self.cx.this_type.clone();
        let named = match &receiver {
            None => !explicit_type,
            Some(r) => matches!(r.kind, ExprKind::This) && r.ty == this_type,
        };
        if is_static {
            self.check_ecj_missing_field_type(
                &missing_type_names,
                missing_type_problem && !problem_reported,
                name,
                kind,
                name_at,
                whole_at,
            );
            let mut e = Expr::new(
                ExprKind::StaticField {
                    field: member,
                    named,
                    simple: receiver.is_none() && !explicit_type,
                },
                ty,
                pos,
            );
            let has_constant = constant.is_some();
            e.constant = constant;
            match receiver {
                Some(r)
                    if !is_super
                        || has_constant
                        || matches!(r.kind, ExprKind::OuterThis { .. }) =>
                {
                    Expr::new(
                        ExprKind::Seq {
                            first: Box::new(r),
                            then: Box::new(e.clone()),
                        },
                        e.ty.clone(),
                        pos,
                    )
                }
                _ => e,
            }
        } else {
            if explicit_type && !missing_type_problem {
                if self.syms().ecj {
                    let owner = self.types().display(&Type::class(field.class));
                    let shown = format!("{owner}.{}", name);
                    let error_at = Span::new(at.file, whole_at.range);
                    self.error(self.non_static_field(field.class), error_at, &[shown]);
                } else {
                    self.error(self.non_static_field(field.class), at, &[name.to_string()]);
                }
                if !self.syms().ecj {
                    return Expr::new(ExprKind::Error, ty, pos);
                }
                return Expr::error(pos);
            }
            let mut blocked = false;
            let qualified = receiver.is_some();
            let receiver = match receiver {
                Some(r) => r,
                None => {
                    if self.is_static && !missing_type_problem {
                        self.error(self.non_static_field(field.class), at, &[name.to_string()]);
                        if !self.syms().ecj {
                            return Expr::new(ExprKind::Error, ty, pos);
                        }
                        return Expr::error(pos);
                    }
                    let early_error = if self.in_prologue {
                        !self.early_lhs && !self.early_read_allowed(field, member, at)
                    } else {
                        self.cx.sources.options.javac >= 28
                            && self
                                .cx
                                .outers
                                .iter()
                                .find(|l| l.early)
                                .is_some_and(|l| l.class == field.class)
                    };
                    if early_error {
                        if !missing_type_problem {
                            self.error(
                                messages::CANT_REF_BEFORE_CTOR_CALLED,
                                at,
                                &[name.to_string()],
                            );
                        }
                        blocked = true;
                    }
                    Expr::new(ExprKind::This, self.cx.this_type.clone(), pos)
                }
            };
            if !blocked {
                self.check_ecj_missing_field_type(
                    &missing_type_names,
                    missing_type_problem && !problem_reported,
                    name,
                    kind,
                    name_at,
                    whole_at,
                );
            }
            if self.cx.sources.options.ecj.active {
                let keys = self.ecj_capture_keys(&ty);
                self.cx
                    .sources
                    .record_ecj_capture(self.cx.scope.file_index, u32::from(pos), &keys);
            }
            let (inline, constant) = if qualified {
                (constant.map(Box::new), None)
            } else {
                (None, constant)
            };
            let start = receiver.start();
            let mut e = Expr::new(
                ExprKind::Field {
                    receiver: Box::new(receiver),
                    field: member,
                    named,
                    inline,
                },
                ty,
                pos,
            );
            e.set_start(start);
            e.constant = constant;
            e
        }
    }

    fn early_read_allowed(&mut self, field: FieldId, member: MemberRef, at: Span) -> bool {
        let options = &self.cx.sources.options;
        if options.javac < 28
            || field.class != self.cx.class
            || self.lambda.is_some()
            || self.early_restricted
        {
            return false;
        }
        let model = self.model();
        let Some(info) = model.field(field) else {
            return false;
        };
        let strict = info.flags.contains(Flags::STRICT);
        let erased = info.ty.erasure(model);
        if !strict && self.cx.field_has_init(field.index as usize) {
            return false;
        }
        let lang = crate::features::Lang::new(
            options.source,
            options.javac,
            options.preview,
            options.force_preview,
        );
        if let Some(d) = lang.check(crate::features::Feature::ValueClasses, at) {
            if d.severity == merapi_diag::Severity::Error {
                self.diags.push(d);
                return true;
            }
            self.warn("preview", d.key, at, &d.args);
        }
        self.cx.uses_preview.set(true);
        let mut reads = self.cx.early_reads.borrow_mut();
        if !reads
            .iter()
            .any(|(o, m, _)| *o == self.early_owner && *m == member)
        {
            reads.push((self.early_owner, member, erased));
        }
        true
    }

    pub fn local_expr(&self, id: LocalId, pos: TextSize) -> Expr {
        let ty = self.locals[id.index()].ty.clone();
        let mut e = Expr::new(ExprKind::Local(id), ty.clone(), pos);
        if self.cx.sources.options.ecj.active {
            let keys = self.ecj_capture_keys(&ty);
            self.cx
                .sources
                .record_ecj_capture(self.cx.scope.file_index, u32::from(pos), &keys);
        }
        e.constant = self.info[id.index()].constant.clone();
        self.cx.sources.record_use(
            crate::unused::Used::Local(self.cx.file, self.locals[id.index()].pos),
            self.cx.file,
            pos,
        );
        e
    }

    fn check_field_init(
        &mut self,
        f: FieldId,
        constant: bool,
        ident: bool,
        tok: &SyntaxToken,
        pos: TextSize,
        at: Span,
    ) {
        let in_ctor = self.in_ctor || self.lambda_in_ctor;
        if self.init_field.is_none() && !(in_ctor && !self.is_static) {
            return;
        }
        let Some(info) = self.model().field(f) else {
            return;
        };
        let is_static = info.flags.contains(Flags::STATIC);
        let enum_static = is_static
            && !constant
            && self
                .model()
                .complete(f.class)
                .is_ok_and(|c| c.flags.contains(Flags::ENUM));
        let ref_at = if self.cx.sources.options.ecj.active {
            Span::new(self.cx.file, tok.text_range())
        } else {
            at
        };
        let warning_only = !ident && !enum_static;
        if let Some(var) = self.init_field
            && f.class == self.cx.class
            && is_static == self.is_static
            && (ident || enum_static || self.cx.sources.options.use_before_decl_warning)
            && !assign_lhs(tok)
        {
            let self_ref = var == Some(f.index);
            let forward = !self_ref && self.cx.field_pos(f.index as usize).is_some_and(|p| p > pos);
            if warning_only {
                if self.cx.sources.options.use_before_decl_warning {
                    let key = if self_ref {
                        messages::WARN_SELF_REF
                    } else if forward {
                        messages::WARN_FORWARD_REF
                    } else {
                        return;
                    };
                    let mut d = merapi_diag::Diagnostic::warning(key).at(at);
                    d.args = vec![ast::token_name(tok).to_string()];
                    self.diags.push(d);
                }
            } else if self_ref {
                self.error(messages::ILLEGAL_SELF_REF, ref_at, &[]);
            } else if forward {
                self.error(messages::ILLEGAL_FORWARD_REF, ref_at, &[]);
            }
        }
        if enum_static
            && (in_ctor && !self.syms().ecj || self.in_ctor)
            && !self.is_static
            && (f.class == self.cx.class || self.types().is_subclass(self.cx.class, f.class))
        {
            if self.cx.sources.options.ecj.active {
                let args = [
                    self.ecj_short_type(&Type::class(f.class)),
                    info.name.to_string(),
                ];
                let at = Span::new(self.cx.file, tok.text_range());
                self.error(messages::ILLEGAL_ENUM_STATIC_REF, at, &args);
            } else {
                self.error(messages::ILLEGAL_ENUM_STATIC_REF, at, &[]);
            }
        }
    }

    fn simple_field_problem_kind(&self, node: &SyntaxNode) -> FieldProblemKind {
        match node.parent().map(|p| p.kind()) {
            Some(k)
                if k == merapi_syntax::SyntaxKind::METHOD_CALL
                    || k == merapi_syntax::SyntaxKind::METHOD_REF =>
            {
                FieldProblemKind::UnresolvedName
            }
            _ => FieldProblemKind::UnresolvedVariable,
        }
    }

    pub fn resolve_simple(
        &mut self,
        tok: &SyntaxToken,
        node: &SyntaxNode,
        allow_type: bool,
        allow_pkg: bool,
    ) -> Resolved {
        let name = ast::token_name(tok);
        let pos = tok.text_range().start();
        let sym = Symbol::intern(&name);
        if let Some(id) = self.lookup_local(sym) {
            return Resolved::Value(self.local_expr(id, pos));
        }
        if let Some(at) = self.untyped_var(sym) {
            self.error(messages::CANT_INFER_SELF_REF, at, &[name.to_string()]);
            return Resolved::Error;
        }
        let at = self.span_at(pos, node);
        let kind = self.simple_field_problem_kind(node);
        let model = self.model();
        let mut inaccessible: Option<(ClassId, FieldId)> = None;
        let mut lookup = if self.class_header {
            FieldLookup::NotFound
        } else {
            self.lookup_field_sym(self.cx.class, sym, self.cx.class)
        };
        let mut field_ambiguity: Option<(FieldId, FieldId)> = None;
        if let FieldLookup::Ambiguous(a, b) = lookup {
            self.ambiguous_field(a, b, &name, at, node);
            if self.syms().ecj {
                return Resolved::Error;
            }
            lookup = FieldLookup::Found(a);
        }
        if let FieldLookup::Found(f) = lookup {
            let inherited_private = f.class != self.cx.class
                && model
                    .field(f)
                    .is_some_and(|i| i.flags.contains(Flags::PRIVATE));
            let visible = model
                .field(f)
                .is_some_and(|i| self.accessible(f.class, i.flags, self.cx.class));
            if !inherited_private && visible {
                let problem = model.field(f).is_some_and(|i| i.missing_type_problem);
                let ecj_early = self.cx.sources.options.ecj.active
                    && model.field(f).is_some_and(|i| {
                        i.missing_type_problem
                            || !i.missing_type_names.is_empty()
                            || crate::enter::missing_class(model, &i.ty).is_some()
                    });
                if ecj_early {
                    self.check_field_init(f, false, true, tok, pos, at);
                }
                let e = self.field_expr(self.cx.class, f, None, pos, at, at, kind, at, false, None);
                if !problem && !ecj_early {
                    self.check_field_init(f, e.constant.is_some(), true, tok, pos, at);
                }
                return Resolved::Value(e);
            }
            inaccessible = Some((self.cx.class, f));
        }
        if let Some(r) = self.outer_var(
            &name,
            pos,
            at,
            kind,
            &mut inaccessible,
            &mut field_ambiguity,
        ) {
            return r;
        }
        if let Some((a, b)) = field_ambiguity {
            self.ambiguous_field(a, b, &name, at, node);
            return Resolved::Error;
        }
        let scope = self.cx.sources.scope(model, self.cx.scope.file_index);
        let singles = scope
            .static_single
            .iter()
            .filter(|(_, n)| *n == sym)
            .map(|(c, _)| (*c, false));
        let statics: Vec<(ClassId, bool)> = singles
            .chain(scope.static_on_demand.iter().map(|c| (*c, true)))
            .collect();
        let file = &self.cx.sources.files[self.cx.scope.file_index];
        let importing = model.lookup_package(file.module, file.package.as_str());
        let mut star: Option<(ClassId, FieldId)> = None;
        let mut single: Option<(ClassId, FieldId)> = None;
        let mut ambiguous: Option<FieldId> = None;
        for (c, on_demand) in statics {
            if on_demand && let Some((sc, sf)) = single {
                let mut e = self.field_expr(sc, sf, None, pos, at, at, kind, at, true, None);
                mark_simple(&mut e);
                return Resolved::Value(e);
            }
            let found = self.lookup_field_sym(c, sym, c);
            if let FieldLookup::Ambiguous(a, b) = found
                && !self.syms().ecj
                && (on_demand
                    || self
                        .cx
                        .sources
                        .static_import_valid(model, self.cx.scope.file_index, c, sym))
                && let (Some(ia), Some(ib)) = (model.field(a), model.field(b))
                && ia.flags.contains(Flags::STATIC)
                && ib.flags.contains(Flags::STATIC)
                && (!on_demand
                    || ia.flags.contains(Flags::PUBLIC)
                    || !ia.flags.contains(Flags::PRIVATE)
                        && model.class_package(a.class) == importing)
                && (!on_demand
                    || ib.flags.contains(Flags::PUBLIC)
                    || !ib.flags.contains(Flags::PRIVATE)
                        && model.class_package(b.class) == importing)
            {
                self.ambiguous_field(a, b, &name, at, node);
                return Resolved::Error;
            }
            if let FieldLookup::Found(f) = found
                && let Some(info) = model.field(f)
                && info.flags.contains(Flags::STATIC)
                && (!on_demand
                    || info.flags.contains(Flags::PUBLIC)
                    || !info.flags.contains(Flags::PRIVATE)
                        && model.class_package(f.class) == importing)
            {
                if !on_demand {
                    if !self
                        .cx
                        .sources
                        .static_import_valid(model, self.cx.scope.file_index, c, sym)
                    {
                        continue;
                    }
                    match single {
                        Some((_, prev)) if prev != f => {
                            let var = format!("variable {name}");
                            let first = self.types().class_symbol(prev.class);
                            let second = self.types().class_symbol(f.class);
                            self.error(
                                messages::REF_AMBIGUOUS,
                                at,
                                &[name.to_string(), var.clone(), first, var, second],
                            );
                            return Resolved::Error;
                        }
                        Some(_) => {}
                        None => {
                            self.cx
                                .sources
                                .record_static_import(self.cx.scope.file_index, c, sym);
                            single = Some((c, f));
                        }
                    }
                    continue;
                }
                match star {
                    Some((_, prev)) if prev != f && ambiguous.is_none() => {
                        let var = format!("variable {name}");
                        let first = self.types().class_symbol(f.class);
                        let second = self.types().class_symbol(prev.class);
                        self.error(
                            messages::REF_AMBIGUOUS,
                            at,
                            &[name.to_string(), var.clone(), first, var, second],
                        );
                        ambiguous = Some(f);
                    }
                    Some(_) => {}
                    None => star = Some((c, f)),
                }
            }
        }
        if let Some((c, f)) = single {
            let mut e = self.field_expr(c, f, None, pos, at, at, kind, at, true, None);
            mark_simple(&mut e);
            return Resolved::Value(e);
        }
        if let Some((c, f)) = star {
            self.cx
                .sources
                .record_static_import(self.cx.scope.file_index, c, Symbol::intern("*"));
            let mut e = self.field_expr(c, f, None, pos, at, at, kind, at, true, None);
            mark_simple(&mut e);
            return Resolved::Value(e);
        }
        if !(allow_type || allow_pkg)
            && let Some((site, f)) = inaccessible
        {
            let e = self.field_expr(site, f, None, pos, at, at, kind, at, false, None);
            return Resolved::Value(e);
        }
        if allow_type {
            match self.scope.lookup_type(&name, node) {
                Lookup::Found(_)
                    if name == "var"
                        && !self.syms().ecj
                        && self.cx.sources.options.source >= 10 =>
                {
                    self.error(
                        messages::ILLEGAL_REF_TO_RESTRICTED_TYPE,
                        at,
                        &[name.to_string()],
                    );
                    return Resolved::Error;
                }
                Lookup::Found(c)
                    if !self.cx.sources.options.ecj.active
                        && !self.constant_only
                        && crate::enter::is_bad_class_file(model, c) =>
                {
                    let single = self
                        .cx
                        .sources
                        .scope(model, self.cx.scope.file_index)
                        .single
                        .get(&sym)
                        == Some(&c);
                    let d = if single {
                        crate::enter::bad_class_file(model, c, at)
                    } else {
                        crate::enter::bad_scope_class_file(
                            model,
                            c,
                            at,
                            messages::CANT_RESOLVE_VAR,
                            self.location(),
                        )
                    };
                    self.diags.extend(d);
                    return Resolved::Error;
                }
                Lookup::Found(c)
                    if !self.cx.sources.options.ecj.active
                        && crate::enter::TypeScope::static_type_error(c) =>
                {
                    let shown = self.cx.sources.canonical_name(model, c);
                    self.error(messages::NON_STATIC_CLASS, at, &[shown]);
                    return Resolved::Error;
                }
                Lookup::Found(c) => return Resolved::Type(c),
                Lookup::Ambiguous(a, b) => {
                    let (key, args) = self.cx.sources.type_ambiguity(model, &name, a, b);
                    self.error(key, at, &args);
                    return Resolved::Error;
                }
                Lookup::TypeVar(_, true) => {
                    self.error(messages::NON_STATIC_TYPE_VAR, at, &[name.to_string()]);
                    return Resolved::Error;
                }
                Lookup::TypeVar(v, false) => return Resolved::TypeVar(v),
                Lookup::Erroneous => {
                    if !self.constant_only {
                        self.diags.extend(self.cx.scope.rejected_import(&name, at));
                    }
                    return Resolved::Error;
                }
                _ => {}
            }
        }
        if allow_pkg {
            return Resolved::Package(name.into_owned());
        }
        if let Some((site, f)) = inaccessible {
            let e = self.field_expr(site, f, None, pos, at, at, kind, at, false, None);
            return Resolved::Value(e);
        }
        if (self.ecj_mref_lhs || self.ecj_undefined_name == Some((self.cx.file, pos)))
            && self.cx.sources.options.ecj.active
        {
            self.error(messages::UNDEFINED_NAME, at, &[name.to_string()]);
            return Resolved::Error;
        }
        let location = self.location();
        if self.no_var_location {
            self.error(
                messages::CANT_RESOLVE_VAR_NO_LOCATION,
                at,
                &[name.to_string()],
            );
        } else {
            self.error(
                messages::CANT_RESOLVE_VAR,
                at,
                &[name.to_string(), location],
            );
        }
        Resolved::Error
    }

    pub fn resolve_select(
        &mut self,
        site: Resolved,
        tok: &SyntaxToken,
        node: &SyntaxNode,
        site_node: &SyntaxNode,
        allow_type: bool,
        allow_pkg: bool,
    ) -> Resolved {
        let name = ast::token_name(tok);
        let pos = crate::attr::pref(node);
        let at = self.span_at(pos, node);
        let model = self.model();
        match site {
            Resolved::Error => Resolved::Error,
            Resolved::Package(p) => {
                let internal = format!("{}/{}", p.replace('.', "/"), name);
                let file_index = self.cx.scope.file_index;
                let module = self.cx.sources.files[file_index].module;
                let found = self.cx.sources.find(model, file_index, &internal);
                if found.is_none()
                    && model.has_bad_source_name(&internal)
                    && let Some(d) = crate::enter::bad_class_file(
                        model,
                        model.enter_class(module, &internal),
                        at,
                    )
                {
                    if !self.constant_only {
                        self.diags.push(d);
                    }
                    return Resolved::Error;
                }
                let flat = found.filter(|&c| {
                    name.contains('$')
                        && match self.cx.sources.class_index(c) {
                            Some(i) => self.cx.sources.classes()[i].kind != crate::NestKind::Top,
                            None => model.complete(c).is_ok_and(|i| {
                                !matches!(i.nesting, merapi_model::Nesting::TopLevel)
                            }),
                        }
                });
                if let Some(c) = flat
                    && self.cx.sources.options.ecj.active
                    && !self.cx.sources.class_index(c).is_some_and(|i| {
                        matches!(
                            self.cx.sources.classes()[i].kind,
                            crate::NestKind::Local | crate::NestKind::Anonymous
                        )
                    })
                {
                    if !self.constant_only {
                        self.diags.push(
                            merapi_diag::Diagnostic::error(messages::ECJ_INTERNAL_TYPE_NAME)
                                .arg(format!("{p}.{name}"))
                                .at(Span::new(self.cx.file, crate::unused::trimmed_range(node))),
                        );
                    }
                    return Resolved::Error;
                }
                if let Some(c) = flat
                    && !self.cx.sources.options.ecj.active
                    && let Some(d) = self.cx.scope.flat_name_access_error(c, at)
                {
                    if !self.constant_only {
                        self.diags.push(d);
                    }
                    return Resolved::Error;
                }
                if let Some(c) = found.filter(|_| flat.is_none()) {
                    if !self.class_accessible(c) {
                        let shown = if self.syms().raw || self.syms().ecj {
                            format!("{p}.{name}")
                        } else {
                            name.to_string()
                        };
                        let at = if self.syms().ecj {
                            Span::new(self.cx.file, crate::unused::trimmed_range(node))
                        } else {
                            at
                        };
                        self.error(messages::CLASS_NOT_PUBLIC, at, &[shown, p]);
                        return Resolved::Error;
                    }
                    if !self.cx.sources.options.ecj.active
                        && !self.constant_only
                        && crate::enter::is_bad_class_file(model, c)
                    {
                        if let Some(d) = crate::enter::bad_class_file(model, c, at) {
                            self.diags.push(d);
                        }
                        return Resolved::Error;
                    }
                    return Resolved::Type(c);
                }
                if allow_pkg {
                    return Resolved::Package(format!("{p}.{name}"));
                }
                let package = p.replace('.', "/");
                let pid = model.lookup_package(module, &package);
                let has_sources = self
                    .cx
                    .sources
                    .files
                    .iter()
                    .any(|f| f.package.as_str() == package && f.module == module);
                let ecj_site = self.cx.sources.options.ecj.active.then(|| {
                    let mut outer = node.clone();
                    let mut west = None;
                    let mut east = None;
                    loop {
                        let Some(parent) = outer.parent() else {
                            break;
                        };
                        match parent.kind() {
                            merapi_syntax::SyntaxKind::FIELD_ACCESS => {
                                if parent.parent().is_some_and(|g| {
                                    g.kind() == merapi_syntax::SyntaxKind::METHOD_CALL
                                }) {
                                    break;
                                }
                                outer = parent;
                            }
                            merapi_syntax::SyntaxKind::PAREN_EXPR => {
                                let mut run = parent;
                                while let Some(grand) = run
                                    .parent()
                                    .filter(|g| g.kind() == merapi_syntax::SyntaxKind::PAREN_EXPR)
                                {
                                    run = grand;
                                }
                                west = Some(run.text_range().start());
                                east = Some(run.text_range().end());
                                break;
                            }
                            _ => break,
                        }
                    }
                    let toks: Vec<_> = outer
                        .descendants_with_tokens()
                        .filter_map(|e| e.into_token())
                        .filter(|t| t.kind() == merapi_syntax::SyntaxKind::IDENT)
                        .collect();
                    crate::modules::PackageSite {
                        kind: crate::modules::PackageSiteKind::NameRef,
                        full: toks
                            .iter()
                            .map(|t| ast::token_name(t).to_string())
                            .collect::<Vec<_>>()
                            .join("."),
                        ranges: toks.iter().map(|t| t.text_range()).collect(),
                        file: self.cx.file,
                        west,
                        east,
                    }
                });
                if let Some(d) = crate::modules::invisible_package(
                    model,
                    module,
                    &package,
                    self.span_at(crate::attr::pref(site_node), site_node),
                    !self.constant_only,
                    ecj_site.clone(),
                ) {
                    if !self.constant_only {
                        self.diags.push(d);
                    }
                } else if self.ecj_mref_lhs
                    && self.cx.sources.options.ecj.active
                    && let Some(site) = &ecj_site
                    && self.ecj_mref_qualified_error(module, site)
                {
                    return Resolved::Error;
                } else if !self.syms().ecj && {
                    let flat = format!("{}${name}", p.replace('.', "/"));
                    let entered =
                        model.class_entered(module, &flat) && !model.class_available(module, &flat);
                    if entered {
                        true
                    } else {
                        self.cx.sources.complete_deferred_imports(model);
                        model.class_entered(module, &flat) && !model.class_available(module, &flat)
                    }
                } {
                    let flat = format!("{}${name}", p.replace('.', "/"));
                    let file_name = flat.replace('/', ".");
                    let shown = file_name.replace('$', ".");
                    let detail = format!("(compiler.misc.class.file.not.found: {file_name})");
                    let simple = shown.rsplit('.').next().unwrap_or(&shown).to_string();
                    let d = merapi_diag::Diagnostic::error(messages::CANT_ACCESS_MISSING_OUTER)
                        .arg(simple)
                        .arg("")
                        .arg(format!("class file for {file_name} not found"))
                        .arg(shown)
                        .arg(detail)
                        .arg(flat.clone())
                        .arg(flat)
                        .at(at);
                    self.diags.push(d);
                } else if !model.package_exists(pid)
                    && !has_sources
                    && !self.cx.sources.encloses_package(&package)
                {
                    self.error(messages::PACKAGE_DOES_NOT_EXIST, at, &[p]);
                } else {
                    self.error(
                        messages::CANT_RESOLVE_TYPE,
                        at,
                        &[name.to_string(), format!("package {p}")],
                    );
                }
                Resolved::Error
            }
            Resolved::Type(c) => {
                self.start_missing_lookup(c, Some(name.as_ref()), at, None);
                self.ecj_missing_field(c, &name, node);
                let mut lookup = self.lookup_field(c, &name, c);
                if let FieldLookup::Ambiguous(a, b) = lookup {
                    self.ambiguous_field(a, b, &name, at, node);
                    if self.syms().ecj {
                        return Resolved::Error;
                    }
                    lookup = FieldLookup::Found(a);
                }
                if let FieldLookup::Found(f) = lookup {
                    let accessible = model
                        .field(f)
                        .is_some_and(|i| self.accessible(f.class, i.flags, c));
                    let member = if !accessible && allow_type {
                        let Ok(m) = self.selected_member_type(c, site_node, tok, at) else {
                            return Resolved::Error;
                        };
                        m
                    } else {
                        None
                    };
                    if let Some(m) = member {
                        match self.inaccessible_member_type(m, c) {
                            None => return Resolved::Type(m),
                            Some((owner, flags)) if !self.cx.sources.options.ecj.active => {
                                self.member_type_access_error(m, owner, flags, at);
                                return Resolved::Error;
                            }
                            Some(_) => {}
                        }
                    }
                    if self.cx.sources.options.ecj.active
                        && accessible
                        && model
                            .field(f)
                            .is_some_and(|i| i.flags.contains(Flags::STATIC))
                    {
                        let name_at = Span::new(self.cx.file, tok.text_range());
                        let site = self.types().this_type(c);
                        self.ecj_static_field(f.class, &site, true, &name, name_at);
                    }
                    let whole_at = crate::enter::span(
                        self.cx.file,
                        site_node.text_range().start(),
                        tok.text_range().end(),
                    );
                    let field_name_at = Span::new(self.cx.file, tok.text_range());
                    let problem = model.field(f).is_some_and(|i| i.missing_type_problem);
                    let e = self.field_expr(
                        c,
                        f,
                        None,
                        pos,
                        at,
                        whole_at,
                        FieldProblemKind::UndefinedField,
                        field_name_at,
                        true,
                        None,
                    );
                    if !problem {
                        self.check_field_init(f, e.constant.is_some(), false, tok, pos, at);
                    }
                    return Resolved::Value(e);
                }
                let member = if allow_type {
                    let Ok(m) = self.selected_member_type(c, site_node, tok, at) else {
                        return Resolved::Error;
                    };
                    m
                } else {
                    None
                };
                if let Some(m) = member {
                    if !self.cx.sources.options.ecj.active
                        && !self.constant_only
                        && crate::enter::is_bad_class_file(model, m)
                    {
                        if let Some(d) = crate::enter::bad_member_class_file(
                            model,
                            m,
                            at,
                            messages::CANT_RESOLVE_VAR,
                            |outer| self.types().location(outer),
                        ) {
                            self.diags.push(d);
                        }
                        return Resolved::Error;
                    }
                    if let Some((owner, flags)) = self.inaccessible_member_type(m, c) {
                        if !self.cx.sources.options.ecj.active {
                            self.member_type_access_error(m, owner, flags, at);
                        } else if !self.constant_only {
                            let start = crate::unused::trimmed_range(site_node).start();
                            let range = merapi_span::TextRange::new(start, tok.text_range().end());
                            let site_text: String = site_node
                                .text()
                                .to_string()
                                .chars()
                                .filter(|c| !c.is_whitespace())
                                .collect();
                            let shown = format!("{site_text}.{name}");
                            let at = Span::new(self.cx.file, range);
                            self.error(messages::ECJ_TYPE_NOT_VISIBLE, at, &[shown]);
                        }
                        return Resolved::Error;
                    }
                    self.cx.sources.record_use(
                        crate::unused::Used::Class(m),
                        self.cx.file,
                        tok.text_range().start(),
                    );
                    return Resolved::Type(m);
                }
                if crate::enter::is_bad_class_file(model, c) {
                    if let Some(d) = crate::enter::bad_class_file(model, c, at) {
                        self.diags.push(d);
                    }
                    return Resolved::Error;
                }
                if this_or_super(site_node) && !self.cx.sources.options.ecj.active {
                    self.error(
                        messages::CANT_RESOLVE_VAR_NO_LOCATION,
                        at,
                        &[name.to_string()],
                    );
                    return Resolved::Error;
                }
                if self.cx.sources.options.ecj.active {
                    let name_at = Span::new(self.cx.file, tok.text_range());
                    self.error(
                        messages::CANT_RESOLVE_VAR_NO_LOCATION,
                        name_at,
                        &[name.to_string()],
                    );
                    return Resolved::Error;
                }
                let location = self.types().location(c);
                self.error(
                    messages::CANT_RESOLVE_VAR,
                    at,
                    &[name.to_string(), location],
                );
                Resolved::Error
            }
            Resolved::TypeVar(v) => {
                let bounds = self.type_var_bound_classes(v);
                if let Some(&c) = bounds
                    .iter()
                    .find(|&&c| crate::enter::is_bad_class_file(model, c))
                {
                    if let Some(d) = crate::enter::bad_class_file(model, c, at) {
                        self.diags.push(d);
                    }
                    return Resolved::Error;
                }
                for &c in &bounds {
                    let lookup = self.lookup_field(c, &name, c);
                    if let FieldLookup::Ambiguous(a, b) = lookup {
                        self.ambiguous_field(a, b, &name, at, node);
                        return Resolved::Error;
                    }
                    if let FieldLookup::Found(f) = lookup {
                        if model
                            .field(f)
                            .is_some_and(|i| i.flags.contains(Flags::PRIVATE))
                        {
                            let owner = self.types().class_symbol(f.class);
                            self.error(messages::PRIVATE_ACCESS, at, &[name.to_string(), owner]);
                            return Resolved::Error;
                        }
                        let whole_at = crate::enter::span(
                            self.cx.file,
                            site_node.text_range().start(),
                            tok.text_range().end(),
                        );
                        let field_name_at = Span::new(self.cx.file, tok.text_range());
                        return Resolved::Value(self.field_expr(
                            c,
                            f,
                            None,
                            pos,
                            at,
                            whole_at,
                            FieldProblemKind::UndefinedField,
                            field_name_at,
                            true,
                            None,
                        ));
                    }
                }
                if allow_type {
                    for &c in &bounds {
                        match self.selected_member_type(c, site_node, tok, at) {
                            Ok(Some(m)) => return Resolved::Type(m),
                            Ok(None) => {}
                            Err(()) => return Resolved::Error,
                        }
                    }
                }
                if self.cx.sources.options.ecj.active {
                    let name_at = Span::new(self.cx.file, tok.text_range());
                    self.error(
                        messages::CANT_RESOLVE_VAR_NO_LOCATION,
                        name_at,
                        &[name.to_string()],
                    );
                    return Resolved::Error;
                }
                let location = match self.upper_intersection(&Type::TypeVar(v)) {
                    Some(t) => format!("bound of type variable {}", self.types().display(&t)),
                    None => self.types().location(bounds[0]),
                };
                self.error(
                    messages::CANT_RESOLVE_VAR,
                    at,
                    &[name.to_string(), location],
                );
                Resolved::Error
            }
            Resolved::Value(e) => {
                if e.is_error() {
                    return Resolved::Error;
                }
                if let Some(shown) = self.ecj_hidden_intersection(&e.ty) {
                    let at = Span::new(self.cx.file, crate::unused::trimmed_range(site_node));
                    self.error(messages::ECJ_TYPE_NOT_VISIBLE, at, &[shown]);
                    return Resolved::Error;
                }
                let e = array_bounded_site(e);
                match &e.ty {
                    Type::Array(_)
                        if name.as_ref() == "length" && !self.site_type_accessible(&e.ty) =>
                    {
                        if self.cx.sources.options.ecj.active {
                            let mut element = e.ty.clone();
                            while let Type::Array(inner) = element {
                                element = (*inner).clone();
                            }
                            let shown = crate::unused::Short(self.model()).short_type(&element);
                            let at =
                                Span::new(self.cx.file, crate::unused::trimmed_range(site_node));
                            self.error(
                                messages::NOT_DEF_ACCESS_CLASS_INTF,
                                at,
                                &[name.to_string(), shown],
                            );
                            return Resolved::Error;
                        }
                        let args = ["length".to_string(), "Array".to_string()];
                        self.error(messages::NOT_DEF_ACCESS_CLASS_INTF, at, &args);
                        Resolved::Error
                    }
                    Type::Array(_) if name.as_ref() == "length" => Resolved::Value(Expr::new(
                        ExprKind::ArrayLength(Box::new(e)),
                        Type::Primitive(PrimitiveType::Int),
                        pos,
                    )),
                    t @ (Type::Class(_)
                    | Type::TypeVar(_)
                    | Type::Captured(_)
                    | Type::Intersection(_)) => {
                        let Some(class) = self.types().erasure(t).class_id() else {
                            return Resolved::Error;
                        };
                        if crate::enter::is_bad_class_file(model, class) {
                            if let Some(d) = crate::enter::bad_class_file(model, class, at) {
                                self.diags.push(d);
                            }
                            return Resolved::Error;
                        }
                        self.start_missing_lookup(class, Some(name.as_ref()), at, Some(e.pos));
                        self.ecj_missing_field(class, &name, node);
                        let (mut lookup, through) = self.site_field(t, class, &name);
                        if let FieldLookup::Ambiguous(a, b) = lookup {
                            self.ambiguous_field(a, b, &name, at, node);
                            if self.syms().ecj {
                                return Resolved::Error;
                            }
                            lookup = FieldLookup::Found(a);
                        }
                        if let FieldLookup::Found(f) = lookup {
                            let is_static = model
                                .field(f)
                                .is_some_and(|i| i.flags.contains(Flags::STATIC));
                            let site_ok = self.site_type_accessible(&e.ty);
                            let ecj = self.cx.sources.options.ecj.active;
                            let missing = model
                                .field(f)
                                .filter(|_| ecj && crate::enter::is_binary_class(model, f.class))
                                .and_then(|i| crate::enter::missing_class(model, &i.ty));
                            if let Some(missing) = missing {
                                let shown = self.display(&Type::class(missing));
                                let at = self.span_at(crate::attr::start(node), node);
                                self.error(messages::CANT_RESOLVE_TYPE, at, &[shown]);
                                return Resolved::Error;
                            }
                            if ecj
                                && model
                                    .field(f)
                                    .is_some_and(|i| i.flags.contains(Flags::ENUM))
                            {
                                self.check_field_init(f, false, false, tok, pos, at);
                            }
                            let static_site = (is_static
                                && ecj
                                && !model.field(f).is_some_and(|i| i.missing_type_problem)
                                && (!crate::ecjcast::qualified_name(node)
                                    || model.field(f).is_some_and(|i| {
                                        self.accessible(f.class, i.flags, through)
                                    })))
                            .then(|| e.ty.clone());
                            let selected = self.diags.len();
                            let whole_at = crate::enter::span(
                                self.cx.file,
                                site_node.text_range().start(),
                                tok.text_range().end(),
                            );
                            let field_name_at = Span::new(self.cx.file, tok.text_range());
                            let receiver_at =
                                Span::new(self.cx.file, crate::unused::trimmed_range(site_node));
                            let mut fe = self.field_expr(
                                through,
                                f,
                                Some(e),
                                pos,
                                at,
                                whole_at,
                                FieldProblemKind::UndefinedField,
                                field_name_at,
                                false,
                                Some(receiver_at),
                            );
                            if let Some(site) = static_site {
                                self.ecj_static_field(f.class, &site, false, &name, field_name_at);
                            }
                            if !ecj && !model.field(f).is_some_and(|i| i.missing_type_problem) {
                                let constant = fe.constant.is_some()
                                    || model
                                        .field(f)
                                        .is_some_and(|i| self.field_constant(f, &i.ty).is_some());
                                self.check_field_init(f, constant, false, tok, pos, at);
                            }
                            if is_static && !ecj {
                                let after = self.diags.len();
                                self.lint_static_select("variable", f.class, at);
                                let found = &self.diags[selected..after];
                                let is_error = |d: &merapi_diag::Diagnostic| {
                                    d.severity == merapi_diag::Severity::Error
                                };
                                if site_ok && self.diags.len() > after {
                                    let kept = found.iter().rposition(is_error);
                                    let to = selected + kept.map_or(0, |i| i + 1);
                                    self.diags[to..].rotate_right(1);
                                }
                            }
                            if through != class
                                && let ExprKind::Seq { first, .. } = &mut fe.kind
                            {
                                let ecj = self.syms().ecj;
                                let at = match site_node.kind() {
                                    PAREN_EXPR if !ecj => {
                                        crate::unused::trimmed_range(site_node).start()
                                    }
                                    _ => first.pos,
                                };
                                let value = std::mem::replace(&mut **first, Expr::error(at));
                                let kind = ExprKind::CheckCast(Box::new(value));
                                **first = Expr::new(kind, Type::class(through), at);
                                first.literal = !ecj;
                            }
                            if qualified_this(site_node)
                                && let ExprKind::Field { named, .. } = &mut fe.kind
                            {
                                *named = false;
                            }
                            return Resolved::Value(fe);
                        }
                        if crate::enter::mentions_unresolved_class(model, &e.ty) {
                            if !self.syms().ecj
                                && !e.is_error()
                                && let Type::Class(c) = &e.ty
                                && crate::enter::is_unresolved_class(model, c.class)
                                && !self.cx.sources.is_unresolved_name(c.class)
                            {
                                let d = crate::enter::missing_class_file(model, c.class, at);
                                self.diags.push(d);
                            }
                            return Resolved::Error;
                        }
                        if self.cx.sources.options.ecj.active {
                            let name_at = Span::new(self.cx.file, tok.text_range());
                            self.error(
                                messages::CANT_RESOLVE_VAR_NO_LOCATION,
                                name_at,
                                &[name.to_string()],
                            );
                            return Resolved::Error;
                        }
                        if allow_type {
                            match self.selected_member_type(class, site_node, tok, at) {
                                Ok(Some(_)) => {
                                    let kind = match e.kind {
                                        ExprKind::This
                                        | ExprKind::Local(_)
                                        | ExprKind::Captured { .. }
                                        | ExprKind::Field { .. }
                                        | ExprKind::StaticField { .. } => "variable",
                                        _ => "value",
                                    };
                                    self.error(
                                        messages::EXPECTED_TYPE_OR_PACKAGE,
                                        self.span_of(site_node),
                                        &[kind.to_string()],
                                    );
                                    return Resolved::Error;
                                }
                                Err(()) => return Resolved::Error,
                                Ok(None) => {}
                            }
                        }
                        if this_or_super(site_node) {
                            self.error(
                                messages::CANT_RESOLVE_VAR_NO_LOCATION,
                                at,
                                &[name.to_string()],
                            );
                            return Resolved::Error;
                        }
                        let location = self.value_location(&e, site_node);
                        self.error(
                            messages::CANT_RESOLVE_VAR,
                            at,
                            &[name.to_string(), location],
                        );
                        Resolved::Error
                    }
                    Type::Primitive(p) => {
                        self.error(
                            messages::CANT_DEREF,
                            at,
                            &[p.keyword().to_string(), name.to_string()],
                        );
                        Resolved::Error
                    }
                    Type::Null if !self.cx.sources.options.ecj.active => {
                        let shown = self.display(&e.ty);
                        self.error(messages::CANT_DEREF, at, &[shown, name.to_string()]);
                        Resolved::Error
                    }
                    _ if self.cx.sources.options.ecj.active => {
                        let name_at = Span::new(self.cx.file, tok.text_range());
                        self.error(
                            messages::CANT_RESOLVE_VAR_NO_LOCATION,
                            name_at,
                            &[name.to_string()],
                        );
                        Resolved::Error
                    }
                    _ => {
                        let location = self.value_location(&e, site_node);
                        self.error(
                            messages::CANT_RESOLVE_VAR,
                            at,
                            &[name.to_string(), location],
                        );
                        Resolved::Error
                    }
                }
            }
        }
    }

    fn ecj_mref_qualified_error(
        &mut self,
        module: merapi_model::ModuleId,
        site: &crate::modules::PackageSite,
    ) -> bool {
        let segments: Vec<&str> = site.full.split('.').collect();
        if segments.len() < 2 || site.ranges.len() != segments.len() {
            return false;
        }
        let file_index = self.cx.scope.file_index;
        let model = self.model();
        let last = segments.len() - 1;
        for i in 0..segments.len() {
            if i == last {
                let start = site.west.unwrap_or_else(|| site.ranges[0].start());
                let end = site.east.unwrap_or_else(|| site.ranges[last].end());
                let at = Span::new(site.file, merapi_span::TextRange::new(start, end));
                let compound = segments.join(".");
                self.error(messages::CANT_RESOLVE_TYPE, at, &[compound, String::new()]);
                return true;
            }
            let package = segments[..=i].join("/");
            if model.package_prefix_exists(module, &package) {
                continue;
            }
            let internal = segments[..=i].join("/");
            let is_type = self.cx.sources.find(model, file_index, &internal).is_some()
                || model.find_in_any_module(&internal).is_some();
            if is_type {
                let at = Span::new(site.file, site.ranges[i + 1]);
                self.error(
                    messages::CANT_RESOLVE_VAR_NO_LOCATION,
                    at,
                    &[segments[i + 1].to_string()],
                );
                return true;
            }
            let start = site.west.unwrap_or_else(|| site.ranges[0].start());
            let end = site.ranges[i].end();
            let at = Span::new(site.file, merapi_span::TextRange::new(start, end));
            let compound = segments[..=i].join(".");
            self.error(messages::UNDEFINED_NAME, at, &[compound]);
            return true;
        }
        false
    }

    fn declared_field_type(&self, e: &Expr) -> Option<Type> {
        let (ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. }) = &e.kind else {
            return None;
        };
        let found = self.lookup_field(field.owner, field.name.as_str(), field.owner);
        let info = self.model().field(found.found()?)?;
        (!self.syms().ecj).then(|| info.ty.clone())
    }

    pub fn value_location(&self, e: &Expr, site_node: &SyntaxNode) -> String {
        let read = match &e.kind {
            ExprKind::Seq { then, .. } if !self.syms().ecj => &**then,
            _ => e,
        };
        let var_name = match &read.kind {
            ExprKind::Local(id) => Some(self.locals[id.index()].name.to_string()),
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
                Some(field.name.to_string())
            }
            _ => None,
        };
        let _ = site_node;
        if var_name.is_none()
            && !self.cx.sources.options.ecj.active
            && matches!(
                e.ty,
                Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_)
            )
        {
            return match self.upper_intersection(&e.ty) {
                Some(_) => String::new(),
                None => match self.types().erasure(&e.ty).class_id() {
                    Some(c) => self.types().location(c),
                    None => format!("class {}", self.display(&e.ty)),
                },
            };
        }
        match (var_name, e.ty.class_id()) {
            (Some(n), _) => {
                let declared = self.declared_field_type(read);
                let shown = self.display(declared.as_ref().unwrap_or(&e.ty));
                format!("variable {n} of type {shown}")
            }
            (None, Some(c)) => {
                let location = self.types().location(c);
                let parameterized = matches!(&e.ty, Type::Class(c) if !c.args.is_empty());
                match self.syms().ecj || !parameterized || location.is_empty() {
                    true => location,
                    false => {
                        let joined = self.types().mt.filter(|_| self.uncaptured_value(e));
                        let site = match joined {
                            Some(mt) => mt.capture(&e.ty),
                            None => self.arg_capture(e),
                        };
                        let site = self.display(&site);
                        format!("{} {site}", self.types().kind_name(c))
                    }
                }
            }
            (None, None) => format!("class {}", self.display(&e.ty)),
        }
    }

    pub fn member_cand(
        &self,
        site_ty: &Type,
        owner: ClassId,
        info: &MethodInfo,
        targs: Option<&[Type]>,
    ) -> Cand {
        let model = self.model();
        let types = self.types();
        let is_static = info.flags.contains(Flags::STATIC);
        if (is_static || !types.is_generic(owner)) && info.type_params.is_empty() {
            return Cand {
                owner,
                name: info.name,
                params: Arc::from(info.params.as_ref()),
                unerased_params: None,
                varargs: info.is_varargs(),
                flags: info.flags,
                ret: if info.is_constructor() {
                    Type::Void
                } else {
                    info.ret.clone()
                },
                descriptor: info.descriptor,
                thrown: info.throws.clone(),
                infer: false,
                raw_site: None,
                erased_params_changed: false,
                bad_type_args: None,
                bad_bound: None,
                unchecked_targs: false,
                unchecked_infer: false,
                propagated: false,
                unsolved_params: 0,
                equivalents: false,
                inherited: false,
                method: None,
                via: None,
                inaccessible: false,
                unmerged: false,
                overridden_varargs: None,
                may_be_bad: std::cell::Cell::new(None),
            };
        }
        let mut raw_site = None;
        let mut erased_params_changed = false;
        let mut site_members = false;
        let mut raw = false;
        let mut type_params: &[TypeVarId] = &info.type_params;
        if !is_static && types.is_generic(owner) {
            let base = types.as_super(&types.upper_bound(site_ty), owner);
            if let Some(base) = base.filter(|b| types.is_raw(b)) {
                erased_params_changed = info.params.iter().any(|p| p.erasure(model) != *p);
                type_params = &[];
                raw_site = Some(base);
                raw = true;
            } else {
                site_members = true;
            }
        }
        let member_map = if site_members {
            if let Some(mt) = types.mt
                && matches!(site_ty, Type::Class(_))
                && !has_wildcard_args(site_ty)
            {
                let site = mt.capture(site_ty);
                let formals = mt.formals(owner);
                if formals.is_empty() {
                    MemberMap::Clone
                } else if let Some(base) = mt.as_outer_super(&site, owner) {
                    let params = mt.allparams(&base);
                    if params.is_empty() {
                        MemberMap::Erase(mt)
                    } else {
                        MemberMap::Subst {
                            mt,
                            formals,
                            params,
                        }
                    }
                } else {
                    MemberMap::Clone
                }
            } else {
                MemberMap::Fallback
            }
        } else {
            MemberMap::Clone
        };
        let map = |t: &Type| -> Type {
            let mut t = match &member_map {
                MemberMap::Clone => t.clone(),
                MemberMap::Erase(mt) => mt.erasure(t),
                MemberMap::Subst {
                    mt,
                    formals,
                    params,
                } => mt.subst(t, formals, params),
                MemberMap::Fallback => types.member_type(site_ty, owner, t),
            };
            if raw {
                t = t.erasure(model);
            }
            t
        };
        let base_ret = |t: &Type| -> Type {
            if info.is_constructor() {
                Type::Void
            } else {
                map(t)
            }
        };
        let mut infer = false;
        let mut bad_type_args = None;
        let mut bad_bound = None;
        let track_bad_bound = !self.cx.sources.options.ecj.active;
        let mut unchecked_targs = false;
        let mut unerased_params: Option<Arc<[Type]>> = None;
        let member_params: Option<Arc<[Type]>> =
            (targs.is_some() && !type_params.is_empty() && !self.syms().ecj)
                .then(|| info.params.iter().map(map).collect());
        let (params, ret, thrown): (Vec<Type>, Type, Vec<Type>) = if type_params.is_empty() {
            (
                info.params.iter().map(map).collect(),
                base_ret(&info.ret),
                info.throws.iter().map(map).collect(),
            )
        } else {
            match targs {
                Some(ta) if ta.len() == type_params.len() => {
                    for (v, a) in type_params.iter().zip(ta) {
                        for b in types.type_var_bounds(*v) {
                            let b = if site_members {
                                types.member_type(site_ty, owner, &b)
                            } else {
                                b
                            };
                            let bound = types.subst(&b, type_params, ta);
                            if track_bad_bound
                                && bad_bound.is_none()
                                && self.may_be_bad_class(&bound)
                            {
                                bad_bound = self.bad_class_anywhere_of(&bound);
                            }
                            let conv = types.is_subtype_unchecked(a, &bound);
                            unchecked_targs |= conv == Conversion::Unchecked;
                            if conv == Conversion::No && bad_type_args.is_none() {
                                bad_type_args = Some(format!(
                                    "explicit type argument {} does not conform to declared bound(s) {}",
                                    types.display(a),
                                    types.display(&bound)
                                ));
                            }
                        }
                    }
                    (
                        info.params
                            .iter()
                            .map(|p| types.subst(&map(p), type_params, ta))
                            .collect(),
                        if info.is_constructor() {
                            Type::Void
                        } else {
                            types.subst(&map(&info.ret), type_params, ta)
                        },
                        info.throws
                            .iter()
                            .map(|t| types.subst(&map(t), type_params, ta))
                            .collect(),
                    )
                }
                Some(_) => {
                    bad_type_args = Some(format!(
                        "wrong number of type arguments; required {}",
                        type_params.len()
                    ));
                    (
                        info.params.iter().map(map).collect(),
                        base_ret(&info.ret),
                        info.throws.iter().map(map).collect(),
                    )
                }
                None => {
                    infer = true;
                    if track_bad_bound {
                        for v in type_params {
                            if bad_bound.is_some() {
                                break;
                            }
                            for b in types.type_var_bounds(*v) {
                                let b = if site_members {
                                    types.member_type(site_ty, owner, &b)
                                } else {
                                    b
                                };
                                if bad_bound.is_none() && self.may_be_bad_class(&b) {
                                    bad_bound = self.bad_class_anywhere_of(&b);
                                }
                            }
                        }
                    }
                    let unerased: Vec<Type> = info.params.iter().map(map).collect();
                    let erased: Vec<Type> = unerased.iter().map(|p| p.erasure(model)).collect();
                    unerased_params = Some(Arc::from(unerased.as_slice()));
                    (
                        erased,
                        if info.is_constructor() {
                            Type::Void
                        } else {
                            map(&info.ret).erasure(model)
                        },
                        info.throws.iter().map(map).collect(),
                    )
                }
            }
        };
        let params: Arc<[Type]> = params.into();
        if let Some(member) = member_params {
            let entry = (Arc::clone(&params), member);
            self.cx.explicit_params.borrow_mut().push(entry);
        }
        Cand {
            owner,
            name: info.name,
            params,
            unerased_params,
            varargs: info.is_varargs(),
            flags: info.flags,
            ret,
            descriptor: info.descriptor,
            thrown: thrown.into_boxed_slice(),
            infer,
            raw_site,
            erased_params_changed,
            bad_type_args,
            bad_bound,
            unchecked_targs,
            unchecked_infer: false,
            propagated: false,
            unsolved_params: 0,
            equivalents: false,
            inherited: false,
            method: None,
            via: None,
            inaccessible: false,
            unmerged: false,
            overridden_varargs: None,
            may_be_bad: std::cell::Cell::new(None),
        }
    }

    fn method_candidates_cached(
        &self,
        site_ty: &Type,
        site: ClassId,
        name: &str,
        targs: Option<&[Type]>,
    ) -> (Rc<Vec<Cand>>, Option<Rc<HiddenCands>>) {
        let base = self.member_site_base(site_ty);
        let site_ty = base.as_ref().unwrap_or(site_ty);
        if mentions_inference_state(site_ty) {
            let (cands, hidden) = match &base {
                Some(base) => {
                    let captured = self.types().mt.map_or(base.clone(), |mt| mt.capture(base));
                    self.method_candidates_uncached(&captured, site, name, targs)
                }
                None => self.method_candidates_uncached(site_ty, site, name, targs),
            };
            return (Rc::new(cands), hidden.map(Rc::new));
        }
        let sym = Symbol::intern(name);
        let targs_key = targs.map(<[Type]>::to_vec);
        let plain = match site_ty {
            Type::Class(c) if c.args.is_empty() && c.outer.is_none() => Some(c.class),
            _ => None,
        };
        if let Some(plain) = plain {
            let key = (plain, site, sym, targs_key, self.select_super);
            if let Some(found_ref) = self.cx.candidates.borrow().plain.get(&key) {
                return found_ref.clone();
            }
            let (cands, hidden) = match &base {
                Some(base) => {
                    let canonical = self.canonical_capture(base);
                    self.method_candidates_uncached(&canonical, site, name, targs)
                }
                None => self.method_candidates_uncached(site_ty, site, name, targs),
            };
            let found = (Rc::new(cands), hidden.map(Rc::new));
            self.cx
                .candidates
                .borrow_mut()
                .plain
                .insert(key, found.clone());
            return found;
        }
        let key = (site_ty.clone(), site, sym, targs_key, self.select_super);
        if let Some(found_ref) = self.cx.candidates.borrow().full.get(&key) {
            return found_ref.clone();
        }
        let (cands, hidden) = match &base {
            Some(base) => {
                let canonical = self.canonical_capture(base);
                self.method_candidates_uncached(&canonical, site, name, targs)
            }
            None => self.method_candidates_uncached(site_ty, site, name, targs),
        };
        let found = (Rc::new(cands), hidden.map(Rc::new));
        self.cx
            .candidates
            .borrow_mut()
            .full
            .insert(key, found.clone());
        found
    }

    pub fn method_candidates(
        &self,
        site_ty: &Type,
        site: ClassId,
        name: &str,
        targs: Option<&[Type]>,
    ) -> (CandidateVec, Option<HiddenCands>) {
        let (cands, hidden) = self.method_candidates_cached(site_ty, site, name, targs);
        (CandidateVec(cands), hidden.map(|h| (*h).clone()))
    }

    pub(crate) fn method_candidates_shared(
        &self,
        site_ty: &Type,
        site: ClassId,
        name: &str,
        targs: Option<&[Type]>,
    ) -> (CandidateVec, Option<Rc<HiddenCands>>) {
        let (cands, hidden) = self.method_candidates_cached(site_ty, site, name, targs);
        (CandidateVec(cands), hidden)
    }

    pub(crate) fn method_candidates_at(
        &self,
        pos: TextSize,
        role: u32,
        site_ty: &Type,
        site: ClassId,
        name: &str,
        targs: Option<&[Type]>,
    ) -> (CandidateVec, Option<HiddenCands>, Type) {
        let (cands, hidden, captured) =
            self.method_candidates_at_shared(pos, role, site_ty, site, name, targs);
        (cands, hidden.map(|h| (*h).clone()), captured)
    }

    pub(crate) fn method_candidates_at_shared(
        &self,
        pos: TextSize,
        role: u32,
        site_ty: &Type,
        site: ClassId,
        name: &str,
        targs: Option<&[Type]>,
    ) -> (CandidateVec, Option<Rc<HiddenCands>>, Type) {
        let Some(base) = self.member_site_base(site_ty) else {
            let (cands, hidden) = self.method_candidates_shared(site_ty, site, name, targs);
            return (cands, hidden, site_ty.clone());
        };
        let captured = self.mref_capture(pos, role, &base);
        if mentions_inference_state(&base) {
            let (cands, hidden) = self.method_candidates_uncached(&captured, site, name, targs);
            return (CandidateVec(Rc::new(cands)), hidden.map(Rc::new), captured);
        }
        let (mut cands, mut hidden) = self.method_candidates_shared(site_ty, site, name, targs);
        let Some(types) = self.types().mt else {
            return (cands, hidden, captured);
        };
        let mut from = Vec::new();
        let mut to = Vec::new();
        captured_pairs(
            &self.canonical_capture(&base),
            &captured,
            &mut from,
            &mut to,
        );
        if !from.is_empty() {
            let mentions = |t: &Type| from.iter().any(|f| crate::types::mentions_type(t, f));
            for c in Rc::make_mut(&mut cands.0) {
                if c.params.iter().any(&mentions) {
                    c.params = c
                        .params
                        .iter()
                        .map(|p| types.subst(p, &from, &to))
                        .collect();
                }
                if mentions(&c.ret) {
                    c.ret = types.subst(&c.ret, &from, &to);
                }
                if c.thrown.iter().any(&mentions) {
                    c.thrown = c
                        .thrown
                        .iter()
                        .map(|t| types.subst(t, &from, &to))
                        .collect();
                }
                c.may_be_bad.set(None);
            }
            if let Some(hidden) = &mut hidden {
                let hidden = Rc::make_mut(hidden);
                for c in &mut hidden.cands {
                    if c.params.iter().any(&mentions) {
                        c.params = c
                            .params
                            .iter()
                            .map(|p| types.subst(p, &from, &to))
                            .collect();
                    }
                    if mentions(&c.ret) {
                        c.ret = types.subst(&c.ret, &from, &to);
                    }
                    if c.thrown.iter().any(&mentions) {
                        c.thrown = c
                            .thrown
                            .iter()
                            .map(|t| types.subst(t, &from, &to))
                            .collect();
                    }
                    c.may_be_bad.set(None);
                }
            }
        }
        (cands, hidden, captured)
    }

    pub(crate) fn site_capture(&self, pos: TextSize, role: u32, site_ty: &Type) -> Type {
        match self.member_site_base(site_ty) {
            Some(base) => self.mref_capture(pos, role, &base),
            None => site_ty.clone(),
        }
    }

    fn canonical_capture(&self, base: &Type) -> Type {
        self.mref_capture(TextSize::from(u32::MAX), CAPTURE_CANONICAL, base)
    }

    fn member_site_base(&self, site_ty: &Type) -> Option<Type> {
        let mt = self.types().mt?;
        match site_ty {
            Type::TypeVar(_) | Type::Captured(_) => {
                let base = mt.skip_type_vars(site_ty);
                has_wildcard_args(&base).then_some(base)
            }
            Type::Class(_) => has_wildcard_args(site_ty).then(|| site_ty.clone()),
            _ => None,
        }
    }

    fn method_candidates_uncached(
        &self,
        site_ty: &Type,
        site: ClassId,
        name: &str,
        targs: Option<&[Type]>,
    ) -> (Vec<Cand>, Option<HiddenCands>) {
        let model = self.model();
        let site_iface = self.types().is_interface(site);
        let mut ids = model.methods_named(site, name).unwrap_or_default();
        let mut first_iface = ids.len();
        if site_iface {
            ids.extend(
                model
                    .declared_methods(self.syms().object, name)
                    .unwrap_or_default(),
            );
        } else {
            if self.cx.sources.options.ecj.active
                && crate::enter::ecj_superclass_missing(model, site).is_some()
            {
                ids.extend(
                    model
                        .declared_methods(self.syms().object, name)
                        .unwrap_or_default(),
                );
            }
            first_iface = ids.len();
            for i in 0..ids.len() {
                if self.types().is_interface(ids[i].class) {
                    if first_iface == ids.len() {
                        first_iface = i;
                    }
                } else if first_iface != ids.len() {
                    let id = ids[i];
                    ids.copy_within(first_iface..i, first_iface + 1);
                    ids[first_iface] = id;
                    first_iface += 1;
                }
            }
        }
        let multi = ids.len() > 1;
        let mut out: Vec<Cand> = Vec::with_capacity(ids.len());
        let mut hidden_flags: Option<Flags> = None;
        let mut ecj_first: Option<Cand> = None;
        let mut diag: Vec<Cand> = Vec::new();
        let mut out_diag: Vec<usize> = Vec::new();
        let mut diag_active = false;
        let mut keys: rustc_hash::FxHashMap<Vec<Type>, Vec<usize>> = if multi {
            rustc_hash::FxHashMap::with_capacity_and_hasher(ids.len(), Default::default())
        } else {
            rustc_hash::FxHashMap::default()
        };
        let mut overriders: Vec<(usize, MethodId)> = Vec::new();
        let mut merges: Vec<(usize, Vec<MethodId>)> = Vec::new();
        let mut equivalents: Vec<(usize, bool)> = Vec::new();
        let lookup = (!site_iface && first_iface < ids.len())
            .then(|| self.interface_lookup(site))
            .flatten();
        for (idx, id) in ids.into_iter().enumerate() {
            let Some(info) = model.method(id) else {
                continue;
            };
            if site_iface
                && id.class == self.syms().object
                && !self.cx.sources.options.ecj.active
                && !info.flags.contains(Flags::PUBLIC)
            {
                continue;
            }
            if let Some((abstract_ok, default_ok)) = &lookup
                && idx >= first_iface
                && !abstract_ok.contains(&id.class)
                && !(default_ok.contains(&id.class) && self.declares_default(id.class))
            {
                continue;
            }
            if info
                .flags
                .intersects(Flags(Flags::BRIDGE.0 | Flags::SYNTHETIC.0))
            {
                continue;
            }
            if id.class != site
                && (info.flags.contains(Flags::PRIVATE)
                    || info.flags.contains(Flags::STATIC)
                        && if site_iface {
                            self.types().is_interface(id.class)
                        } else {
                            idx >= first_iface
                        })
            {
                continue;
            }
            if !self.cx.sources.options.ecj.active
                && !info.flags.intersects(Flags(
                    Flags::PUBLIC.0 | Flags::PROTECTED.0 | Flags::PRIVATE.0,
                ))
                && !self.package_inherited(id.class, site)
            {
                continue;
            }
            let key = multi.then(|| {
                info.params
                    .iter()
                    .map(|p| self.types().member_erasure(site, id.class, p))
                    .collect::<Vec<Type>>()
            });
            let same_key = key.as_ref().and_then(|key| {
                keys.get(key).and_then(|indices| {
                    if self.cx.sources.options.ecj.active {
                        let mut fallback = None;
                        for &i in indices {
                            if out[i].owner == id.class
                                && (out[i].flags.contains(Flags::CLASH)
                                    || info.flags.contains(Flags::CLASH))
                            {
                                continue;
                            }
                            if let (Some(mt), Some(old)) = (self.types().mt, out[i].method)
                                && self.unrelated_abstract(
                                    (info, &mt.method_type(site_ty, id)),
                                    (&out[i], &mt.method_type(site_ty, old)),
                                    id.class,
                                )
                            {
                                continue;
                            }
                            if fallback.is_none() {
                                fallback = Some(i);
                            }
                            if let Some(old) = out[i].method
                                && (old == id
                                    || self.ecj_param_subsignature(old, id)
                                    || self.ecj_param_subsignature(id, old))
                            {
                                return Some(i);
                            }
                        }
                        return fallback;
                    }
                    indices.iter().copied().find(|&i| {
                        if out[i].owner == id.class
                            && (out[i].flags.contains(Flags::CLASH)
                                || info.flags.contains(Flags::CLASH)
                                || (out[i].method != Some(id)
                                    && !info.flags.contains(Flags::ABSTRACT)
                                    && !out[i].flags.contains(Flags::ABSTRACT)
                                    && crate::enter::is_binary_origin_class(model, id.class)))
                        {
                            return false;
                        }
                        let (Some(mt), Some(old)) = (self.types().mt, out[i].method) else {
                            return true;
                        };
                        let new_type = mt.method_type(site_ty, id);
                        let old_type = mt.method_type(site_ty, old);
                        mt.override_equivalent(&new_type, &old_type)
                            && !self.unrelated_abstract(
                                (info, &new_type),
                                (&out[i], &old_type),
                                id.class,
                            )
                    })
                })
            });
            if let Some(i) = same_key
                && self.cx.sources.options.ecj.active
            {
                let old_method = out[i].method;
                if old_method == Some(id) {
                    continue;
                }
                let old_over = old_method.is_some_and(|old| self.ecj_param_subsignature(old, id));
                let new_over = old_method.is_some_and(|old| self.ecj_param_subsignature(id, old));
                if !old_over && new_over && self.accessible(id.class, info.flags, site) {
                    let mut candidate = self.member_cand(site_ty, id.class, info, targs);
                    candidate.method = Some(id);
                    if diag_active {
                        diag[out_diag[i]] = candidate.clone();
                    }
                    if info.flags.contains(Flags::ABSTRACT) && merges.iter().any(|(at, _)| *at == i)
                    {
                        overriders.push((i, id));
                    }
                    out[i] = candidate;
                }
                if old_over || new_over {
                    continue;
                }
                let both_abstract =
                    out[i].flags.contains(Flags::ABSTRACT) && info.flags.contains(Flags::ABSTRACT);
                if both_abstract {
                    let mut candidate = self.member_cand(site_ty, id.class, info, targs);
                    candidate.method = Some(id);
                    let same = match (self.types().mt, old_method) {
                        (Some(mt), Some(old)) => mt.ecj_same_inherited_params(site_ty, old, id),
                        _ => self.same_declared_erasure(&out[i], &candidate),
                    };
                    if same {
                        let types = self.types();
                        let sub = |a: &[Type], b: &[Type]| {
                            a.len() == b.len()
                                && a.iter().zip(b).all(|(x, y)| types.is_subtype(x, y))
                        };
                        let new_params = sub(&candidate.params, &out[i].params);
                        let old_params = sub(&out[i].params, &candidate.params);
                        let better = if new_params != old_params {
                            new_params
                        } else {
                            match merges.iter_mut().find(|(at, _)| *at == i) {
                                Some((_, list)) => list.push(id),
                                None => merges.extend(old_method.map(|old| (i, vec![id, old]))),
                            }
                            self.more_specific_return(&candidate.ret, &out[i].ret)
                        };
                        let wins = better && self.accessible(id.class, info.flags, site);
                        let merged = if wins {
                            self.merge_thrown(&candidate, &out[i])
                        } else {
                            self.merge_thrown(&out[i], &candidate)
                        };
                        if wins {
                            if diag_active {
                                diag[out_diag[i]] = candidate.clone();
                            }
                            out[i] = candidate;
                        }
                        out[i].thrown = merged.into_boxed_slice();
                        continue;
                    }
                }
            }
            if let Some(i) = same_key
                && !self.cx.sources.options.ecj.active
            {
                let both_abstract =
                    out[i].flags.contains(Flags::ABSTRACT) && info.flags.contains(Flags::ABSTRACT);
                if !both_abstract
                    && let (Some(mt), Some(old)) = (self.types().mt, out[i].method)
                    && id.class != old.class
                {
                    let types = self.types();
                    let iface = |c| types.is_interface(c);
                    if types.is_subclass(old.class, id.class)
                        && (!iface(old.class) || iface(id.class))
                        && mt.overrides(old, id, old.class, false)
                    {
                        continue;
                    }
                    if types.is_subclass(id.class, old.class)
                        && (!iface(id.class) || iface(old.class))
                        && mt.overrides(id, old, id.class, false)
                        && self.accessible(id.class, info.flags, site)
                    {
                        let mut candidate = self.member_cand(site_ty, id.class, info, targs);
                        candidate.method = Some(id);
                        if diag_active {
                            diag[out_diag[i]] = candidate.clone();
                        }
                        out[i] = candidate;
                        continue;
                    }
                }
                if both_abstract && id.class != out[i].owner {
                    let types = self.types();
                    let overrides = |m: MethodId, other: MethodId| {
                        types
                            .mt
                            .is_none_or(|mt| mt.overrides(m, other, m.class, false))
                    };
                    let old = out[i].method;
                    if types.is_subclass(out[i].owner, id.class)
                        && old.is_none_or(|old| overrides(old, id))
                    {
                        if let Some((_, list)) = merges.iter_mut().find(|(at, _)| *at == i)
                            && !list.iter().all(|m| types.is_subclass(m.class, id.class))
                        {
                            list.push(id);
                        }
                        continue;
                    }
                    if types.is_subclass(id.class, out[i].owner)
                        && old.is_none_or(|old| overrides(id, old))
                        && self.accessible(id.class, info.flags, site)
                    {
                        if let Some(at) = merges.iter().position(|(at, _)| *at == i) {
                            let list = &mut merges[at].1;
                            if list.iter().all(|m| types.is_subclass(id.class, m.class)) {
                                merges.swap_remove(at);
                            } else {
                                list.push(id);
                            }
                        }
                        let mut candidate = self.member_cand(site_ty, id.class, info, targs);
                        candidate.method = Some(id);
                        if diag_active {
                            diag[out_diag[i]] = candidate.clone();
                        }
                        out[i] = candidate;
                        continue;
                    }
                }
                if id.class != out[i].owner {
                    let differs = info.descriptor != out[i].descriptor;
                    equivalents.push((i, differs));
                }
                if both_abstract {
                    match merges.iter_mut().find(|(at, _)| *at == i) {
                        Some((_, list)) => list.push(id),
                        None => merges.extend(out[i].method.map(|old| (i, vec![id, old]))),
                    }
                    let mut candidate = self.member_cand(site_ty, id.class, info, targs);
                    candidate.method = Some(id);
                    let types = self.types();
                    let sub = |a: &[Type], b: &[Type]| {
                        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| types.is_subtype(x, y))
                    };
                    let new_params = sub(&candidate.params, &out[i].params);
                    let old_params = sub(&out[i].params, &candidate.params);
                    let better = if new_params != old_params {
                        new_params
                    } else {
                        self.more_specific_return(&candidate.ret, &out[i].ret)
                    };
                    let wins = better && self.accessible(id.class, info.flags, site);
                    let merged = if wins {
                        self.merge_thrown(&candidate, &out[i])
                    } else {
                        self.merge_thrown(&out[i], &candidate)
                    };
                    if wins {
                        if diag_active {
                            diag[out_diag[i]] = candidate.clone();
                        }
                        out[i] = candidate;
                    }
                    out[i].thrown = merged.into_boxed_slice();
                } else if out[i].flags.contains(Flags::ABSTRACT)
                    && !info.flags.contains(Flags::ABSTRACT)
                    && id.class != out[i].owner
                    && self.accessible(id.class, info.flags, site)
                {
                    let mut candidate = self.member_cand(site_ty, id.class, info, targs);
                    candidate.method = Some(id);
                    let types = self.types();
                    let implemented = !types.is_subclass(id.class, out[i].owner)
                        && (types.is_same_type(&out[i].ret, &candidate.ret)
                            || out[i].ret.is_reference()
                                && candidate.ret.is_reference()
                                && (types.is_subtype(&out[i].ret, &candidate.ret)
                                    || types.is_subtype(
                                        &types.erasure(&out[i].ret),
                                        &types.erasure(&candidate.ret),
                                    )));
                    self.limit_thrown_by_default(&mut out[i], &candidate);
                    if !self.same_declared_erasure(&out[i], &candidate) {
                        if diag_active {
                            diag.push(candidate.clone());
                            out_diag.push(diag.len() - 1);
                        }
                        out.push(candidate);
                    } else if !implemented {
                        if diag_active {
                            diag[out_diag[i]] = candidate.clone();
                        }
                        out[i] = candidate;
                    }
                }
                continue;
            }
            if hidden_flags.is_some()
                && let Some(mt) = self.types().mt
                && !self.not_overridden_in(mt, site_ty, site, id)
            {
                continue;
            }
            let private_via_site =
                info.flags.contains(Flags::PRIVATE) && private_hidden_by_site(site_ty);
            let ecj = self.cx.sources.options.ecj.active;
            if private_via_site && !ecj && self.intersection_site(site_ty) {
                continue;
            }
            if !self.accessible(id.class, info.flags, site) || (private_via_site && ecj) {
                if !diag_active && !self.cx.sources.options.ecj.active {
                    diag = out.to_vec();
                    out_diag = (0..out.len()).collect();
                    diag_active = true;
                }
                hidden_flags = hidden_flags.or(Some(info.flags));
                if ecj_first.is_none() && self.cx.sources.options.ecj.active {
                    let mut cand = self.member_cand(site_ty, id.class, info, targs);
                    cand.method = Some(id);
                    ecj_first = Some(cand);
                }
                if diag_active {
                    let mut cand = self.member_cand(site_ty, id.class, info, targs);
                    cand.method = Some(id);
                    cand.inaccessible = true;
                    diag.push(cand);
                }
                continue;
            }
            if let Some(key) = key {
                keys.entry(key).or_default().push(out.len());
            }
            let mut cand = self.member_cand(site_ty, id.class, info, targs);
            cand.method = Some(id);
            if diag_active {
                diag.push(cand.clone());
                out_diag.push(diag.len() - 1);
            }
            out.push(cand);
        }
        for (i, list) in merges {
            let over = overriders.iter().filter(|(at, _)| *at == i);
            let over: Vec<MethodId> = over.map(|(_, id)| *id).collect();
            self.merge_abstract_candidates(site_ty, targs, i, &list, &over, &mut out);
        }
        for (i, differs) in equivalents {
            out[i].equivalents |= differs;
            out[i].inherited = true;
        }
        if self.cx.sources.options.ecj.active && !site_iface {
            for cand in &mut out {
                cand.overridden_varargs = self.ecj_overridden_varargs(site, name, cand);
            }
        }
        self.merge_intersection_thrown(site_ty, site, name, &mut out);
        let hidden = hidden_flags.map(|flags| HiddenCands {
            flags,
            cands: diag,
            ecj_first,
        });
        (out, hidden)
    }

    pub(crate) fn inherited_choice(
        &self,
        site_ty: &Type,
        site: ClassId,
        cand: &Cand,
    ) -> Option<(MethodId, Vec<Type>)> {
        let mt = self.types().mt?;
        let chosen = cand.method?;
        let (pick, throws) = self.inherited_merge(site_ty, site, cand)?;
        let ret = |m: MethodId| mt.method_type(site_ty, m).ret.clone();
        let same = pick == chosen || self.types().is_same_type(&ret(pick), &ret(chosen));
        let own = || mt.method_type(site_ty, pick).throws.to_vec();
        same.then(|| (pick, throws.unwrap_or_else(own)))
    }

    pub(crate) fn inherited_merge(
        &self,
        site_ty: &Type,
        site: ClassId,
        cand: &Cand,
    ) -> Option<(MethodId, Option<Vec<Type>>)> {
        let model = self.model();
        let types = self.types();
        let (mt, chosen) = (types.mt?, cand.method?);
        let kinds = Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0);
        if !cand.flags.intersects(kinds) || cand.unmerged {
            return None;
        }
        let bounded = self.upper_intersection(site_ty);
        let mut bounds: Vec<Type> = match &bounded {
            Some(Type::Intersection(i)) => i.components.to_vec(),
            _ => Vec::new(),
        };
        bounds.retain(|t| t.class_id() != Some(self.syms().object));
        let first = bounds.first().and_then(Type::class_id).unwrap_or(site);
        let mut classes = Vec::new();
        let mut abstracts: Vec<Type> = Vec::new();
        let mut defaults: Vec<Type> = Vec::new();
        let add = |list: &mut Vec<Type>, t: &Type| {
            for c in mt.closure(t).iter() {
                let known = |other: &Type| other.class_id() == c.class_id();
                if c.class_id().is_some_and(|c| types.is_interface(c)) && !list.iter().any(known) {
                    list.push(c.clone());
                }
            }
        };
        for t in &bounds {
            if t.class_id().is_some_and(|c| types.is_interface(c)) {
                add(&mut abstracts, t);
            }
        }
        if !types.is_interface(first) {
            let mut concrete = false;
            for class in std::iter::once(first).chain(model.superclass_chain(first).ok()?) {
                classes.push(class);
                let info = model.complete(class).ok()?;
                concrete |= !info
                    .flags
                    .intersects(Flags(Flags::ABSTRACT.0 | Flags::ENUM.0));
                for t in info.interfaces.iter() {
                    match concrete {
                        true => add(&mut defaults, t),
                        false => add(&mut abstracts, t),
                    }
                }
            }
        } else if bounds.is_empty() {
            classes.push(first);
            for t in model.complete(first).ok()?.interfaces.iter() {
                add(&mut abstracts, t);
            }
        }
        defaults.retain(|t| t.class_id().is_some_and(|c| self.declares_default(c)));
        for list in [&mut abstracts, &mut defaults] {
            list.sort_by(|a, b| {
                if mt.precedes(a, b) {
                    std::cmp::Ordering::Less
                } else if mt.precedes(b, a) {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            });
        }
        let wanted = mt.method_type(site_ty, chosen);
        let overrides = |a: MethodId, b: MethodId| {
            a.class != b.class
                && types.is_subclass(a.class, b.class)
                && (!types.is_interface(a.class) || types.is_interface(b.class))
                && mt.overrides(a, b, a.class, false)
        };
        let narrower = |a: MethodId, b: MethodId| {
            let (a, b) = (mt.method_type(site_ty, a), mt.method_type(site_ty, b));
            let mut params = std::iter::zip(a.params.iter(), b.params.iter());
            params.all(|(a, b)| types.is_subtype(a, b))
        };
        let wins = |a: MethodId, b: MethodId| match (narrower(a, b), narrower(b, a)) {
            (true, false) => true,
            (false, true) => false,
            _ => overrides(a, b),
        };
        let mut found: Vec<MethodId> = Vec::new();
        let mut implementations: Vec<MethodId> = Vec::new();
        let interfaces = abstracts.iter().chain(&defaults).filter_map(Type::class_id);
        for class in classes.into_iter().chain(interfaces) {
            let named = model.methods_named(class, cand.name.as_str());
            for m in named.unwrap_or_default() {
                let info = model.method(m)?;
                let ignored = Flags(Flags::STATIC.0 | Flags::BRIDGE.0 | Flags::SYNTHETIC.0);
                if m.class != class
                    || info.flags.intersects(ignored)
                    || info.is_varargs() != cand.varargs
                    || !mt.override_equivalent(&mt.method_type(site_ty, m), &wanted)
                    || !self.accessible(m.class, info.flags, site)
                {
                    continue;
                }
                if !info.flags.intersects(kinds) {
                    if !found.iter().any(|&f| overrides(f, m)) {
                        return None;
                    }
                    implementations.push(m);
                    continue;
                }
                let own = mt.method_type(site_ty, m);
                let implemented = types.is_interface(m.class)
                    && implementations.iter().any(|&c| {
                        let implementation = mt.method_type(site_ty, c);
                        mt.is_sub_signature(&implementation, &own)
                            && (types.is_same_type(&implementation.ret, &own.ret)
                                || implementation.ret.is_reference()
                                    && types.is_subtype(&implementation.ret, &own.ret))
                    });
                if implemented || !self.not_overridden_in(mt, site_ty, site, m) {
                    continue;
                }
                match found.as_slice() {
                    [] => found.push(m),
                    [best] if wins(m, *best) => found = vec![m],
                    [best] if wins(*best, m) => {}
                    [_] => found.push(m),
                    many => {
                        if many.iter().all(|&s| wins(m, s)) {
                            found = vec![m];
                        } else if !many.iter().all(|&s| wins(s, m)) {
                            found.insert(0, m);
                        }
                    }
                }
            }
        }
        found.reverse();
        match found.as_slice() {
            [single] => Some((*single, None)),
            many => mt.merged_inherited(many, site_ty),
        }
    }

    fn merge_abstract_candidates(
        &self,
        site_ty: &Type,
        targs: Option<&[Type]>,
        i: usize,
        list: &[MethodId],
        overriders: &[MethodId],
        out: &mut Vec<Cand>,
    ) {
        let Some(mt) = self.types().mt else {
            return;
        };
        let cand = |id: MethodId| {
            let info = self.model().method(id)?;
            let mut c = self.member_cand(site_ty, id.class, info, targs);
            c.method = Some(id);
            Some(c)
        };
        let throws = list
            .iter()
            .any(|&m| self.model().method(m).is_some_and(|m| !m.throws.is_empty()));
        match mt.merged_abstract(list, site_ty) {
            Some(id) if !throws && out[i].method == Some(id) => {}
            Some(id) => {
                if let Some(mut c) = cand(id) {
                    if throws {
                        let all: Vec<MethodId> = list.iter().chain(overriders).copied().collect();
                        let all: Vec<Cand> = all.into_iter().filter_map(cand).collect();
                        c.thrown = self.merge_all_thrown(site_ty, &c, &all);
                    }
                    out[i] = c;
                }
            }
            None => {
                let mut rest = list.to_vec();
                let first = rest.remove(1);
                if let Some(mut first) = cand(first) {
                    first.unmerged = true;
                    out[i] = first;
                    for mut other in rest.into_iter().filter_map(cand) {
                        other.unmerged = true;
                        out.push(other);
                    }
                }
            }
        }
    }

    pub(crate) fn one_more_specific(
        &self,
        (owner1, params1): (ClassId, &[Type]),
        (owner2, params2): (ClassId, &[Type]),
    ) -> bool {
        let types = self.types();
        let sub = |a: &[Type], b: &[Type]| a.iter().zip(b).all(|(x, y)| types.is_subtype(x, y));
        params1 != params2
            && sub(params1, params2) != sub(params2, params1)
            && !types.is_subclass(owner1, owner2)
            && !types.is_subclass(owner2, owner1)
    }

    fn unrelated_abstract(
        &self,
        (new, new_type): (&MethodInfo, &merapi_types::MethodType),
        (old, old_type): (&Cand, &merapi_types::MethodType),
        class: ClassId,
    ) -> bool {
        new.flags.contains(Flags::ABSTRACT)
            && old.flags.contains(Flags::ABSTRACT)
            && !new_type.is_generic()
            && !old_type.is_generic()
            && self.one_more_specific((class, &new_type.params), (old.owner, &old_type.params))
    }

    fn interface_lookup(
        &self,
        site: ClassId,
    ) -> Option<(
        rustc_hash::FxHashSet<ClassId>,
        rustc_hash::FxHashSet<ClassId>,
    )> {
        let model = self.model();
        let mut abstract_ok = rustc_hash::FxHashSet::default();
        let mut default_ok = rustc_hash::FxHashSet::default();
        let mut phase_abstract = true;
        let chain = std::iter::once(site).chain(model.superclass_chain(site).ok()?);
        for class in chain {
            let info = model.complete(class).ok()?;
            if !info.flags.intersects(Flags(
                Flags::ABSTRACT.0 | Flags::INTERFACE.0 | Flags::ENUM.0,
            )) {
                phase_abstract = false;
            }
            for iface in info.interfaces.iter().filter_map(|t| t.class_id()) {
                let target = if phase_abstract {
                    &mut abstract_ok
                } else {
                    &mut default_ok
                };
                for c in model.self_and_supertypes(iface).unwrap_or_default() {
                    if self.types().is_interface(c) {
                        target.insert(c);
                    }
                }
            }
        }
        Some((abstract_ok, default_ok))
    }

    fn ecj_overridden_varargs(&self, site: ClassId, name: &str, cand: &Cand) -> Option<MethodId> {
        let types = self.types();
        if cand.varargs
            || !matches!(cand.params.last(), Some(Type::Array(_)))
            || types.is_interface(cand.owner)
        {
            return None;
        }
        let model = self.model();
        let own = model.method(cand.method?)?;
        let erased =
            |params: &[Type]| -> Vec<Type> { params.iter().map(|p| types.erasure(p)).collect() };
        let own = erased(&own.params);
        let (abstracts, defaults) = self.interface_lookup(site)?;
        let supertypes = model.self_and_supertypes(site).ok()?;
        supertypes
            .into_iter()
            .filter(|c| abstracts.contains(c) || defaults.contains(c) && self.declares_default(*c))
            .flat_map(|c| model.declared_methods(c, name).unwrap_or_default())
            .find(|id| {
                model.method(*id).is_some_and(|m| {
                    !types.is_subclass(cand.owner, id.class)
                        && m.is_varargs()
                        && !m.type_params.is_empty()
                        && !m.flags.contains(Flags::STATIC)
                        && erased(&m.params) == own
                })
            })
    }

    fn declares_default(&self, iface: ClassId) -> bool {
        self.model().complete(iface).is_ok_and(|info| {
            info.methods.iter().any(|m| {
                m.flags.contains(Flags::DEFAULT)
                    || !m.flags.intersects(Flags(
                        Flags::ABSTRACT.0 | Flags::STATIC.0 | Flags::PRIVATE.0,
                    )) && m.name.as_str() != "<clinit>"
            })
        })
    }

    pub(crate) fn limit_thrown_by_default(&self, cand: &mut Cand, other: &Cand) {
        let types = self.types();
        if cand.thrown.is_empty()
            || !cand.flags.contains(Flags::ABSTRACT)
            || other.flags.intersects(Flags(
                Flags::ABSTRACT.0 | Flags::STATIC.0 | Flags::PRIVATE.0,
            ))
            || types.is_interface(cand.owner)
            || !types.is_interface(other.owner)
            || cand.varargs != other.varargs
        {
            return;
        }
        let declared = |c: &Cand| c.method.and_then(|m| self.model().method(m));
        let (Some(a), Some(b)) = (declared(cand), declared(other)) else {
            return;
        };
        let same = |a: &[Type], b: &[Type]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| types.is_same_type(a, b))
        };
        let covered = |t: &Type| other.thrown.iter().any(|o| types.is_subtype(t, o));
        if a.type_params.is_empty()
            && b.type_params.is_empty()
            && types.is_same_type(&a.ret, &b.ret)
            && same(&a.params, &b.params)
            && same(&cand.params, &other.params)
            && !(self.syms().ecj && cand.thrown.iter().all(covered))
        {
            cand.thrown = self.merge_thrown(cand, other).into_boxed_slice();
        }
    }

    fn merge_intersection_thrown(
        &self,
        site_ty: &Type,
        site: ClassId,
        name: &str,
        out: &mut [Cand],
    ) {
        let components: Vec<Type> = match site_ty {
            Type::Intersection(i) => i.components.to_vec(),
            Type::TypeVar(v) => TypeOps::type_var_bounds(self.types(), *v),
            _ => return,
        };
        let model = self.model();
        let named = |t: &Type| {
            let class = self.types().erasure(t).class_id();
            class.map_or(Vec::new(), |c| {
                model.methods_named(c, name).unwrap_or_default().to_vec()
            })
        };
        let all: Vec<MethodId> = match components.len() {
            0 | 1 => Vec::new(),
            _ => components.iter().flat_map(named).collect(),
        };
        for component in components {
            let Some(c) = self.types().erasure(&component).class_id() else {
                continue;
            };
            if c == site {
                continue;
            }
            for id in model.methods_named(c, name).unwrap_or_default() {
                let Some(info) = model.method(id) else {
                    continue;
                };
                if !info.flags.contains(Flags::ABSTRACT) {
                    continue;
                }
                let erased: Vec<Type> = info
                    .params
                    .iter()
                    .map(|p| self.types().member_erasure(c, id.class, p))
                    .collect();
                for cand in out.iter_mut() {
                    let same = cand.flags.contains(Flags::ABSTRACT)
                        && cand.name == info.name
                        && cand.params.len() == erased.len()
                        && cand
                            .params
                            .iter()
                            .zip(&erased)
                            .all(|(a, b)| self.types().erasure(a) == *b);
                    if same
                        && !cand.thrown.is_empty()
                        && !all.iter().any(|&m| self.overrides_abstract(m, id))
                    {
                        let thrown: Vec<Type> = info
                            .throws
                            .iter()
                            .map(|t| self.types().member_type(&component, id.class, t))
                            .collect();
                        let merged = self.merge_thrown_of(cand, &thrown, Some(id));
                        cand.thrown = merged.into_boxed_slice();
                    }
                }
            }
        }
    }

    pub(crate) fn more_specific_return(&self, new: &Type, old: &Type) -> bool {
        let types = self.types();
        if !new.is_reference() || !old.is_reference() || types.is_same_type(new, old) {
            return false;
        }
        if types.is_subtype(new, old) {
            return !types.is_subtype(old, new);
        }
        if types.is_subtype(old, new) {
            return false;
        }
        let (en, eo) = (types.erasure(new), types.erasure(old));
        en != eo && types.is_subtype(&en, &eo)
    }

    pub(crate) fn merge_thrown(&self, winner: &Cand, other: &Cand) -> Vec<Type> {
        self.merge_thrown_of(winner, &other.thrown, other.method)
    }

    pub(crate) fn merge_all_thrown(&self, site: &Type, c: &Cand, all: &[Cand]) -> Box<[Type]> {
        let ids: Vec<MethodId> = all.iter().filter_map(|c| c.method).collect();
        let kept: Vec<MethodId> = ids
            .iter()
            .filter(|&&id| !ids.iter().any(|&m| self.overrides_abstract(m, id)))
            .copied()
            .collect();
        let chosen = match self.cx.sources.options.ecj.active {
            true => &ids,
            false => &kept,
        };
        let merged = self
            .types()
            .mt
            .and_then(|mt| mt.merged_abstract(chosen, site));
        let winner = all.iter().find(|x| merged.is_some() && x.method == merged);
        let mut out = winner.unwrap_or(c).clone();
        for other in all {
            if other.method != out.method && other.method.is_some_and(|id| kept.contains(&id)) {
                out.thrown = self.merge_thrown(&out, other).into_boxed_slice();
            }
        }
        self.adapted_thrown(&out.thrown, out.method, c.method)
            .into_owned()
            .into_boxed_slice()
    }

    pub(crate) fn overrides_abstract(&self, m: MethodId, other: MethodId) -> bool {
        m.class != other.class
            && self.types().is_subclass(m.class, other.class)
            && self
                .types()
                .mt
                .is_some_and(|mt| mt.overrides(m, other, m.class, false))
    }

    fn merge_thrown_of(&self, winner: &Cand, thrown: &[Type], from: Option<MethodId>) -> Vec<Type> {
        let other = self.adapted_thrown(thrown, from, winner.method);
        let info = winner.method.and_then(|m| self.model().method(m));
        if self.cx.sources.options.ecj.active
            && !other.is_empty()
            && let Some(info) = info.filter(|info| !info.type_params.is_empty())
        {
            let open = |t: &Type| crate::generics::mentions(t, &info.type_params);
            if winner.thrown.iter().chain(other.iter()).any(open) {
                return winner.thrown.to_vec();
            }
        }
        self.intersect_thrown(&winner.thrown, &other)
    }

    pub(crate) fn adapted_thrown<'t>(
        &self,
        thrown: &'t [Type],
        from: Option<MethodId>,
        to: Option<MethodId>,
    ) -> std::borrow::Cow<'t, [Type]> {
        let info = |m: Option<MethodId>| {
            m.filter(|_| from != to)
                .and_then(|m| self.model().method(m))
        };
        let (Some(from), Some(to)) = (info(from), info(to)) else {
            return thrown.into();
        };
        if thrown.is_empty() || from.type_params.is_empty() {
            return thrown.into();
        }
        let types = self.types();
        if from.type_params.len() != to.type_params.len() {
            return thrown.iter().map(|t| types.erasure(t)).collect();
        }
        let vars: Vec<Type> = to.type_params.iter().map(|&v| Type::TypeVar(v)).collect();
        thrown
            .iter()
            .map(|t| TypeOps::subst(types, t, &from.type_params, &vars))
            .collect()
    }

    pub(crate) fn intersect_thrown(&self, a: &[Type], b: &[Type]) -> Vec<Type> {
        let types = self.types();
        let subset = |t: &Type, ts: &[Type]| ts.iter().any(|s| types.is_subtype(t, s));
        let mut out: Vec<Type> = Vec::new();
        for (x, y) in [(a, b), (b, a)] {
            for t in x {
                if subset(t, y) && !subset(t, &out) {
                    out.retain(|o| !types.is_subtype(o, t));
                    out.insert(0, t.clone());
                }
            }
        }
        out
    }

    pub fn ctor_candidates(
        &self,
        site_ty: &Type,
        class: ClassId,
        targs: Option<&[Type]>,
    ) -> (CandidateVec, Option<HiddenCands>) {
        self.ctor_candidates_for(site_ty, class, targs, true)
    }

    pub(crate) fn ctor_candidates_for(
        &self,
        site_ty: &Type,
        class: ClassId,
        targs: Option<&[Type]>,
        cache: bool,
    ) -> (CandidateVec, Option<HiddenCands>) {
        if !cache {
            let (cands, hidden, _) = self.ctor_candidates_uncached(site_ty, class, targs);
            return (CandidateVec(Rc::new(cands)), hidden);
        }
        let sym = ctor_symbol();
        let targs_key = targs.map(<[Type]>::to_vec);
        let plain = match site_ty {
            Type::Class(c) if c.args.is_empty() && c.outer.is_none() => Some(c.class),
            _ => None,
        };
        if let Some(plain) = plain {
            let key = (plain, class, sym, targs_key, self.select_super);
            if let Some(found) = self.cx.candidates.borrow().plain.get(&key) {
                return (
                    CandidateVec(found.0.clone()),
                    found.1.as_ref().map(|h| (**h).clone()),
                );
            }
            let (cands, hidden, complete) = self.ctor_candidates_uncached(site_ty, class, targs);
            let cacheable = complete
                && !crate::enter::is_bad_class_file(self.model(), class)
                && !crate::enter::is_erroneous_type(self.model(), site_ty)
                && !targs.is_some_and(|ts| {
                    ts.iter()
                        .any(|t| crate::enter::is_erroneous_type(self.model(), t))
                });
            if !cacheable {
                return (CandidateVec(Rc::new(cands)), hidden);
            }
            let found = (Rc::new(cands), hidden.map(Rc::new));
            self.cx
                .candidates
                .borrow_mut()
                .plain
                .insert(key, found.clone());
            return (
                CandidateVec(found.0),
                found.1.as_ref().map(|h| (**h).clone()),
            );
        }
        let key = (site_ty.clone(), class, sym, targs_key, self.select_super);
        if let Some(found) = self.cx.candidates.borrow().full.get(&key) {
            return (
                CandidateVec(found.0.clone()),
                found.1.as_ref().map(|h| (**h).clone()),
            );
        }
        let (cands, hidden, complete) = self.ctor_candidates_uncached(site_ty, class, targs);
        let cacheable = complete
            && !crate::enter::is_bad_class_file(self.model(), class)
            && !crate::enter::is_erroneous_type(self.model(), site_ty)
            && !targs.is_some_and(|ts| {
                ts.iter()
                    .any(|t| crate::enter::is_erroneous_type(self.model(), t))
            });
        if !cacheable {
            return (CandidateVec(Rc::new(cands)), hidden);
        }
        let found = (Rc::new(cands), hidden.map(Rc::new));
        self.cx
            .candidates
            .borrow_mut()
            .full
            .insert(key, found.clone());
        (
            CandidateVec(found.0),
            found.1.as_ref().map(|h| (**h).clone()),
        )
    }

    fn ctor_candidates_uncached(
        &self,
        site_ty: &Type,
        class: ClassId,
        targs: Option<&[Type]>,
    ) -> (Vec<Cand>, Option<HiddenCands>, bool) {
        let model = self.model();
        let mut out = Vec::new();
        let mut hidden_flags: Option<Flags> = None;
        let mut ecj_first: Option<Cand> = None;
        let mut diag: Vec<Cand> = Vec::new();
        let mut diag_active = false;
        let ids = match model.declared_methods(class, "<init>") {
            Ok(ids) => ids,
            Err(_) => return (out, None, false),
        };
        for id in ids {
            let Some(info) = model.method(id) else {
                continue;
            };
            if info.flags.contains(Flags::SYNTHETIC) {
                continue;
            }
            let accessible = self.accessible(class, info.flags, class);
            if !accessible {
                if !diag_active && !self.cx.sources.options.ecj.active {
                    diag = out.to_vec();
                    diag_active = true;
                }
                hidden_flags = hidden_flags.or(Some(info.flags));
                if ecj_first.is_none() && self.cx.sources.options.ecj.active {
                    let mut cand = self.member_cand(site_ty, class, info, targs);
                    cand.method = Some(id);
                    ecj_first = Some(cand);
                }
                if diag_active {
                    let mut cand = self.member_cand(site_ty, class, info, targs);
                    cand.method = Some(id);
                    cand.inaccessible = true;
                    diag.push(cand);
                }
                continue;
            }
            let mut cand = self.member_cand(site_ty, class, info, targs);
            cand.method = Some(id);
            if diag_active {
                diag.push(cand.clone());
            }
            out.push(cand);
        }
        let hidden = hidden_flags.map(|flags| HiddenCands {
            flags,
            cands: diag,
            ecj_first,
        });
        (out, hidden, true)
    }

    pub fn unboxed(&self, ty: &Type) -> Option<PrimitiveType> {
        match ty {
            Type::Class(_) => self.syms().unboxed(ty),
            Type::TypeVar(_) | Type::Wildcard(_) | Type::Captured(_) | Type::Intersection(_) => {
                let erased = self.types().erasure(&self.types().upper_bound(ty));
                self.syms().unboxed(&erased)
            }
            _ => None,
        }
    }

    pub fn compatible(&self, arg: &Expr, param: &Type, loose: bool) -> bool {
        match (&arg.ty, param) {
            (Type::Error, _) | (_, Type::Error) => return true,
            (Type::Primitive(a), Type::Primitive(b)) => return prim_widens(*a, *b),
            _ => {}
        }
        let syms = self.syms();
        if !matches!(arg.ty, Type::Void) && arg.ty == *param {
            return true;
        }
        let owned_s;
        let owned_t;
        let (arg_ty, param_ty) = if crate::enter::mentions_unresolved_class(self.model(), &arg.ty)
            || crate::enter::mentions_unresolved_class(self.model(), param)
        {
            if !self.syms().ecj && distinct_primitive_arrays(&arg.ty, param) {
                return false;
            }
            owned_s = crate::enter::unresolved_to_error(self.model(), &arg.ty);
            owned_t = crate::enter::unresolved_to_error(self.model(), param);
            (&owned_s, &owned_t)
        } else {
            (&arg.ty, param)
        };
        match (arg_ty, param_ty) {
            (Type::Error, _) | (_, Type::Error) => true,
            (Type::Primitive(a), Type::Primitive(b)) => prim_widens(*a, *b),
            (Type::Primitive(a), t) => loose && self.types().is_subtype(&syms.boxed(*a), t),
            (s, Type::Primitive(b)) => loose && self.unboxed(s).is_some_and(|a| prim_widens(a, *b)),
            (Type::Void, _) => false,
            (s, t) => self.types().is_subtype_unchecked(s, t) != Conversion::No,
        }
    }

    pub(crate) fn ecj_expr_captures(e: &Expr) -> bool {
        matches!(
            e.kind,
            ExprKind::Local(_)
                | ExprKind::Field { .. }
                | ExprKind::StaticField { .. }
                | ExprKind::Invoke { .. }
                | ExprKind::ArrayElement { .. }
                | ExprKind::CheckCast(_)
        )
    }

    pub(crate) fn ecj_inapplicable_texts(
        &self,
        owner: ClassId,
        params: &[Type],
        varargs: bool,
        args: &[Expr],
        cargs: Option<&crate::infer::CallArgs>,
    ) -> (String, String, String) {
        let site = self
            .ecj_site
            .clone()
            .unwrap_or_else(|| self.types().this_type(owner));
        let site = self.ecj_direct_capture(&site);
        let owner_ty = self
            .types()
            .as_super(&site, owner)
            .unwrap_or_else(|| Type::class(owner));
        let mut captures = 0u32;
        let mut seen = Vec::new();
        let owner_shown = self.ecj_render_type_into(&owner_ty, &mut captures, &mut seen);
        let mut required: Vec<String> = params
            .iter()
            .map(|p| self.ecj_render_type_into(p, &mut captures, &mut seen))
            .collect();
        if varargs
            && let Some(last) = required.last_mut()
            && let Some(base) = last.strip_suffix("[]")
        {
            *last = format!("{base}...");
        }
        let found: Vec<String> = args
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let inferred = i < params.len() || varargs;
                if let Some(text) = cargs.and_then(|c| c.ecj_poly_text(i, inferred, &a.ty)) {
                    return text;
                }
                let ty = if Self::ecj_expr_captures(a) {
                    self.ecj_direct_capture(&a.ty)
                } else {
                    a.ty.clone()
                };
                let mut seen = Vec::new();
                self.ecj_render_type_into(&ty, &mut captures, &mut seen)
            })
            .collect();
        (owner_shown, required.join(", "), found.join(", "))
    }

    pub(crate) fn ecj_best_guess(cands: &[&Cand], args: &[Type]) -> usize {
        let mut best_matches: i64 = -1;
        let mut best = 0usize;
        for (i, c) in cands.iter().enumerate() {
            let params = &c.params;
            let mut matches = 0i64;
            for (a, arg) in args.iter().enumerate() {
                let from = a.saturating_sub(1);
                if (from..params.len().min(a + 1)).any(|p| params[p] == *arg) {
                    matches += 1;
                }
            }
            if matches < best_matches {
                continue;
            }
            if matches == best_matches {
                let diff = |len: usize| {
                    if len < args.len() {
                        2 * (args.len() - len)
                    } else {
                        len - args.len()
                    }
                };
                if diff(params.len()) >= diff(cands[best].params.len()) {
                    continue;
                }
            }
            best_matches = matches;
            best = i;
        }
        best
    }

    pub(crate) fn ecj_hidden_applies(
        &self,
        hidden: Option<&HiddenCands>,
        cands: &[Cand],
        args: &[Expr],
    ) -> Option<Cand> {
        let first = hidden?.ecj_first.as_ref()?;
        if (1..=3).any(|p| cands.iter().any(|c| self.applicable(c, args, p))) {
            return None;
        }
        (1..=3)
            .any(|p| self.applicable(first, args, p))
            .then(|| first.clone())
    }

    fn applicable(&self, c: &Cand, args: &[Expr], phase: u8) -> bool {
        if c.bad_type_args.is_some() {
            return false;
        }
        match phase {
            1 | 2 => {
                c.params.len() == args.len()
                    && args
                        .iter()
                        .zip(c.params.iter())
                        .all(|(a, p)| self.compatible(a, p, phase == 2))
            }
            _ => {
                c.varargs
                    && args.len() + 1 >= c.params.len()
                    && args.iter().enumerate().all(|(i, a)| {
                        c.vararg_param_ref(i)
                            .is_none_or(|p| self.compatible(a, p, true))
                    })
            }
        }
    }

    fn more_specific(&self, m1: &Cand, m2: &Cand, phase: u8, k: usize) -> bool {
        let types = self.types();
        let ecj = self.syms().ecj;
        fn lower(t: &Type, ecj: bool) -> std::borrow::Cow<'_, Type> {
            if ecj || !matches!(t, Type::Captured(_)) {
                return std::borrow::Cow::Borrowed(t);
            }
            let mut t = t.clone();
            while let Type::Captured(c) = &t {
                t = c.lower.clone();
            }
            std::borrow::Cow::Owned(t)
        }
        let same_erasure = ecj
            && m1.params.len() == m2.params.len()
            && m1
                .params
                .iter()
                .zip(m2.params.iter())
                .all(|(a, b)| types.is_same_type(&types.erasure(a), &types.erasure(b)));
        let is_subtype = |a: &Type, b: &Type| {
            types.is_subtype(&lower(a, ecj), b)
                || ecj && !same_erasure && types.is_subtype_unchecked(a, b) == Conversion::Ok
        };
        let subtype =
            |a: &Cand, b: &Cand, i: usize| match (a.vararg_param_ref(i), b.vararg_param_ref(i)) {
                (Some(a), Some(b)) => is_subtype(a, b),
                _ => true,
            };
        if phase < 3 {
            return m1.params.len() == m2.params.len()
                && m1
                    .params
                    .iter()
                    .zip(m2.params.iter())
                    .all(|(a, b)| is_subtype(a, b));
        }
        let ok = (0..k).all(|i| subtype(m1, m2, i));
        if ecj && !m2.infer {
            return ok
                && match (m1.vararg_param_ref(k), m2.vararg_param_ref(k)) {
                    (Some(a), Some(b)) => types.is_same_type(a, b) || !types.is_subtype(b, a),
                    _ => true,
                };
        }
        let length = match ecj {
            true => k + usize::from(m2.params.len() == k + 1),
            false => m1.params.len().max(m2.params.len()),
        };
        ok && (k..length).all(|i| subtype(m1, m2, i))
    }

    pub(crate) fn same_declared_params(&self, site: &Type, a: &Cand, b: &Cand) -> bool {
        let types = self.types();
        let declared = |c: &Cand| -> Option<Vec<Type>> {
            let info = self.model().method(c.method?)?;
            let member = |p| types.erasure(&types.member_type(site, c.owner, p));
            Some(info.params.iter().map(member).collect())
        };
        declared(a) == declared(b)
    }

    pub(crate) fn compares_declared(&self, cands: &[Cand], targs: &[Type], args: &[Expr]) -> bool {
        let erroneous = |t: &Type| crate::enter::is_erroneous_type(self.model(), t);
        self.compares_type_params(cands)
            && (!self.syms().ecj
                || !targs.iter().any(erroneous)
                    && !matches!(self.select(cands, args), Selection::None))
    }

    pub(crate) fn compares_type_params(&self, cands: &[Cand]) -> bool {
        let generic = |c: &Cand| {
            let info = c.method.and_then(|m| self.model().method(m));
            info.is_some_and(|info| !info.type_params.is_empty())
        };
        cands.len() > 1 && cands.iter().any(generic)
    }

    pub fn select(&self, cands: &[Cand], args: &[Expr]) -> Selection {
        let k = args.len();
        if cands.len() == 1 {
            for phase in 1..=3u8 {
                if self.applicable(&cands[0], args, phase) {
                    return Selection::Found(0, phase);
                }
            }
            return Selection::None;
        }
        let mut inline = [0usize; 8];
        let mut heap = Vec::new();
        for phase in 1..=3u8 {
            let mut len = 0usize;
            let applicable: &mut [usize] = if cands.len() <= inline.len() {
                &mut inline[..cands.len()]
            } else {
                heap.clear();
                heap.resize(cands.len(), 0);
                &mut heap
            };
            for (i, c) in cands.iter().enumerate() {
                if self.applicable(c, args, phase) {
                    applicable[len] = i;
                    len += 1;
                }
            }
            if len == 0 {
                continue;
            }
            if len == 1 {
                return Selection::Found(applicable[0], phase);
            }
            let applicable = &mut applicable[..len];
            sort_scope_order(cands, applicable);
            if phase == 3
                && self.syms().ecj
                && let Some(winner) = self.ecj_varargs_winner(cands, applicable, k)
            {
                return Selection::Found(winner, phase);
            }
            let mut best: Option<Pick> = None;
            for &m in applicable.iter() {
                best = Some(match best {
                    None => Pick::Found(m),
                    Some(Pick::Found(b)) => self.pick_pair(cands, m, b, phase, k),
                    Some(Pick::Ambiguous(mut list)) => {
                        let mut m_more = true;
                        let mut all_more = true;
                        for &s in &list {
                            let r = self.pick_pair(cands, m, s, phase, k);
                            m_more &= r == Pick::Found(m);
                            all_more &= r == Pick::Found(s);
                        }
                        if m_more {
                            Pick::Found(m)
                        } else {
                            if !all_more && !list.contains(&m) {
                                list.insert(0, m);
                            }
                            Pick::Ambiguous(list)
                        }
                    }
                });
            }
            return match best {
                Some(Pick::Ambiguous(list)) if list.len() >= 2 => {
                    let n = list.len();
                    Selection::Ambiguous(list[n - 1], list[n - 2])
                }
                Some(Pick::Ambiguous(list)) => Selection::Found(list[0], phase),
                Some(Pick::Found(i)) => Selection::Found(i, phase),
                None => Selection::None,
            };
        }
        Selection::None
    }

    fn ecj_varargs_winner(&self, cands: &[Cand], applicable: &[usize], k: usize) -> Option<usize> {
        let types = self.types().mt?;
        let overridden = |o: usize| {
            applicable.iter().any(|&m| {
                let methods = cands[m].method.zip(cands[o].method);
                methods.is_some_and(|(by, method)| {
                    self.ecj_param_subsignature(by, method) || self.ecj_raw_parameters(by, method)
                })
            })
        };
        let visible = applicable.iter().copied().filter(|&o| !overridden(o));
        let applicable: Vec<usize> = visible.collect();
        let beats = |m: usize, o: usize| m == o || self.more_specific(&cands[m], &cands[o], 3, k);
        let winners: Vec<usize> = applicable
            .iter()
            .copied()
            .filter(|&m| applicable.iter().all(|&o| beats(m, o)))
            .collect();
        if let [only] = winners[..] {
            return Some(only);
        }
        let known = winners
            .iter()
            .map(|&w| Some((cands[w].method?, cands[w].params.to_vec())));
        let winner = types.ecj_inherited_winner(&known.collect::<Option<Vec<_>>>()?)?;
        winners
            .into_iter()
            .find(|&w| cands[w].method == Some(winner))
    }

    fn ecj_raw_parameters(&self, method: MethodId, inherited: MethodId) -> bool {
        let Some(types) = self.types().mt else {
            return false;
        };
        if method.class == inherited.class
            || !self.types().is_subclass(method.class, inherited.class)
            || !self.method_tvars(Some(method)).is_empty()
        {
            return false;
        }
        fn leaf(t: &Type) -> &Type {
            match t {
                Type::Array(e) => leaf(e),
                _ => t,
            }
        }
        let site = types.declared_type(method.class);
        let own = types.method_type(&site, method);
        let other = types.method_type(&site, inherited);
        own.params.len() == other.params.len()
            && own.params.iter().zip(&other.params).all(|(a, b)| {
                types.is_same_type(a, b) && !types.is_parameterized(leaf(a))
                    || types.is_same_type(a, &types.erasure(b))
            })
    }

    fn ecj_has_generic_parameter(&self, m: MethodId) -> bool {
        let Some(mt) = self.types().mt else {
            return false;
        };
        let Some(d) = mt.declared_method_type(m) else {
            return false;
        };
        fn leaf(t: &Type) -> &Type {
            match t {
                Type::Array(e) => leaf(e),
                _ => t,
            }
        }
        fn has_params(t: &Type) -> bool {
            match t {
                Type::Class(c) => !c.args.is_empty() || c.outer.as_ref().is_some_and(has_params),
                _ => false,
            }
        }
        let generic = |t: &Type| match leaf(t) {
            Type::TypeVar(_) => true,
            t @ Type::Class(_) => has_params(t),
            _ => false,
        };
        let sig = !d.tvars.is_empty()
            || d.params.iter().any(generic)
            || generic(&d.ret)
            || d.throws.iter().any(generic);
        sig && d.params.iter().any(generic)
    }

    fn ecj_raw_argument(&self, t: &Type) -> Type {
        let types = self.types();
        let Some(mt) = types.mt else {
            return t.clone();
        };
        if let Type::TypeVar(v) = t {
            let bounds = mt.type_var_bounds(*v);
            if bounds.len() > 1 {
                let components: Vec<Type> =
                    bounds.iter().map(|b| self.ecj_raw_argument(b)).collect();
                return mt.make_intersection(components);
            }
            if let Some(first) = bounds.first() {
                return self.ecj_raw_argument(first);
            }
        }
        mt.erasure(t)
    }

    fn ecj_param_subsignature(&self, method: MethodId, inherited: MethodId) -> bool {
        let Some(mt) = self.types().mt else {
            return false;
        };
        let model = self.model();
        let (Some(minfo), Some(iinfo)) = (model.method(method), model.method(inherited)) else {
            return false;
        };
        if minfo.name != iinfo.name || minfo.params.len() != iinfo.params.len() {
            return false;
        }
        if method.class == inherited.class
            || !self.types().is_subclass(method.class, inherited.class)
        {
            return false;
        }
        let site = mt.declared_type(method.class);
        let msig = mt.method_type(&site, method);
        let isig = mt.method_type(&site, inherited);
        let itv = &isig.tvars;
        let ctv = &msig.tvars;
        let sub_params: Box<[Type]>;
        let pgen: bool;
        if itv.is_empty() {
            sub_params = isig.params.clone();
            pgen = false;
        } else if ctv.is_empty() {
            let from = isig.tvar_types();
            let to: Vec<Type> = itv
                .iter()
                .map(|&v| self.ecj_raw_argument(&Type::TypeVar(v)))
                .collect();
            sub_params = isig
                .params
                .iter()
                .map(|p| mt.subst(p, &from, &to))
                .collect();
            pgen = true;
        } else if ctv.len() != itv.len() {
            sub_params = isig.params.clone();
            pgen = false;
        } else {
            let from = isig.tvar_types();
            let to = msig.tvar_types();
            let object = mt.object_type();
            let mut bounds_ok = true;
            for i in 0..itv.len() {
                let ib: Vec<Type> = mt
                    .tvar_bounds_in(&isig, i)
                    .into_iter()
                    .map(|b| mt.subst(&b, &from, &to))
                    .collect();
                let cb = mt.tvar_bounds_in(&msig, i);
                let first_kind = |b: &Type| match b {
                    Type::Class(c) => Some(self.types().is_interface(c.class)),
                    _ => None,
                };
                if let (Some(a), Some(b)) = (
                    ib.first().and_then(first_kind),
                    cb.first().and_then(first_kind),
                ) && a != b
                {
                    bounds_ok = false;
                    break;
                }
                let ib: Vec<Type> = ib.into_iter().filter(|t| *t != object).collect();
                let cb: Vec<Type> = cb.into_iter().filter(|t| *t != object).collect();
                if ib.len() != cb.len()
                    || !ib.iter().all(|x| cb.iter().any(|y| mt.is_same_type(x, y)))
                {
                    bounds_ok = false;
                    break;
                }
            }
            if bounds_ok {
                sub_params = isig
                    .params
                    .iter()
                    .map(|p| mt.subst(p, &from, &to))
                    .collect();
                pgen = true;
            } else {
                sub_params = isig.params.clone();
                pgen = false;
            }
        }
        let params_equal = msig.params.len() == sub_params.len()
            && msig
                .params
                .iter()
                .zip(sub_params.iter())
                .all(|(a, b)| mt.is_same_type(a, b));
        if !params_equal {
            if !itv.is_empty()
                && !self.types().type_params(inherited.class).is_empty()
                && isig.params != iinfo.params
            {
                let erasures_equal = msig.params.len() == sub_params.len()
                    && msig
                        .params
                        .iter()
                        .zip(sub_params.iter())
                        .all(|(a, b)| mt.is_same_type(&mt.erasure(a), &mt.erasure(b)));
                if erasures_equal {
                    return ctv.is_empty() && !self.ecj_has_generic_parameter(method);
                }
            }
            return false;
        }
        if pgen {
            if !ctv.is_empty() {
                return true;
            }
            return !self.ecj_has_generic_parameter(method);
        }
        ctv.is_empty()
    }

    fn same_declared_erasure(&self, a: &Cand, b: &Cand) -> bool {
        let model = self.model();
        let (Some(x), Some(y)) = (
            a.method.and_then(|m| model.method(m)),
            b.method.and_then(|m| model.method(m)),
        ) else {
            return true;
        };
        let types = self.types();
        x.params.len() == y.params.len()
            && x.params
                .iter()
                .zip(y.params.iter())
                .all(|(p, q)| types.is_same_type(&types.erasure(p), &types.erasure(q)))
    }

    pub(crate) fn source_declared(&self, c: &Cand) -> bool {
        !self.cx.sources.options.ecj.active
            && c.method.is_some()
            && matches!(
                self.model().source(c.owner),
                merapi_model::ClassSource::Source(_)
            )
    }

    fn erroneous_scalar_formal(&self, c: &Cand) -> bool {
        self.erroneous_formal(c, false)
    }

    fn erroneous_formal(&self, c: &Cand, allow_varargs: bool) -> bool {
        if self.cx.sources.options.ecj.active {
            return false;
        }
        let erroneous_param = |p: &Type| {
            matches!(p, Type::Error)
                || matches!(p, Type::Class(c) if c.args.is_empty() && crate::enter::is_erroneous_class(self.model(), c.class))
        };
        let any_erroneous = |p: &Type| {
            erroneous_param(p)
                || (allow_varargs && matches!(p, Type::Array(e) if erroneous_param(e)))
        };
        if !c.params.iter().any(any_erroneous) {
            return false;
        }
        let Some(method) = c.method else {
            return false;
        };
        let Some(owner) = self.cx.sources.class_index(c.owner) else {
            return false;
        };
        let Some(header) = self.cx.sources.header(self.model(), owner) else {
            return false;
        };
        let Some(crate::enter::MethodSource::Declared { member }) =
            header.methods.get(method.index as usize)
        else {
            return false;
        };
        let Some(decl) = self.cx.sources.member(owner, *member) else {
            return false;
        };
        let list = match decl {
            ast::Member::MethodDecl(d) => d.parameters(),
            ast::Member::ConstructorDecl(d) => d.parameters(),
            _ => None,
        };
        let Some(list) = list else {
            return false;
        };
        let mut any = false;
        for (i, p) in list.params().enumerate() {
            let param_erroneous = c.params.get(i).is_some_and(|param| {
                erroneous_param(param)
                    || (allow_varargs
                        && p.is_varargs()
                        && matches!(param, Type::Array(e) if erroneous_param(e)))
            });
            if !param_erroneous {
                continue;
            }
            if p.is_varargs() && !allow_varargs {
                return false;
            }
            let bad_class = matches!(
                c.params.get(i),
                Some(Type::Class(c))
                    if c.args.is_empty()
                        && crate::enter::is_erroneous_class(self.model(), c.class)
            ) || (allow_varargs
                && matches!(c.params.get(i), Some(Type::Array(e)) if erroneous_param(e)));
            let simple = if bad_class {
                matches!(p.ty(), Some(ast::Type::ClassType(_)))
            } else {
                match p.ty() {
                    Some(ast::Type::ClassType(ct)) => {
                        ct.type_arguments().is_none()
                            && ct.qualifier().is_none_or(|q| q.type_arguments().is_none())
                    }
                    _ => false,
                }
            };
            if !simple {
                return false;
            }
            any = true;
        }
        any
    }

    fn erroneous_at(&self, t: &Type) -> bool {
        matches!(t, Type::Error)
            || matches!(t, Type::Class(c) if c.args.is_empty() && crate::enter::is_erroneous_class(self.model(), c.class))
    }

    pub(crate) fn source_erroneous_applicable(&self, cands: &[Cand], args: &[Expr]) -> bool {
        if self.cx.sources.options.ecj.active {
            return false;
        }
        cands.iter().any(|c| {
            if c.inaccessible || c.bad_type_args.is_some() || !self.erroneous_formal(c, true) {
                return false;
            }
            let arity = if c.varargs {
                !c.params.is_empty() && args.len() + 1 >= c.params.len()
            } else {
                c.params.len() == args.len()
            };
            arity
                && args.iter().enumerate().all(|(i, a)| {
                    let formal = if c.varargs {
                        c.vararg_param(i)
                    } else {
                        c.params[i].clone()
                    };
                    self.erroneous_at(&formal) || self.compatible(a, &formal, true)
                })
        })
    }

    fn err_applicable_in_phase(&self, c: &Cand, args: &[Expr], phase: u8) -> bool {
        if c.inaccessible || c.bad_type_args.is_some() || !self.erroneous_formal(c, true) {
            return false;
        }
        match phase {
            1 | 2 => {
                c.params.len() == args.len()
                    && args
                        .iter()
                        .zip(c.params.iter())
                        .all(|(a, p)| self.erroneous_at(p) || self.compatible(a, p, phase == 2))
            }
            _ => {
                c.varargs
                    && !c.params.is_empty()
                    && args.len() + 1 >= c.params.len()
                    && args.iter().enumerate().all(|(i, a)| {
                        let formal = c.vararg_param(i);
                        self.erroneous_at(&formal) || self.compatible(a, &formal, true)
                    })
            }
        }
    }

    fn erroneous_more_specific(&self, a: &Cand, b: &Cand, phase: u8, k: usize) -> bool {
        let types = self.types();
        let lower = |mut t: Type| {
            while let Type::Captured(c) = &t {
                t = c.lower.clone();
            }
            t
        };
        let subtype_or_erroneous = |x: &Type, y: &Type| {
            self.erroneous_at(x) || self.erroneous_at(y) || types.is_subtype(&lower(x.clone()), y)
        };
        if phase < 3 {
            a.params.len() == b.params.len()
                && a.params
                    .iter()
                    .zip(b.params.iter())
                    .all(|(x, y)| subtype_or_erroneous(x, y))
        } else {
            let ok = (0..k).all(|i| subtype_or_erroneous(&a.vararg_param(i), &b.vararg_param(i)));
            if b.params.len() == k + 1 {
                ok && subtype_or_erroneous(&a.vararg_param(k), &b.vararg_param(k))
            } else {
                ok
            }
        }
    }

    pub(crate) fn source_erroneous_ambiguous(
        &self,
        cands: &[Cand],
        args: &[Expr],
    ) -> Option<(usize, usize, u8)> {
        if self.cx.sources.options.ecj.active {
            return None;
        }
        let phase = (1..=3).find(|&p| {
            cands
                .iter()
                .any(|c| self.err_applicable_in_phase(c, args, p))
        })?;
        let applicable: Vec<usize> = (0..cands.len())
            .filter(|&i| self.err_applicable_in_phase(&cands[i], args, phase))
            .collect();
        if applicable.len() < 2 {
            return None;
        }
        let k = args.len();
        let pair = |m1: usize, m2: usize| -> Pick {
            let a_more = self.erroneous_more_specific(&cands[m1], &cands[m2], phase, k);
            let b_more = self.erroneous_more_specific(&cands[m2], &cands[m1], phase, k);
            if a_more && !b_more {
                Pick::Found(m1)
            } else if b_more && !a_more {
                Pick::Found(m2)
            } else {
                ambiguity(cands, m1, m2)
            }
        };
        let mut best: Option<Pick> = None;
        for m in scope_order(cands, &applicable) {
            best = Some(match best {
                None => Pick::Found(m),
                Some(Pick::Found(b)) => pair(m, b),
                Some(Pick::Ambiguous(mut list)) => {
                    let mut m_more = true;
                    let mut all_more = true;
                    for &s in &list {
                        let r = pair(m, s);
                        m_more &= r == Pick::Found(m);
                        all_more &= r == Pick::Found(s);
                    }
                    if m_more {
                        Pick::Found(m)
                    } else {
                        if !all_more && !list.contains(&m) {
                            list.insert(0, m);
                        }
                        Pick::Ambiguous(list)
                    }
                }
            });
        }
        match best {
            Some(Pick::Ambiguous(list)) if list.len() >= 2 => {
                let n = list.len();
                Some((list[n - 1], list[n - 2], phase))
            }
            _ => None,
        }
    }

    pub(crate) fn clean_beats_erroneous(&self, cands: &[Cand], args: &[Expr], phase: u8) -> bool {
        if self.cx.sources.options.ecj.active {
            return false;
        }
        let err_indices: Vec<usize> = (0..cands.len())
            .filter(|&i| self.err_applicable_in_phase(&cands[i], args, phase))
            .collect();
        if err_indices.is_empty() {
            return false;
        }
        let k = args.len();
        cands.iter().any(|c| {
            if c.inaccessible || c.bad_type_args.is_some() || self.erroneous_formal(c, true) {
                return false;
            }
            (1..=phase).any(|p| self.applicable(c, args, p))
                && err_indices.iter().all(|&ei| {
                    self.erroneous_more_specific(c, &cands[ei], phase, k)
                        && !self.erroneous_more_specific(&cands[ei], c, phase, k)
                })
        })
    }

    fn pick_pair(&self, cands: &[Cand], m1: usize, m2: usize, phase: u8, k: usize) -> Pick {
        if m1 == m2 {
            return Pick::Found(m1);
        }
        let e1 = self.erroneous_scalar_formal(&cands[m1]);
        let e2 = self.erroneous_scalar_formal(&cands[m2]);
        if e1 != e2 {
            return Pick::Found(if e1 { m2 } else { m1 });
        }
        let m1_more = self.more_specific(&cands[m1], &cands[m2], phase, k);
        let m2_more = self.more_specific(&cands[m2], &cands[m1], phase, k);
        if m1_more && m2_more {
            let (a, b) = (&cands[m1], &cands[m2]);
            let types = self.types();
            let ecj = self.cx.sources.options.ecj.active;
            let erased =
                |c: &Cand| -> Vec<Type> { c.params.iter().map(|p| types.erasure(p)).collect() };
            if ecj {
                if let (Some(am), Some(bm)) = (a.method, b.method) {
                    let ab = self.ecj_param_subsignature(am, bm);
                    let ba = self.ecj_param_subsignature(bm, am);
                    if ab && !ba {
                        return Pick::Found(m1);
                    }
                    if ba && !ab {
                        return Pick::Found(m2);
                    }
                    let concrete = |c: &Cand| !c.flags.contains(Flags::ABSTRACT);
                    if let Some(mt) = types.mt
                        && a.owner != b.owner
                        && concrete(a)
                        && concrete(b)
                    {
                        let mut both = [(am, a.params.to_vec()), (bm, b.params.to_vec())];
                        if m2 < m1 {
                            both.swap(0, 1);
                        }
                        if let Some(winner) = mt.ecj_inherited_winner(&both) {
                            return Pick::Found(if winner == am { m1 } else { m2 });
                        }
                    }
                }
                let site_parameterized = matches!(
                    &self.ecj_site,
                    Some(Type::Class(c)) if !c.args.is_empty()
                );
                if a.owner == b.owner && a.params == b.params && !site_parameterized {
                    let ai = a.method.map_or(u32::MAX, |m| m.index);
                    let bi = b.method.map_or(u32::MAX, |m| m.index);
                    if ai != bi {
                        return Pick::Found(if ai < bi { m1 } else { m2 });
                    }
                }
            }
            if a.params != b.params && erased(a) != erased(b) {
                return ambiguity(cands, m1, m2);
            }
            if a.owner != b.owner {
                if ecj {
                    let overrides = match (a.method, b.method) {
                        (Some(am), Some(bm)) => self.ecj_param_subsignature(am, bm),
                        _ => false,
                    };
                    let reverse = match (a.method, b.method) {
                        (Some(am), Some(bm)) => self.ecj_param_subsignature(bm, am),
                        _ => false,
                    };
                    if overrides && !reverse {
                        return Pick::Found(m1);
                    }
                    if reverse && !overrides {
                        return Pick::Found(m2);
                    }
                } else {
                    if types.is_subclass(a.owner, b.owner) {
                        return Pick::Found(m1);
                    }
                    if types.is_subclass(b.owner, a.owner) {
                        return Pick::Found(m2);
                    }
                }
            }
            let abstractish = |flags: Flags| {
                flags.contains(Flags::ABSTRACT) || (!ecj && flags.contains(Flags::DEFAULT))
            };
            let a_abstract = abstractish(a.flags);
            let b_abstract = abstractish(b.flags);
            if ecj && a_abstract != b_abstract {
                return if a_abstract {
                    Pick::Found(m2)
                } else {
                    Pick::Found(m1)
                };
            }
            if !ecj && a_abstract != b_abstract {
                return if a_abstract {
                    Pick::Found(m2)
                } else {
                    Pick::Found(m1)
                };
            }
            let a_default = a.flags.contains(Flags::DEFAULT);
            if ecj && !a_abstract && a_default != b.flags.contains(Flags::DEFAULT) {
                return Pick::Found(if a_default { m2 } else { m1 });
            }
            if a_abstract && !self.same_declared_erasure(a, b) {
                return ambiguity(cands, m1, m2);
            }
            return match (a_abstract, b_abstract) {
                (true, false) => Pick::Found(m2),
                (false, true) => Pick::Found(m1),
                (true, true)
                    if !(a.unmerged && b.unmerged)
                        && !a.flags.contains(Flags::CLASH)
                        && !b.flags.contains(Flags::CLASH) =>
                {
                    Pick::Found(m2)
                }
                (true, true) => ambiguity(cands, m1, m2),
                (false, false) => ambiguity(cands, m1, m2),
            };
        }
        if m1_more {
            return Pick::Found(m1);
        }
        if m2_more {
            return Pick::Found(m2);
        }
        ambiguity(cands, m1, m2)
    }

    fn converted_type(&self, arg: &Expr) -> Type {
        let Some(mt) = self.types().mt.filter(|_| !self.syms().ecj) else {
            return arg.ty.clone();
        };
        match (&arg.kind, &arg.ty) {
            (ExprKind::Invoke { .. }, Type::Class(_)) => {
                self.mref_capture(arg.pos, crate::mref::CAPTURE_RESULT, &arg.ty)
            }
            (_, Type::Captured(_)) => mt.cvar_upper_bound(&arg.ty),
            _ => self.shown_type(arg),
        }
    }

    pub fn conversion_text(&self, arg: &Expr, param: &Type, source_declared: bool) -> String {
        let shown_param = if source_declared {
            self.types().display_source(param)
        } else {
            self.display(param)
        };
        let lossy = matches!(
            (&arg.ty, param),
            (Type::Primitive(a), Type::Primitive(b))
                if *a != PrimitiveType::Boolean && *b != PrimitiveType::Boolean
        );
        if lossy {
            format!(
                "possible lossy conversion from {} to {}",
                self.display(&self.converted_type(arg)),
                shown_param
            )
        } else {
            format!(
                "{} cannot be converted to {}",
                self.display(&self.converted_type(arg)),
                shown_param
            )
        }
    }

    pub fn mismatch_reason(&self, c: &Cand, args: &[Expr]) -> String {
        if let Some(reason) = &c.bad_type_args {
            return reason.clone();
        }
        match self.argument_mismatch(c, args) {
            Some((i, a, p)) => {
                let kind = match c.varargs && (self.syms().ecj || i + 1 >= c.params.len()) {
                    true if args.len() + 1 >= c.params.len() => "varargs",
                    _ => "argument",
                };
                format!(
                    "{kind} mismatch; {}",
                    self.conversion_text(a, &p, self.source_declared(c))
                )
            }
            None if self.arity_mismatch(c, args) => {
                "actual and formal argument lists differ in length".to_string()
            }
            None => "argument mismatch".to_string(),
        }
    }

    fn argument_mismatch<'e>(&self, c: &Cand, args: &'e [Expr]) -> Option<(usize, &'e Expr, Type)> {
        let n = c.params.len();
        let varargs = c.varargs && (args.len() + 1 >= n || !self.syms().ecj);
        if !varargs && args.len() != n {
            return None;
        }
        let param = |i: usize| match varargs {
            true => c.vararg_param(i),
            false => c.params[i].clone(),
        };
        args.iter()
            .enumerate()
            .map(|(i, a)| (i, a, param(i)))
            .find(|(_, a, p)| !self.compatible(a, p, true))
    }

    fn arity_mismatch(&self, c: &Cand, args: &[Expr]) -> bool {
        c.bad_type_args.is_none()
            && !(c.varargs && args.len() + 1 >= c.params.len())
            && args.len() != c.params.len()
            && self.argument_mismatch(c, args).is_none()
    }

    fn compress_mismatch(&mut self, c: &Cand, args: &[Expr]) -> bool {
        if c.bad_type_args.is_some() {
            return false;
        }
        let Some((i, a, p)) = self.argument_mismatch(c, args) else {
            return false;
        };
        if c.varargs
            && (i + 1 >= c.params.len() || self.syms().ecj && args.len() + 1 >= c.params.len())
        {
            return false;
        }
        let text = self.conversion_text(a, &p, self.source_declared(c));
        let pos = self.upcast_pos.get(&a.pos).copied().unwrap_or(a.pos);
        let at = Span::new(self.cx.file, merapi_span::TextRange::empty(pos));
        self.error(messages::COMPRESSED_PROB, at, &[text.clone(), text]);
        true
    }

    pub(crate) fn call_args_text(&self, cargs: &crate::infer::CallArgs) -> String {
        if !cargs.has_poly() || self.types().mt.is_none() {
            return self.arg_list(&cargs.exprs);
        }
        cargs
            .types
            .iter()
            .map(|a| self.arg_type_display(a))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn arg_list(&self, args: &[Expr]) -> String {
        let types: Vec<Type> = args.iter().map(|a| self.shown_type(a)).collect();
        self.types().display_list(&types)
    }

    pub(crate) fn mark_compressed(&mut self, from: usize) {
        for d in self.diags.iter_mut().skip(from) {
            d.compressed = true;
        }
    }

    pub fn report_inapplicable(
        &mut self,
        cands: &[Cand],
        args: &[Expr],
        name: &str,
        site: ClassId,
        at: Span,
        ctor: bool,
    ) {
        let filtered: Vec<Cand> = if self.cx.sources.options.compact_diags {
            cands
                .iter()
                .filter(|c| !self.arity_mismatch(c, args))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        if filtered.is_empty() || filtered.len() == cands.len() {
            self.report_filtered(cands, args, name, site, at, ctor);
        } else {
            let from = self.diags.len();
            self.report_filtered(&filtered, args, name, site, at, ctor);
            self.mark_compressed(from);
        }
    }

    fn report_filtered(
        &mut self,
        cands: &[Cand],
        args: &[Expr],
        name: &str,
        site: ClassId,
        at: Span,
        ctor: bool,
    ) {
        let access_error_first = self.access_error_first.take();
        if args
            .iter()
            .any(|a| crate::enter::is_erroneous_type(self.model(), &a.ty))
            || crate::enter::is_erroneous_type(self.model(), &Type::class(site))
        {
            return;
        }
        let kind = if ctor { "constructor" } else { "method" };
        let shown = if ctor {
            self.types().simple_name(site)
        } else {
            name.to_string()
        };
        let ecj = self.syms().ecj;
        let args_text = if ecj {
            args.iter()
                .map(|a| self.display(&self.shown_type(a)))
                .collect::<Vec<_>>()
                .join(", ")
        } else if args.is_empty() {
            "no arguments".to_string()
        } else {
            self.arg_list(args)
        };
        let compact = self.cx.sources.options.compact_diags;
        if ecj && !ctor && cands.len() > 1 {
            let refs: Vec<&Cand> = cands.iter().collect();
            let arg_tys: Vec<Type> = args.iter().map(|a| a.ty.clone()).collect();
            let c = &cands[Self::ecj_best_guess(&refs, &arg_tys)];
            let kind = self.types().javac_kind_name(c.owner).to_string();
            let (owner_shown, required, found) =
                self.ecj_inapplicable_texts(c.owner, &c.params, c.varargs, args, None);
            self.error(
                messages::CANT_APPLY_METHOD,
                at,
                &[
                    shown,
                    String::new(),
                    kind,
                    owner_shown,
                    required,
                    found,
                    String::new(),
                ],
            );
            return;
        }
        let all: Vec<usize> = (0..cands.len()).collect();
        let mut order = scope_order(cands, &all);
        if let Some(applicable) = access_error_first
            && let [first, next, ..] = order.as_mut_slice()
            && cands[*first].method == Some(applicable)
        {
            std::mem::swap(first, next);
        }
        let listed: Vec<Cand> = order.into_iter().rev().map(|i| cands[i].clone()).collect();
        let cands = &listed[..];
        if cands.len() == 1 && compact && self.compress_mismatch(&cands[0], args) {
            return;
        }
        if cands.len() == 1 {
            let c = &cands[0];
            let owner = c.owner;
            let owner_ty = self.types().this_type(owner);
            let params = match ecj {
                true => c.params.to_vec(),
                false => self.member_params(c),
            };
            let mut numbered_tys = params.clone();
            numbered_tys.push(owner_ty.clone());
            let (required, reason, owner_shown) = self.numbered(&numbered_tys, || {
                let required = if ecj {
                    let mut shown: Vec<String> =
                        c.params.iter().map(|p| self.types().display(p)).collect();
                    if c.varargs
                        && let Some(last) = shown.last_mut()
                        && let Some(base) = last.strip_suffix("[]")
                    {
                        *last = format!("{base}...");
                    }
                    shown.join(", ")
                } else if params.is_empty() {
                    "no arguments".to_string()
                } else if self.source_declared(c) {
                    self.types().display_list_source(&params)
                } else {
                    self.types().display_list(&params)
                };
                let reason = format!(
                    "{}{}",
                    self.mismatch_reason(c, args),
                    self.where_clause(std::slice::from_ref(&owner_ty))
                );
                (required, reason, self.display(&owner_ty))
            });
            let kind = self.types().symbol_kind_name(owner).to_string();
            if c.bad_type_args.is_some() && !c.inaccessible {
                let what = if ctor { "constructor" } else { "method" };
                self.error(
                    messages::CANT_APPLY_REASON,
                    at,
                    &[what.to_string(), shown, kind, owner_shown, reason],
                );
                return;
            }
            let key = if ctor {
                messages::CANT_APPLY_CTOR
            } else {
                messages::CANT_APPLY_METHOD
            };
            if ecj {
                let (owner_shown, required, found) =
                    self.ecj_inapplicable_texts(owner, &c.params, c.varargs, args, None);
                let shown = if ctor { owner_shown.clone() } else { shown };
                self.error(
                    key,
                    at,
                    &[
                        shown,
                        String::new(),
                        kind,
                        owner_shown,
                        required,
                        found,
                        reason,
                    ],
                );
                return;
            }
            self.error(
                key,
                at,
                &[
                    shown,
                    String::new(),
                    kind,
                    owner_shown,
                    required,
                    args_text,
                    reason,
                ],
            );
            return;
        }
        if ecj && ctor {
            let (owner_shown, _, found) = self.ecj_inapplicable_texts(site, &[], false, args, None);
            self.error(
                messages::CANT_APPLY_CTOR,
                at,
                &[
                    owner_shown,
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    found,
                    String::new(),
                ],
            );
            return;
        }
        let mut details = Vec::new();
        for c in cands {
            let owner = self.types().class_display(c.owner);
            let (member, _) = self.member_desc(c);
            let reason = self.mismatch_reason(c, args);
            details.push(self.inapplicable_detail(kind, &owner, &member, &reason));
        }
        let details = self.inapplicable_details(details);
        let location = self.types().class_symbol(site);
        self.error(
            messages::CANT_APPLY_SYMBOLS,
            at,
            &[kind.to_string(), shown, args_text, details, location],
        );
    }

    pub(crate) fn inapplicable_detail(
        &self,
        kind: &str,
        owner: &str,
        member: &str,
        reason: &str,
    ) -> String {
        if self.types().syms.raw {
            format!(
                "(compiler.misc.inapplicable.method: {}, {owner}, {member}, {})",
                merapi_diag::raw_kind_name(kind).unwrap_or(kind),
                merapi_diag::raw_reason(reason)
            )
        } else {
            let reason = reason.replace('\n', "\n    ");
            format!("\n    {kind} {owner}.{member} is not applicable\n      ({reason})")
        }
    }

    pub(crate) fn inapplicable_details(&self, details: Vec<String>) -> String {
        if self.types().syms.raw {
            if details.is_empty() {
                String::new()
            } else {
                format!(",{{{}}}", details.join(","))
            }
        } else {
            details.concat()
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn report_ambiguous_call(
        &mut self,
        site_ty: &Type,
        site: ClassId,
        cands: [&Cand; 2],
        args: &[merapi_types::ArgType<'_>],
        targs: Option<&[Type]>,
        name: &str,
        at: Span,
    ) -> Option<MethodId> {
        let cited = self
            .types()
            .mt
            .filter(|_| !self.cx.sources.options.ecj.active && name != "<init>")
            .and_then(|mt| {
                mt.ambiguous_methods(site_ty, Symbol::intern(name), args, targs, &|m| {
                    self.usable_member(mt, site_ty, site, m)
                })
            })
            .and_then(|(a, b)| {
                let cand = |id: MethodId| {
                    let info = self.model().method(id)?;
                    let mut cand = self.member_cand(site_ty, id.class, info, targs);
                    cand.method = Some(id);
                    Some(cand)
                };
                Some((cand(a)?, cand(b)?))
            });
        match cited {
            Some((a, b)) => {
                self.report_ambiguous(&a, &b, name, at);
                a.method
            }
            None => {
                self.report_ambiguous(cands[0], cands[1], name, at);
                cands[0].method
            }
        }
    }

    fn usable_member(
        &self,
        mt: &merapi_types::Types<'_>,
        site_ty: &Type,
        site: ClassId,
        m: MethodId,
    ) -> bool {
        let Some(info) = self.model().method(m) else {
            return false;
        };
        if m.class != site && !mt.is_inherited_in(m, site)
            || !self.accessible(m.class, info.flags, site)
        {
            return false;
        }
        self.not_overridden_in(mt, site_ty, site, m)
    }

    fn not_overridden_in(
        &self,
        mt: &merapi_types::Types<'_>,
        site_ty: &Type,
        site: ClassId,
        m: MethodId,
    ) -> bool {
        if mt.method_flags(m).contains(Flags::STATIC) {
            return true;
        }
        let origin = match mt.skip_type_vars(site_ty) {
            Type::Intersection(i) => i
                .components
                .first()
                .and_then(Type::class_id)
                .filter(|&c| !self.types().is_interface(c))
                .unwrap_or(self.syms().object),
            _ => site,
        };
        self.cx.implementation_in_site(m, origin).is_none_or(|s| {
            s == m
                || s.class == m.class
                || s.class == self.syms().object && self.types().is_interface(m.class)
                || self.cx.sources.options.ecj.active
                    && s.class != site
                    && mt.method_flags(s).contains(Flags::PRIVATE)
                || !mt.is_sub_signature(&mt.method_type(site_ty, s), &mt.method_type(site_ty, m))
        })
    }

    pub fn report_ambiguous(&mut self, a: &Cand, b: &Cand, name: &str, at: Span) {
        let types = self.types();
        let derived = self.syms().ecj
            && a.owner != b.owner
            && (types.is_subclass(b.owner, a.owner)
                || types.is_interface(a.owner) && !types.is_interface(b.owner));
        let (a, b) = match derived {
            true => (b, a),
            false => (a, b),
        };
        let types = self.types();
        let model = self.model();
        let mut shown_types = Vec::new();
        let mut describe = |c: &Cand| {
            let declared = c.method.and_then(|m| model.method(m));
            let kind = if c.name.as_str() == "<init>" {
                "constructor"
            } else {
                "method"
            };
            let shown = if c.name.as_str() == "<init>" {
                types.class_symbol(c.owner)
            } else {
                c.name.to_string()
            };
            let Some(m) = declared else {
                return format!("{kind} {}({})", shown, types.display_list(&c.params));
            };
            shown_types.extend(m.params.iter().cloned());
            shown_types.extend(m.type_params.iter().map(|&v| Type::TypeVar(v)));
            let mut params = if self.source_declared(c) {
                types.display_list_source(&m.params)
            } else {
                types.display_list(&m.params)
            };
            if types.syms.names {
                params = types.method_params(c.method, &m.params, m.is_varargs());
            }
            if m.is_varargs() && params.ends_with("[]") {
                params.truncate(params.len() - 2);
                params.push_str("...");
            }
            let tvars = crate::check::type_params_prefix(types, &m.type_params);
            let ret = types.hidden(std::slice::from_ref(&m.ret));
            format!("{kind} {tvars}{shown}({params}){ret}")
        };
        let first = describe(a);
        let second = describe(b);
        let shown_name = if a.name.as_str() == "<init>" && !self.cx.sources.options.ecj.active {
            let qual = types.class_symbol(a.owner);
            qual.rsplit('.').next().unwrap_or(&qual).to_string()
        } else {
            name.to_string()
        };
        let location = |c: &Cand| {
            if self.cx.sources.options.ecj.active {
                types.class_symbol(c.owner)
            } else {
                types.class_symbol(c.via.unwrap_or(c.owner))
            }
        };
        let args = [
            shown_name,
            first,
            location(a),
            second,
            location(b),
            if self.cx.sources.options.ecj.active {
                a.params
                    .iter()
                    .map(|p| types.display(p))
                    .collect::<Vec<_>>()
                    .join(", ")
            } else {
                types.display_list(&a.params)
            },
            types.where_clause(&shown_types),
        ];
        if self.cx.sources.options.ecj.active
            && let Some(site) = self.ecj_site.clone()
        {
            let params = args[5].clone();
            if a.name.as_str() == "<init>" {
                let owner = self.ecj_short_type(&site);
                self.error(messages::ECJ_AMBIGUOUS_CONSTRUCTOR, at, &[owner, params]);
                return;
            }
            let mut args = args;
            args[2] = self.ecj_short_type(&site);
            self.error(messages::REF_AMBIGUOUS, at, &args);
            return;
        }
        self.error(messages::REF_AMBIGUOUS, at, &args);
    }

    pub fn convert_args(
        &self,
        params: &[Type],
        phase: u8,
        args: Vec<Expr>,
        pos: TextSize,
    ) -> Vec<Expr> {
        if phase < 3 {
            let mut args = args;
            for (a, p) in args.iter_mut().zip(params.iter()) {
                if a.ty == *p || a.is_error() || matches!(p, Type::Error) {
                    continue;
                }
                let e = std::mem::replace(a, Expr::error(pos));
                *a = self.coerce(e, p);
            }
            return args;
        }
        let n = params.len();
        let mut out = Vec::with_capacity(n);
        let mut rest = Vec::new();
        for (i, a) in args.into_iter().enumerate() {
            let a = match vararg_param(params, i) {
                Some(p) => self.coerce(a, p),
                None => a,
            };
            if i + 1 < n {
                out.push(a);
            } else {
                rest.push(a);
            }
        }
        let array_ty = params.last().cloned().unwrap_or(Type::Error);
        out.push(Expr::new(
            ExprKind::ArrayLiteral { elements: rest },
            array_ty,
            pos,
        ));
        out
    }

    pub fn invoke_kind(
        &self,
        c: &Cand,
        site: ClassId,
        super_call: bool,
    ) -> (InvokeKind, MemberRef) {
        let types = self.types();
        let object_member = c.owner == self.syms().object && !c.is_static();
        let via_interface = types.is_interface(site) && c.flags.contains(Flags::PUBLIC);
        let owner = if object_member && !via_interface {
            c.owner
        } else {
            site
        };
        let owner_is_interface = types.is_interface(owner);
        let member = MemberRef {
            owner,
            name: c.name,
            descriptor: c.descriptor,
            owner_is_interface,
        };
        let kind = if c.is_static() {
            InvokeKind::Static
        } else if super_call
            || (c.flags.contains(Flags::PRIVATE) && self.cx.sources.options.major_version < 55)
        {
            InvokeKind::Special
        } else if owner_is_interface {
            InvokeKind::Interface
        } else {
            InvokeKind::Virtual
        };
        (kind, member)
    }
}

fn assign_lhs(tok: &SyntaxToken) -> bool {
    let Some(mut node) = tok.parent() else {
        return false;
    };
    while let Some(parent) = node.parent() {
        match parent.kind() {
            PAREN_EXPR => node = parent,
            ASSIGN_EXPR => {
                return ast::AssignExpr::cast(parent).is_some_and(|a| {
                    a.op() == Some(EQ) && a.lhs().is_some_and(|l| *l.syntax() == node)
                });
            }
            _ => return false,
        }
    }
    false
}

pub(crate) fn this_or_super(node: &SyntaxNode) -> bool {
    use merapi_syntax::SyntaxKind::{SUPER_EXPR, THIS_EXPR};
    matches!(node.kind(), THIS_EXPR | SUPER_EXPR)
}

fn hides_field(model: &merapi_model::Model, site: ClassId, field: FieldId) -> bool {
    let Some(info) = model.field(field) else {
        return false;
    };
    let found = model.find_field(site, info.name.as_str());
    !matches!(found, Ok(FieldLookup::Found(f)) if f == field)
}

fn private_hidden_by_site(site: &Type) -> bool {
    matches!(
        site,
        Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_)
    )
}

fn captured_upper_is_intersection(site: &Type) -> bool {
    let Type::Captured(captured) = site else {
        return false;
    };
    let mut current = captured.upper();
    for _ in 0..64 {
        match current {
            Type::Captured(next) => current = next.upper(),
            Type::Intersection(_) => return true,
            _ => return false,
        }
    }
    false
}

fn ambiguity(cands: &[Cand], m1: usize, m2: usize) -> Pick {
    let c1 = cands[m1].flags.contains(Flags::CLASH);
    let c2 = cands[m2].flags.contains(Flags::CLASH);
    if c1 || c2 {
        Pick::Found(if c1 { m2 } else { m1 })
    } else {
        Pick::Ambiguous(vec![m2, m1])
    }
}

pub(crate) fn mark_simple(e: &mut Expr) {
    if let ExprKind::StaticField { simple, .. } = &mut e.kind {
        *simple = true;
    }
}
