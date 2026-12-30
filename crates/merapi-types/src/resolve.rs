use std::borrow::Cow;
use std::cell::OnceCell;
use std::rc::Rc;
use std::sync::Arc;

use merapi_model::{
    ClassId, ClassSource, Flags, InferVar, MethodId, PrimitiveType, Type, TypeVarId, TypeVarOwner,
    Wildcard,
};
use merapi_span::Symbol;

use crate::infer::{BoundKind, InferenceContext, InferenceError, VarKind};
use crate::methods::{MemberSubst, MethodType};
use crate::types::{Types, exact_slice_eq};
use crate::warn::Warner;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Phase {
    Basic,
    Box,
    Varargs,
}

impl Phase {
    pub const ALL: [Phase; 3] = [Phase::Basic, Phase::Box, Phase::Varargs];

    pub fn boxing(self) -> bool {
        self != Phase::Basic
    }

    pub fn varargs(self) -> bool {
        self == Phase::Varargs
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeferredMode {
    Speculative,
    Partial,
    Check,
    CheckEager,
    Recovery,
}

impl DeferredMode {
    fn nested(self) -> DeferredMode {
        match self {
            DeferredMode::CheckEager => DeferredMode::Speculative,
            DeferredMode::Partial => DeferredMode::Check,
            other => other,
        }
    }
}

thread_local! {
    static POSTPONED_NESTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn parameterized(args: &[ArgType<'_>]) -> Vec<(usize, Type)> {
    args.iter()
        .enumerate()
        .filter_map(|(i, a)| match a {
            ArgType::Standalone(t @ (Type::Class(_) | Type::Array(_))) if has_type_args(t) => {
                Some((i, t.clone()))
            }
            _ => None,
        })
        .collect()
}

fn has_type_args(t: &Type) -> bool {
    match t {
        Type::Class(c) => !c.args.is_empty(),
        Type::Array(e) => has_type_args(e),
        _ => false,
    }
}

fn complete_nested(
    types: &Types,
    ic: &InferenceContext,
    nodes: Vec<DeferredNode<'_>>,
    mode: DeferredMode,
    warn: &mut Warner,
) -> Result<(), MethodCheckError> {
    if mode == DeferredMode::CheckEager && !nodes.is_empty() {
        POSTPONED_NESTED.with(|c| c.set(c.get() + 1));
    }
    types.complete_deferred(ic, nodes, mode.nested(), warn)
}

#[derive(Clone, Debug, Default)]
pub struct Stuck {
    pub vars: Vec<InferVar>,
    pub deps: Vec<InferVar>,
    pub overload: bool,
}

#[derive(Clone, Debug)]
pub struct BadBranch {
    pub class: ClassId,
    pub pos: u32,
    pub question: bool,
    pub branch: usize,
    pub first_ty: Option<Type>,
    pub first_boolnum: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WildCall {
    Cant,
    Apply,
    Suppress,
}

#[derive(Clone, Debug)]
pub struct WildPrime {
    pub spans: Vec<u32>,
    pub call: WildCall,
}

pub trait DeferredArg<'d> {
    fn settled(&self) -> Option<ArgType<'d>> {
        None
    }

    fn stuck(&self, cx: &ArgCheck<'_, '_>, formal: &Type) -> Stuck;

    fn check_structural(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
    ) -> Result<(), MethodCheckDetail>;

    fn check(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
        pending: &mut PendingNodes<'d>,
    ) -> Result<(), MethodCheckDetail>;

    fn check_thrown(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
        pending: &mut PendingNodes<'d>,
    ) -> Result<Vec<Type>, MethodCheckDetail> {
        self.check(cx, formal, pending).map(|()| Vec::new())
    }

    fn check_thrown_at(
        &self,
        cx: &mut ArgCheck<'_, '_>,
        formal: &Type,
        pending: &mut PendingNodes<'d>,
    ) -> Result<Vec<(u32, Vec<Type>)>, MethodCheckDetail> {
        self.check_thrown(cx, formal, pending)
            .map(|thrown| vec![(u32::MAX, thrown)])
    }

    fn is_conditional(&self) -> bool {
        false
    }

    fn ecj_raw_branch(&self, _types: &crate::Types<'_>, _formal: &Type) -> bool {
        false
    }

    fn ecj_raw_call(&self, _types: &crate::Types<'_>, _formal: &Type) -> bool {
        false
    }

    fn explicit_params(&self) -> Option<&[Type]> {
        None
    }

    fn more_specific(&self, _cx: &SpecificCx<'_, '_>, _s: &Type, _t: &Type) -> Option<bool> {
        None
    }

    fn first_branch_compatible(&self, _cx: &ArgCheck<'_, '_>, _formal: &Type) -> Option<bool> {
        Some(false)
    }

    fn bad_branch(&self) -> Option<BadBranch> {
        None
    }

    fn wildcard_prime(&self, _cx: &ArgCheck<'_, '_>, _formal: &Type) -> Option<WildPrime> {
        None
    }

    fn is_method_ref(&self) -> bool {
        false
    }

    fn ecj_argument_error(&self) -> bool {
        false
    }

    fn ecj_failed_result(&self) -> bool {
        false
    }

    fn ecj_resolved_type(&self, _types: &crate::Types<'_>) -> Option<Type> {
        None
    }

    fn display(&self) -> String;
}

pub struct SpecificCx<'a, 't> {
    pub types: &'a Types<'t>,
    ics: crate::relations::Ics<'a>,
    lone_var: bool,
}

impl SpecificCx<'_, '_> {
    pub fn is_same_type(&self, t: &Type, s: &Type) -> bool {
        self.types.is_same_type_in(t, s, self.ics)
    }

    pub fn is_subtype(&self, t: &Type, s: &Type) -> bool {
        self.types.is_subtype_in(t, s, false, self.ics)
    }

    pub fn free(&self, t: &Type) -> bool {
        self.ics.iter().any(|ic| ic.free(t))
    }

    pub fn unbounded_var(&self, t: &Type) -> bool {
        match t {
            Type::Infer(v) if self.lone_var => self.ics.iter().filter(|ic| ic.owns(*v)).all(|ic| {
                ic.upper_bounds(*v)
                    .iter()
                    .all(|b| b.class_id() == Some(self.types.syms.object))
            }),
            _ => false,
        }
    }

    pub fn compatible_by_subtyping(&self, found: &Type, req: &Type) -> bool {
        self.types.is_subtype_in(found, req, false, self.ics)
    }

    pub fn unrelated_functional_interfaces(&self, t: &Type, s: &Type) -> bool {
        let functional = |x: &Type| match x {
            Type::Class(c) => self.types.is_functional_interface(c.class),
            Type::Intersection(_) => self.types.find_descriptor_type(x).is_ok(),
            _ => false,
        };
        functional(t) && functional(s) && self.unrelated_interfaces(t, s)
    }

    fn unrelated_interfaces(&self, t: &Type, s: &Type) -> bool {
        if let Type::Intersection(_) = t {
            return self
                .types
                .interfaces(t)
                .iter()
                .all(|ti| self.unrelated_interfaces(ti, s));
        }
        if let Type::Intersection(_) = s {
            return self
                .types
                .interfaces(s)
                .iter()
                .all(|si| self.unrelated_interfaces(t, si));
        }
        match (t.class_id(), s.class_id()) {
            (Some(tc), Some(sc)) => {
                self.types.as_super(t, sc).is_none() && self.types.as_super(s, tc).is_none()
            }
            _ => false,
        }
    }

    pub fn functional_interface_most_specific(
        &self,
        t: &Type,
        s: &Type,
        returns: &dyn Fn(&Type, &Type) -> bool,
    ) -> bool {
        let types = self.types;
        let captured = types.capture_opt(t);
        let captured_ref = captured.as_ref().unwrap_or(t);
        let (Ok(t_desc), Ok(t_desc_nc), Ok(s_desc)) = (
            types.find_descriptor_type(captured_ref),
            types.find_descriptor_type(t),
            types.find_descriptor_type(s),
        ) else {
            return false;
        };
        let t_tvars = t_desc.tvar_types();
        let t_tvars_nc = t_desc_nc.tvar_types();
        let s_tvars = s_desc.tvar_types();
        if !t_tvars.is_empty() && !types.has_same_bounds(&t_desc, &t_desc_nc) {
            return false;
        }
        if t_tvars.len() != s_tvars.len() {
            return false;
        }
        for i in 0..t_tvars.len() {
            let t_bound = types.tvar_upper_in(&t_desc, i);
            let s_bound = types.subst(&types.tvar_upper_in(&s_desc, i), &s_tvars, &t_tvars);
            if crate::types::contains_any(&t_bound, &t_tvars) && self.free(&s_bound) {
                return false;
            }
            if !self.is_same_type(&t_bound, &s_bound) {
                return false;
            }
        }
        if t_desc.params.len() != s_desc.params.len()
            || t_desc_nc.params.len() != s_desc.params.len()
        {
            return false;
        }
        for i in 0..t_desc.params.len() {
            let t_param = &t_desc.params[i];
            let t_param_nc = types.subst(&t_desc_nc.params[i], &t_tvars_nc, &t_tvars);
            let s_param = types.subst(&s_desc.params[i], &s_tvars, &t_tvars);
            if crate::types::contains_any(t_param, &t_tvars) && self.free(&s_param) {
                return false;
            }
            if !self.types.is_subtype_in(&s_param, t_param, true, self.ics) {
                return false;
            }
            if !self.is_same_type(&t_param_nc, &s_param) {
                return false;
            }
        }
        let t_ret = t_desc.ret.clone();
        let s_ret = types.subst(&s_desc.ret, &s_tvars, &t_tvars);
        if crate::types::contains_any(&t_ret, &t_tvars) && self.free(&s_ret) {
            return false;
        }
        returns(&t_ret, &s_ret)
    }
}

#[derive(Default)]
pub struct PendingNodes<'d>(Vec<DeferredNode<'d>>);

#[derive(Clone)]
struct DeferredNode<'d> {
    arg: Rc<dyn DeferredArg<'d> + 'd>,
    formal: Type,
    varargs: bool,
    strict: bool,
    phase: Phase,
    stuck: Vec<InferVar>,
    overload: bool,
    deps: Vec<InferVar>,
    call: Option<Rc<PartialCall<'d>>>,
}

pub struct ArgCheck<'a, 'm> {
    pub types: &'a Types<'m>,
    ics: &'a [&'a InferenceContext],
    pub strict: bool,
    pub phase: Phase,
    pub warn: &'a mut Warner,
    pub mode: DeferredMode,
}

impl<'a, 'm> ArgCheck<'a, 'm> {
    pub fn recovery(types: &'a Types<'m>, warn: &'a mut Warner) -> ArgCheck<'a, 'm> {
        ArgCheck {
            types,
            ics: &[],
            strict: false,
            phase: Phase::Box,
            warn,
            mode: DeferredMode::Recovery,
        }
    }
}

impl ArgCheck<'_, '_> {
    pub fn is_inference_var(&self, t: &Type) -> bool {
        matches!(t, Type::Infer(v) if self.ics.iter().any(|ic| ic.owns(*v) && ic.instantiation(*v).is_none()))
    }

    pub fn assignable(&mut self, found: &Type, req: &Type, constant: Option<i64>) -> bool {
        self.types
            .is_assignable_in(found, req, constant, self.warn, self.ics)
    }

    pub fn assignable_with(&self, found: &Type, req: &Type, warn: &mut Warner) -> bool {
        self.types
            .is_assignable_in(found, req, None, warn, self.ics)
    }

    pub fn check_nested<'d>(
        &mut self,
        arg: &ArgType<'d>,
        req: &Type,
        pending: &mut PendingNodes<'d>,
    ) -> Result<(), MethodCheckDetail> {
        match arg {
            ArgType::Standalone(found) => {
                let ok = if self.strict {
                    self.compatible(found, req)
                } else {
                    self.assignable(found, req, None)
                };
                if ok {
                    Ok(())
                } else if !self.types.ecj && is_numeric(found) && is_numeric(req) {
                    Err(MethodCheckDetail::PossibleLossOfPrecision {
                        found: found.clone(),
                        req: req.clone(),
                    })
                } else {
                    Err(MethodCheckDetail::InconvertibleTypes {
                        found: self.origin(found),
                        req: self.origin(req),
                    })
                }
            }
            ArgType::Call(partial) => self
                .check_nested_call(partial, req, self.strict, pending)
                .map(|_| ()),
            ArgType::Deferred(d) => {
                let formal = self.as_inst_type(req);
                let mut cx = ArgCheck {
                    types: self.types,
                    ics: self.ics,
                    strict: self.strict,
                    phase: self.phase,
                    warn: self.warn,
                    mode: self.mode,
                };
                if self.mode == DeferredMode::Speculative && d.stuck(&cx, &formal).overload {
                    d.check_structural(&mut cx, &formal)
                } else {
                    d.check(&mut cx, &formal, pending)
                }
            }
        }
    }

    pub fn check_nested_thrown_at<'d>(
        &mut self,
        arg: &ArgType<'d>,
        req: &Type,
        at: u32,
        pending: &mut PendingNodes<'d>,
    ) -> Result<Vec<(u32, Vec<Type>)>, MethodCheckDetail> {
        match arg {
            ArgType::Call(partial) => Ok(vec![(
                at,
                self.check_nested_call_thrown(partial, req, pending)?,
            )]),
            ArgType::Deferred(d) => {
                let formal = self.as_inst_type(req);
                let mut cx = ArgCheck {
                    types: self.types,
                    ics: self.ics,
                    strict: false,
                    phase: self.phase,
                    warn: self.warn,
                    mode: self.mode,
                };
                if self.mode == DeferredMode::Speculative && d.stuck(&cx, &formal).overload {
                    d.check_structural(&mut cx, &formal).map(|()| Vec::new())
                } else {
                    d.check_thrown_at(&mut cx, &formal, pending)
                }
            }
            ArgType::Standalone(_) => self.check_nested(arg, req, pending).map(|()| Vec::new()),
        }
    }

    pub fn check_nested_thrown<'d>(
        &mut self,
        arg: &ArgType<'d>,
        req: &Type,
        pending: &mut PendingNodes<'d>,
    ) -> Result<Vec<Type>, MethodCheckDetail> {
        match arg {
            ArgType::Call(partial) => self.check_nested_call_thrown(partial, req, pending),
            ArgType::Deferred(d) => {
                let formal = self.as_inst_type(req);
                let mut cx = ArgCheck {
                    types: self.types,
                    ics: self.ics,
                    strict: false,
                    phase: self.phase,
                    warn: self.warn,
                    mode: self.mode,
                };
                if self.mode == DeferredMode::Speculative && d.stuck(&cx, &formal).overload {
                    d.check_structural(&mut cx, &formal).map(|()| Vec::new())
                } else {
                    d.check_thrown(&mut cx, &formal, pending)
                }
            }
            ArgType::Standalone(_) => self.check_nested(arg, req, pending).map(|()| Vec::new()),
        }
    }

    pub fn check_return_thrown_at<'d>(
        &mut self,
        arg: &ArgType<'d>,
        req: &Type,
        at: u32,
        pending: &mut PendingNodes<'d>,
    ) -> Result<Vec<(u32, Vec<Type>)>, MethodCheckDetail> {
        let ArgType::Call(partial) = arg else {
            return self.check_nested_thrown_at(arg, req, at, pending);
        };
        let record = self.types.check_poly_call(
            partial,
            req,
            false,
            self.ics,
            Some(&mut pending.0),
            self.mode,
            self.warn,
        )?;
        Ok(vec![(at, self.call_thrown(partial, record)?)])
    }

    pub fn collects_branches(&mut self, branches: &[ArgType<'_>], formal: &Type) -> bool {
        let waits = |a: &ArgType<'_>| matches!(a, ArgType::Call(p) if !p.nodes.is_empty());
        let waiting = self.types.ecj
            && self.mode == DeferredMode::Check
            && branches.iter().any(waits)
            && crate::types::mentions(formal, &mut |t| matches!(t, Type::Infer(_)));
        self.warn.waiting |= waiting;
        waiting && self.warn.collects
    }

    pub fn complete_pending(&mut self, pending: PendingNodes<'_>) -> Result<(), MethodCheckDetail> {
        match self.ics.first() {
            Some(o) if !pending.0.is_empty() => {
                complete_nested(self.types, o, pending.0, self.mode, self.warn)
                    .map_err(|e| e.into_detail(self.types))
            }
            _ => Ok(()),
        }
    }

    pub fn check_nested_call_thrown<'d>(
        &mut self,
        partial: &Rc<PartialCall<'d>>,
        req: &Type,
        pending: &mut PendingNodes<'d>,
    ) -> Result<Vec<Type>, MethodCheckDetail> {
        let record = self.check_nested_call(partial, req, false, pending)?;
        self.call_thrown(partial, record)
    }

    fn check_nested_call<'d>(
        &mut self,
        partial: &Rc<PartialCall<'d>>,
        req: &Type,
        strict: bool,
        pending: &mut PendingNodes<'d>,
    ) -> Result<PolyRecord<'d>, MethodCheckDetail> {
        let nodes = self.hands_over_stuck().then_some(&mut pending.0);
        self.types
            .check_poly_call(partial, req, strict, self.ics, nodes, self.mode, self.warn)
    }

    pub fn hands_over_stuck(&self) -> bool {
        match self.mode {
            DeferredMode::Partial => true,
            DeferredMode::Check => !self.types.ecj,
            _ => false,
        }
    }

    fn record_thrown(&self, record: PolyRecord<'_>) -> Vec<Type> {
        match record {
            PolyRecord::Propagated { partial, .. } => partial.thrown_types(self.types),
            PolyRecord::Solved(i) => {
                let mut out = Vec::new();
                collect_instantiated_thrown(&i, &mut out);
                out
            }
        }
    }

    fn call_thrown(
        &mut self,
        partial: &Rc<PartialCall<'_>>,
        record: PolyRecord<'_>,
    ) -> Result<Vec<Type>, MethodCheckDetail> {
        let thrown = self.record_thrown(record);
        if !self.types.ecj || !thrown.iter().any(|t| matches!(t, Type::Infer(_))) {
            return Ok(thrown);
        }
        let saved = std::mem::take(self.warn);
        let solved = self.check_statement_call(partial);
        *self.warn = saved;
        Ok(solved.unwrap_or(thrown))
    }

    pub fn check_statement_call(
        &mut self,
        partial: &Rc<PartialCall<'_>>,
    ) -> Result<Vec<Type>, MethodCheckDetail> {
        let nested = partial.ic.duplicate();
        complete_nested(
            self.types,
            &nested,
            partial.nodes.clone(),
            self.mode,
            self.warn,
        )
        .map_err(|e| e.into_detail(self.types))?;
        let mut w = Warner::new();
        nested
            .solve(self.types, &mut w)
            .map_err(MethodCheckDetail::Inference)?;
        let thrown = partial.thrown_types(self.types);
        Ok(nested.as_inst_types(self.types, &thrown))
    }

    pub fn record_resolved(&self, resolved: &[(u32, Instantiated)]) {
        if let Some(ic) = self.ics.first() {
            for (key, inst) in resolved {
                ic.record_nested(*key, Arc::new(NestedPoly::Solved(inst.clone())));
            }
        }
    }

    pub fn origin(&self, t: &Type) -> Type {
        let mut t = t.clone();
        for ic in self.ics {
            t = ic.as_origin_type(self.types, &t);
        }
        t
    }

    pub fn display_list(&self, ts: &[Type]) -> String {
        let shown: Vec<Type> = ts.iter().map(|t| self.origin(t)).collect();
        self.types.display_list(&shown)
    }

    pub fn free_in(&self, t: &Type) -> bool {
        self.ics.iter().any(|ic| ic.free(t))
    }

    pub fn compatible(&mut self, found: &Type, req: &Type) -> bool {
        compatible_in(self.types, self.ics, self.strict, found, req, self.warn)
    }

    pub fn compatible_with(&self, found: &Type, req: &Type, warn: &mut Warner) -> bool {
        compatible_in(self.types, self.ics, self.strict, found, req, warn)
    }

    pub fn is_free(&self, t: &Type) -> bool {
        self.ics.iter().any(|ic| ic.free(t))
    }

    pub fn is_free_any(&self, ts: &[Type]) -> bool {
        ts.iter().any(|t| self.is_free(t))
    }

    pub fn inference_context(&self) -> Option<&InferenceContext> {
        self.ics.first().copied()
    }

    pub fn is_subtype(&mut self, t: &Type, s: &Type) -> bool {
        self.types.is_subtype_in(t, s, true, self.ics)
    }

    pub fn is_subtype_unchecked(&mut self, t: &Type, s: &Type) -> bool {
        let mut w = Warner::new();
        self.types.is_subtype_unchecked_in(t, s, &mut w, self.ics)
    }

    pub fn is_same_type(&mut self, t: &Type, s: &Type) -> bool {
        self.types.is_same_type_in(t, s, self.ics)
    }

    pub fn check_ex_constraints(&mut self, thrown: &[Type], at_func: &[Type]) -> bool {
        let (non_proper, proper): (Vec<Type>, Vec<Type>) =
            at_func.iter().cloned().partition(|e| self.is_free(e));
        let uncaught: Vec<Type> = thrown
            .iter()
            .filter(|e| match e {
                Type::Infer(v) => self.ics.iter().any(|ic| ic.owns(*v)),
                _ => !self.free_in(e) && self.types.is_checked(e),
            })
            .filter(|e| !proper.iter().any(|p| self.types.is_subtype(e, p)))
            .cloned()
            .collect();
        if non_proper.is_empty() && !uncaught.is_empty() {
            return false;
        }
        let non_proper: Vec<Type> = non_proper.iter().map(|e| self.as_inst_type(e)).collect();
        for x in &uncaught {
            for e in &non_proper {
                self.is_subtype(x, e);
            }
        }
        for e in &non_proper {
            if let Type::Infer(v) = e
                && let Some(ic) = self.ics.iter().find(|ic| ic.owns(*v))
            {
                ic.set_throws(*v);
            }
        }
        true
    }

    pub fn as_inst_type(&self, t: &Type) -> Type {
        match self.ics.first() {
            Some(ic) => ic.as_inst_type(self.types, t),
            None => t.clone(),
        }
    }

    pub fn free_vars(&self, t: &Type) -> Vec<InferVar> {
        let Some(ic) = self.ics.first() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        crate::types::mentions(t, &mut |x| {
            if let Type::Infer(v) = x
                && ic.owns(*v)
                && ic.instantiation(*v).is_none()
                && !out.contains(v)
            {
                out.push(*v);
            }
            false
        });
        out
    }

    pub fn solve_vars(&mut self, t: &Type) -> Result<Type, MethodCheckDetail> {
        let vars = self.free_vars(t);
        if let (Some(ic), false) = (self.ics.first(), vars.is_empty()) {
            ic.solve_vars(self.types, &vars, self.warn)
                .map_err(MethodCheckDetail::Inference)?;
        }
        Ok(self.as_inst_type(t))
    }

    pub fn display(&self, t: &Type) -> String {
        let mut t = t.clone();
        for ic in self.ics {
            t = ic.as_origin_type(self.types, &t);
        }
        self.types.display(&t)
    }
}

