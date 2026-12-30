use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use super::context::{
    ASSIGN_TO_NONNULL, CheckedField, DEFER_NULL_DIAGNOSTIC, FieldKey, HIDE_NULL_COMPARISON_WARNING,
    Kind, Mismatch, NullRec,
};
use super::facts::{Local, NullCall, NullFacts, NullField};
use super::info::{
    Flow, NON_NULL, NULL, POTENTIALLY_NON_NULL, POTENTIALLY_NULL, POTENTIALLY_UNKNOWN, REACHABLE,
    UNKNOWN,
};
use super::nulls::{self, MASK, Matching, Mode, NKind, NONNULL, NType, NULLABLE};
use super::walk::{Walker, cast_operand, strip};
use crate::ecj_messages as em;
use crate::unused::trimmed_range;
use merapi_model::ClassId;
use merapi_span::{Symbol, TextRange};

const FREE_TYPEVARIABLE: u32 = POTENTIALLY_NULL | POTENTIALLY_NON_NULL;

fn expr_key(s: &SyntaxNode) -> merapi_span::TextSize {
    if s.kind() == NEW_EXPR
        && ast::NewExpr::cast(s.clone())
            .and_then(|n| n.outer())
            .is_some()
    {
        return trimmed_range(s).start();
    }
    crate::attr::pref(s)
}

pub(super) fn is_free_var(t: &NType) -> bool {
    matches!(t.kind, NKind::Var(_)) && t.tag & MASK == 0
}

fn instanceof_compatible(
    n: &super::nulls::Nulls<'_>,
    provided: &NType,
    checked: &NType,
    depth: u8,
) -> bool {
    if depth > 8 || n.is_object(checked) {
        return true;
    }
    match (&provided.kind, &checked.kind) {
        (NKind::Class { .. }, NKind::Class { class, .. }) => n.as_super(provided, *class).is_some(),
        (NKind::Array(a), NKind::Array(b)) => match (&a.kind, &b.kind) {
            (NKind::Prim(x), NKind::Prim(y)) => x == y,
            (NKind::Prim(_), _) | (_, NKind::Prim(_)) => false,
            _ => instanceof_compatible(n, a, b, depth + 1),
        },
        (NKind::Var(v), NKind::Var(w)) if v == w => true,
        (NKind::Var(v), _) => {
            let (class_bound, interfaces) = n.var_bounds(*v);
            class_bound
                .iter()
                .chain(interfaces.iter())
                .any(|b| instanceof_compatible(n, b, checked, depth + 1))
        }
        (NKind::Class { .. } | NKind::Array(_), NKind::Array(_) | NKind::Var(_)) => false,
        (NKind::Wildcard(k, Some(b)), _) if *k != 2 => {
            instanceof_compatible(n, b, checked, depth + 1)
        }
        _ => true,
    }
}

fn has_contradiction(nt: &NType) -> bool {
    if matches!(nt.kind, NKind::Class { .. } | NKind::Var(_)) && nt.tag & MASK == MASK {
        return true;
    }
    match &nt.kind {
        NKind::Class { args, outer, .. } => {
            args.iter().any(has_contradiction) || outer.as_deref().is_some_and(has_contradiction)
        }
        NKind::Array(c) => has_contradiction(c),
        NKind::Wildcard(k, b) => {
            let bits = nt.tag & MASK
                | match (k, b) {
                    (1, Some(b)) => b.tag & NONNULL,
                    (2, Some(b)) => b.tag & NULLABLE,
                    _ => 0,
                };
            bits == MASK || b.as_deref().is_some_and(has_contradiction)
        }
        _ => false,
    }
}

fn erasure_compatible(n: &nulls::Nulls<'_>, a: &NType, b: &NType) -> bool {
    match (&a.kind, &b.kind) {
        (NKind::Prim(x), NKind::Prim(y)) => x == y,
        (NKind::Prim(_), _) | (_, NKind::Prim(_)) => false,
        (_, NKind::Class { class, .. }) if *class == n.model.object_class() => true,
        (NKind::Array(x), NKind::Array(y)) => erasure_compatible(n, x, y),
        (NKind::Array(_), NKind::Class { class, .. }) => {
            let name = n.model.class_name(*class);
            matches!(
                name.as_str(),
                "java/lang/Cloneable" | "java/io/Serializable"
            )
        }
        (NKind::Class { .. }, NKind::Class { class, .. }) => n.as_super(a, *class).is_some(),
        (NKind::Null, _) => true,
        (NKind::Var(v), _) => {
            let (first, rest) = n.var_bounds(*v);
            first
                .into_iter()
                .chain(rest)
                .any(|t| erasure_compatible(n, &t, b))
        }
        _ => false,
    }
}

fn receiver_class_type(n: &nulls::Nulls<'_>, owner: ClassId) -> NType {
    NType::plain(NKind::Class {
        class: owner,
        args: n
            .class_params(owner)
            .into_iter()
            .map(|v| NType::plain(NKind::Var(v)))
            .collect(),
        outer: None,
    })
}

fn expr_range(e: &SyntaxNode) -> merapi_span::TextRange {
    trimmed_range(&strip(e))
}

impl<'a> Walker<'a> {
    pub(super) fn nulls_active(&self) -> bool {
        self.nulls.is_some() && self.facts.nulls.is_some()
    }

