use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use merapi_model::{ClassId, Flags, MethodId, PrimitiveType, Type, TypeVarId, Wildcard};
use merapi_span::{Symbol, TextSize};
use merapi_syntax::ast::{self, AstNode};
use merapi_types::{
    ArgCheck, ArgType, CandidateOutcome, DeferredArg, DeferredMode, Instantiation,
    MethodCheckDetail, MethodCheckError, MethodType, PendingNodes, Phase, Resolution, Selection,
    Stuck, Target, Warner, WildCall, WildPrime,
};

use crate::generics::Conversion;

use crate::attr::{Attr, LocalInfo, start};
use crate::generics::TypeOps;
use crate::ir::*;
use crate::messages;
use crate::resolve::{Cand, Resolved};

#[derive(Clone)]
pub(crate) enum Qual {
    Type(Type),
    Expr(Expr),
    Super(Type, Option<ClassId>),
}

impl Qual {
    fn ty(&self) -> &Type {
        match self {
            Qual::Type(t) | Qual::Super(t, _) => t,
            Qual::Expr(e) => &e.ty,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Static,
    Bound,
    Unbound,
    Super,
    Ctor,
    ArrayCtor,
    ArrayClone,
}

pub(crate) const LEGACY_MREF_LAMBDA_BEFORE: u32 = 24;
const UNCAST_RECEIVER_SINCE: u32 = 28;
const DESERIALIZED_OBJECT_METHODS_SINCE: u32 = 27;

#[derive(Clone)]
pub(crate) struct Lookup {
    pub method: Option<MethodId>,
    pub kind: Kind,
    pub phase: Phase,
    pub site: Type,
    pub args: Vec<Type>,
    pub diamond: bool,
}

pub(crate) struct LookupError {
    pub fragment: String,
    pub target: bool,
    pub access: Option<MethodId>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StaticKind {
    Static,
    NonStatic,
    Both,
    Undefined,
}

fn reduce(a: StaticKind, b: StaticKind) -> StaticKind {
    match (a, b) {
        (StaticKind::Undefined, x) | (x, StaticKind::Undefined) => x,
        (x, y) if x == y => x,
        _ => StaticKind::Both,
    }
}

struct Search {
    res: Option<Resolution>,
    kind: StaticKind,
    site: Type,
    args: Vec<Type>,
    unbound: bool,
    private: Option<MethodId>,
    diamond: bool,
}

impl Search {
    fn success(&self) -> bool {
        self.kind != StaticKind::Undefined
    }

    fn found(&self) -> Option<MethodId> {
        match &self.res.as_ref()?.selection {
            Selection::Found(m) => Some(*m),
            _ => None,
        }
    }

    fn can_ignore(&self) -> bool {
        match self.res.as_ref().map(|r| &r.selection) {
            None | Some(Selection::NotFound) => self.private.is_none(),
            Some(Selection::Inapplicable(list)) => {
                let res = self.res.as_ref();
                list.iter().all(|m| {
                    res.is_some_and(|r| {
                        r.candidates.iter().any(|c| {
                            c.method == *m
                                && c.phase == r.phase
                                && matches!(
                                    &c.outcome,
                                    CandidateOutcome::Inapplicable(
                                        merapi_types::MethodCheckError::ArityMismatch { .. }
                                    )
                                )
                        })
                    })
                })
            }
            _ => false,
        }
    }
}

pub(crate) const CAPTURE_SITE: u32 = 0;
pub(crate) const CAPTURE_RESULT: u32 = 1;
pub(crate) const CAPTURE_ARG: u32 = 2;
const CAPTURE_PARAM: u32 = 3;
const POLYMORPHIC_RETURN: u32 = (1 << 30) - 3;

fn mref_key(pos: TextSize) -> u32 {
    u32::from(pos) | 0x8000_0000
}

fn candidate_error(r: &Resolution, method: MethodId) -> Option<merapi_types::MethodCheckError> {
    r.candidates
        .iter()
        .rev()
        .filter(|c| c.method == method && c.phase == r.phase)
        .find_map(|c| match &c.outcome {
            CandidateOutcome::Inapplicable(e) => Some(e.clone()),
            CandidateOutcome::Applicable(_) => None,
        })
}

type BadNullArg = (ClassId, usize, bool, bool, Vec<Type>);

fn call_arg(e: &crate::ir::Expr) -> bool {
    match &e.kind {
        crate::ir::ExprKind::Seq { then, .. } => call_arg(then),
        crate::ir::ExprKind::Invoke { .. } => true,
        _ => false,
    }
}

pub(crate) struct BadPrime {
    pub class: ClassId,
    pub spans: Vec<u32>,
    pub call: WildCall,
    pub cand: Option<usize>,
}

impl BadPrime {
    fn plain(class: ClassId) -> BadPrime {
        BadPrime {
            class,
            spans: Vec::new(),
            call: WildCall::Cant,
            cand: None,
        }
    }

    fn at(class: ClassId, cand: usize) -> BadPrime {
        BadPrime {
            class,
            spans: Vec::new(),
            call: WildCall::Cant,
            cand: Some(cand),
        }
    }
}

impl<'a, 'c> Attr<'a, 'c> {
    fn ident_outer(&self, class: ClassId, node: &merapi_syntax::SyntaxNode) -> Option<Type> {
        if self.types().type_params(class).is_empty() {
            self.scope.implicit_outer(class, node, false)
        } else {
            None
        }
    }

    fn raw_qualifier_outer(&mut self, q: &ast::Expr, class: ClassId) -> Option<Type> {
        let ast::Expr::FieldAccess(f) = q else {
            return None;
        };
        let recv = f.receiver()?;
        let outer = self
            .cx
            .sources
            .outer_class(self.model(), class)
            .filter(|_| self.cx.sources.has_outer_instance(self.model(), class))?;
        let marker = self.scope.raw_enclosing(class)?;
        let n = self.diags.len();
        let site = self.qualifier(&recv, true, true);
        self.diags.truncate(n);
        matches!(site, Resolved::Type(o) if o == outer).then_some(marker)
    }

    fn array_type_pos(&self, ty: &ast::Type) -> TextSize {
        let mut array = ty.syntax().clone();
        let mut element = Some(ty.clone());
        while let Some(ast::Type::ArrayType(a)) = &element {
            array = a.syntax().clone();
            element = a.element();
        }
        let leading = array
            .first_token()
            .is_some_and(|t| t.kind() == merapi_syntax::SyntaxKind::AT);
        let bracket = array
            .children_with_tokens()
            .find(|e| e.kind() == merapi_syntax::SyntaxKind::L_BRACK)
            .map(|e| e.text_range().start());
        match bracket {
            Some(at) if !leading || self.cx.sources.options.javac >= 26 => at,
            _ => start(ty.syntax()),
        }
    }

    fn value_as_type(&mut self, qualifier: &ast::Expr) {
        let stripped = crate::lambda::strip_parens(qualifier);
        let node = stripped.syntax();
        let keyword = match &stripped {
            ast::Expr::ThisExpr(t) => Some(("this", t.qualifier().is_some())),
            ast::Expr::SuperExpr(s) => Some(("super", s.qualifier().is_some())),
            _ => None,
        };
        if let Some((name, false)) = keyword {
            let at = self.span_of(node);
            let missing = self.scope.cant_resolve_unqualified(name.to_string(), at);
            self.diags.push(missing);
            return;
        }
        let found = match keyword {
            Some(_) => "variable",
            None if self.value(&stripped).is_error() => return,
            None => "value",
        };
        let at = self.span_at(crate::attr::pref(node), node);
        let args = [found.to_string(), "class".to_string()];
        self.error(messages::UNEXPECTED_KIND, at, &args);
    }

    pub(crate) fn mref_qualifier(&mut self, m: &ast::MethodRef) -> Option<Qual> {
        let q = m.qualifier()?;
        match &q {
            ast::Expr::ClassType(_) | ast::Expr::ArrayType(_) | ast::Expr::PrimitiveType(_) => {
                let t = ast::Type::cast(q.syntax().clone())?;
                let ty = self.resolve_type_node(&t);
                if self.syms().ecj || crate::lints::is_reported_type(self.cx, &ty) {
                    self.deprecated_in(&t, &ty);
                }
                if let Type::Array(element) = &ty
                    && m.is_constructor_ref()
                    && !self.types().is_reifiable(element)
                {
                    if self.syms().ecj {
                        let mut leaf = element;
                        while let Type::Array(inner) = &**leaf {
                            leaf = inner;
                        }
                        let shown = crate::unused::Short(self.model()).short_type(leaf);
                        let at = self.span_of(m.syntax());
                        self.error(messages::GENERIC_ARRAY_CREATION, at, &[shown]);
                        return None;
                    }
                    let at = self.span_at(self.array_type_pos(&t), q.syntax());
                    let shown = self.display(element);
                    self.error(messages::GENERIC_ARRAY_CREATION, at, &[shown]);
                    return None;
                }
                (!matches!(ty, Type::Error)).then_some(Qual::Type(ty))
            }
            ast::Expr::SuperExpr(_) if m.is_constructor_ref() && !self.syms().ecj => {
                self.value_as_type(&q);
                None
            }
            ast::Expr::SuperExpr(s) => {
                if let Some(qual) = s.qualifier() {
                    match self.type_qualifier(&qual) {
                        Resolved::Type(c) => match self.qualified_super(c, s) {
                            Some(crate::expr::QualifiedSuper::Class(c, _)) => {
                                let sup = self
                                    .model()
                                    .complete(c)
                                    .ok()
                                    .and_then(|i| i.superclass.clone());
                                return sup.map(|t| Qual::Super(t, Some(c)));
                            }
                            Some(crate::expr::QualifiedSuper::Interface(_, ty)) => {
                                return Some(Qual::Super(ty, None));
                            }
                            None => return None,
                        },
                        Resolved::TypeVar(_) => {
                            let at = self.this_at(s.syntax());
                            self.error(messages::CANT_DEREF_TYPE_VAR, at, &[]);
                            return None;
                        }
                        _ => return None,
                    }
                }
                if self.misplaced_super(q.syntax()).is_some() {
                    return None;
                }
                if self.in_prologue {
                    let at = self.span_of(q.syntax());
                    self.error(
                        messages::CANT_REF_BEFORE_CTOR_CALLED,
                        at,
                        &["super".to_string()],
                    );
                    return None;
                }
                self.cx
                    .info
                    .superclass
                    .clone()
                    .map(|t| Qual::Super(t, None))
            }
            ast::Expr::NameExpr(n)
                if n.name().is_some_and(|t| {
                    let name = ast::token_name(&t);
                    self.lookup_local(Symbol::intern(&name)).is_none()
                        && self.scope.find_type_var(&name).is_some()
                }) =>
            {
                let name = n.name().map(|t| ast::token_name(&t).to_string())?;
                let (v, _) = self.scope.find_type_var(&name)?;
                Some(Qual::Type(Type::TypeVar(v)))
            }
            ast::Expr::NameExpr(n)
                if m.is_constructor_ref()
                    && let Some(c) = n.name().and_then(|t| {
                        match self.scope.lookup_type(&ast::token_name(&t), q.syntax()) {
                            crate::enter::Lookup::Found(c) => Some(c),
                            _ => None,
                        }
                    }) =>
            {
                if !self.cx.sources.options.ecj.active
                    && crate::enter::TypeScope::static_type_error(c)
                {
                    let at = self.span_of(q.syntax());
                    let shown = self.cx.sources.canonical_name(self.model(), c);
                    self.error(messages::NON_STATIC_CLASS, at, &[shown]);
                    return None;
                }
                self.check_class_ref(c, start(q.syntax()), q.syntax());
                let outer = self.ident_outer(c, q.syntax());
                Some(Qual::Type(Type::parameterized(c, Vec::new(), outer)))
            }
            ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_)
                if m.is_constructor_ref() && !self.names_type(&q) =>
            {
                let mark = self.diags.len();
                self.missing_type_name(&q, true);
                if self.diags.len() == mark {
                    self.not_a_type_name(m, &q);
                }
                None
            }
            ast::Expr::FieldAccess(_)
                if m.is_constructor_ref()
                    && self.obscured_by_variable(&q)
                    && let Some(Resolved::Type(c)) = self.type_named(&q) =>
            {
                let outer = self.raw_qualifier_outer(&q, c);
                Some(Qual::Type(Type::parameterized(c, Vec::new(), outer)))
            }
            ast::Expr::NameExpr(_) | ast::Expr::FieldAccess(_) => {
                let prev = self.ecj_mref_lhs;
                self.ecj_mref_lhs = true;
                let qualified = self.qualifier(&q, true, false);
                self.ecj_mref_lhs = prev;
                match qualified {
                    Resolved::Type(c) if matches!(q, ast::Expr::NameExpr(_)) => {
                        let outer = self.ident_outer(c, q.syntax());
                        Some(Qual::Type(Type::parameterized(c, Vec::new(), outer)))
                    }
                    Resolved::Type(c) => {
                        let outer = self.raw_qualifier_outer(&q, c);
                        Some(Qual::Type(Type::parameterized(c, Vec::new(), outer)))
                    }
                    Resolved::Value(v) if !v.is_error() => Some(Qual::Expr(v)),
                    _ => None,
                }
            }
            other if m.is_constructor_ref() && !self.syms().ecj => {
                self.value_as_type(other);
                None
            }
            other => {
                let v = self.value(other);
                let checked = matches!(q, ast::Expr::ParenExpr(_))
                    && match &v.kind {
                        ExprKind::New { .. } => true,
                        ExprKind::This | ExprKind::OuterThis { .. } => {
                            self.cx.sources.options.javac < LEGACY_MREF_LAMBDA_BEFORE
                                || matches!(crate::lambda::strip_parens(&q),
                                    ast::Expr::ThisExpr(t) if t.qualifier().is_none())
                        }
                        _ => false,
                    };
                if checked {
                    let (ty, pos) = (v.ty.clone(), v.pos);
                    let checked = Expr::new(ExprKind::NullCheck(Box::new(v)), ty, pos);
                    return Some(Qual::Expr(checked));
                }
                (!v.is_error()).then_some(Qual::Expr(v))
            }
        }
    }

    fn names_type(&mut self, q: &ast::Expr) -> bool {
        let mark = self.diags.len();
        let named = self.type_named(q);
        if matches!(named, Some(Resolved::Type(_))) {
            self.diags.truncate(mark);
        }
        matches!(
            named,
            Some(Resolved::Type(_) | Resolved::TypeVar(_) | Resolved::Error)
        )
    }

    fn obscured_by_variable(&mut self, q: &ast::Expr) -> bool {
        if let ast::Expr::FieldAccess(f) = q
            && f.receiver().is_some_and(|r| self.obscured_by_variable(&r))
        {
            return true;
        }
        let field = |attr: &Self, class: ClassId, name: &str| {
            !matches!(
                attr.lookup_field(class, name, class),
                merapi_model::FieldLookup::NotFound
            )
        };
        match q {
            ast::Expr::NameExpr(n) => {
                let Some(name) = n.name().map(|t| ast::token_name(&t).to_string()) else {
                    return false;
                };
                let sym = Symbol::intern(&name);
                let imports = self
                    .cx
                    .sources
                    .scope(self.model(), self.cx.scope.file_index);
                self.lookup_local(sym).is_some()
                    || field(self, self.cx.class, &name)
                    || self.cx.outers.iter().any(|o| field(self, o.class, &name))
                    || imports
                        .static_single
                        .iter()
                        .any(|&(c, n)| n == sym && field(self, c, &name))
                    || imports
                        .static_on_demand
                        .iter()
                        .any(|&c| field(self, c, &name))
                    || {
                        let mark = self.diags.len();
                        let found = crate::find::mark();
                        let resolved = self.qualifier(q, true, false);
                        self.diags.truncate(mark);
                        crate::find::truncate(found);
                        matches!(resolved, Resolved::Value(_))
                    }
            }
            ast::Expr::FieldAccess(f) => {
                let (Some(r), Some(name)) = (f.receiver(), f.name()) else {
                    return false;
                };
                let name = ast::token_name(&name).to_string();
                let mark = self.diags.len();
                let found = crate::find::mark();
                let named = self.type_named(&r);
                self.diags.truncate(mark);
                crate::find::truncate(found);
                matches!(named, Some(Resolved::Type(c)) if field(self, c, &name))
            }
            _ => false,
        }
    }

    fn not_a_type_name(&mut self, m: &ast::MethodRef, q: &ast::Expr) {
        if self.syms().ecj {
            if let Some(tok) =
                crate::enter::first_token(m.syntax(), merapi_syntax::SyntaxKind::NEW_KW)
            {
                let at = merapi_span::Span::new(self.cx.file, tok.text_range());
                let text = |s: &str| s.to_string();
                let args = [
                    text("Identifier"),
                    text("`new`"),
                    text("new"),
                    text("Identifier"),
                ];
                self.error(merapi_syntax::messages::EXPECTED, at, &args);
            }
            return;
        }
        let ast::Expr::FieldAccess(f) = q else {
            return;
        };
        if let Some(r) = f.receiver() {
            let at = self.span_at(crate::attr::pref(q.syntax()), q.syntax());
            let shown = r.syntax().text().to_string().trim().to_string();
            self.error(messages::PACKAGE_DOES_NOT_EXIST, at, &[shown]);
        }
    }

    fn mref_bad_candidate(
        &self,
        q: &Qual,
        m: &ast::MethodRef,
        args: &[Type],
        targs: Option<&[Type]>,
    ) -> Option<ClassId> {
        let ctor = m.is_constructor_ref();
        let site = self.site_class(q.ty())?;
        let methods = if ctor {
            self.model().methods_named(site, "<init>").ok()?
        } else {
            self.model()
                .methods_named(site, &Self::mref_name(m)?)
                .ok()?
        };
        let bad_explicit = |id: MethodId| {
            let Some(info) = self.model().method(id) else {
                return false;
            };
            if info.type_params.is_empty() {
                return false;
            }
            let Some(ta) = targs else {
                return false;
            };
            if ta.len() != info.type_params.len() {
                return true;
            }
            let types = self.types();
            info.type_params.iter().zip(ta).any(|(v, a)| {
                types.type_var_bounds(*v).iter().any(|b| {
                    types.is_subtype_unchecked(a, &types.subst(b, &info.type_params, ta))
                        == Conversion::No
                })
            })
        };
        if !self.cx.sources.options.ecj.active {
            if ctor {
                for &id in methods.iter().rev() {
                    if id.class != site {
                        continue;
                    }
                    if let Some(class) = self.mref_bad_bound(id, targs, q.ty()) {
                        return Some(class);
                    }
                }
            } else {
                for id in self.mref_bound_candidates(&methods, site, q.ty()) {
                    if let Some(class) = self.mref_bad_bound(id, targs, q.ty()) {
                        return Some(class);
                    }
                }
            }
        }
        let methods: Vec<MethodId> = methods
            .iter()
            .copied()
            .filter(|id| !ctor || id.class == site)
            .filter(|&id| !bad_explicit(id))
            .collect();
        if !methods.iter().any(|&id| {
            self.model()
                .method(id)
                .is_some_and(|info| info.params.iter().any(|t| self.may_be_bad_class(t)))
        }) {
            return None;
        }
        let mt = self.types().mt?;
        let unbound = !ctor
            && matches!(q, Qual::Type(_))
            && args.first().is_some_and(|a| {
                mt.is_subtype_unchecked(&mt.erasure(a), &mt.erasure(q.ty()), &mut Warner::new())
            });
        let lookups = [Some(args), unbound.then(|| &args[1..])];
        for args in lookups.into_iter().flatten() {
            for phase in 0..3 {
                let mut applicable = false;
                for &id in &methods {
                    match self.mref_check_args(id, args, phase) {
                        Err(class) => return Some(class),
                        Ok(ok) => applicable |= ok,
                    }
                }
                if applicable {
                    break;
                }
            }
        }
        None
    }

    pub(crate) fn may_be_bad_class(&self, t: &Type) -> bool {
        self.may_be_bad_class_inner(t, &mut Vec::new(), &mut Vec::new())
    }

    fn may_be_bad_class_inner(
        &self,
        t: &Type,
        seen_vars: &mut Vec<TypeVarId>,
        seen_caps: &mut Vec<u64>,
    ) -> bool {
        match t {
            Type::Array(e) => self.may_be_bad_class_inner(e, seen_vars, seen_caps),
            Type::Class(c) => {
                self.may_be_bad_class_head(c.class)
                    || c.args
                        .iter()
                        .any(|a| self.may_be_bad_class_inner(a, seen_vars, seen_caps))
                    || c.outer
                        .as_ref()
                        .is_some_and(|o| self.may_be_bad_class_inner(o, seen_vars, seen_caps))
            }
            Type::TypeVar(v) => {
                if seen_vars.contains(v) {
                    return false;
                }
                seen_vars.push(*v);
                match self.types().erasure(t).class_id() {
                    Some(c) if self.may_be_bad_class_head(c) => true,
                    _ => self
                        .types()
                        .type_var_bounds(*v)
                        .iter()
                        .any(|b| self.may_be_bad_class_inner(b, seen_vars, seen_caps)),
                }
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    self.may_be_bad_class_inner(b, seen_vars, seen_caps)
                }
                Wildcard::Unbounded => false,
            },
            Type::Captured(cap) => {
                if seen_caps.contains(&cap.id()) {
                    return false;
                }
                seen_caps.push(cap.id());
                self.may_be_bad_class_inner(cap.upper(), seen_vars, seen_caps)
                    || self.may_be_bad_class_inner(&cap.lower, seen_vars, seen_caps)
                    || cap.formal.is_some_and(|v| {
                        self.may_be_bad_class_inner(&Type::TypeVar(v), seen_vars, seen_caps)
                    })
            }
            Type::Intersection(i) => i
                .components
                .iter()
                .any(|c| self.may_be_bad_class_inner(c, seen_vars, seen_caps)),
            _ => false,
        }
    }

    fn may_be_bad_class_head(&self, class: ClassId) -> bool {
        let model = self.model();
        matches!(model.source(class), merapi_model::ClassSource::ClassPath(_))
            && (!model.is_completed(class)
                || model.completion_reads_tracked()
                || model.completion_failed(class))
    }

    pub(crate) fn cand_may_be_bad(&self, c: &Cand) -> bool {
        if let Some(cached) = c.may_be_bad.get() {
            return cached;
        }
        let bad = c.bad_bound.is_some()
            || (c.bad_type_args.is_none()
                && c.unerased_params
                    .as_deref()
                    .unwrap_or(&c.params)
                    .iter()
                    .any(|t| self.may_contain_bad_class(t)));
        c.may_be_bad.set(Some(bad));
        bad
    }

    fn may_contain_bad_class(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) if c.args.is_empty() && c.outer.is_none() => {
                self.may_contain_bad_class_head(c.class)
            }
            _ => self.may_contain_bad_class_inner(t, &mut Vec::new(), &mut Vec::new()),
        }
    }

    fn may_contain_bad_class_inner(
        &self,
        t: &Type,
        seen_vars: &mut Vec<TypeVarId>,
        seen_caps: &mut Vec<u64>,
    ) -> bool {
        match t {
            Type::Array(e) => self.may_contain_bad_class_inner(e, seen_vars, seen_caps),
            Type::Class(c) => {
                self.may_contain_bad_class_head(c.class)
                    || c.args
                        .iter()
                        .any(|a| self.may_contain_bad_class_inner(a, seen_vars, seen_caps))
                    || c.outer
                        .as_ref()
                        .is_some_and(|o| self.may_contain_bad_class_inner(o, seen_vars, seen_caps))
            }
            Type::TypeVar(v) => {
                if seen_vars.contains(v) {
                    return false;
                }
                seen_vars.push(*v);
                self.types()
                    .type_var_bounds(*v)
                    .iter()
                    .any(|b| self.may_contain_bad_class_inner(b, seen_vars, seen_caps))
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => {
                    self.may_contain_bad_class_inner(b, seen_vars, seen_caps)
                }
                Wildcard::Unbounded => false,
            },
            Type::Captured(cap) => {
                if seen_caps.contains(&cap.id()) {
                    return false;
                }
                seen_caps.push(cap.id());
                matches!(self.types().erasure(t).class_id(), Some(c) if self.may_contain_bad_class_head(c))
                    || self.may_contain_bad_class_inner(cap.upper(), seen_vars, seen_caps)
                    || self.may_contain_bad_class_inner(&cap.lower, seen_vars, seen_caps)
                    || cap.formal.is_some_and(|v| {
                        self.may_contain_bad_class_inner(&Type::TypeVar(v), seen_vars, seen_caps)
                    })
            }
            Type::Intersection(i) => {
                matches!(self.types().erasure(t).class_id(), Some(c) if self.may_contain_bad_class_head(c))
                    || i.components
                        .iter()
                        .any(|c| self.may_contain_bad_class_inner(c, seen_vars, seen_caps))
            }
            _ => false,
        }
    }

    fn may_contain_bad_class_head(&self, class: ClassId) -> bool {
        self.may_be_bad_class_head(class) || self.model().bad_source(class).is_some()
    }

    fn mref_bound_candidates(
        &self,
        methods: &[MethodId],
        site: ClassId,
        site_ty: &Type,
    ) -> Vec<MethodId> {
        let types = self.types();
        let eligible: Vec<MethodId> = methods
            .iter()
            .copied()
            .filter(|&id| {
                let Some(info) = self.model().method(id) else {
                    return false;
                };
                if info
                    .flags
                    .intersects(Flags(Flags::BRIDGE.0 | Flags::SYNTHETIC.0))
                {
                    return false;
                }
                if id.class != site
                    && (info.flags.contains(Flags::PRIVATE)
                        || info.flags.contains(Flags::STATIC) && types.is_interface(id.class))
                {
                    return false;
                }
                if !info.flags.intersects(Flags(
                    Flags::PUBLIC.0 | Flags::PROTECTED.0 | Flags::PRIVATE.0,
                )) && !self.package_inherited(id.class, site)
                {
                    return false;
                }
                true
            })
            .collect();
        let suppressed = |id: MethodId| {
            let Some(mt) = types.mt else {
                return false;
            };
            let Some(info) = self.model().method(id) else {
                return false;
            };
            let key: Vec<Type> = info
                .params
                .iter()
                .map(|p| types.member_erasure(site, id.class, p))
                .collect();
            eligible.iter().any(|&other| {
                if other == id || other.class == id.class {
                    return false;
                }
                let Some(oinfo) = self.model().method(other) else {
                    return false;
                };
                if oinfo.flags.contains(Flags::PRIVATE) {
                    return false;
                }
                let okey: Vec<Type> = oinfo
                    .params
                    .iter()
                    .map(|p| types.member_erasure(site, other.class, p))
                    .collect();
                okey == key
                    && (!types.is_interface(other.class) || types.is_interface(id.class))
                    && types.is_subclass(other.class, id.class)
                    && mt.override_equivalent(
                        &mt.method_type(site_ty, other),
                        &mt.method_type(site_ty, id),
                    )
                    && mt.overrides(other, id, other.class, false)
            })
        };
        let mut owners: Vec<ClassId> = Vec::new();
        for &id in &eligible {
            if !owners.contains(&id.class) {
                owners.push(id.class);
            }
        }
        let mut out = Vec::new();
        for owner in owners {
            for &id in eligible.iter().rev() {
                if id.class == owner && !suppressed(id) {
                    out.push(id);
                }
            }
        }
        out
    }

    fn mref_bad_bound(
        &self,
        id: MethodId,
        targs: Option<&[Type]>,
        site_ty: &Type,
    ) -> Option<ClassId> {
        let info = self.model().method(id)?;
        if info.type_params.is_empty() {
            return None;
        }
        let types = self.types();
        if let Some(ta) = targs
            && ta.len() != info.type_params.len()
        {
            return None;
        }
        let site_members = if info.flags.contains(Flags::STATIC) || !types.is_generic(id.class) {
            false
        } else {
            match types.as_super(&types.upper_bound(site_ty), id.class) {
                Some(base) if types.is_raw(&base) => return None,
                _ => true,
            }
        };
        for v in &info.type_params {
            for b in types.type_var_bounds(*v) {
                let b = if site_members {
                    types.member_type(site_ty, id.class, &b)
                } else {
                    b
                };
                if !self.may_be_bad_class(&b) {
                    continue;
                }
                let found = match targs {
                    Some(ta) => {
                        let bound = types.subst(&b, &info.type_params, ta);
                        (self.may_be_bad_class(&bound))
                            .then(|| self.bad_class_anywhere_of(&bound))
                            .flatten()
                    }
                    None => self.bad_class_anywhere_of(&b),
                };
                if found.is_some() {
                    return found;
                }
            }
        }
        None
    }

    fn mref_check_args(&self, id: MethodId, args: &[Type], phase: u8) -> Result<bool, ClassId> {
        let Some(info) = self.model().method(id) else {
            return Ok(false);
        };
        let args: Vec<Option<Type>> = args.iter().cloned().map(Some).collect();
        self.check_bad_args(&info.params, info.is_varargs(), &args, phase, &[])
            .map(|(ok, _)| ok)
    }

    fn prime_deferred_continues(&self, arg: &ArgType<'_>, formal: &Type) -> bool {
        let Some(mt) = self.types().mt else {
            return false;
        };
        let mut warn = Warner::new();
        let mut cx = ArgCheck::recovery(mt, &mut warn);
        match arg {
            ArgType::Deferred(d) => {
                if d.stuck(&cx, formal).overload {
                    return true;
                }
                d.check(&mut cx, formal, &mut PendingNodes::default())
                    .is_ok()
            }
            ArgType::Call(_) => cx
                .check_nested(arg, formal, &mut PendingNodes::default())
                .is_ok(),
            ArgType::Standalone(_) => false,
        }
    }

    fn wild_prime(&self, arg: &ArgType<'_>, formal: &Type) -> Option<WildPrime> {
        let mt = self.types().mt?;
        let mut warn = Warner::new();
        let cx = ArgCheck::recovery(mt, &mut warn);
        match arg {
            ArgType::Deferred(d) => d.wildcard_prime(&cx, formal),
            ArgType::Call(p) => {
                let ty = p.return_type(mt);
                if matches!(ty, Type::Null | Type::Error) {
                    return None;
                }
                let (ae, fe) = (mt.erasure(&ty), mt.erasure(formal));
                let mut warn = Warner::new();
                mt.is_subtype_unchecked(&ae, &fe, &mut warn)
                    .then(|| WildPrime {
                        spans: Vec::new(),
                        call: WildCall::Cant,
                    })
            }
            ArgType::Standalone(_) => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn bad_bound_or_scalar_prime(
        &self,
        cands: &[crate::resolve::Cand],
        args: &[Option<Type>],
        deferred: &[bool],
        poly_args: &[Option<Type>],
        types: &[ArgType<'_>],
        call_like: &[bool],
        conditional: &[bool],
    ) -> Option<BadPrime> {
        let mt = self.types().mt;
        let mut owners: Vec<ClassId> = Vec::new();
        for c in cands {
            if !owners.contains(&c.owner) {
                owners.push(c.owner);
            }
        }
        for owner in owners {
            for (ci, c) in cands
                .iter()
                .enumerate()
                .rev()
                .filter(|&(_, c)| c.owner == owner)
            {
                if !self.cand_may_be_bad(c) {
                    continue;
                }
                if let Some(class) = c.bad_bound {
                    return Some(BadPrime::at(class, ci));
                }
                let Some(mt) = mt else {
                    continue;
                };
                if c.bad_type_args.is_some() {
                    continue;
                }
                let params = c.unerased_params.as_deref().unwrap_or(&c.params);
                if params.len() != args.len() {
                    continue;
                }
                for (i, a) in args.iter().enumerate() {
                    let formal = &params[i];
                    let Some(a) = a else {
                        if deferred.get(i).copied().unwrap_or(false)
                            && let Some(class) = self.bad_class_direct(formal)
                        {
                            return Some(BadPrime::at(class, ci));
                        }
                        if deferred.get(i).copied().unwrap_or(false)
                            && let Some(class) = self.bad_nested_of(formal)
                        {
                            if self.bad_wildcard_of(formal) != Some(class) {
                                return Some(BadPrime::at(class, ci));
                            }
                            if let Some(wp) = types.get(i).and_then(|t| self.wild_prime(t, formal))
                            {
                                return Some(BadPrime {
                                    class,
                                    spans: wp.spans,
                                    call: wp.call,
                                    cand: Some(ci),
                                });
                            }
                        }
                        if let Some(p) = poly_args.get(i).and_then(Option::as_ref) {
                            let mut warn = Warner::new();
                            if mt.is_subtype_unchecked(
                                &mt.erasure(p),
                                &mt.erasure(formal),
                                &mut warn,
                            ) {
                                continue;
                            }
                        }
                        if deferred.get(i).copied().unwrap_or(false)
                            && types.get(i).is_some()
                            && ((i + 1)..params.len()).any(|j| {
                                if self.bad_class_direct(&params[j]).is_none() {
                                    return false;
                                }
                                match &args[j] {
                                    Some(aj) => {
                                        let mut warn = Warner::new();
                                        !mt.is_subtype_unchecked(
                                            &mt.erasure(aj),
                                            &mt.erasure(&params[j]),
                                            &mut warn,
                                        )
                                    }
                                    None => deferred.get(j).copied().unwrap_or(false),
                                }
                            })
                            && types
                                .get(i)
                                .is_some_and(|t| self.prime_deferred_continues(t, formal))
                        {
                            continue;
                        }
                        break;
                    };
                    if conditional.get(i).copied().unwrap_or(false)
                        && let Some(class) = self.bad_nested_of(formal)
                    {
                        if self.bad_wildcard_of(formal) != Some(class) {
                            return Some(BadPrime::at(class, ci));
                        }
                        if !matches!(a, Type::Null | Type::Error) {
                            let mut warn = Warner::new();
                            if mt.is_subtype_unchecked(
                                &mt.erasure(a),
                                &mt.erasure(formal),
                                &mut warn,
                            ) {
                                return Some(BadPrime::at(class, ci));
                            }
                        }
                    }
                    if call_like.get(i).copied().unwrap_or(false)
                        && let Some(class) = self.bad_nested_of(formal)
                    {
                        let mut warn = Warner::new();
                        let erasure_ok =
                            mt.is_subtype_unchecked(&mt.erasure(a), &mt.erasure(formal), &mut warn);
                        if erasure_ok || self.bad_wildcard_of(formal) != Some(class) {
                            return Some(BadPrime::at(class, ci));
                        }
                    }
                    let mut warn = Warner::new();
                    let ok = if self.bad_nested_of(formal).is_some() && !matches!(a, Type::Null) {
                        mt.is_subtype_unchecked(a, formal, &mut warn)
                    } else {
                        let (ae, fe) = (mt.erasure(a), mt.erasure(formal));
                        mt.is_subtype_unchecked(&ae, &fe, &mut warn)
                    };
                    if ok {
                        continue;
                    }
                    if let Some(class) = self.bad_class_direct(formal) {
                        return Some(BadPrime::at(class, ci));
                    }
                    break;
                }
            }
        }
        None
    }

    pub(crate) fn invoke_bad_candidate(
        &self,
        cands: &[crate::resolve::Cand],
        exprs: &[crate::ir::Expr],
        poly: &[Option<ast::Expr>],
        types: &[ArgType<'_>],
    ) -> Option<BadPrime> {
        if !cands.iter().any(|c| self.cand_may_be_bad(c)) {
            return None;
        }
        let args: Vec<Option<Type>> = exprs
            .iter()
            .enumerate()
            .map(|(i, e)| {
                if poly.get(i).is_some_and(Option::is_some) {
                    None
                } else if !e.is_error() {
                    Some(e.ty.clone())
                } else {
                    self.bad_arg_types.get(&e.pos).cloned()
                }
            })
            .collect();
        let call_like: Vec<bool> = exprs
            .iter()
            .map(|e| {
                !self.upcast_pos.contains_key(&e.pos)
                    && (self.bad_arg_types.contains_key(&e.pos) || call_arg(e))
            })
            .collect();
        let deferred: Vec<bool> = exprs
            .iter()
            .enumerate()
            .map(|(i, _)| poly.get(i).is_some_and(Option::is_some))
            .collect();
        let conditional: Vec<bool> = exprs
            .iter()
            .map(|e| {
                let mut eff = e;
                while let ExprKind::Seq { then, .. } = &eff.kind {
                    eff = then;
                }
                matches!(eff.kind, ExprKind::Conditional { .. })
            })
            .collect();
        let poly_args: Vec<Option<Type>> = exprs
            .iter()
            .enumerate()
            .map(|(i, e)| {
                (poly.get(i).is_some_and(Option::is_some) && !e.is_error()).then(|| e.ty.clone())
            })
            .collect();
        if let Some(prime) = self.bad_bound_or_scalar_prime(
            cands,
            &args,
            &deferred,
            &poly_args,
            types,
            &call_like,
            &conditional,
        ) {
            return Some(prime);
        }
        if !cands.iter().any(|c| {
            !c.inaccessible
                && c.bad_type_args.is_none()
                && (c.params.iter().any(|t| self.may_be_bad_class(t))
                    || c.unerased_params
                        .as_ref()
                        .is_some_and(|ps| ps.iter().any(|t| self.may_be_bad_class(t))))
        }) {
            return None;
        }
        for phase in 0..3 {
            let mut applicable = false;
            let mut bad_nulls: Vec<BadNullArg> = Vec::new();
            let mut bad_inapplicable: Vec<BadNullArg> = Vec::new();
            let mut clean_formals: Vec<Vec<Type>> = Vec::new();
            for (ci, c) in cands.iter().enumerate() {
                if c.inaccessible || c.bad_type_args.is_some() {
                    continue;
                }
                let params = c.unerased_params.as_deref().unwrap_or(&c.params);
                match self.check_bad_args(params, c.varargs, &args, phase, &call_like) {
                    Err(class) => return Some(BadPrime::at(class, ci)),
                    Ok((ok, cand_bad_null)) => {
                        applicable |= ok;
                        if ok
                            && let Some(class) =
                                self.bad_poly_arg(params, c.varargs, phase, &args, poly, exprs)
                        {
                            return Some(BadPrime::at(class, ci));
                        }
                        if ok {
                            match cand_bad_null {
                                Some(bad) => bad_nulls.push(bad),
                                None => clean_formals.push(self.formal_types(
                                    params,
                                    c.varargs,
                                    args.len(),
                                    phase,
                                )),
                            }
                        } else if let Some(bad) = cand_bad_null {
                            bad_inapplicable.push(bad);
                        }
                    }
                }
            }
            let comparable = |a: &Type, b: &Type| {
                let Some(mt) = self.types().mt else {
                    return true;
                };
                let (ae, be) = (mt.erasure(a), mt.erasure(b));
                let mut warn = Warner::new();
                let mut warn2 = Warner::new();
                mt.is_subtype_unchecked(&ae, &be, &mut warn)
                    || mt.is_subtype_unchecked(&be, &ae, &mut warn2)
            };
            let contended = |idx: usize, is_array: bool, formals: &[Type]| {
                clean_formals.iter().any(|clean| {
                    (!is_array || matches!(clean.get(idx), Some(Type::Array(_))))
                        && (0..idx).all(|j| {
                            formals
                                .get(j)
                                .is_some_and(|f| clean.get(j).is_some_and(|cf| comparable(f, cf)))
                        })
                })
            };
            let bad = bad_nulls
                .iter()
                .find(|(_, _, _, immediate, _)| *immediate)
                .or_else(|| {
                    bad_nulls
                        .iter()
                        .find(|(_, idx, is_array, _, formals)| contended(*idx, *is_array, formals))
                })
                .or_else(|| {
                    bad_inapplicable.iter().find(|(_, idx, is_array, _, _)| {
                        clean_formals.iter().any(|clean| {
                            !is_array || matches!(clean.get(*idx), Some(Type::Array(_)))
                        })
                    })
                });
            if let Some((class, _, _, _, _)) = bad {
                return Some(BadPrime::plain(*class));
            }
            if applicable {
                break;
            }
        }
        None
    }

    fn bad_poly_arg(
        &self,
        params: &[Type],
        is_varargs: bool,
        phase: u8,
        args: &[Option<Type>],
        poly: &[Option<ast::Expr>],
        exprs: &[crate::ir::Expr],
    ) -> Option<ClassId> {
        let mt = self.types().mt?;
        let varargs = phase == 2;
        if varargs && (!is_varargs || params.is_empty()) {
            return None;
        }
        let fixed = if varargs {
            params.len() - 1
        } else {
            params.len()
        };
        for (i, a) in args.iter().enumerate() {
            if a.is_some()
                || poly.get(i).is_none_or(Option::is_none)
                || exprs.get(i).is_some_and(|e| e.is_error())
            {
                continue;
            }
            let formal = if i < fixed {
                params.get(i).cloned()
            } else {
                params.last().and_then(|t| mt.elemtype(t))
            };
            if let Some(formal) = formal
                && let Some(class) = self.bad_class_anywhere_of(&formal)
            {
                return Some(class);
            }
        }
        None
    }

    fn formal_types(
        &self,
        params: &[Type],
        _is_varargs: bool,
        nargs: usize,
        phase: u8,
    ) -> Vec<Type> {
        let varargs = phase == 2;
        let fixed = if varargs {
            params.len().saturating_sub(1)
        } else {
            params.len()
        };
        (0..nargs)
            .map(|i| {
                if i < fixed {
                    params.get(i).cloned()
                } else {
                    params
                        .last()
                        .and_then(|t| self.types().mt.and_then(|mt| mt.elemtype(t)))
                }
                .unwrap_or(Type::Error)
            })
            .collect()
    }

    fn check_bad_args(
        &self,
        params: &[Type],
        is_varargs: bool,
        args: &[Option<Type>],
        phase: u8,
        call_like: &[bool],
    ) -> Result<(bool, Option<BadNullArg>), ClassId> {
        let Some(mt) = self.types().mt else {
            return Ok((false, None));
        };
        let varargs = phase == 2;
        if varargs && (!is_varargs || params.is_empty()) {
            return Ok((false, None));
        }
        if !varargs && args.len() != params.len() {
            return Ok((false, None));
        }
        let fixed = if varargs {
            params.len() - 1
        } else {
            params.len()
        };
        let mut bad_null = None;
        let mut formals: Vec<Type> = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let Some(a) = a else {
                formals.push(Type::Error);
                continue;
            };
            let formal = if i < fixed {
                params[i].clone()
            } else {
                match params.last().and_then(|t| mt.elemtype(t)) {
                    Some(t) => t,
                    None => return Ok((false, None)),
                }
            };
            formals.push(formal.clone());
            let nested = self.bad_nested_of(&formal);
            if matches!(a, Type::Null) {
                if let Some(class) = self.bad_class_of(&formal) {
                    bad_null.get_or_insert((
                        class,
                        i,
                        matches!(formal, Type::Array(_)),
                        self.bad_tv_bound_of(&formal).is_some(),
                        formals.clone(),
                    ));
                }
            } else if let Some(class) = self.bad_class_of(&formal) {
                return Err(class);
            } else if call_like.get(i).copied().unwrap_or(false)
                && let Some(class) = nested
            {
                if self.bad_wildcard_of(&formal) != Some(class) {
                    return Err(class);
                }
                let (ae, fe) = (mt.erasure(a), mt.erasure(&formal));
                let mut warn = Warner::new();
                let erasure_ok = if phase == 0 {
                    mt.is_subtype_unchecked(&ae, &fe, &mut warn)
                } else {
                    mt.is_convertible(&ae, &fe, &mut warn)
                };
                if erasure_ok {
                    return Err(class);
                }
            } else if !self.cx.sources.options.ecj.active
                && let Some(class) = self.bad_wildcard_of(&formal)
            {
                let (ae, fe) = (mt.erasure(a), mt.erasure(&formal));
                let mut warn = Warner::new();
                let erasure_ok = if phase == 0 {
                    mt.is_subtype_unchecked(&ae, &fe, &mut warn)
                } else {
                    mt.is_convertible(&ae, &fe, &mut warn)
                };
                if erasure_ok {
                    return Err(class);
                }
            }
            let (ae, fe) = (mt.erasure(a), mt.erasure(&formal));
            let mut warn = Warner::new();
            let ok = if phase == 0 {
                mt.is_subtype_unchecked(&ae, &fe, &mut warn)
            } else {
                mt.is_convertible(&ae, &fe, &mut warn)
            };
            if !ok {
                return Ok((false, bad_null));
            }
            if !self.cx.sources.options.ecj.active && nested.is_some() && !matches!(a, Type::Null) {
                let mut warn = Warner::new();
                let full = if phase == 0 {
                    mt.is_subtype_unchecked(a, &formal, &mut warn)
                } else {
                    mt.is_convertible(a, &formal, &mut warn)
                };
                if !full {
                    return Ok((false, None));
                }
            }
        }
        let applicable = args.len() >= fixed;
        Ok((applicable, applicable.then_some(bad_null).flatten()))
    }

    fn mref_name(m: &ast::MethodRef) -> Option<String> {
        if m.is_constructor_ref() {
            return None;
        }
        m.name().map(|t| ast::token_name(&t).to_string())
    }

    fn erroneous_mref_targs(&self, m: &ast::MethodRef) -> Option<String> {
        let ta = m.type_arguments()?;
        let shown: Vec<String> = ta
            .args()
            .map(|a| match &a {
                ast::Type::WildcardType(_) => None,
                other => match self.scope.resolve_type(other, &mut Vec::new()) {
                    Type::Error => Some(a.syntax().text().to_string().split_whitespace().collect()),
                    t => Some(self.types().display(&t)),
                },
            })
            .collect::<Option<_>>()?;
        Some(format!("<{}>", shown.join(",")))
    }

    fn mref_targs(&mut self, m: &ast::MethodRef) -> Option<Vec<Type>> {
        let ta = m.type_arguments()?;
        self.ecj_wildcard_argument(&ta);
        let mut diags = Vec::new();
        let r = self.scope.type_args(&ta, &mut diags);
        self.diags.extend(diags);
        for (n, t) in ta.args().zip(r.iter().flatten()) {
            self.deprecated_in(&n, t);
        }
        r
    }

    fn static_members_hidden(&self, site: &Type) -> bool {
        bounded_site(site) && (self.syms().ecj || self.upper_intersection(site).is_some())
    }

    fn site_class(&self, t: &Type) -> Option<ClassId> {
        match t {
            Type::Class(c) => Some(c.class),
            Type::Array(_) => Some(self.syms().object),
            other => self.types().erasure(other).class_id(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn search(
        &mut self,
        pos: TextSize,
        site: &Type,
        name: &str,
        args: &[Type],
        targs: Option<&[Type]>,
        static_sel: bool,
        unbound: bool,
        superref: bool,
    ) -> Search {
        let mt = self.types().mt.expect("merapi-types");
        let class = self.site_class(site);
        let mut out = Search {
            res: None,
            kind: StaticKind::Undefined,
            site: site.clone(),
            args: args.to_vec(),
            unbound,
            private: None,
            diamond: false,
        };
        let Some(class) = class else {
            return out;
        };
        let prev = std::mem::replace(&mut self.select_super, superref);
        let (mut cands, hidden, cap) =
            self.method_candidates_at_shared(pos, CAPTURE_SITE, site, class, name, targs);
        let bounded = self.static_members_hidden(site);
        if bounded {
            cands.retain(|c| !c.is_static() || !self.types().is_interface(c.owner));
        }
        let ecj = self.cx.sources.options.ecj.active;
        if ecj
            && cands.is_empty()
            && let Some(h) = &hidden
            && h.flags.contains(Flags::PRIVATE)
        {
            out.private = self.private_member_named(class, name);
        } else if cands.is_empty() {
            let bounds = self.flat_bounds(site, 0);
            for (i, b) in bounds.iter().enumerate() {
                let Some(c) = self.types().erasure(b).class_id() else {
                    continue;
                };
                let (mut found, _, _) = self.method_candidates_at_shared(
                    pos,
                    crate::resolve::CAPTURE_RECEIVER + 1 + i as u32,
                    b,
                    c,
                    name,
                    targs,
                );
                if !self.cx.sources.options.ecj.active {
                    found.retain(|f| !f.flags.contains(Flags::PRIVATE));
                }
                if bounded {
                    found.retain(|c| !c.is_static() || !self.types().is_interface(c.owner));
                }
                if !found.is_empty() {
                    cands = found;
                    break;
                }
            }
        }
        if cands.is_empty()
            && let Some(hidden) = hidden.as_deref().filter(|_| !ecj)
        {
            self.search_hidden(&mut out, &cap, hidden, args, targs);
            self.select_super = prev;
            return out;
        }
        if !cands.is_empty()
            && let Some(Type::Intersection(bounds)) = self.upper_intersection(site)
        {
            for (i, b) in bounds.components.iter().enumerate() {
                let Some(c) = self.types().erasure(b).class_id() else {
                    continue;
                };
                let role = crate::resolve::CAPTURE_RECEIVER + 1 + i as u32;
                let (found, _, _) = self.method_candidates_at_shared(pos, role, b, c, name, targs);
                for f in found.iter() {
                    let hidden = f.flags.contains(Flags::PRIVATE)
                        || f.is_static() && self.types().is_interface(f.owner);
                    if !hidden && !cands.iter().any(|x| x.method == f.method) {
                        cands.push(f.clone());
                    }
                }
            }
        }
        self.select_super = prev;
        let ids: Vec<MethodId> = cands.iter().filter_map(|c| c.method).collect();
        let arg_types: Vec<ArgType<'_>> = args.iter().cloned().map(ArgType::Standalone).collect();
        let mut res = mt.resolve_method(&cap, &ids, &arg_types, targs);
        if !self.syms().ecj
            && let Selection::Found(m) = res.selection
            && let Some(cand) = cands.iter().find(|c| c.method == Some(m))
            && (cand.inherited || cands.len() > 1)
            && let Some((choice, _)) = self.inherited_choice(site, class, cand)
        {
            res.selection = Selection::Found(choice);
            for c in res.candidates.iter_mut().filter(|c| c.method == m) {
                c.method = choice;
            }
        }
        out.kind = match &res.selection {
            Selection::Found(m) if !static_sel => from_flags(mt.method_flags(*m)),
            Selection::Found(_) | Selection::Ambiguous(_) => res
                .candidates
                .iter()
                .filter(|c| {
                    c.phase == res.phase && matches!(c.outcome, CandidateOutcome::Applicable(_))
                })
                .map(|c| from_flags(mt.method_flags(c.method)))
                .fold(StaticKind::Undefined, reduce),
            _ => StaticKind::Undefined,
        };
        if let Some(hidden) = hidden.as_deref().filter(|_| !ecj && !out.success()) {
            self.search_hidden(&mut out, &cap, hidden, args, targs);
        } else {
            out.res = Some(res);
        }
        out
    }

    #[cold]
    fn search_hidden(
        &self,
        out: &mut Search,
        site: &Type,
        hidden: &crate::resolve::HiddenCands,
        args: &[Type],
        targs: Option<&[Type]>,
    ) {
        let mt = self.types().mt.expect("merapi-types");
        let ids: Vec<MethodId> = hidden.cands.iter().filter_map(|c| c.method).collect();
        let order: Vec<usize> = (0..hidden.cands.len()).collect();
        let order = crate::resolve::scope_order(&hidden.cands, &order);
        let args: Vec<ArgType<'_>> = args.iter().cloned().map(ArgType::Standalone).collect();
        let raw = site.class_id().filter(|_| out.diamond);
        let mut res = match raw {
            Some(class) => mt.resolve_diamond(class, None, &ids, &args),
            None => mt.resolve_method(site, &ids, &args, targs),
        };
        match (&res.selection, &ids[..]) {
            (Selection::Found(m), [_]) => out.private = Some(*m),
            _ => {
                let mut order = order;
                let applicable = |i: usize| {
                    let method = hidden.cands[i].method;
                    method.is_some_and(|m| candidate_error(&res, m).is_none())
                };
                if let [first, next, ..] = order.as_mut_slice()
                    && applicable(*first)
                    && !applicable(*next)
                {
                    std::mem::swap(first, next);
                }
                let order = order.iter().rev();
                let listed = order.filter_map(|&i| hidden.cands[i].method).collect();
                res.selection = Selection::Inapplicable(listed);
                out.res = Some(res);
            }
        }
    }

    pub(crate) fn mref_lookup(
        &mut self,
        q: &Qual,
        m: &ast::MethodRef,
        args: &[Type],
        targs: Option<&[Type]>,
    ) -> Result<Lookup, LookupError> {
        let mt = self.types().mt.expect("merapi-types");
        let site = q.ty().clone();
        let static_sel = matches!(q, Qual::Type(_));
        let Some(name) = Self::mref_name(m) else {
            return self.ctor_lookup(&site, args, targs);
        };
        let mut array_site = site.clone();
        while matches!(array_site, Type::TypeVar(_) | Type::Captured(_)) {
            array_site = mt.upper_bound(&array_site);
        }
        let site = match (&array_site, &site) {
            (Type::Array(_), Type::Captured(_)) if self.syms().ecj => self.syms().object_type(),
            _ => site,
        };
        if name == "clone"
            && !(self.syms().ecj && !matches!(site, Type::Array(_)))
            && let Type::Array(_) = array_site
        {
            let site = array_site;
            let ok = if static_sel {
                let mut w = Warner::new();
                args.len() == 1 && mt.is_subtype_unchecked(&args[0], &site, &mut w)
            } else {
                args.is_empty()
            };
            if ok {
                return Ok(Lookup {
                    method: None,
                    kind: Kind::ArrayClone,
                    phase: Phase::Basic,
                    site,
                    args: args.to_vec(),
                    diamond: false,
                });
            }
        }
        let superref = matches!(q, Qual::Super(..));
        let pos = start(m.syntax());
        let bound = self.search(pos, &site, &name, args, targs, static_sel, false, superref);
        let mut unbound = None;
        if static_sel {
            let mut w = Warner::new();
            if !args.is_empty() && mt.is_subtype_unchecked(&args[0], &site, &mut w) {
                let class = self.site_class(&site);
                let site2 = match class {
                    Some(c) if mt.is_raw(&site) => mt
                        .as_super(&mt.upper_bound(&args[0]), c)
                        .unwrap_or_else(|| site.clone()),
                    _ => site.clone(),
                };
                unbound = Some(self.search(
                    pos,
                    &site2,
                    &name,
                    &args[1..],
                    targs,
                    static_sel,
                    true,
                    false,
                ));
            } else {
                unbound = Some(Search {
                    res: None,
                    kind: StaticKind::Undefined,
                    site: site.clone(),
                    args: Vec::new(),
                    unbound: true,
                    private: None,
                    diamond: false,
                });
            }
        }
        let chosen = match unbound {
            None => {
                if !bound.success() || bound.kind == StaticKind::NonStatic {
                    Ok(bound)
                } else {
                    Err((bound, BadRef::StaticInBound))
                }
            }
            Some(unb) => {
                let bsym_static = bound
                    .found()
                    .is_some_and(|m| mt.method_flags(m).contains(Flags::STATIC));
                let usym_static = unb
                    .found()
                    .is_some_and(|m| mt.method_flags(m).contains(Flags::STATIC));
                if bound.success()
                    && bsym_static
                    && (!unb.success() || unb.kind == StaticKind::Static)
                {
                    Ok(bound)
                } else if unb.success()
                    && unb.found().is_some()
                    && !usym_static
                    && (!bound.success() || bound.kind == StaticKind::NonStatic)
                {
                    Ok(unb)
                } else if bound.success() && unb.success() {
                    let clash = |s: &Search| {
                        s.found()
                            .is_some_and(|m| mt.method_flags(m).contains(Flags::CLASH))
                    };
                    if clash(&bound) {
                        let mut bound = bound;
                        if let (Some(res), Some(pick)) = (bound.res.as_mut(), unb.found()) {
                            res.selection = Selection::Found(pick);
                        }
                        Ok(bound)
                    } else if clash(&unb) {
                        Ok(bound)
                    } else {
                        Err((bound, BadRef::Ambiguous(Box::new(unb))))
                    }
                } else if bound.success() {
                    Err((bound, BadRef::InstanceInStatic))
                } else if unb.success() {
                    Err((unb, BadRef::StaticInUnbound))
                } else if bound.can_ignore() && !unb.can_ignore() {
                    Ok(unb)
                } else {
                    Ok(bound)
                }
            }
        };
        match chosen {
            Ok(s) => match s.found() {
                Some(method)
                    if !self.cx.sources.options.ecj.active
                        && self.cx.sources.options.javac >= 22
                        && matches!(site, Type::TypeVar(_) | Type::Captured(_))
                        && mt.method_flags(method).contains(Flags::PRIVATE) =>
                {
                    Err(LookupError {
                        fragment: String::new(),
                        target: false,
                        access: Some(method),
                    })
                }
                Some(method) => {
                    let kind = if mt.method_flags(method).contains(Flags::STATIC) {
                        Kind::Static
                    } else if s.unbound {
                        Kind::Unbound
                    } else if superref {
                        Kind::Super
                    } else {
                        Kind::Bound
                    };
                    let phase = s.res.as_ref().map(|r| r.phase).unwrap_or(Phase::Basic);
                    Ok(Lookup {
                        method: Some(method),
                        kind,
                        phase,
                        site: s.site,
                        args: s.args,
                        diamond: false,
                    })
                }
                None => {
                    let mut e = self.lookup_error(&s, &name, args, targs);
                    if targs.is_none()
                        && !self.cx.sources.options.ecj.active
                        && e.fragment.starts_with("cannot find symbol")
                        && let Some(shown) = self.erroneous_mref_targs(m)
                    {
                        e.fragment = e.fragment.replacen(
                            &format!(" {name}("),
                            &format!(" {shown}{name}("),
                            1,
                        );
                    }
                    Err(e)
                }
            },
            Err((s, bad)) => {
                let lookup = Lookup {
                    method: s.found().filter(|_| !self.syms().ecj),
                    kind: Kind::Bound,
                    phase: Phase::Basic,
                    site: s.site.clone(),
                    args: Vec::new(),
                    diamond: false,
                };
                match self.inaccessible_receiver(q, &lookup) {
                    Some(fragment) => Err(LookupError {
                        fragment,
                        target: true,
                        access: None,
                    }),
                    None => Err(self.bad_ref(&s, bad, &name)),
                }
            }
        }
    }

    fn ctor_lookup(
        &mut self,
        site: &Type,
        args: &[Type],
        targs: Option<&[Type]>,
    ) -> Result<Lookup, LookupError> {
        let mt = self.types().mt.expect("merapi-types");
        if let Type::Array(_) = site {
            let int = Type::Primitive(PrimitiveType::Int);
            for phase in [Phase::Basic, Phase::Box] {
                let ok = args.len() == 1
                    && if phase == Phase::Basic {
                        mt.is_subtype(&args[0], &int)
                    } else {
                        let mut w = Warner::new();
                        mt.is_convertible(&args[0], &int, &mut w)
                    };
                if ok {
                    return Ok(Lookup {
                        method: None,
                        kind: Kind::ArrayCtor,
                        phase,
                        site: site.clone(),
                        args: args.to_vec(),
                        diamond: false,
                    });
                }
            }
            let fragment = self.array_ctor_error(args);
            return Err(LookupError {
                fragment,
                target: true,
                access: None,
            });
        }
        let Some(class) = site.class_id() else {
            return Err(LookupError {
                fragment: String::new(),
                target: false,
                access: None,
            });
        };
        let enclosing_raw = match site {
            Type::Class(c) => {
                self.cx.sources.has_outer_instance(self.model(), class)
                    && match &c.outer {
                        Some(o) => mt.is_raw(o),
                        None => self
                            .cx
                            .sources
                            .outer_class(self.model(), class)
                            .is_some_and(|o| !mt.formals(o).is_empty()),
                    }
            }
            _ => false,
        };
        let raw = mt.is_raw(site) && !mt.own_type_params(class).is_empty() && !enclosing_raw;
        let (cands, hidden) = self.ctor_candidates(site, class, None);
        let ids: Vec<MethodId> = cands.iter().filter_map(|c| c.method).collect();
        let arg_types: Vec<ArgType<'_>> = args.iter().cloned().map(ArgType::Standalone).collect();
        let res = if raw {
            mt.resolve_diamond(class, None, &ids, &arg_types)
        } else {
            mt.resolve_method(site, &ids, &arg_types, targs)
        };
        match &res.selection {
            Selection::Found(m) => Ok(Lookup {
                method: Some(*m),
                kind: Kind::Ctor,
                phase: res.phase,
                site: site.clone(),
                args: args.to_vec(),
                diamond: raw,
            }),
            _ => {
                let mut s = Search {
                    kind: StaticKind::Undefined,
                    site: site.clone(),
                    args: args.to_vec(),
                    unbound: false,
                    res: Some(res),
                    private: None,
                    diamond: raw,
                };
                if let Some(hidden) = hidden.filter(|_| !self.syms().ecj)
                    && !matches!(
                        s.res.as_ref().map(|r| &r.selection),
                        Some(Selection::Ambiguous(_))
                    )
                {
                    self.search_hidden(&mut s, site, &hidden, args, targs);
                }
                Err(self.lookup_error(&s, "<init>", args, targs))
            }
        }
    }

    fn array_ctor_error(&self, args: &[Type]) -> String {
        let compact = self.syms().ecj || self.cx.sources.options.compact_diags;
        if args.len() == 1 && !compact {
            let shown = self.display(&args[0]);
            format!(
                "cannot create array from given types\n  required: int\n  found:    {shown}\n  reason:   argument mismatch; {shown} cannot be converted to int"
            )
        } else if args.len() == 1 {
            format!(
                "incompatible types: {} cannot be converted to int",
                self.display(&args[0])
            )
        } else {
            let found = match args.is_empty() {
                true => "no arguments".to_string(),
                false => self.types().display_list(args),
            };
            let reason = "actual and formal argument lists differ in length";
            match self.syms().ecj {
                true => format!(
                    "constructor Array in class Array cannot be applied to given types\n  required: int\n  found:    {found}\n  reason: {reason}"
                ),
                false => format!(
                    "cannot create array from given types\n  required: int\n  found:    {found}\n  reason:   {reason}"
                ),
            }
        }
    }

    fn compact_selection(&self, r: &merapi_types::Resolution) -> Selection {
        let options = &self.cx.sources.options;
        if let Selection::Inapplicable(list) = &r.selection
            && list.len() > 1
            && options.compact_diags
            && !options.ecj.active
        {
            let arity = |m: &MethodId| {
                let last = r.candidates.iter().rev();
                let mut last = last.filter(|c| c.method == *m && c.phase == r.phase);
                last.next().is_some_and(|c| {
                    use merapi_types::MethodCheckError::ArityMismatch;
                    matches!(
                        c.outcome,
                        CandidateOutcome::Inapplicable(ArityMismatch { .. })
                    )
                })
            };
            let kept: Vec<MethodId> = list.iter().copied().filter(|m| !arity(m)).collect();
            if !kept.is_empty() {
                return Selection::Inapplicable(kept);
            }
        }
        r.selection.clone()
    }

    fn site_params(&self, site: &Type, m: MethodId) -> Vec<Type> {
        let Some(info) = self.model().method(m) else {
            return Vec::new();
        };
        match self.types().mt {
            Some(mt) if !self.syms().ecj && !info.flags.contains(Flags::STATIC) => {
                let member = |p| mt.member_type_of(site, m.class, p, false);
                info.params.iter().map(member).collect()
            }
            _ => info.params.to_vec(),
        }
    }

    fn lookup_error(
        &self,
        s: &Search,
        name: &str,
        args: &[Type],
        targs: Option<&[Type]>,
    ) -> LookupError {
        let ecj = self.syms().ecj;
        let shown: Vec<Type> = match self.types().mt {
            Some(mt) if !ecj => args.iter().map(|t| mt.origin_type(t)).collect(),
            _ => Vec::new(),
        };
        let given = if ecj { &s.args[..] } else { &shown[..] };
        let args = self.types().display_list(given);
        let class = self.site_class(&s.site).unwrap_or(self.syms().object);
        let ctor = name == "<init>";
        let shown_name = match ctor {
            true if ecj => self.types().class_symbol(class),
            true => self.types().simple_name(class),
            false => name.to_string(),
        };
        let kind = if ctor { "constructor" } else { "method" };
        let owner_text = |m: MethodId| {
            let types = self.types();
            match types.syms.ecj {
                true => types.class_symbol(m.class),
                false => types.display(&types.this_type(m.class)),
            }
        };
        let owner_kind = |m: MethodId| match self.syms().ecj {
            true => self.types().kind_name(m.class),
            false => self.types().symbol_kind_name(m.class),
        };
        if let Some(hidden) = s.private.filter(|_| !ecj) {
            return LookupError {
                fragment: self.hidden_method_fragment(hidden),
                target: true,
                access: None,
            };
        }
        match s.res.as_ref().map(|r| self.compact_selection(r)).as_ref() {
            Some(Selection::Inapplicable(list)) if list.len() == 1 => {
                let r = s.res.as_ref().expect("resolution");
                let err = candidate_error(r, list[0]);
                let params = self.site_params(&s.site, list[0]);
                let required = if params.is_empty() {
                    "no arguments".to_string()
                } else {
                    self.types().display_list(&params)
                };
                let found = if given.is_empty() {
                    "no arguments".to_string()
                } else {
                    args
                };
                if let Some(merapi_types::MethodCheckError::ArgMismatch {
                    infer_vars: None,
                    detail,
                    ..
                }) = &err
                    && (ecj || self.cx.sources.options.compact_diags)
                {
                    let mut mentioned = params;
                    mentioned.push(self.types().this_type(list[0].class));
                    return LookupError {
                        fragment: format!(
                            "incompatible types: {}{}",
                            self.detail_message_at(detail, 2),
                            self.types().hidden(&mentioned)
                        ),
                        target: true,
                        access: None,
                    };
                }
                let noargs = matches!(
                    &err,
                    Some(
                        merapi_types::MethodCheckError::WrongNumberTypeArgs { .. }
                            | merapi_types::MethodCheckError::ExplicitParamDoNotConform { .. }
                    )
                );
                let reason = match err {
                    Some(e) => self.check_error_message(&e),
                    None => self.hidden_method_fragment(list[0]),
                };
                if noargs {
                    return LookupError {
                        fragment: format!(
                            "{kind} {shown_name} in {} {} cannot be applied to given types\n  reason: {}",
                            owner_kind(list[0]),
                            owner_text(list[0]),
                            crate::lambda::indent(&reason, 2)
                        ),
                        target: true,
                        access: None,
                    };
                }
                LookupError {
                    fragment: format!(
                        "{kind} {shown_name} in {} {} cannot be applied to given types\n  required: {required}\n  found:    {found}\n  reason: {}",
                        owner_kind(list[0]),
                        owner_text(list[0]),
                        reason
                    ),
                    target: true,
                    access: None,
                }
            }
            Some(Selection::Inapplicable(list)) => {
                let r = s.res.as_ref().expect("resolution");
                let args = match given.is_empty() && !ecj {
                    true => "no arguments".to_string(),
                    false => args,
                };
                let raw = self.types().syms.raw && !ecj;
                let mut details = Vec::new();
                let mut fragment = format!("no suitable {kind} found for {shown_name}({args})");
                for &m in list {
                    let err = candidate_error(r, m);
                    let Some(info) = self.model().method(m) else {
                        continue;
                    };
                    let params = self.site_params(&s.site, m);
                    let mut listed = self.types().display_list(&params);
                    if info.is_varargs() && !ecj && listed.ends_with("[]") {
                        listed.truncate(listed.len() - 2);
                        listed.push_str("...");
                    }
                    let sig = if ctor {
                        match raw {
                            true => format!("{}({})", self.types().class_symbol(m.class), listed),
                            false => {
                                let n = self.types().simple_name(m.class);
                                format!("{n}.{n}({listed})")
                            }
                        }
                    } else {
                        format!(
                            "{}.{}({})",
                            self.types().class_symbol(m.class),
                            info.name,
                            listed
                        )
                    };
                    let reason = match err {
                        Some(e) => self.check_error_message(&e),
                        None => self.hidden_method_fragment(m),
                    };
                    if raw {
                        let owner = self.types().class_display(m.class);
                        let member = match ctor {
                            true => format!("{}({})", self.types().class_symbol(m.class), listed),
                            false => sig.rsplit_once(&format!(".{}(", info.name)).map_or_else(
                                || sig.clone(),
                                |(_, params)| format!("{}({params}", info.name),
                            ),
                        };
                        details.push(self.inapplicable_detail(kind, &owner, &member, &reason));
                        continue;
                    }
                    fragment.push_str(&format!(
                        "\n    {kind} {sig} is not applicable\n      ({})",
                        crate::lambda::indent(&reason, 4)
                    ));
                }
                if raw {
                    fragment = format!(
                        "(compiler.misc.cant.apply.symbols: kindname.{kind}, {shown_name}, {}{})",
                        match given.is_empty() {
                            true => "compiler.misc.no.args",
                            false => args.as_str(),
                        },
                        self.inapplicable_details(details)
                    );
                }
                LookupError {
                    fragment,
                    target: true,
                    access: None,
                }
            }
            Some(Selection::Ambiguous(list)) if list.len() >= 2 => LookupError {
                fragment: format!(
                    "reference to {shown_name} is ambiguous\n  both {} and {} match",
                    self.mref_method_sig(list[0]),
                    self.mref_method_sig(list[1])
                ),
                target: true,
                access: None,
            },
            _ => {
                let location = match &s.site {
                    Type::TypeVar(_) | Type::Captured(_) if !self.cx.sources.options.ecj.active => {
                        format!("bound of type variable {}", self.display(&s.site))
                    }
                    Type::Class(c) if !ecj && !c.args.is_empty() => {
                        format!(
                            "{} {}",
                            self.types().kind_name(class),
                            self.display(&s.site)
                        )
                    }
                    _ => self.types().location(class),
                };
                let shown_targs = match targs {
                    Some(ts) if !ts.is_empty() => format!("<{}>", self.types().display_list(ts)),
                    _ => String::new(),
                };
                LookupError {
                    fragment: if location.is_empty() {
                        format!(
                            "cannot find symbol\n  symbol: {kind} {shown_targs}{shown_name}({args})"
                        )
                    } else {
                        format!(
                            "cannot find symbol\n  symbol:   {kind} {shown_targs}{shown_name}({args})\n  location: {location}"
                        )
                    },
                    target: false,
                    access: s.private,
                }
            }
        }
    }

    fn mref_method_sig(&self, m: MethodId) -> String {
        let Some(info) = self.model().method(m) else {
            return String::new();
        };
        let tvars = crate::check::type_params_prefix(self.types(), &info.type_params);
        let name = if info.is_constructor() {
            format!("constructor {tvars}{}", self.types().class_symbol(m.class))
        } else {
            format!("method {tvars}{}", info.name)
        };
        format!(
            "{name}({}) in {}",
            self.types().display_list(&info.params),
            self.types().class_symbol(m.class)
        )
    }

    fn bad_ref(&self, s: &Search, bad: BadRef, name: &str) -> LookupError {
        let sym = s
            .found()
            .or_else(|| {
                s.res.as_ref().and_then(|r| {
                    r.candidates
                        .iter()
                        .find(|c| matches!(c.outcome, CandidateOutcome::Applicable(_)))
                        .map(|c| c.method)
                })
            })
            .and_then(|m| self.model().method(m).map(|i| (m, i)));
        let sig = sym
            .map(|(_, i)| {
                let tvars = crate::check::type_params_prefix(self.types(), &i.type_params);
                format!(
                    "{tvars}{}({})",
                    i.name,
                    match self.syms().ecj {
                        true => self.types().display_list(&i.params),
                        false => self.types().method_params(None, &i.params, i.is_varargs()),
                    }
                )
            })
            .unwrap_or_else(|| name.to_string());
        if !self.syms().ecj && !matches!(bad, BadRef::Ambiguous(_)) && s.found().is_none() {
            return self.lookup_error(s, name, &s.args, None);
        }
        let fragment = match bad {
            BadRef::StaticInBound => {
                format!("unexpected static method {sig} found in bound lookup")
            }
            BadRef::StaticInUnbound => {
                format!("unexpected static method {sig} found in unbound lookup")
            }
            BadRef::InstanceInStatic => {
                format!("unexpected instance method {sig} found in unbound lookup")
            }
            BadRef::Ambiguous(other) => {
                let a = s
                    .found()
                    .map(|m| self.mref_method_sig(m))
                    .unwrap_or_default();
                let b = other
                    .found()
                    .map(|m| self.mref_method_sig(m))
                    .unwrap_or_default();
                format!("reference to {name} is ambiguous\n  both {a} and {b} match")
            }
        };
        LookupError {
            fragment,
            target: true,
            access: None,
        }
    }

    pub(crate) fn mref_instantiate(
        &self,
        l: &Lookup,
        targs: Option<&[Type]>,
        target: Target<'_>,
        pos: TextSize,
    ) -> Option<Instantiation<'static>> {
        self.mref_instantiate_checked(l, targs, target, pos)?.ok()
    }

    fn mref_instantiate_checked(
        &self,
        l: &Lookup,
        targs: Option<&[Type]>,
        target: Target<'_>,
        pos: TextSize,
    ) -> Option<Result<Instantiation<'static>, MethodCheckError>> {
        let mut r = self.mref_instantiate_selected(l, targs, target, pos);
        if let Some(Ok(Instantiation::Done(i))) = &mut r
            && !i.method_type.throws.is_empty()
            && let Some(m) = l.method
            && let Some(throws) = self.merged_thrown(&l.site, m, pos)
        {
            i.method_type.throws = throws;
        }
        r
    }

    fn merged_thrown(&self, site: &Type, m: MethodId, pos: TextSize) -> Option<Box<[Type]>> {
        let info = self.model().method(m)?;
        let kinds = Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0);
        if !info.flags.intersects(kinds) || !info.type_params.is_empty() {
            return None;
        }
        let class = self.site_class(site)?;
        let class = if self.types().is_subclass(class, m.class) {
            class
        } else {
            m.class
        };
        let name = info.name.as_str();
        let (cands, _, _) =
            self.method_candidates_at_shared(pos, CAPTURE_SITE, site, class, name, None);
        if !self.syms().ecj
            && let Some(cand) = self.equivalent_cand(&cands, m, site)
            && let Some((pick, throws)) = self.inherited_merge(site, class, cand)
            && pick == m
        {
            return throws.map(Vec::into_boxed_slice);
        }
        let found = cands.iter().find(|c| c.method == Some(m))?;
        info.flags
            .contains(Flags::ABSTRACT)
            .then(|| found.thrown.clone())
    }

    fn equivalent_cand<'f>(&self, cands: &'f [Cand], m: MethodId, site: &Type) -> Option<&'f Cand> {
        let mt = self.types().mt?;
        let wanted = mt.method_type(site, m);
        cands.iter().find(|c| {
            c.method.is_some_and(|other| {
                other == m || mt.override_equivalent(&mt.method_type(site, other), &wanted)
            })
        })
    }

    fn mref_instantiate_selected(
        &self,
        l: &Lookup,
        targs: Option<&[Type]>,
        target: Target<'_>,
        pos: TextSize,
    ) -> Option<Result<Instantiation<'static>, MethodCheckError>> {
        let mt = self.types().mt?;
        let formals: Vec<Type> = match (l.method, l.diamond) {
            (Some(m), false) => mt
                .method_type(&self.site_capture(pos, CAPTURE_SITE, &l.site), m)
                .params
                .to_vec(),
            _ => Vec::new(),
        };
        let args: Vec<ArgType<'static>> = l
            .args
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let mentioned = formals.iter().any(|f| crate::types::mentions_type(f, a));
                let u = match a {
                    Type::Captured(_) if !mentioned => mt.cvar_upper_bound(a),
                    _ => a.clone(),
                };
                ArgType::Standalone(self.mref_capture(pos, CAPTURE_PARAM + i as u32, &u))
            })
            .collect();
        let m = l.method?;
        let r = if l.diamond {
            let class = l.site.class_id()?;
            mt.check_diamond(class, None, m, &args, l.phase, target)
        } else {
            let cap = self.site_capture(pos, CAPTURE_SITE, &l.site);
            mt.check_method(&cap, m, &args, targs, l.phase, target)
        };
        if let Ok(Instantiation::Partial(p)) = &r {
            p.set_key(mref_key(pos));
        }
        Some(r)
    }

    pub(crate) fn mref_capture(&self, pos: TextSize, role: u32, t: &Type) -> Type {
        let Some(mt) = self.types().mt else {
            return t.clone();
        };
        let cap = match self
            .cx
            .mref_captures
            .borrow_mut()
            .entry((pos, role, t.clone()))
        {
            std::collections::hash_map::Entry::Occupied(e) => return e.get().clone(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let cap = mt.capture(t);
                e.insert(cap.clone());
                cap
            }
        };
        if pos != TextSize::from(u32::MAX) && self.cx.sources.options.ecj.active {
            let keys = self.ecj_capture_keys(t);
            self.cx
                .sources
                .record_ecj_capture(self.cx.scope.file_index, u32::from(pos), &keys);
        }
        cap
    }

    pub(crate) fn mref_result_capture(&self, pos: TextSize, t: &Type, free_var: bool) -> Type {
        if self.cx.sources.options.source >= 26 || !free_var {
            self.mref_capture(pos, CAPTURE_RESULT, t)
        } else {
            t.clone()
        }
    }

    pub(crate) fn ecj_capture_keys(&self, t: &Type) -> Vec<u64> {
        let mut keys = Vec::new();
        let mut cur = t.clone();
        while let Type::Class(c) = &cur {
            for (i, a) in c.args.iter().enumerate() {
                let Type::Wildcard(w) = a else {
                    continue;
                };
                if let Wildcard::Super(b) = &**w
                    && b.class_id() == Some(self.model().object_class())
                {
                    continue;
                }
                let kind = match &**w {
                    Wildcard::Unbounded => 0u8,
                    Wildcard::Extends(b) if b.class_id() == Some(self.model().object_class()) => 0,
                    Wildcard::Extends(_) => 1,
                    Wildcard::Super(_) => 2,
                };
                let bound = match &**w {
                    Wildcard::Extends(b) | Wildcard::Super(b)
                        if !(matches!(&**w, Wildcard::Extends(_))
                            && b.class_id() == Some(self.model().object_class())) =>
                    {
                        format!("{b:?}")
                    }
                    _ => String::new(),
                };
                let mut hasher = std::hash::DefaultHasher::new();
                std::hash::Hash::hash(&c.class, &mut hasher);
                std::hash::Hash::hash(&i, &mut hasher);
                std::hash::Hash::hash(&kind, &mut hasher);
                std::hash::Hash::hash(&bound, &mut hasher);
                keys.push(std::hash::Hasher::finish(&hasher));
            }
            match &c.outer {
                Some(o) => cur = o.clone(),
                None => break,
            }
        }
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    fn mref_missing_owner(
        &self,
        q: &Qual,
        lookup: &Lookup,
        desc: &MethodType,
        method: MethodId,
    ) -> String {
        let recv = if lookup.kind == Kind::Unbound {
            desc.params.first().cloned()
        } else {
            Some(q.ty().clone())
        };
        if let Some(recv) = recv
            && let Some(mt) = self.types().mt
        {
            let receiver = self.types().as_super(&recv, method.class).unwrap_or(recv);
            let captured = mt.capture(&receiver);
            if let Type::Class(c) = &captured
                && !c.args.is_empty()
            {
                return self.ecj_captured_type(&captured);
            }
        }
        self.types().class_symbol(method.class)
    }

    pub(crate) fn mref_result_type(&self, l: &Lookup, inst: &MethodType) -> Type {
        match l.kind {
            Kind::ArrayCtor | Kind::ArrayClone => l.site.clone(),
            Kind::Ctor if !l.diamond => l.site.clone(),
            _ => match l.method {
                Some(m) => self.get_class_result(m, &l.site, &inst.ret),
                None => inst.ret.clone(),
            },
        }
    }

    pub(crate) fn get_class_result(&self, m: MethodId, site: &Type, ret: &Type) -> Type {
        let Some(info) = self.model().method(m) else {
            return ret.clone();
        };
        let owner_ok = m.class == self.syms().object || self.types().is_interface(m.class);
        if !owner_ok
            || info.name.as_str() != "getClass"
            || !info.params.is_empty()
            || info.flags.contains(Flags::STATIC)
        {
            return ret.clone();
        }
        let erased = self.types().erasure(site);
        Type::parameterized(
            self.syms().class,
            vec![Type::Wildcard(std::sync::Arc::new(
                merapi_model::Wildcard::Extends(erased),
            ))],
            None,
        )
    }

    fn hidden_method_fragment(&self, id: MethodId) -> String {
        let Some(info) = self.model().method(id) else {
            return String::new();
        };
        let tvars = crate::check::type_params_prefix(self.types(), &info.type_params);
        let params = self
            .types()
            .method_params(None, &info.params, info.is_varargs());
        let name = match info.is_constructor() {
            true => self.types().class_symbol(id.class),
            false => info.name.to_string(),
        };
        let owner = self.types().class_symbol(id.class);
        let access = match () {
            () if info.flags.contains(Flags::PRIVATE) => "has private access in",
            () if info.flags.contains(Flags::PROTECTED) => "has protected access in",
            () => {
                return format!(
                    "{tvars}{name}({params}) is not public in {owner}; cannot be accessed from outside package"
                );
            }
        };
        format!("{tvars}{name}({params}) {access} {owner}")
    }

    fn private_member_named(&self, class: ClassId, name: &str) -> Option<MethodId> {
        for c in self.model().self_and_supertypes(class).ok()? {
            let Ok(info) = self.model().complete(c) else {
                continue;
            };
            if let Some(index) = info
                .methods
                .iter()
                .position(|m| m.name.as_str() == name && m.flags.contains(Flags::PRIVATE))
            {
                return Some(MethodId {
                    class: c,
                    index: index as u32,
                });
            }
        }
        None
    }

    pub(crate) fn javac_recover_mref(&mut self, m: &ast::MethodRef) -> bool {
        if self.types().mt.is_none() {
            return false;
        }
        let Some(q) = self.mref_qualifier(m) else {
            return true;
        };
        if crate::enter::is_erroneous_type(self.model(), q.ty()) {
            return true;
        }
        if m.is_constructor_ref() {
            return !self.constructor_ref_type(m, q.ty());
        }
        let targs = m
            .type_arguments()
            .and_then(|ta| self.scope.type_args(&ta, &mut Vec::new()));
        let params = self.recover_params.take().unwrap_or_default();
        match self.mref_lookup(&q, m, &params, targs.as_deref()) {
            Err(e) if !e.target && e.access.is_none() => {
                self.mref_error(m, e);
                true
            }
            _ => false,
        }
    }

    fn mref_error(&mut self, m: &ast::MethodRef, e: LookupError) {
        let node = m.syntax();
        let at = self.span_at(start(node), node);
        if let Some(id) = e.access {
            let sig = match self.model().method(id) {
                Some(info) => format!("{}({})", info.name, self.types().display_list(&info.params)),
                None => String::new(),
            };
            let owner = self.types().class_symbol(id.class);
            self.error(messages::PRIVATE_ACCESS, at, &[sig, owner]);
            return;
        }
        let what = if m.is_constructor_ref() {
            "constructor"
        } else {
            "method"
        };
        if e.target {
            let frag = format!(
                "invalid {what} reference\n  {}",
                e.fragment.replace('\n', "\n  ")
            );
            let frag = self.in_context(m.syntax(), &frag);
            self.functional_error(at, &frag, &e.fragment);
        } else {
            let detail = e.fragment.replace('\n', "\n  ");
            self.error(
                messages::INVALID_MREF,
                at,
                &[what.to_string(), detail, e.fragment.clone()],
            );
        }
    }

    pub fn method_ref_expr(&mut self, m: &ast::MethodRef, pt: Option<Type>) -> Expr {
        if self.cx.sources.options.ecj.active {
            return self.method_ref_expr_inner(m, pt);
        }
        let saved = self.missing_lookup.take();
        let missing = pt
            .as_ref()
            .filter(|_| !Self::invocation_arg(m.syntax()))
            .and_then(|pt| self.missing_functional(pt));
        let mark = self.diags.len();
        let out = self.method_ref_expr_inner(m, pt);
        if let Some(class) = missing {
            let at = self.span_of(m.syntax());
            self.push_missing(class, at, mark);
            self.missing_lookup = saved;
            return out;
        }
        if self.missing_lookup.is_some() {
            self.finish_missing_lookup(saved, Some(out.pos), false, None);
        } else {
            self.missing_lookup = saved;
        }
        out
    }

    fn explicit_targs_allowed(&mut self, m: &ast::MethodRef, c: &merapi_model::ClassType) -> bool {
        if let Some(written) = m.type_arguments()
            && c.args.is_empty()
            && !self.types().type_params(c.class).is_empty()
            && let Some(qualifier) = m.qualifier()
        {
            let place = match (written.args().next(), written.args().last()) {
                (Some(first), Some(last)) if self.syms().ecj => merapi_span::Span::new(
                    self.cx.file,
                    merapi_span::TextRange::new(
                        start(first.syntax()),
                        last.syntax().text_range().end(),
                    ),
                ),
                _ => self.span_of(qualifier.syntax()),
            };
            self.error(
                messages::INVALID_MREF,
                place,
                &[
                    "constructor".to_string(),
                    "cannot use raw constructor reference with explicit type parameters for constructor"
                        .to_string(),
                    "Explicit type arguments cannot be specified in raw constructor reference expression"
                        .to_string(),
                ],
            );
            return false;
        }
        true
    }

    fn constructor_ref_type(&mut self, m: &ast::MethodRef, ty: &Type) -> bool {
        let Some(q) = m.qualifier() else {
            return true;
        };
        if matches!(ty, Type::Primitive(_)) && !self.syms().ecj {
            let shown = self.display(ty);
            let at = self.span_of(q.syntax());
            self.error(messages::TYPE_FOUND_REQ_CLASS_ARRAY, at, &[shown]);
            return false;
        }
        let Type::Class(c) = ty else {
            return true;
        };
        let written = ast::Type::cast(q.syntax().clone());
        let at = match &written {
            _ if self.syms().ecj => self.span_of(q.syntax()),
            Some(t) => {
                let pos = crate::enter::javac_type_pos(t.syntax());
                self.span_at(pos, q.syntax())
            }
            None => self.span_of(q.syntax()),
        };
        let flags = self
            .model()
            .complete(c.class)
            .map_or(Flags(0), |info| info.flags);
        if flags.intersects(Flags(Flags::ABSTRACT.0 | Flags::INTERFACE.0)) {
            let shown = match self.syms().ecj {
                true => crate::unused::Short(self.model()).short_type(ty),
                false => self.types().class_symbol(c.class),
            };
            self.error(messages::ABSTRACT_INSTANTIATION, at, &[shown]);
            return false;
        }
        if self.enum_instantiation_error(c.class, at, ty) {
            return false;
        }
        let wildcard = c.args.iter().find(|a| matches!(a, Type::Wildcard(_)));
        let Some(wildcard) = wildcard else {
            return self.explicit_targs_allowed(m, c);
        };
        let shown = match self.syms().ecj {
            true => crate::unused::Short(self.model()).short_type(ty),
            false => self.display(wildcard),
        };
        self.error(messages::TYPE_FOUND_REQ_EXACT, at, &[shown]);
        false
    }

    #[cold]
    #[inline(never)]
    fn ecj_walk_reference(&self, m: &ast::MethodRef, class: ClassId) {
        let named = m.name().map(|t| ast::token_name(&t).to_string());
        let methods = named.and_then(|n| self.model().methods_named(class, &n).ok());
        let tolerated = methods.iter().flatten().any(|&id| {
            self.model().method(id).is_some_and(|i| {
                let mut types = i.params.iter().chain(std::iter::once(&i.ret));
                types.any(|t| crate::enter::mentions_unresolved_class(self.model(), t))
            })
        });
        if !tolerated {
            self.ecj_missing_lookup(class, m.syntax(), true, false);
        }
    }

    fn method_ref_expr_inner(&mut self, m: &ast::MethodRef, pt: Option<Type>) -> Expr {
        let node = m.syntax();
        let pos = start(node);
        let at = if self.cx.sources.options.ecj.active {
            let mut outer = node.clone();
            while let Some(parent) = outer.parent()
                && ast::ParenExpr::cast(parent.clone()).is_some()
            {
                outer = parent;
            }
            self.span_at(start(&outer), &outer)
        } else {
            self.span_at(pos, node)
        };
        if !self.speculative {
            self.cx.mref_unchecked.borrow_mut().remove(&u32::from(pos));
        }
        let pt = match pt {
            Some(Type::Error) => {
                if self.ecj_missing_target(node) {
                    self.functional_error(
                        at,
                        "",
                        "The target type of this expression must be a functional interface",
                    );
                }
                return Expr::error(pos);
            }
            Some(t)
                if !self.cx.sources.options.ecj.active
                    && crate::enter::is_erroneous_type(self.model(), &t) =>
            {
                return Expr::error(pos);
            }
            Some(t) if self.speculative => return Expr::new(ExprKind::Error, t, pos),
            Some(t) => t,
            None => {
                self.error(messages::UNEXPECTED_MREF, at, &[]);
                return Expr::error(pos);
            }
        };
        if self.types().mt.is_none() {
            self.unsupported(node, "method references");
            return Expr::error(pos);
        }
        let Some(q) = self.mref_qualifier(m) else {
            return Expr::error(pos);
        };
        if self.syms().ecj
            && let Qual::Type(ty) = &q
            && self.inaccessible_member_class(ty).is_some()
        {
            return Expr::error(pos);
        }
        if m.is_constructor_ref()
            && let Qual::Type(ty) = &q
            && !self.constructor_ref_type(m, ty)
        {
            return Expr::error(pos);
        }
        let targs = self.mref_targs(m);
        let mut mref_annos: Vec<crate::annotate::TypeAnno> = Vec::new();
        {
            let ctor = m.is_constructor_ref();
            if let Some(qualifier) = m.qualifier()
                && matches!(
                    qualifier,
                    ast::Expr::ClassType(_) | ast::Expr::ArrayType(_) | ast::Expr::PrimitiveType(_)
                )
                && let Some(qual_ty) = ast::Type::cast(qualifier.syntax().clone())
            {
                let code = if ctor { 0x45 } else { 0x46 };
                let start = mref_annos.len();
                self.expr_type_annotations(qual_ty.syntax(), &Type::Error);
                if self.syms().ecj {
                    self.check_package_annotations(&qual_ty);
                }
                mref_annos.extend(
                    self.collect_type_annos(m.syntax(), &qual_ty, q.ty())
                        .into_iter()
                        .map(|(c, p, _)| (c, p, code, 0)),
                );
                let type_dims = crate::annotate::type_array_depth(Some(&qual_ty));
                let segment = &mut mref_annos[start..];
                if self.cx.sources.options.javac < 26 && !self.syms().ecj {
                    let whole = match type_dims {
                        0 => self.inner_path(q.ty()),
                        _ => Vec::new(),
                    };
                    for entry in segment.iter_mut() {
                        let (dims, inner) = entry.1.split_at(type_dims.min(entry.1.len()));
                        if dims.len() == type_dims
                            && dims.iter().all(|step| *step == (0u8, 0u8))
                            && inner.iter().all(|step| *step == (1u8, 0u8))
                        {
                            entry.1.clone_from(&whole);
                        }
                    }
                }
                match type_dims {
                    0 => segment.sort_by_key(|entry| entry.1.iter().any(|step| step.0 > 1)),
                    _ => segment.sort_by_key(|entry| entry.1.len()),
                }
            }
            if let Some(name @ ast::Expr::FieldAccess(_)) = m.qualifier()
                && !self.syms().ecj
            {
                let code = if ctor { 0x45 } else { 0x46 };
                mref_annos.extend(
                    self.qualified_name_annotations(name.syntax(), q.ty())
                        .into_iter()
                        .map(|(c, p, _)| (c, p, code, 0)),
                );
            }
            if let Some(ta) = m.type_arguments() {
                let code = if ctor { 0x4A } else { 0x4B };
                for (i, a) in ta.args().enumerate() {
                    let ty = targs.as_ref().and_then(|ts| ts.get(i));
                    mref_annos.extend(
                        self.expr_type_annotations(a.syntax(), ty.unwrap_or(&Type::Error))
                            .into_iter()
                            .map(|(c, p, _)| (c, p, code, i as u8)),
                    );
                }
            }
        }
        if self.ecj_ill_formed_target(&pt, None, at) {
            return Expr::error(pos);
        }
        if self.ecj_missing_functional(&pt, node) {
            self.functional_error(
                at,
                "",
                "The target type of this expression must be a functional interface",
            );
            return Expr::error(pos);
        }
        let info = match self.target_info(&pt, None, false) {
            Ok(i) => i,
            Err(frag) => {
                self.functional_error(
                    at,
                    &self.in_context(node, &frag),
                    "The target type of this expression must be a functional interface",
                );
                return Expr::error(pos);
            }
        };
        self.check_synthetic_class(&info.target, pos, true);
        let desc = info.desc.clone();
        if self.cx.sources.options.ecj.active && !self.speculative {
            self.ecj_kosher_descriptor(&info.target, &desc, at);
        }
        if self.cx.sources.options.ecj.active && !self.speculative {
            let mut keys = self.ecj_capture_keys(q.ty());
            for p in desc.params.iter() {
                keys.extend(self.ecj_capture_keys(p));
            }
            self.cx
                .sources
                .record_ecj_capture(self.cx.scope.file_index, u32::from(pos), &keys);
        }
        if let Some(class) = self.mref_bad_candidate(&q, m, &desc.params, targs.as_deref()) {
            if let Some(d) = crate::enter::bad_class_file(self.model(), class, at) {
                self.diags.push(d);
            }
            return Expr::error(pos);
        }
        if !m.is_constructor_ref()
            && matches!(q, Qual::Expr(_) | Qual::Type(_))
            && let Some(class) = self.site_class(q.ty())
        {
            if self.syms().ecj && !crate::enter::hierarchy_complete(self.model(), class) {
                self.ecj_walk_reference(m, class);
            }
            let receiver = match &q {
                Qual::Expr(e) => Some(e.pos),
                _ => None,
            };
            self.start_missing_lookup(class, None, at, receiver);
        }
        if !self.syms().ecj
            && !self.speculative
            && self.cx.sources.options.javac < 24
            && m.is_constructor_ref()
            && let Qual::Type(ty) = &q
            && let Some(class) = ty.class_id()
            && self.cx.sources.has_outer_instance(self.model(), class)
        {
            let mark = self.diags.len();
            if self.outer_instance_of(class, false, None, pos).is_none() {
                let key = crate::ecj_messages::MISSING_ENCLOSING_INSTANCE;
                self.defer_missing_instance(mark, class, crate::unused::trimmed_range(node), key);
                let outer = self
                    .cx
                    .sources
                    .instance_outer_class(self.model(), class)
                    .map(Type::class)
                    .map(|t| self.display(&t))
                    .unwrap_or_default();
                let name = self
                    .model()
                    .complete(class)
                    .map(|i| i.simple_name.to_string())
                    .unwrap_or_default();
                let detail = format!(
                    "cannot access constructor {name}({})\n  an enclosing instance of type {outer} is not in scope",
                    self.types().display_list(&desc.params)
                );
                self.error(
                    messages::INVALID_MREF,
                    at,
                    &[
                        "constructor".to_string(),
                        detail.replace('\n', "\n  "),
                        detail,
                    ],
                );
                return Expr::error(pos);
            }
        }
        let mut lookup = match self.mref_lookup(&q, m, &desc.params, targs.as_deref()) {
            Ok(l) => l,
            Err(e) => {
                if self.cx.sources.options.ecj.active
                    && !self.speculative
                    && !m.is_constructor_ref()
                    && !e.fragment.starts_with("unexpected ")
                {
                    let name = Self::mref_name(m).unwrap_or_default();
                    let text = self.ecj_dangling_text(&q, &name, &desc);
                    self.functional_error(at, "invalid method reference", &text);
                } else {
                    self.mref_error(m, e);
                }
                return Expr::error(pos);
            }
        };
        if let Some(class) = lookup
            .method
            .and_then(|id| self.model().method(id))
            .and_then(|info| self.bad_class_of(&info.ret))
        {
            if let Some(d) = crate::enter::bad_class_file(self.model(), class, at) {
                self.diags.push(d);
            }
            return Expr::error(pos);
        }
        if let Some(fragment) = self.inaccessible_receiver(&q, &lookup) {
            if self.cx.sources.options.ecj.active
                && let Qual::Expr(e) = &q
                && let Some(info) = lookup.method.and_then(|id| self.model().method(id))
            {
                let short = crate::unused::Short(self.model());
                let site = self.ecj_hidden_intersection(&e.ty).unwrap_or_else(|| {
                    self.types()
                        .erasure(&e.ty)
                        .class_id()
                        .map_or_else(|| short.short_type(&e.ty), |c| self.ecj_site_name(&e.ty, c))
                });
                let params: Vec<String> = info.params.iter().map(|t| short.short_type(t)).collect();
                let text = format!(
                    "The type {site} does not define {}({}) that is applicable here",
                    info.name,
                    params.join(", ")
                );
                self.functional_error(at, &fragment, &text);
                return Expr::error(pos);
            }
            self.mref_error(
                m,
                LookupError {
                    fragment,
                    target: true,
                    access: None,
                },
            );
            return Expr::error(pos);
        }
        if lookup.kind == Kind::Static
            && matches!(&q, Qual::Type(Type::Class(c)) if !c.args.is_empty())
            && let Some(targs_node) = node
                .children_with_tokens()
                .take_while(|e| e.kind() != merapi_syntax::SyntaxKind::COLON2)
                .filter_map(|e| e.into_node())
                .find_map(|n| {
                    n.descendants()
                        .find(|d| d.kind() == merapi_syntax::SyntaxKind::TYPE_ARGUMENTS)
                })
        {
            let at = self.span_at(start(&targs_node), node);
            let frag =
                "The method reference has a parameterized qualifier but refers to a static method"
                    .to_string();
            self.error(
                messages::INVALID_MREF,
                at,
                &[
                    "method".to_string(),
                    "parameterized qualifier on static method reference".to_string(),
                    frag,
                ],
            );
            return Expr::error(pos);
        }
        if lookup.kind == Kind::Ctor
            && !self.speculative
            && let Some(class) = lookup.site.class_id()
            && self.cx.sources.has_outer_instance(self.model(), class)
        {
            let legacy = !self.cx.sources.options.ecj.active && self.cx.sources.options.javac < 24;
            let report = (!legacy).then_some(at);
            let mark = self.diags.len();
            if self.outer_instance_of(class, false, report, pos).is_none() {
                let key = crate::ecj_messages::MISSING_ENCLOSING_INSTANCE;
                self.defer_missing_instance(mark, class, crate::unused::trimmed_range(node), key);
                if legacy {
                    let outer = match &lookup.site {
                        Type::Class(c) => c.outer.clone(),
                        _ => None,
                    }
                    .or_else(|| {
                        self.cx
                            .sources
                            .instance_outer_class(self.model(), class)
                            .map(Type::class)
                    })
                    .map(|t| self.display(&t))
                    .unwrap_or_default();
                    let name = self
                        .model()
                        .complete(class)
                        .map(|i| i.simple_name.to_string())
                        .unwrap_or_default();
                    let detail = format!(
                        "cannot access constructor {name}({})\n  an enclosing instance of type {outer} is not in scope",
                        self.types().display_list(&lookup.args)
                    );
                    self.error(
                        messages::INVALID_MREF,
                        at,
                        &[
                            "constructor".to_string(),
                            detail.replace('\n', "\n  "),
                            detail,
                        ],
                    );
                }
                return Expr::error(pos);
            }
        }
        if matches!(q, Qual::Super(..))
            && let Some(id) = lookup.method
            && let Some(info) = self.model().method(id)
            && info.flags.contains(Flags::ABSTRACT)
            && !info.flags.contains(Flags::STATIC)
        {
            let desc = format!("{}({})", info.name, self.types().display_list(&info.params));
            let owner = self.types().class_symbol(id.class);
            self.error(
                messages::ABSTRACT_CANT_BE_ACCESSED_DIRECTLY,
                at,
                &["method".to_string(), desc, owner],
            );
            return Expr::error(pos);
        }
        let void = matches!(desc.ret, Type::Void);
        let target = if void {
            Target::None
        } else {
            Target::Assign(&desc.ret)
        };
        let mut unchecked = false;
        let mut targeted_error = None;
        let polymorphic = self
            .polymorphic_reference(&lookup, &desc)
            .filter(|_| !self.syms().ecj);
        if let Some(instance) = &polymorphic {
            if lookup.kind == Kind::Unbound {
                self.polymorphic_arity_error(at, &lookup, instance);
                return Expr::error(pos);
            }
            lookup.phase = Phase::Basic;
        }
        let inst = match lookup.kind {
            _ if let Some(instance) = polymorphic => instance,
            Kind::ArrayCtor => MethodType::new(
                vec![Type::Primitive(PrimitiveType::Int)],
                lookup.site.clone(),
                Vec::new(),
            ),
            Kind::ArrayClone => MethodType::new(Vec::new(), lookup.site.clone(), Vec::new()),
            _ => {
                let checked = self.mref_instantiate_checked(&lookup, targs.as_deref(), target, pos);
                let recorded = || {
                    self.nested_insts
                        .get(&mref_key(pos))
                        .filter(|i| i.method == lookup.method)
                        .map(|i| Ok(Instantiation::Done(Box::new(i.clone()))))
                };
                let checked = match checked {
                    Some(Err(_)) => recorded().or(checked),
                    checked => checked,
                };
                let arity_mismatch = matches!(
                    checked,
                    Some(Err(merapi_types::MethodCheckError::ArityMismatch { .. }))
                );
                let inst = match checked {
                    Some(Ok(i)) => Some(i),
                    Some(Err(e)) if !void => {
                        let checked =
                            |i: &Instantiation| !matches!(i, Instantiation::Done(d) if d.unchecked);
                        targeted_error = Some(e);
                        self.target_free_return(&lookup)
                            .then(|| {
                                self.mref_instantiate(&lookup, targs.as_deref(), Target::None, pos)
                            })
                            .flatten()
                            .filter(checked)
                    }
                    _ => None,
                };
                match inst {
                    Some(Instantiation::Done(i)) => {
                        unchecked = i.unchecked;
                        i.method_type.clone()
                    }
                    Some(Instantiation::Partial(p)) => {
                        let mt = self.types().mt.expect("merapi-types");
                        MethodType::new(lookup.args.clone(), p.return_type(mt), Vec::new())
                    }
                    None => {
                        if arity_mismatch
                            && !self.cx.sources.options.ecj.active
                            && let Some(method) = lookup.method
                            && let Some(info) = self.model().method(method)
                        {
                            let types = self.types();
                            let required = if info.params.is_empty() {
                                "no arguments".to_string()
                            } else {
                                types.display_list(&info.params)
                            };
                            let found = if lookup.args.is_empty() {
                                "no arguments".to_string()
                            } else {
                                types.display_list(&lookup.args)
                            };
                            let args = [
                                info.name.to_string(),
                                String::new(),
                                types.kind_name(method.class).to_string(),
                                types.class_symbol(method.class),
                                required,
                                found,
                                "actual and formal argument lists differ in length".to_string(),
                            ];
                            self.error(messages::CANT_APPLY_METHOD, at, &args);
                            return Expr::error(pos);
                        }
                        if let Some(text) =
                            self.ecj_mref_dangling(&q, m, &lookup, &desc, targs.as_deref())
                        {
                            self.functional_error(at, "invalid method reference", &text);
                        } else {
                            self.mref_return_error(at, &lookup, targeted_error.as_ref());
                        }
                        return Expr::error(pos);
                    }
                }
            }
        };
        let mut ecj_ast_thrown: Vec<String> = Vec::new();
        let mut ecj_missing_reported = false;
        let mut ecj_suppress_missing = false;
        let mut ecj_force_dangling = false;
        if self.cx.sources.options.ecj.active
            && !self.speculative
            && let Some(mid) = lookup.method
            && let Some(minfo) = self.model().method(mid)
        {
            let mut shown_ret = inst.ret.clone();
            let mut shown_params: Vec<Type> = inst.params.to_vec();
            let mut shown_thrown: Vec<Type> = inst.throws.to_vec();
            let mut explicit_targs = targs.is_some();
            if targs.is_none()
                && let Some(ta) = m.type_arguments()
            {
                explicit_targs = true;
                let from: Vec<merapi_model::TypeVarId> = minfo.type_params.to_vec();
                let synth: Vec<Type> = ta
                    .args()
                    .map(|a| self.scope.ecj_preserved_type(&a))
                    .collect();
                shown_params = minfo
                    .params
                    .iter()
                    .map(|p| self.types().subst(p, &from, &synth))
                    .collect();
                shown_ret = self.types().subst(&minfo.ret, &from, &synth);
                shown_thrown = minfo
                    .throws
                    .iter()
                    .map(|t| self.types().subst(t, &from, &synth))
                    .collect();
            }
            if lookup.kind == Kind::Ctor {
                shown_ret = Type::Void;
            }
            let desc_params: &[Type] = if lookup.kind == Kind::Unbound && !desc.params.is_empty() {
                &desc.params[1..]
            } else {
                &desc.params
            };
            let ecj_missing = self.ecj_mref_missing_info(
                mid,
                &shown_params,
                &shown_ret,
                &shown_thrown,
                minfo.flags.contains(Flags::VARARGS),
                lookup.kind == Kind::Ctor,
                explicit_targs,
                desc_params,
                Some(&desc.ret),
            );
            if targs.is_none()
                && m.type_arguments().is_none()
                && lookup.kind != Kind::Ctor
                && !minfo.flags.contains(Flags::VARARGS)
            {
                let mvars: Vec<TypeVarId> = minfo
                    .type_params
                    .iter()
                    .copied()
                    .filter(|v| {
                        self.ecj_mref_bounds(mid, *v)
                            .1
                            .first()
                            .is_some_and(|(_, missing)| *missing)
                    })
                    .collect();
                if !mvars.is_empty() {
                    let mentions = |t: &Type| {
                        let mut vars = HashSet::new();
                        self.ecj_type_vars(t, &mut vars);
                        mvars.iter().any(|v| vars.contains(v))
                    };
                    let param_mentions = minfo.params.iter().any(&mentions);
                    if !param_mentions {
                        let ret_mentions = mentions(&minfo.ret);
                        let ret_bare = matches!(&minfo.ret, Type::TypeVar(v) if mvars.contains(v));
                        let unchecked: Vec<bool> = desc_params
                            .iter()
                            .zip(minfo.params.iter())
                            .map(|(d, f)| self.ecj_unchecked_mref_arg(d, f))
                            .collect();
                        let unchecked_any = unchecked.iter().any(|b| *b);
                        let ret_top_wild = minfo.ret == Type::Error
                            || shown_ret == Type::Error
                            || [&minfo.ret, &shown_ret].iter().any(|t| {
                                matches!(t, Type::Class(c) if c.args.iter().any(|a| matches!(a, Type::Wildcard(_))))
                            });
                        if unchecked_any {
                            let second_trivial = minfo.params.get(1).is_some_and(|p| {
                                matches!(p, Type::Class(c) if !c.args.is_empty() && c.args.iter().all(|a| match a {
                                    Type::Wildcard(w) => match &**w {
                                        Wildcard::Unbounded => true,
                                        Wildcard::Extends(b) => self.ecj_is_object_ty(b),
                                        Wildcard::Super(_) => false,
                                    },
                                    _ => false,
                                }))
                            });
                            if ret_bare
                                || (minfo.type_params.len() >= 2 && ret_mentions)
                                || (unchecked.first().is_some_and(|b| *b)
                                    && second_trivial
                                    && ret_mentions)
                            {
                                ecj_force_dangling = true;
                            } else {
                                ecj_suppress_missing = true;
                            }
                        } else if ret_top_wild {
                            ecj_force_dangling = true;
                        }
                    }
                }
            }
            if !ecj_suppress_missing
                && !ecj_force_dangling
                && let Some((shown_params, missing, ast_thrown)) = ecj_missing.clone()
            {
                ecj_missing_reported = true;
                ecj_ast_thrown = ast_thrown;
                let owner = self.mref_missing_owner(&q, &lookup, &desc, mid);
                let name = if lookup.kind == Kind::Ctor {
                    "<init>".to_string()
                } else {
                    minfo.name.to_string()
                };
                self.error(
                    messages::MISSING_TYPE_IN_METHOD,
                    at,
                    &[owner, name, shown_params, missing],
                );
            }
        }
        if ecj_force_dangling
            && !ecj_missing_reported
            && let Some(name) = Self::mref_name(m)
        {
            let text = self.ecj_dangling_text(&q, &name, &desc);
            self.functional_error(at, "invalid method reference", &text);
            return Expr::error(pos);
        }
        if !ecj_missing_reported
            && let Some(text) = self.ecj_mref_dangling(&q, m, &lookup, &desc, targs.as_deref())
        {
            self.functional_error(at, "invalid method reference", &text);
            return Expr::error(pos);
        }
        if !ecj_missing_reported
            && !ecj_suppress_missing
            && let Some((params, name, missing)) =
                self.ecj_mref_container_missing(&lookup, &desc, targs.as_deref())
            && let Some(mid) = lookup.method
        {
            let owner = self.types().class_symbol(mid.class);
            self.error(
                messages::MISSING_TYPE_IN_METHOD,
                at,
                &[owner, name, params, missing],
            );
            return Expr::error(pos);
        }
        let mut res_ty = self.mref_result_type(&lookup, &inst);
        let raw_site = self.warn_raw_mref(&lookup, node, at);
        if unchecked {
            if !(lookup.kind == Kind::Ctor && !lookup.diamond) {
                res_ty = self.types().erasure(&res_ty);
            }
            self.warn_unchecked_mref(&lookup, at);
        }
        if !raw_site {
            self.warn_varargs_mref(&lookup, &inst, at);
        }
        if !void {
            let mt = self.types().mt.expect("merapi-types");
            if let Some((from, to)) = self
                .nested_insts
                .get(&mref_key(pos))
                .filter(|i| i.method == lookup.method)
                .and_then(|i| i.captured_ret.clone())
            {
                self.cx
                    .mref_captures
                    .borrow_mut()
                    .entry((pos, CAPTURE_RESULT, from))
                    .or_insert(to);
            }
            let captured =
                self.mref_result_capture(pos, &res_ty, matches!(desc.ret, Type::Infer(_)));
            let mut w = Warner::new();
            let ok = !matches!(res_ty, Type::Void)
                && (matches!(res_ty, Type::Error)
                    || mt.is_assignable(&captured, &desc.ret, None, &mut w));
            if ok
                && w.has_non_silent_unchecked()
                && !self.syms().ecj
                && !self.checked_in_argument(node)
            {
                self.warn_unchecked_assign(at, &res_ty, &desc.ret);
            }
            if !ok && targeted_error.is_some() {
                self.mref_return_error(at, &lookup, targeted_error.as_ref());
                return Expr::error(pos);
            }
            if !ok {
                let frag = format!(
                    "bad return type in method reference\n  {} cannot be converted to {}",
                    self.display(&res_ty),
                    self.display(&desc.ret)
                );
                let frag = self.in_context(node, &frag);
                let ecj = if self.syms().ecj {
                    match lookup.kind {
                        Kind::Ctor => format!(
                            "The constructed object of type {} is incompatible with the descriptor's return type: {}",
                            self.display(&res_ty),
                            self.display(&desc.ret)
                        ),
                        Kind::ArrayCtor => format!(
                            "Constructed array {} cannot be assigned to {} as required in the interface descriptor  ",
                            self.display(&res_ty),
                            self.display(&desc.ret)
                        ),
                        _ => {
                            let owner = lookup
                                .method
                                .map(|id| {
                                    let site = self.site_capture(pos, CAPTURE_SITE, &lookup.site);
                                    self.types()
                                        .mt
                                        .and_then(|mt| mt.as_super(&site, id.class))
                                        .unwrap_or_else(|| Type::class(id.class))
                                })
                                .unwrap_or_else(|| lookup.site.clone());
                            format!(
                                "The type of {}({}) from the type {} is {}, this is incompatible with the descriptor's return type: {}",
                                Self::mref_name(m).unwrap_or_default(),
                                self.types().display_list(&inst.params),
                                self.ecj_captured_type(&owner),
                                self.display(&res_ty),
                                self.display(&desc.ret)
                            )
                        }
                    }
                } else {
                    format!(
                        "The type of {}() from the type {} is {}, this is incompatible with the descriptor's return type: {}",
                        Self::mref_name(m).unwrap_or_default(),
                        self.display(q.ty()),
                        self.display(&res_ty),
                        self.display(&desc.ret)
                    )
                };
                self.functional_error(at, &frag, &ecj);
                return Expr::error(pos);
            }
        }
        self.check_mref_thrown(&inst, &desc, at);
        if self.cx.sources.options.ecj.active {
            for name in &ecj_ast_thrown {
                let covered = desc.throws.iter().any(|d| self.types().display(d) == *name)
                    || inst.throws.iter().any(|t| self.types().display(t) == *name);
                if !covered {
                    self.error(
                        messages::INCOMPATIBLE_THROWN_MREF,
                        at,
                        std::slice::from_ref(name),
                    );
                }
            }
        }
        self.check_mref_deprecated(&lookup, &inst, at);
        if self.cx.sources.options.ecj.active
            && lookup.kind == Kind::Static
            && let Some(mid) = lookup.method
            && Self::ecj_indirect(q.ty(), mid.class)
        {
            let short = crate::unused::Short(self.model());
            let name = self
                .model()
                .method(mid)
                .map(|i| i.name.to_string())
                .unwrap_or_default();
            let args = [
                self.ecj_static_owner(q.ty(), mid.class),
                name,
                short.params(mid),
            ];
            let whole = merapi_span::Span::new(self.cx.file, crate::unused::trimmed_range(node));
            self.warn(
                "static",
                crate::ecj_messages::INDIRECT_ACCESS_TO_STATIC_METHOD,
                whole,
                &args,
            );
        }
        if !self.syms().ecj {
            self.check_accessible_type(&info.target, Some(at), true);
            if info.target != pt && !self.types().is_subtype(&info.target, &pt) {
                let detail = Self::explicit_mismatch_detail(node, info.target, pt);
                let shown = detail.shown_types();
                let text = self.numbered(&shown, || {
                    let frag = crate::lambda::render_detail(self, &detail, 2);
                    format!("{frag}{}", self.where_clause(&shown))
                });
                self.error(messages::PROB_FOUND_REQ, at, &[text]);
                return Expr::error(pos);
            }
        }
        if crate::identity::candidate(&pt)
            && self.identity_on()
            && let Some(qualifier) = node.first_child()
        {
            let qpos = match qualifier.kind() {
                merapi_syntax::SyntaxKind::CLASS_TYPE | merapi_syntax::SyntaxKind::ARRAY_TYPE => {
                    crate::enter::javac_type_pos(&qualifier)
                }
                _ => crate::attr::pref(&qualifier),
            };
            self.identity_type_at(&pt, qpos);
        }
        if targs.is_some() {
            self.identity_type_args(lookup.method, m.type_arguments(), targs.as_deref());
        }
        self.build_mref(q, lookup, inst, &info, pos, mref_annos)
    }

    fn warn_raw_mref(
        &mut self,
        lookup: &Lookup,
        node: &merapi_syntax::SyntaxNode,
        at: merapi_span::Span,
    ) -> bool {
        let (Some(m), Some(mt)) = (lookup.method, self.types().mt) else {
            return false;
        };
        if self.syms().ecj || lookup.diamond || lookup.kind == Kind::Static {
            return false;
        }
        if lookup.kind == Kind::Unbound
            && mt.is_raw(&lookup.site)
            && let Some(qualifier) = node.first_child()
        {
            self.check_raw_type(&lookup.site, &qualifier);
        }
        let Some(raw) = mt.as_outer_super(&lookup.site, m.class) else {
            return false;
        };
        if !mt.is_raw(&raw) {
            return false;
        }
        let info = self.model().method(m).expect("method info");
        if info.params.iter().any(|p| mt.erasure(p) != *p) {
            let declared = MethodType::new(info.params.to_vec(), info.ret.clone(), Vec::new());
            let cand = self.mref_cand(m, &declared);
            self.warn_unchecked_call(&cand, &raw, at);
        }
        true
    }

    fn warn_varargs_mref(&mut self, lookup: &Lookup, inst: &MethodType, at: merapi_span::Span) {
        let info = lookup.method.and_then(|m| self.model().method(m));
        if self.syms().ecj
            || lookup.phase != Phase::Varargs
            || info.is_none_or(|i| i.flags.contains(Flags::SAFE_VARARGS))
        {
            return;
        }
        if let Some(last) = inst.params.last()
            && !self.types().is_reifiable(last)
        {
            let shown = self.display(last);
            let key = messages::UNCHECKED_GENERIC_ARRAY_CREATION;
            self.warn("unchecked", key, at, &[shown]);
        }
    }

    fn polymorphic_reference(&self, lookup: &Lookup, desc: &MethodType) -> Option<MethodType> {
        let info = self.model().method(lookup.method?)?;
        if !info.flags.contains(Flags::SIGNATURE_POLYMORPHIC) {
            return None;
        }
        let ret = if info.ret == self.syms().object_type() {
            desc.ret.clone()
        } else {
            info.ret.clone()
        };
        Some(MethodType::new(
            desc.params.to_vec(),
            ret,
            desc.throws.to_vec(),
        ))
    }

    fn polymorphic_arity_error(
        &mut self,
        at: merapi_span::Span,
        lookup: &Lookup,
        instance: &MethodType,
    ) {
        let Some(method) = lookup.method else {
            return;
        };
        let types = self.types();
        let list = |shown: &[Type]| match shown {
            [] => "no arguments".to_string(),
            shown => types.display_list(shown),
        };
        let args = [
            self.model()
                .method(method)
                .map(|i| i.name.to_string())
                .unwrap_or_default(),
            String::new(),
            types.kind_name(method.class).to_string(),
            types.class_symbol(method.class),
            list(&instance.params),
            list(&lookup.args),
            "actual and formal argument lists differ in length".to_string(),
        ];
        self.error(messages::CANT_APPLY_METHOD, at, &args);
    }

    fn polymorphic_instance(
        &self,
        lookup: &Lookup,
        desc: &MethodType,
        pos: TextSize,
    ) -> Option<MethodType> {
        let mut instance = self.polymorphic_reference(lookup, desc)?;
        if lookup.kind == Kind::Unbound {
            instance.params = desc.params.iter().skip(1).cloned().collect();
        }
        let key = (pos, POLYMORPHIC_RETURN, self.syms().object_type());
        if let Some(ret) = self.cx.mref_captures.borrow().get(&key) {
            instance.ret = ret.clone();
        }
        Some(instance)
    }

    fn erased_descriptor(&self, inst: &MethodType) -> Symbol {
        let types = self.types();
        let params: Vec<Type> = inst.params.iter().map(|p| types.erasure(p)).collect();
        let ret = types.erasure(&inst.ret);
        Symbol::intern(&merapi_model::types::method_descriptor(
            &params,
            &ret,
            self.model(),
        ))
    }

    fn mref_cand(&self, method: MethodId, inst: &MethodType) -> Cand {
        let minfo = self.model().method(method).expect("method info");
        let polymorphic = minfo.flags.contains(Flags::SIGNATURE_POLYMORPHIC);
        Cand {
            owner: method.class,
            name: minfo.name,
            params: inst.params.iter().cloned().collect(),
            unerased_params: None,
            varargs: minfo.flags.contains(Flags::VARARGS),
            flags: minfo.flags,
            ret: inst.ret.clone(),
            descriptor: if polymorphic {
                self.erased_descriptor(inst)
            } else {
                minfo.descriptor
            },
            thrown: inst.throws.clone(),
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
            method: Some(method),
            via: None,
            inaccessible: false,
            unmerged: false,
            overridden_varargs: None,
            may_be_bad: std::cell::Cell::new(None),
        }
    }

    fn warn_unchecked_mref(&mut self, lookup: &Lookup, at: merapi_span::Span) {
        if let Some(m) = lookup.method {
            self.warn_unchecked_ref(m, &lookup.args, at);
        }
    }

    pub(crate) fn clear_pending_unchecked_refs(&mut self, range: merapi_span::TextRange) {
        let mut table = self.cx.mref_unchecked.borrow_mut();
        let keys: Vec<u32> = table
            .range(u32::from(range.start())..u32::from(range.end()))
            .map(|(k, _)| *k)
            .collect();
        for k in keys {
            table.remove(&k);
        }
    }

    pub(crate) fn warn_pending_unchecked_refs(&mut self, range: merapi_span::TextRange) {
        if self.speculative {
            return;
        }
        let pending: Vec<(u32, (MethodId, Vec<Type>))> = {
            let mut table = self.cx.mref_unchecked.borrow_mut();
            let keys: Vec<u32> = table
                .range(u32::from(range.start())..u32::from(range.end()))
                .map(|(k, _)| *k)
                .collect();
            keys.into_iter()
                .filter_map(|k| table.remove(&k).map(|v| (k, v)))
                .collect()
        };
        for (pos, (m, args)) in pending {
            let at = merapi_span::Span::new(
                self.cx.file,
                merapi_span::TextRange::empty(TextSize::from(pos)),
            );
            self.warn_unchecked_ref(m, &args, at);
        }
    }

    pub(crate) fn warn_unchecked_ref(&mut self, m: MethodId, args: &[Type], at: merapi_span::Span) {
        let Some(info) = self.model().method(m) else {
            return;
        };
        let ctor = info.is_constructor();
        let javac_name = info.name.to_string();
        let name = if ctor {
            self.types().class_symbol(m.class)
        } else {
            javac_name.clone()
        };
        let list = |a: &Self, ts: &[Type]| {
            if ts.is_empty() {
                "no arguments".to_string()
            } else {
                a.types().display_list(ts)
            }
        };
        let mentioned: Vec<Type> = info.params.iter().chain(args.iter()).cloned().collect();
        let (required, found) = self.numbered(&mentioned, || {
            (
                list(self, &info.params),
                format!("{}{}", list(self, args), self.where_clause(&mentioned)),
            )
        });
        let kind = if ctor { "constructor" } else { "method" };
        let owner_kind = self.types().javac_kind_name(m.class).to_string();
        let owner = self.types().class_symbol(m.class);
        self.warn(
            "unchecked",
            messages::UNCHECKED_METH_INVOCATION_APPLIED,
            at,
            &[
                kind.to_string(),
                name,
                owner_kind,
                owner,
                required,
                found,
                javac_name,
            ],
        );
    }

    fn mref_return_error(
        &mut self,
        at: merapi_span::Span,
        lookup: &Lookup,
        e: Option<&MethodCheckError>,
    ) {
        let Some(e) = e else {
            let frag = "bad return type in method reference".to_string();
            self.functional_error(at, &frag, &frag);
            return;
        };
        let frag = format!(
            "bad return type in lambda expression\n  {}",
            self.check_error_message(e)
        );
        let msg = format!(
            "{}{}{}",
            crate::lambda::indent(&frag, 2),
            self.where_clause(&self.mref_tvars(lookup)),
            self.types().take_capture_where()
        );
        self.error(messages::FUNCTIONAL_PROB, at, &[msg, frag]);
    }

    fn ecj_is_object_ty(&self, ty: &Type) -> bool {
        matches!(ty, Type::Class(c) if c.class == self.syms().object && c.args.is_empty() && c.outer.is_none())
    }

    fn ecj_bound_parameterized(&self, t: &Type) -> bool {
        let Type::Class(c) = t else {
            return false;
        };
        c.args.iter().any(|a| match a {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => false,
                Wildcard::Extends(b) | Wildcard::Super(b) => !self.ecj_is_object_ty(b),
            },
            _ => true,
        })
    }

    fn ecj_unchecked_mref_arg(&self, desc_arg: &Type, formal: &Type) -> bool {
        let (Type::Class(d), Type::Class(f)) = (desc_arg, formal) else {
            return false;
        };
        d.args.is_empty() && d.class == f.class && self.ecj_bound_parameterized(formal)
    }

    fn ecj_decl_descriptor_params(&self, desc: &MethodType) -> Option<Vec<Type>> {
        if !self.cx.sources.options.ecj.active {
            return None;
        }
        let hint = self.ecj_decl_expected.as_ref()?;
        let original = self.target_info(hint, None, false).ok()?;
        (original.desc.params.len() == desc.params.len()).then(|| original.desc.params.to_vec())
    }

    fn ecj_dangling_text(&self, q: &Qual, name: &str, desc: &MethodType) -> String {
        let ty = q.ty();
        let short = crate::unused::Short(self.model());
        let site = match ty {
            Type::Captured(c) if matches!(c.upper(), Type::Array(_)) => self.ecj_captured_type(ty),
            _ => self
                .types()
                .erasure(ty)
                .class_id()
                .map_or_else(|| short.short_type(ty), |c| self.ecj_site_name(ty, c)),
        };
        let params = self
            .ecj_decl_descriptor_params(desc)
            .unwrap_or_else(|| desc.params.to_vec());
        let captured: Vec<Type> = params
            .iter()
            .map(|t| {
                self.types()
                    .mt
                    .map_or_else(|| t.clone(), |mt| mt.capture(t))
            })
            .collect();
        let params = self.ecj_captured_types(&captured);
        format!("The type {site} does not define {name}({params}) that is applicable here")
    }

    fn ecj_type_vars(&self, t: &Type, out: &mut HashSet<TypeVarId>) {
        match t {
            Type::Array(e) => self.ecj_type_vars(e, out),
            Type::Class(c) => {
                if let Some(o) = &c.outer {
                    self.ecj_type_vars(o, out);
                }
                for a in &c.args {
                    self.ecj_type_vars(a, out);
                }
            }
            Type::TypeVar(v) => {
                out.insert(*v);
            }
            Type::Wildcard(w) => {
                if let Wildcard::Extends(b) | Wildcard::Super(b) = &**w {
                    self.ecj_type_vars(b, out);
                }
            }
            Type::Captured(c) => {
                self.ecj_type_vars(&c.lower, out);
                if let Wildcard::Extends(b) | Wildcard::Super(b) = &c.wildcard {
                    self.ecj_type_vars(b, out);
                }
            }
            Type::Intersection(i) => {
                for c in &i.components {
                    self.ecj_type_vars(c, out);
                }
            }
            _ => {}
        }
    }

    fn ecj_param_missing(&self, mid: MethodId, p: &Type) -> bool {
        if self.ecj_mref_type_missing(p) {
            return true;
        }
        let mut vars = HashSet::new();
        self.ecj_type_vars(p, &mut vars);
        vars.into_iter().any(|v| {
            let (_, bounds) = self.ecj_mref_bounds(mid, v);
            bounds.first().is_some_and(|(_, missing)| *missing)
        })
    }

    fn ecj_container_target_ok(&self, target: &Type) -> bool {
        if matches!(target, Type::Void) || self.ecj_is_object_ty(target) {
            return true;
        }
        match target {
            Type::Array(e) => {
                matches!(&**e, Type::Class(c) if c.class == self.syms().object && c.args.is_empty() && c.outer.is_none())
            }
            Type::Class(c) => c.args.is_empty() && !self.types().type_params(c.class).is_empty(),
            _ => false,
        }
    }

    fn ecj_mref_dangling(
        &self,
        q: &Qual,
        m: &ast::MethodRef,
        lookup: &Lookup,
        desc: &MethodType,
        targs: Option<&[Type]>,
    ) -> Option<String> {
        if !self.cx.sources.options.ecj.active || self.speculative || m.is_constructor_ref() {
            return None;
        }
        let mid = lookup.method?;
        let minfo = self.model().method(mid)?;
        let name = Self::mref_name(m)?;
        let text = || self.ecj_dangling_text(q, &name, desc);
        if lookup.kind != Kind::Ctor
            && minfo.params.iter().any(|p| self.ecj_param_missing(mid, p))
            && desc.params.iter().any(|a| !self.ecj_mref_type_missing(a))
        {
            return Some(text());
        }
        if minfo.type_params.is_empty() {
            return None;
        }
        if targs.is_none() && desc.params.iter().any(|t| self.ecj_mref_type_missing(t)) {
            return Some(text());
        }
        if let Some(ta) = targs {
            if ta.len() != minfo.type_params.len() {
                return Some(text());
            }
            for v in minfo.type_params.iter() {
                let (_, bounds) = self.ecj_mref_bounds(mid, *v);
                for (j, (b, missing)) in bounds.iter().enumerate() {
                    if !*missing {
                        continue;
                    }
                    let bsub = self.types().subst(b, &minfo.type_params, ta);
                    if matches!(bsub, Type::Array(_)) {
                        continue;
                    }
                    if j == 0 {
                        return Some(text());
                    }
                }
            }
            return None;
        }
        for v in minfo.type_params.iter() {
            let (from_ast, bounds) = self.ecj_mref_bounds(mid, *v);
            let Some((_, first_missing)) = bounds.first() else {
                continue;
            };
            if !*first_missing {
                continue;
            }
            let extras = &bounds[1..];
            if from_ast {
                if extras.iter().any(|(_, missing)| !*missing) {
                    return Some(text());
                }
            } else if !extras.is_empty() {
                return Some(text());
            }
            if !crate::generics::mentions(&minfo.ret, &[*v]) {
                continue;
            }
            if matches!(&minfo.ret, Type::TypeVar(x) if *x == *v) {
                if matches!(desc.ret, Type::Void) || self.ecj_is_object_ty(&desc.ret) {
                    continue;
                }
                return Some(text());
            }
            if self.ecj_container_target_ok(&desc.ret) {
                continue;
            }
            return Some(text());
        }
        None
    }

    fn ecj_mref_container_missing(
        &self,
        lookup: &Lookup,
        desc: &MethodType,
        targs: Option<&[Type]>,
    ) -> Option<(String, String, String)> {
        if !self.cx.sources.options.ecj.active || self.speculative || targs.is_some() {
            return None;
        }
        let mid = lookup.method?;
        let minfo = self.model().method(mid)?;
        if minfo.type_params.is_empty() {
            return None;
        }
        for v in minfo.type_params.iter() {
            let (from_ast, bounds) = self.ecj_mref_bounds(mid, *v);
            let Some((first, true)) = bounds.first() else {
                continue;
            };
            let extras = &bounds[1..];
            if from_ast {
                if extras.iter().any(|(_, missing)| !*missing) {
                    continue;
                }
            } else if !extras.is_empty() {
                continue;
            }
            if !crate::generics::mentions(&minfo.ret, &[*v]) {
                continue;
            }
            if matches!(&minfo.ret, Type::TypeVar(x) if *x == *v) {
                if !(matches!(desc.ret, Type::Void) || self.ecj_is_object_ty(&desc.ret)) {
                    continue;
                }
            } else if !self.ecj_container_target_ok(&desc.ret) {
                continue;
            }
            let varargs = minfo.flags.contains(Flags::VARARGS);
            let count = minfo.params.len();
            let params = minfo
                .params
                .iter()
                .enumerate()
                .map(|(i, t)| match t {
                    Type::Array(e) if varargs && i + 1 == count => {
                        format!("{}...", self.ecj_short_type(e))
                    }
                    _ => self.ecj_short_type(t),
                })
                .collect::<Vec<_>>()
                .join(", ");
            let missing = self
                .ecj_mref_missing_leaf_name(first)
                .unwrap_or_else(|| self.ecj_short_type(first));
            return Some((params, minfo.name.to_string(), missing));
        }
        None
    }

    fn ecj_mref_missing_leaf_name(&self, t: &Type) -> Option<String> {
        match t {
            Type::Class(c) => {
                if crate::enter::is_unresolved_class(self.model(), c.class) {
                    match &c.outer {
                        None => Some(self.ecj_short_type(&Type::class(c.class))),
                        Some(outer) => self.ecj_mref_missing_leaf_name(outer).or_else(|| {
                            c.args
                                .iter()
                                .find_map(|a| self.ecj_mref_missing_leaf_name(a))
                        }),
                    }
                } else if self.may_be_bad_class_head(c.class) {
                    Some(self.ecj_short_type(&Type::class(c.class)))
                } else {
                    c.outer
                        .as_ref()
                        .and_then(|o| self.ecj_mref_missing_leaf_name(o))
                        .or_else(|| {
                            c.args
                                .iter()
                                .find_map(|a| self.ecj_mref_missing_leaf_name(a))
                        })
                }
            }
            Type::Array(e) => self.ecj_mref_missing_leaf_name(e),
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => self.ecj_mref_missing_leaf_name(b),
                Wildcard::Unbounded => None,
            },
            Type::Captured(c) => {
                self.ecj_mref_missing_leaf_name(&c.lower)
                    .or_else(|| match &c.wildcard {
                        Wildcard::Extends(b) | Wildcard::Super(b) => {
                            self.ecj_mref_missing_leaf_name(b)
                        }
                        Wildcard::Unbounded => None,
                    })
            }
            Type::Intersection(i) => i
                .components
                .iter()
                .find_map(|c| self.ecj_mref_missing_leaf_name(c)),
            _ => None,
        }
    }

    fn target_free_return(&self, lookup: &Lookup) -> bool {
        lookup.kind != Kind::Ctor
            && lookup
                .method
                .and_then(|m| self.model().method(m))
                .is_some_and(|i| {
                    let mentions = |t: &Type| crate::generics::mentions(t, &i.type_params);
                    !i.type_params.is_empty() && !mentions(&i.ret)
                })
    }

    fn mref_tvars(&self, lookup: &Lookup) -> Vec<Type> {
        lookup
            .method
            .and_then(|m| self.model().method(m))
            .map(|i| i.type_params.iter().map(|&v| Type::TypeVar(v)).collect())
            .unwrap_or_default()
    }

    fn check_mref_deprecated(&mut self, lookup: &Lookup, inst: &MethodType, at: merapi_span::Span) {
        let Some(m) = lookup.method else {
            return;
        };
        self.cx
            .sources
            .record_use(crate::unused::Used::Method(m), at.file, at.range.start());
        let Some(info) = self.model().method(m) else {
            return;
        };
        if self.syms().ecj {
            self.ecj_deprecated_reference(m, &lookup.site, inst, at);
            return;
        }
        if info.flags.contains(Flags::RESTRICTED) {
            let desc = format!("{}({})", info.name, self.types().display_list(&info.params));
            let owner = self.types().class_symbol(m.class);
            self.warn(
                "restricted",
                crate::lint_messages::RESTRICTED_METHOD,
                at,
                &[owner, desc],
            );
        }
        if !info
            .flags
            .intersects(Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0))
        {
            return;
        }
        let name = if info.is_constructor() {
            self.types().class_symbol(m.class)
        } else {
            info.name.to_string()
        };
        let desc = format!("{name}({})", self.types().display_list(&info.params));
        self.check_deprecated(info.flags, m.class, desc, at);
    }

    fn check_mref_thrown(&mut self, inst: &MethodType, desc: &MethodType, at: merapi_span::Span) {
        let types = self.types();
        let syms = self.syms();
        let runtime = Type::class(syms.runtime_exception);
        let error = Type::class(syms.error);
        let unhandled: Vec<Type> = inst
            .throws
            .iter()
            .filter(|t| !types.is_subtype(t, &runtime) && !types.is_subtype(t, &error))
            .filter(|t| !desc.throws.iter().any(|d| types.is_subtype(t, d)))
            .cloned()
            .collect();
        if !unhandled.is_empty() {
            let shown = self.types().display_list(&inst.throws);
            self.error(messages::INCOMPATIBLE_THROWN_MREF, at, &[shown]);
        }
    }

    fn flat_bounds(&self, t: &Type, depth: usize) -> Vec<Type> {
        let bounds = match t {
            Type::TypeVar(v) => self.types().type_var_bounds(*v),
            Type::Captured(c) => vec![c.upper().clone()],
            Type::Intersection(i) => i.explicit_components().to_vec(),
            _ => return Vec::new(),
        };
        let mut out = Vec::new();
        for b in bounds {
            if depth < 32 && bounded_site(&b) {
                out.extend(self.flat_bounds(&b, depth + 1));
            } else {
                out.push(b);
            }
        }
        out
    }

    fn is_intersection_or_union(&self, t: &Type, depth: usize) -> bool {
        match t {
            Type::Intersection(_) => true,
            Type::TypeVar(v) if depth < 32 => {
                let bounds = self.types().type_var_bounds(*v);
                match bounds.as_slice() {
                    [single] => self.is_intersection_or_union(single, depth + 1),
                    [] => false,
                    _ => true,
                }
            }
            Type::Captured(c) if depth < 32 => self.is_intersection_or_union(c.upper(), depth + 1),
            _ => false,
        }
    }

    fn resolve_object_method(&self, lookup: &mut Lookup) -> Option<ClassId> {
        let types = self.types().mt?;
        let method = lookup.method?;
        if !matches!(lookup.kind, Kind::Bound | Kind::Unbound) {
            return None;
        }
        let method = Some(method)
            .filter(|m| self.syms().ecj && self.types().is_interface(m.class))
            .and_then(|m| types.overridden_object_method(m.class, m))
            .unwrap_or(method);
        lookup.method = Some(method);
        if method.class != self.syms().object
            || !self.syms().ecj
                && self.cx.sources.options.javac < crate::expr::INTERFACE_OBJECT_METHODS_SINCE
            || self.intersection_site(&lookup.site)
            || !self
                .model()
                .method(method)
                .is_some_and(|m| m.flags.contains(Flags::PUBLIC))
        {
            return None;
        }
        let interface = self
            .site_class(&lookup.site)
            .filter(|class| self.types().is_interface(*class))?;
        let redeclared = types.redeclared_object_method(interface, method);
        if redeclared.is_some() {
            lookup.method = redeclared;
            return None;
        }
        Some(interface)
    }

    fn in_hidden_package(&self, class: ClassId) -> bool {
        let model = self.model();
        let module = self.cx.sources.files[self.cx.scope.file_index].module;
        let package = model.class_package(class);
        let public = model
            .complete(class)
            .is_ok_and(|info| info.flags.contains(Flags::PUBLIC));
        public && package != model.lookup_package(module, model.package_name(package).as_str())
    }

    fn needs_conversion(
        &self,
        lookup: &Lookup,
        interface: Option<ClassId>,
        desc: &MethodType,
    ) -> bool {
        if matches!(
            lookup.kind,
            Kind::Super | Kind::ArrayCtor | Kind::ArrayClone
        ) {
            return true;
        }
        let model = self.model();
        let Some(m) = lookup.method else {
            return true;
        };
        let Some(info) = model.method(m) else {
            return true;
        };
        if lookup.phase == Phase::Varargs && info.flags.contains(Flags::VARARGS) {
            return true;
        }
        if desc
            .params
            .iter()
            .any(|p| self.is_intersection_or_union(p, 0))
        {
            return true;
        }
        if info.flags.contains(Flags::PROTECTED)
            && model.class_package(m.class) != model.class_package(self.cx.class)
        {
            return true;
        }
        let owner = interface.unwrap_or(m.class);
        if !self.site_class_accessible(owner) || self.in_hidden_package(owner) {
            return true;
        }
        if lookup.kind == Kind::Ctor
            && (self.cx.sources.has_outer_instance(model, m.class)
                || self.cx.sources.class_index(m.class).is_some_and(|i| {
                    matches!(
                        self.cx.sources.classes()[i].kind,
                        crate::enter::NestKind::Local | crate::enter::NestKind::Anonymous
                    )
                }))
        {
            return true;
        }
        if self.cx.sources.options.major_version < 59
            && info.flags.contains(Flags::PRIVATE)
            && m.class != self.cx.class
        {
            return true;
        }
        false
    }

    fn never_null(&self, e: &Expr) -> bool {
        match e.kind {
            ExprKind::This | ExprKind::New { .. } | ExprKind::NullCheck(_) => true,
            ExprKind::OuterThis { .. } => self.cx.sources.options.javac < LEGACY_MREF_LAMBDA_BEFORE,
            _ => false,
        }
    }

    fn build_mref(
        &mut self,
        q: Qual,
        mut lookup: Lookup,
        mut inst: MethodType,
        info: &crate::lambda::TargetInfo,
        pos: TextSize,
        mref_annos: Vec<crate::annotate::TypeAnno>,
    ) -> Expr {
        let polymorphic = self.polymorphic_instance(&lookup, &info.desc, pos);
        let descriptor = polymorphic.as_ref().map(|i| self.erased_descriptor(i));
        if let Some(instance) = polymorphic {
            lookup.phase = Phase::Basic;
            inst = instance;
        }
        let func = self.functional_info(&info.target, &info.desc);
        let interface = self.resolve_object_method(&mut lookup);
        if self.needs_conversion(&lookup, interface, &info.desc) {
            return self.mref_to_lambda(q, lookup, inst, info, func, pos, mref_annos);
        }
        let model = self.model();
        let method = lookup.method.expect("method");
        let minfo = model.method(method).expect("method info");
        if self
            .types()
            .is_subtype(&info.target, &Type::class(self.syms().serializable))
        {
            let erased: Vec<Type> = minfo
                .params
                .iter()
                .map(|p| self.types().erasure(p))
                .collect();
            let mname = format!("{}({})", minfo.name, self.types().display_list(&erased));
            let mpublic = minfo.flags.contains(Flags::PUBLIC);
            let at = merapi_span::Span::new(self.cx.file, merapi_span::TextRange::empty(pos));
            self.warn_serializable_access(method.class, &mname, mpublic, at, true);
        }
        let owner = interface.unwrap_or(method.class);
        let owner_is_interface = self.types().is_interface(owner);
        let handle = match lookup.kind {
            Kind::Ctor => HandleKind::NewInvokeSpecial,
            Kind::Static => HandleKind::InvokeStatic,
            _ if minfo.flags.contains(Flags::PRIVATE)
                && self.cx.sources.options.major_version
                    < crate::lambda_to_method::RUNTIME_NEST_ACCESS_SINCE =>
            {
                HandleKind::InvokeSpecial
            }
            _ if owner_is_interface => HandleKind::InvokeInterface,
            _ => HandleKind::InvokeVirtual,
        };
        let receiver = match (&lookup.kind, q) {
            (Kind::Bound, Qual::Expr(e)) => {
                let skip = self.never_null(&e);
                let ty = e.ty.clone();
                let p = e.pos;
                Some(Box::new(if skip {
                    e
                } else {
                    Expr::new(ExprKind::NullCheck(Box::new(e)), ty, p)
                }))
            }
            _ => None,
        };
        let member = MemberRef {
            owner,
            name: minfo.name,
            descriptor: descriptor.unwrap_or(minfo.descriptor),
            owner_is_interface,
        };
        let object_method = if interface.is_some() {
            Some(method)
        } else if owner_is_interface
            && matches!(lookup.kind, Kind::Bound | Kind::Unbound)
            && !self.syms().ecj
            && self.cx.sources.options.javac >= DESERIALIZED_OBJECT_METHODS_SINCE
        {
            let types = self.types().mt;
            types.and_then(|types| types.overridden_object_method(owner, method))
        } else {
            None
        };
        let object_method = object_method.map(|m| MemberRef {
            owner: m.class,
            owner_is_interface: false,
            ..member
        });
        let kind = match lookup.kind {
            Kind::Static => RefKind::Static,
            Kind::Bound => RefKind::Bound,
            Kind::Unbound => RefKind::Unbound,
            _ => RefKind::TopLevel,
        };
        let mut out = Expr::new(
            ExprKind::MethodRef(Box::new(MethodRef {
                func,
                kind,
                receiver,
                method: member,
                handle,
                object_method,
            })),
            info.target.clone(),
            pos,
        );
        out.annos = mref_annos;
        out
    }

    fn erased_sam_params(&self, target: &Type) -> Vec<Type> {
        let model = self.model();
        let Some(mt) = self.types().mt else {
            return Vec::new();
        };
        let comps: Vec<Type> = match target {
            Type::Intersection(i) => i.explicit_components().to_vec(),
            other => vec![other.clone()],
        };
        comps
            .iter()
            .filter_map(|c| c.class_id())
            .find_map(|c| mt.find_descriptor_symbol(c).ok())
            .and_then(|m| model.method(m))
            .map(|info| info.params.iter().map(|p| p.erasure(model)).collect())
            .unwrap_or_default()
    }

    fn legacy_receiver_target(&self, q: &Qual, lookup: &Lookup) -> Option<Type> {
        let qualifier = match q {
            Qual::Type(t) => self.legacy_receiver_type(t, lookup),
            _ => return None,
        };
        if lookup.kind == Kind::ArrayClone {
            return Some(qualifier);
        }
        let method = lookup.method?;
        if self.legacy_owner_usable(method) {
            Some(Type::class(method.class))
        } else {
            Some(qualifier)
        }
    }

    fn inaccessible_receiver(&self, q: &Qual, lookup: &Lookup) -> Option<String> {
        let Qual::Expr(e) = q else {
            return None;
        };
        if matches!(lookup.kind, Kind::ArrayClone) {
            return (!self.site_type_accessible(&e.ty))
                .then(|| "Array.clone() is defined in an inaccessible class or interface".into());
        }
        let method = lookup.method?;
        let model = self.model();
        let info = model.method(method)?;
        if info.flags.contains(Flags::PRIVATE)
            || self.site_type_accessible(&e.ty) && self.ecj_hidden_intersection(&e.ty).is_none()
        {
            return None;
        }
        if self.types().syms.raw && !self.syms().ecj {
            return Some(format!(
                "(compiler.misc.not.def.access.class.intf.cant.access: {}({}), {})",
                info.name,
                self.types().display_list(&info.params),
                self.types().class_symbol(method.class)
            ));
        }
        Some(format!(
            "{}.{}({}) is defined in an inaccessible class or interface",
            self.types().class_symbol(method.class),
            info.name,
            self.types().display_list(&info.params)
        ))
    }

    fn legacy_owner_usable(&self, method: MethodId) -> bool {
        let model = self.model();
        let protected_elsewhere = model.method(method).is_some_and(|info| {
            info.flags.contains(Flags::PROTECTED)
                && model.class_package(method.class) != model.class_package(self.cx.class)
        });
        self.site_class_accessible(method.class)
            && !self.in_hidden_package(method.class)
            && !protected_elsewhere
    }

    fn legacy_receiver_type(&self, qualifier: &Type, lookup: &Lookup) -> Type {
        let model = self.model();
        let mut skipped = qualifier.clone();
        if let Some(mt) = self.types().mt {
            while matches!(skipped, Type::TypeVar(_) | Type::Captured(_)) {
                skipped = mt.upper_bound(&skipped);
            }
        }
        match (&skipped, lookup.method) {
            (Type::Intersection(_), Some(m)) if self.legacy_owner_usable(m) => Type::class(m.class),
            _ => skipped.erasure(model),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn mref_to_lambda(
        &mut self,
        q: Qual,
        lookup: Lookup,
        inst: MethodType,
        info: &crate::lambda::TargetInfo,
        func: Functional,
        pos: TextSize,
        mref_annos: Vec<crate::annotate::TypeAnno>,
    ) -> Expr {
        let desc = &info.desc;
        let legacy = self.cx.sources.options.javac < LEGACY_MREF_LAMBDA_BEFORE;
        let mut prefix = None;
        if let (Kind::Bound | Kind::ArrayClone, Qual::Expr(e)) = (&lookup.kind, &q) {
            let ty = if legacy {
                self.legacy_receiver_type(&e.ty, &lookup)
            } else if lookup.kind == Kind::ArrayClone {
                lookup.site.clone()
            } else {
                e.ty.clone()
            };
            let rec = self.synthetic_local("rec$", ty.clone(), pos);
            let mut checked = if self.never_null(e) || matches!(e.kind, ExprKind::OuterThis { .. })
            {
                e.clone()
            } else {
                let checked_ty = if legacy {
                    self.types().erasure(&e.ty)
                } else {
                    e.ty.clone()
                };
                let mut checked =
                    Expr::new(ExprKind::NullCheck(Box::new(e.clone())), checked_ty, pos);
                checked.literal = (LEGACY_MREF_LAMBDA_BEFORE..UNCAST_RECEIVER_SINCE)
                    .contains(&self.cx.sources.options.javac)
                    && matches!(checked.ty, Type::TypeVar(_));
                checked
            };
            if legacy && !self.types().is_subtype(&checked.ty, &ty) {
                checked = Expr::new(ExprKind::CheckCast(Box::new(checked)), ty.clone(), pos);
            }
            prefix = Some((rec, checked, ty));
        }
        let first = self.locals.len() as u32;
        let info_param = LocalInfo {
            is_final: false,
            constant: None,
            has_init: true,
            kind: VarKind::Param,
        };
        let mut params = Vec::new();
        let mut desc_params = desc.params.iter();
        let mut receiver = None;
        let sam_params = if legacy {
            self.erased_sam_params(&info.target)
        } else {
            Vec::new()
        };
        let mut sam_index = 0;
        if (lookup.kind == Kind::Unbound
            || (lookup.kind == Kind::ArrayClone && matches!(q, Qual::Type(_))))
            && let Some(p) = desc_params.next()
        {
            let ty = match sam_params.first() {
                Some(t) if legacy => t.clone(),
                _ => p.clone(),
            };
            sam_index = 1;
            let id = self.declare_local(
                Symbol::intern("rec$"),
                ty.clone(),
                pos,
                None,
                info_param.clone(),
            );
            if let Some(l) = self.locals.get_mut(id.index()) {
                l.synthetic = true;
            }
            params.push(id);
            let mut rec = Expr::new(ExprKind::Local(id), ty.clone(), pos);
            if legacy {
                let target = self.legacy_receiver_target(&q, &lookup);
                let subclass = |t: &Type| match (ty.class_id(), t.class_id()) {
                    (Some(a), Some(b)) => self.types().is_subclass(a, b),
                    _ if matches!((&ty, t), (Type::Array(_), Type::Array(_))) => true,
                    _ => self.types().is_subtype(&ty, t),
                };
                if let Some(target) = target
                    && !subclass(&target)
                {
                    rec = Expr::new(ExprKind::CheckCast(Box::new(rec)), target, pos);
                }
            }
            receiver = Some(rec);
        }
        let mut remaining: Vec<Type> = desc_params.cloned().collect();
        let model = self.model();
        let minfo = lookup.method.and_then(|id| model.method(id));
        let varargs_conv = lookup.phase == Phase::Varargs
            && minfo.is_some_and(|i| i.flags.contains(Flags::VARARGS));
        let impl_size = inst.params.len();
        let last = if varargs_conv {
            impl_size.saturating_sub(1)
        } else {
            impl_size
        };
        if legacy {
            let declared: Vec<Type> = match lookup.kind {
                Kind::ArrayCtor => vec![Type::Primitive(PrimitiveType::Int)],
                _ if minfo.is_some_and(|m| m.flags.contains(Flags::SIGNATURE_POLYMORPHIC)) => {
                    inst.params.to_vec()
                }
                _ => minfo.map(|m| m.params.to_vec()).unwrap_or_default(),
            };
            let check_intersection = varargs_conv || declared.len() == remaining.len();
            let mt = self.types().mt;
            for (i, p) in remaining.iter_mut().enumerate().take(last) {
                let Some(d) = declared.get(i) else {
                    break;
                };
                let intersection = check_intersection
                    && mt.is_some_and(|mt| {
                        matches!(p, Type::Intersection(_))
                            || (matches!(p, Type::TypeVar(_) | Type::Captured(_))
                                && matches!(mt.upper_bound(p), Type::Intersection(_)))
                    });
                *p = match sam_params.get(sam_index + i) {
                    Some(s) if intersection => s.clone(),
                    _ => d.clone(),
                };
            }
        }
        if varargs_conv && let Some(Type::Array(element)) = inst.params.last() {
            let element = element.erasure(model);
            for p in remaining.iter_mut().skip(last) {
                *p = element.clone();
            }
        }
        let mut arg_exprs = Vec::new();
        for (i, p) in remaining.iter().enumerate() {
            let name = if i < last {
                format!("x${i}")
            } else {
                format!("xva${i}")
            };
            let id = self.declare_local(
                Symbol::intern(&name),
                p.clone(),
                pos,
                None,
                info_param.clone(),
            );
            if let Some(l) = self.locals.get_mut(id.index()) {
                l.synthetic = true;
            }
            params.push(id);
            arg_exprs.push(Expr::new(ExprKind::Local(id), p.clone(), pos));
        }
        let last_local = self.locals.len() as u32;
        if let Some((rec, _, ty)) = &prefix {
            receiver = Some(Expr::new(ExprKind::Local(*rec), ty.clone(), pos));
        }
        let mut called = inst.clone();
        if legacy
            && let Some(method) = minfo
            && !method.flags.contains(Flags::SIGNATURE_POLYMORPHIC)
        {
            let declared = method.params.iter().take(last);
            let erased = declared.map(|p| p.erasure(model));
            called.params = erased
                .chain(inst.params.iter().skip(last).cloned())
                .collect();
        }
        let call = self.mref_call(&q, &lookup, &called, receiver, arg_exprs, pos);
        let body_stmt = if matches!(desc.ret, Type::Void) {
            StmtKind::Expr(call)
        } else {
            StmtKind::Return(Some(self.coerce(call, &desc.ret)))
        };
        let mut lambda = Expr::new(
            ExprKind::Lambda(Box::new(Lambda {
                func,
                params,
                param_annos: Vec::new(),
                body: Block {
                    stmts: vec![Stmt {
                        kind: body_stmt,
                        pos,
                    }],
                    end: pos,
                },
                expression: true,
                can_complete_normally: true,
                captures_this: false,
                from_method_ref: true,
                implicit_params: false,
                locals: (first, last_local),
                extra: Vec::new(),
            })),
            info.target.clone(),
            pos,
        );
        lambda.annos = mref_annos;
        match prefix {
            Some((rec, checked, ty)) => {
                let mut assign = Expr::new(
                    ExprKind::Assign {
                        target: Box::new(Expr::new(ExprKind::Local(rec), ty.clone(), pos)),
                        value: Box::new(checked),
                    },
                    ty,
                    pos,
                );
                assign.literal = !legacy;
                Expr::new(
                    ExprKind::Seq {
                        first: Box::new(assign),
                        then: Box::new(lambda),
                    },
                    info.target.clone(),
                    pos,
                )
            }
            None => lambda,
        }
    }

    fn mref_call(
        &mut self,
        q: &Qual,
        lookup: &Lookup,
        inst: &MethodType,
        receiver: Option<Expr>,
        args: Vec<Expr>,
        pos: TextSize,
    ) -> Expr {
        if lookup.kind == Kind::ArrayCtor {
            let dim = args
                .into_iter()
                .next()
                .map(|a| self.coerce(a, &Type::Primitive(PrimitiveType::Int)))
                .unwrap_or_else(|| Expr::error(pos));
            return Expr::new(
                ExprKind::NewArray { dims: vec![dim] },
                lookup.site.clone(),
                pos,
            );
        }
        if lookup.kind == Kind::ArrayClone {
            let Some(r) = receiver else {
                return Expr::error(pos);
            };
            let site = lookup.site.clone();
            let p = r.pos;
            if self.cx.sources.options.javac < LEGACY_MREF_LAMBDA_BEFORE {
                let mut cloned = self.array_clone(r, pos);
                cloned.ty = self.syms().object_type();
                let erased = self.types().erasure(&site);
                return Expr::new(ExprKind::CheckCast(Box::new(cloned)), erased, pos);
            }
            let r = if self.types().is_subtype(&r.ty, &site) {
                r
            } else {
                Expr::new(ExprKind::CheckCast(Box::new(r)), site, p)
            };
            return self.array_clone(r, pos);
        }
        let model = self.model();
        let method = lookup.method.expect("method");
        let minfo = model.method(method).expect("method info");
        let cand = self.mref_cand(method, inst);
        let phase = match lookup.phase {
            Phase::Basic => 1,
            Phase::Box => 2,
            Phase::Varargs => 3,
        };
        let param_types: Box<[Type]> = cand.params.iter().cloned().collect();
        let args = self.convert_args(&param_types, phase, args, pos);
        let receiver_class = receiver
            .as_ref()
            .and_then(|r| self.types().erasure(&r.ty).class_id());
        let mut site_class = match receiver_class {
            Some(c) => c,
            None => self.site_class(q.ty()).unwrap_or(method.class),
        };
        if !self.syms().ecj
            && lookup.kind == Kind::Unbound
            && method.class == self.syms().object
            && matches!(q.ty(), Type::TypeVar(_) | Type::Intersection(_))
        {
            site_class = method.class;
        }
        let mut receiver = receiver;
        if !self.types().is_subclass(site_class, method.class) {
            site_class = method.class;
            let implicit =
                !self.syms().ecj && self.cx.sources.options.javac >= LEGACY_MREF_LAMBDA_BEFORE;
            receiver = receiver.map(|r| {
                let p = match q {
                    Qual::Expr(e) if implicit => e.start(),
                    _ => r.pos,
                };
                let mut cast = Expr::new(
                    ExprKind::CheckCast(Box::new(r)),
                    Type::class(method.class),
                    p,
                );
                cast.literal = implicit;
                cast
            });
        }
        if lookup.kind == Kind::Ctor {
            let class = lookup.site.class_id().unwrap_or(method.class);
            let created = self.mref_result_type(lookup, inst);
            let mut e = Expr::new(
                ExprKind::New {
                    class,
                    ctor: MemberRef {
                        owner: class,
                        name: minfo.name,
                        descriptor: minfo.descriptor,
                        owner_is_interface: false,
                    },
                    args,
                    thrown: cand.thrown,
                    param_types,
                    refs: Vec::new(),
                },
                created,
                pos,
            );
            let sources = self.cx.sources;
            if sources.has_outer_instance(model, class)
                && let Some(outer) = self.outer_instance_of(class, false, None, pos)
            {
                Self::insert_outer_arg(&mut e, outer);
            }
            return e;
        }
        let superref = lookup.kind == Kind::Super;
        let (kind, member) = self.invoke_kind(&cand, site_class, superref);
        let receiver = if cand.is_static() {
            None
        } else if let Qual::Super(_, Some(class)) = q {
            let ty = if *class == self.cx.class {
                self.cx.this_type.clone()
            } else {
                self.outer_level_this(*class)
                    .map_or(Type::Error, |(t, _)| t)
            };
            Some(Box::new(Expr::new(
                ExprKind::OuterThis { class: *class },
                ty,
                pos,
            )))
        } else if superref {
            Some(Box::new(Expr::new(ExprKind::This, q.ty().clone(), pos)))
        } else {
            receiver.map(Box::new)
        };
        let ret = self.types().upper_bound(&cand.ret);
        let call = Expr::new(
            ExprKind::Invoke {
                kind,
                receiver,
                method: member,
                args,
                thrown: cand.thrown,
                param_types,
            },
            ret,
            pos,
        );
        if self.cx.sources.options.javac >= LEGACY_MREF_LAMBDA_BEFORE || !call.ty.is_reference() {
            return call;
        }
        let returned = if minfo.flags.contains(Flags::SIGNATURE_POLYMORPHIC) {
            self.types().erasure(&inst.ret)
        } else {
            self.types().erasure(&minfo.ret)
        };
        let ty = self.types().erasure(&call.ty);
        if self.types().is_subtype(&returned, &ty) {
            call
        } else {
            Expr::new(ExprKind::CheckCast(Box::new(call)), ty, pos)
        }
    }

    pub(crate) fn method_ref_arg(
        &mut self,
        m: &ast::MethodRef,
        arg_pos: TextSize,
    ) -> Option<ArgType<'c>> {
        let mark = self.diags.len();
        let found_mark = crate::find::mark();
        let q = self.mref_qualifier(m)?;
        if m.is_constructor_ref() && matches!(q.ty(), Type::Primitive(_)) && !self.syms().ecj {
            let _ = self.constructor_ref_type(m, q.ty());
            return None;
        }
        self.diags.truncate(mark);
        crate::find::truncate(found_mark);
        if !m.is_constructor_ref()
            && !self.cx.sources.options.ecj.active
            && !self.speculative
            && !self.constant_only
            && !crate::find::active()
            && let Some(class) = self.site_class(q.ty())
        {
            let model = self.model();
            let missing = self.cx.sources.hierarchy_missing(model, class);
            if !missing.is_empty() {
                let at = self.span_of(m.syntax());
                self.diags
                    .extend(crate::enter::missing_lookup_access(model, &missing, at));
                return None;
            }
        }
        let targs = self.mref_targs(m);
        let exact = self.mref_exact(&q, m, targs.as_deref());
        if !self.bound.is_empty() && !self.syms().ecj {
            let range = m.syntax().text_range();
            self.exact_references
                .borrow_mut()
                .insert(range, exact.is_some());
        }
        let array_ctor = m.is_constructor_ref() && matches!(q.ty(), Type::Array(_));
        Some(ArgType::Deferred(Rc::new(MethodRefArg {
            env: self.fork(),
            node: m.clone(),
            arg_pos,
            qual: q,
            targs,
            exact,
            array_ctor,
            display: if self.types().syms.raw {
                self.deferred_display(&ast::Expr::MethodRef(m.clone()))
            } else {
                crate::lambda::simple_string(
                    m.syntax()
                        .text()
                        .to_string()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .replace(" ::", "::")
                        .replace(":: ", "::"),
                )
            },
        })))
    }

    fn mref_exact(
        &mut self,
        q: &Qual,
        m: &ast::MethodRef,
        targs: Option<&[Type]>,
    ) -> Option<MethodId> {
        let mt = self.types().mt?;
        let site = q.ty().clone();
        let given = targs.filter(|_| self.syms().ecj && !mt.is_raw(&site));
        let given = given.map(<[Type]>::len);
        if m.is_constructor_ref() {
            if matches!(site, Type::Array(_)) {
                return None;
            }
            let class = site.class_id()?;
            if mt.is_raw(&site) && !mt.own_type_params(class).is_empty() {
                return None;
            }
            let (cands, _) = self.ctor_candidates(&site, class, None);
            return single_exact(&cands, mt, given);
        }
        let name = Self::mref_name(m)?;
        if name == "clone" && matches!(site, Type::Array(_)) {
            return None;
        }
        let class = self.site_class(&site)?;
        if matches!(q, Qual::Type(_)) && mt.is_raw(&site) && !matches!(site, Type::Array(_)) {
            return None;
        }
        let prev = std::mem::replace(&mut self.select_super, matches!(q, Qual::Super(..)));
        let pos = start(m.syntax());
        let (cands, _, _) =
            self.method_candidates_at_shared(pos, CAPTURE_SITE, &site, class, &name, targs);
        self.select_super = prev;
        if self.static_members_hidden(&site) {
            let member = |c: &Cand| !c.is_static() || !self.types().is_interface(c.owner);
            let mut found: Vec<Cand> = cands.iter().filter(|c| member(c)).cloned().collect();
            for b in self.receiver_components(&site) {
                if self.syms().ecj && !found.is_empty() {
                    break;
                }
                if let Some(c) = self.site_class(&b) {
                    let (cands, _) = self.method_candidates_shared(&b, c, &name, targs);
                    for c in cands.iter().filter(|c| member(c)) {
                        let known = |m| self.equivalent_cand(&found, m, &site).is_some();
                        let skipped =
                            c.flags.contains(Flags::PRIVATE) || c.method.is_some_and(known);
                        if self.syms().ecj || !skipped {
                            found.push(c.clone());
                        }
                    }
                }
            }
            return self.exact_inherited(&site, class, single_exact(&found, mt, given)?, &found);
        }
        let exact = single_exact(&cands, mt, given)?;
        match cands[0].inherited {
            true => self.exact_inherited(&site, class, exact, &cands),
            false => Some(exact),
        }
    }

    fn exact_inherited(
        &self,
        site: &Type,
        class: ClassId,
        exact: MethodId,
        cands: &[Cand],
    ) -> Option<MethodId> {
        if self.syms().ecj {
            return Some(exact);
        }
        let merged = self.inherited_merge(site, class, cands.first()?);
        Some(merged.map_or(exact, |(pick, _)| pick))
    }
}

