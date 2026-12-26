use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use merapi_model::{
    CapturedType, ClassId, ClassInfo, Flags, InferVar, MethodId, Model, Nesting, PrimitiveType,
    Type, TypeContext, TypeVarId, TypeVarInfo, Wildcard,
};
use merapi_span::Symbol;
use parking_lot::RwLock;
use rustc_hash::FxHashMap;

use crate::functional::DescriptorCache;
use crate::syms::Syms;

const SHARDS: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Tsym {
    Class(ClassId),
    Var(TypeVarId),
    Captured(u64),
    Infer(InferVar),
    Other,
}

#[derive(Clone)]
struct IvarInfo {
    origin: Type,
    upper: Type,
}

pub(crate) struct IvarRegistry {
    next: AtomicU32,
    shards: [RwLock<FxHashMap<InferVar, IvarInfo>>; SHARDS],
}

impl IvarRegistry {
    fn new() -> IvarRegistry {
        IvarRegistry {
            next: AtomicU32::new(1),
            shards: std::array::from_fn(|_| RwLock::new(FxHashMap::default())),
        }
    }

    pub(crate) fn fresh(&self) -> InferVar {
        InferVar(self.next.fetch_add(1, Ordering::Relaxed))
    }

    fn shard(&self, var: InferVar) -> &RwLock<FxHashMap<InferVar, IvarInfo>> {
        &self.shards[var.0 as usize % SHARDS]
    }

    pub(crate) fn declare(&self, var: InferVar, origin: Type, upper: Type) {
        self.shard(var)
            .write()
            .insert(var, IvarInfo { origin, upper });
    }

    pub(crate) fn upper(&self, var: InferVar) -> Option<Type> {
        self.shard(var).read().get(&var).map(|i| i.upper.clone())
    }

    pub(crate) fn origin(&self, var: InferVar) -> Option<Type> {
        self.shard(var).read().get(&var).map(|i| i.origin.clone())
    }

    pub(crate) fn remove(&self, var: InferVar) {
        self.shard(var).write().remove(&var);
    }
}

pub struct Types<'m> {
    pub(crate) model: &'m Model,
    pub syms: Syms,
    object_type: Type,
    array_super: Type,
    pub(crate) ivars: Arc<IvarRegistry>,
    tvar_upper: RwLock<FxHashMap<TypeVarId, Type>>,
    pub(crate) as_super_cache: RwLock<FxHashMap<u64, Option<Type>>>,
    pub(crate) closure_cache: RwLock<FxHashMap<crate::closure::ClosureKey, Arc<[Type]>>>,
    pub(crate) wild_captures: RwLock<FxHashMap<Type, Type>>,
    pub(crate) rank_cache: RwLock<FxHashMap<ClassId, u32>>,
    pub(crate) names: RwLock<FxHashMap<ClassId, Arc<str>>>,
    pub(crate) descriptors: DescriptorCache,
    pub(crate) declared_cache: RwLock<FxHashMap<u64, Arc<crate::methods::MethodType>>>,
    pub(crate) method_type_cache:
        RwLock<FxHashMap<Type, FxHashMap<u64, Arc<crate::methods::MethodType>>>>,
    pub(crate) method_type_plain_cache:
        RwLock<FxHashMap<(u64, u32), Arc<crate::methods::MethodType>>>,
    pub ecj: bool,
    pub array_casts_ignore_sealed: bool,
}

#[inline]
pub(crate) fn pair_key(a: ClassId, b: ClassId) -> u64 {
    ((a.index() as u64) << 32) | b.index() as u64
}

#[inline]
pub(crate) fn method_key(m: MethodId) -> u64 {
    ((m.class.index() as u64) << 32) | u64::from(m.index)
}

