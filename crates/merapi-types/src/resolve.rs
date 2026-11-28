use std::rc::Rc;

use merapi_model::{ClassId, Flags, InferVar, MethodId, PrimitiveType, Type, TypeVarId};

use crate::infer::{BoundKind, InferenceContext, InferenceError, VarKind};
use crate::methods::{MemberSubst, MethodType};
use crate::types::Types;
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

pub trait DeferredArg {
    fn check(&self, cx: &mut ArgCheck<'_, '_>, formal: &Type) -> Result<(), MethodCheckDetail>;

    fn display(&self) -> String;
}

pub struct ArgCheck<'a, 'm> {
    pub types: &'a Types<'m>,
    ics: &'a [&'a InferenceContext],
    pub strict: bool,
    pub phase: Phase,
    pub warn: &'a mut Warner,
}

impl ArgCheck<'_, '_> {
    pub fn compatible(&mut self, found: &Type, req: &Type) -> bool {
        if self.strict {
            self.types
                .is_subtype_unchecked_in(found, req, self.warn, self.ics)
        } else {
            self.types
                .is_convertible_in(found, req, self.warn, self.ics)
        }
    }

    pub fn is_free(&self, t: &Type) -> bool {
        self.ics.iter().any(|ic| ic.free(t))
    }

    pub fn inference_context(&self) -> Option<&InferenceContext> {
        self.ics.first().copied()
    }

    pub fn is_subtype(&mut self, t: &Type, s: &Type) -> bool {
        self.types.is_subtype_in(t, s, true, self.ics)
    }