    pub(super) fn nf(&self) -> Option<&'a NullFacts> {
        self.nulls?;
        self.facts.nulls.as_deref()
    }

    pub(super) fn foreach_element_type(&self, iterable: &SyntaxNode) -> Option<NType> {
        let n = self.nulls?;
        let s = strip(iterable);
        let local = self.local_of(&s).filter(|_| s.kind() == NAME_EXPR);
        let t = if let Some(l) = local {
            self.decl_type(&l).cloned()?
        } else if let Some(f) = self.null_field(&s) {
            f.ty.clone()
        } else {
            self.provided_type(&s)
        };
        let elem = match &t.kind {
            NKind::Array(c) => (**c).clone(),
            NKind::Class { .. } => {
                let iterable_class = n.model.find("java/lang/Iterable")?;
                let sup = n.as_super(&t, iterable_class)?;
                let NKind::Class { args, .. } = sup.kind else {
                    return None;
                };
                let Some(a) = args.into_iter().next() else {
                    return Some(NType::plain(NKind::Class {
                        class: n.model.object_class(),
                        args: Vec::new(),
                        outer: None,
                    }));
                };
                match a.kind {
                    NKind::Wildcard(1, Some(b)) => {
                        let mut b = *b;
                        if a.tag & MASK != 0 {
                            b.tag = (b.tag & !MASK) | (a.tag & MASK);
                        }
                        b
                    }
                    NKind::Wildcard(..) => return None,
                    _ => a,
                }
            }
            _ => return None,
        };
        Some(elem)
    }

    pub(super) fn iterator_next_status(&self) -> Option<u32> {
        let n = self.nulls?;
        if n.type_use {
            return None;
        }
        let iterator = n.model.find("java/util/Iterator")?;
        let next = n.method(
            iterator,
            merapi_span::Symbol::intern("next"),
            merapi_span::Symbol::intern("()Ljava/lang/Object;"),
        )?;
        match next.decl_tag & MASK {
            NONNULL => Some(NON_NULL),
            NULLABLE => Some(POTENTIALLY_NULL | POTENTIALLY_UNKNOWN),
            _ => None,
        }
    }

    pub(super) fn type_use(&self) -> bool {
        self.nulls.is_some_and(|n| n.type_use)
    }

    pub(super) fn provided_type(&self, e: &SyntaxNode) -> NType {
        let s = strip(e);
        if s.kind() == LITERAL
            && ast::Literal::cast(s.clone()).and_then(|l| l.kind()) == Some(NULL_KW)
        {
            return NType::plain(NKind::Null);
        }
        if s.kind() == ARRAY_INITIALIZER {
            return self
                .nf()
                .and_then(|nf| nf.array_initializers.get(&crate::attr::pref(&s)))
                .cloned()
                .unwrap_or_else(NType::other);
        }
        let key = match s.kind() {
            ARRAY_CREATION_EXPR => s
                .children()
                .find(|c| c.kind() == ARRAY_INITIALIZER)
                .map_or_else(|| expr_key(&s), |i| crate::attr::pref(&i)),
            _ => expr_key(&s),
        };
        let mut nt = self
            .nf()
            .and_then(|nf| nf.exprs.get(&key))
            .cloned()
            .unwrap_or_else(NType::other);
        if matches!(nt.kind, NKind::Other) {
            if let Some(l) = self.local_of(&s) {
                if let Some(t) = self.decl_type(&l) {
                    nt = t.clone();
                }
            } else if s.kind() == NAME_EXPR
                && let Some(f) = self.nf()
            {
                let name = s.text().to_string();
                let at = crate::attr::pref(&s);
                let found = self
                    .facts
                    .decls
                    .values()
                    .filter(|l| l.name == name && l.pos <= at)
                    .max_by_key(|l| l.pos)
                    .and_then(|l| f.decls.get(&l.pos));
                if let Some(t) = found {
                    nt = t.clone();
                }
            } else if let Some(f) = self.null_field(&s) {
                nt = f.ty.clone();
            }
        }
        if s.kind() == NEW_EXPR
            && !self.type_use()
            && let NKind::Class { args, .. } = &mut nt.kind
            && !args.is_empty()
            && s.children()
                .filter(|c| !matches!(c.kind(), ARG_LIST | CLASS_BODY))
                .flat_map(|c| c.descendants())
                .any(|d| d.kind() == TYPE_ARGUMENTS && d.children().next().is_none())
        {
            for a in args.iter_mut() {
                *a = NType::other();
            }
        }
        nt
    }

    fn poly_conditional(&self, c: &SyntaxNode) -> Option<(SyntaxNode, SyntaxNode)> {
        let (t, f) = conditional_branches(c)?;
        let poly_branch = |b: &SyntaxNode| {
            matches!(strip(b).kind(), LAMBDA_EXPR | METHOD_REF)
                || (strip(b).kind() == CONDITIONAL_EXPR
                    && self.poly_conditional(&strip(b)).is_some())
        };
        if poly_branch(&t) || poly_branch(&f) {
            return Some((t, f));
        }
        let model = self.nulls?.model;
        let primitive_like = |b: &SyntaxNode| match self.provided_type(b).kind {
            NKind::Prim(_) => true,
            NKind::Class { class, .. } => matches!(
                model.class_name(class).as_str(),
                "java/lang/Byte"
                    | "java/lang/Short"
                    | "java/lang/Character"
                    | "java/lang/Integer"
                    | "java/lang/Long"
                    | "java/lang/Float"
                    | "java/lang/Double"
                    | "java/lang/Boolean"
            ),
            _ => false,
        };
        if primitive_like(&t) && primitive_like(&f) {
            return None;
        }
        Some((t, f))
    }

    fn analyse(
        &self,
        e: &SyntaxNode,
        required: &NType,
        provided: &NType,
        status: i32,
        mode: Mode,
        local_flow: bool,
    ) -> Matching {
        let s = strip(e);
        let zero_dims: Vec<bool> = if s.kind() == ARRAY_CREATION_EXPR {
            ast::ArrayCreationExpr::cast(s)
                .map(|a| {
                    a.dim_exprs()
                        .map(|d| {
                            d.expr()
                                .is_some_and(|x| super::int_literal_zero(x.syntax()))
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        match self.nulls {
            Some(n) => nulls::analyse(
                required,
                provided,
                status,
                mode,
                local_flow,
                Some(n),
                &zero_dims,
            ),
            None => nulls::analyse(
                required, provided, status, mode, local_flow, None, &zero_dims,
            ),
        }
    }

    fn branch_statuses(&self, c: &SyntaxNode) -> (u32, u32) {
        self.cond_branches
            .get(&c.text_range().start())
            .copied()
            .unwrap_or((u32::MAX, u32::MAX))
    }

    fn null_call(&self, e: &SyntaxNode) -> Option<&'a NullCall> {
        let s = strip(e);
        self.nf()?.calls.get(&expr_key(&s))
    }

    fn null_field(&self, e: &SyntaxNode) -> Option<&'a NullField> {
        let s = strip(e);
        self.nf()?.fields.get(&crate::attr::pref(&s))
    }

    pub(super) fn decl_type(&self, l: &Local) -> Option<&'a NType> {
        self.nf()?.decls.get(&l.pos)
    }

    pub(super) fn is_free(&self, t: &NType) -> bool {
        is_free_var(t)
            && self
                .nulls
                .is_some_and(|n| n.type_use && n.env.options.pessimistic_free_type_variables)
    }

    fn report_free_dereference(&mut self, t: &NType, range: TextRange) {
        let name = self.var_name(t);
        let (_, nullable) = self.null_names();
        self.report(em::FREE_TYPE_VARIABLE_REFERENCE, &[&name, &nullable], range);
    }

    pub(super) fn free_var_name(&self, l: &Local) -> Option<String> {
        let n = self.nulls?;
        let t = self.decl_type(l)?;
        if !self.is_free(t) {
            return None;
        }
        let NKind::Var(v) = t.kind else {
            return None;
        };
        Some(n.model.type_var_info(v)?.name.as_str().to_string())
    }

    pub(super) fn specd_tag(&self, l: &Local) -> u8 {
        self.decl_type(l).map_or(0, |t| t.tag & MASK)
    }

    pub(super) fn annotated_status(&self, e: &SyntaxNode) -> Option<u32> {
        self.nf()?;
        let s = strip(e);
        match s.kind() {
            METHOD_CALL => {
                let call = self.null_call(&s)?;
                let mut tag = call.decl_tag & MASK;
                if tag == 0 {
                    tag = call.ret.tag & MASK;
                }
                if tag == 0 && self.is_free(&call.ret) {
                    return Some(FREE_TYPEVARIABLE);
                }
                Some(nulls::status_from_tag(tag))
            }
            NAME_EXPR | FIELD_ACCESS => {
                let f = self.null_field(&s)?;
                let tag = (f.decl_tag | f.ty.tag) & MASK;
                if tag & NONNULL != 0 || self.is_checked_field_access(&s) {
                    Some(NON_NULL)
                } else if tag & NULLABLE != 0 {
                    Some(POTENTIALLY_NULL)
                } else if self.is_free(&f.ty) {
                    Some(FREE_TYPEVARIABLE)
                } else {
                    Some(UNKNOWN)
                }
            }
            ARRAY_ACCESS => {
                let t = self.provided_type(&s);
                if self.is_free(&t) {
                    return Some(FREE_TYPEVARIABLE);
                }
                Some(nulls::status_from_tag(t.tag))
            }
            _ => None,
        }
    }

    pub(super) fn syn_fields(&self) -> bool {
        self.nulls.is_some_and(|n| n.env.options.syntactic_fields)
    }

    pub(super) fn field_key(&self, e: &SyntaxNode) -> Option<FieldKey> {
        let s = strip(e);
        match s.kind() {
            NAME_EXPR => {
                if self.local_of(&s).is_some() || self.null_field(&s).is_none() {
                    return None;
                }
                Some(FieldKey::This(vec![name_text(&s)?]))
            }
            FIELD_ACCESS => {
                if let Some(tokens) = this_field_tokens(&s) {
                    return Some(FieldKey::This(tokens));
                }
                let mut tokens = Vec::new();
                let mut cur = s.clone();
                loop {
                    match cur.kind() {
                        FIELD_ACCESS => {
                            tokens.push(name_text(&cur)?);
                            cur = cur.children().find(|c| ast::Expr::can_cast(c.kind()))?;
                        }
                        NAME_EXPR => {
                            tokens.push(name_text(&cur)?);
                            break;
                        }
                        _ => return None,
                    }
                }
                tokens.reverse();
                match self.local_of(&cur) {
                    Some(l) => Some(FieldKey::Qualified(l.pos, tokens)),
                    None => Some(FieldKey::This(tokens)),
                }
            }
            _ => None,
        }
    }

    pub(super) fn is_qualified_name(e: &SyntaxNode) -> bool {
        let mut cur = strip(e);
        if cur.kind() != FIELD_ACCESS {
            return false;
        }
        loop {
            match cur.kind() {
                FIELD_ACCESS => match cur.children().find(|c| ast::Expr::can_cast(c.kind())) {
                    Some(r) => cur = r,
                    None => return false,
                },
                NAME_EXPR => return true,
                _ => return false,
            }
        }
    }

    pub(super) fn record_checked_field(
        &mut self,
        ci: usize,
        key: Option<FieldKey>,
        ttl: i32,
        info: u32,
    ) {
        let entry = CheckedField { key, ttl, info };
        let slots = &mut self.ctxs[ci].checked_fields;
        if let Some(slot) = slots.iter_mut().find(|s| s.is_none()) {
            *slot = Some(entry);
            return;
        }
        slots.push(Some(entry));
        slots.push(None);
    }

    pub(super) fn record_checked_reference(
        &mut self,
        ci: usize,
        e: &SyntaxNode,
        ttl: i32,
        info: u32,
    ) {
        let key = self.field_key(e);
        self.record_checked_field(ci, key, ttl, info);
    }

    pub(super) fn expire_checked_fields(&mut self, ci: usize) {
        for slot in self.ctxs[ci].checked_fields.iter_mut() {
            if let Some(c) = slot {
                c.ttl -= 1;
                if c.ttl == 0 {
                    *slot = None;
                }
            }
        }
    }

    pub(super) fn extend_checked_fields(&mut self, ci: usize, t: i32) {
        for c in self.ctxs[ci].checked_fields.iter_mut().flatten() {
            if c.ttl > 0 {
                c.ttl += t;
            }
        }
    }

    pub(super) fn checked_field_keys(&self, ci: usize, info: u32) -> Vec<Option<FieldKey>> {
        self.ctxs[ci]
            .checked_fields
            .iter()
            .flatten()
            .filter(|c| c.info == info)
            .map(|c| c.key.clone())
            .collect()
    }

    pub(super) fn is_checked_field_access(&self, e: &SyntaxNode) -> bool {
        if self.ctxs[self.cur].checked_fields.is_empty() {
            return false;
        }
        let Some(key) = self.field_key(e) else {
            return false;
        };
        for c in self.ctxs[self.cur].checked_fields.iter().flatten() {
            if c.key.as_ref() == Some(&key) {
                return c.info == NON_NULL;
            }
        }
        false
    }

    pub(super) fn is_reference_field(&self, e: &SyntaxNode) -> bool {
        let s = strip(e);
        matches!(s.kind(), NAME_EXPR | FIELD_ACCESS)
            && self.local_of(&s).is_none()
            && self
                .null_field(&s)
                .is_some_and(|f| !matches!(f.ty.kind, NKind::Prim(_)))
    }

    pub(super) fn syntactic_false_branch(&mut self, cond: &SyntaxNode, flow: &Flow) {
        let Some(b) = ast::BinaryExpr::cast(strip(cond)) else {
            return;
        };
        let (Some(l), Some(r)) = (b.lhs(), b.rhs()) else {
            return;
        };
        let (l, r) = (l.syntax().clone(), r.syntax().clone());
        if self.null_status_of(&r, flow) == NULL && self.is_reference_field(&l) {
            self.record_checked_reference(self.cur, &l, 1, NON_NULL);
        }
        if self.null_status_of(&l, flow) == NULL && self.is_reference_field(&r) {
            self.record_checked_reference(self.cur, &r, 1, NON_NULL);
        }
    }

    pub(super) fn seed_parameter(&self, l: &Local, flow: &mut Flow) {
        let Some(t) = self.decl_type(l) else {
            return;
        };
        let tag = t.tag & MASK;
        if tag == NONNULL {
            flow.mark_as_definitely_non_null(l.var);
        } else if tag == NULLABLE {
            flow.mark_potentially_null_bit(l.var);
        } else if self.is_free(t) {
            flow.mark_null_status(l.var, FREE_TYPEVARIABLE);
        }
    }

    pub(super) fn null_check_npe(&mut self, e: &SyntaxNode, ttl: i32) -> Option<bool> {
        self.nf()?;
        let s = strip(e);
        let nullable = self
            .nulls
            .map(|n| n.nullable_name.clone())
            .unwrap_or_default();
        match s.kind() {
            METHOD_CALL => {
                let call = self.null_call(&s)?;
                let status = self.annotated_status(&s).unwrap_or(UNKNOWN);
                if status == FREE_TYPEVARIABLE && self.is_free(&call.ret) {
                    self.report_free_dereference(&call.ret, expr_range(&s));
                } else if status & POTENTIALLY_NULL != 0 {
                    let readable = call.readable.clone();
                    self.report(
                        em::POTENTIAL_NULL_MESSAGE_SEND,
                        &[&readable],
                        expr_range(&s),
                    );
                } else if call.ret.tag & MASK == NONNULL {
                    self.report_legacy(&s);
                }
                Some(true)
            }
            FIELD_ACCESS | NAME_EXPR => {
                if s.kind() == NAME_EXPR && self.local_of(&s).is_some() {
                    return None;
                }
                let f = self.null_field(&s)?;
                if self.is_checked_field_access(&s) {
                    return Some(true);
                }
                let simple = s.kind() == NAME_EXPR;
                let name_range = s
                    .children_with_tokens()
                    .filter_map(|t| t.into_token())
                    .filter(|t| t.kind() == IDENT)
                    .last()
                    .map(|t| t.text_range())
                    .unwrap_or_else(|| expr_range(&s));
                if self.type_use() && (simple || Self::is_qualified_name(&s)) {
                    if f.ty.tag & MASK == NONNULL {
                        return Some(true);
                    }
                    if f.ty.tag & NULLABLE != 0 {
                        self.report(em::DEREFERENCING_NULLABLE, &[&nullable], name_range);
                        return Some(true);
                    }
                }
                if ttl > 0 && self.syn_fields() {
                    self.record_checked_reference(self.cur, &s, ttl, NON_NULL);
                }
                if self.type_use() && f.ty.tag & NULLABLE != 0 {
                    self.report(em::DEREFERENCING_NULLABLE, &[&nullable], name_range);
                    return Some(true);
                }
                if self.is_free(&f.ty) {
                    self.report_free_dereference(&f.ty, name_range);
                    return Some(true);
                }
                if f.decl_tag & NULLABLE != 0 {
                    let name = f.name.clone();
                    self.report(
                        em::NULLABLE_FIELD_REFERENCE,
                        &[&name, &nullable],
                        name_range,
                    );
                    return Some(true);
                }
                Some(false)
            }
            ARRAY_ACCESS => {
                let t = self.provided_type(&s);
                if t.tag & MASK == NONNULL {
                    return Some(true);
                }
                if t.tag & NULLABLE != 0 {
                    self.report(em::ARRAY_REFERENCE_POTENTIAL_NULL, &[], expr_range(&s));
                    return Some(true);
                }
                None
            }
            CAST_EXPR => {
                let inner = cast_operand(&s)?;
                self.null_check_npe(&inner, ttl)
            }
            _ => None,
        }
    }

    fn null_names(&self) -> (String, String) {
        let n = self.nulls.expect("null analysis");
        (n.nonnull_name.clone(), n.nullable_name.clone())
    }

    fn call_contradictions(&mut self, node: &SyntaxNode, call: &NullCall, args: &[SyntaxNode]) {
        let Some(n) = self.nulls else {
            return;
        };
        if call.generic
            && ast::MethodCall::cast(node.clone()).is_some_and(|c| c.type_arguments().is_some())
        {
            return;
        }
        let ctor = node.kind() == NEW_EXPR;
        let ret_bad = !ctor && has_contradiction(&call.ret);
        let bad_param = call.params.iter().position(has_contradiction);
        if !ret_bad && bad_param.is_none() {
            return;
        }
        let selector = if ctor {
            "<init>".to_string()
        } else {
            match ast::MethodCall::cast(node.clone()).and_then(|c| c.name()) {
                Some(t) => ast::token_name(&t).to_string(),
                None => return,
            }
        };
        let ret = if ctor {
            "void".to_string()
        } else {
            n.render(&call.ret, true)
        };
        let params: Vec<String> = call.params.iter().map(|p| n.render(p, true)).collect();
        let (nonnull, nullable) = self.null_names();
        let range = match bad_param {
            Some(i) if !ret_bad && call.generic && i < args.len() => expr_range(&args[i]),
            _ => trimmed_range(node),
        };
        let params = params.join(", ");
        self.report(
            em::CONTRADICTORY_NULL_ANNOTATIONS_INFERRED,
            &[&nonnull, &nullable, &ret, &selector, &params],
            range,
        );
    }

    pub(super) fn method_ref_checks_in(&mut self, e: &SyntaxNode, target: &NType) {
        let s = strip(e);
        match s.kind() {
            CONDITIONAL_EXPR => {
                for c in s
                    .children()
                    .filter(|c| ast::Expr::can_cast(c.kind()))
                    .skip(1)
                {
                    self.method_ref_checks_in(&c, target);
                }
            }
            SWITCH_EXPR => {
                if let Some(block) = ast::SwitchExpr::cast(s.clone()).and_then(|x| x.block()) {
                    for re in super::walk::switch_results(block.syntax()) {
                        self.method_ref_checks_in(&re, target);
                    }
                }
            }
            METHOD_REF => self.functional_contradiction(e, target),
            _ => {}
        }
    }

    pub(super) fn functional_contradiction(&mut self, e: &SyntaxNode, target: &NType) {
        let Some(n) = self.nulls.filter(|n| n.type_use) else {
            return;
        };
        let s = strip(e);
        if !matches!(s.kind(), LAMBDA_EXPR | METHOD_REF) {
            return;
        }
        let Some(&(iface, name, desc)) = self
            .nf()
            .and_then(|nf| nf.functionals.get(&crate::attr::pref(&s)))
        else {
            return;
        };
        let open = s.kind() == METHOD_REF;
        let Some((ret, ps)) = n.sam_types_with(Some(target), iface, name, desc, open) else {
            return;
        };
        if !has_contradiction(&ret) && !ps.iter().any(has_contradiction) {
            if s.kind() == METHOD_REF && !has_contradiction(target) {
                self.method_ref_null_checks(&s, e, target, (iface, name, desc), &ret, &ps);
            }
            return;
        }
        let ret = n.render(&ret, true);
        let ps: Vec<String> = ps.iter().map(|p| n.render(p, true)).collect();
        let (nonnull, nullable) = self.null_names();
        let range = trimmed_range(&s);
        let span = merapi_span::Span::new(self.file, range);
        if self.has_diagnostic(
            em::CONTRADICTORY_NULL_ANNOTATIONS_INFERRED_FUNCTION_TYPE,
            span,
        ) {
            return;
        }
        self.report(
            em::CONTRADICTORY_NULL_ANNOTATIONS_INFERRED_FUNCTION_TYPE,
            &[&nonnull, &nullable, &ret, "", &ps.join(", ")],
            range,
        );
    }

    fn method_ref_null_checks(
        &mut self,
        s: &SyntaxNode,
        outer: &SyntaxNode,
        target: &NType,
        sam: (ClassId, Symbol, Symbol),
        ret: &NType,
        ps: &[NType],
    ) {
        let Some(n) = self.nulls else {
            return;
        };
        let range = trimmed_range(outer);
        let span = merapi_span::Span::new(self.file, range);
        if [
            em::REFERENCE_EXPRESSION_PARAMETER_NULLITY_MISMATCH,
            em::REFERENCE_EXPRESSION_PARAMETER_NULLITY_UNCHECKED,
            em::REFERENCE_EXPRESSION_RETURN_NULL_REDEF,
            em::REFERENCE_EXPRESSION_RETURN_NULL_REDEF_UNCHECKED,
        ]
        .into_iter()
        .any(|k| self.has_diagnostic(k, span))
        {
            return;
        }
        if nulls::mentions_other(target)
            || nulls::mentions_other(ret)
            || ps.iter().any(nulls::mentions_other)
        {
            return;
        }
        let Some(info) = self
            .nf()
            .and_then(|nf| nf.method_refs.get(&crate::attr::pref(s)))
        else {
            return;
        };
        if info.array_clone.is_some()
            && info.unbound
            && ast::MethodRef::cast(s.clone())
                .and_then(|m| m.qualifier())
                .is_some_and(|q| q.syntax().descendants().any(|d| d.kind() == ANNOTATION))
        {
            return;
        }
        let bound_receiver = match &info.receiver {
            Some(t) if nulls::mentions_other(t) => return,
            r => r.clone(),
        };
        let array_clone = match (&info.array_clone, &bound_receiver) {
            (Some(_), Some(t)) => Some(t.clone()),
            (a, _) => a.clone(),
        };
        let (owner, mname, mdesc) = match &info.array_clone {
            Some(_) => (n.model.object_class(), info.name, info.descriptor),
            None => (info.owner, info.name, info.descriptor),
        };
        let Some(mn) = n.method(owner, mname, mdesc) else {
            return;
        };
        let ctor = info.name.as_str() == "<init>";
        let unbound = info.unbound;
        let receiver = if unbound {
            ps.first().cloned()
        } else {
            bound_receiver
        };
        let class_params = n.class_params(mn.owner);
        let receiver_super = receiver.as_ref().and_then(|r| match &r.kind {
            NKind::Var(v) => {
                let (first, rest) = n.var_bounds(*v);
                first
                    .into_iter()
                    .chain(rest)
                    .find_map(|b| n.as_super(&b, mn.owner))
            }
            _ => n.as_super(r, mn.owner),
        });
        let map: Vec<_> = receiver_super
            .clone()
            .and_then(|sup| match sup.kind {
                NKind::Class { args, .. } if args.len() == class_params.len() => {
                    Some(class_params.iter().copied().zip(args).collect())
                }
                _ => None,
            })
            .unwrap_or_default();
        let (iface, name, desc) = sam;
        let Some(contract) = self.contract_signature(target, iface, name, desc) else {
            return;
        };
        let contracts = n.sam_contract_params(target, iface, name);
        let contract_for = |this: &Self, idx: usize, param: &NType| -> Option<String> {
            if contracts.len() < 2 {
                return Some(contract.clone());
            }
            let wanted = n.render(param, true);
            contracts.iter().find_map(|(c, d, params)| {
                let p = params.as_ref()?.get(idx)?;
                if n.render(p, true) == wanted {
                    this.contract_signature(target, *c, name, *d)
                } else {
                    None
                }
            })
        };
        let first_nonnull = |t: &NType| {
            t.tag & NONNULL != 0
                || match &t.kind {
                    NKind::Var(v) => {
                        let (c, rest) = n.var_bounds(*v);
                        c.into_iter()
                            .chain(rest)
                            .next()
                            .is_some_and(|b| b.tag & NONNULL != 0)
                    }
                    _ => false,
                }
        };
        if unbound
            && let Some(first) = ps.first()
            && !first_nonnull(first)
        {
            let mut declaring = match &receiver_super {
                Some(t) => t.clone(),
                None => NType::plain(NKind::Class {
                    class: mn.owner,
                    args: Vec::new(),
                    outer: None,
                }),
            };
            declaring.tag = NONNULL;
            declaring.anno = None;
            let required = n.render(&declaring, true);
            let provided = n.render(first, true);
            let key = if first.tag & NULLABLE != 0 {
                em::REFERENCE_EXPRESSION_PARAMETER_NULLITY_MISMATCH
            } else {
                em::REFERENCE_EXPRESSION_PARAMETER_NULLITY_UNCHECKED
            };
            if let Some(c) = contract_for(self, 0, first) {
                self.report(key, &["'this'", &required, &provided, &c], range);
            }
        }
        let offset = usize::from(unbound);
        let provided_len = ps.len().saturating_sub(offset);
        let expected_len = mn.params.len();
        let varargs = mn.varargs
            && (provided_len != expected_len
                || expected_len
                    .checked_sub(1)
                    .and_then(|i| ps.get(i).zip(mn.params.get(i)))
                    .is_none_or(|(d, b)| !erasure_compatible(n, d, &n.subst(b, &map))));
        let len = if mn.varargs {
            provided_len
        } else {
            provided_len.min(expected_len)
        };
        for i in 0..len {
            let Some(desc_param) = ps.get(i + offset) else {
                break;
            };
            let binding = if varargs && i + 1 >= expected_len {
                match mn.params.last().map(|p| &p.kind) {
                    Some(NKind::Array(c)) => (**c).clone(),
                    _ => continue,
                }
            } else {
                match mn.params.get(i) {
                    Some(p) => p.clone(),
                    None => continue,
                }
            };
            let binding = n.subst(&binding, &map);
            if nulls::mentions_any_var(&binding) || matches!(binding.kind, NKind::Wildcard(..)) {
                continue;
            }
            let to_check = match &binding.kind {
                NKind::Prim(p) if !matches!(desc_param.kind, NKind::Prim(_)) => match n.boxed(p) {
                    Some(mut b) => {
                        b.tag = NONNULL;
                        b
                    }
                    None => continue,
                },
                _ => binding.clone(),
            };
            let m = nulls::analyse(
                &to_check,
                desc_param,
                UNKNOWN as i32,
                Mode::Compatible,
                true,
                Some(n),
                &[],
            );
            if m.is_any_mismatch() {
                let index = (i + 1).to_string();
                let required = n.render(&binding, true);
                let provided = n.render(desc_param, true);
                let key = if m.is_unchecked() {
                    em::REFERENCE_EXPRESSION_PARAMETER_NULLITY_UNCHECKED
                } else {
                    em::REFERENCE_EXPRESSION_PARAMETER_NULLITY_MISMATCH
                };
                if let Some(c) = contract_for(self, i + offset, desc_param) {
                    self.report(key, &[&index, &required, &provided, &c], range);
                }
            }
        }
        let provided_ret = if let Some(mut a) = array_clone {
            a.tag = NONNULL;
            a
        } else if ctor {
            let mut t = receiver_class_type(n, mn.owner);
            t.tag = NONNULL;
            t
        } else {
            n.subst(&mn.ret, &map)
        };
        if matches!(provided_ret.kind, NKind::Prim(_) | NKind::Void)
            || matches!(ret.kind, NKind::Void)
            || (mname.as_str() == "getClass" && mn.params.is_empty())
            || nulls::mentions_any_var(&provided_ret)
            || matches!(provided_ret.kind, NKind::Wildcard(..))
        {
            return;
        }
        let m = nulls::analyse(
            ret,
            &provided_ret,
            UNKNOWN as i32,
            Mode::Compatible,
            true,
            Some(n),
            &[],
        );
        if m.is_any_mismatch() {
            let key = if m.is_unchecked() {
                em::REFERENCE_EXPRESSION_RETURN_NULL_REDEF_UNCHECKED
            } else {
                em::REFERENCE_EXPRESSION_RETURN_NULL_REDEF
            };
            let promised = n.render(ret, true);
            let provided = n.render(&provided_ret, true);
            self.report(key, &[&contract, &promised, &provided], range);
        }
    }

    fn contract_signature(
        &self,
        target: &NType,
        iface: ClassId,
        name: Symbol,
        desc: Symbol,
    ) -> Option<String> {
        let n = self.nulls?;
        let mn = n.method(iface, name, desc)?;
        let sup = n.as_super(target, mn.owner)?;
        let NKind::Class { args, .. } = &sup.kind else {
            return None;
        };
        let args = n.non_wildcard_args(mn.owner, args)?;
        let map: Vec<_> = n
            .class_params(mn.owner)
            .into_iter()
            .zip(args.iter().cloned())
            .collect();
        let owner = NType::plain(NKind::Class {
            class: mn.owner,
            args,
            outer: None,
        });
        let params: Vec<String> = mn
            .params
            .iter()
            .map(|p| n.render_plain(&n.subst(p, &map), true))
            .collect();
        Some(format!(
            "{}.{}({})",
            n.render_plain(&owner, true),
            name.as_str(),
            params.join(", ")
        ))
    }

    pub(super) fn analyse_arguments(&mut self, node: &SyntaxNode, flow: &Flow) {
        let Some(call) = self.null_call(node) else {
            return;
        };
        let Some(arg_list) = node.children().find(|c| c.kind() == ARG_LIST) else {
            return;
        };
        let args: Vec<SyntaxNode> = arg_list
            .children()
            .filter(|c| ast::Expr::can_cast(c.kind()))
            .collect();
        let type_use = self.type_use();
        if type_use {
            let nested_poly = call.poly
                && node
                    .ancestors()
                    .skip(1)
                    .find(|a| {
                        !matches!(
                            a.kind(),
                            PAREN_EXPR
                                | CONDITIONAL_EXPR
                                | SWITCH_EXPR
                                | SWITCH_RULE
                                | SWITCH_GROUP
                                | SWITCH_BLOCK
                                | EXPR_STMT
                                | YIELD_STMT
                                | BLOCK
                        )
                    })
                    .filter(|a| a.kind() == ARG_LIST)
                    .and_then(|l| l.parent())
                    .and_then(|c| self.null_call(&c))
                    .is_some_and(|c| c.generic);
            self.call_contradictions(node, call, &args);
            for (var, arg) in call.bound_problems.iter().filter(|_| !nested_poly) {
                let mut d = merapi_diag::Diagnostic::warning(em::NULLITY_MISMATCH_TYPE_ARGUMENT)
                    .at(merapi_span::Span::new(self.file_id(), expr_range(node)));
                d.args = vec![var.clone(), arg.clone()];
                self.push_diagnostic(d);
            }
            let last = call.params.len().saturating_sub(1);
            for (i, a) in args.iter().enumerate() {
                let p = match call.params.get(i.min(last)) {
                    Some(p) if call.varargs && i >= last => match &p.kind {
                        NKind::Array(c) => (**c).clone(),
                        _ => continue,
                    },
                    Some(p) => p.clone(),
                    None => continue,
                };
                if matches!(strip(a).kind(), CONDITIONAL_EXPR | SWITCH_EXPR) {
                    if !nulls::mentions_other(&p) && !nulls::mentions_any_var(&p) {
                        self.method_ref_checks_in(a, &p);
                    }
                    continue;
                }
                self.functional_contradiction(a, &p);
            }
        }
        let has_flow = call.param_decl_tags.iter().any(|t| *t != 0);
        let mut num = call.params.len();
        let mut pass_through = false;
        let mut var_pos = None;
        if (type_use || has_flow) && call.varargs && num > 0 {
            let vp = num - 1;
            var_pos = Some(vp);
            if num == args.len() {
                let last = self.provided_type(&args[vp]);
                if matches!(last.kind, NKind::Null)
                    || matches!(last.kind, NKind::Other)
                    || last.dims() == call.params[vp].dims()
                {
                    pass_through = true;
                }
            }
            if !pass_through {
                num -= 1;
            }
        }
        if type_use {
            for i in 0..num.min(args.len()) {
                let expected = call.params[i].clone();
                self.analyse_one_argument(&expected, &args[i], flow);
            }
            if !pass_through
                && let Some(vp) = var_pos
                && let NKind::Array(elem) = &call.params[vp].kind
            {
                let elem = (**elem).clone();
                for a in args.iter().skip(num) {
                    self.analyse_one_argument(&elem, a, flow);
                }
            }
        } else if has_flow {
            for i in 0..num.min(args.len()) {
                if call.param_decl_tags[i] & NONNULL != 0 {
                    let status = self.null_status_of(&args[i], flow);
                    if status != NON_NULL {
                        let provided = self.provided_type(&args[i]);
                        let mut expected = call.params[i].clone();
                        expected.tag = NONNULL;
                        self.record_nullity_mismatch(
                            &args[i], &provided, &expected, status, None, flow,
                        );
                    }
                }
            }
        }
    }

    fn analyse_one_argument(&mut self, expected: &NType, arg: &SyntaxNode, flow: &Flow) {
        let s = strip(arg);
        if s.kind() == CONDITIONAL_EXPR
            && expected.is_reference()
            && let Some((t, f)) = self.poly_conditional(&s)
        {
            let (st, sf) = self.branch_statuses(&s);
            self.internal_analyse_one_argument(expected, &t, st, flow);
            self.internal_analyse_one_argument(expected, &f, sf, flow);
            return;
        }
        if s.kind() == SWITCH_EXPR
            && let Some(block) = ast::SwitchExpr::cast(s.clone()).and_then(|x| x.block())
        {
            for re in super::walk::switch_results(block.syntax()) {
                let st = self.null_status_of(&re, flow);
                self.internal_analyse_one_argument(expected, &re, st, flow);
            }
            return;
        }
        let status = self.null_status_of(arg, flow);
        self.internal_analyse_one_argument(expected, arg, status, flow);
    }

    fn internal_analyse_one_argument(
        &mut self,
        expected: &NType,
        arg: &SyntaxNode,
        status: u32,
        flow: &Flow,
    ) {
        let provided = self.provided_type(arg);
        let m = self.analyse(
            arg,
            expected,
            &provided,
            status as i32,
            Mode::Compatible,
            false,
        );
        if m.is_any_mismatch() {
            self.record_nullity_mismatch(arg, &provided, expected, status, Some(m), flow);
        } else {
            self.legacy_warning(arg, &m);
        }
    }

    fn legacy_warning(&mut self, e: &SyntaxNode, m: &Matching) {
        if m.severity != nulls::Severity::Ok || !m.warn || m.null_status != NON_NULL as i32 {
            return;
        }
        self.report_legacy(e);
    }

    fn report_legacy(&mut self, e: &SyntaxNode) {
        let s = strip(e);
        if s.kind() != METHOD_CALL {
            return;
        }
        let Some(call) = self.null_call(&s) else {
            return;
        };
        let Some((declaring, original, external)) = &call.legacy else {
            return;
        };
        let Some(n) = self.nulls else {
            return;
        };
        let mut d = merapi_diag::Diagnostic::warning(em::NONNULL_TYPE_VARIABLE_FROM_LEGACY)
            .at(merapi_span::Span::new(self.file_id(), expr_range(&s)));
        d.args = vec![n.nonnull_name.clone(), declaring.clone(), original.clone()];
        if !*external {
            d.severity = merapi_diag::Severity::Info;
        }
        self.push_diagnostic(d);
    }

    pub(super) fn check_return(&mut self, e: &SyntaxNode, flow: &Flow) {
        if let Some(required) = self.ret_type.clone().filter(|_| self.type_use()) {
            self.method_ref_checks_in(e, &required);
        }
        if flow.reach_mode() != REACHABLE {
            return;
        }
        let Some(required) = self.ret_type.clone() else {
            return;
        };
        if self.type_use() {
            self.functional_contradiction(e, &required);
            let s = strip(e);
            if s.kind() == CONDITIONAL_EXPR
                && required.is_reference()
                && let Some((t, f)) = self.poly_conditional(&s)
            {
                let (st, sf) = self.branch_statuses(&s);
                self.internal_check_against(&required, &t, st, flow);
                self.internal_check_against(&required, &f, sf, flow);
                return;
            }
            let status = self.null_status_of(e, flow);
            self.internal_check_against(&required, e, status, flow);
        } else {
            let status = self.null_status_of(e, flow);
            if status != NON_NULL && required.tag & NONNULL != 0 {
                let provided = self.provided_type(e);
                self.record_nullity_mismatch(e, &provided, &required, status, None, flow);
            }
        }
    }

    pub(super) fn initializer_elements(&self, node: &SyntaxNode) -> Option<NType> {
        if !self.type_use() {
            return None;
        }
        let array = self.initializer_type(node)?;
        match array.kind {
            NKind::Array(c) => Some(*c),
            _ => None,
        }
    }

    fn initializer_type(&self, node: &SyntaxNode) -> Option<NType> {
        let parent = node.parent()?;
        match parent.kind() {
            ARRAY_CREATION_EXPR => self
                .nf()
                .and_then(|nf| nf.exprs.get(&crate::attr::pref(node)))
                .cloned(),
            ARRAY_INITIALIZER => match self.initializer_type(&parent)?.kind {
                NKind::Array(c) => Some(*c),
                _ => None,
            },
            VARIABLE_DECLARATOR
                if let Some(t) = self
                    .nf()
                    .and_then(|nf| nf.array_initializers.get(&crate::attr::pref(node))) =>
            {
                Some(t.clone())
            }
            VARIABLE_DECLARATOR if parent.parent().is_some_and(|g| g.kind() == FIELD_DECL) => {
                let name = ast::VariableDeclarator::cast(parent)?.name()?;
                self.nf()?
                    .field_decls
                    .get(&name.text_range().start())
                    .map(|fd| fd.ty.clone())
            }
            _ => None,
        }
    }

    pub(super) fn check_against(&mut self, required: &NType, e: &SyntaxNode, flow: &Flow) {
        if !required.is_reference() {
            return;
        }
        self.method_ref_checks_in(e, required);
        if flow.reach_mode() != REACHABLE {
            return;
        }
        self.functional_contradiction(e, required);
        let s = strip(e);
        if s.kind() == CONDITIONAL_EXPR
            && let Some((t, f)) = self.poly_conditional(&s)
        {
            let (st, sf) = self.branch_statuses(&s);
            self.internal_check_against(required, &t, st, flow);
            self.internal_check_against(required, &f, sf, flow);
            return;
        }
        let status = self.null_status_of(e, flow);
        self.internal_check_against(required, e, status, flow);
    }

    fn has_diagnostic(&self, key: merapi_diag::MessageKey, span: merapi_span::Span) -> bool {
        self.out
            .iter()
            .any(|d| d.key.code == key.code && d.primary.as_ref().is_some_and(|p| p.span == span))
    }

    pub(super) fn check_cast_null(&mut self, node: &SyntaxNode) {
        if !self.type_use() {
            return;
        }
        let Some(n) = self.nulls else {
            return;
        };
        let Some(c) = ast::CastExpr::cast(node.clone()) else {
            return;
        };
        let (Some(inner), Some(ty)) = (cast_operand(node), c.ty()) else {
            return;
        };
        let ty_node = ty.syntax();
        let range = ty_node.text_range();
        let Some(file_index) = n.sources.files.iter().position(|f| f.file == self.file) else {
            return;
        };
        let resolved = n
            .sources
            .ecj_type_refs
            .lock()
            .get(&self.file)
            .and_then(|m| m.get(&range.start()).cloned());
        let Some((end, resolved)) = resolved else {
            return;
        };
        if end != range.end() {
            return;
        }
        let mut target = n.from_type(&resolved);
        super::nullbounds::annotate(n, n.sources, file_index, &mut target, ty_node);
        let inner = strip(&inner);
        let provided = self.provided_type(&inner);
        if matches!(provided.kind, NKind::Other) {
            return;
        }
        if !target.is_reference() {
            return;
        }
        let m = self.analyse(&inner, &target, &provided, -1, Mode::Compatible, false);
        if m.is_any_mismatch() {
            let from = self.render(&provided);
            let to = self.render(&target);
            let mut outer = node.clone();
            while let Some(p) = outer.parent().filter(|p| p.kind() == PAREN_EXPR) {
                outer = p;
            }
            self.report(
                em::UNSAFE_NULLNESS_CAST,
                &[&from, &to],
                crate::unused::trimmed_range(&outer),
            );
        }
    }

    pub(super) fn instanceof_null_annotations(&mut self, node: &SyntaxNode) {
        use super::nullbounds::{annotate, annotation_tag};
        let Some(n) = self.nulls.filter(|n| n.type_use) else {
            return;
        };
        let Some(i) = ast::InstanceofExpr::cast(node.clone()) else {
            return;
        };
        let Some(e) = i.expr() else {
            return;
        };
        let (ty, mods) = match i.pattern() {
            Some(p) if p.syntax().kind() == TYPE_PATTERN => (
                p.syntax()
                    .children()
                    .find(|t| ast::Type::can_cast(t.kind())),
                None,
            ),
            Some(_) => return,
            None => (
                i.ty().map(|t| t.syntax().clone()),
                node.children().find(|m| m.kind() == MODIFIERS),
            ),
        };
        let Some(ty) = ty else {
            return;
        };
        let Some(file_index) = n.sources.files.iter().position(|f| f.file == self.file) else {
            return;
        };
        let nulls_in = |x: &SyntaxNode, deep: bool| -> Vec<(u8, merapi_model::ClassId)> {
            let annos: Vec<SyntaxNode> = if deep {
                x.descendants().filter(|a| a.kind() == ANNOTATION).collect()
            } else {
                x.children().filter(|a| a.kind() == ANNOTATION).collect()
            };
            annos
                .iter()
                .filter_map(|a| annotation_tag(n, n.sources, file_index, a))
                .collect()
        };
        let mod_tags = mods
            .as_ref()
            .map(|m| nulls_in(m, false))
            .unwrap_or_default();
        if mod_tags.is_empty() && nulls_in(&ty, true).is_empty() {
            return;
        }
        let range = ty.text_range();
        let resolved = n
            .sources
            .ecj_type_refs
            .lock()
            .get(&self.file)
            .and_then(|m| m.get(&range.start()).cloned());
        let Some((end, resolved)) = resolved else {
            return;
        };
        if end != range.end() {
            return;
        }
        let mut checked = n.from_type(&resolved);
        annotate(n, n.sources, file_index, &mut checked, &ty);
        let unresolved = matches!(resolved, merapi_model::Type::Error);
        if matches!(checked.kind, NKind::Other) && !unresolved {
            return;
        }
        if !mod_tags.is_empty() {
            let dims = checked.dims();
            let mut leaf = &checked;
            while let NKind::Array(c) = &leaf.kind {
                leaf = c;
            }
            let inner = match &leaf.kind {
                NKind::Class { class, .. } => n.inner_depth(*class),
                _ => 0,
            };
            let mut path = vec![(0u8, 0u8); dims];
            path.extend(std::iter::repeat_n((1u8, 0u8), inner));
            for (tag, c) in mod_tags {
                n.place(&mut checked, &path, tag, Some(c));
            }
        }
        let e = e.syntax().clone();
        let provided = self.provided_type(&e);
        if !unresolved && matches!(provided.kind, NKind::Other | NKind::Null) {
            return;
        }
        let compatible = !unresolved && instanceof_compatible(n, &provided, &checked, 0);
        if compatible
            && !self
                .analyse(&e, &checked, &provided, -1, Mode::Compatible, false)
                .is_any_mismatch()
        {
            return;
        }
        let start = mods
            .filter(|m| m.children().any(|a| a.kind() == ANNOTATION))
            .map_or(range.start(), |m| crate::unused::trimmed_range(&m).start());
        let span =
            merapi_span::Span::new(self.file, merapi_span::TextRange::new(start, range.end()));
        if self.has_diagnostic(em::NULL_ANNOTATION_UNSUPPORTED_LOCATION_AT_TYPE, span) {
            return;
        }
        self.push_diagnostic(
            merapi_diag::Diagnostic::error(em::NULL_ANNOTATION_UNSUPPORTED_LOCATION_AT_TYPE)
                .at(span),
        );
    }

    pub(super) fn check_lambda_expression(&mut self, e: &SyntaxNode, flow: &Flow) {
        let Some(required) = self.ret_type.clone() else {
            return;
        };
        let status = self.null_status_of(e, flow);
        if status != NON_NULL && required.tag & NONNULL != 0 {
            let provided = self.provided_type(e);
            self.record_nullity_mismatch(e, &provided, &required, status, None, flow);
        }
    }

    fn internal_check_against(
        &mut self,
        required: &NType,
        e: &SyntaxNode,
        status: u32,
        flow: &Flow,
    ) {
        let provided = self.provided_type(e);
        let m = self.analyse(
            e,
            required,
            &provided,
            status as i32,
            Mode::Compatible,
            true,
        );
        if m.is_definite_mismatch() {
            self.report_type_mismatch(e, &provided, required, &m);
        } else {
            self.legacy_warning(e, &m);
            if m.is_unchecked() {
                self.record_nullity_mismatch(e, &provided, required, status, Some(m), flow);
            }
        }
    }

    pub(super) fn check_assignment(
        &mut self,
        var: &NType,
        decl_tag: u8,
        is_local: bool,
        e: &SyntaxNode,
        status: u32,
        flow: &Flow,
    ) -> u32 {
        let provided = self.provided_type(e);
        self.check_assignment_with(var, decl_tag, is_local, e, status, flow, provided, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_assignment_with(
        &mut self,
        var: &NType,
        decl_tag: u8,
        is_local: bool,
        e: &SyntaxNode,
        status: u32,
        flow: &Flow,
        provided: NType,
        from_expr: bool,
    ) -> u32 {
        let mut has_reported = false;
        let lhs_tag;
        if !self.type_use() {
            lhs_tag = decl_tag & MASK;
        } else {
            if from_expr {
                self.functional_contradiction(e, var);
            }
            let s = strip(e);
            if from_expr
                && s.kind() == CONDITIONAL_EXPR
                && var.is_reference()
                && let Some((t, f)) = self.poly_conditional(&s)
            {
                let (st, sf) = self.branch_statuses(&s);
                let s1 = self.check_assignment(var, decl_tag, is_local, &t, st, flow);
                let s2 = self.check_assignment(var, decl_tag, is_local, &f, sf, flow);
                return if s1 == s2 { s1 } else { status };
            }
            if from_expr
                && s.kind() == SWITCH_EXPR
                && let Some(block) = ast::SwitchExpr::cast(s.clone()).and_then(|x| x.block())
            {
                let results = super::walk::switch_results(block.syntax());
                if !results.is_empty() {
                    let mut first = None;
                    let mut identical = true;
                    for re in &results {
                        let st = self.null_status_of(re, flow);
                        let r = self.check_assignment(var, decl_tag, is_local, re, st, flow);
                        match first {
                            None => first = Some(r),
                            Some(f) => identical &= f == r,
                        }
                    }
                    return match first {
                        Some(f) if identical => f,
                        _ => status,
                    };
                }
            }
            lhs_tag = var.tag & MASK;
            let m = self.analyse(e, var, &provided, status as i32, Mode::Compatible, is_local);
            if m.is_any_mismatch() {
                self.record_nullity_mismatch(e, &provided, var, status, Some(m), flow);
                has_reported = true;
            } else {
                self.legacy_warning(e, &m);
                if m.null_status != UNKNOWN as i32 {
                    return m.null_status as u32;
                }
            }
        }
        if lhs_tag == NONNULL && status != NON_NULL {
            if !has_reported {
                self.record_nullity_mismatch(e, &provided, var, status, None, flow);
            }
            return NON_NULL;
        } else if lhs_tag == NULLABLE && status == UNKNOWN {
            if self.is_free(&provided) {
                return POTENTIALLY_NULL | POTENTIALLY_NON_NULL;
            }
            return POTENTIALLY_NULL | POTENTIALLY_UNKNOWN;
        }
        status
    }

    fn record_nullity_mismatch(
        &mut self,
        e: &SyntaxNode,
        provided: &NType,
        required: &NType,
        status: u32,
        m: Option<Matching>,
        flow: &Flow,
    ) {
        self.record_mismatch_from(self.cur, e, provided, required, status, m, flow);
    }

    #[allow(clippy::too_many_arguments)]
    fn record_mismatch_from(
        &mut self,
        start: usize,
        e: &SyntaxNode,
        provided: &NType,
        required: &NType,
        status: u32,
        m: Option<Matching>,
        flow: &Flow,
    ) {
        let s = strip(e);
        if s.kind() == NAME_EXPR
            && let Some(l) = self.local_of(&s)
            && !l.var.base
        {
            let hide = self.ctxs[start].tag & HIDE_NULL_COMPARISON_WARNING;
            let mut ci = Some(start);
            while let Some(c) = ci {
                let take = match self.ctxs[c].kind {
                    Kind::Loop => true,
                    Kind::Finally => {
                        status == UNKNOWN
                            || (self.ctxs[c].tag & DEFER_NULL_DIAGNOSTIC != 0 && status != NULL)
                    }
                    _ => false,
                };
                if take {
                    let info = (self.ctxs[c].kind == Kind::Loop).then(|| flow.unconditional_copy());
                    let subject = self.subject(&s, Some(&l));
                    self.ctxs[c].nulls.push(NullRec {
                        subject,
                        check: ASSIGN_TO_NONNULL | hide,
                        info,
                        mismatch: Some(Box::new(Mismatch {
                            node: s.clone(),
                            provided: provided.clone(),
                            expected: required.clone(),
                            matching: m,
                        })),
                    });
                    return;
                }
                ci = self.ctxs[c].parent;
            }
        }
        match m {
            Some(m) => self.report_type_mismatch(e, provided, required, &m),
            None => self.report_decl_mismatch(e, provided, required, status),
        }
    }

    pub(super) fn deferred_mismatch(
        &mut self,
        mm: &Mismatch,
        status: u32,
        defer: bool,
        parent: Option<usize>,
        flow: &Flow,
    ) {
        if status == NON_NULL {
            return;
        }
        if defer {
            if let Some(p) = parent {
                self.record_mismatch_from(
                    p,
                    &mm.node,
                    &mm.provided,
                    &mm.expected,
                    status,
                    None,
                    flow,
                );
            }
            return;
        }
        match &mm.matching {
            Some(m) => {
                let mut m = m.clone();
                if m.null_status != status as i32 {
                    m.null_status = status as i32;
                    m.at_detail = false;
                }
                self.report_type_mismatch(&mm.node, &mm.provided, &mm.expected, &m);
            }
            None => self.report_decl_mismatch(&mm.node, &mm.provided, &mm.expected, status),
        }
    }

    fn render(&self, t: &NType) -> String {
        self.nulls.map(|n| n.render(t, true)).unwrap_or_default()
    }

    fn short_annotated(&self, t: &NType) -> String {
        let Some(n) = self.nulls else {
            return String::new();
        };
        if t.tag & MASK != 0 {
            return n.render(t, true);
        }
        format!("@{} {}", n.nonnull_name, n.render_plain(t, true))
    }

    fn var_name(&self, t: &NType) -> String {
        match &t.kind {
            NKind::Var(v) => self
                .nulls
                .and_then(|n| n.model.type_var_info(*v))
                .map(|i| i.name.to_string())
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn source_name(&self, t: &NType) -> String {
        let Some(n) = self.nulls else {
            return String::new();
        };
        match &t.kind {
            NKind::Wildcard(k, b) => {
                let bound = b
                    .as_deref()
                    .map(|b| self.source_name(b))
                    .unwrap_or_default();
                match k {
                    1 => format!("? extends {bound}"),
                    2 => format!("? super {bound}"),
                    _ => "?".to_string(),
                }
            }
            NKind::Class { class, .. } => n
                .render_plain(
                    &NType::plain(NKind::Class {
                        class: *class,
                        args: Vec::new(),
                        outer: None,
                    }),
                    true,
                )
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_string(),
            NKind::Var(_) => self.var_name(t),
            NKind::Array(c) => format!("{}[]", self.source_name(c)),
            _ => n.render_plain(t, true),
        }
    }

    fn bound_has_null_annotations(&self, t: &NType) -> bool {
        let (Some(n), NKind::Var(v)) = (self.nulls, &t.kind) else {
            return false;
        };
        let (class_bound, interfaces) = n.var_bounds(*v);
        class_bound
            .or_else(|| interfaces.into_iter().next())
            .is_some_and(|b| b.has_null_annotations())
    }

    fn mismatch_is_null(&mut self, e: &SyntaxNode, required: &NType) {
        let range = expr_range(e);
        if self.type_use()
            && matches!(required.kind, NKind::Wildcard(..))
            && !required.has_null_annotations()
        {
            let name = self.source_name(required);
            self.report(em::NULLITY_NULL_TO_FREE_TYPE_VARIABLE, &[&name], range);
            return;
        }
        if self.type_use()
            && is_free_var(required)
            && !required.has_null_annotations()
            && !self.bound_has_null_annotations(required)
        {
            let name = self.var_name(required);
            self.report(em::NULLITY_NULL_TO_FREE_TYPE_VARIABLE, &[&name], range);
            return;
        }
        let arg = if self.type_use() {
            self.render(required)
        } else {
            self.short_annotated(required)
        };
        self.report(em::NULLITY_IS_NULL, &[&arg], range);
    }

    fn report_type_mismatch(
        &mut self,
        e: &SyntaxNode,
        provided: &NType,
        required: &NType,
        m: &Matching,
    ) {
        let Some(n) = self.nulls else {
            return;
        };
        if provided == required {
            return;
        }
        if matches!(provided.kind, NKind::Null) || m.null_status == NULL as i32 {
            self.mismatch_is_null(e, required);
            return;
        }
        let range = expr_range(e);
        if required.tag & NONNULL != 0
            && m.is_potentially_null_mismatch()
            && provided.tag & NULLABLE == 0
        {
            if self.is_free(provided) && !provided.has_null_annotations() {
                let p = if matches!(provided.kind, NKind::Var(_)) {
                    self.var_name(provided)
                } else {
                    self.render(provided)
                };
                let nn = n.nonnull_name.clone();
                let nl = n.nullable_name.clone();
                self.report(
                    em::NULLITY_PROVIDED_FREE_TYPE_VARIABLE,
                    &[&nn, &p, &nl],
                    range,
                );
                return;
            }
            let r = self.short_annotated(required);
            let nl = n.nullable_name.clone();
            self.report(em::NULLITY_POTENTIALLY_NULL, &[&r, &nl], range);
            return;
        }
        if required.tag & NONNULL != 0 {
            let s = strip(e);
            let variable = self
                .local_of(&s)
                .and_then(|l| self.decl_type(&l).cloned())
                .or_else(|| self.null_field(&s).map(|f| f.ty.clone()));
            if let Some(v) = variable
                && matches!(v.kind, NKind::Var(_))
                && self.is_free(&v)
                && !v.has_null_annotations()
            {
                let p = self.var_name(&v);
                let nn = n.nonnull_name.clone();
                let nl = n.nullable_name.clone();
                self.report(
                    em::NULLITY_PROVIDED_FREE_TYPE_VARIABLE,
                    &[&nn, &p, &nl],
                    range,
                );
                return;
            }
        }
        if let Some(hint) = &m.super_hint
            && matches!(&required.kind, NKind::Class { args, .. } if !args.is_empty())
        {
            let key = if m.is_annotated_to_unannotated() {
                em::NULLITY_TO_UNANNOTATED_SUPER
            } else if m.is_unchecked() {
                em::NULLITY_UNCHECKED_SUPER
            } else {
                em::NULLITY_TYPE_MISMATCH_SUPER
            };
            let r = self.render(required);
            let p = self.render(provided);
            let h = self.render(hint);
            self.report(key, &[&r, &p, &h], range);
            return;
        }
        let key = if m.is_annotated_to_unannotated() {
            em::NULLITY_TO_UNANNOTATED
        } else if m.is_unchecked() {
            em::NULLITY_UNCHECKED
        } else if is_free_var(required) && !required.has_null_annotations() {
            em::NULLITY_AGAINST_FREE_TYPE_VARIABLE
        } else {
            em::NULLITY_TYPE_MISMATCH
        };
        let r = if key == em::NULLITY_AGAINST_FREE_TYPE_VARIABLE {
            self.var_name(required)
        } else {
            self.render(required)
        };
        let p = self.render(provided);
        self.report(key, &[&r, &p], range);
    }

    fn report_decl_mismatch(
        &mut self,
        e: &SyntaxNode,
        provided: &NType,
        required: &NType,
        status: u32,
    ) {
        let Some(n) = self.nulls else {
            return;
        };
        if status & NULL != 0 {
            self.mismatch_is_null(e, required);
            return;
        }
        let range = expr_range(e);
        let s = strip(e);
        let nl = n.nullable_name.clone();
        let specd_nullable = |this: &Self| -> bool {
            if s.kind() == METHOD_CALL {
                return false;
            }
            if let Some(l) = this.local_of(&s) {
                return this.specd_tag(&l) & NULLABLE != 0;
            }
            this.null_field(&s)
                .is_some_and(|f| (f.decl_tag | f.ty.tag) & NULLABLE != 0)
        };
        if s.kind() == METHOD_CALL
            && self
                .null_call(&s)
                .is_some_and(|c| c.decl_tag & NULLABLE != 0)
        {
            self.specd_nullable(e, provided, required);
            return;
        }
        if status & POTENTIALLY_NULL != 0 {
            if specd_nullable(self) {
                self.specd_nullable(e, provided, required);
                return;
            }
            let r = self.short_annotated(required);
            self.report(em::NULLITY_POTENTIALLY_NULL, &[&r, &nl], range);
            return;
        }
        if self.type_use() {
            let m = Matching {
                severity: nulls::Severity::Unchecked,
                at_detail: false,
                null_status: UNKNOWN as i32,
                super_hint: None,
                warn: false,
            };
            self.report_type_mismatch(e, provided, required, &m);
        } else {
            let p = n.render_plain(provided, true);
            let r = self.short_annotated(required);
            self.report(em::NULLITY_IS_UNKNOWN, &[&p, &r], range);
        }
    }

    fn specd_nullable(&mut self, e: &SyntaxNode, provided: &NType, required: &NType) {
        let Some(n) = self.nulls else {
            return;
        };
        let range = expr_range(e);
        let r = self.short_annotated(required);
        if provided.has_null_annotations() && self.type_use() {
            let p = self.render(provided);
            self.report(em::NULLITY_TYPE_MISMATCH, &[&r, &p], range);
            return;
        }
        let nl = n.nullable_name.clone();
        self.report(em::NULLITY_SPECD_NULLABLE, &[&r, &nl], range);
    }

    pub(super) fn annotated_non_null_comparison(
        &mut self,
        e: &SyntaxNode,
        check_for_null: bool,
    ) -> Option<bool> {
        let n = self.nulls?;
        self.nf()?;
        let location = strip(e);
        let t = self.provided_type(&location);
        if t.tag & MASK == NONNULL && n.type_use {
            if self.opts.null {
                let r = self.render(&t);
                let range = if matches!(location.kind(), FIELD_ACCESS | NAME_EXPR) {
                    location
                        .children_with_tokens()
                        .filter_map(|t| t.into_token())
                        .filter(|t| t.kind() == IDENT)
                        .last()
                        .map(|t| t.text_range())
                        .unwrap_or_else(|| trimmed_range(e))
                } else {
                    trimmed_range(e)
                };
                self.report(em::REDUNDANT_CHECK_AGAINST_NON_NULL_TYPE, &[&r], range);
            }
            return Some(true);
        }
        let mut x = location.clone();
        loop {
            match x.kind() {
                ASSIGN_EXPR => return Some(false),
                CAST_EXPR => match super::walk::cast_operand(&x) {
                    Some(i) => x = strip(&i),
                    None => break,
                },
                _ => break,
            }
        }
        match x.kind() {
            METHOD_CALL => {
                let call = self.null_call(&x)?;
                if self.opts.null {
                    let key = if check_for_null {
                        em::NON_NULL_MESSAGE_SEND_COMPARISON
                    } else {
                        em::REDUNDANT_CHECK_ON_NON_NULL_MESSAGE_SEND
                    };
                    let readable = call.readable.clone();
                    self.report(key, &[&readable], trimmed_range(e));
                }
                Some(true)
            }
            NAME_EXPR | FIELD_ACCESS if self.local_of(&x).is_none() => {
                let f = self.null_field(&x)?;
                if (f.decl_tag | f.ty.tag) & NONNULL == 0 {
                    return None;
                }
                if self.opts.null {
                    let key = if check_for_null {
                        em::SPECD_NON_NULL_FIELD_COMPARISON
                    } else {
                        em::REDUNDANT_CHECK_ON_SPECD_NON_NULL_FIELD
                    };
                    let range = if x.kind() == NAME_EXPR {
                        trimmed_range(e)
                    } else {
                        x.children_with_tokens()
                            .filter_map(|t| t.into_token())
                            .filter(|t| t.kind() == IDENT)
                            .last()
                            .map(|t| t.text_range())
                            .unwrap_or_else(|| trimmed_range(e))
                    };
                    let name = f.name.clone();
                    let nn = n.nonnull_name.clone();
                    self.report(key, &[&name, &nn], range);
                }
                Some(true)
            }
            _ => None,
        }
    }
}

fn name_text(n: &SyntaxNode) -> Option<String> {
    n.children_with_tokens()
        .filter_map(|t| t.into_token())
        .filter(|t| t.kind() == IDENT)
        .last()
        .map(|t| t.text().to_string())
}

fn this_field_tokens(n: &SyntaxNode) -> Option<Vec<String>> {
    if n.kind() != FIELD_ACCESS {
        return None;
    }
    let recv = n.children().find(|c| ast::Expr::can_cast(c.kind()))?;
    let mut tokens = match recv.kind() {
        THIS_EXPR if super::walk::trimmed(&recv) == "this" => Vec::new(),
        FIELD_ACCESS => this_field_tokens(&recv)?,
        _ => return None,
    };
    tokens.push(name_text(n)?);
    Some(tokens)
}

fn conditional_branches(c: &SyntaxNode) -> Option<(SyntaxNode, SyntaxNode)> {
    let mut it = c.children().filter(|n| ast::Expr::can_cast(n.kind()));
    let _cond = it.next()?;
    let t = it.next()?;
    let f = it.next()?;
    Some((t, f))
}