pub(crate) fn widening_primitive(from: PrimitiveType, to: PrimitiveType) -> bool {
    use PrimitiveType::*;
    from == to
        || matches!(
            (from, to),
            (Byte, Short | Int | Long | Float | Double)
                | (Short | Char, Int | Long | Float | Double)
                | (Int, Long | Float | Double)
                | (Long, Float | Double)
                | (Float, Double)
        )
}

impl<'m> Types<'m> {
    pub fn new(model: &'m Model) -> Types<'m> {
        let syms = Syms::new(model);
        let object_type = Type::class(syms.object);
        let array_super = Type::intersection(
            vec![
                object_type.clone(),
                Type::class(syms.serializable),
                Type::class(syms.cloneable),
            ],
            true,
        );
        Types {
            model,
            syms,
            object_type,
            array_super,
            ivars: Arc::new(IvarRegistry::new()),
            tvar_upper: RwLock::new(FxHashMap::default()),
            as_super_cache: RwLock::new(FxHashMap::default()),
            closure_cache: RwLock::new(FxHashMap::default()),
            wild_captures: RwLock::new(FxHashMap::default()),
            rank_cache: RwLock::new(FxHashMap::default()),
            names: RwLock::new(FxHashMap::default()),
            descriptors: DescriptorCache::default(),
            declared_cache: RwLock::new(FxHashMap::default()),
            method_type_cache: RwLock::new(FxHashMap::default()),
            method_type_plain_cache: RwLock::new(FxHashMap::default()),
            ecj: false,
            array_casts_ignore_sealed: false,
        }
    }

    pub fn model(&self) -> &'m Model {
        self.model
    }

    pub fn object_type(&self) -> Type {
        self.object_type.clone()
    }

    pub fn array_super_type(&self) -> Type {
        self.array_super.clone()
    }