fn single_exact(
    cands: &[Cand],
    mt: &merapi_types::Types,
    given: Option<usize>,
) -> Option<MethodId> {
    let [c] = cands else {
        return None;
    };
    let m = c.method?;
    let flags = mt.method_flags(m);
    if flags.contains(Flags::VARARGS) {
        return None;
    }
    if mt
        .declared_method_type(m)
        .is_some_and(|t| t.is_generic() && given != Some(t.tvars.len()))
    {
        return None;
    }
    Some(m)
}

fn from_flags(f: Flags) -> StaticKind {
    if f.contains(Flags::STATIC) {
        StaticKind::Static
    } else {
        StaticKind::NonStatic
    }
}

enum BadRef {
    StaticInBound,
    StaticInUnbound,
    InstanceInStatic,
    Ambiguous(Box<Search>),
}

const NO_PARAMETER_MATCH: &str = "incompatible parameter types in method reference";
pub(crate) const UNRESOLVED_MARK: char = '\u{4}';

pub(crate) struct UnresolvedMref {
    qual: Qual,
    node: ast::MethodRef,
    targs: Option<Vec<Type>>,
    params: Vec<Type>,
}

impl Attr<'_, '_> {
    pub(crate) fn unresolved_mref_text(&self, message: &str) -> Option<String> {
        let index: usize = message.strip_prefix(UNRESOLVED_MARK)?.parse().ok()?;
        let unresolved = self.cx.unresolved_mrefs.borrow();
        let UnresolvedMref {
            qual,
            node,
            targs,
            params,
        } = unresolved.get(index)?;
        let found = self
            .fork()
            .mref_lookup(qual, node, params, targs.as_deref());
        let detail = match found {
            Err(e) => e.fragment,
            Ok(_) => NO_PARAMETER_MATCH.to_string(),
        };
        let what = match node.is_constructor_ref() {
            true => "constructor",
            false => "method",
        };
        let detail = detail.replace('\n', "\n  ");
        Some(format!("invalid {what} reference\n  {detail}"))
    }
}

