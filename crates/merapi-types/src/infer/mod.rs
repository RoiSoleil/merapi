mod graph;
mod pattern;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

use merapi_model::{CapturedType, ClassType, InferVar, Type, Wildcard};
use merapi_span::Symbol;
use rustc_hash::FxHashMap;

use crate::types::{IvarRegistry, Types, mentions};
use crate::warn::Warner;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BoundKind {
    Lower,
    Eq,
    Upper,
}

pub(crate) const ALL_BOUNDS: [BoundKind; 3] = [BoundKind::Lower, BoundKind::Eq, BoundKind::Upper];

impl BoundKind {
    fn idx(self) -> usize {
        match self {
            BoundKind::Lower => 0,
            BoundKind::Eq => 1,
            BoundKind::Upper => 2,
        }
    }

    pub fn complement(self) -> BoundKind {
        match self {
            BoundKind::Lower => BoundKind::Upper,
            BoundKind::Eq => BoundKind::Eq,
            BoundKind::Upper => BoundKind::Lower,
        }
    }

    fn less_than(self, that: BoundKind) -> bool {
        if self == that {
            return false;
        }
        match that {
            BoundKind::Upper => true,
            BoundKind::Lower => false,
            BoundKind::Eq => self != BoundKind::Upper,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VarKind {
    Normal,
    Captured,
    Throws,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InferenceError {
    IncompatibleEqBounds {
        var: Type,
        bounds: Vec<Type>,
    },
    IncompatibleUpperBounds {
        var: Type,
        bounds: Vec<Type>,
    },
    IncompatibleBounds {
        var: Type,
        first: (BoundKind, Vec<Type>),
        second: (BoundKind, Vec<Type>),
    },
    InferredDoNotConform {
        kind: BoundKind,
        inferred: Type,
        bounds: Vec<Type>,
    },
    NoUniqueMaximalInstance {
        var: Type,
        bounds: Vec<Type>,
    },
    NoUniqueMinimalInstance {
        var: Type,
        bounds: Vec<Type>,
    },
    NoConformingInstance {
        vars: Vec<Type>,
        from: Type,
        to: Type,
    },
    NoProgress,
}

impl InferenceError {
    pub fn key(&self) -> &'static str {
        match self {
            InferenceError::IncompatibleEqBounds { .. } => "compiler.misc.incompatible.eq.bounds",
            InferenceError::IncompatibleUpperBounds { .. } => {
                "compiler.misc.incompatible.upper.bounds"
            }
            InferenceError::IncompatibleBounds { .. } => "compiler.misc.incompatible.bounds",
            InferenceError::InferredDoNotConform { kind, .. } => match kind {
                BoundKind::Eq => "compiler.misc.inferred.do.not.conform.to.eq.bounds",
                BoundKind::Lower => "compiler.misc.inferred.do.not.conform.to.lower.bounds",
                BoundKind::Upper => "compiler.misc.inferred.do.not.conform.to.upper.bounds",
            },
            InferenceError::NoUniqueMaximalInstance { .. } => {
                "compiler.misc.no.unique.maximal.instance.exists"
            }
            InferenceError::NoUniqueMinimalInstance { .. } => {
                "compiler.misc.no.unique.minimal.instance.exists"
            }
            InferenceError::NoConformingInstance { .. } => {
                "compiler.misc.infer.no.conforming.instance.exists"
            }
            InferenceError::NoProgress => "",
        }
    }

    pub fn message(&self, types: &Types) -> String {
        let list = |ts: &[Type]| display_bound_list(types, ts);
        let frag = |(k, ts): &(BoundKind, Vec<Type>)| match k {
            BoundKind::Eq => format!("equality constraints: {}", list(ts)),
            BoundKind::Lower => format!("lower bounds: {}", list(ts)),
            BoundKind::Upper => format!("upper bounds: {}", list(ts)),
        };
        match self {
            InferenceError::IncompatibleEqBounds { var, bounds } => format!(
                "inference variable {} has incompatible equality constraints {}",
                types.display(var),
                list(bounds)
            ),
            InferenceError::IncompatibleUpperBounds { var, bounds } => format!(
                "inference variable {} has incompatible upper bounds {}",
                types.display(var),
                list(bounds)
            ),
            InferenceError::IncompatibleBounds { var, first, second } => format!(
                "inference variable {} has incompatible bounds\n    {}\n    {}",
                types.display(var),
                frag(first),
                frag(second)
            ),
            InferenceError::InferredDoNotConform {
                kind,
                inferred,
                bounds,
            } => match kind {
                BoundKind::Eq => format!(
                    "inferred type does not conform to equality constraint(s)\n    inferred: {}\n    equality constraints(s): {}",
                    types.display(inferred),
                    list(bounds)
                ),
                BoundKind::Lower => format!(
                    "inferred type does not conform to lower bound(s)\n    inferred: {}\n    lower bound(s): {}",
                    types.display(inferred),
                    list(bounds)
                ),
                BoundKind::Upper => format!(
                    "inferred type does not conform to upper bound(s)\n    inferred: {}\n    upper bound(s): {}",
                    types.display(inferred),
                    list(bounds)
                ),
            },
            InferenceError::NoUniqueMaximalInstance { var, bounds } => format!(
                "no unique maximal instance exists for type variable {} with upper bounds {}",
                types.display(var),
                list(bounds)
            ),
            InferenceError::NoUniqueMinimalInstance { var, bounds } => format!(
                "no unique minimal instance exists for type variable {} with lower bounds {}",
                types.display(var),
                list(bounds)
            ),
            InferenceError::NoConformingInstance { vars, from, to } => format!(
                "no instance(s) of type variable(s) {} exist so that {} conforms to {}",
                display_var_list(types, vars),
                types.display(from),
                types.display(to)
            ),
            InferenceError::NoProgress => String::new(),
        }
    }
}

pub fn display_bound_list(types: &Types, ts: &[Type]) -> String {
    types.display_list(ts)
}

pub fn display_var_list(types: &Types, ts: &[Type]) -> String {
    types.display_list(ts)
}

#[derive(Clone, Debug)]
enum Action {
    CheckBounds { t: Type, from: BoundKind },
    CheckInst { t: Type, to: [bool; 3] },
    SubstBounds { inst: Type },
    CheckUpperBounds { t: Type },
    PropagateBounds { t: Type, kind: BoundKind },
}

pub(crate) struct VarToken {
    registry: Arc<IvarRegistry>,
    var: InferVar,
}

impl Drop for VarToken {
    fn drop(&mut self) {
        self.registry.remove(self.var);
    }
}

impl std::fmt::Debug for VarToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VarToken({:?})", self.var)
    }
}

#[derive(Clone, Debug, Default)]
struct Bounds(Option<Rc<Vec<Type>>>);

impl Bounds {
    fn edit(&mut self) -> &mut Vec<Type> {
        Rc::make_mut(self.0.get_or_insert_default())
    }
}

impl Deref for Bounds {
    type Target = [Type];