    pub(crate) fn info(&self, class: ClassId) -> Option<&'m ClassInfo> {
        self.model.complete(class).ok()
    }

    pub fn class_flags(&self, class: ClassId) -> Flags {
        self.info(class).map(|i| i.flags).unwrap_or_default()
    }

    pub fn is_interface(&self, class: ClassId) -> bool {
        self.class_flags(class).contains(Flags::INTERFACE)
    }

    pub fn is_final(&self, class: ClassId) -> bool {
        self.class_flags(class).contains(Flags::FINAL)
    }

    pub(crate) fn is_object(&self, t: &Type) -> bool {
        matches!(t, Type::Class(c) if c.class == self.syms.object && c.args.is_empty())
    }

    pub fn is_object_type(&self, t: &Type) -> bool {
        self.is_object(t)
    }

    pub(crate) fn is_interface_type(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) => self.is_interface(c.class),
            _ => false,
        }
    }

    pub fn outer_instance_class(&self, class: ClassId) -> Option<ClassId> {
        let info = self.info(class)?;
        match info.nesting {
            Nesting::Member { outer }
                if !info.flags.contains(Flags::STATIC) && !info.is_interface() =>
            {
                let outer_info = self.info(outer)?;
                if outer_info.is_interface() {
                    None
                } else {
                    Some(outer)
                }
            }
            _ => None,
        }
    }

    pub fn own_type_params(&self, class: ClassId) -> &'m [TypeVarId] {
        self.info(class).map(|i| &*i.type_params).unwrap_or(&[])
    }

    #[inline]
    pub fn formals(&self, class: ClassId) -> Arc<[Type]> {
        self.model.formals(class)
    }

    pub fn is_generic(&self, class: ClassId) -> bool {
        !self.formals(class).is_empty()
    }

    pub fn member_erasure(&self, origin: ClassId, owner: ClassId, member: &Type) -> Type {
        match member {
            Type::Primitive(_) | Type::Null | Type::Void | Type::Error => return member.clone(),
            Type::Class(c) if c.args.is_empty() && c.outer.is_none() => return member.clone(),
            _ => {}
        }
        let site = self.declared_type(origin);
        self.erasure(&self.member_type_of(&site, owner, member, false))
    }

    #[inline]
    pub fn declared_type(&self, class: ClassId) -> Type {
        self.model.declared_type(class)
    }

    pub fn allparams(&self, t: &Type) -> Vec<Type> {
        let mut out = Vec::new();
        collect_allparams(t, &mut out);
        out
    }

    pub fn type_args<'t>(&self, t: &'t Type) -> &'t [Type] {
        match t {
            Type::Class(c) => &c.args,
            _ => &[],
        }
    }

    pub fn enclosing_type<'t>(&self, t: &'t Type) -> Option<&'t Type> {
        match t {
            Type::Class(c) => c.outer.as_ref(),
            _ => None,
        }
    }

    pub fn is_raw(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) => !self.formals(c.class).is_empty() && !has_any_params(t),
            _ => false,
        }
    }

    pub fn is_parameterized(&self, t: &Type) -> bool {
        matches!(t, Type::Class(_)) && has_any_params(t)
    }

    pub fn type_var_bounds(&self, var: TypeVarId) -> Vec<Type> {
        match self.model.type_var_info(var) {
            Some(info) => {
                let extra = info.interface_bounds.len();
                match &info.class_bound {
                    None if extra == 0 => vec![self.object_type()],
                    None if extra == 1 => vec![info.interface_bounds[0].clone()],
                    None => {
                        let mut out = Vec::with_capacity(extra);
                        out.extend(info.interface_bounds.iter().cloned());
                        out
                    }
                    Some(first) if extra == 0 => vec![first.clone()],
                    Some(first) => {
                        let mut out = Vec::with_capacity(1 + extra);
                        out.push(first.clone());
                        out.extend(info.interface_bounds.iter().cloned());
                        out
                    }
                }
            }
            None => vec![self.object_type()],
        }
    }

    pub(crate) fn with_type_var_upper<R>(&self, var: TypeVarId, f: impl FnOnce(&Type) -> R) -> R {
        if let Some(info) = self.model.type_var_info(var) {
            let extra = info.interface_bounds.len();
            match &info.class_bound {
                None if extra == 0 => return f(&self.object_type),
                None if extra == 1 => return f(&info.interface_bounds[0]),
                Some(first) if extra == 0 => return f(first),
                _ => {}
            }
        } else {
            return f(&self.object_type);
        }
        let cached = self.tvar_upper.read().get(&var).cloned();
        if let Some(t) = cached {
            return f(&t);
        }
        let upper = match self.model.type_var_info(var) {
            Some(info) => {
                let extra = info.interface_bounds.len();
                let mut all = Vec::with_capacity(info.class_bound.is_some() as usize + extra);
                if let Some(first) = &info.class_bound {
                    all.push(first.clone());
                }
                all.extend(info.interface_bounds.iter().cloned());
                self.make_intersection(all)
            }
            None => self.object_type(),
        };
        let cached = self
            .tvar_upper
            .write()
            .entry(var)
            .or_insert_with(|| upper.clone())
            .clone();
        f(&cached)
    }

    pub fn type_var_upper(&self, var: TypeVarId) -> Type {
        self.with_type_var_upper(var, Clone::clone)
    }

    pub(crate) fn bounds_to_upper(&self, mut bounds: Vec<Type>) -> Type {
        match bounds.len() {
            0 => self.object_type(),
            1 => bounds.pop().unwrap_or(Type::Error),
            _ => self.make_intersection(bounds),
        }
    }

    pub fn upper_bound(&self, t: &Type) -> Type {
        match t {
            Type::TypeVar(v) => self.type_var_upper(*v),
            Type::Captured(c) => c.upper().clone(),
            Type::Infer(v) => self.ivars.upper(*v).unwrap_or_else(|| self.object_type()),
            _ => t.clone(),
        }
    }

    pub fn lower_bound(&self, t: &Type) -> Type {
        match t {
            Type::Captured(c) => c.lower.clone(),
            _ => Type::Null,
        }
    }

    pub fn get_bounds(&self, t: &Type) -> Vec<Type> {
        match t {
            Type::TypeVar(v) => self.type_var_bounds(*v),
            Type::Captured(c) => match c.upper() {
                Type::Intersection(i) => i.explicit_components().to_vec(),
                Type::Error => vec![Type::Error],
                u => vec![u.clone()],
            },
            Type::Infer(v) => match self.ivars.upper(*v) {
                Some(Type::Intersection(i)) => i.explicit_components().to_vec(),
                Some(Type::Error) => vec![Type::Error],
                Some(u) => vec![u],
                None => vec![self.object_type()],
            },
            Type::Intersection(i) => i.explicit_components().to_vec(),
            Type::Error => vec![Type::Error],
            _ => vec![t.clone()],
        }
    }

    pub fn make_intersection(&self, bounds: Vec<Type>) -> Type {
        let all_interfaces = bounds.first().is_some_and(|b| self.is_interface_type(b));
        self.make_intersection_with(bounds, all_interfaces)
    }

    pub fn make_intersection_with(&self, bounds: Vec<Type>, all_interfaces: bool) -> Type {
        if all_interfaces {
            let mut components = Vec::with_capacity(bounds.len() + 1);
            components.push(self.object_type());
            components.extend(bounds);
            Type::intersection(components, true)
        } else {
            Type::intersection(bounds, false)
        }
    }

    pub fn wild_upper_bound(&self, t: &Type) -> Type {
        match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) => self.wild_upper_bound(b),
                Wildcard::Unbounded | Wildcard::Super(_) => self.object_type(),
            },
            _ => t.clone(),
        }
    }

    pub fn wild_lower_bound(&self, t: &Type) -> Type {
        match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Super(b) => self.wild_lower_bound(b),
                Wildcard::Unbounded | Wildcard::Extends(_) => Type::Null,
            },
            _ => t.clone(),
        }
    }

    pub fn cvar_upper_bound(&self, t: &Type) -> Type {
        match t {
            Type::Captured(c) if !c.is_fresh() => self.cvar_upper_bound(c.upper()),
            _ => t.clone(),
        }
    }

    pub fn cvar_lower_bound(&self, t: &Type) -> Type {
        match t {
            Type::Captured(c) if !c.is_fresh() => self.cvar_lower_bound(&c.lower),
            _ => t.clone(),
        }
    }

    pub fn elemtype(&self, t: &Type) -> Option<Type> {
        match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) => self.elemtype(b),
                Wildcard::Unbounded | Wildcard::Super(_) => None,
            },
            Type::Array(e) => Some((**e).clone()),
            Type::Error => Some(Type::Error),
            _ => None,
        }
    }

    pub fn dimensions(&self, t: &Type) -> usize {
        let mut n = 0;
        let mut cur = t;
        while let Type::Array(e) = cur {
            n += 1;
            cur = e;
        }
        n
    }

    pub fn boxed_class(&self, p: PrimitiveType) -> ClassId {
        self.syms.box_class(p)
    }

    pub fn boxed_type(&self, p: PrimitiveType) -> Type {
        Type::class(self.boxed_class(p))
    }

    pub fn boxed_type_or_type(&self, t: &Type) -> Type {
        match t {
            Type::Primitive(p) => self.boxed_type(*p),
            _ => t.clone(),
        }
    }

    pub fn unboxed_type(&self, t: &Type) -> Option<PrimitiveType> {
        match t {
            Type::Class(c) => self.syms.unbox_class(c.class),
            Type::Error | Type::Primitive(_) | Type::Null | Type::Void => None,
            _ => {
                for (i, &b) in self.syms.boxes.iter().enumerate() {
                    if self.as_super(t, b).is_some() {
                        return Some(crate::syms::PRIMITIVES[i]);
                    }
                }
                None
            }
        }
    }

    pub fn unboxed_type_or_type(&self, t: &Type) -> Type {
        match self.unboxed_type(t) {
            Some(p) => Type::Primitive(p),
            None => t.clone(),
        }
    }

    pub fn is_unconditionally_exact(&self, source: &Type, target: &Type) -> bool {
        if self.is_same_type(source, target) {
            return true;
        }
        if let Type::Primitive(tp) = target {
            if let Type::Primitive(sp) = source {
                return widening_primitive(*sp, *tp)
                    && !matches!(
                        (sp, tp),
                        (PrimitiveType::Byte, PrimitiveType::Char)
                            | (PrimitiveType::Int, PrimitiveType::Float)
                            | (PrimitiveType::Long, PrimitiveType::Float)
                            | (PrimitiveType::Long, PrimitiveType::Double)
                    );
            }
            return false;
        }
        let boxed_or_erasure = match source {
            Type::Primitive(p) => self.boxed_type(*p),
            _ => self.erasure(source),
        };
        self.is_subtype(&boxed_or_erasure, target)
    }

    pub fn erasure(&self, t: &Type) -> Type {
        match t {
            Type::Primitive(_) | Type::Null | Type::Void | Type::Error => t.clone(),
            Type::Class(c) => {
                if c.args.is_empty() && c.outer.is_none() {
                    t.clone()
                } else {
                    Type::class(c.class)
                }
            }
            Type::Array(e) => {
                if erasure_identity(e) {
                    t.clone()
                } else {
                    Type::array(self.erasure(e))
                }
            }
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) => self.erasure(b),
                Wildcard::Unbounded | Wildcard::Super(_) => self.object_type(),
            },
            Type::Intersection(i) => match i.explicit_components().first() {
                Some(first) => self.erasure(first),
                None => self.object_type(),
            },
            Type::Captured(c) => self.erasure(c.upper()),
            Type::Infer(_) => self.object_type(),
            Type::TypeVar(_) => t.erasure(self),
        }
    }

    pub fn erasure_all(&self, ts: &[Type]) -> Vec<Type> {
        ts.iter().map(|t| self.erasure(t)).collect()
    }

    pub fn is_unbound(&self, t: &Type) -> bool {
        match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Unbounded => true,
                Wildcard::Extends(b) => self.is_object(b),
                Wildcard::Super(_) => false,
            },
            _ => false,
        }
    }

    pub fn is_reifiable(&self, t: &Type) -> bool {
        match t {
            Type::Intersection(_) => false,
            Type::Class(_) => {
                let mut current = t;
                loop {
                    let Type::Class(c) = current else {
                        return true;
                    };
                    if !c.args.iter().all(|p| self.is_unbound(p)) {
                        return false;
                    }
                    match &c.outer {
                        Some(outer) => current = outer,
                        None => return true,
                    }
                }
            }
            Type::Array(e) => self.is_reifiable(e),
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => false,
            _ => true,
        }
    }

    pub(crate) fn tsym(&self, t: &Type) -> Tsym {
        match t {
            Type::Class(c) => Tsym::Class(c.class),
            Type::TypeVar(v) => Tsym::Var(*v),
            Type::Captured(c) => Tsym::Captured(c.id()),
            Type::Infer(v) => Tsym::Infer(*v),
            _ => Tsym::Other,
        }
    }

    pub(crate) fn qualified_name(&self, class: ClassId) -> Arc<str> {
        if let Some(n) = self.names.read().get(&class) {
            return n.clone();
        }
        let name: Arc<str> = Type::class(class).display(self).into();
        self.names.write().insert(class, name.clone());
        name
    }

    pub fn display(&self, t: &Type) -> String {
        t.display(self)
    }

    pub fn display_list(&self, ts: &[Type]) -> String {
        merapi_model::types::display_list(ts, self)
    }

    pub(crate) fn fresh_type_var(
        &self,
        name: Symbol,
        origin: Option<TypeVarId>,
    ) -> Arc<CapturedType> {
        CapturedType::fresh(name, origin, self.object_type())
    }
}