pub(crate) struct MethodRefArg<'a, 'c> {
    env: Attr<'a, 'c>,
    node: ast::MethodRef,
    arg_pos: TextSize,
    qual: Qual,
    targs: Option<Vec<Type>>,
    exact: Option<MethodId>,
    array_ctor: bool,
    display: String,
}

impl MethodRefArg<'_, '_> {
    fn is_exact(&self) -> bool {
        self.exact.is_some() || self.array_ctor
    }

    fn pos(&self) -> u32 {
        u32::from(start(self.node.syntax()))
    }

    fn fail(&self, f: impl Into<String>) -> MethodCheckDetail {
        let what = if self.node.is_constructor_ref() {
            "constructor"
        } else {
            "method"
        };
        let f = f.into();
        MethodCheckDetail::functional(
            self.pos(),
            format!("invalid {what} reference\n  {}", f.replace('\n', "\n  ")),
        )
    }

    fn bad_return(&self, cx: &ArgCheck<'_, '_>, found: &Type, req: &Type) -> MethodCheckDetail {
        MethodCheckDetail::functional_with(
            self.pos(),
            "bad return type in method reference",
            MethodCheckDetail::InconvertibleTypes {
                found: cx.origin(found),
                req: cx.origin(req),
            },
        )
    }

    fn ex_constraints(&self, cx: &mut ArgCheck<'_, '_>, thrown: &[Type], desc: &MethodType) {
        if cx.mode != DeferredMode::Speculative {
            cx.check_ex_constraints(thrown, &desc.throws);
        }
    }