    pub fn is_same_type(&mut self, t: &Type, s: &Type) -> bool {
        self.types.is_same_type_in(t, s, self.ics)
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
pub enum ArgType {
    Standalone(Type),
    Call(Rc<PartialCall>),
    Deferred(Rc<dyn DeferredArg>),
}

impl ArgType {
    pub fn standalone(t: Type) -> ArgType {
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
    InconvertibleTypes { found: Type, req: Type },
    PossibleLossOfPrecision { found: Type, req: Type },
    Inference(InferenceError),
    Other(String),
}

impl MethodCheckDetail {
    pub fn message(&self, types: &Types) -> String {
        match self {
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
            } => format!("argument mismatch; {}", detail.message(types)),
            MethodCheckError::ArgMismatch {
                infer_vars: Some(v),
                detail,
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
}

#[derive(Clone, Debug)]
pub struct PolyInstantiation {
    pub instantiated: Box<Instantiated>,
}

pub enum Instantiation {
    Done(Box<Instantiated>),
    Partial(Rc<PartialCall>),
}

#[derive(Clone)]
enum PolyRecord {
    Propagated {
        partial: Rc<PartialCall>,
        mt: MethodType,
    },
    Solved(Instantiated),
}

pub struct PartialCall {
    pub method: Option<MethodId>,
    mt: MethodType,
    ivars: Vec<InferVar>,
    ic: InferenceContext,
    unchecked: bool,
    varargs: bool,
    poly: Vec<Option<PolyRecord>>,
}

impl PartialCall {
    pub fn return_type(&self, types: &Types) -> Type {
        self.ic.as_origin_type(types, &self.mt.ret)
    }

    pub fn is_unchecked(&self) -> bool {
        self.unchecked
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

    fn outer_nonempty(&self) -> bool {
        self.outer().iter().any(|ic| !ic.is_empty())
    }
}

#[derive(Clone, Copy)]
enum Args<'a> {
    Actual(&'a [ArgType]),
    MostSpecific(&'a [Type]),
}

#[derive(Clone)]
struct CallSig {
    method: Option<MethodId>,
    tvars: Vec<TypeVarId>,
    params: Vec<Type>,
    ret: Type,
    throws: Vec<Type>,
    from: Vec<Type>,
    to: Vec<Type>,
    varargs: bool,
}

enum Raw {
    Done {
        mt: MethodType,
        type_args: Vec<Type>,
        poly: Vec<Option<PolyRecord>>,
        unchecked: bool,
    },
    Partial(Rc<PartialCall>),
    Propagated {
        mt: MethodType,
        ivars: Vec<InferVar>,
        ic: InferenceContext,
        poly: Vec<Option<PolyRecord>>,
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

fn align_pair(from: &[Type], to: &[Type]) -> (Vec<Type>, Vec<Type>) {
    if from.len() > to.len() {
        (from[from.len() - to.len()..].to_vec(), to.to_vec())
    } else {
        (from.to_vec(), to[to.len() - from.len()..].to_vec())
    }
}

impl Types<'_> {
    fn call_sig(&self, site: &Type, m: MethodId) -> Option<CallSig> {
        let info = self.model.method(m)?;
        let varargs = info.flags.contains(Flags::VARARGS);
        let mut sig = CallSig {
            method: Some(m),
            tvars: info.type_params.to_vec(),
            params: info.params.to_vec(),
            ret: info.ret.clone(),
            throws: info.throws.to_vec(),
            from: Vec::new(),
            to: Vec::new(),
            varargs,
        };
        if !info.flags.contains(Flags::STATIC) || info.is_constructor() {
            match self.member_subst(site, m.class) {
                MemberSubst::None => {}
                MemberSubst::Erase => {
                    sig.tvars.clear();
                    sig.params = self.erasure_all(&sig.params);
                    sig.ret = self.erasure(&sig.ret);
                    sig.throws = self.erasure_all(&sig.throws);
                }
                MemberSubst::Subst(from, to) => {
                    let (f, t) = align_pair(&from, &to);
                    sig.from = f;
                    sig.to = t;
                }
            }
        }
        Some(sig)
    }

    fn diamond_sig(&self, class: ClassId, ctor: MethodId, outer: Option<&Type>) -> Option<CallSig> {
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
            tvars,
            params: info.params.to_vec(),
            ret,
            throws: info.throws.to_vec(),
            from: Vec::new(),
            to: Vec::new(),
            varargs: info.flags.contains(Flags::VARARGS),
        };
        if let Some(o) = outer
            && let Some(oc) = self.outer_instance_class(class)
        {
            let formals = self.formals(oc);
            let actuals = self.allparams(o);
            if !formals.is_empty() && !actuals.is_empty() {
                let (f, t) = align_pair(&formals, &actuals);
                sig.from = f;
                sig.to = t;
            }
        }
        Some(sig)
    }

    fn raw_instantiate(
        &self,
        sig: &CallSig,
        args: Args,
        type_args: Option<&[Type]>,
        phase: Phase,
        ri: Ri,
        warn: &mut Warner,
    ) -> Result<Raw, MethodCheckError> {
        let decl = MethodType {
            tvars: Box::new([]),
            bounds: None,
            params: sig.params.clone().into_boxed_slice(),
            ret: sig.ret.clone(),
            throws: sig.throws.clone().into_boxed_slice(),
        };
        let tvar_types: Vec<Type> = sig.tvars.iter().map(|&v| Type::TypeVar(v)).collect();
        let type_args = type_args.filter(|t| !t.is_empty());
        if let (Some(targs), false) = (type_args, sig.tvars.is_empty()) {
            if targs.len() != sig.tvars.len() {
                return Err(MethodCheckError::WrongNumberTypeArgs {
                    required: sig.tvars.len(),
                });
            }
            let mut from = sig.from.clone();
            from.extend(tvar_types.iter().cloned());
            let mut to = sig.to.clone();
            to.extend(targs.iter().cloned());
            for (i, &tv) in sig.tvars.iter().enumerate() {
                let bounds = self.subst_all(&self.type_var_bounds(tv), &from, &to);
                for (k, b) in bounds.iter().enumerate() {
                    if !self.is_subtype_unchecked(&targs[i], b, warn) {
                        return Err(MethodCheckError::ExplicitParamDoNotConform {
                            arg: targs[i].clone(),
                            bounds: bounds[k..].to_vec(),
                        });
                    }
                }
            }
            let mt = self.subst_method_type(&decl, &from, &to);
            let ic = InferenceContext::new(self);
            let poly =
                self.arguments_acceptable(&ic, args, &mt.params, sig.varargs, phase, warn)?;
            return Ok(Raw::Done {
                mt,
                type_args: targs.to_vec(),
                poly,
                unchecked: warn.has_non_silent_unchecked(),
            });
        }
        if sig.tvars.is_empty() {
            let mt = self.subst_method_type(&decl, &sig.from, &sig.to);
            let ic = InferenceContext::new(self);
            let poly =
                self.arguments_acceptable(&ic, args, &mt.params, sig.varargs, phase, warn)?;
            return Ok(Raw::Done {
                mt,
                type_args: Vec::new(),
                poly,
                unchecked: warn.has_non_silent_unchecked(),
            });
        }
        let ic = InferenceContext::new(self);
        let ivars: Vec<InferVar> = sig.tvars.iter().map(|_| ic.fresh_var(self)).collect();
        let mut from = sig.from.clone();
        from.extend(tvar_types.iter().cloned());
        let mut to = sig.to.clone();
        to.extend(ivars.iter().map(|&v| Type::Infer(v)));
        let mt = self.subst_method_type(&decl, &from, &to);
        for (i, &tv) in sig.tvars.iter().enumerate() {
            let bounds = self.subst_all(&self.type_var_bounds(tv), &from, &to);
            let throws = sig.throws.iter().any(|t| t == &Type::TypeVar(tv));
            let kind = if throws {
                VarKind::Throws
            } else {
                VarKind::Normal
            };
            ic.add_var(self, ivars[i], Type::TypeVar(tv), bounds, None, kind, false);
        }
        self.instantiate_method(sig, mt, ivars, ic, args, phase, ri, warn)
    }

    #[allow(clippy::too_many_arguments)]
    fn instantiate_method(
        &self,
        sig: &CallSig,
        mut mt: MethodType,
        ivars: Vec<InferVar>,
        ic: InferenceContext,
        args: Args,
        phase: Phase,
        ri: Ri,
        warn: &mut Warner,
    ) -> Result<Raw, MethodCheckError> {
        let poly = self.arguments_acceptable(&ic, args, &mt.params, sig.varargs, phase, warn)?;
        match ri {
            Ri::AnyPoly => {
                ic.do_incorporation(self, warn)
                    .map_err(MethodCheckError::Inference)?;
                return Ok(Raw::Partial(Rc::new(PartialCall {
                    method: sig.method,
                    mt,
                    ivars,
                    ic,
                    unchecked: warn.has_non_silent_unchecked(),
                    varargs: phase.varargs() && sig.varargs,
                    poly,
                })));
            }
            Ri::Applicability => {}
            _ => {
                ic.do_incorporation(self, warn)
                    .map_err(MethodCheckError::Inference)?;
                if !warn.has_non_silent_unchecked() {
                    let should_propagate = self.should_propagate(&mt.ret, &ri, &ic);
                    let new_ret = self
                        .generate_return_constraints(&ri, &mt, &ic)
                        .map_err(MethodCheckError::Inference)?;
                    mt.ret = new_ret;
                    if should_propagate {
                        return Ok(Raw::Propagated {
                            mt,
                            ivars,
                            ic,
                            poly,
                        });
                    }
                }
            }
        }
        ic.solve(self, warn).map_err(MethodCheckError::Inference)?;
        let mt = MethodType {
            tvars: Box::new([]),
            bounds: None,
            params: ic.as_inst_types(self, &mt.params).into_boxed_slice(),
            ret: ic.as_inst_type(self, &mt.ret),
            throws: ic.as_inst_types(self, &mt.throws).into_boxed_slice(),
        };
        let type_args = ivars
            .iter()
            .map(|&v| ic.as_inst_type(self, &Type::Infer(v)))
            .collect();
        let poly = poly
            .into_iter()
            .map(|r| r.map(|r| PolyRecord::Solved(self.finish_poly(&r, &ic))))
            .collect();
        Ok(Raw::Done {
            mt,
            type_args,
            poly,
            unchecked: warn.has_non_silent_unchecked(),
        })
    }

    fn finish_poly(&self, rec: &PolyRecord, ic: &InferenceContext) -> Instantiated {
        match rec {
            PolyRecord::Solved(i) => i.clone(),
            PolyRecord::Propagated { partial, mt } => {
                let inst = MethodType {
                    tvars: Box::new([]),
                    bounds: None,
                    params: ic.as_inst_types(self, &mt.params).into_boxed_slice(),
                    ret: ic.as_inst_type(self, &mt.ret),
                    throws: ic.as_inst_types(self, &mt.throws).into_boxed_slice(),
                };
                Instantiated {
                    method: partial.method,
                    method_type: inst.clone(),
                    inferred: inst,
                    type_args: partial
                        .ivars
                        .iter()
                        .map(|&v| ic.as_inst_type(self, &Type::Infer(v)))
                        .collect(),
                    unchecked: false,
                    varargs: partial.varargs,
                    poly_args: partial
                        .poly
                        .iter()
                        .map(|r| {
                            r.as_ref().map(|r| PolyInstantiation {
                                instantiated: Box::new(self.finish_poly(r, ic)),
                            })
                        })
                        .collect(),
                }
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
    ) -> Result<Type, InferenceError> {
        let outer = ri.outer();
        let mut from = mt.ret.clone();
        if ic.free(&mt.ret) && ri.outer_nonempty() {
            from = self.capture(&from);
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
            Ri::None | Ri::Applicability | Ri::AnyPoly => {
                if from.is_primitive() {
                    from.clone()
                } else {
                    self.object_type()
                }
            }
            Ri::Assign(pt) => self.return_target(&mut qtype, &from, pt, ri, ic)?,
            Ri::Arg { formal, .. } => self.return_target(&mut qtype, &from, formal, ri, ic)?,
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

    fn return_target(
        &self,
        qtype: &mut Type,
        from: &Type,
        pt: &Type,
        ri: &Ri,
        ic: &InferenceContext,
    ) -> Result<Type, InferenceError> {
        if let Type::Infer(v) = qtype
            && ic.owns(*v)
        {
            let v = *v;
            if self.needs_eager_instantiation(v, pt, ic) {
                return self.reference_to_target_constraint(v, pt, ri, ic);
            }
            return Ok(pt.clone());
        }
        if ri.outer().iter().any(|o| o.free(pt)) {
            *qtype = self.capture(from);
        }
        Ok(pt.clone())
    }

    fn reference_to_target_constraint(
        &self,
        v: InferVar,
        to: &Type,
        ri: &Ri,
        ic: &InferenceContext,
    ) -> Result<Type, InferenceError> {
        let mut w = Warner::new();
        ic.solve_vars(self, &[v], &mut w)?;
        let inst = ic.as_inst_type(self, &Type::Infer(v));
        let captured = self.capture(&inst);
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
        let capture_of_to = self.capture(to);
        if &capture_of_to == to {
            for t in &eq_lower {
                if &self.capture(t) != t {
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

    fn arguments_acceptable(
        &self,
        ic: &InferenceContext,
        args: Args,
        formals: &[Type],
        method_varargs: bool,
        phase: Phase,
        warn: &mut Warner,
    ) -> Result<Vec<Option<PolyRecord>>, MethodCheckError> {
        match args {
            Args::Actual(actuals) => {
                self.actual_arguments_acceptable(ic, actuals, formals, phase, warn)
            }
            Args::MostSpecific(formals1) => {
                let formals2 =
                    self.adjust_args(formals, method_varargs, formals1.len(), phase.varargs());
                let ics = [ic];
                for (f1, f2) in formals1.iter().zip(formals2.iter()) {
                    if matches!(f2, Type::Error) {
                        continue;
                    }
                    let ok = self.is_subtype_in(f1, f2, false, &ics);
                    if !ok {
                        return Err(MethodCheckError::ArgMismatch {
                            infer_vars: None,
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

    fn actual_arguments_acceptable(
        &self,
        ic: &InferenceContext,
        actuals: &[ArgType],
        formals: &[Type],
        phase: Phase,
        warn: &mut Warner,
    ) -> Result<Vec<Option<PolyRecord>>, MethodCheckError> {
        let use_varargs = phase.varargs();
        let mut records = Vec::with_capacity(actuals.len());
        if !use_varargs && actuals.len() != formals.len() {
            return Err(MethodCheckError::ArityMismatch {
                infer_vars: self.infer_vars_for_diag(ic),
            });
        }
        let fixed = if use_varargs {
            formals.len().saturating_sub(1)
        } else {
            formals.len()
        };
        let mut i = 0;
        while i < actuals.len() && i < fixed {
            let r = self
                .check_arg(ic, &actuals[i], &formals[i], phase, warn)
                .map_err(|detail| MethodCheckError::ArgMismatch {
                    infer_vars: self.infer_vars_for_diag(ic),
                    detail,
                })?;
            records.push(r);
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
                    .check_arg(ic, &actuals[i], &elt, phase, warn)
                    .map_err(|detail| MethodCheckError::VarargsMismatch {
                        infer_vars: self.infer_vars_for_diag(ic),
                        detail,
                    })?;
                records.push(r);
                i += 1;
            }
        }
        Ok(records)
    }

    fn check_arg(
        &self,
        ic: &InferenceContext,
        arg: &ArgType,
        formal: &Type,
        phase: Phase,
        warn: &mut Warner,
    ) -> Result<Option<PolyRecord>, MethodCheckDetail> {
        let strict = !phase.boxing();
        let ics = [ic];
        match arg {
            ArgType::Standalone(found) => {
                let u = if found == formal {
                    found.clone()
                } else {
                    self.cvar_upper_bound(found)
                };
                let captured = self.capture(&u);
                self.check_type(&captured, formal, strict, warn, &ics)?;
                Ok(None)
            }
            ArgType::Call(partial) => self
                .check_poly_call(partial, formal, strict, &ics, warn)
                .map(Some),
            ArgType::Deferred(d) => {
                let mut cx = ArgCheck {
                    types: self,
                    ics: &ics,
                    strict,
                    phase,
                    warn,
                };
                d.check(&mut cx, formal)?;
                Ok(None)
            }
        }
    }

    fn check_type(
        &self,
        found: &Type,
        req: &Type,
        strict: bool,
        warn: &mut Warner,
        ics: &[&InferenceContext],
    ) -> Result<(), MethodCheckDetail> {
        if matches!(req, Type::Error) {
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

    fn check_poly_call(
        &self,
        partial: &Rc<PartialCall>,
        formal: &Type,
        strict: bool,
        outer: &[&InferenceContext],
        warn: &mut Warner,
    ) -> Result<PolyRecord, MethodCheckDetail> {
        let nested = partial.ic.duplicate();
        let ri = Ri::Arg {
            ics: outer,
            formal,
            strict,
        };
        let mut mt = partial.mt.clone();
        if !partial.unchecked {
            let should_propagate = self.should_propagate(&mt.ret, &ri, &nested);
            let new_ret = self
                .generate_return_constraints(&ri, &mt, &nested)
                .map_err(MethodCheckDetail::Inference)?;
            mt.ret = new_ret;
            if should_propagate {
                if let Some(o) = outer.first() {
                    nested.dup_to(o);
                }
                return Ok(PolyRecord::Propagated {
                    partial: partial.clone(),
                    mt,
                });
            }
        }
        let mut nw = Warner::new();
        nested
            .solve(self, &mut nw)
            .map_err(MethodCheckDetail::Inference)?;
        let inferred_ret = nested.as_inst_type(self, &mt.ret);
        let ret = if partial.unchecked {
            self.erasure(&inferred_ret)
        } else {
            inferred_ret.clone()
        };
        self.check_type(&ret, formal, strict, warn, outer)?;
        let inferred = MethodType {
            tvars: Box::new([]),
            bounds: None,
            params: nested.as_inst_types(self, &mt.params).into_boxed_slice(),
            ret: inferred_ret,
            throws: nested.as_inst_types(self, &mt.throws).into_boxed_slice(),
        };
        let mut method_type = inferred.clone();
        if partial.unchecked {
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
                .map(|&v| nested.as_inst_type(self, &Type::Infer(v)))
                .collect(),
            unchecked: partial.unchecked,
            varargs: partial.varargs,
            poly_args: partial
                .poly
                .iter()
                .map(|r| {
                    r.as_ref().map(|r| PolyInstantiation {
                        instantiated: Box::new(self.finish_poly(r, &nested)),
                    })
                })
                .collect(),
        };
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

    fn finish(&self, raw: Raw, sig: &CallSig, phase: Phase, target: Target) -> Instantiation {
        match raw {
            Raw::Partial(p) => Instantiation::Partial(p),
            Raw::Done {
                mut mt,
                type_args,
                poly,
                unchecked,
            } => {
                let inferred = mt.clone();
                if unchecked && !matches!(target, Target::AnyPoly) {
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
                                instantiated: Box::new(self.finish_poly(r, &empty)),
                            })
                        })
                        .collect(),
                }))
            }
            Raw::Propagated {
                mt,
                ivars,
                ic,
                poly,
            } => Instantiation::Partial(Rc::new(PartialCall {
                method: sig.method,
                mt,
                ivars,
                ic,
                unchecked: false,
                varargs: phase.varargs() && sig.varargs,
                poly,
            })),
        }
    }

    pub fn check_method(
        &self,
        site: &Type,
        method: MethodId,
        args: &[ArgType],
        type_args: Option<&[Type]>,
        phase: Phase,
        target: Target,
    ) -> Result<Instantiation, MethodCheckError> {
        let sig = self
            .call_sig(site, method)
            .ok_or(MethodCheckError::ArityMismatch { infer_vars: None })?;
        let mut warn = Warner::new();
        let raw = self.raw_instantiate(
            &sig,
            Args::Actual(args),
            type_args,
            phase,
            target.into(),
            &mut warn,
        )?;
        Ok(self.finish(raw, &sig, phase, target))
    }

    pub fn check_diamond(
        &self,
        class: ClassId,
        outer: Option<&Type>,
        ctor: MethodId,
        args: &[ArgType],
        phase: Phase,
        target: Target,
    ) -> Result<Instantiation, MethodCheckError> {
        let sig = self
            .diamond_sig(class, ctor, outer)
            .ok_or(MethodCheckError::ArityMismatch { infer_vars: None })?;
        let mut warn = Warner::new();
        let raw = self.raw_instantiate(
            &sig,
            Args::Actual(args),
            None,
            phase,
            target.into(),
            &mut warn,
        )?;
        Ok(self.finish(raw, &sig, phase, target))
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
            Raw::Done { mt, .. } => Ok(mt),
            Raw::Partial(p) => Ok(p.mt.clone()),
            Raw::Propagated { mt, .. } => Ok(mt),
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
            tvars: tvars.to_vec(),
            params: formals.to_vec(),
            ret: ret.clone(),
            throws: Vec::new(),
            from: Vec::new(),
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
        let sigs: Vec<Option<CallSig>> =
            candidates.iter().map(|&m| self.call_sig(site, m)).collect();
        self.resolve_sigs(site, candidates, &sigs, args, type_args)
    }

    pub fn resolve_diamond(
        &self,
        class: ClassId,
        outer: Option<&Type>,
        ctors: &[MethodId],
        args: &[ArgType],
    ) -> Resolution {
        let sigs: Vec<Option<CallSig>> = ctors
            .iter()
            .map(|&m| self.diamond_sig(class, m, outer))
            .collect();
        let site = self.declared_type(class);
        self.resolve_sigs(&site, ctors, &sigs, args, None)
    }

    fn resolve_sigs(
        &self,
        site: &Type,
        candidates: &[MethodId],
        sigs: &[Option<CallSig>],
        args: &[ArgType],
        type_args: Option<&[Type]>,
    ) -> Resolution {
        let mut records = Vec::new();
        let mut prev = Best::Absent;
        let mut prev_phase = Phase::Basic;
        for phase in Phase::ALL {
            let mut best = Best::Absent;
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
                    Ri::Applicability,
                    &mut warn,
                ) {
                    Err(e) => {
                        records.push(Candidate {
                            phase,
                            method: m,
                            outcome: CandidateOutcome::Inapplicable(e),
                        });
                        best = match best {
                            Best::Absent => Best::WrongMth,
                            Best::WrongMth => Best::WrongMths,
                            other => other,
                        };
                    }
                    Ok(raw) => {
                        let mt = match raw {
                            Raw::Done { mt, .. } => mt,
                            Raw::Partial(p) => p.mt.clone(),
                            Raw::Propagated { mt, .. } => mt,
                        };
                        records.push(Candidate {
                            phase,
                            method: m,
                            outcome: CandidateOutcome::Applicable(mt),
                        });
                        best = if best.is_error() {
                            Best::Found(m)
                        } else {
                            self.most_specific(args, m, &best, site, sigs, candidates, phase)
                        };
                    }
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
            let used_phase = if phase.varargs() && merged == prev && merged.is_error() {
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
        let failing: Vec<MethodId> = {
            let mut v: Vec<MethodId> = Vec::new();
            for c in records.iter().filter(|c| c.phase == prev_phase) {
                if !v.contains(&c.method) {
                    v.push(c.method);
                }
            }
            v
        };
        let selection = match prev {
            Best::Found(m) => Selection::Found(m),
            Best::Ambiguous(v) => Selection::Ambiguous(v),
            Best::Absent => Selection::NotFound,
            Best::WrongMth | Best::WrongMths => Selection::Inapplicable(failing),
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
        sigs: &[Option<CallSig>],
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
                    list.push(m1);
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
        sigs: &[Option<CallSig>],
        candidates: &[MethodId],
        phase: Phase,
    ) -> Best {
        if m1 == m2 {
            return Best::Found(m1);
        }
        let sig_of = |m: MethodId| {
            candidates
                .iter()
                .position(|&c| c == m)
                .and_then(|i| sigs[i].clone())
        };
        let (Some(s1), Some(s2)) = (sig_of(m1), sig_of(m2)) else {
            return Best::Ambiguous(vec![m1, m2]);
        };
        let m1_more = self.signature_more_specific(args, &s1, &s2, phase);
        let m2_more = self.signature_more_specific(args, &s2, &s1, phase);
        if m1_more && m2_more {
            let mt1 = self.method_type(site, m1);
            let mt2 = self.method_type(site, m2);
            if !self.override_equivalent(&mt1, &mt2) {
                return Best::Ambiguous(vec![m1, m2]);
            }
            let f1 = self.method_flags(m1);
            let f2 = self.method_flags(m2);
            if f1.contains(Flags::BRIDGE) != f2.contains(Flags::BRIDGE) {
                return Best::Found(if f1.contains(Flags::BRIDGE) { m2 } else { m1 });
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
            let a1 = f1.contains(Flags::ABSTRACT);
            let a2 = f2.contains(Flags::ABSTRACT);
            if a1 && !a2 {
                return Best::Found(m2);
            }
            if a2 && !a1 {
                return Best::Found(m1);
            }
            return Best::Ambiguous(vec![m1, m2]);
        }
        if m1_more {
            return Best::Found(m1);
        }
        if m2_more {
            return Best::Found(m2);
        }
        Best::Ambiguous(vec![m1, m2])
    }

    fn signature_more_specific(
        &self,
        actuals: &[ArgType],
        s1: &CallSig,
        s2: &CallSig,
        phase: Phase,
    ) -> bool {
        let p1 = self.subst_all(&s1.params, &s1.from, &s1.to);
        let max_len = s1.params.len().max(actuals.len()).max(s2.params.len());
        let lowered: Vec<Type> = p1.iter().map(|t| self.cvar_lower_bounds_in(t)).collect();
        let args = self.adjust_args(&lowered, s1.varargs, max_len, phase.varargs());
        let mut note = Warner::new();
        let r = self.raw_instantiate(
            s2,
            Args::MostSpecific(&args),
            None,
            phase,
            Ri::Applicability,
            &mut note,
        );
        r.is_ok() && !note.has_unchecked()
    }

    fn cvar_lower_bounds_in(&self, t: &Type) -> Type {
        match t {
            Type::Captured(_) => self.cvar_lower_bound(t),
            _ => t.clone(),
        }
    }
}

fn is_numeric(t: &Type) -> bool {
    matches!(t, Type::Primitive(p) if *p != PrimitiveType::Boolean)
}