impl TypeContext for Types<'_> {
    fn class_name(&self, class: ClassId) -> Symbol {
        self.model.class_name(class)
    }

    fn type_var(&self, var: TypeVarId) -> Option<&TypeVarInfo> {
        self.model.type_var_info(var)
    }

    fn object_class(&self) -> ClassId {
        self.syms.object
    }
}

fn erasure_identity(t: &Type) -> bool {
    match t {
        Type::Primitive(_) | Type::Null | Type::Void | Type::Error => true,
        Type::Class(c) => c.args.is_empty() && c.outer.is_none(),
        Type::Array(e) => erasure_identity(e),
        _ => false,
    }
}

fn collect_allparams(t: &Type, out: &mut Vec<Type>) {
    if let Type::Class(c) = t {
        if let Some(outer) = &c.outer {
            collect_allparams(outer, out);
        }
        out.extend(c.args.iter().cloned());
    }
}

pub(crate) fn has_any_params(t: &Type) -> bool {
    match t {
        Type::Class(c) => !c.args.is_empty() || c.outer.as_ref().is_some_and(has_any_params),
        _ => false,
    }
}

pub(crate) fn exact_slice_eq(a: &[Type], b: &[Type]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.exact_eq(y))
}

impl Types<'_> {
    pub fn origin_type(&self, t: &Type) -> Type {
        let mut from = Vec::new();
        let mut to = Vec::new();
        mentions(t, &mut |x| {
            if let Type::Infer(v) = x
                && !from.contains(x)
                && let Some(origin) = self.ivars.origin(*v)
            {
                from.push(x.clone());
                to.push(origin);
            }
            false
        });
        if from.is_empty() {
            return t.clone();
        }
        self.subst(t, &from, &to)
    }
}