    fn array_ctor_check(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        desc: &MethodType,
    ) -> Result<(), MethodCheckDetail> {
        let int = Type::Primitive(PrimitiveType::Int);
        if desc.params.len() != 1 {
            let found = self.env.origins(cx, &desc.params);
            return Err(self.fail(self.env.array_ctor_error(&found)));
        }
        let strict = std::mem::replace(&mut cx.strict, false);
        let mut w = Warner::new();
        let ok = cx.compatible_with(&desc.params[0], &int, &mut w);
        cx.strict = strict;
        if !ok {
            let found = self.env.origins(cx, &desc.params);
            return Err(self.fail(self.env.array_ctor_error(&found)));
        }
        if matches!(desc.ret, Type::Void) {
            return Ok(());
        }
        let site = self.qual.ty().clone();
        if !cx.assignable(&site, &desc.ret, None) {
            return Err(self.bad_return(cx, &site, &desc.ret));
        }
        Ok(())
    }

    fn unresolved(&self, cx: &ArgCheck<'_, '_>, desc: &MethodType) -> MethodCheckDetail {
        if self.env.syms().ecj {
            return self.fail(NO_PARAMETER_MATCH);
        }
        let params: Vec<Type> = desc.params.iter().map(|p| cx.as_inst_type(p)).collect();
        let params = self.env.origins(cx, &params);
        let mut unresolved = self.env.cx.unresolved_mrefs.borrow_mut();
        unresolved.push(UnresolvedMref {
            qual: self.qual.clone(),
            node: self.node.clone(),
            targs: self.targs.clone(),
            params,
        });
        let message = format!("{UNRESOLVED_MARK}{}", unresolved.len() - 1);
        MethodCheckDetail::functional(self.pos(), message)
    }