#[derive(Clone)]
pub enum ArgType<'d> {
    Standalone(Type),
    Call(Rc<PartialCall<'d>>),
    Deferred(Rc<dyn DeferredArg<'d> + 'd>),
}

impl<'d> ArgType<'d> {
    pub fn standalone(t: Type) -> ArgType<'d> {
        ArgType::Standalone(t)
    }

    pub fn display(&self, types: &Types) -> String {
        match self {
            ArgType::Standalone(t) => types.display(t),
            ArgType::Call(p) => types.display(&p.ic.as_origin_type(types, &p.mt.ret)),
            ArgType::Deferred(d) => d.display(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MethodCheckDetail {
    InconvertibleTypes {
        found: Type,
        req: Type,
    },
    PossibleLossOfPrecision {
        found: Type,
        req: Type,
    },
    Inference(InferenceError),
    Other(String),
    Functional {
        pos: u32,
        message: String,
        nested: Option<Box<MethodCheckDetail>>,
        symbols: bool,
        types: Vec<Type>,
        undetermined: bool,
    },
}

impl MethodCheckDetail {
    pub fn functional(pos: u32, message: impl Into<String>) -> MethodCheckDetail {
        MethodCheckDetail::Functional {
            pos,
            message: message.into(),
            nested: None,
            symbols: false,
            types: Vec::new(),
            undetermined: false,
        }
    }

    pub fn not_functional(pos: u32, message: String) -> MethodCheckDetail {
        MethodCheckDetail::Functional {
            pos,
            message,
            nested: None,
            symbols: true,
            types: Vec::new(),
            undetermined: false,
        }
    }

    pub fn about_type(
        pos: u32,
        message: impl Into<String>,
        ty: Type,
        undetermined: bool,
    ) -> MethodCheckDetail {
        MethodCheckDetail::Functional {
            pos,
            message: message.into(),
            nested: None,
            symbols: false,
            types: vec![ty],
            undetermined,
        }
    }

    pub fn functional_with(
        pos: u32,
        message: impl Into<String>,
        nested: MethodCheckDetail,
    ) -> MethodCheckDetail {
        MethodCheckDetail::Functional {
            pos,
            message: message.into(),
            nested: Some(Box::new(nested)),
            symbols: false,
            types: Vec::new(),
            undetermined: false,
        }
    }

    pub fn direct_types(&self) -> Vec<&Type> {
        match self {
            MethodCheckDetail::InconvertibleTypes { found, req }
            | MethodCheckDetail::PossibleLossOfPrecision { found, req } => vec![found, req],
            MethodCheckDetail::Inference(e) => match e {
                InferenceError::IncompatibleEqBounds { var, .. }
                | InferenceError::IncompatibleUpperBounds { var, .. }
                | InferenceError::IncompatibleBounds { var, .. }
                | InferenceError::NoUniqueMaximalInstance { var, .. }
                | InferenceError::NoUniqueMinimalInstance { var, .. } => vec![var],
                InferenceError::InferredDoNotConform { inferred, .. } => vec![inferred],
                InferenceError::NoConformingInstance { from, to, .. } => vec![from, to],
                InferenceError::NoProgress => Vec::new(),
            },
            MethodCheckDetail::Functional {
                nested,
                types,
                undetermined,
                ..
            } => {
                let mut out = nested
                    .as_ref()
                    .map(|n| n.direct_types())
                    .unwrap_or_default();
                if !undetermined {
                    out.extend(types);
                }
                out
            }
            MethodCheckDetail::Other(_) => Vec::new(),
        }
    }

    pub fn shown_types(&self) -> Vec<Type> {
        let list =
            |first: Option<&Type>, rest: &[Type]| first.into_iter().chain(rest).cloned().collect();
        match self {
            MethodCheckDetail::InconvertibleTypes { found, req }
            | MethodCheckDetail::PossibleLossOfPrecision { found, req } => {
                vec![found.clone(), req.clone()]
            }
            MethodCheckDetail::Inference(e) => match e {
                InferenceError::IncompatibleEqBounds { var, bounds }
                | InferenceError::IncompatibleUpperBounds { var, bounds }
                | InferenceError::NoUniqueMaximalInstance { var, bounds }
                | InferenceError::NoUniqueMinimalInstance { var, bounds } => {
                    list(Some(var), bounds)
                }
                InferenceError::IncompatibleBounds { var, first, second } => {
                    let mut out: Vec<Type> = list(Some(var), &first.1);
                    out.extend(second.1.iter().cloned());
                    out
                }
                InferenceError::InferredDoNotConform {
                    inferred, bounds, ..
                } => list(Some(inferred), bounds),
                InferenceError::NoConformingInstance { vars, from, to } => {
                    let mut out: Vec<Type> = list(None, vars);
                    out.extend([from.clone(), to.clone()]);
                    out
                }
                InferenceError::NoProgress => Vec::new(),
            },
            MethodCheckDetail::Functional { nested, types, .. } => {
                let mut out = nested.as_ref().map(|n| n.shown_types()).unwrap_or_default();
                out.extend(types.iter().cloned());
                out
            }
            MethodCheckDetail::Other(_) => Vec::new(),
        }
    }

    pub fn position(&self) -> Option<u32> {
        match self {
            MethodCheckDetail::Functional { pos, .. } => Some(*pos),
            _ => None,
        }
    }

    pub fn message(&self, types: &Types) -> String {
        match self {
            MethodCheckDetail::Functional {
                message, nested, ..
            } => match nested {
                Some(n) if message.is_empty() => n.message(types),
                Some(n) => format!("{message}\n      {}", n.message(types)),
                None => message.clone(),
            },
            MethodCheckDetail::InconvertibleTypes { found, req } => format!(
                "{} cannot be converted to {}",
                types.display(found),
                types.display(req)
            ),
            MethodCheckDetail::PossibleLossOfPrecision { found, req } => format!(
                "possible lossy conversion from {} to {}",
                types.display(found),
                types.display(req)
            ),
            MethodCheckDetail::Inference(e) => e.message(types),
            MethodCheckDetail::Other(s) => s.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MethodCheckError {
    ArityMismatch {
        infer_vars: Option<Vec<Type>>,
    },
    ArgMismatch {
        infer_vars: Option<Vec<Type>>,
        detail: MethodCheckDetail,
        arg: Option<usize>,
    },
    VarargsMismatch {
        infer_vars: Option<Vec<Type>>,
        detail: MethodCheckDetail,
    },
    WrongNumberTypeArgs {
        required: usize,
    },
    ExplicitParamDoNotConform {
        arg: Type,
        bounds: Vec<Type>,
    },
    Inference(InferenceError),
}

impl MethodCheckError {
    fn into_detail(self, types: &Types) -> MethodCheckDetail {
        match self {
            MethodCheckError::ArgMismatch { detail, .. }
            | MethodCheckError::VarargsMismatch { detail, .. } => detail,
            MethodCheckError::Inference(i) => MethodCheckDetail::Inference(i),
            other => MethodCheckDetail::Other(other.message(types)),
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            MethodCheckError::ArityMismatch { infer_vars: None } => {
                "compiler.misc.arg.length.mismatch"
            }
            MethodCheckError::ArityMismatch { .. } => "compiler.misc.infer.arg.length.mismatch",
            MethodCheckError::ArgMismatch {
                infer_vars: None, ..
            } => "compiler.misc.no.conforming.assignment.exists",
            MethodCheckError::ArgMismatch { .. } => {
                "compiler.misc.infer.no.conforming.assignment.exists"
            }
            MethodCheckError::VarargsMismatch {
                infer_vars: None, ..
            } => "compiler.misc.varargs.argument.mismatch",
            MethodCheckError::VarargsMismatch { .. } => {
                "compiler.misc.infer.varargs.argument.mismatch"
            }
            MethodCheckError::WrongNumberTypeArgs { .. } => "compiler.misc.wrong.number.type.args",
            MethodCheckError::ExplicitParamDoNotConform { .. } => {
                "compiler.misc.explicit.param.do.not.conform.to.bounds"
            }
            MethodCheckError::Inference(e) => e.key(),
        }
    }

    pub fn message(&self, types: &Types) -> String {
        let vars = |v: &[Type]| types.display_list(v);
        match self {
            MethodCheckError::ArityMismatch { infer_vars: None } => {
                "actual and formal argument lists differ in length".to_string()
            }
            MethodCheckError::ArityMismatch {
                infer_vars: Some(v),
            } => format!(
                "cannot infer type-variable(s) {}\n    (actual and formal argument lists differ in length)",
                vars(v)
            ),
            MethodCheckError::ArgMismatch {
                infer_vars: None,
                detail,
                ..
            } => format!("argument mismatch; {}", detail.message(types)),
            MethodCheckError::ArgMismatch {
                infer_vars: Some(v),
                detail,
                ..
            } => format!(
                "cannot infer type-variable(s) {}\n    (argument mismatch; {})",
                vars(v),
                detail.message(types)
            ),
            MethodCheckError::VarargsMismatch {
                infer_vars: None,
                detail,
            } => format!("varargs mismatch; {}", detail.message(types)),
            MethodCheckError::VarargsMismatch {
                infer_vars: Some(v),
                detail,
            } => format!(
                "cannot infer type-variable(s) {}\n    (varargs mismatch; {})",
                vars(v),
                detail.message(types)
            ),
            MethodCheckError::WrongNumberTypeArgs { required } => {
                format!("wrong number of type arguments; required {required}")
            }
            MethodCheckError::ExplicitParamDoNotConform { arg, bounds } => format!(
                "explicit type argument {} does not conform to declared bound(s) {}",
                types.display(arg),
                vars(bounds)
            ),
            MethodCheckError::Inference(e) => e.message(types),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Instantiated {
    pub method: Option<MethodId>,
    pub method_type: MethodType,
    pub inferred: MethodType,
    pub type_args: Vec<Type>,
    pub unchecked: bool,
    pub varargs: bool,
    pub poly_args: Vec<Option<PolyInstantiation>>,
    pub nested: Option<Arc<[(u32, Instantiated)]>>,
    pub captured_ret: Option<(Type, Type)>,
    pub phase: Phase,
    pub logged_target: Option<Option<Type>>,
    pub propagated: bool,
    pub unsolved_params: u64,
}

impl Instantiated {
    pub fn nested(&self) -> &[(u32, Instantiated)] {
        self.nested.as_deref().unwrap_or(&[])
    }
}

#[derive(Clone, Debug)]
pub struct PolyInstantiation {
    pub instantiated: Box<Instantiated>,
}

pub enum Instantiation<'d> {
    Done(Box<Instantiated>),
    Partial(Rc<PartialCall<'d>>),
}

#[derive(Clone)]
enum PolyRecord<'d> {
    Propagated {
        partial: Rc<PartialCall<'d>>,
        mt: MethodType,
        nested: Rc<InferenceContext>,
        reduced: bool,
        unsolved_params: u64,
    },
    Solved(Instantiated),
}

#[derive(Clone, Debug)]
pub(crate) enum NestedPoly {
    Propagated {
        method: Option<MethodId>,
        mt: MethodType,
        ivars: Vec<InferVar>,
        varargs: bool,
        phase: Phase,
        poly: Vec<Option<NestedPoly>>,
        captured_ret: Option<(Type, Type)>,
        unsolved_params: u64,
    },
    Solved(Instantiated),
}

impl PolyRecord<'_> {
    fn detach(&self) -> NestedPoly {
        match self {
            PolyRecord::Solved(i) => NestedPoly::Solved(i.clone()),
            PolyRecord::Propagated {
                partial,
                mt,
                unsolved_params,
                ..
            } => NestedPoly::Propagated {
                unsolved_params: *unsolved_params,
                method: partial.method,
                mt: mt.clone(),
                ivars: partial.ivars.clone(),
                varargs: partial.varargs,
                phase: partial.phase,
                poly: partial
                    .poly
                    .iter()
                    .map(|r| r.as_ref().map(PolyRecord::detach))
                    .collect(),
                captured_ret: partial.captured_ret.borrow().clone(),
            },
        }
    }
}

pub struct PartialCall<'d> {
    pub method: Option<MethodId>,
    mt: MethodType,
    ivars: Vec<InferVar>,
    ic: InferenceContext,
    unchecked: bool,
    raw_branch: bool,
    raw_argument: bool,
    erased: OnceCell<Rc<PartialCall<'d>>>,
    settled: OnceCell<Rc<PartialCall<'d>>>,
    varargs: bool,
    phase: Phase,
    poly: Vec<Option<PolyRecord<'d>>>,
    nodes: Vec<DeferredNode<'d>>,
    standalone: Vec<(usize, Type)>,
    captured_ret: CaptureCache,
    key: std::cell::Cell<Option<u32>>,
}

type CaptureCache = std::cell::RefCell<Option<(Type, Type)>>;

impl ArgType<'_> {
    pub fn is_raw_for(&self, types: &Types, formal: &Type) -> bool {
        match self {
            ArgType::Standalone(t) => types.is_raw_for(t, formal),
            ArgType::Call(p) => {
                !p.returns_inferred_type() && types.is_raw_for(&p.return_type(types), formal)
            }
            ArgType::Deferred(d) => d.ecj_raw_branch(types, formal),
        }
    }
}

impl PartialCall<'_> {
    pub fn return_type(&self, types: &Types) -> Type {
        self.ic.as_origin_type(types, &self.mt.ret)
    }

    pub fn infers_raw_type(&self, types: &Types, formal: &Type) -> bool {
        let Type::Infer(v) = &self.mt.ret else {
            return false;
        };
        [BoundKind::Eq, BoundKind::Lower]
            .iter()
            .flat_map(|&kind| self.ic.bounds_of(*v, kind))
            .any(|t| types.is_raw_for(&t, formal))
            || self.nodes.iter().any(|n| {
                n.formal == self.mt.ret
                    && (n.arg.ecj_raw_branch(types, formal) || n.arg.ecj_raw_call(types, formal))
            })
    }

    fn returns_raw_type(&self, types: &Types) -> bool {
        matches!(&self.mt.ret, Type::Infer(v) if self.ic.bounds_of(*v, BoundKind::Eq)
            .iter()
            .any(|t| types.is_raw(t)))
    }

    pub fn returns_inferred_type(&self) -> bool {
        crate::types::contains_infer(&self.mt.ret)
    }

    pub fn ecj_return_type(&self, types: &Types) -> Type {
        let origin = self.ic.as_origin_type(types, &self.mt.ret);
        let nested = self.ic.duplicate();
        let mut warn = Warner::new();
        if complete_nested(
            types,
            &nested,
            self.nodes.clone(),
            DeferredMode::Recovery,
            &mut warn,
        )
        .is_err()
        {
            return origin;
        }
        if nested.solve(types, &mut warn).is_err() {
            return origin;
        }
        let ret = nested.as_inst_type(types, &self.mt.ret);
        if crate::types::mentions(&ret, &mut |x| matches!(x, Type::Infer(_))) {
            return origin;
        }
        ret
    }

    pub fn recovery_return_type(&self, types: &Types) -> Type {
        let origin = self.ic.as_origin_type(types, &self.mt.ret);
        if types.ecj {
            return origin;
        }
        let nested = self.ic.duplicate();
        let mut warn = Warner::new();
        if complete_nested(
            types,
            &nested,
            self.nodes.clone(),
            DeferredMode::Recovery,
            &mut warn,
        )
        .is_err()
        {
            return origin;
        }
        if nested.solve(types, &mut warn).is_err() {
            return origin;
        }
        let ret = nested.as_inst_type(types, &self.mt.ret);
        if crate::types::mentions(&ret, &mut |x| matches!(x, Type::Infer(_))) {
            return origin;
        }
        types.recapture(&ret)
    }

    pub fn is_unchecked(&self) -> bool {
        self.unchecked
    }

    pub fn set_key(&self, key: u32) {
        self.key.set(Some(key));
        if let Some(erased) = self.erased.get() {
            erased.set_key(key);
        }
        if let Some(settled) = self.settled.get() {
            settled.set_key(key);
        }
    }

    pub fn thrown_types(&self, types: &Types) -> Vec<Type> {
        let mut out = Vec::new();
        self.collect_thrown(types, &mut out);
        out
    }

    fn collect_thrown(&self, types: &Types, out: &mut Vec<Type>) {
        for t in self.ic.as_inst_types(types, &self.mt.throws) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
        for rec in self.poly.iter().flatten() {
            match rec {
                PolyRecord::Propagated { partial, .. } => partial.collect_thrown(types, out),
                PolyRecord::Solved(i) => collect_instantiated_thrown(i, out),
            }
        }
    }
}

fn compatible_in(
    types: &Types,
    ics: &[&InferenceContext],
    strict: bool,
    found: &Type,
    req: &Type,
    warn: &mut Warner,
) -> bool {
    if strict {
        types.is_subtype_unchecked_in(found, req, warn, ics)
    } else {
        types.is_convertible_in(found, req, warn, ics)
    }
}

fn collect_instantiated_thrown(i: &Instantiated, out: &mut Vec<Type>) {
    for t in i.method_type.throws.iter() {
        if !out.contains(t) {
            out.push(t.clone());
        }
    }
    for p in i.poly_args.iter().flatten() {
        collect_instantiated_thrown(&p.instantiated, out);
    }
}

#[derive(Clone, Copy)]
pub enum Target<'a> {
    Applicability,
    None,
    Assign(&'a Type),
    AnyPoly,
}

#[derive(Clone, Copy)]
enum Ri<'a> {
    Applicability,
    ApplicabilityCheck,
    None,
    Assign(&'a Type),
    AnyPoly,
    Arg {
        ics: &'a [&'a InferenceContext],
        formal: &'a Type,
        strict: bool,
    },
}

impl<'a> From<Target<'a>> for Ri<'a> {
    fn from(t: Target<'a>) -> Ri<'a> {
        match t {
            Target::Applicability => Ri::Applicability,
            Target::None => Ri::None,
            Target::Assign(t) => Ri::Assign(t),
            Target::AnyPoly => Ri::AnyPoly,
        }
    }
}

impl<'a> Ri<'a> {
    fn outer(&self) -> &'a [&'a InferenceContext] {
        match self {
            Ri::Arg { ics, .. } => ics,
            _ => &[],
        }
    }

    fn deferred_mode(&self) -> DeferredMode {
        match self {
            Ri::Applicability | Ri::ApplicabilityCheck => DeferredMode::Speculative,
            _ => DeferredMode::Check,
        }
    }

    fn outer_nonempty(&self) -> bool {
        self.outer().iter().any(|ic| !ic.is_empty())
    }
}

#[derive(Clone, Copy)]
enum Args<'a, 'd> {
    Actual(&'a [ArgType<'d>]),
    MostSpecific(&'a [Type], &'a [ArgType<'d>]),
}

#[derive(Clone)]
struct CallSig<'a> {
    method: Option<MethodId>,
    tvars: Cow<'a, [TypeVarId]>,
    params: Cow<'a, [Type]>,
    ret: Type,
    throws: Cow<'a, [Type]>,
    from: Option<Arc<[Type]>>,
    to: Vec<Type>,
    varargs: bool,
}

impl CallSig<'_> {
    fn member_from(&self) -> &[Type] {
        self.from.as_deref().unwrap_or(&[])
    }
}

enum Raw<'d> {
    Done {
        mt: MethodType,
        type_args: Vec<Type>,
        poly: Vec<Option<PolyRecord<'d>>>,
        unchecked: bool,
        nested: Option<Arc<[(u32, Instantiated)]>>,
    },
    Applicable(MethodType),
    Partial(Rc<PartialCall<'d>>),
    Propagated {
        mt: MethodType,
        ivars: Vec<InferVar>,
        ic: InferenceContext,
        poly: Vec<Option<PolyRecord<'d>>>,
        nodes: Vec<DeferredNode<'d>>,
    },
}

#[derive(Clone, Debug)]
pub enum CandidateOutcome {
    Applicable(MethodType),
    Inapplicable(MethodCheckError),
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub phase: Phase,
    pub method: MethodId,
    pub outcome: CandidateOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    Found(MethodId),
    Ambiguous(Vec<MethodId>),
    Inapplicable(Vec<MethodId>),
    NotFound,
}

#[derive(Clone, Debug)]
pub struct Resolution {
    pub selection: Selection,
    pub phase: Phase,
    pub candidates: Vec<Candidate>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Best {
    Absent,
    WrongMth,
    WrongMths,
    Found(MethodId),
    Ambiguous(Vec<MethodId>),
}

impl Best {
    fn is_error(&self) -> bool {
        matches!(self, Best::Absent | Best::WrongMth | Best::WrongMths)
    }
}

fn array_leaf(t: &Type) -> (&Type, usize) {
    let (mut t, mut dimensions) = (t, 0);
    while let Type::Array(e) = t {
        t = e;
        dimensions += 1;
    }
    (t, dimensions)
}

impl Types<'_> {
    fn call_sig(&self, site: &Type, m: MethodId) -> Option<CallSig<'_>> {
        let info = self.model.method(m)?;
        let varargs = info.flags.contains(Flags::VARARGS);
        let mut sig = CallSig {
            method: Some(m),
            tvars: Cow::Borrowed(info.type_params.as_ref()),
            params: Cow::Borrowed(info.params.as_ref()),
            ret: info.ret.clone(),
            throws: Cow::Borrowed(info.throws.as_ref()),
            from: None,
            to: Vec::new(),
            varargs,
        };
        if !info.flags.contains(Flags::STATIC) || info.is_constructor() {
            match self.member_subst(site, m.class) {
                MemberSubst::None => {}
                MemberSubst::Erase => {
                    sig.tvars = Cow::Owned(Vec::new());
                    sig.params = Cow::Owned(self.erasure_all(sig.params.as_ref()));
                    sig.ret = self.erasure(&sig.ret);
                    sig.throws = Cow::Owned(self.erasure_all(sig.throws.as_ref()));
                }
                MemberSubst::Subst(from, to) => {
                    let from_len = from.len();
                    let to_len = to.len();
                    if from_len > to_len {
                        if to_len > 0 {
                            sig.from = Some(Arc::from(&from[from_len - to_len..]));
                        }
                        sig.to = to;
                    } else {
                        if from_len > 0 {
                            sig.from = Some(from);
                        }
                        sig.to = if from_len == to_len {
                            to
                        } else {
                            to[to_len - from_len..].to_vec()
                        };
                    }
                }
            }
        }
        Some(sig)
    }

    pub(crate) fn declares_bound(&self, var: &Type, bound: &Type) -> Option<bool> {
        let Type::TypeVar(v) = var else {
            return None;
        };
        let info = self.model.type_var_info(*v)?;
        let implicit = info.bounds().next().is_none() && *bound == self.object_type();
        if !implicit && !info.bounds().any(|b| b == bound) {
            return None;
        }
        let class = match info.owner {
            TypeVarOwner::Class(c) => c,
            TypeVarOwner::Method(m) => m.class,
        };
        Some(matches!(self.model.source(class), ClassSource::Source(_)))
    }

    fn binary_class_throws_var(&self, tv: TypeVarId) -> bool {
        let Some(TypeVarOwner::Class(class)) = self.model.type_var_info(tv).map(|i| i.owner) else {
            return false;
        };
        if matches!(self.model.source(class), ClassSource::Source(_)) {
            return false;
        }
        let var = Type::TypeVar(tv);
        self.info(class)
            .is_some_and(|i| i.methods.iter().any(|m| m.throws.contains(&var)))
    }

    fn diamond_sig(
        &self,
        class: ClassId,
        ctor: MethodId,
        outer: Option<&Type>,
    ) -> Option<CallSig<'_>> {
        let info = self.model.method(ctor)?;
        let mut tvars = self.own_type_params(class).to_vec();
        tvars.extend(info.type_params.iter().copied());
        let args: Vec<Type> = self
            .own_type_params(class)
            .iter()
            .map(|&v| Type::TypeVar(v))
            .collect();
        let ret = Type::parameterized(
            class,
            args,
            outer.cloned().filter(|o| self.is_parameterized(o)),
        );
        let mut sig = CallSig {
            method: Some(ctor),
            tvars: Cow::Owned(tvars),
            params: Cow::Borrowed(info.params.as_ref()),
            ret,
            throws: Cow::Borrowed(info.throws.as_ref()),
            from: None,
            to: Vec::new(),
            varargs: info.flags.contains(Flags::VARARGS),
        };
        if let Some(o) = outer
            && let Some(oc) = self.outer_instance_class(class)
        {
            let formals = self.formals(oc);
            let mut actuals = self.allparams(o);
            if !formals.is_empty() && !actuals.is_empty() {
                let from_len = formals.len();
                let to_len = actuals.len();
                if from_len > to_len {
                    sig.from = Some(Arc::from(&formals[from_len - to_len..]));
                    sig.to = actuals;
                } else {
                    sig.from = Some(formals);
                    sig.to = if from_len == to_len {
                        actuals
                    } else {
                        actuals.split_off(to_len - from_len)
                    };
                }
            }
        }
        Some(sig)
    }

    fn sig_method_type(&self, sig: &CallSig<'_>, from: &[Type], to: &[Type]) -> MethodType {
        let (from, to) = crate::subst::align(from, to);
        if from.is_empty() {
            return MethodType {
                tvars: Box::new([]),
                bounds: None,
                params: sig.params.to_vec().into_boxed_slice(),
                ret: sig.ret.clone(),
                throws: sig.throws.to_vec().into_boxed_slice(),
            };
        }
        let subst = |t: &Type| self.subst_opt(t, from, to).unwrap_or_else(|| t.clone());
        MethodType {
            tvars: Box::new([]),
            bounds: None,
            params: sig.params.iter().map(&subst).collect(),
            ret: subst(&sig.ret),
            throws: sig.throws.iter().map(&subst).collect(),
        }
    }

    fn raw_instantiate<'d>(
        &self,
        sig: &CallSig<'_>,
        args: Args<'_, 'd>,
        type_args: Option<&[Type]>,
        phase: Phase,
        ri: Ri,
        warn: &mut Warner,
    ) -> Result<Raw<'d>, MethodCheckError> {
        let type_args = type_args.filter(|t| !t.is_empty());
        if let Some(targs) = type_args
            && !sig.tvars.is_empty()
        {
            if targs.len() != sig.tvars.len() {
                return Err(MethodCheckError::WrongNumberTypeArgs {
                    required: sig.tvars.len(),
                });
            }
            let from_slice = sig.member_from();
            let mut from = Vec::with_capacity(from_slice.len() + sig.tvars.len());
            from.extend_from_slice(from_slice);
            from.extend(sig.tvars.iter().map(|&v| Type::TypeVar(v)));
            let mut to = Vec::with_capacity(sig.to.len() + targs.len());
            to.extend_from_slice(&sig.to);
            to.extend_from_slice(targs);
            for (i, &tv) in sig.tvars.iter().enumerate() {
                let bounds = self.subst_type_var_bounds(tv, &from, &to);
                for (k, b) in bounds.iter().enumerate() {
                    if !self.is_subtype_unchecked(&targs[i], b, warn) {
                        return Err(MethodCheckError::ExplicitParamDoNotConform {
                            arg: targs[i].clone(),
                            bounds: bounds[k..].to_vec(),
                        });
                    }
                }
            }
            let mt = self.sig_method_type(sig, &from, &to);
            let ic = InferenceContext::new(self);
            let mode = ri.deferred_mode();
            let mut nodes = Vec::new();
            let poly = self.arguments_acceptable(
                &ic,
                args,
                &mt.params,
                sig.varargs,
                phase,
                mode,
                &mut nodes,
                warn,
            )?;
            self.complete_deferred(&ic, nodes, mode, warn)?;
            if matches!(ri, Ri::ApplicabilityCheck) {
                return Ok(Raw::Applicable(mt));
            }
            return Ok(Raw::Done {
                mt,
                type_args: targs.to_vec(),
                poly,
                unchecked: warn.has_non_silent_unchecked(),
                nested: self.finish_records(&ic),
            });
        }
        if sig.tvars.is_empty() {
            if let Args::Actual(actuals) = args {
                let mismatch = if phase.varargs() {
                    sig.params.is_empty()
                } else {
                    actuals.len() != sig.params.len()
                };
                if mismatch {
                    return Err(MethodCheckError::ArityMismatch { infer_vars: None });
                }
            }
            let (from, to) = crate::subst::align(sig.member_from(), &sig.to);
            let subst = |t: &Type| self.subst_opt(t, from, to).unwrap_or_else(|| t.clone());
            let params_owned: Option<Vec<Type>> = if from.is_empty() {
                None
            } else {
                Some(sig.params.iter().map(&subst).collect())
            };
            let formals: &[Type] = params_owned.as_deref().unwrap_or(sig.params.as_ref());
            let ic = InferenceContext::new(self);
            let mode = ri.deferred_mode();
            let mut nodes = Vec::new();
            let poly = self.arguments_acceptable(
                &ic,
                args,
                formals,
                sig.varargs,
                phase,
                mode,
                &mut nodes,
                warn,
            )?;
            self.complete_deferred(&ic, nodes, mode, warn)?;
            let mt = if let Some(params) = params_owned {
                MethodType {
                    tvars: Box::new([]),
                    bounds: None,
                    params: params.into_boxed_slice(),
                    ret: subst(&sig.ret),
                    throws: sig.throws.iter().map(&subst).collect(),
                }
            } else {
                MethodType {
                    tvars: Box::new([]),
                    bounds: None,
                    params: sig.params.to_vec().into_boxed_slice(),
                    ret: sig.ret.clone(),
                    throws: sig.throws.to_vec().into_boxed_slice(),
                }
            };
            if matches!(ri, Ri::ApplicabilityCheck) {
                return Ok(Raw::Applicable(mt));
            }
            return Ok(Raw::Done {
                mt,
                type_args: Vec::new(),
                poly,
                unchecked: warn.has_non_silent_unchecked(),
                nested: self.finish_records(&ic),
            });
        }
        if let Args::Actual(actuals) = args {
            let mismatch = if phase.varargs() {
                sig.params.is_empty()
            } else {
                actuals.len() != sig.params.len()
            };
            if mismatch {
                return Err(MethodCheckError::ArityMismatch {
                    infer_vars: Some(sig.tvars.iter().map(|&v| Type::TypeVar(v)).collect()),
                });
            }
        }
        let ic = InferenceContext::new(self);
        let ivars: Vec<InferVar> = sig.tvars.iter().map(|_| ic.fresh_var(self)).collect();
        let from_slice = sig.member_from();
        let mut from = Vec::with_capacity(from_slice.len() + sig.tvars.len());
        from.extend_from_slice(from_slice);
        from.extend(sig.tvars.iter().map(|&v| Type::TypeVar(v)));
        let mut to = Vec::with_capacity(sig.to.len() + ivars.len());
        to.extend_from_slice(&sig.to);
        to.extend(ivars.iter().map(|&v| Type::Infer(v)));
        let mt = self.sig_method_type(sig, &from, &to);
        for (i, &tv) in sig.tvars.iter().enumerate() {
            let mut bounds = self.subst_type_var_bounds(tv, &from, &to);
            if self.ecj
                && matches!(
                    self.model.type_var_info(tv).map(|i| i.owner),
                    Some(TypeVarOwner::Method(_))
                )
            {
                bounds.retain(|b| !self.mentions_unresolved_class(b));
            }
            let throws = (sig
                .throws
                .iter()
                .any(|t| matches!(t, Type::TypeVar(v) if *v == tv))
                && (self.ecj
                    || matches!(
                        self.model.type_var_info(tv).map(|i| i.owner),
                        Some(TypeVarOwner::Method(_))
                    )))
                || self.binary_class_throws_var(tv);
            let kind = if throws {
                VarKind::Throws
            } else {
                VarKind::Normal
            };
            ic.add_var(self, ivars[i], Type::TypeVar(tv), bounds, None, kind, false);
        }
        if self.ecj
            && let Args::Actual(actuals) = args
            && let Some((arg, found, req)) =
                self.ecj_shared_wildcard_clash(&mt.params, sig.varargs, actuals, phase)
        {
            return Err(MethodCheckError::ArgMismatch {
                infer_vars: Some(sig.tvars.iter().map(|&v| Type::TypeVar(v)).collect()),
                detail: MethodCheckDetail::InconvertibleTypes { found, req },
                arg: Some(arg),
            });
        }
        self.instantiate_method(sig, mt, ivars, ic, args, phase, ri, warn)
    }

    fn ecj_shared_wildcard_clash(
        &self,
        params: &[Type],
        varargs: bool,
        actuals: &[ArgType<'_>],
        phase: Phase,
    ) -> Option<(usize, Type, Type)> {
        let explicit = |a: &ArgType<'_>| match a {
            ArgType::Deferred(d) => d.explicit_params().is_some_and(|p| !p.is_empty()),
            _ => false,
        };
        if actuals.iter().filter(|a| explicit(a)).count() < 2 {
            return None;
        }
        let formals = self.adjust_args(params, varargs, actuals.len(), phase.varargs());
        let mut grounds: Vec<(&Type, Type)> = Vec::new();
        for (i, (formal, actual)) in formals.iter().zip(actuals).enumerate() {
            let ArgType::Deferred(d) = actual else {
                continue;
            };
            let Type::Class(target) = formal else {
                continue;
            };
            let Some(params) = d.explicit_params().filter(|p| !p.is_empty()) else {
                continue;
            };
            if !crate::types::mentions(formal, &mut |t| matches!(t, Type::Infer(_))) {
                continue;
            }
            let Ok(ground) = self.instantiate_functional_interface(formal, params) else {
                continue;
            };
            let Type::Class(own) = &ground else {
                continue;
            };
            for (other, solved) in &grounds {
                let (Type::Class(o), Type::Class(s)) = (other, solved) else {
                    continue;
                };
                if o.class != target.class {
                    continue;
                }
                let clash = (0..own.args.len()).any(|r| {
                    matches!(target.args[r], Type::Wildcard(_))
                        && o.args[r] == target.args[r]
                        && !matches!(own.args[r], Type::Wildcard(_))
                        && !matches!(s.args[r], Type::Wildcard(_))
                        && !self.is_same_type(&own.args[r], &s.args[r])
                });
                if clash {
                    return Some((i, ground.clone(), formal.clone()));
                }
            }
            grounds.push((formal, ground));
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn instantiate_method<'d>(
        &self,
        sig: &CallSig<'_>,
        mut mt: MethodType,
        ivars: Vec<InferVar>,
        ic: InferenceContext,
        args: Args<'_, 'd>,
        phase: Phase,
        ri: Ri,
        warn: &mut Warner,
    ) -> Result<Raw<'d>, MethodCheckError> {
        let mode = ri.deferred_mode();
        let mut nodes = Vec::new();
        let argument_mode = if matches!(ri, Ri::AnyPoly)
            || self.ecj && matches!(ri, Ri::Assign(target) if target.is_primitive())
        {
            DeferredMode::Partial
        } else {
            mode
        };
        let poly = self.arguments_acceptable(
            &ic,
            args,
            &mt.params,
            sig.varargs,
            phase,
            argument_mode,
            &mut nodes,
            warn,
        )?;
        if mode == DeferredMode::Speculative {
            self.complete_deferred(&ic, std::mem::take(&mut nodes), mode, warn)?;
        }
        match ri {
            Ri::AnyPoly => {
                let raw_argument = self.ecj
                    && warn.has_non_silent_unchecked()
                    && self.passes_raw_argument(args, &mt.params, phase.varargs() && sig.varargs);
                ic.do_incorporation(self, warn)
                    .map_err(MethodCheckError::Inference)?;
                let raw_branch = self.ecj
                    && nodes.iter().any(|n| {
                        n.call.is_none()
                            && n.stuck.is_empty()
                            && !n.overload
                            && n.arg.ecj_raw_branch(self, &n.formal)
                    });
                return Ok(Raw::Partial(Rc::new(PartialCall {
                    method: sig.method,
                    mt,
                    erased: OnceCell::new(),
                    settled: OnceCell::new(),
                    ivars,
                    ic,
                    unchecked: warn.has_non_silent_unchecked() || raw_branch,
                    raw_branch,
                    raw_argument: raw_argument || raw_branch,
                    varargs: phase.varargs() && sig.varargs,
                    phase,
                    poly,
                    nodes: std::mem::take(&mut nodes),
                    standalone: match args {
                        Args::Actual(actuals) if !self.ecj => parameterized(actuals),
                        _ => Vec::new(),
                    },
                    captured_ret: Default::default(),
                    key: Default::default(),
                })));
            }
            Ri::Applicability | Ri::ApplicabilityCheck => {}
            _ => {
                if self.ecj && self.primitive_return_target(&ri, &mt.ret, &ic) {
                    self.complete_ready(&ic, &mut nodes, mode, warn)?;
                } else if mode == DeferredMode::Check {
                    self.complete_before_return(&ic, &mut nodes, mode, warn)?;
                }
                if let Err(e) = ic.do_incorporation(self, warn) {
                    let err = MethodCheckError::Inference(e);
                    match self.poly_walk_on_failure(&mt, &poly, sig.varargs, phase, mode, &ic, warn)
                    {
                        Err(walk_err) => return Err(walk_err),
                        Ok(()) => return Err(err),
                    }
                }
                if !warn.has_non_silent_unchecked() {
                    let should_propagate = self.should_propagate(&mt.ret, &ri, &ic);
                    let new_ret = self
                        .generate_return_constraints(&ri, &mt, &ic, None)
                        .map_err(MethodCheckError::Inference)?;
                    if self.ecj && self.primitive_return_target(&ri, &mt.ret, &ic) {
                        self.reduce_implicit_lambdas(&ic, &mt.ret, &mut nodes, true, warn)?;
                    }
                    mt.ret = new_ret;
                    if should_propagate {
                        self.complete_deferred(&ic, std::mem::take(&mut nodes), mode, warn)?;
                        return Ok(Raw::Propagated {
                            mt,
                            ivars,
                            ic,
                            poly,
                            nodes: Vec::new(),
                        });
                    }
                }
                self.complete_deferred(&ic, std::mem::take(&mut nodes), mode, warn)?;
            }
        }
        if let Err(e) = ic.solve(self, warn) {
            let err = MethodCheckError::Inference(e);
            match self.poly_walk_on_failure(&mt, &poly, sig.varargs, phase, mode, &ic, warn) {
                Err(walk_err) => return Err(walk_err),
                Ok(()) => return Err(err),
            }
        }
        let insts = ic.instantiations();
        let (inst_from, inst_to) = &insts;
        let apply = |t: &Type| {
            if inst_from.is_empty() {
                t.clone()
            } else {
                self.subst(t, inst_from, inst_to)
            }
        };
        let mt = if inst_from.is_empty() {
            mt
        } else {
            MethodType {
                tvars: Box::new([]),
                bounds: None,
                params: mt.params.iter().map(&apply).collect(),
                ret: apply(&mt.ret),
                throws: mt.throws.iter().map(&apply).collect(),
            }
        };
        {
            let strict = !phase.boxing();
            let use_varargs = phase.varargs() && sig.varargs;
            let fixed = if use_varargs {
                mt.params.len().saturating_sub(1)
            } else {
                mt.params.len()
            };
            if let Args::Actual(actuals) = args
                && !(self.ecj && matches!(ri, Ri::Assign(_)))
            {
                for (i, arg) in actuals.iter().enumerate() {
                    let ArgType::Standalone(found) = arg else {
                        continue;
                    };
                    let formal_owned;
                    let (formal, varargs): (&Type, bool) = if i < fixed {
                        (&mt.params[i], false)
                    } else if use_varargs {
                        match mt.params.last().and_then(|last| self.elemtype(last)) {
                            Some(elt) => {
                                formal_owned = elt;
                                (&formal_owned, true)
                            }
                            None => continue,
                        }
                    } else {
                        continue;
                    };
                    if crate::types::mentions(formal, &mut |x| {
                        matches!(x, Type::Infer(_) | Type::Captured(_))
                    }) {
                        continue;
                    }
                    let u_owned;
                    let u: &Type = if found.exact_eq(formal)
                        || self.ecj && self.keeps_capture(found, formal)
                    {
                        found
                    } else {
                        u_owned = self.cvar_upper_bound(found);
                        &u_owned
                    };
                    let captured = self.capture_opt(u);
                    let target = captured.as_ref().unwrap_or(u);
                    self.check_type(target, formal, strict, warn, &[&ic])
                        .map_err(|detail| {
                            let infer_vars = self.infer_vars_for_diag(&ic);
                            if varargs {
                                MethodCheckError::VarargsMismatch { infer_vars, detail }
                            } else {
                                MethodCheckError::ArgMismatch {
                                    infer_vars,
                                    detail,
                                    arg: None,
                                }
                            }
                        })?;
                }
            }
            if mode != DeferredMode::Speculative && !self.ecj {
                for (i, rec) in poly.iter().enumerate() {
                    let Some(rec) = rec else {
                        continue;
                    };
                    let Some((formal, formal_varargs)) =
                        self.poly_formal_at(&mt.params, use_varargs, i)
                    else {
                        continue;
                    };
                    self.check_poly_record_after_solve(
                        rec,
                        &formal,
                        formal_varargs,
                        strict,
                        &ic,
                        &Vec::new,
                        warn,
                    )?;
                }
            }
        }
        if matches!(ri, Ri::ApplicabilityCheck) {
            return Ok(Raw::Applicable(mt));
        }
        let type_args = ivars
            .iter()
            .map(|&v| ic.as_inst_type(self, &Type::Infer(v)))
            .collect::<Vec<_>>();
        let unchecked = warn.has_non_silent_unchecked()
            || warn.incorporated && self.has_unchecked_bound(sig, &type_args);
        let poly = poly
            .into_iter()
            .map(|r| r.map(|r| PolyRecord::Solved(self.finish_poly(&r, &ic, &insts))))
            .collect();
        Ok(Raw::Done {
            mt,
            type_args,
            poly,
            unchecked,
            nested: self.finish_records(&ic),
        })
    }

    fn finish_poly(
        &self,
        rec: &PolyRecord,
        ic: &InferenceContext,
        insts: &(Vec<Type>, Vec<Type>),
    ) -> Instantiated {
        self.finish_nested(&rec.detach(), ic, insts)
    }

    fn passes_raw_argument(&self, args: Args<'_, '_>, params: &[Type], varargs: bool) -> bool {
        let Args::Actual(actuals) = args else {
            return false;
        };
        actuals.iter().enumerate().any(|(i, arg)| {
            self.poly_formal_at(params, varargs, i)
                .is_some_and(|(formal, _)| arg.is_raw_for(self, &formal))
        })
    }

    pub fn is_raw_for(&self, found: &Type, formal: &Type) -> bool {
        match (self.elemtype(found), self.elemtype(formal)) {
            (Some(found), Some(formal)) => self.is_raw_for(&found, &formal),
            _ => match formal {
                Type::Class(c) if self.is_parameterized(formal) => self
                    .as_super(found, c.class)
                    .is_some_and(|sup| self.is_raw(&sup)),
                _ => false,
            },
        }
    }

    fn poly_formal_at(&self, params: &[Type], use_varargs: bool, i: usize) -> Option<(Type, bool)> {
        let fixed = if use_varargs {
            params.len().saturating_sub(1)
        } else {
            params.len()
        };
        if i < fixed {
            Some((params[i].clone(), false))
        } else if use_varargs {
            params
                .last()
                .and_then(|last| self.elemtype(last))
                .map(|elt| (elt, true))
        } else {
            None
        }
    }

    fn propagated_diag_vars(
        &self,
        base: &InferenceContext,
        nested: &InferenceContext,
        own: bool,
    ) -> Vec<Type> {
        let base_vars = self.infer_vars_for_diag(base).unwrap_or_default();
        let keep_captures = base_vars.iter().any(|t| matches!(t, Type::Captured(_)))
            || self.has_wildcard_bound(base);
        let mut vars = nested.inference_vars();
        if own && let Some(full) = nested.reduced_vars() {
            vars.retain(|v| !full.contains(v));
            vars.extend(full);
        }
        vars.iter()
            .map(|t| nested.as_origin_type(self, t))
            .filter(|t| keep_captures || !matches!(t, Type::Captured(_)))
            .collect()
    }

    fn has_wildcard_bound(&self, ic: &InferenceContext) -> bool {
        ic.inference_vars().iter().any(|t| {
            let Type::Infer(v) = t else {
                return false;
            };
            [BoundKind::Upper, BoundKind::Lower, BoundKind::Eq]
                .iter()
                .any(|&kind| {
                    ic.bounds_of(*v, kind)
                        .iter()
                        .any(|b| crate::types::mentions(b, &mut |x| matches!(x, Type::Wildcard(_))))
                })
        })
    }

    fn merge_diag_vars(base: &[Type], extra: &[Type]) -> Vec<Type> {
        let mut out = base.to_vec();
        for t in extra {
            if !out.contains(t) {
                out.push(t.clone());
            }
        }
        out
    }

    fn instantiated_diag_vars(&self, inst: &Instantiated) -> Vec<Type> {
        inst.method
            .and_then(|m| self.model.method(m))
            .map(|info| info.type_params.iter().map(|v| Type::TypeVar(*v)).collect())
            .unwrap_or_default()
    }

    fn apply_ic_to_instantiated(&self, inst: &Instantiated, ic: &InferenceContext) -> Instantiated {
        let mut out = inst.clone();
        out.method_type.params = ic
            .as_inst_types(self, &out.method_type.params)
            .into_boxed_slice();
        out.method_type.ret = ic.as_inst_type(self, &out.method_type.ret);
        out.method_type.throws = ic
            .as_inst_types(self, &out.method_type.throws)
            .into_boxed_slice();
        out.inferred.params = ic
            .as_inst_types(self, &out.inferred.params)
            .into_boxed_slice();
        out.inferred.ret = ic.as_inst_type(self, &out.inferred.ret);
        out.inferred.throws = ic
            .as_inst_types(self, &out.inferred.throws)
            .into_boxed_slice();
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn check_poly_found(
        &self,
        found: &Type,
        formal: &Type,
        formal_varargs: bool,
        strict: bool,
        finish_ic: &InferenceContext,
        diag_vars: &dyn Fn() -> Vec<Type>,
        warn: &mut Warner,
    ) -> Result<(), MethodCheckError> {
        let found_free = crate::types::contains_infer(found);
        let skip = crate::types::contains_infer(formal)
            || (!found_free
                && (crate::types::contains_synthetic_var(formal)
                    || crate::types::contains_synthetic_var(found)));
        if skip {
            return Ok(());
        }
        let u = self.cvar_upper_bound(found);
        let captured = self.capture_opt(&u);
        let target = captured.as_ref().unwrap_or(&u);
        self.check_type(target, formal, strict, warn, &[finish_ic])
            .map_err(|detail| {
                let diag_vars = diag_vars();
                let infer_vars = if diag_vars.is_empty() {
                    self.infer_vars_for_diag(finish_ic)
                } else {
                    Some(diag_vars)
                };
                if formal_varargs {
                    MethodCheckError::VarargsMismatch { infer_vars, detail }
                } else {
                    MethodCheckError::ArgMismatch {
                        infer_vars,
                        detail,
                        arg: None,
                    }
                }
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn poly_walk_on_failure<'d>(
        &self,
        mt: &MethodType,
        poly: &[Option<PolyRecord<'d>>],
        sig_varargs: bool,
        phase: Phase,
        mode: DeferredMode,
        ic: &InferenceContext,
        warn: &mut Warner,
    ) -> Result<(), MethodCheckError> {
        if mode == DeferredMode::Speculative || self.ecj || poly.iter().all(|r| r.is_none()) {
            return Ok(());
        }
        ic.finish_minimized(self)
            .map_err(MethodCheckError::Inference)?;
        let params: Vec<Type> = ic.as_inst_types(self, &mt.params).into_iter().collect();
        let strict = !phase.boxing();
        let use_varargs = phase.varargs() && sig_varargs;
        for (i, rec) in poly.iter().enumerate() {
            let Some(rec) = rec else {
                continue;
            };
            let Some((formal, formal_varargs)) = self.poly_formal_at(&params, use_varargs, i)
            else {
                continue;
            };
            self.check_poly_record_after_solve(
                rec,
                &formal,
                formal_varargs,
                strict,
                ic,
                &Vec::new,
                warn,
            )?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn check_poly_record_after_solve(
        &self,
        rec: &PolyRecord,
        formal: &Type,
        formal_varargs: bool,
        strict: bool,
        finish_ic: &InferenceContext,
        diag_vars: &dyn Fn() -> Vec<Type>,
        warn: &mut Warner,
    ) -> Result<(), MethodCheckError> {
        let finished = match rec {
            PolyRecord::Solved(inst) => self.apply_ic_to_instantiated(inst, finish_ic),
            PolyRecord::Propagated { .. } => {
                self.finish_poly(rec, finish_ic, &finish_ic.instantiations())
            }
        };
        let phase = match rec {
            PolyRecord::Propagated { partial, .. } => partial.phase,
            PolyRecord::Solved(inst) => inst.phase,
        };
        let current_diag =
            || Self::merge_diag_vars(&diag_vars(), &self.record_diag_vars(rec, false));
        let child_diag = || self.record_diag_vars(rec, true);
        let found = finished.method_type.ret.clone();
        self.check_poly_found(
            &found,
            formal,
            formal_varargs,
            strict,
            finish_ic,
            &current_diag,
            warn,
        )?;
        match rec {
            PolyRecord::Propagated { partial, .. } => {
                for (i, found) in &partial.standalone {
                    let Some((formal, varargs)) =
                        self.poly_formal_at(&finished.method_type.params, finished.varargs, *i)
                    else {
                        continue;
                    };
                    self.check_poly_found(
                        found,
                        &formal,
                        varargs,
                        !phase.boxing(),
                        finish_ic,
                        &child_diag,
                        &mut Warner::new(),
                    )?;
                }
                for (i, grand) in partial.poly.iter().enumerate() {
                    let Some(grand) = grand else {
                        continue;
                    };
                    let Some((grand_formal, grand_varargs)) =
                        self.poly_formal_at(&finished.method_type.params, finished.varargs, i)
                    else {
                        continue;
                    };
                    self.check_poly_record_after_solve(
                        grand,
                        &grand_formal,
                        grand_varargs,
                        !phase.boxing(),
                        finish_ic,
                        &child_diag,
                        &mut Warner::new(),
                    )?;
                }
            }
            PolyRecord::Solved(inst) => {
                for (i, grand) in inst.poly_args.iter().enumerate() {
                    let Some(grand) = grand else {
                        continue;
                    };
                    let Some((grand_formal, grand_varargs)) =
                        self.poly_formal_at(&finished.method_type.params, finished.varargs, i)
                    else {
                        continue;
                    };
                    self.check_instantiated_after_solve(
                        &grand.instantiated,
                        &grand_formal,
                        grand_varargs,
                        !phase.boxing(),
                        finish_ic,
                        &child_diag,
                        &mut Warner::new(),
                    )?;
                }
            }
        }
        Ok(())
    }

    fn record_diag_vars(&self, rec: &PolyRecord, own: bool) -> Vec<Type> {
        match rec {
            PolyRecord::Propagated {
                partial,
                nested,
                reduced,
                ..
            } => self.propagated_diag_vars(&partial.ic, nested, own && *reduced),
            PolyRecord::Solved(inst) => self.instantiated_diag_vars(inst),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_instantiated_after_solve(
        &self,
        inst: &Instantiated,
        formal: &Type,
        formal_varargs: bool,
        strict: bool,
        finish_ic: &InferenceContext,
        diag_vars: &dyn Fn() -> Vec<Type>,
        warn: &mut Warner,
    ) -> Result<(), MethodCheckError> {
        let finished = self.apply_ic_to_instantiated(inst, finish_ic);
        let child_diag = || self.instantiated_diag_vars(inst);
        let current_diag = || Self::merge_diag_vars(&diag_vars(), &child_diag());
        let found = finished.method_type.ret.clone();
        self.check_poly_found(
            &found,
            formal,
            formal_varargs,
            strict,
            finish_ic,
            &current_diag,
            warn,
        )?;
        for (i, grand) in inst.poly_args.iter().enumerate() {
            let Some(grand) = grand else {
                continue;
            };
            let Some((grand_formal, grand_varargs)) =
                self.poly_formal_at(&finished.method_type.params, finished.varargs, i)
            else {
                continue;
            };
            self.check_instantiated_after_solve(
                &grand.instantiated,
                &grand_formal,
                grand_varargs,
                !inst.phase.boxing(),
                finish_ic,
                &child_diag,
                &mut Warner::new(),
            )?;
        }
        Ok(())
    }

    fn finish_records(&self, ic: &InferenceContext) -> Option<Arc<[(u32, Instantiated)]>> {
        let records = ic.nested_records();
        if records.is_empty() {
            return None;
        }
        let insts = ic.instantiations();
        Some(
            records
                .iter()
                .map(|(key, n)| (*key, self.finish_nested(n, ic, &insts)))
                .collect(),
        )
    }

    fn finish_nested(
        &self,
        rec: &NestedPoly,
        ic: &InferenceContext,
        insts: &(Vec<Type>, Vec<Type>),
    ) -> Instantiated {
        match rec {
            NestedPoly::Solved(i) => i.clone(),
            NestedPoly::Propagated {
                method,
                mt,
                ivars,
                varargs,
                phase,
                poly,
                captured_ret,
                unsolved_params,
            } => {
                let (inst_from, inst_to) = insts;
                let apply = |t: &Type| self.subst(t, inst_from, inst_to);
                let inst = MethodType {
                    tvars: Box::new([]),
                    bounds: None,
                    params: mt.params.iter().map(&apply).collect(),
                    ret: apply(&mt.ret),
                    throws: mt.throws.iter().map(&apply).collect(),
                };
                Instantiated {
                    method: *method,
                    method_type: inst.clone(),
                    inferred: inst,
                    type_args: ivars
                        .iter()
                        .map(|&v| ic.instantiation(v).unwrap_or(Type::Infer(v)))
                        .collect(),
                    unchecked: false,
                    varargs: *varargs,
                    poly_args: poly
                        .iter()
                        .map(|r| {
                            r.as_ref().map(|r| PolyInstantiation {
                                instantiated: Box::new(self.finish_nested(r, ic, insts)),
                            })
                        })
                        .collect(),
                    nested: None,
                    captured_ret: captured_ret.clone(),
                    phase: *phase,
                    logged_target: None,
                    propagated: true,
                    unsolved_params: *unsolved_params,
                }
            }
        }
    }

    fn primitive_return_target(&self, ri: &Ri, ret: &Type, ic: &InferenceContext) -> bool {
        let formal = match ri {
            Ri::Arg { formal, .. } => *formal,
            Ri::Assign(target) if self.ecj => *target,
            _ => return false,
        };
        formal.is_primitive() && matches!(ret, Type::Infer(v) if ic.owns(*v))
    }

    fn complete_ready<'d>(
        &self,
        ic: &InferenceContext,
        nodes: &mut Vec<DeferredNode<'d>>,
        mode: DeferredMode,
        warn: &mut Warner,
    ) -> Result<(), MethodCheckError> {
        let ics = [ic];
        let mut cx = ArgCheck {
            types: self,
            ics: &ics,
            strict: false,
            phase: Phase::Box,
            warn: &mut Warner::new(),
            mode,
        };
        let (ready, rest): (Vec<DeferredNode<'d>>, Vec<DeferredNode<'d>>) =
            std::mem::take(nodes).into_iter().partition(|n| {
                cx.strict = n.strict;
                cx.phase = n.phase;
                n.stuck
                    .iter()
                    .all(|v| ic.owns(*v) && ic.instantiation(*v).is_some())
                    && match self.ecj {
                        true => !n.arg.stuck(&cx, &n.formal).overload,
                        false => mode != DeferredMode::Speculative || !n.overload,
                    }
            });
        *nodes = rest;
        if self.ecj && mode == DeferredMode::Check {
            let mut ready = ready;
            self.complete_unstuck(ic, &mut ready, DeferredMode::Partial, warn)?;
            nodes.append(&mut ready);
            return Ok(());
        }
        complete_nested(self, ic, ready, mode, warn)
    }

    fn reduce_implicit_lambdas<'d>(
        &self,
        ic: &InferenceContext,
        ret: &Type,
        nodes: &mut Vec<DeferredNode<'d>>,
        recorded: bool,
        warn: &mut Warner,
    ) -> Result<(), MethodCheckError> {
        let ics = [ic];
        let mut others = Vec::with_capacity(nodes.len());
        for node in std::mem::take(nodes) {
            let mut cx = ArgCheck {
                types: self,
                ics: &ics,
                strict: node.strict,
                phase: node.phase,
                warn,
                mode: DeferredMode::Partial,
            };
            let mut vars = 0;
            let mut foreign = false;
            crate::types::mentions(&node.formal, &mut |t| {
                if matches!(t, Type::Infer(_)) {
                    vars += 1;
                    foreign |= !t.exact_eq(ret);
                }
                false
            });
            let direct = vars > 0 && !foreign;
            if node.stuck.is_empty()
                && !(direct && recorded)
                && node.arg.stuck(&cx, &node.formal).overload
            {
                let saved = ic.save();
                let reduced = node
                    .arg
                    .check(&mut cx, &node.formal, &mut PendingNodes::default())
                    .map_err(|d| self.deferred_failure(ic, &node, d))
                    .and_then(|()| {
                        ic.do_incorporation(self, cx.warn)
                            .map_err(MethodCheckError::Inference)
                    });
                if direct {
                    ic.commit(saved);
                    reduced?;
                    continue;
                }
                ic.rollback(saved);
                reduced?;
            }
            others.push(node);
        }
        *nodes = others;
        Ok(())
    }

    fn complete_unstuck<'d>(
        &self,
        ic: &InferenceContext,
        nodes: &mut Vec<DeferredNode<'d>>,
        mode: DeferredMode,
        warn: &mut Warner,
    ) -> Result<bool, MethodCheckError> {
        let mut handed = Warner::new();
        let mut progress = false;
        let mut i = 0;
        while i < nodes.len() {
            let ready = nodes[i]
                .stuck
                .iter()
                .all(|v| !ic.owns(*v) || ic.instantiation(*v).is_some());
            if !ready {
                i += 1;
                continue;
            }
            let ics = [ic];
            let mut cx = ArgCheck {
                types: self,
                ics: &ics,
                strict: nodes[i].strict,
                phase: nodes[i].phase,
                warn: match nodes[i].call {
                    Some(_) => &mut handed,
                    None => &mut *warn,
                },
                mode,
            };
            if mode == DeferredMode::Partial && nodes[i].arg.stuck(&cx, &nodes[i].formal).overload {
                i += 1;
                continue;
            }
            let node = nodes.remove(i);
            let formal = ic.as_inst_type(self, &node.formal);
            let later = match self.ecj {
                true => Vec::new(),
                false => nodes.split_off(i),
            };
            let mut pending = PendingNodes(std::mem::take(nodes));
            let checked = node.arg.check(&mut cx, &formal, &mut pending);
            *nodes = pending.0;
            nodes.extend(later);
            checked.map_err(|d| self.deferred_failure(ic, &node, d))?;
            progress = true;
        }
        Ok(progress)
    }

    fn complete_before_return<'d>(
        &self,
        ic: &InferenceContext,
        nodes: &mut Vec<DeferredNode<'d>>,
        mode: DeferredMode,
        warn: &mut Warner,
    ) -> Result<(), MethodCheckError> {
        if !self.ecj || mode == DeferredMode::Partial {
            let mode = match mode {
                DeferredMode::Partial => mode,
                _ => DeferredMode::Check,
            };
            self.complete_unstuck(ic, nodes, mode, warn)?;
            return Ok(());
        }
        if nodes.iter().any(|n| !n.stuck.is_empty()) {
            return Ok(());
        }
        let mut later = Vec::with_capacity(nodes.len());
        for node in std::mem::take(nodes) {
            let ready = node
                .stuck
                .iter()
                .all(|v| !ic.owns(*v) || ic.instantiation(*v).is_some());
            if !ready {
                later.push(node);
                continue;
            }
            let before = POSTPONED_NESTED.with(|c| c.get());
            let saved = ic.save();
            let mut eager_warn = Warner::new();
            eager_warn.collects = warn.collects;
            let checked = self.complete_deferred(
                ic,
                vec![node.clone()],
                DeferredMode::CheckEager,
                &mut eager_warn,
            );
            warn.waiting |= eager_warn.waiting;
            let postponed = POSTPONED_NESTED.with(|c| c.replace(before)) != before;
            if postponed {
                ic.rollback(saved);
                later.push(node);
            } else {
                ic.commit(saved);
                checked?;
                warn.merge(&eager_warn);
            }
        }
        *nodes = later;
        Ok(())
    }

    fn deferred_failure(
        &self,
        ic: &InferenceContext,
        node: &DeferredNode<'_>,
        detail: MethodCheckDetail,
    ) -> MethodCheckError {
        let infer_vars = self.infer_vars_for_diag(node.call.as_ref().map_or(ic, |call| &call.ic));
        if node.varargs {
            MethodCheckError::VarargsMismatch { infer_vars, detail }
        } else {
            MethodCheckError::ArgMismatch {
                infer_vars,
                detail,
                arg: None,
            }
        }
    }

    fn should_propagate(&self, ret: &Type, ri: &Ri, ic: &InferenceContext) -> bool {
        if !ri.outer_nonempty() || !ic.free(ret) {
            return false;
        }
        match ret {
            Type::Infer(v) if ic.owns(*v) => {
                let pt = match ri {
                    Ri::Arg { formal, .. } => *formal,
                    _ => return false,
                };
                !self.needs_eager_instantiation(*v, pt, ic)
            }
            _ => true,
        }
    }

    fn generate_return_constraints(
        &self,
        ri: &Ri,
        mt: &MethodType,
        ic: &InferenceContext,
        cache: Option<&CaptureCache>,
    ) -> Result<Type, InferenceError> {
        let outer = ri.outer();
        let mut from = mt.ret.clone();
        if ic.free(&mt.ret) && ri.outer_nonempty() {
            if let Some(captured) = self.capture_opt(&from) {
                from = captured;
            }
            let caps: Vec<Type> = self
                .type_args(&from)
                .iter()
                .filter(|t| self.is_captured(t))
                .cloned()
                .collect();
            if !caps.is_empty() {
                let vars: Vec<InferVar> = caps.iter().map(|_| ic.fresh_var(self)).collect();
                let var_types: Vec<Type> = vars.iter().map(|&v| Type::Infer(v)).collect();
                for (i, c) in caps.iter().enumerate().rev() {
                    let declared = self.subst_all(&self.get_bounds(c), &caps, &var_types);
                    let lower = self.subst(&self.lower_bound(c), &caps, &var_types);
                    ic.add_var(
                        self,
                        vars[i],
                        c.clone(),
                        declared,
                        Some(lower),
                        VarKind::Captured,
                        true,
                    );
                }
                from = self.subst(&from, &caps, &var_types);
            }
        }
        let mut qtype = from.clone();
        let to: Type = match ri {
            _ if matches!(qtype, Type::Void) => Type::Void,
            Ri::None | Ri::Applicability | Ri::ApplicabilityCheck | Ri::AnyPoly => {
                if from.is_primitive() {
                    from.clone()
                } else {
                    self.object_type()
                }
            }
            Ri::Assign(pt) => self.return_target(&mut qtype, &from, pt, ri, ic, cache)?,
            Ri::Arg { formal, .. } => {
                self.return_target(&mut qtype, &from, formal, ri, ic, cache)?
            }
        };
        let mut ics: Vec<&InferenceContext> = vec![ic];
        ics.extend(outer.iter().copied());
        let mut ret_warn = Warner::new();
        let ok = match ri {
            Ri::Arg { strict: true, .. } => {
                self.is_subtype_unchecked_in(&qtype, &to, &mut ret_warn, &ics)
            }
            Ri::Arg { strict: false, .. } => {
                self.is_convertible_in(&qtype, &to, &mut ret_warn, &ics)
            }
            _ => self.is_assignable_in(&qtype, &to, None, &mut ret_warn, &ics),
        };
        if !ok {
            if self.ecj && matches!(ri, Ri::Assign(_)) {
                return Ok(from);
            }
            let rest: Vec<Type> = ic
                .restvars()
                .into_iter()
                .map(|v| ic.as_origin_type(self, &Type::Infer(v)))
                .collect();
            let mut to_disp = to.clone();
            for o in outer {
                to_disp = o.as_origin_type(self, &to_disp);
            }
            return Err(InferenceError::NoConformingInstance {
                vars: rest,
                from: ic.as_origin_type(self, &mt.ret),
                to: to_disp,
            });
        }
        Ok(from)
    }

    #[allow(clippy::too_many_arguments)]
    fn return_target(
        &self,
        qtype: &mut Type,
        from: &Type,
        pt: &Type,
        ri: &Ri,
        ic: &InferenceContext,
        cache: Option<&CaptureCache>,
    ) -> Result<Type, InferenceError> {
        if let Type::Infer(v) = qtype
            && ic.owns(*v)
        {
            let v = *v;
            if self.needs_eager_instantiation(v, pt, ic) {
                return self.reference_to_target_constraint(v, pt, ri, ic, cache);
            }
            return Ok(pt.clone());
        }
        if self.ecj
            && let (Type::Array(_), Type::Array(_)) = (&*qtype, pt)
            && let (Type::Infer(v), dimensions) = array_leaf(qtype)
            && ic.owns(*v)
            && self.needs_eager_instantiation(*v, array_leaf(pt).0, ic)
        {
            let mut warn = Warner::new();
            ic.solve_vars(self, &[*v], &mut warn)?;
            let mut inst = self.capture(&ic.as_inst_type(self, array_leaf(qtype).0));
            for _ in 0..dimensions {
                inst = Type::array(inst);
            }
            let fits = self.is_convertible_in(&inst, pt, &mut Warner::new(), ri.outer());
            return Ok(match fits {
                true => self.object_type(),
                false => pt.clone(),
            });
        }
        if ri.outer().iter().any(|o| o.free(pt)) {
            *qtype = self.cached_capture(cache, from);
        }
        Ok(pt.clone())
    }

    fn cached_capture(&self, cache: Option<&CaptureCache>, t: &Type) -> Type {
        if let Some(c) = cache
            && let Some((f, captured)) = c.borrow().as_ref()
            && f.exact_eq(t)
        {
            return captured.clone();
        }
        let captured = self.capture(t);
        if let Some(c) = cache
            && !captured.exact_eq(t)
        {
            *c.borrow_mut() = Some((t.clone(), captured.clone()));
        }
        captured
    }

    fn reference_to_target_constraint(
        &self,
        v: InferVar,
        to: &Type,
        ri: &Ri,
        ic: &InferenceContext,
        cache: Option<&CaptureCache>,
    ) -> Result<Type, InferenceError> {
        let mut w = Warner::new();
        ic.solve_vars(self, &[v], &mut w)?;
        let inst = ic.as_inst_type(self, &Type::Infer(v));
        let captured = self.cached_capture(cache, &inst);
        let mut w2 = Warner::new();
        if self.is_convertible_in(&captured, to, &mut w2, ri.outer()) {
            Ok(self.object_type())
        } else {
            Ok(to.clone())
        }
    }

    fn needs_eager_instantiation(&self, v: InferVar, to: &Type, ic: &InferenceContext) -> bool {
        let mut all = ic.bounds_of(v, BoundKind::Lower);
        all.extend(ic.bounds_of(v, BoundKind::Eq));
        all.extend(ic.bounds_of(v, BoundKind::Upper));
        if to.is_primitive() {
            return all.iter().any(|t| self.unboxed_type(t).is_some());
        }
        let mut eq_lower = ic.bounds_of(v, BoundKind::Eq);
        eq_lower.extend(ic.bounds_of(v, BoundKind::Lower));
        let capture_of_to = self.capture_opt(to);
        if capture_of_to
            .as_ref()
            .is_none_or(|captured| captured.exact_eq(to))
        {
            for t in &eq_lower {
                if self
                    .capture_opt(t)
                    .is_some_and(|captured| !captured.exact_eq(t))
                {
                    return true;
                }
            }
            let lowers = ic.bounds_of(v, BoundKind::Lower);
            for (i, a) in lowers.iter().enumerate() {
                for (j, b) in lowers.iter().enumerate() {
                    if i != j
                        && !ic.free(a)
                        && !ic.free(b)
                        && self.common_super_with_diff_parameterization(ic, a, b)
                    {
                        return true;
                    }
                }
            }
        }
        if let Type::Class(tc) = to
            && self.is_parameterized(to)
        {
            for t in &eq_lower {
                if let Some(sup) = self.as_super(t, tc.class)
                    && self.is_raw(&sup)
                {
                    return true;
                }
            }
        }
        false
    }

    fn common_super_with_diff_parameterization(
        &self,
        ic: &InferenceContext,
        t: &Type,
        s: &Type,
    ) -> bool {
        ic.parameterized_supers(self, t, s)
            .iter()
            .any(|(a, b)| !self.is_same_type(a, b))
    }

    #[allow(clippy::too_many_arguments)]
    fn arguments_acceptable<'d>(
        &self,
        ic: &InferenceContext,
        args: Args<'_, 'd>,
        formals: &[Type],
        method_varargs: bool,
        phase: Phase,
        mode: DeferredMode,
        nodes: &mut Vec<DeferredNode<'d>>,
        warn: &mut Warner,
    ) -> Result<Vec<Option<PolyRecord<'d>>>, MethodCheckError> {
        match args {
            Args::Actual(actuals) => {
                self.actual_arguments_acceptable(ic, actuals, formals, phase, mode, nodes, warn)
            }
            Args::MostSpecific(formals1, actuals) => {
                let adjusted;
                let formals2: &[Type] = if method_varargs && phase.varargs() && !formals.is_empty()
                {
                    adjusted =
                        self.adjust_args(formals, method_varargs, formals1.len(), phase.varargs());
                    &adjusted
                } else {
                    formals
                };
                let ics = [ic];
                for (k, (f1, f2)) in formals1.iter().zip(formals2.iter()).enumerate() {
                    if matches!(f2, Type::Error) {
                        continue;
                    }
                    let cx = SpecificCx {
                        types: self,
                        ics: &ics,
                        lone_var: self.ecj
                            && ic.var_count() == 1
                            && formals2.iter().filter(|f| ic.free(f)).count() == 1,
                    };
                    let functional = match actuals.get(k) {
                        Some(ArgType::Deferred(d))
                            if cx.unrelated_functional_interfaces(f1, f2) =>
                        {
                            d.more_specific(&cx, f1, f2)
                        }
                        _ => None,
                    };
                    let ok = match functional {
                        Some(b) => b,
                        None if self.ecj
                            && !phase.varargs()
                            && ic.var_count() > 1
                            && self.wildcard_for_variable(f1, f2) =>
                        {
                            false
                        }
                        None => {
                            self.ecj
                                && (self.ecj_primitive_lower_bound(ic, f1, f2, formals1, formals2)
                                    || matches!(actuals.get(k), Some(ArgType::Call(_)))
                                        && f1.is_reference()
                                        && f2.is_primitive())
                                || self.is_subtype_in(f1, f2, false, &ics)
                                || self.ecj && !ic.free(f2) && self.is_checked_subtype(f1, f2)
                        }
                    };
                    if !ok {
                        return Err(MethodCheckError::ArgMismatch {
                            infer_vars: None,
                            arg: None,
                            detail: MethodCheckDetail::InconvertibleTypes {
                                found: f1.clone(),
                                req: f2.clone(),
                            },
                        });
                    }
                }
                if formals1.len() != formals2.len() {
                    return Err(MethodCheckError::ArityMismatch { infer_vars: None });
                }
                Ok(Vec::new())
            }
        }
    }

    fn ecj_primitive_lower_bound(
        &self,
        ic: &InferenceContext,
        f1: &Type,
        f2: &Type,
        formals1: &[Type],
        formals2: &[Type],
    ) -> bool {
        let Type::Infer(v) = f2 else {
            return false;
        };
        f1.is_primitive()
            && ic.owns(*v)
            && ic.inference_vars().len() == 1
            && ic
                .bounds_of(*v, BoundKind::Upper)
                .iter()
                .all(|b| self.is_object(b))
            && formals1.iter().zip(formals2).all(|(a, b)| {
                !crate::types::mentions(b, &mut |x| matches!(x, Type::Infer(w) if w == v))
                    || b.exact_eq(f2) && a.exact_eq(f1)
            })
    }

    fn infer_vars_for_diag(&self, ic: &InferenceContext) -> Option<Vec<Type>> {
        if ic.is_empty() {
            None
        } else {
            Some(
                ic.inference_vars()
                    .iter()
                    .map(|t| ic.as_origin_type(self, t))
                    .collect(),
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn actual_arguments_acceptable<'d>(
        &self,
        ic: &InferenceContext,
        actuals: &[ArgType<'d>],
        formals: &[Type],
        phase: Phase,
        mode: DeferredMode,
        nodes: &mut Vec<DeferredNode<'d>>,
        warn: &mut Warner,
    ) -> Result<Vec<Option<PolyRecord<'d>>>, MethodCheckError> {
        let use_varargs = phase.varargs();
        if !use_varargs && actuals.len() != formals.len() {
            return Err(MethodCheckError::ArityMismatch {
                infer_vars: self.infer_vars_for_diag(ic),
            });
        }
        fn push_poly<'d>(
            records: &mut Vec<Option<PolyRecord<'d>>>,
            count: &mut usize,
            record: Option<PolyRecord<'d>>,
        ) {
            if !records.is_empty() || record.is_some() {
                if records.is_empty() {
                    records.resize_with(*count, || None);
                }
                records.push(record);
            }
            *count += 1;
        }
        let mut records = Vec::new();
        let mut record_count = 0usize;
        let fixed = if use_varargs {
            formals.len().saturating_sub(1)
        } else {
            formals.len()
        };
        let mut i = 0;
        while i < actuals.len() && i < fixed {
            let r = self
                .check_arg(
                    ic,
                    &actuals[i],
                    &formals[i],
                    phase,
                    mode,
                    false,
                    nodes,
                    warn,
                )
                .map_err(|detail| MethodCheckError::ArgMismatch {
                    infer_vars: self.infer_vars_for_diag(ic),
                    detail,
                    arg: Some(i),
                })?;
            push_poly(&mut records, &mut record_count, r);
            i += 1;
        }
        if i < fixed {
            return Err(MethodCheckError::ArityMismatch {
                infer_vars: self.infer_vars_for_diag(ic),
            });
        }
        if use_varargs {
            let Some(last) = formals.last() else {
                return Err(MethodCheckError::ArityMismatch {
                    infer_vars: self.infer_vars_for_diag(ic),
                });
            };
            let elt = self.elemtype(last).unwrap_or(Type::Error);
            while i < actuals.len() {
                let r = self
                    .check_arg(ic, &actuals[i], &elt, phase, mode, true, nodes, warn)
                    .map_err(|detail| MethodCheckError::VarargsMismatch {
                        infer_vars: self.infer_vars_for_diag(ic),
                        detail,
                    })?;
                push_poly(&mut records, &mut record_count, r);
                i += 1;
            }
        }
        Ok(records)
    }

    #[allow(clippy::too_many_arguments)]
    fn check_arg<'d>(
        &self,
        ic: &InferenceContext,
        arg: &ArgType<'d>,
        formal: &Type,
        phase: Phase,
        mode: DeferredMode,
        varargs: bool,
        nodes: &mut Vec<DeferredNode<'d>>,
        warn: &mut Warner,
    ) -> Result<Option<PolyRecord<'d>>, MethodCheckDetail> {
        let strict = !phase.boxing();
        let ics = [ic];
        match arg {
            ArgType::Standalone(found) => {
                let same = found.exact_eq(formal);
                if same && !matches!(found, Type::Void) {
                    return Ok(None);
                }
                let u = if same || self.ecj && self.keeps_capture(found, formal) {
                    found.clone()
                } else {
                    self.cvar_upper_bound(found)
                };
                let captured = self.capture_opt(&u);
                let target = captured.as_ref().unwrap_or(&u);
                self.check_type(target, formal, strict, warn, &ics)?;
                Ok(None)
            }
            ArgType::Call(partial) => self
                .check_poly_call(partial, formal, strict, &ics, Some(nodes), mode, warn)
                .map(Some),
            ArgType::Deferred(d) => {
                let inferred =
                    self.ecj && strict && d.is_conditional() && !ic.inference_vars().is_empty();
                if inferred && formal.is_primitive() {
                    return Err(MethodCheckDetail::InconvertibleTypes {
                        found: formal.clone(),
                        req: formal.clone(),
                    });
                }
                let strict = strict && !inferred;
                let mut cx = ArgCheck {
                    types: self,
                    ics: &ics,
                    strict,
                    phase,
                    warn,
                    mode,
                };
                let stuck = d.stuck(&cx, formal);
                let queued = match mode {
                    DeferredMode::Partial
                    | DeferredMode::Check
                    | DeferredMode::CheckEager
                    | DeferredMode::Recovery => cx.is_free_any(std::slice::from_ref(formal)),
                    DeferredMode::Speculative => stuck.overload,
                };
                if !stuck.vars.is_empty() || queued {
                    nodes.push(DeferredNode {
                        arg: Rc::clone(d),
                        formal: formal.clone(),
                        varargs,
                        strict,
                        phase,
                        stuck: stuck.vars,
                        deps: stuck.deps,
                        overload: stuck.overload,
                        call: None,
                    });
                } else {
                    let mut pending = PendingNodes(std::mem::take(nodes));
                    let before = cx.warn.unchecked;
                    let checked = d.check(&mut cx, formal, &mut pending);
                    if self.ecj && ic.inference_vars().is_empty() {
                        cx.warn.unchecked = before;
                    }
                    *nodes = pending.0;
                    checked?;
                }
                Ok(None)
            }
        }
    }

    fn complete_deferred(
        &self,
        ic: &InferenceContext,
        mut nodes: Vec<DeferredNode<'_>>,
        mode: DeferredMode,
        warn: &mut Warner,
    ) -> Result<(), MethodCheckError> {
        let mode = match mode {
            DeferredMode::Partial => DeferredMode::Check,
            _ => mode,
        };
        let ics = [ic];
        if mode == DeferredMode::Speculative {
            for node in &nodes {
                let stuck = node.stuck.iter().any(|v| ic.instantiation(*v).is_none());
                let mut cx = ArgCheck {
                    types: self,
                    ics: &ics,
                    strict: node.strict,
                    phase: node.phase,
                    warn,
                    mode,
                };
                let formal = ic.as_inst_type(self, &node.formal);
                let foreign = crate::types::mentions(
                    &formal,
                    &mut |x| matches!(x, Type::Infer(v) if !ic.owns(*v)),
                );
                let checked = if stuck || foreign || node.arg.stuck(&cx, &node.formal).overload {
                    node.arg.check_structural(&mut cx, &node.formal)
                } else {
                    node.arg
                        .check(&mut cx, &formal, &mut PendingNodes::default())
                };
                checked.map_err(|d| self.deferred_failure(ic, node, d))?;
            }
            return Ok(());
        }
        while !nodes.is_empty() {
            let progress = self.complete_unstuck(ic, &mut nodes, mode, warn)?;
            if !progress {
                let pick = if nodes.len() > 1 {
                    let stuck: Vec<(&[InferVar], &[InferVar])> = nodes
                        .iter()
                        .map(|n| (n.stuck.as_slice(), n.deps.as_slice()))
                        .collect();
                    ic.pick_stuck(self, warn, &stuck)
                        .map_err(MethodCheckError::Inference)?
                } else {
                    0
                };
                let node = &nodes[pick];
                let vars: Vec<InferVar> = node
                    .stuck
                    .iter()
                    .copied()
                    .filter(|v| ic.owns(*v) && ic.instantiation(*v).is_none())
                    .collect();
                ic.solve_vars(self, &vars, warn)
                    .map_err(MethodCheckError::Inference)?;
                ic.next_stage();
                if vars.iter().any(|v| ic.instantiation(*v).is_none()) {
                    return Err(MethodCheckError::Inference(InferenceError::NoProgress));
                }
            }
        }
        Ok(())
    }

    fn check_type(
        &self,
        found: &Type,
        req: &Type,
        strict: bool,
        warn: &mut Warner,
        ics: &[&InferenceContext],
    ) -> Result<(), MethodCheckDetail> {
        if matches!(req, Type::Error) || (found.exact_eq(req) && !matches!(found, Type::Void)) {
            return Ok(());
        }
        let ok = !matches!(found, Type::Void)
            && if strict {
                self.is_subtype_unchecked_in(found, req, warn, ics)
            } else {
                self.is_convertible_in(found, req, warn, ics)
            };
        if ok {
            return Ok(());
        }
        let mut req_disp = req.clone();
        let mut found_disp = found.clone();
        for ic in ics {
            req_disp = ic.as_origin_type(self, &req_disp);
            found_disp = ic.as_origin_type(self, &found_disp);
        }
        if is_numeric(found) && is_numeric(req) {
            Err(MethodCheckDetail::PossibleLossOfPrecision {
                found: found_disp,
                req: req_disp,
            })
        } else {
            Err(MethodCheckDetail::InconvertibleTypes {
                found: found_disp,
                req: req_disp,
            })
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_poly_call<'d>(
        &self,
        partial: &Rc<PartialCall<'d>>,
        formal: &Type,
        strict: bool,
        outer: &[&InferenceContext],
        nodes: Option<&mut Vec<DeferredNode<'d>>>,
        mode: DeferredMode,
        warn: &mut Warner,
    ) -> Result<PolyRecord<'d>, MethodCheckDetail> {
        let partial = match partial.settled.get() {
            Some(settled) if matches!(mode, DeferredMode::Check | DeferredMode::CheckEager) => {
                settled
            }
            _ => partial,
        };
        let partial = match partial.erased.get() {
            Some(erased) if !warn.keeps_bounds => erased,
            kept => {
                warn.incorporated |= kept.is_some();
                partial
            }
        };
        let mut nested = partial.ic.duplicate();
        let recorded = mode != DeferredMode::Speculative;
        let mode = if self.ecj
            && !partial.nodes.is_empty()
            && !crate::types::mentions(formal, &mut |t| matches!(t, Type::Infer(_)))
        {
            DeferredMode::Check
        } else {
            mode
        };
        let ri = Ri::Arg {
            ics: outer,
            formal,
            strict,
        };
        let mut mt = partial.mt.clone();
        let mut pending = partial.nodes.clone();
        let returns_var = matches!(&mt.ret, Type::Infer(v) if nested.owns(*v));
        let isolated = !self.ecj;
        let mut own = Warner::new();
        own.keeps_bounds = warn.keeps_bounds;
        own.collects = warn.collects;
        let inner = match isolated {
            true => &mut own,
            false => &mut *warn,
        };
        if !partial.unchecked && self.primitive_return_target(&ri, &mt.ret, &nested) {
            self.complete_ready(&nested, &mut pending, mode, inner)
                .map_err(|e| e.into_detail(self))?;
            nested
                .do_incorporation(self, inner)
                .map_err(MethodCheckDetail::Inference)?;
        } else if !partial.unchecked
            && !pending.is_empty()
            && !(self.ecj && pending.iter().any(|n| !n.stuck.is_empty()))
            && (isolated || returns_var)
        {
            match mode {
                DeferredMode::Partial | DeferredMode::Check | DeferredMode::CheckEager => {
                    self.complete_before_return(&nested, &mut pending, mode, inner)
                }
                DeferredMode::Speculative | DeferredMode::Recovery => {
                    self.complete_ready(&nested, &mut pending, mode, inner)
                }
            }
            .map_err(|e| e.into_detail(self))?;
            nested
                .do_incorporation(self, inner)
                .map_err(MethodCheckDetail::Inference)?;
        }
        if isolated && mode == DeferredMode::Speculative && !pending.is_empty() {
            if partial.unchecked {
                self.complete_ready(&nested, &mut pending, mode, inner)
                    .map_err(|e| e.into_detail(self))?;
            }
            pending.clear();
        }
        let mut unchecked = partial.unchecked || own.has_non_silent_unchecked();
        if !unchecked {
            let should_propagate = self.should_propagate(&mt.ret, &ri, &nested);
            let mut unsolved_params = 0;
            let mut reduced = false;
            if should_propagate && !self.ecj && mode == DeferredMode::Speculative {
                nested.keep_reachable(&mt.ret, formal);
            } else if should_propagate && !self.ecj {
                let roots: Vec<InferVar> = pending
                    .iter()
                    .filter(|n| !n.stuck.is_empty())
                    .flat_map(|n| n.stuck.iter().chain(&n.deps).copied())
                    .collect();
                let formals: Vec<&Type> = pending.iter().map(|n| &n.formal).collect();
                let count = nested.var_count();
                nested = nested.minimize(self, &mt.ret, &roots, &formals);
                reduced = nested.var_count() < count;
                unsolved_params = nested.unsolved_params(&partial.ivars, &mt.params);
            }
            let new_ret = self
                .generate_return_constraints(&ri, &mt, &nested, Some(&partial.captured_ret))
                .map_err(MethodCheckDetail::Inference)?;
            if self.ecj && formal.is_primitive() {
                self.reduce_implicit_lambdas(&nested, &mt.ret, &mut pending, recorded, warn)
                    .map_err(|e| e.into_detail(self))?;
            }
            mt.ret = new_ret;
            if should_propagate {
                if let Some(o) = outer.first() {
                    nested.dup_to(o, mode == DeferredMode::Speculative && !self.ecj);
                    match nodes {
                        Some(n) => n.extend(pending.into_iter().map(|node| DeferredNode {
                            call: node.call.or_else(|| (!self.ecj).then(|| partial.clone())),
                            ..node
                        })),
                        None => complete_nested(self, o, pending, mode, warn)
                            .map_err(|e| e.into_detail(self))?,
                    }
                }
                let rec = PolyRecord::Propagated {
                    partial: partial.clone(),
                    mt,
                    nested: Rc::new(nested),
                    reduced,
                    unsolved_params,
                };
                if recorded && let (Some(key), Some(o)) = (partial.key.get(), outer.first()) {
                    o.record_nested(key, Arc::new(rec.detach()));
                }
                return Ok(rec);
            }
        }
        let inner = match isolated || partial.raw_branch {
            true => &mut own,
            false => &mut *warn,
        };
        complete_nested(self, &nested, pending, mode, inner).map_err(|e| e.into_detail(self))?;
        warn.waiting |= own.waiting;
        unchecked |= own.has_non_silent_unchecked();
        warn.incorporated |= own.incorporated;
        warn.varargs |= own.varargs;
        let mut solving = Warner::new();
        nested
            .solve(self, &mut solving)
            .map_err(MethodCheckDetail::Inference)?;
        if !self.ecj && matches!(mode, DeferredMode::Partial | DeferredMode::Check) {
            unchecked |= solving.has_non_silent_unchecked();
        }
        let insts = nested.instantiations();
        let (inst_from, inst_to) = &insts;
        let apply = |t: &Type| {
            if inst_from.is_empty() {
                t.clone()
            } else {
                self.subst(t, inst_from, inst_to)
            }
        };
        let inferred_ret = apply(&mt.ret);
        let ret = if partial.raw_argument && crate::types::contains_infer(formal) {
            self.erasure(&partial.return_type(self))
        } else if unchecked {
            self.erasure(&inferred_ret)
        } else {
            inferred_ret.clone()
        };
        let ret = self.cached_capture(Some(&partial.captured_ret), &ret);
        let kept = warn.keeps_bounds && !warn.unchecked;
        self.check_type(&ret, formal, strict, warn, outer)?;
        if kept && warn.unchecked {
            warn.leave_unchecked();
        }
        let inferred = MethodType {
            tvars: Box::new([]),
            bounds: None,
            params: mt.params.iter().map(&apply).collect(),
            ret: inferred_ret,
            throws: mt.throws.iter().map(&apply).collect(),
        };
        let mut method_type = inferred.clone();
        if unchecked {
            method_type.ret = ret;
            method_type.throws = method_type.throws.iter().map(|t| self.erasure(t)).collect();
        }
        let instantiated = Instantiated {
            method: partial.method,
            method_type,
            inferred,
            type_args: partial
                .ivars
                .iter()
                .map(|&v| nested.instantiation(v).unwrap_or(Type::Infer(v)))
                .collect(),
            unchecked,
            varargs: partial.varargs,
            poly_args: partial
                .poly
                .iter()
                .map(|r| {
                    r.as_ref().map(|r| PolyInstantiation {
                        instantiated: Box::new(self.finish_poly(r, &nested, &insts)),
                    })
                })
                .collect(),
            nested: self.finish_records(&nested),
            captured_ret: partial.captured_ret.borrow().clone(),
            phase: partial.phase,
            logged_target: None,
            propagated: false,
            unsolved_params: 0,
        };
        if recorded && let (Some(key), Some(o)) = (partial.key.get(), outer.first()) {
            o.record_nested(key, Arc::new(NestedPoly::Solved(instantiated.clone())));
        }
        Ok(PolyRecord::Solved(instantiated))
    }

    pub fn adjust_args(
        &self,
        args: &[Type],
        varargs_method: bool,
        length: usize,
        allow_varargs: bool,
    ) -> Vec<Type> {
        if varargs_method && allow_varargs && !args.is_empty() {
            let mut out = args.to_vec();
            let last = out.pop().unwrap_or(Type::Error);
            let elem = self.elemtype(&last).unwrap_or(Type::Error);
            out.push(elem.clone());
            while out.len() < length {
                out.push(elem.clone());
            }
            out
        } else {
            args.to_vec()
        }
    }

    fn finish<'d>(&self, raw: Raw<'d>, sig: &CallSig<'_>, phase: Phase) -> Instantiation<'d> {
        match raw {
            Raw::Partial(p) => Instantiation::Partial(p),
            Raw::Applicable(mt) => {
                let inferred = mt.clone();
                Instantiation::Done(Box::new(Instantiated {
                    method: sig.method,
                    method_type: mt,
                    inferred,
                    type_args: Vec::new(),
                    unchecked: false,
                    varargs: phase.varargs() && sig.varargs,
                    poly_args: Vec::new(),
                    nested: None,
                    captured_ret: None,
                    phase,
                    logged_target: None,
                    propagated: false,
                    unsolved_params: 0,
                }))
            }
            Raw::Done {
                mut mt,
                type_args,
                poly,
                unchecked,
                nested,
            } => {
                let inferred = mt.clone();
                if unchecked {
                    mt.ret = self.erasure(&mt.ret);
                    mt.throws = mt.throws.iter().map(|t| self.erasure(t)).collect();
                }
                let empty = InferenceContext::new(self);
                Instantiation::Done(Box::new(Instantiated {
                    method: sig.method,
                    method_type: mt,
                    inferred,
                    type_args,
                    unchecked,
                    varargs: phase.varargs() && sig.varargs,
                    poly_args: poly
                        .iter()
                        .map(|r| {
                            r.as_ref().map(|r| PolyInstantiation {
                                instantiated: Box::new(self.finish_poly(
                                    r,
                                    &empty,
                                    &empty.instantiations(),
                                )),
                            })
                        })
                        .collect(),
                    nested,
                    captured_ret: None,
                    phase,
                    logged_target: None,
                    propagated: false,
                    unsolved_params: 0,
                }))
            }
            Raw::Propagated {
                mt,
                ivars,
                ic,
                poly,
                nodes,
            } => Instantiation::Partial(Rc::new(PartialCall {
                method: sig.method,
                mt,
                ivars,
                ic,
                unchecked: false,
                raw_branch: false,
                raw_argument: false,
                erased: OnceCell::new(),
                settled: OnceCell::new(),
                varargs: phase.varargs() && sig.varargs,
                phase,
                poly,
                nodes,
                standalone: Vec::new(),
                captured_ret: Default::default(),
                key: Default::default(),
            })),
        }
    }

    pub fn check_method<'d>(
        &self,
        site: &Type,
        method: MethodId,
        args: &[ArgType<'d>],
        type_args: Option<&[Type]>,
        phase: Phase,
        target: Target,
    ) -> Result<Instantiation<'d>, MethodCheckError> {
        let sig = self
            .call_sig(site, method)
            .ok_or(MethodCheckError::ArityMismatch { infer_vars: None })?;
        self.check_signature(&sig, args, type_args, phase, target)
    }

    fn check_signature<'d>(
        &self,
        sig: &CallSig<'_>,
        args: &[ArgType<'d>],
        type_args: Option<&[Type]>,
        phase: Phase,
        target: Target,
    ) -> Result<Instantiation<'d>, MethodCheckError> {
        let checked = self.check_arguments(sig, args, type_args, phase, target)?;
        if let Instantiation::Partial(partial) = &checked
            && let Some(args) = self.settled_args(args)
            && let Ok(Instantiation::Partial(settled)) =
                self.check_arguments(sig, &args, type_args, phase, target)
        {
            let _ = partial.settled.set(settled);
        }
        Ok(checked)
    }

    fn check_arguments<'d>(
        &self,
        sig: &CallSig<'_>,
        args: &[ArgType<'d>],
        type_args: Option<&[Type]>,
        phase: Phase,
        target: Target,
    ) -> Result<Instantiation<'d>, MethodCheckError> {
        let mut warn = Warner::new();
        warn.keeps_bounds = self.ecj
            && (matches!(target, Target::Assign(_) | Target::AnyPoly)
                || matches!(target, Target::None) && Self::returns_own_variable(sig))
            && type_args.is_none()
            && crate::types::mentions(
                &sig.ret,
                &mut |t| matches!(t, Type::TypeVar(v) if sig.tvars.contains(v)),
            );
        let args = Args::Actual(args);
        let mut raw = self.raw_instantiate(sig, args, type_args, phase, target.into(), &mut warn);
        if raw.is_err() && warn.waiting {
            let mut collecting = Warner::new();
            collecting.keeps_bounds = warn.keeps_bounds;
            collecting.collects = true;
            let ri = target.into();
            let checked = self.raw_instantiate(sig, args, type_args, phase, ri, &mut collecting);
            if checked.is_ok() {
                raw = checked;
                warn = collecting;
            }
        }
        if self.ecj
            && warn.erases_result
            && matches!(target, Target::None | Target::Assign(_))
            && let Ok(Raw::Done { mt, .. }) = &mut raw
            && !sig
                .method
                .and_then(|m| self.model.method(m))
                .is_some_and(|m| m.is_constructor())
        {
            mt.ret = self.erasure(&mt.ret);
        }
        if !warn.incorporated {
            return Ok(self.finish(raw?, sig, phase));
        }
        let ri = target.into();
        let erased = || self.raw_instantiate(sig, args, type_args, phase, ri, &mut Warner::new());
        let raw = match raw {
            Ok(Raw::Partial(kept)) => {
                if !kept.returns_raw_type(self)
                    && let Ok(Raw::Partial(partial)) = erased()
                {
                    let _ = kept.erased.set(partial);
                }
                Raw::Partial(kept)
            }
            Ok(raw)
                if matches!(target, Target::None)
                    && !matches!(&raw, Raw::Done { mt, .. } if self.is_raw(&mt.ret)) =>
            {
                erased()?
            }
            Ok(raw) => raw,
            Err(_) => erased()?,
        };
        Ok(self.finish(raw, sig, phase))
    }

    fn returns_own_variable(sig: &CallSig<'_>) -> bool {
        matches!(&sig.ret, Type::TypeVar(v) if sig.tvars.contains(v))
    }

    fn has_unchecked_bound(&self, sig: &CallSig<'_>, type_args: &[Type]) -> bool {
        let method = sig.method.and_then(|m| self.model.method(m));
        if method.is_some_and(|m| m.is_constructor()) {
            return false;
        }
        let mut from = sig.member_from().to_vec();
        from.extend(sig.tvars.iter().map(|&v| Type::TypeVar(v)));
        let mut to = sig.to.clone();
        to.extend_from_slice(type_args);
        sig.tvars.iter().zip(type_args).any(|(&v, arg)| {
            self.subst_type_var_bounds(v, &from, &to).iter().any(|b| {
                let mut warn = Warner::new();
                self.is_subtype_unchecked(arg, b, &mut warn) && warn.unchecked
            })
        })
    }

    pub fn check_diamond<'d>(
        &self,
        class: ClassId,
        outer: Option<&Type>,
        ctor: MethodId,
        args: &[ArgType<'d>],
        phase: Phase,
        target: Target,
    ) -> Result<Instantiation<'d>, MethodCheckError> {
        let sig = self
            .diamond_sig(class, ctor, outer)
            .ok_or(MethodCheckError::ArityMismatch { infer_vars: None })?;
        self.check_signature(&sig, args, None, phase, target)
    }

    pub fn is_applicable(
        &self,
        site: &Type,
        method: MethodId,
        args: &[ArgType],
        type_args: Option<&[Type]>,
        phase: Phase,
    ) -> Result<MethodType, MethodCheckError> {
        let sig = self
            .call_sig(site, method)
            .ok_or(MethodCheckError::ArityMismatch { infer_vars: None })?;
        let mut warn = Warner::new();
        match self.raw_instantiate(
            &sig,
            Args::Actual(args),
            type_args,
            phase,
            Ri::Applicability,
            &mut warn,
        )? {
            Raw::Applicable(mt) | Raw::Done { mt, .. } | Raw::Propagated { mt, .. } => Ok(mt),
            Raw::Partial(p) => Ok(p.mt.clone()),
        }
    }

    fn mentions_unresolved_class(&self, ty: &Type) -> bool {
        match ty {
            Type::Error => true,
            Type::Class(c) => {
                (matches!(self.model.source(c.class), ClassSource::Missing)
                    && !self
                        .model
                        .source_requested(self.model.class_name(c.class).as_str()))
                    || c.args.iter().any(|a| self.mentions_unresolved_class(a))
                    || c.outer
                        .as_ref()
                        .is_some_and(|o| self.mentions_unresolved_class(o))
            }
            Type::Array(e) => self.mentions_unresolved_class(e),
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) | Wildcard::Super(b) => self.mentions_unresolved_class(b),
                Wildcard::Unbounded => false,
            },
            Type::Intersection(i) => i
                .components
                .iter()
                .any(|c| self.mentions_unresolved_class(c)),
            Type::Captured(c) => {
                self.mentions_unresolved_class(&c.lower)
                    || match &c.wildcard {
                        Wildcard::Extends(b) | Wildcard::Super(b) => {
                            self.mentions_unresolved_class(b)
                        }
                        Wildcard::Unbounded => false,
                    }
            }
            _ => false,
        }
    }

    pub fn infer_type_args(
        &self,
        tvars: &[TypeVarId],
        formals: &[Type],
        ret: &Type,
        actuals: &[Type],
        expected: Option<&Type>,
    ) -> Option<Vec<Type>> {
        let sig = CallSig {
            method: None,
            tvars: Cow::Borrowed(tvars),
            params: Cow::Borrowed(formals),
            ret: ret.clone(),
            throws: Cow::Borrowed(&[]),
            from: None,
            to: Vec::new(),
            varargs: false,
        };
        let args: Vec<ArgType> = actuals.iter().cloned().map(ArgType::Standalone).collect();
        let target = match expected {
            Some(t) => Ri::Assign(t),
            None => Ri::None,
        };
        for phase in [Phase::Basic, Phase::Box] {
            let mut warn = Warner::new();
            if let Ok(Raw::Done { type_args, .. }) =
                self.raw_instantiate(&sig, Args::Actual(&args), None, phase, target, &mut warn)
            {
                return Some(type_args);
            }
        }
        None
    }

    pub fn resolve_method(
        &self,
        site: &Type,
        candidates: &[MethodId],
        args: &[ArgType],
        type_args: Option<&[Type]>,
    ) -> Resolution {
        self.resolve_viable_method(site, candidates, candidates, args, type_args)
    }

    pub fn resolve_viable_method(
        &self,
        site: &Type,
        scope: &[MethodId],
        viable: &[MethodId],
        args: &[ArgType],
        type_args: Option<&[Type]>,
    ) -> Resolution {
        let sigs: Vec<Option<CallSig<'_>>> =
            viable.iter().map(|&m| self.call_sig(site, m)).collect();
        self.resolve_sigs(site, scope, viable, &sigs, args, type_args)
    }

    pub fn resolve_diamond(
        &self,
        class: ClassId,
        outer: Option<&Type>,
        ctors: &[MethodId],
        args: &[ArgType],
    ) -> Resolution {
        let sigs: Vec<Option<CallSig<'_>>> = ctors
            .iter()
            .map(|&m| self.diamond_sig(class, m, outer))
            .collect();
        let site = self.declared_type(class);
        self.resolve_sigs(&site, ctors, ctors, &sigs, args, None)
    }

    fn resolve_sigs(
        &self,
        site: &Type,
        scope: &[MethodId],
        candidates: &[MethodId],
        sigs: &[Option<CallSig<'_>>],
        args: &[ArgType],
        type_args: Option<&[Type]>,
    ) -> Resolution {
        let resolution = self.resolve_sigs_with(site, scope, candidates, sigs, args, type_args);
        if !self.ecj
            || candidates.len() < 2
            || !matches!(
                resolution.selection,
                Selection::Found(_) | Selection::Ambiguous(_)
            )
        {
            return resolution;
        }
        let applicable = |c: &&Candidate| {
            c.phase == resolution.phase && matches!(c.outcome, CandidateOutcome::Applicable(_))
        };
        if resolution.candidates.iter().filter(applicable).count() < 2 {
            return resolution;
        }
        let Some(args) = self.erase_raw_calls(args) else {
            return resolution;
        };
        let erased = self.resolve_sigs_with(site, scope, candidates, sigs, &args, type_args);
        match erased.selection {
            Selection::Found(_) => erased,
            _ => resolution,
        }
    }

    fn settled_args<'d>(&self, args: &[ArgType<'d>]) -> Option<Vec<ArgType<'d>>> {
        let settled = |a: &ArgType<'d>| match a {
            ArgType::Call(p) => p.settled.get().cloned().map(ArgType::Call),
            ArgType::Deferred(d) => d.settled(),
            ArgType::Standalone(_) => None,
        };
        let any = !self.ecj && args.iter().any(|a| settled(a).is_some());
        any.then(|| {
            args.iter()
                .map(|a| settled(a).unwrap_or_else(|| a.clone()))
                .collect()
        })
    }

    fn erase_raw_calls<'d>(&self, args: &[ArgType<'d>]) -> Option<Vec<ArgType<'d>>> {
        let raw = |p: &PartialCall<'d>| {
            !p.unchecked
                && p.nodes.iter().any(|n| {
                    n.stuck.is_empty() && !n.overload && n.arg.ecj_raw_call(self, &n.formal)
                })
        };
        let any = args.iter().any(|a| matches!(a, ArgType::Call(p) if raw(p)));
        any.then(|| {
            args.iter()
                .map(|a| match a {
                    ArgType::Call(p) if raw(p) => ArgType::Call(Rc::new(PartialCall {
                        method: p.method,
                        mt: p.mt.clone(),
                        ivars: p.ivars.clone(),
                        ic: p.ic.duplicate(),
                        unchecked: true,
                        raw_branch: true,
                        raw_argument: false,
                        erased: OnceCell::new(),
                        settled: OnceCell::new(),
                        varargs: p.varargs,
                        phase: p.phase,
                        poly: p.poly.clone(),
                        nodes: p.nodes.clone(),
                        standalone: p.standalone.clone(),
                        captured_ret: Default::default(),
                        key: p.key.clone(),
                    })),
                    _ => a.clone(),
                })
                .collect()
        })
    }

    fn resolve_sigs_with(
        &self,
        site: &Type,
        scope: &[MethodId],
        candidates: &[MethodId],
        sigs: &[Option<CallSig<'_>>],
        args: &[ArgType],
        type_args: Option<&[Type]>,
    ) -> Resolution {
        let mut records = Vec::with_capacity(candidates.len());
        let mut prev = Best::Absent;
        let mut prev_phase = Phase::Basic;
        let mut applicable = Vec::with_capacity(candidates.len());
        for phase in Phase::ALL {
            let mut inapplicable = 0usize;
            applicable.clear();
            for (i, &m) in candidates.iter().enumerate() {
                let Some(sig) = &sigs[i] else {
                    continue;
                };
                if phase.varargs() && !sig.varargs {
                    continue;
                }
                let mut warn = Warner::new();
                match self.raw_instantiate(
                    sig,
                    Args::Actual(args),
                    type_args,
                    phase,
                    Ri::ApplicabilityCheck,
                    &mut warn,
                ) {
                    Err(e) => {
                        records.push(Candidate {
                            phase,
                            method: m,
                            outcome: CandidateOutcome::Inapplicable(e),
                        });
                        inapplicable += 1;
                    }
                    Ok(raw) => {
                        let mt = match raw {
                            Raw::Applicable(mt)
                            | Raw::Done { mt, .. }
                            | Raw::Propagated { mt, .. } => mt,
                            Raw::Partial(p) => p.mt.clone(),
                        };
                        records.push(Candidate {
                            phase,
                            method: m,
                            outcome: CandidateOutcome::Applicable(mt),
                        });
                        applicable.push(m);
                    }
                }
            }
            let mut best = match inapplicable {
                0 => Best::Absent,
                1 => Best::WrongMth,
                _ => Best::WrongMths,
            };
            sort_scope_order(scope, &mut applicable);
            for m in applicable.iter().copied() {
                best = if best.is_error() {
                    Best::Found(m)
                } else {
                    self.most_specific(args, m, &best, site, sigs, candidates, phase)
                };
            }
            if self.ecj && phase.varargs() && applicable.len() > 1 {
                let sig = |m| sigs[candidates.iter().position(|c| *c == m)?].as_ref();
                let beats = |m, k| {
                    let (Some(s1), Some(s2)) = (sig(m), sig(k)) else {
                        return false;
                    };
                    m == k || self.signature_more_specific(args, s1, s2, phase)
                };
                let winners: Vec<(MethodId, &CallSig<'_>)> = applicable
                    .iter()
                    .filter(|&&m| applicable.iter().all(|&k| beats(m, k)))
                    .filter_map(|&m| Some((m, sig(m)?)))
                    .collect();
                let found = match winners[..] {
                    [(only, _)] => Some(only),
                    _ => {
                        let params = |sig: &CallSig<'_>| {
                            self.subst_all(sig.params.as_ref(), sig.member_from(), &sig.to)
                        };
                        let winners: Vec<_> =
                            winners.iter().map(|&(m, sig)| (m, params(sig))).collect();
                        self.ecj_inherited_winner(&winners)
                    }
                };
                let abstracts = winners.iter().any(|&(m, _)| self.is_abstract(m));
                match found {
                    Some(m) => best = Best::Found(m),
                    None if !abstracts => best = Best::Ambiguous(applicable.clone()),
                    None => {}
                }
            }
            let merged = if phase.varargs() {
                if !best.is_error() {
                    best
                } else {
                    match (&prev, &best) {
                        (Best::WrongMth | Best::WrongMths, Best::WrongMth) => {
                            if prev == Best::WrongMths {
                                prev.clone()
                            } else {
                                best
                            }
                        }
                        (Best::WrongMth | Best::WrongMths, Best::Absent) => prev.clone(),
                        (Best::WrongMth | Best::WrongMths, _) => best,
                        _ => prev.clone(),
                    }
                }
            } else {
                best
            };
            let varargs_mismatch = phase.varargs()
                && records.iter().any(|c| {
                    c.phase == phase
                        && matches!(
                            c.outcome,
                            CandidateOutcome::Inapplicable(
                                MethodCheckError::VarargsMismatch { .. }
                            )
                        )
                });
            let used_phase =
                if phase.varargs() && !varargs_mismatch && merged == prev && merged.is_error() {
                    prev_phase
                } else {
                    phase
                };
            prev = merged;
            prev_phase = used_phase;
            if !prev.is_error() {
                break;
            }
        }
        let selection = match prev {
            Best::Found(m) => Selection::Found(m),
            Best::Ambiguous(v) => {
                let ordered: Vec<MethodId> = v.into_iter().rev().collect();
                match self.merged_abstract(&ordered, site) {
                    Some(m) => Selection::Found(m),
                    None => Selection::Ambiguous(ordered),
                }
            }
            Best::Absent => Selection::NotFound,
            Best::WrongMth | Best::WrongMths => {
                let mut v: Vec<MethodId> = Vec::new();
                let all = !self.ecj && prev == Best::WrongMths;
                for c in records.iter().filter(|c| all || c.phase == prev_phase) {
                    if !v.contains(&c.method) {
                        v.push(c.method);
                    }
                }
                sort_scope_order(scope, &mut v);
                v.reverse();
                Selection::Inapplicable(v)
            }
        };
        Resolution {
            selection,
            phase: prev_phase,
            candidates: records,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn most_specific(
        &self,
        args: &[ArgType],
        m1: MethodId,
        m2: &Best,
        site: &Type,
        sigs: &[Option<CallSig<'_>>],
        candidates: &[MethodId],
        phase: Phase,
    ) -> Best {
        match m2 {
            Best::Found(m2) => {
                self.most_specific_pair(args, m1, *m2, site, sigs, candidates, phase)
            }
            Best::Ambiguous(list) => {
                let mut m1_more = true;
                let mut all_more = true;
                for &s in list {
                    let r = self.most_specific_pair(args, m1, s, site, sigs, candidates, phase);
                    m1_more &= r == Best::Found(m1);
                    all_more &= r == Best::Found(s);
                }
                if m1_more {
                    return Best::Found(m1);
                }
                let mut list = list.clone();
                if !all_more && !list.contains(&m1) {
                    list.insert(0, m1);
                }
                Best::Ambiguous(list)
            }
            other => other.clone(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn most_specific_pair(
        &self,
        args: &[ArgType],
        m1: MethodId,
        m2: MethodId,
        site: &Type,
        sigs: &[Option<CallSig<'_>>],
        candidates: &[MethodId],
        phase: Phase,
    ) -> Best {
        if m1 == m2 {
            return Best::Found(m1);
        }
        let (Some(i1), Some(i2)) = (
            candidates.iter().position(|&c| c == m1),
            candidates.iter().position(|&c| c == m2),
        ) else {
            return Best::Ambiguous(vec![m2, m1]);
        };
        let (Some(s1), Some(s2)) = (sigs[i1].as_ref(), sigs[i2].as_ref()) else {
            return Best::Ambiguous(vec![m2, m1]);
        };
        let ambiguity = || {
            let c1 = self.method_flags(m1).contains(Flags::CLASH);
            let c2 = self.method_flags(m2).contains(Flags::CLASH);
            if c1 || c2 {
                Best::Found(if c1 { m2 } else { m1 })
            } else {
                Best::Ambiguous(vec![m2, m1])
            }
        };
        let more = |a, b| {
            self.signature_more_specific(args, a, b, phase)
                || self.ecj && self.ecj_poly_more_specific(args, a, b, phase)
        };
        let m1_more = more(s1, s2);
        let m2_more = more(s2, s1);
        if m1_more && m2_more {
            let mt1 = self.method_type(site, m1);
            let mt2 = self.method_type(site, m2);
            let f1 = self.method_flags(m1);
            let f2 = self.method_flags(m2);
            if self.ecj
                && m1.class != m2.class
                && !f1.contains(Flags::ABSTRACT)
                && !f2.contains(Flags::ABSTRACT)
            {
                let mut both = [(m1, mt1.params.to_vec()), (m2, mt2.params.to_vec())];
                if i2 < i1 {
                    both.swap(0, 1);
                }
                if let Some(winner) = self.ecj_inherited_winner(&both) {
                    return Best::Found(winner);
                }
            }
            let one_abstract = f1.contains(Flags::ABSTRACT) != f2.contains(Flags::ABSTRACT);
            if !(self.ecj && one_abstract) && !self.override_equivalent(&mt1, &mt2) {
                return ambiguity();
            }
            let f1 = self.method_flags(m1);
            let f2 = self.method_flags(m2);
            if f1.contains(Flags::BRIDGE) != f2.contains(Flags::BRIDGE) {
                return Best::Found(if f1.contains(Flags::BRIDGE) { m2 } else { m1 });
            }
            if self.ecj && m1.class == m2.class {
                return ambiguity();
            }
            if m1.class != m2.class {
                let t1 = self.declared_type(m1.class);
                let t2 = self.declared_type(m2.class);
                if self.as_super(&t1, m2.class).is_some()
                    && (!self.is_interface(m1.class) || self.is_interface(m2.class))
                    && self.overrides(m1, m2, m1.class, false)
                {
                    return Best::Found(m1);
                }
                if self.as_super(&t2, m1.class).is_some()
                    && (!self.is_interface(m2.class) || self.is_interface(m1.class))
                    && self.overrides(m2, m1, m2.class, false)
                {
                    return Best::Found(m2);
                }
            }
            let abstractish = |flags: Flags| {
                flags.contains(Flags::ABSTRACT) || (!self.ecj && flags.contains(Flags::DEFAULT))
            };
            let a1 = abstractish(f1);
            let a2 = abstractish(f2);
            if self.ecj
                && a1
                && a2
                && let Some(merged) = self.merged_abstract(&[m1, m2], site)
            {
                return Best::Found(merged);
            }
            if self.ecj && a1 != a2 {
                let (required, provided, first) = match a1 {
                    true => (m1, m2, i1 < i2),
                    false => (m2, m1, i2 < i1),
                };
                let ret = |m| self.method_type(site, m).ret.clone();
                let kept = first
                    && self.method_flags(provided).contains(Flags::DEFAULT)
                    && self.ecj_same_inherited_params(site, required, provided)
                    && self.ecj_return_fits(&ret(required), &ret(provided));
                return Best::Found(if kept { required } else { provided });
            }
            let d1 = f1.contains(Flags::DEFAULT);
            if self.ecj && !a1 && !a2 && d1 != f2.contains(Flags::DEFAULT) {
                return Best::Found(if d1 { m2 } else { m1 });
            }
            if a1 && !a2 {
                return Best::Found(m2);
            }
            if a2 && !a1 {
                return Best::Found(m1);
            }
            return ambiguity();
        }
        if m1_more {
            return Best::Found(m1);
        }
        if m2_more {
            return Best::Found(m2);
        }
        ambiguity()
    }

    pub fn ambiguous_methods(
        &self,
        site: &Type,
        name: Symbol,
        args: &[ArgType],
        type_args: Option<&[Type]>,
        usable: &dyn Fn(MethodId) -> bool,
    ) -> Option<(MethodId, MethodId)> {
        let site = self.skip_type_vars(site);
        let (scopes, classes) = self.lookup_scopes(&site);
        for phase in Phase::ALL {
            let mut ids = Vec::new();
            let mut sigs = Vec::new();
            let mut best = Best::Absent;
            let mut concrete = None;
            for (depth, &scope) in scopes.iter().enumerate() {
                if depth == classes
                    && let Best::Found(m) = best
                    && !self.abstract_or_default(m)
                {
                    concrete = Some(m);
                }
                let info = self.model.complete(scope).ok()?;
                for (index, method) in info.methods.iter().enumerate().rev() {
                    let m = MethodId {
                        class: scope,
                        index: index as u32,
                    };
                    if method.name != name
                        || method.flags.contains(Flags::SYNTHETIC)
                        || phase.varargs() && !method.is_varargs()
                        || ids.contains(&m)
                        || !usable(m)
                    {
                        continue;
                    }
                    let Some(sig) = self.call_sig(&site, m) else {
                        continue;
                    };
                    let mut warn = Warner::new();
                    if self
                        .raw_instantiate(
                            &sig,
                            Args::Actual(args),
                            type_args,
                            phase,
                            Ri::ApplicabilityCheck,
                            &mut warn,
                        )
                        .is_err()
                    {
                        continue;
                    }
                    ids.push(m);
                    sigs.push(Some(sig));
                    let pair = |s| self.cited_pair(args, m, s, &site, &sigs, &ids, phase);
                    best = match best {
                        Best::Found(s) => pair(s),
                        Best::Ambiguous(mut list) => {
                            let picks: Vec<Best> = list.iter().map(|&s| pair(s)).collect();
                            if picks.iter().all(|r| *r == Best::Found(m)) {
                                Best::Found(m)
                            } else {
                                if !picks.iter().zip(&list).all(|(r, &s)| *r == Best::Found(s)) {
                                    list.insert(0, m);
                                }
                                Best::Ambiguous(list)
                            }
                        }
                        _ => Best::Found(m),
                    };
                }
                if let (Some(c), Best::Found(m)) = (concrete, &best)
                    && c != *m
                    && let (Some(ct), Some(mt)) =
                        (self.declared_method_type(c), self.declared_method_type(*m))
                    && self.is_sub_signature(&ct, &mt)
                {
                    best = Best::Found(c);
                }
            }
            match best {
                Best::Ambiguous(list) => {
                    let mut cited = list.iter().rev();
                    return Some((*cited.next()?, *cited.next()?));
                }
                Best::Found(_) => return None,
                _ => {}
            }
        }
        None
    }

    fn lookup_scopes(&self, site: &Type) -> (Vec<ClassId>, usize) {
        let interface = |t: &Type| t.class_id().is_some_and(|c| self.is_interface(c));
        let interface_site = match site {
            Type::Intersection(i) => i.components.iter().all(interface),
            _ => interface(site),
        };
        let mut scopes = Vec::new();
        let mut inherited: [Vec<Type>; 2] = Default::default();
        let mut concrete = false;
        let mut current = Some(site.clone());
        while let Some(t) = current {
            if let Some(c) = t.class_id() {
                if scopes.contains(&c) {
                    break;
                }
                scopes.push(c);
                concrete |= self.model.complete(c).is_ok_and(|info| {
                    !info.flags.intersects(Flags(
                        Flags::ABSTRACT.0 | Flags::INTERFACE.0 | Flags::ENUM.0,
                    ))
                });
            }
            let found = &mut inherited[usize::from(concrete)];
            for i in self.interfaces(&t) {
                for s in self.closure(&i).iter().filter(|s| interface(s)) {
                    if !found.iter().any(|f| f.class_id() == s.class_id()) {
                        found.push(s.clone());
                    }
                }
            }
            current = self
                .supertype(&t)
                .filter(|_| !interface_site)
                .map(|s| self.skip_type_vars(&s));
        }
        let classes = scopes.len();
        for (concrete, mut found) in [false, true].into_iter().zip(inherited) {
            found.sort_by(|a, b| self.precedes(b, a).cmp(&self.precedes(a, b)));
            scopes.extend(found.iter().filter_map(Type::class_id).filter(|&c| {
                !concrete
                    || self
                        .model
                        .complete(c)
                        .is_ok_and(|i| i.methods.iter().any(|m| m.flags.contains(Flags::DEFAULT)))
            }));
        }
        if interface_site {
            scopes.push(self.syms.object);
        }
        (scopes, classes)
    }

    pub fn redeclared_object_method(&self, site: ClassId, method: MethodId) -> Option<MethodId> {
        let name = self.model.method(method)?.name;
        let (scopes, _) = self.lookup_scopes(&self.declared_type(site));
        let redeclared = |class| {
            let declared = self.model.declared_methods(class, name.as_str()).ok()?;
            declared
                .into_iter()
                .find(|&m| m != method && self.overridden_object_method(class, m) == Some(method))
        };
        let mut found = scopes.into_iter().filter_map(redeclared);
        let first = found.next()?;
        (self.ecj || found.all(|m| self.is_subclass(first.class, m.class))).then_some(first)
    }

    fn is_abstract(&self, m: MethodId) -> bool {
        self.method_flags(m).contains(Flags::ABSTRACT)
    }

    pub fn ecj_inherited_winner(&self, winners: &[(MethodId, Vec<Type>)]) -> Option<MethodId> {
        'next: for (current, params) in winners {
            let current = *current;
            if self.is_abstract(current) {
                continue;
            }
            let own = self.declared_type(current.class);
            let info = self.model.method(current)?;
            let checked = !info.type_params.is_empty() || !exact_slice_eq(params, &info.params);
            for &(next, _) in winners.iter().filter(|(m, _)| *m != current) {
                if next.class == current.class {
                    return None;
                }
                if self.abstract_or_default(next) {
                    continue;
                }
                if self.as_super(&own, next.class).is_none() {
                    continue 'next;
                }
                let inherited = || self.method_type(&own, next);
                if checked && !self.is_sub_signature(&self.method_type(&own, current), &inherited())
                {
                    continue 'next;
                }
            }
            return Some(current);
        }
        None
    }

    fn abstract_or_default(&self, m: MethodId) -> bool {
        self.method_flags(m)
            .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
    }

    #[allow(clippy::too_many_arguments)]
    fn cited_pair(
        &self,
        args: &[ArgType],
        m1: MethodId,
        m2: MethodId,
        site: &Type,
        sigs: &[Option<CallSig<'_>>],
        candidates: &[MethodId],
        phase: Phase,
    ) -> Best {
        let best = self.most_specific_pair(args, m1, m2, site, sigs, candidates, phase);
        let merged = best == Best::Found(m2)
            && m1 != m2
            && self.abstract_or_default(m1)
            && self.abstract_or_default(m2)
            && self.same_erased_params(m1, m2)
            && self.override_equivalent(&self.method_type(site, m1), &self.method_type(site, m2))
            && !(self.is_subclass(m2.class, m1.class) && self.overrides(m2, m1, m2.class, false));
        if merged {
            Best::Ambiguous(vec![m2, m1])
        } else {
            best
        }
    }

    pub(crate) fn same_erased_params(&self, m1: MethodId, m2: MethodId) -> bool {
        let (Some(i1), Some(i2)) = (self.model.method(m1), self.model.method(m2)) else {
            return true;
        };
        i1.params.len() == i2.params.len()
            && i1.params.iter().zip(i2.params.iter()).all(|(a, b)| {
                let ea = self.erasure(a);
                let eb = self.erasure(b);
                ea.exact_eq(&eb)
            })
    }

    fn ecj_return_fits(&self, ret: &Type, other: &Type) -> bool {
        self.is_same_type(ret, other)
            || !ret.is_primitive()
                && !other.is_primitive()
                && !matches!((ret, other), (Type::Void, _) | (_, Type::Void))
                && self.is_subtype_unchecked(ret, other, &mut Warner::new())
    }

    fn ecj_poly_more_specific(
        &self,
        actuals: &[ArgType],
        s1: &CallSig<'_>,
        s2: &CallSig<'_>,
        phase: Phase,
    ) -> bool {
        let standalone = |arg: &ArgType| matches!(arg, ArgType::Standalone(_));
        if phase.varargs()
            || !s1.tvars.is_empty()
            || !s2.tvars.is_empty()
            || actuals.len() != s1.params.len()
            || actuals.len() != s2.params.len()
            || actuals.iter().all(standalone)
        {
            return false;
        }
        let from = self.subst_all(s1.params.as_ref(), s1.member_from(), &s1.to);
        let to = self.subst_all(s2.params.as_ref(), s2.member_from(), &s2.to);
        actuals
            .iter()
            .zip(from.iter().zip(to.iter()))
            .all(|(arg, (s, t))| match standalone(arg) {
                true => self.is_subtype(s, t),
                false => self.is_subtype_unchecked(s, t, &mut Warner::new()),
            })
    }

    fn signature_more_specific(
        &self,
        actuals: &[ArgType],
        s1: &CallSig<'_>,
        s2: &CallSig<'_>,
        phase: Phase,
    ) -> bool {
        let owned_args: Vec<Type>;
        let formals1: &[Type] = if s1.member_from().is_empty()
            && !s1.params.iter().any(|t| matches!(t, Type::Captured(_)))
            && !(s1.varargs && phase.varargs() && !s1.params.is_empty())
        {
            s1.params.as_ref()
        } else {
            let p1 = self.subst_all(s1.params.as_ref(), s1.member_from(), &s1.to);
            let max_len = s1.params.len().max(actuals.len()).max(s2.params.len());
            let lowered: Vec<Type> = match self.ecj {
                true => p1.to_vec(),
                false => p1.iter().map(|t| self.cvar_lower_bounds_in(t)).collect(),
            };
            let lowered = self.subst_member_tvars(s1, &lowered);
            owned_args = self.adjust_args(&lowered, s1.varargs, max_len, phase.varargs());
            &owned_args
        };
        let mut note = Warner::new();
        let ecj_varargs = self.ecj && phase.varargs() && s1.varargs && s2.varargs;
        let inherited =
            s2.tvars.is_empty() && !crate::subst::align(s2.member_from(), &s2.to).0.is_empty();
        if s2.tvars.is_empty() && (ecj_varargs || !inherited) {
            let count = actuals.len();
            let substituted;
            let others;
            let mut formals2: &[Type] = s2.params.as_ref();
            if inherited {
                substituted = self.subst_all(formals2, s2.member_from(), &s2.to);
                formals2 = &substituted;
            }
            if ecj_varargs {
                others = self.adjust_args(formals2, true, count + 1, true);
                if let (Some(s), Some(t)) = (formals1.get(count), others.get(count))
                    && !self.is_same_type(s, t)
                    && self.is_subtype(t, s)
                {
                    return false;
                }
                formals2 = &others[..count.min(others.len())];
            }
            let formals1 = match ecj_varargs && formals1.len() > count {
                true => &formals1[..count],
                false => formals1,
            };
            let ic = InferenceContext::new(self);
            let mut nodes = Vec::new();
            return self
                .arguments_acceptable(
                    &ic,
                    Args::MostSpecific(formals1, actuals),
                    formals2,
                    s2.varargs && !ecj_varargs,
                    phase,
                    DeferredMode::Speculative,
                    &mut nodes,
                    &mut note,
                )
                .is_ok()
                && !note.has_unchecked();
        }
        let count = actuals.len() + usize::from(s2.params.len() == actuals.len() + 1);
        let formals1 = match self.ecj && phase.varargs() && formals1.len() > count {
            true => &formals1[..count],
            false => formals1,
        };
        let unbounded = |&v: &TypeVarId| {
            let object = self.object_type();
            self.type_var_bounds(v).iter().all(|b| *b == object)
        };
        if ecj_varargs
            && actuals.is_empty()
            && let ([raw], [Type::Array(array)]) = (formals1, s2.params.as_ref())
            && let Type::TypeVar(v) = array.as_ref()
            && s2.tvars.contains(v)
            && self.is_raw(raw)
        {
            let bounds = self.type_var_bounds(*v);
            return bounds
                .iter()
                .all(|b| self.is_subtype(raw, &self.erasure(b)));
        }
        let captured: Vec<Type>;
        let formals1 = match self.ecj
            && s2.tvars.iter().all(unbounded)
            && (ecj_varargs || s2.tvars.len() == 1)
        {
            true => {
                let functional = |i| matches!(actuals.get(i), Some(ArgType::Deferred(_)));
                let capture = |(i, t): (usize, &Type)| match ecj_varargs || !functional(i) {
                    true => self.capture(t),
                    false => t.clone(),
                };
                captured = formals1.iter().enumerate().map(capture).collect();
                &captured
            }
            false => formals1,
        };
        let r = self.raw_instantiate(
            s2,
            Args::MostSpecific(formals1, actuals),
            None,
            phase,
            Ri::ApplicabilityCheck,
            &mut note,
        );
        r.is_ok() && (self.ecj || !note.has_unchecked())
    }

    fn keeps_capture(&self, found: &Type, formal: &Type) -> bool {
        matches!(found, Type::Captured(_)) && !self.wildcard_for_variable(found, formal)
    }

    fn wildcard_for_variable(&self, found: &Type, formal: &Type) -> bool {
        let Type::Class(c) = formal else {
            return false;
        };
        self.as_super(found, c.class).is_some_and(|t| {
            let mut arguments = self.type_args(formal).iter().zip(self.type_args(&t));
            arguments.any(|pair| matches!(pair, (Type::Infer(_), Type::Wildcard(_))))
        })
    }

    fn is_checked_subtype(&self, t: &Type, s: &Type) -> bool {
        let mut warn = Warner::new();
        self.is_subtype_unchecked(t, s, &mut warn) && !warn.has_non_silent_unchecked()
    }

    fn subst_member_tvars(&self, sig: &CallSig<'_>, params: &[Type]) -> Vec<Type> {
        if sig.tvars.is_empty() || sig.member_from().is_empty() {
            return params.to_vec();
        }
        let declared: Vec<Vec<Type>> = sig.tvars.iter().map(|&v| self.type_var_bounds(v)).collect();
        let substituted: Vec<Vec<Type>> = declared
            .iter()
            .map(|b| self.subst_all(b, sig.member_from(), &sig.to))
            .collect();
        if declared.len() == substituted.len()
            && declared
                .iter()
                .zip(&substituted)
                .all(|(a, b)| exact_slice_eq(a, b))
        {
            return params.to_vec();
        }
        let fresh: Vec<_> = sig
            .tvars
            .iter()
            .map(|&v| {
                let name = self
                    .model
                    .type_var_info(v)
                    .map(|i| i.name)
                    .unwrap_or_else(|| merapi_span::Symbol::intern("T"));
                self.fresh_type_var(name, Some(v))
            })
            .collect();
        let from: Vec<Type> = sig.tvars.iter().map(|&v| Type::TypeVar(v)).collect();
        let to: Vec<Type> = fresh.iter().map(|f| Type::Captured(f.clone())).collect();
        for (f, bounds) in fresh.iter().zip(&substituted) {
            let mut bounds = self.subst_all(bounds, &from, &to);
            let upper = if bounds.len() == 1 {
                bounds.remove(0)
            } else {
                self.make_intersection(bounds)
            };
            f.set_upper(upper);
        }
        self.subst_all(params, &from, &to)
    }

    fn cvar_lower_bounds_in(&self, t: &Type) -> Type {
        match t {
            Type::Captured(_) => self.cvar_lower_bound(t),
            _ => t.clone(),
        }
    }
}

fn sort_scope_order(scope: &[MethodId], methods: &mut [MethodId]) {
    methods.sort_by_key(|m| {
        let rank = scope
            .iter()
            .position(|c| c.class == m.class)
            .unwrap_or(usize::MAX);
        (rank, std::cmp::Reverse(m.index))
    });
}

fn is_numeric(t: &Type) -> bool {
    matches!(t, Type::Primitive(p) if *p != PrimitiveType::Boolean)
}