    fn deref(&self) -> &[Type] {
        self.0.as_deref().map_or(&[], Vec::as_slice)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct VarData {
    pub(crate) var: InferVar,
    _token: Option<Arc<VarToken>>,
    pub(crate) origin: Type,
    pub(crate) kind: VarKind,
    bounds: [Bounds; 3],
    pub(crate) inst: Option<Type>,
    stage: u32,
    uppers_checked: bool,
    actions: VecDeque<Action>,
    declared: Option<Rc<[Type]>>,
}

impl VarData {
    fn edit_bounds(&mut self, kind: BoundKind) -> &mut Vec<Type> {
        if kind == BoundKind::Upper {
            self.uppers_checked = false;
        }
        self.bounds[kind.idx()].edit()
    }

    pub(crate) fn bounds(&self, kind: BoundKind) -> &[Type] {
        &self.bounds[kind.idx()]
    }
}

fn recheck_uppers(vars: &mut [VarData]) {
    for d in vars {
        d.uppers_checked = false;
    }
}

pub(crate) struct Saved {
    vars: Vec<VarData>,
    minimized: usize,
    nested: usize,
    mark: usize,
}

fn accepts_any(target: &Type) -> bool {
    let free = |t: &Type| match t {
        Type::Infer(_) => true,
        Type::Wildcard(w) => match &**w {
            Wildcard::Unbounded => true,
            Wildcard::Extends(b) | Wildcard::Super(b) => matches!(b, Type::Infer(_)),
        },
        _ => false,
    };
    match target {
        Type::Class(c) => !c.args.is_empty() && c.outer.is_none() && c.args.iter().all(free),
        _ => free(target),
    }
}

fn equivalent(types: &Types, from: &VarData, to: &VarData, kind: BoundKind) -> bool {
    ALL_BOUNDS.iter().all(|&k| {
        let skip = |b: &Type, at: BoundKind, v: InferVar| k == at && *b == Type::Infer(v);
        let mine = from.bounds(k).iter().filter(|b| !skip(b, kind, to.var));
        let mut theirs = to
            .bounds(k)
            .iter()
            .filter(|b| !skip(b, kind.complement(), from.var));
        if mine.clone().count() != theirs.clone().count() {
            return false;
        }
        let same = |a: &Type, b: &Type| same_instance(types, (from, a), (to, b), k);
        mine.clone().all(|a| theirs.clone().any(|b| same(a, b)))
            && theirs.all(|b| mine.clone().any(|a| same(a, b)))
    })
}

fn same_instance(
    types: &Types,
    (from, a): (&VarData, &Type),
    (to, b): (&VarData, &Type),
    kind: BoundKind,
) -> bool {
    match (a, b) {
        (Type::Class(x), Type::Class(y)) if x.args.is_empty() && x.outer.is_none() => {
            a == b
                && (kind != BoundKind::Upper
                    || match (
                        types.declares_bound(&from.origin, a),
                        types.declares_bound(&to.origin, b),
                    ) {
                        (Some(x), Some(y)) => x == y,
                        _ => true,
                    })
                && y.outer.is_none()
        }
        (Type::Class(x), Type::Class(y)) => {
            Arc::ptr_eq(x, y) && !mentions(a, &mut |t| matches!(t, Type::Infer(_)))
        }
        (Type::Array(x), Type::Array(y)) => {
            Arc::ptr_eq(x, y) && !mentions(a, &mut |t| matches!(t, Type::Infer(_)))
        }
        (Type::Intersection(x), Type::Intersection(y)) => Arc::ptr_eq(x, y),
        _ => a == b,
    }
}

fn mentions_infer_or_capture(t: &Type) -> bool {
    match t {
        Type::Infer(_) => true,
        Type::Captured(c) => match &c.wildcard {
            Wildcard::Unbounded => false,
            Wildcard::Extends(b) | Wildcard::Super(b) => mentions_infer_or_capture(b),
        },
        Type::Class(c) => {
            c.args.iter().any(mentions_infer_or_capture)
                || c.outer.as_ref().is_some_and(mentions_infer_or_capture)
        }
        Type::Array(e) => mentions_infer_or_capture(e),
        Type::Wildcard(w) => match &**w {
            Wildcard::Unbounded => false,
            Wildcard::Extends(b) | Wildcard::Super(b) => mentions_infer_or_capture(b),
        },
        Type::Intersection(i) => i.components.iter().any(mentions_infer_or_capture),
        _ => false,
    }
}

pub struct InferenceContext {
    registry: Arc<IvarRegistry>,
    vars: RefCell<Vec<VarData>>,
    created: RefCell<Vec<Arc<VarToken>>>,
    cache: RefCell<FxHashMap<(bool, Type, Type), bool>>,
    nested: RefCell<Vec<(u32, Arc<crate::resolve::NestedPoly>)>>,
    nested_mark: std::cell::Cell<usize>,
    minimized: RefCell<Vec<Rc<Minimized>>>,
    stage: std::cell::Cell<u32>,
}

struct Minimized {
    full: InferenceContext,
    kept: Vec<(InferVar, Vec<InferVar>)>,
    unreachable: Vec<InferVar>,
}

#[derive(Default)]
struct Reachable {
    min: Vec<(InferVar, Vec<InferVar>)>,
    equivalent: Vec<InferVar>,
}

type IResult<T> = Result<T, InferenceError>;

impl InferenceContext {
    pub(crate) fn new(types: &Types) -> InferenceContext {
        InferenceContext {
            registry: types.ivars.clone(),
            vars: RefCell::new(Vec::new()),
            created: RefCell::new(Vec::new()),
            cache: RefCell::new(FxHashMap::default()),
            nested: RefCell::new(Vec::new()),
            nested_mark: std::cell::Cell::new(0),
            minimized: RefCell::new(Vec::new()),
            stage: std::cell::Cell::new(0),
        }
    }

    pub fn duplicate(&self) -> InferenceContext {
        InferenceContext {
            registry: self.registry.clone(),
            vars: RefCell::new(self.vars.borrow().clone()),
            created: RefCell::new(self.created.borrow().clone()),
            cache: RefCell::new(FxHashMap::default()),
            nested: RefCell::new(self.nested_records()),
            nested_mark: std::cell::Cell::new(0),
            minimized: RefCell::new(self.minimized.borrow().clone()),
            stage: self.stage.clone(),
        }
    }

    pub(crate) fn var_count(&self) -> usize {
        self.vars.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.vars.borrow().is_empty()
    }

    pub fn owns(&self, v: InferVar) -> bool {
        self.vars.borrow().iter().any(|d| d.var == v)
    }

    pub(crate) fn upper_bounds(&self, v: InferVar) -> Vec<Type> {
        match self.index(v) {
            Some(i) => self.vars.borrow()[i].bounds(BoundKind::Upper).to_vec(),
            None => Vec::new(),
        }
    }

    fn index(&self, v: InferVar) -> Option<usize> {
        self.vars.borrow().iter().position(|d| d.var == v)
    }

    pub fn inference_vars(&self) -> Vec<Type> {
        self.vars
            .borrow()
            .iter()
            .map(|d| Type::Infer(d.var))
            .collect()
    }

    pub fn origin_of(&self, v: InferVar) -> Option<Type> {
        self.vars
            .borrow()
            .iter()
            .find(|d| d.var == v)
            .map(|d| d.origin.clone())
    }

    pub fn instantiation(&self, v: InferVar) -> Option<Type> {
        self.vars
            .borrow()
            .iter()
            .find(|d| d.var == v)
            .and_then(|d| d.inst.clone())
    }

    pub(crate) fn instantiations(&self) -> (Vec<Type>, Vec<Type>) {
        self.vars
            .borrow()
            .iter()
            .filter_map(|d| d.inst.as_ref().map(|i| (Type::Infer(d.var), i.clone())))
            .unzip()
    }

    pub fn bounds_of(&self, v: InferVar, kind: BoundKind) -> Vec<Type> {
        self.bound_list(v, kind).to_vec()
    }

    fn bound_list(&self, v: InferVar, kind: BoundKind) -> Bounds {
        self.vars
            .borrow()
            .iter()
            .find(|d| d.var == v)
            .map(|d| d.bounds[kind.idx()].clone())
            .unwrap_or_default()
    }

    pub(crate) fn kind_of(&self, v: InferVar) -> Option<VarKind> {
        self.vars
            .borrow()
            .iter()
            .find(|d| d.var == v)
            .map(|d| d.kind)
    }

    pub(crate) fn fresh_var(&self, types: &Types) -> InferVar {
        let v = types.ivars.fresh();
        self.created.borrow_mut().push(Arc::new(VarToken {
            registry: self.registry.clone(),
            var: v,
        }));
        v
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_var(
        &self,
        types: &Types,
        var: InferVar,
        origin: Type,
        declared: Vec<Type>,
        lower: Option<Type>,
        kind: VarKind,
        front: bool,
    ) {
        let upper = match declared.as_slice() {
            [bound] => bound.clone(),
            _ => types.bounds_to_upper(declared.clone()),
        };
        types.ivars.declare(var, origin.clone(), upper);
        let token = self.created.borrow().iter().find(|t| t.var == var).cloned();
        let data = VarData {
            var,
            _token: token,
            origin,
            kind,
            bounds: Default::default(),
            inst: None,
            stage: 0,
            uppers_checked: false,
            actions: VecDeque::new(),
            declared: types.ecj.then(|| declared.as_slice().into()),
        };
        {
            let mut vars = self.vars.borrow_mut();
            recheck_uppers(&mut vars);
            if front {
                vars.insert(0, data);
            } else {
                vars.push(data);
            }
        }
        for b in declared.into_iter().rev() {
            self.add_bound_internal(types, var, BoundKind::Upper, b, true, false);
        }
        if let Some(l) = lower
            && !matches!(l, Type::Null)
        {
            self.add_bound_internal(types, var, BoundKind::Lower, l, true, false);
        }
    }

    pub(crate) fn add_bound(&self, types: &Types, v: InferVar, kind: BoundKind, bound: Type) {
        self.add_bound_internal(types, v, kind, bound, false, true);
    }

    fn add_bound_internal(
        &self,
        types: &Types,
        v: InferVar,
        kind: BoundKind,
        bound: Type,
        update: bool,
        map_insts: bool,
    ) -> bool {
        let Some(idx) = self.index(v) else {
            return false;
        };
        let var_kind = self.vars.borrow()[idx].kind;
        if var_kind == VarKind::Captured && !update {
            if let Type::Infer(b) = &bound
                && self.kind_of(*b).is_some_and(|k| k != VarKind::Captured)
            {
                let me = self.inst_or_var(v);
                self.add_bound_internal(types, *b, kind.complement(), me, false, false);
            }
            return false;
        }
        if matches!(bound, Type::Infer(w) if w == v) {
            return false;
        }
        let mut bound = bound;
        if map_insts && let Some(inst) = self.as_inst_type_opt(types, &bound) {
            if matches!(inst, Type::Infer(w) if w == v) {
                return false;
            }
            bound = inst;
        }
        if self.vars.borrow()[idx].bounds[kind.idx()]
            .iter()
            .any(|b| types.is_same_type(b, &bound))
        {
            return false;
        }
        self.vars.borrow_mut()[idx]
            .edit_bounds(kind)
            .insert(0, bound.clone());
        self.notify_bound_change(idx, kind, bound, false);
        true
    }

    fn notify_bound_change(&self, idx: usize, kind: BoundKind, bound: Type, update: bool) {
        let mut vars = self.vars.borrow_mut();
        let d = &mut vars[idx];
        if d.kind == VarKind::Captured {
            return;
        }
        if let Some(inst) = &d.inst {
            let mut to = [false; 3];
            to[kind.idx()] = true;
            d.actions.push_back(Action::CheckInst {
                t: inst.clone(),
                to,
            });
        }
        d.actions.push_back(Action::CheckBounds {
            t: bound.clone(),
            from: kind,
        });
        if update {
            return;
        }
        if kind == BoundKind::Upper {
            d.actions
                .push_back(Action::CheckUpperBounds { t: bound.clone() });
        }
        d.actions
            .push_back(Action::PropagateBounds { t: bound, kind });
    }

    pub(crate) fn set_throws(&self, v: InferVar) {
        if let Some(idx) = self.index(v) {
            self.vars.borrow_mut()[idx].kind = VarKind::Throws;
        }
    }

    pub(crate) fn set_inst(&self, v: InferVar, inst: Type) {
        if let Some(idx) = self.index(v) {
            let mut vars = self.vars.borrow_mut();
            vars[idx].inst = Some(inst.clone());
            vars[idx].stage = self.stage.get();
            vars[idx].actions.push_front(Action::SubstBounds { inst });
        }
    }

    fn inst_or_var(&self, v: InferVar) -> Type {
        self.instantiation(v).unwrap_or(Type::Infer(v))
    }

    pub fn free(&self, t: &Type) -> bool {
        let vars = self.vars.borrow();
        if vars.is_empty() {
            return false;
        }
        mentions(t, &mut |x| match x {
            Type::Infer(v) => vars.iter().any(|d| d.var == *v),
            _ => false,
        })
    }

    pub fn free_any(&self, ts: &[Type]) -> bool {
        ts.iter().any(|t| self.free(t))
    }

    fn is_rest(&self, v: InferVar) -> bool {
        self.vars
            .borrow()
            .iter()
            .any(|d| d.var == v && d.inst.is_none())
    }

    fn is_unresolved(&self, v: InferVar) -> bool {
        self.vars
            .borrow()
            .iter()
            .find(|d| d.var == v)
            .is_some_and(|d| d.inst.as_ref().is_none_or(|inst| self.free(inst)))
    }

    pub(crate) fn restvars(&self) -> Vec<InferVar> {
        self.vars
            .borrow()
            .iter()
            .filter(|d| d.inst.is_none())
            .map(|d| d.var)
            .collect()
    }

    pub fn as_inst_type(&self, types: &Types, t: &Type) -> Type {
        self.as_inst_type_opt(types, t).unwrap_or_else(|| t.clone())
    }

    fn as_inst_type_opt(&self, types: &Types, t: &Type) -> Option<Type> {
        if let Type::Infer(v) = t {
            return self.instantiation(*v);
        }
        let vars = self.vars.borrow();
        let instantiated = mentions(
            t,
            &mut |x| matches!(x, Type::Infer(v) if vars.iter().any(|d| d.var == *v && d.inst.is_some())),
        );
        if !instantiated {
            return None;
        }
        let (from, to): (Vec<Type>, Vec<Type>) = vars
            .iter()
            .filter_map(|d| d.inst.as_ref().map(|i| (Type::Infer(d.var), i.clone())))
            .unzip();
        types.subst_opt(t, &from, &to)
    }

    fn infer_origins_only(&self, types: &Types, t: &Type) -> Type {
        if !mentions(t, &mut |x| matches!(x, Type::Infer(_))) {
            return t.clone();
        }
        let (from, to): (Vec<Type>, Vec<Type>) = self
            .vars
            .borrow()
            .iter()
            .map(|d| (Type::Infer(d.var), d.origin.clone()))
            .unzip();
        types.origin_type(&types.subst(t, &from, &to))
    }

    fn rewrite_capture_origins(&self, types: &Types, t: &Type) -> Type {
        self.rewrite_capture_origins_inner(types, t, 0)
    }

    fn rewrite_capture_origins_inner(&self, types: &Types, t: &Type, depth: usize) -> Type {
        if depth > 32 {
            return t.clone();
        }
        match t {
            Type::Captured(c) => {
                let wildcard = match &c.wildcard {
                    Wildcard::Unbounded => c.wildcard.clone(),
                    Wildcard::Extends(b) => Wildcard::Extends(self.infer_origins_only(types, b)),
                    Wildcard::Super(b) => Wildcard::Super(self.infer_origins_only(types, b)),
                };
                Type::Captured(c.with_bounds(
                    wildcard,
                    self.infer_origins_only(types, c.initial_upper()),
                    self.infer_origins_only(types, c.upper()),
                    self.infer_origins_only(types, &c.lower),
                ))
            }
            Type::Class(c) => Type::Class(Arc::new(ClassType {
                class: c.class,
                args: c
                    .args
                    .iter()
                    .map(|a| self.rewrite_capture_origins_inner(types, a, depth + 1))
                    .collect(),
                outer: c
                    .outer
                    .as_ref()
                    .map(|o| self.rewrite_capture_origins_inner(types, o, depth + 1)),
                union: false,
            })),
            Type::Array(e) => Type::array(self.rewrite_capture_origins_inner(types, e, depth + 1)),
            Type::Wildcard(w) => Type::Wildcard(Arc::new(match &**w {
                Wildcard::Unbounded => Wildcard::Unbounded,
                Wildcard::Extends(b) => {
                    Wildcard::Extends(self.rewrite_capture_origins_inner(types, b, depth + 1))
                }
                Wildcard::Super(b) => {
                    Wildcard::Super(self.rewrite_capture_origins_inner(types, b, depth + 1))
                }
            })),
            Type::Intersection(i) => Type::intersection(
                i.components
                    .iter()
                    .map(|c| self.rewrite_capture_origins_inner(types, c, depth + 1))
                    .collect::<Vec<_>>(),
                i.all_interfaces,
            ),
            _ => t.clone(),
        }
    }

    pub fn as_inst_types(&self, types: &Types, ts: &[Type]) -> Vec<Type> {
        ts.iter().map(|t| self.as_inst_type(types, t)).collect()
    }

    pub fn as_origin_type(&self, types: &Types, t: &Type) -> Type {
        if !mentions_infer_or_capture(t) {
            return t.clone();
        }
        let (from, to): (Vec<Type>, Vec<Type>) = self
            .vars
            .borrow()
            .iter()
            .map(|d| (Type::Infer(d.var), d.origin.clone()))
            .unzip();
        let mapped = types.origin_type(&types.subst(t, &from, &to));
        self.rewrite_capture_origins(types, &mapped)
    }

    fn origins(&self, types: &Types, ts: &[Type]) -> Vec<Type> {
        ts.iter().map(|t| self.as_origin_type(types, t)).collect()
    }

    pub(crate) fn save(&self) -> Saved {
        let len = self.nested.borrow().len();
        Saved {
            vars: self.vars.borrow().clone(),
            nested: len,
            mark: self.nested_mark.replace(len),
            minimized: self.minimized.borrow().len(),
        }
    }

    pub(crate) fn commit(&self, saved: Saved) {
        self.nested_mark.set(saved.mark);
    }

    pub(crate) fn rollback(&self, saved: Saved) {
        self.nested.borrow_mut().truncate(saved.nested);
        self.minimized.borrow_mut().truncate(saved.minimized);
        self.nested_mark.set(saved.mark);
        let saved = saved.vars;
        let mut vars = self.vars.borrow_mut();
        let mut out = Vec::with_capacity(saved.len());
        let mut saved = saved.into_iter().peekable();
        for d in vars.drain(..) {
            match saved.peek() {
                Some(s) if s.var == d.var => {
                    out.push(saved.next().unwrap_or(d));
                }
                _ => {}
            }
        }
        *vars = out;
    }

    pub(crate) fn keep_reachable(&self, root: &Type, target: &Type) {
        let mut vars = self.vars.borrow_mut();
        let captured = |d: &VarData| d.kind == VarKind::Captured;
        if vars.len() < 2 || !accepts_any(target) && vars.iter().any(captured) {
            return;
        }
        let mut reached: Vec<InferVar> = Vec::new();
        let collect = |t: &Type, reached: &mut Vec<InferVar>| {
            mentions(t, &mut |x| {
                if let Type::Infer(v) = x
                    && !reached.contains(v)
                {
                    reached.push(*v);
                }
                false
            });
        };
        collect(root, &mut reached);
        let mut next = 0;
        while next < reached.len() {
            if let Some(d) = vars.iter().find(|d| d.var == reached[next]) {
                for bound in d.bounds.iter().flat_map(|b| b.iter()) {
                    collect(bound, &mut reached);
                }
            }
            next += 1;
        }
        vars.retain(|d| d.inst.is_some() || reached.contains(&d.var));
    }

    pub(crate) fn dup_to(&self, that: &InferenceContext, reverse_bounds: bool) {
        let mine = self.vars.borrow().clone();
        let mut theirs = that.vars.borrow_mut();
        for mut d in mine {
            if !theirs.iter().any(|t| t.var == d.var) {
                if reverse_bounds {
                    for bounds in &mut d.bounds {
                        if bounds.len() > 1 {
                            bounds.edit().reverse();
                        }
                    }
                }
                theirs.push(d);
            }
        }
        recheck_uppers(&mut theirs);
        for (key, n) in self.nested_records() {
            that.record_nested(key, n);
        }
        let minimized = self.minimized.borrow();
        that.minimized
            .borrow_mut()
            .extend(minimized.iter().cloned());
    }

    pub(crate) fn minimize(
        self,
        types: &Types,
        ret: &Type,
        roots: &[InferVar],
        pending: &[&Type],
    ) -> InferenceContext {
        let vars = self.vars.borrow();
        let throws: Vec<InferVar> = vars
            .iter()
            .filter(|d| d.kind == VarKind::Throws && !roots.contains(&d.var))
            .map(|d| d.var)
            .filter(|v| *ret != Type::Infer(*v))
            .collect();
        if vars.len() == 1 + roots.len() + throws.len()
            || vars.iter().any(|d| d.kind == VarKind::Captured)
        {
            drop(vars);
            return self;
        }
        let mut reached = Reachable::default();
        self.reach(types, &vars, ret, &mut reached);
        for &v in roots.iter().chain(&throws) {
            self.reach(types, &vars, &Type::Infer(v), &mut reached);
        }
        for t in pending {
            self.reach(types, &vars, t, &mut reached);
        }
        if reached.min.len() == vars.len() {
            drop(vars);
            return self;
        }
        let kept = |v: InferVar| reached.min.iter().any(|(m, _)| *m == v);
        let redundant = |v: InferVar| !kept(v) && vars.iter().any(|d| d.var == v);
        let mut minimal = Vec::with_capacity(reached.min.len());
        for (v, _) in &reached.min {
            let Some(d) = vars.iter().find(|d| d.var == *v) else {
                continue;
            };
            let mut d = d.clone();
            for bounds in &mut d.bounds {
                let drops = |b: &Type| matches!(b, Type::Infer(v) if redundant(*v));
                if bounds.iter().any(drops) {
                    bounds.edit().retain(|b| !drops(b));
                }
            }
            minimal.push(d);
        }
        recheck_uppers(&mut minimal);
        let unreachable = vars
            .iter()
            .map(|d| d.var)
            .filter(|v| !kept(*v) && !reached.equivalent.contains(v))
            .collect();
        drop(vars);
        let created = self.created.borrow().clone();
        InferenceContext {
            registry: self.registry.clone(),
            vars: RefCell::new(minimal),
            created: RefCell::new(created),
            cache: RefCell::new(FxHashMap::default()),
            nested: RefCell::new(self.nested_records()),
            nested_mark: std::cell::Cell::new(0),
            minimized: RefCell::new(vec![Rc::new(Minimized {
                full: self,
                kept: reached.min,
                unreachable,
            })]),
            stage: std::cell::Cell::new(0),
        }
    }

    pub(crate) fn unsolved_params(&self, ivars: &[InferVar], params: &[Type]) -> u64 {
        if self.minimized.borrow().is_empty() || ivars.iter().all(|&v| self.owns(v)) {
            return 0;
        }
        let dropped = |t: &Type| matches!(t, Type::Infer(v) if ivars.contains(v) && !self.owns(*v));
        let unsolved = params.iter().take(64).enumerate();
        unsolved
            .filter(|(_, p)| mentions(p, &mut |t| dropped(t)))
            .fold(0, |mask, (i, _)| mask | 1 << i)
    }

    fn reach(&self, types: &Types, vars: &[VarData], t: &Type, out: &mut Reachable) {
        match t {
            Type::Infer(v) => {
                let Some(d) = vars.iter().find(|d| d.var == *v) else {
                    return;
                };
                if out.min.iter().any(|(m, _)| m == v) {
                    return;
                }
                let at = out.min.len();
                out.min.push((*v, vec![*v]));
                for kind in ALL_BOUNDS {
                    for b in d.bounds(kind) {
                        let other = match b {
                            Type::Infer(o) => vars.iter().find(|d| d.var == *o),
                            _ => None,
                        };
                        match other {
                            Some(o) if equivalent(types, d, o, kind) => {
                                if !out.min[at].1.contains(&o.var) {
                                    out.min[at].1.push(o.var);
                                }
                                if !out.equivalent.contains(&o.var) {
                                    out.equivalent.push(o.var);
                                }
                            }
                            _ => self.reach(types, vars, b, out),
                        }
                    }
                }
            }
            Type::Class(c) => {
                if let Some(outer) = &c.outer {
                    self.reach(types, vars, outer, out);
                }
                for a in &c.args {
                    self.reach(types, vars, a, out);
                }
            }
            Type::Array(e) => self.reach(types, vars, e, out),
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => {}
                Wildcard::Extends(b) | Wildcard::Super(b) => self.reach(types, vars, b, out),
            },
            _ => {}
        }
    }

    pub(crate) fn finish_minimized(&self, types: &Types) -> IResult<()> {
        let mut result = Ok(());
        for m in self.minimized.take() {
            let full = m.full.duplicate();
            let inferred = full.follow(types, self, &m);
            result = result.and(inferred);
            let mut vars = self.vars.borrow_mut();
            for d in full.vars.take() {
                if !vars.iter().any(|o| o.var == d.var) {
                    vars.push(d);
                }
            }
        }
        result
    }

    fn follow(&self, types: &Types, outer: &InferenceContext, m: &Minimized) -> IResult<()> {
        let mut warn = Warner::new();
        let mut inferred: Vec<_> = {
            let vars = outer.vars.borrow();
            let kept = m.kept.iter().filter_map(|(v, equivalent)| {
                let d = vars.iter().find(|d| d.var == *v)?;
                Some((d.stage, d.inst.clone()?, equivalent))
            });
            kept.collect()
        };
        let complete = inferred.len() == m.kept.len();
        inferred.sort_by_key(|(stage, ..)| *stage);
        let mut first: Vec<(InferVar, Type)> = Vec::new();
        for (_, inst, equivalent) in inferred {
            for &e in equivalent {
                self.set_inst(e, inst.clone());
                if !first.iter().any(|(v, _)| *v == e) {
                    first.push((e, inst.clone()));
                }
            }
            self.do_incorporation(types, &mut warn)?;
            self.next_stage();
        }
        if complete {
            self.solve_vars(types, &m.unreachable, &mut warn)?;
        }
        for d in self.vars.borrow_mut().iter_mut() {
            if let Some((_, inst)) = first.iter().find(|(v, _)| *v == d.var) {
                d.inst = Some(inst.clone());
            }
        }
        self.finish_minimized(types)
    }

    pub(crate) fn next_stage(&self) {
        self.stage.set(self.stage.get() + 1);
    }

    pub(crate) fn reduced_vars(&self) -> Option<Vec<Type>> {
        let minimized = self.minimized.borrow();
        minimized.first().map(|m| m.full.inference_vars())
    }

    pub(crate) fn record_nested(&self, key: u32, n: Arc<crate::resolve::NestedPoly>) {
        let mark = self.nested_mark.get();
        let mut nested = self.nested.borrow_mut();
        let start = mark.min(nested.len());
        match nested[start..].iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = n,
            None => nested.push((key, n)),
        }
    }

    pub(crate) fn nested_records(&self) -> Vec<(u32, Arc<crate::resolve::NestedPoly>)> {
        let nested = self.nested.borrow();
        if nested.is_empty() {
            return Vec::new();
        }
        if nested.len() == 1 {
            return nested.clone();
        }
        let mut seen = rustc_hash::FxHashSet::default();
        let mut out: Vec<(u32, Arc<crate::resolve::NestedPoly>)> = nested
            .iter()
            .rev()
            .filter(|(k, _)| seen.insert(*k))
            .cloned()
            .collect();
        out.reverse();
        out
    }

    pub(crate) fn do_incorporation(&self, types: &Types, warn: &mut Warner) -> IResult<()> {
        let result = self.incorporate_loop(types, warn);
        self.cache.borrow_mut().clear();
        result
    }

    fn incorporate_loop(&self, types: &Types, warn: &mut Warner) -> IResult<()> {
        let mut progress = true;
        let mut round = 0;
        while progress && round < 10000 {
            progress = false;
            let mut i = 0;
            loop {
                let next = {
                    let mut vars = self.vars.borrow_mut();
                    if i >= vars.len() {
                        break;
                    }
                    vars[i].actions.pop_front().map(|a| (vars[i].var, a))
                };
                if let Some((v, action)) = next {
                    progress = true;
                    self.apply(types, v, action, warn)?;
                }
                i += 1;
            }
            round += 1;
        }
        Ok(())
    }

    fn apply(&self, types: &Types, v: InferVar, action: Action, warn: &mut Warner) -> IResult<()> {
        match action {
            Action::CheckBounds { t, from } => {
                for kind in ALL_BOUNDS {
                    if from != BoundKind::Eq && kind == from {
                        continue;
                    }
                    for b in self.bound_list(v, kind).iter() {
                        if !self.check_bound(types, &t, b, from, kind, warn) {
                            return Err(self.report_check_bounds(types, v, from, kind));
                        }
                    }
                }
                Ok(())
            }
            Action::CheckInst { t, to } => self.check_inst(types, v, &t, to, warn),
            Action::SubstBounds { inst } => {
                let len = self.vars.borrow().len();
                for idx in 0..len {
                    self.subst_bounds(types, idx, v, &inst);
                    self.check_compatible_upper_bounds(types, idx)?;
                }
                self.check_inst(types, v, &inst, [true, true, true], warn)
            }
            Action::CheckUpperBounds { t } => self.check_upper_bounds(types, v, &t),
            Action::PropagateBounds { t, kind } => {
                self.propagate(types, v, &t, kind);
                Ok(())
            }
        }
    }

    fn check_inst(
        &self,
        types: &Types,
        v: InferVar,
        inst: &Type,
        to: [bool; 3],
        warn: &mut Warner,
    ) -> IResult<()> {
        for kind in ALL_BOUNDS {
            if !to[kind.idx()] {
                continue;
            }
            for b in self.bound_list(v, kind).iter() {
                if !self.check_bound(types, inst, b, BoundKind::Eq, kind, warn) {
                    return Err(InferenceError::InferredDoNotConform {
                        kind,
                        inferred: self.as_origin_type(types, inst),
                        bounds: self.origins(types, &self.bounds_of(v, kind)),
                    });
                }
            }
        }
        Ok(())
    }

    fn check_bound(
        &self,
        types: &Types,
        s: &Type,
        t: &Type,
        ib_s: BoundKind,
        ib_t: BoundKind,
        warn: &mut Warner,
    ) -> bool {
        if ib_s.less_than(ib_t) {
            self.incorporation_op(types, true, s, t, warn)
        } else if ib_t.less_than(ib_s) {
            self.incorporation_op(types, true, t, s, warn)
        } else {
            self.incorporation_op(types, false, s, t, warn)
        }
    }

    fn declares(&self, types: &Types, bound: &Type) -> bool {
        let (from, to) = self.instantiations();
        let vars = self.vars.borrow();
        let mut declared = vars.iter().filter_map(|v| v.declared.as_deref()).flatten();
        declared.any(|d| d == bound || types.subst(d, &from, &to) == *bound)
    }

    fn incorporation_op(
        &self,
        types: &Types,
        subtype: bool,
        a: &Type,
        b: &Type,
        warn: &mut Warner,
    ) -> bool {
        let key = (subtype, a.clone(), b.clone());
        if let Some(r) = self.cache.borrow().get(&key) {
            return *r;
        }
        let ics = [self];
        let r = if subtype {
            let kept = warn.keeps_bounds && !warn.unchecked;
            let r = match types.ecj && self.free(b) && !self.declares(types, b) {
                true => types.is_subtype_in(a, b, true, &ics),
                false => types.is_subtype_unchecked_in(a, b, warn, &ics),
            };
            if kept && warn.unchecked {
                warn.leave_unchecked();
            }
            r
        } else {
            types.is_same_type_in(a, b, &ics)
        };
        self.cache.borrow_mut().insert(key, r);
        r
    }

    fn report_check_bounds(
        &self,
        types: &Types,
        v: InferVar,
        from: BoundKind,
        to: BoundKind,
    ) -> InferenceError {
        if from == to {
            self.bound_error(types, v, from)
        } else if from == BoundKind::Lower || to == BoundKind::Eq {
            self.bound_error2(types, v, to, from)
        } else {
            self.bound_error2(types, v, from, to)
        }
    }

    fn bound_error(&self, types: &Types, v: InferVar, kind: BoundKind) -> InferenceError {
        let var = self.as_origin_type(types, &Type::Infer(v));
        let bounds = self.error_bound_list(types, v, &self.bounds_of(v, kind));
        match kind {
            BoundKind::Eq => InferenceError::IncompatibleEqBounds { var, bounds },
            _ => InferenceError::IncompatibleUpperBounds { var, bounds },
        }
    }

    fn bound_error2(
        &self,
        types: &Types,
        v: InferVar,
        k1: BoundKind,
        k2: BoundKind,
    ) -> InferenceError {
        InferenceError::IncompatibleBounds {
            var: self.as_origin_type(types, &Type::Infer(v)),
            first: (k1, self.error_bound_list(types, v, &self.bounds_of(v, k1))),
            second: (k2, self.error_bound_list(types, v, &self.bounds_of(v, k2))),
        }
    }

    fn error_bound_list(&self, types: &Types, v: InferVar, ts: &[Type]) -> Vec<Type> {
        if types.ecj {
            return self.origins(types, ts);
        }
        let owner = self.origin_of(v).and_then(|o| match o {
            Type::TypeVar(id) => types.model.type_var_info(id).map(|info| info.owner),
            _ => None,
        });
        let is_sibling = |var: InferVar| {
            owner.is_some()
                && matches!(self.origin_of(var), Some(Type::TypeVar(id2)) if types.model.type_var_info(id2).is_some_and(|info| Some(info.owner) == owner))
        };
        let (from, to): (Vec<Type>, Vec<Type>) = self
            .vars
            .borrow()
            .iter()
            .filter_map(|d| {
                if d.var == v || is_sibling(d.var) {
                    return None;
                }
                let target = match &d.inst {
                    Some(inst) => inst.clone(),
                    None => {
                        let lowers = self.bounds_of(d.var, BoundKind::Lower);
                        let connected = lowers.iter().any(|l| {
                            mentions(l, &mut |x| matches!(x, Type::Infer(w) if is_sibling(*w)))
                        });
                        if !connected {
                            return None;
                        }
                        lowers.into_iter().next()?
                    }
                };
                Some((Type::Infer(d.var), target))
            })
            .unzip();
        let mut out: Vec<Type> = Vec::new();
        for t in ts {
            let mapped = match t {
                Type::Infer(v2) => from
                    .iter()
                    .position(|f| f == &Type::Infer(*v2))
                    .map(|i| to[i].clone())
                    .unwrap_or_else(|| t.clone()),
                _ => t.clone(),
            };
            let presented = self.as_origin_type(types, &mapped);
            if !out.contains(&presented) {
                out.push(presented);
            }
        }
        out
    }

    fn subst_bounds(&self, types: &Types, idx: usize, from_var: InferVar, to: &Type) {
        let from = [Type::Infer(from_var)];
        let to = std::slice::from_ref(to);
        let depends =
            |t: &Type| mentions(t, &mut |x| matches!(x, Type::Infer(w) if *w == from_var));
        let mut changed = Vec::new();
        for kind in ALL_BOUNDS {
            let mut vars = self.vars.borrow_mut();
            let data = &mut vars[idx];
            let Some(first) = data.bounds(kind).iter().position(depends) else {
                continue;
            };
            let v = data.var;
            let bounds = data.edit_bounds(kind);
            changed.extend(
                bounds
                    .extract_if(first.., |t| depends(t))
                    .map(|dep| types.subst(&dep, &from, to)),
            );
            changed.retain(|nb| {
                if matches!(nb, Type::Infer(w) if *w == v)
                    || bounds.iter().any(|b| types.is_same_type(b, nb))
                {
                    return false;
                }
                bounds.insert(0, nb.clone());
                true
            });
            drop(vars);
            for t in changed.drain(..) {
                self.notify_bound_change(idx, kind, t, true);
            }
        }
    }

    fn filtered_bounds(&self, v: InferVar, kind: BoundKind) -> Vec<Type> {
        self.bound_list(v, kind)
            .iter()
            .filter(|t| self.is_proper(t))
            .cloned()
            .collect()
    }

    fn is_proper(&self, t: &Type) -> bool {
        !matches!(t, Type::Error | Type::Null) && !self.free(t)
    }

    fn has_proper_bound(&self, v: InferVar, kind: BoundKind) -> bool {
        self.bound_list(v, kind).iter().any(|t| self.is_proper(t))
    }

    fn check_compatible_upper_bounds(&self, types: &Types, idx: usize) -> IResult<()> {
        let v = {
            let data = &self.vars.borrow()[idx];
            if data.uppers_checked || data.bounds(BoundKind::Upper).len() < 2 {
                return Ok(());
            }
            data.var
        };
        let hibounds = self.filtered_bounds(v, BoundKind::Upper);
        if hibounds.len() > 1 && matches!(types.glb_all(&hibounds), Type::Error) {
            return Err(self.bound_error(types, v, BoundKind::Upper));
        }
        self.vars.borrow_mut()[idx].uppers_checked = true;
        Ok(())
    }

    fn check_upper_bounds(&self, types: &Types, v: InferVar, t: &Type) -> IResult<()> {
        let uppers = self.bound_list(v, BoundKind::Upper);
        if uppers.len() < 2 || types.is_object_type(t) {
            return Ok(());
        }
        types.walk_hierarchies(&uppers);
        let mut closure: Vec<Type> = Vec::new();
        for u in uppers.iter() {
            closure = types.insert_with(&closure, u, &|a, b| types.is_same_type(a, b));
        }
        let bound_list = types.closure_min(&closure);
        for b2 in &bound_list {
            if t == b2
                || matches!(t, Type::Wildcard(_))
                || matches!(b2, Type::Wildcard(_))
                || types.is_object_type(b2)
            {
                continue;
            }
            for (s1, s2) in self.parameterized_supers(types, t, b2) {
                let p1 = types.allparams(&s1);
                let p2 = types.allparams(&s2);
                for (a, b) in p1.iter().zip(&p2) {
                    if !matches!(a, Type::Wildcard(_))
                        && !matches!(b, Type::Wildcard(_))
                        && !self.incorporation_op(types, false, a, b, &mut Warner::new())
                    {
                        return Err(self.bound_error(types, v, BoundKind::Upper));
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn parameterized_supers(
        &self,
        types: &Types,
        t: &Type,
        s: &Type,
    ) -> Vec<(Type, Type)> {
        let lub = types.inferred_lub(&[t.clone(), s.clone()]);
        if matches!(lub, Type::Error | Type::Null) {
            return Vec::new();
        }
        let candidates: Vec<Type> = match &lub {
            Type::Intersection(i) => i.components.to_vec(),
            _ => vec![lub.clone()],
        };
        let mut out = Vec::new();
        for sup in candidates {
            if types.is_parameterized(&sup)
                && let (Some(a), Some(b)) =
                    (as_super_of(types, t, &sup), as_super_of(types, s, &sup))
            {
                out.push((a, b));
            }
        }
        out
    }

    fn propagate(&self, types: &Types, v: InferVar, t: &Type, kind: BoundKind) {
        if let Type::Infer(v2) = t
            && self.kind_of(*v2).is_some_and(|k| k != VarKind::Captured)
        {
            let me = self.inst_or_var(v);
            self.add_bound_internal(types, *v2, kind.complement(), me, false, false);
            let backwards: &[BoundKind] = if kind == BoundKind::Eq {
                &ALL_BOUNDS
            } else {
                std::slice::from_ref(&kind)
            };
            for &ib2 in backwards {
                for b in self.bound_list(*v2, ib2).iter() {
                    self.add_bound_internal(types, v, ib2, b.clone(), false, false);
                }
            }
        }
        for &ib2 in &ALL_BOUNDS {
            if if kind == BoundKind::Eq {
                ib2 != BoundKind::Eq
            } else {
                ib2 == kind
            } {
                continue;
            }
            for l in self.bound_list(v, ib2).iter() {
                if let Type::Infer(v2) = l
                    && self.kind_of(*v2).is_some_and(|k| k != VarKind::Captured)
                {
                    let it = self.as_inst_type(types, t);
                    self.add_bound_internal(types, *v2, kind, it, false, false);
                }
            }
        }
    }

    pub(crate) fn solve(&self, types: &Types, warn: &mut Warner) -> IResult<()> {
        graph::solve(self, types, warn, None)?;
        if self.minimized.borrow().is_empty() {
            return Ok(());
        }
        self.finish_minimized(types)
    }

    pub(crate) fn pick_stuck(
        &self,
        types: &Types,
        warn: &mut Warner,
        stuck: &[(&[InferVar], &[InferVar])],
    ) -> IResult<usize> {
        graph::pick_stuck(self, types, warn, stuck)
    }

    pub(crate) fn solve_vars(
        &self,
        types: &Types,
        vars: &[InferVar],
        warn: &mut Warner,
    ) -> IResult<()> {
        graph::solve(self, types, warn, Some(vars))
    }

    pub(crate) fn solve_basic(
        &self,
        types: &Types,
        vars: &[InferVar],
        steps: &[Step],
    ) -> IResult<Vec<InferVar>> {
        let mut solved = Vec::new();
        for &v in vars.iter().filter(|v| self.is_rest(**v)) {
            for &step in steps {
                if self.step_accepts(types, v, step) {
                    let inst = self.step_solve(types, v, step)?;
                    self.set_inst(v, inst);
                    solved.push(v);
                    break;
                }
            }
        }
        Ok(solved)
    }

    fn ecj_next_exception(&self, types: &Types, vars: &[InferVar]) -> IResult<Option<InferVar>> {
        let unchecked = Type::class(types.syms.runtime_exception);
        let trivial = |t: &Type| types.is_subtype(&unchecked, t) && !types.is_interface_type(t);
        let next = {
            let all = self.vars.borrow();
            let rest = || {
                all.iter()
                    .filter(|d| d.inst.is_none() && vars.contains(&d.var))
                    .filter(|d| d.kind != VarKind::Captured)
            };
            let throws = |d: &VarData| {
                d.kind == VarKind::Throws
                    && d.bounds(BoundKind::Upper)
                        .iter()
                        .all(|b| self.free(b) || trivial(b))
            };
            if !rest().any(throws) {
                return Ok(None);
            }
            rest()
                .min_by_key(|d| d.bounds(BoundKind::Lower).is_empty())
                .map(|d| (d.var, throws(d)))
        };
        let Some((v, throws)) = next else {
            return Ok(None);
        };
        let inst = match throws {
            true => unchecked,
            false if self.has_proper_bound(v, BoundKind::Upper) => {
                self.step_solve(types, v, Step::Upper)?
            }
            false => return Ok(None),
        };
        self.set_inst(v, inst);
        Ok(Some(v))
    }

    fn step_bound(step: Step) -> BoundKind {
        match step {
            Step::Eq => BoundKind::Eq,
            Step::Lower => BoundKind::Lower,
            Step::Throws | Step::Upper | Step::Captured => BoundKind::Upper,
        }
    }

    fn step_accepts(&self, types: &Types, v: InferVar, step: Step) -> bool {
        let kind = self.kind_of(v).unwrap_or(VarKind::Normal);
        match step {
            Step::Throws => {
                if kind != VarKind::Throws {
                    return false;
                }
                let rte = Type::class(types.syms.runtime_exception);
                self.bound_list(v, BoundKind::Upper)
                    .iter()
                    .filter(|b| !self.free(b))
                    .all(|u| types.is_subtype(&rte, u))
            }
            Step::Captured => {
                if kind != VarKind::Captured {
                    return false;
                }
                !self.free_any(&self.bound_list(v, BoundKind::Upper))
                    && !self.free_any(&self.bound_list(v, BoundKind::Lower))
            }
            _ => kind != VarKind::Captured && self.has_proper_bound(v, Self::step_bound(step)),
        }
    }

    fn step_solve(&self, types: &Types, v: InferVar, step: Step) -> IResult<Type> {
        match step {
            Step::Eq => Ok(self
                .filtered_bounds(v, BoundKind::Eq)
                .into_iter()
                .next()
                .unwrap_or(Type::Error)),
            Step::Lower => {
                let mut lo = self.filtered_bounds(v, BoundKind::Lower);
                if types.ecj {
                    lo.reverse();
                    lo.sort_by_key(|t| types.ecj_type_rank(t));
                }
                let t = if lo.len() == 1 {
                    lo[0].clone()
                } else {
                    types.inferred_lub(&lo)
                };
                if t.is_primitive() || matches!(t, Type::Error) {
                    Err(InferenceError::NoUniqueMinimalInstance {
                        var: self.as_origin_type(types, &Type::Infer(v)),
                        bounds: self.origins(types, &lo),
                    })
                } else {
                    Ok(t)
                }
            }
            Step::Throws => Ok(Type::class(types.syms.runtime_exception)),
            Step::Upper => {
                let hi = self.filtered_bounds(v, BoundKind::Upper);
                let t = if hi.len() == 1 {
                    hi[0].clone()
                } else {
                    types.glb_all(&hi)
                };
                if t.is_primitive() || matches!(t, Type::Error) {
                    Err(InferenceError::NoUniqueMaximalInstance {
                        var: self.as_origin_type(types, &Type::Infer(v)),
                        bounds: self.origins(types, &hi),
                    })
                } else {
                    Ok(t)
                }
            }
            Step::Captured => {
                let upper = if !self.has_proper_bound(v, BoundKind::Upper) {
                    types.object_type()
                } else {
                    self.step_solve(types, v, Step::Upper)?
                };
                let lower = if !self.has_proper_bound(v, BoundKind::Lower) {
                    Type::Null
                } else {
                    self.step_solve(types, v, Step::Lower)?
                };
                let prev = self.origin_of(v);
                let (wildcard, formal) = match &prev {
                    Some(Type::Captured(c)) => (c.wildcard.clone(), c.formal),
                    _ => (merapi_model::Wildcard::Unbounded, None),
                };
                Ok(Type::Captured(CapturedType::new(
                    wildcard, formal, upper, lower,
                )))
            }
        }
    }

    pub(crate) fn instantiate_as_uninferred(
        &self,
        types: &Types,
        vars: &[InferVar],
    ) -> IResult<()> {
        let var_types: Vec<Type> = vars.iter().map(|v| Type::Infer(*v)).collect();
        let mut todo: Vec<(InferVar, Arc<CapturedType>)> = Vec::new();
        for &v in vars {
            let uppers = self.bound_list(v, BoundKind::Upper);
            if uppers
                .iter()
                .any(|u| crate::types::contains_any(u, &var_types))
            {
                let name = match self.origin_of(v) {
                    Some(Type::TypeVar(tv)) => types
                        .model
                        .type_var_info(tv)
                        .map(|i| i.name)
                        .unwrap_or_else(|| Symbol::intern("T")),
                    _ => Symbol::intern("T"),
                };
                let origin = match self.origin_of(v) {
                    Some(Type::TypeVar(tv)) => Some(tv),
                    _ => None,
                };
                let fresh = types.fresh_type_var(name, origin);
                self.set_inst(v, Type::Captured(fresh.clone()));
                todo.push((v, fresh));
            } else if !uppers.is_empty() {
                self.set_inst(v, types.glb_all(&uppers));
            } else {
                self.set_inst(v, types.object_type());
            }
        }
        let mut ordered = Vec::with_capacity(todo.len());
        while !todo.is_empty() {
            let pending: Vec<Type> = todo.iter().map(|(v, _)| Type::Infer(*v)).collect();
            let ready = todo.iter().position(|(v, _)| {
                let others: Vec<Type> = pending
                    .iter()
                    .filter(|t| **t != Type::Infer(*v))
                    .cloned()
                    .collect();
                !self
                    .bound_list(*v, BoundKind::Upper)
                    .iter()
                    .any(|u| crate::types::contains_any(u, &others))
            });
            ordered.push(todo.remove(ready.unwrap_or(0)));
        }
        for (v, fresh) in &ordered {
            let bounds = self.bound_list(*v, BoundKind::Upper);
            let inst_bounds = self.as_inst_types(types, &bounds);
            let upper = types.glb_all(&inst_bounds);
            fresh.set_upper(upper.clone());
            recheck_uppers(&mut self.vars.borrow_mut());
            if matches!(upper, Type::Error) {
                return Err(self.bound_error(types, *v, BoundKind::Upper));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Eq,
    Lower,
    Throws,
    Upper,
    Captured,
}

fn as_super_of(types: &Types, t: &Type, sup: &Type) -> Option<Type> {
    match sup {
        Type::Array(se) => {
            let te = types.elemtype(t)?;
            as_super_of(types, &te, se).map(Type::array)
        }
        _ => types.as_super(t, sup.class_id()?),
    }
}

#[cfg(test)]
mod tests {
    use merapi_model::Type;

    use std::rc::Rc;

    use super::{ALL_BOUNDS, BoundKind, InferenceContext, InferenceError, VarKind};
    use crate::types::Types;
    use crate::warn::Warner;

    #[test]
    fn propagated_vars_keep_their_bounds() {
        let Some(jdk) = merapi_testkit::jdk::latest() else {
            return;
        };
        let Ok(platform) = merapi_jimage::Platform::current(&jdk.home) else {
            return;
        };
        let model = merapi_model::Model::new(merapi_model::ModelOptions {
            platform: Some(platform),
            class_path: Vec::new(),
            ..Default::default()
        })
        .unwrap();
        let types = Types::new(&model);
        let string = Type::class(types.syms.string);
        let outer = InferenceContext::new(&types);
        let v = {
            let nested = InferenceContext::new(&types);
            let v = nested.fresh_var(&types);
            nested.add_var(
                &types,
                v,
                string.clone(),
                vec![string.clone()],
                None,
                VarKind::Normal,
                false,
            );
            let dup = nested.duplicate();
            drop(nested);
            dup.dup_to(&outer, false);
            v
        };
        assert!(outer.owns(v));
        assert_eq!(types.upper_bound(&Type::Infer(v)), string);
        drop(outer);
        assert_eq!(types.upper_bound(&Type::Infer(v)), types.object_type());
    }

    fn with_types(test: impl FnOnce(&Types)) {
        let Some(jdk) = merapi_testkit::jdk::latest() else {
            return;
        };
        let Ok(platform) = merapi_jimage::Platform::current(&jdk.home) else {
            return;
        };
        let model = merapi_model::Model::new(merapi_model::ModelOptions {
            platform: Some(platform),
            class_path: Vec::new(),
            ..Default::default()
        })
        .unwrap();
        test(&Types::new(&model));
    }

    fn add_var(ic: &InferenceContext, types: &Types, uppers: Vec<Type>) -> merapi_model::InferVar {
        let v = ic.fresh_var(types);
        ic.add_var(
            types,
            v,
            types.object_type(),
            uppers,
            None,
            VarKind::Normal,
            false,
        );
        v
    }

    #[test]
    fn saving_shares_bounds_until_they_change() {
        with_types(|types| {
            let string = Type::class(types.syms.string);
            let ic = InferenceContext::new(types);
            let a = add_var(&ic, types, vec![types.object_type()]);
            let b = add_var(&ic, types, vec![types.object_type()]);
            let before = ic.bounds_of(a, BoundKind::Upper);
            let saved = ic.save();
            ic.add_bound(types, a, BoundKind::Upper, string.clone());
            let shared = |v, kind: BoundKind| {
                let old = saved.vars.iter().find(|d| d.var == v).unwrap();
                match (&old.bounds[kind.idx()].0, &ic.bound_list(v, kind).0) {
                    (Some(x), Some(y)) => Rc::ptr_eq(x, y),
                    (x, y) => x.is_none() && y.is_none(),
                }
            };
            assert!(ALL_BOUNDS.iter().all(|&kind| shared(b, kind)));
            assert!(!shared(a, BoundKind::Upper));
            assert_eq!(ic.bounds_of(a, BoundKind::Upper).len(), 2);
            ic.rollback(saved);
            assert_eq!(ic.bounds_of(a, BoundKind::Upper), before);
        });
    }

    #[test]
    fn bound_substitution_preserves_order_and_saved_bounds() {
        with_types(|types| {
            let ic = InferenceContext::new(types);
            let a = add_var(&ic, types, vec![types.object_type()]);
            let b = add_var(&ic, types, vec![types.object_type()]);
            let string = Type::class(types.syms.string);
            let array = Type::array(Type::Infer(b));
            let nested = Type::array(array.clone());
            for bound in [
                string.clone(),
                nested,
                Type::Infer(b),
                array,
                types.object_type(),
            ] {
                ic.add_bound(types, a, BoundKind::Lower, bound);
            }
            let before = ic.bounds_of(a, BoundKind::Lower);
            let saved = ic.save();
            ic.subst_bounds(types, 0, b, &string);
            let array = Type::array(string.clone());
            assert_eq!(
                ic.bounds_of(a, BoundKind::Lower),
                vec![
                    Type::array(array.clone()),
                    array,
                    types.object_type(),
                    string
                ]
            );
            ic.rollback(saved);
            assert_eq!(ic.bounds_of(a, BoundKind::Lower), before);
        });
    }

    #[test]
    fn upper_bounds_are_checked_again_after_a_change() {
        with_types(|types| {
            let string = Type::class(types.syms.string);
            let runtime = Type::class(types.syms.runtime_exception);
            let ic = InferenceContext::new(types);
            let v = add_var(&ic, types, vec![types.object_type(), string.clone()]);
            let w = add_var(&ic, types, vec![types.object_type()]);
            ic.set_inst(w, string);
            assert_eq!(ic.do_incorporation(types, &mut Warner::new()), Ok(()));
            assert!(ic.vars.borrow()[0].uppers_checked);
            let saved = ic.save();
            ic.add_bound(types, v, BoundKind::Upper, runtime);
            assert!(!ic.vars.borrow()[0].uppers_checked);
            assert!(matches!(
                ic.check_compatible_upper_bounds(types, 0),
                Err(InferenceError::IncompatibleUpperBounds { .. })
            ));
            ic.rollback(saved);
            assert_eq!(ic.check_compatible_upper_bounds(types, 0), Ok(()));
            add_var(&ic, types, vec![types.object_type()]);
            assert!(!ic.vars.borrow()[0].uppers_checked);
        });
    }
}