    fn exact_type(&self, types: &merapi_types::Types, site: &Type, m: MethodId) -> Arc<MethodType> {
        let found = types.method_type(site, m);
        match &self.targs {
            Some(targs) if targs.len() == found.tvars.len() && self.env.syms().ecj => {
                let from: Vec<Type> = found.tvars.iter().map(|&v| Type::TypeVar(v)).collect();
                let subst = |ts: &[Type]| types.subst_all(ts, &from, targs);
                let ret = types.subst(&found.ret, &from, targs);
                let throws = subst(&found.throws);
                Arc::new(MethodType::new(subst(&found.params), ret, throws))
            }
            _ => found,
        }
    }

    fn exact_check(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
        m: MethodId,
        desc: &MethodType,
    ) -> Result<(), MethodCheckDetail> {
        let types = cx.types;
        let site = self.qual.ty().clone();
        let info = types.model().method(m).ok_or_else(|| self.fail(""))?;
        let ctor = info.is_constructor();
        let captured = self
            .env
            .site_capture(TextSize::from(self.pos()), CAPTURE_SITE, &site);
        let mtype = self.exact_type(types, &captured, m);
        let n = desc.params.len();
        let k = mtype.params.len();
        let mut unchecked = Warner::new();
        let static_sel = matches!(self.qual, Qual::Type(_));
        let is_static = info.flags.contains(Flags::STATIC);
        let unbound = static_sel && !ctor && n == k + 1;
        let bad_kind = if static_sel && !unbound {
            !is_static
        } else {
            is_static
        };
        if !ctor && (n == k || unbound) && bad_kind {
            let sig = format!(
                "{}({})",
                info.name,
                match self.env.syms().ecj {
                    true => self.env.types().display_list(&info.params),
                    false => self
                        .env
                        .types()
                        .method_params(None, &info.params, info.is_varargs()),
                }
            );
            return Err(self.fail(if !static_sel {
                format!("unexpected static method {sig} found in bound lookup")
            } else if is_static {
                format!("unexpected static method {sig} found in unbound lookup")
            } else {
                format!("unexpected instance method {sig} found in unbound lookup")
            }));
        }
        if !unbound && n != k {
            return Err(self.unresolved(cx, desc));
        }
        if unbound && !cx.is_subtype_unchecked(&desc.params[0], &site) {
            return Err(self.unresolved(cx, desc));
        }
        let strict = std::mem::replace(&mut cx.strict, false);
        let skip = usize::from(unbound);
        let params_ok = desc.params[skip..]
            .iter()
            .zip(mtype.params.iter())
            .all(|(p, f)| cx.compatible_with(p, f, &mut unchecked));
        cx.strict = strict;
        if !params_ok {
            return Err(self.unresolved(cx, desc));
        }
        let is_unchecked = unchecked.has_non_silent_unchecked();
        if is_unchecked {
            let args: Vec<Type> = if unbound {
                &desc.params[1..]
            } else {
                &desc.params[..]
            }
            .iter()
            .map(|a| cx.origin(&cx.as_inst_type(a)))
            .collect();
            self.env
                .cx
                .mref_unchecked
                .borrow_mut()
                .insert(self.pos(), (m, args));
        } else {
            self.env.cx.mref_unchecked.borrow_mut().remove(&self.pos());
        }
        if matches!(desc.ret, Type::Void) {
            self.ecj_record_inference_missing(cx, formal, m, desc, &mtype, unbound, ctor);
            return Ok(());
        }
        let ret = if ctor {
            site.clone()
        } else {
            self.env.get_class_result(m, &site, &mtype.ret)
        };
        let free = types.ecj && cx.is_free_any(std::slice::from_ref(&desc.ret));
        cx.warn.erases_result |= types.ecj
            && is_unchecked
            && !ctor
            && self.targs.is_none()
            && crate::generics::mentions(&info.ret, &info.type_params);
        let ret = if is_unchecked && !free && !(ctor && !types.is_raw(&site)) {
            types.erasure(&ret)
        } else {
            ret
        };
        if matches!(ret, Type::Void) {
            return Err(self.bad_return(cx, &ret, &desc.ret));
        }
        let free_var = cx.is_inference_var(&desc.ret);
        let captured = self
            .env
            .mref_result_capture(TextSize::from(self.pos()), &ret, free_var);
        let compatible = match types.ecj {
            true => cx.assignable_with(&captured, &desc.ret, &mut Warner::new()),
            false => cx.assignable(&captured, &desc.ret, None),
        };
        if !compatible {
            return Err(self.bad_return(cx, &ret, &desc.ret));
        }
        self.ecj_record_inference_missing(cx, formal, m, desc, &mtype, unbound, ctor);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn ecj_record_inference_missing(
        &self,
        cx: &ArgCheck<'_, '_>,
        formal: &Type,
        m: MethodId,
        desc: &MethodType,
        selected: &MethodType,
        unbound: bool,
        ctor: bool,
    ) {
        if !self.env.cx.sources.options.ecj.active || cx.free_vars(formal).is_empty() {
            return;
        }
        let record = |text: String| {
            let mut map = self.env.cx.ecj_inference_missing.borrow_mut();
            map.insert(u32::from(self.arg_pos), (formal.clone(), text.clone()));
            map.insert(self.pos(), (formal.clone(), text));
        };
        let skip = usize::from(unbound);
        for i in skip..desc.params.len() {
            let left = &desc.params[i];
            if self.env.ecj_missing_type(left) {
                let text = self.env.ecj_short_type(left);
                if !text.is_empty() {
                    record(text);
                }
                continue;
            }
            let Some(right) = selected.params.get(i - skip) else {
                continue;
            };
            if let Some(text) = self.env.ecj_missing_display(m, Some(i - skip), right) {
                record(text);
            }
        }
        if ctor || matches!(desc.ret, Type::Void) {
            return;
        }
        let left = &desc.ret;
        if self.env.ecj_missing_type(left) {
            let text = self.env.ecj_short_type(left);
            if !text.is_empty() {
                record(text);
            }
        } else if let Some(text) = self.env.ecj_missing_display(m, None, &selected.ret) {
            record(text);
        }
    }
}

impl<'d> DeferredArg<'d> for MethodRefArg<'_, '_> {
    fn first_branch_compatible(&self, _cx: &ArgCheck<'_, '_>, _formal: &Type) -> Option<bool> {
        Some(self.is_exact())
    }