pub(crate) fn mentions<F: FnMut(&Type) -> bool>(t: &Type, pred: &mut F) -> bool {
    if pred(t) {
        return true;
    }
    match t {
        Type::Class(c) => {
            c.args.iter().any(|a| mentions(a, pred))
                || c.outer.as_ref().is_some_and(|o| mentions(o, pred))
        }
        Type::Array(e) => mentions(e, pred),
        Type::Wildcard(w) => match &**w {
            Wildcard::Unbounded => false,
            Wildcard::Extends(b) | Wildcard::Super(b) => mentions(b, pred),
        },
        Type::Intersection(i) => i.components.iter().any(|c| mentions(c, pred)),
        _ => false,
    }
}

pub(crate) fn contains_type_ref(t: &Type, target: &Type) -> bool {
    mentions(t, &mut |x| x.exact_eq(target))
}

pub(crate) fn contains_any(t: &Type, targets: &[Type]) -> bool {
    !targets.is_empty() && mentions(t, &mut |x| targets.iter().any(|target| target.exact_eq(x)))
}

pub(crate) fn contains_synthetic_var(t: &Type) -> bool {
    mentions(t, &mut |x| matches!(x, Type::Infer(_) | Type::Captured(_)))
}

pub(crate) fn contains_infer(t: &Type) -> bool {
    match t {
        Type::Infer(_) => true,
        Type::Captured(c) => match &c.wildcard {
            Wildcard::Unbounded => false,
            Wildcard::Extends(b) | Wildcard::Super(b) => contains_infer(b),
        },
        Type::Class(c) => {
            c.args.iter().any(contains_infer) || c.outer.as_ref().is_some_and(contains_infer)
        }
        Type::Array(e) => contains_infer(e),
        Type::Wildcard(w) => match &**w {
            Wildcard::Unbounded => false,
            Wildcard::Extends(b) | Wildcard::Super(b) => contains_infer(b),
        },
        Type::Intersection(i) => i.components.iter().any(contains_infer),
        _ => false,
    }
}