    fn wildcard_prime(&self, cx: &ArgCheck<'_, '_>, formal: &Type) -> Option<WildPrime> {
        let _ = (cx, formal);
        self.is_exact().then(|| WildPrime {
            spans: vec![self.pos()],
            call: WildCall::Suppress,
        })
    }

    fn is_method_ref(&self) -> bool {
        true
    }

    fn stuck(&self, cx: &ArgCheck<'_, '_>, formal: &Type) -> Stuck {
        let mut vars = Vec::new();
        let mut deps = Vec::new();
        if cx.is_inference_var(formal) {
            vars.extend(cx.free_vars(formal));
        } else if !self.is_exact()
            && let Ok(desc) = cx.types.find_descriptor_type(formal)
        {
            for p in desc.params.iter() {
                for v in cx.free_vars(p) {
                    if !vars.contains(&v) {
                        vars.push(v);
                    }
                }
            }
            if !vars.is_empty() {
                for t in std::iter::once(&desc.ret).chain(desc.throws.iter()) {
                    for v in cx.free_vars(t) {
                        if !deps.contains(&v) {
                            deps.push(v);
                        }
                    }
                }
            }
        }
        Stuck {
            vars,
            deps,
            overload: !self.is_exact(),
        }
    }

    fn check_structural(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
    ) -> Result<(), MethodCheckDetail> {
        if cx.is_inference_var(formal) {
            return Ok(());
        }
        let desc = cx.types.find_descriptor_type(formal).map_err(|e| {
            let message = self.env.not_functional(formal, &e);
            self.env.target_failure(self.pos(), formal, message)
        })?;
        let n = desc.params.len();
        let model = cx.types.model();
        let site = self.qual.ty();
        if self.node.is_constructor_ref() {
            if matches!(site, Type::Array(_)) {
                return if n == 1 {
                    Ok(())
                } else {
                    Err(self.fail("incompatible parameter types in method reference"))
                };
            }
            let Some(class) = site.class_id() else {
                return Ok(());
            };
            let ok = model
                .declared_methods(class, "<init>")
                .unwrap_or_default()
                .iter()
                .filter_map(|&m| model.method(m))
                .any(|i| arity_ok(i.params.len(), i.flags.contains(Flags::VARARGS), n));
            return if ok {
                Ok(())
            } else {
                Err(self.fail("incompatible parameter types in method reference"))
            };
        }
        let Some(name) = Attr::mref_name(&self.node) else {
            return Ok(());
        };
        let Some(class) = self.env.site_class(site) else {
            return Ok(());
        };
        let bounded = self.env.static_members_hidden(site);
        let member = |m: &MethodId| {
            !bounded
                || !cx.types.is_interface(m.class)
                || !cx.types.method_flags(*m).contains(Flags::STATIC)
        };
        let mut ids = model.methods_named(class, &name).unwrap_or_default();
        ids.retain(member);
        if ids.is_empty() {
            let bounds = self.env.flat_bounds(site, 0);
            for b in &bounds {
                if let Some(c) = self.env.site_class(b) {
                    let found = model.methods_named(c, &name).unwrap_or_default();
                    ids.extend(found.into_iter().filter(member));
                }
            }
        }
        if cx.types.is_interface(class) {
            ids.extend(
                model
                    .declared_methods(self.env.syms().object, &name)
                    .unwrap_or_default(),
            );
        }
        let static_sel = matches!(self.qual, Qual::Type(_));
        let mut bound = StaticKind::Undefined;
        let mut unbound = StaticKind::Undefined;
        for &m in &ids {
            let Some(i) = model.method(m) else {
                continue;
            };
            let va = i.flags.contains(Flags::VARARGS);
            let kind = from_flags(i.flags);
            if arity_ok(i.params.len(), va, n) {
                bound = reduce(bound, kind);
            }
            if static_sel && n > 0 && arity_ok(i.params.len(), va, n - 1) {
                unbound = reduce(unbound, kind);
            }
        }
        let ok = if !static_sel {
            bound != StaticKind::Undefined && bound != StaticKind::Static
        } else {
            (bound != StaticKind::Undefined && bound != StaticKind::NonStatic)
                || (unbound != StaticKind::Undefined && unbound != StaticKind::Static)
        };
        if ok {
            return Ok(());
        }
        let undefined = (bound, unbound) == (StaticKind::Undefined, StaticKind::Undefined);
        if undefined || self.env.syms().ecj {
            return Err(self.fail("incompatible parameter types in method reference"));
        }
        let (n, bad) = match (static_sel, bound) {
            (false, _) => (n, BadRef::StaticInBound),
            (true, StaticKind::Undefined) => (n - 1, BadRef::StaticInUnbound),
            (true, _) => (n, BadRef::InstanceInStatic),
        };
        let args: Vec<ArgType<'_>> = vec![ArgType::Standalone(Type::Error); n];
        let search = Search {
            res: Some(cx.types.resolve_method(site, &ids, &args, None)),
            kind: StaticKind::Undefined,
            site: site.clone(),
            args: vec![Type::Error; n],
            unbound: false,
            private: None,
            diamond: false,
        };
        let error = self.env.bad_ref(&search, bad, &name);
        Err(MethodCheckDetail::functional(self.pos(), &error.fragment))
    }

    fn check(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
        _pending: &mut PendingNodes<'d>,
    ) -> Result<(), MethodCheckDetail> {
        if cx.is_inference_var(formal) {
            return Ok(());
        }
        let info = self
            .env
            .target_info(formal, None, false)
            .map_err(|f| self.env.target_failure(self.pos(), formal, f))
            .and_then(|info| self.env.declared_target(self.pos(), info, formal, None))?;
        if !self.env.syms().ecj && &info.target != formal && !cx.compatible(&info.target, formal) {
            return Err(MethodCheckDetail::InconvertibleTypes {
                found: cx.types.origin_type(&info.target),
                req: cx.types.origin_type(formal),
            });
        }
        let desc = info.desc;
        if let Some(m) = self.exact {
            self.exact_check(cx, formal, m, &desc)?;
            let site =
                self.env
                    .site_capture(TextSize::from(self.pos()), CAPTURE_SITE, self.qual.ty());
            let mut thrown = self.exact_type(cx.types, &site, m).throws.clone();
            if !thrown.is_empty()
                && !cx.types.ecj
                && let Some(merged) = self.env.merged_thrown(&site, m, TextSize::from(self.pos()))
            {
                thrown = merged;
            }
            let pos = TextSize::from(self.pos());
            let merged = match self.env.syms().ecj || thrown.is_empty() {
                true => None,
                false => self.env.merged_thrown(self.qual.ty(), m, pos),
            };
            let thrown = merged.unwrap_or(thrown);
            self.ex_constraints(cx, &thrown, &desc);
            return Ok(());
        }
        if self.array_ctor {
            return self.array_ctor_check(cx, &desc);
        }
        let params: Vec<Type> = desc.params.iter().map(|p| cx.as_inst_type(p)).collect();
        let mut env = self.env.fork();
        let lookup = env
            .mref_lookup(&self.qual, &self.node, &params, self.targs.as_deref())
            .map_err(|e| match self.env.syms().ecj {
                true => self.fail(e.fragment),
                false => self.unresolved(cx, &desc),
            })?;
        let void = matches!(desc.ret, Type::Void);
        if let Some(instance) = env.polymorphic_reference(&lookup, &desc) {
            let ret = cx.as_inst_type(&desc.ret);
            if instance.ret == desc.ret && cx.mode != DeferredMode::Speculative {
                let key = (
                    TextSize::from(self.pos()),
                    POLYMORPHIC_RETURN,
                    env.syms().object_type(),
                );
                let origin = env.origins(cx, &[ret]).remove(0);
                let erased = env.types().erasure(&origin);
                env.cx.mref_captures.borrow_mut().insert(key, erased);
            }
            if !env.syms().ecj {
                if lookup.kind == Kind::Unbound {
                    return Err(self.fail(""));
                }
                if instance.ret == desc.ret {
                    self.ex_constraints(cx, &[], &desc);
                    return Ok(());
                }
            }
        }
        let inst = match lookup.kind {
            Kind::ArrayCtor | Kind::ArrayClone => None,
            _ => {
                let target = if void { Target::None } else { Target::AnyPoly };
                let pos = TextSize::from(self.pos());
                let targs = self.targs.as_deref();
                let found = if env.syms().ecj {
                    env.mref_instantiate_selected(&lookup, targs, target, pos)
                        .and_then(Result::ok)
                } else {
                    env.mref_instantiate(&lookup, targs, target, pos)
                };
                match found {
                    None if !void => return Err(self.fail("")),
                    i => i,
                }
            }
        };
        let mut thrown = match &inst {
            Some(Instantiation::Done(i)) => i.method_type.throws.to_vec(),
            _ => Vec::new(),
        };
        if void {
            let thrown = match &inst {
                Some(Instantiation::Partial(p)) => p.thrown_types(cx.types),
                _ => thrown,
            };
            self.ex_constraints(cx, &thrown, &desc);
            return Ok(());
        }
        cx.warn.erases_result |= cx.types.ecj
            && lookup.kind != Kind::Ctor
            && self.targs.is_none()
            && matches!(&inst, Some(Instantiation::Partial(p)) if p.is_unchecked())
            && lookup
                .method
                .and_then(|m| cx.types.model().method(m))
                .is_some_and(|i| crate::generics::mentions(&i.ret, &i.type_params));
        let ret = match inst {
            None => lookup.site.clone(),
            Some(Instantiation::Partial(p)) => {
                let standalone = lookup
                    .method
                    .and_then(|m| cx.types.model().method(m))
                    .is_some_and(|i| {
                        let mentions = |t: &Type| crate::generics::mentions(t, &i.type_params);
                        lookup.kind != Kind::Ctor
                            && !i.type_params.is_empty()
                            && !mentions(&i.ret)
                            && !i.throws.iter().any(mentions)
                    });
                if lookup.kind == Kind::Ctor && !lookup.diamond {
                    lookup.site.clone()
                } else if standalone {
                    thrown = p.thrown_types(cx.types);
                    let ret = p.return_type(cx.types);
                    env.mref_result_type(&lookup, &MethodType::new(Vec::new(), ret, Vec::new()))
                } else {
                    let thrown = cx
                        .check_nested_call_thrown(&p, &desc.ret, &mut PendingNodes::default())
                        .map_err(|d| {
                            let ecj = self.env.syms().ecj;
                            let message = match ecj {
                                true => "bad return type in method reference",
                                false => "bad return type in lambda expression",
                            };
                            MethodCheckDetail::functional_with(self.pos(), message, d)
                        })?;
                    self.ex_constraints(cx, &thrown, &desc);
                    return Ok(());
                }
            }
            Some(Instantiation::Done(i)) => env.mref_result_type(&lookup, &i.method_type),
        };
        if matches!(ret, Type::Void) {
            return Err(self.bad_return(cx, &ret, &desc.ret));
        }
        let free_var = cx.is_inference_var(&desc.ret);
        let captured = env.mref_result_capture(TextSize::from(self.pos()), &ret, free_var);
        if !cx.assignable(&captured, &desc.ret, None) {
            return Err(self.bad_return(cx, &ret, &desc.ret));
        }
        self.ex_constraints(cx, &thrown, &desc);
        Ok(())
    }

    fn more_specific(
        &self,
        cx: &merapi_types::SpecificCx<'_, '_>,
        s: &Type,
        t: &Type,
    ) -> Option<bool> {
        let primitive = if self.array_ctor {
            false
        } else {
            let info = cx.types.model().method(self.exact?)?;
            !info.is_constructor() && info.ret.is_primitive()
        };
        if self.env.syms().ecj
            && let (Ok(first), Ok(second)) = (
                cx.types.find_descriptor_type(&cx.types.capture(s)),
                cx.types.find_descriptor_type(t),
            )
            && (first.is_generic() || second.is_generic())
            && !cx.free(s)
            && !cx.free(t)
        {
            let same = first.params.len() == second.params.len()
                && first
                    .params
                    .iter()
                    .zip(second.params.iter())
                    .all(|(a, b)| cx.types.is_same_type(a, b));
            let boxed = first.ret.is_primitive() != second.ret.is_primitive()
                && first.ret.is_primitive() == primitive;
            return Some(
                same && (matches!(second.ret, Type::Void)
                    || !matches!(first.ret, Type::Void)
                        && (cx.compatible_by_subtyping(&first.ret, &second.ret) || boxed)),
            );
        }
        Some(
            cx.functional_interface_most_specific(s, t, &|t_ret, s_ret| {
                if matches!(s_ret, Type::Void) {
                    return true;
                }
                if matches!(t_ret, Type::Void) {
                    return false;
                }
                if self.env.syms().ecj
                    && cx.free(t)
                    && t_ret.is_primitive()
                    && !s_ret.is_primitive()
                {
                    return primitive || cx.unbounded_var(s_ret);
                }
                if t_ret.is_primitive() != s_ret.is_primitive() {
                    return primitive == t_ret.is_primitive() && primitive != s_ret.is_primitive();
                }
                cx.compatible_by_subtyping(t_ret, s_ret)
            }),
        )
    }

    fn display(&self) -> String {
        self.display.clone()
    }
}

fn arity_ok(params: usize, varargs: bool, n: usize) -> bool {
    if varargs {
        n + 1 >= params
    } else {
        params == n
    }
}

fn bounded_site(site: &Type) -> bool {
    matches!(
        site,
        Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_)
    )
}
