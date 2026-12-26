use std::cell::RefCell;

use merapi_model::{ClassId, FieldId, Flags, Nesting, PrimitiveType, Type};

use crate::types::Types;

thread_local! {
    static AS_SUPER_SEEN: RefCell<Vec<ClassId>> = const { RefCell::new(Vec::new()) };
}

impl Types<'_> {
    fn declared_supertype(&self, class: ClassId) -> Option<Type> {
        if class == self.syms.object {
            return None;
        }
        let info = self.info(class)?;
        if info.is_interface() {
            return Some(self.object_type());
        }
        Some(
            info.superclass
                .clone()
                .unwrap_or_else(|| self.object_type()),
        )
    }

    fn declared_interfaces(&self, class: ClassId) -> &[Type] {
        self.info(class).map(|i| &*i.interfaces).unwrap_or(&[])
    }

    fn instantiate_member_with_formals(&self, t: &Type, member: &Type, formals: &[Type]) -> Type {
        if formals.is_empty() {
            return member.clone();
        }
        if raw_site(t) {
            return self.erasure(member);
        }
        if let Type::Class(c) = t
            && c.outer.is_none()
        {
            return self.subst(member, formals, &c.args);
        }
        let actuals = self.allparams(&self.class_bound(t));
        self.subst(member, formals, &actuals)
    }

    fn instantiate_member(&self, t: &Type, class: ClassId, member: &Type) -> Type {
        let formals = self.formals(class);
        self.instantiate_member_with_formals(t, member, &formals)
    }

    fn instantiate_member_owned(&self, t: &Type, class: ClassId, member: Type) -> Type {
        let formals = self.formals(class);
        if formals.is_empty() {
            return member;
        }
        self.instantiate_member_with_formals(t, &member, &formals)
    }

    pub(crate) fn instantiated_member_params(
        &self,
        t: &Type,
        class: ClassId,
        member: &Type,
    ) -> Vec<Type> {
        let formals = self.formals(class);
        if formals.is_empty() {
            return self.allparams(member);
        }
        if raw_site(t) {
            return match member {
                Type::Class(_) => Vec::new(),
                _ => self.allparams(&self.erasure(member)),
            };
        }
        if let (Type::Class(c), Type::Class(g)) = (t, member)
            && c.outer.is_none()
            && g.outer.is_none()
            && formals.len() == c.args.len()
        {
            let mut out = Vec::with_capacity(g.args.len());
            for arg in g.args.iter() {
                out.push(
                    self.subst_opt(arg, formals.as_ref(), &c.args)
                        .unwrap_or_else(|| arg.clone()),
                );
            }
            return out;
        }
        let actuals = self.allparams(&self.class_bound(t));
        self.allparams(&self.subst(member, &formals, &actuals))
    }

    pub fn class_bound(&self, t: &Type) -> Type {
        match t {
            Type::Class(c) => match &c.outer {
                Some(o) => {
                    let o1 = self.class_bound(o);
                    if &o1 == o {
                        t.clone()
                    } else {
                        Type::parameterized(c.class, c.args.to_vec(), Some(o1))
                    }
                }
                None => t.clone(),
            },
            Type::TypeVar(_) | Type::Captured(_) => match self.supertype(t) {
                Some(s) => self.class_bound(&s),
                None => t.clone(),
            },
            _ => t.clone(),
        }
    }

    pub fn supertype(&self, t: &Type) -> Option<Type> {
        match t {
            Type::Class(c) => {
                let st = self.declared_supertype(c.class)?;
                Some(self.instantiate_member_owned(t, c.class, st))
            }
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                let upper = self.upper_bound(t);
                if matches!(upper, Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_))
                    || (!matches!(upper, Type::Intersection(_)) && !self.is_interface_type(&upper))
                {
                    Some(upper)
                } else {
                    self.supertype(&upper)
                }
            }
            Type::Array(e) => {
                if e.is_primitive() || self.is_object(e) {
                    Some(self.array_super_type())
                } else {
                    self.supertype(e).map(Type::array)
                }
            }
            Type::Intersection(i) => i.components.first().cloned(),
            _ => None,
        }
    }

    pub fn interfaces(&self, t: &Type) -> Vec<Type> {
        match t {
            Type::Class(c) => {
                let ifaces = self.declared_interfaces(c.class);
                if ifaces.is_empty() {
                    return Vec::new();
                }
                ifaces
                    .iter()
                    .map(|i| self.instantiate_member(t, c.class, i))
                    .collect()
            }
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                let upper = self.upper_bound(t);
                match &upper {
                    Type::Intersection(_) => self.interfaces(&upper),
                    _ if self.is_interface_type(&upper) => vec![upper],
                    _ => Vec::new(),
                }
            }
            Type::Intersection(i) => i.components.iter().skip(1).cloned().collect(),
            _ => Vec::new(),
        }
    }

    pub fn class_bound_conflicts(&self, t: &Type) -> Vec<(ClassId, Vec<Type>, Vec<Type>)> {
        let mut seen = rustc_hash::FxHashMap::default();
        let mut out = Vec::new();
        self.collect_class_bound_conflicts(t, false, &mut seen, &mut out, 0);
        out
    }

    fn collect_class_bound_conflicts(
        &self,
        t: &Type,
        erased: bool,
        seen: &mut rustc_hash::FxHashMap<ClassId, Type>,
        out: &mut Vec<(ClassId, Vec<Type>, Vec<Type>)>,
        depth: u32,
    ) {
        if depth > 64 || matches!(t, Type::Error) {
            return;
        }
        let is_class = matches!(t, Type::Class(_));
        let erased = erased || self.is_raw(t);
        let mut interfaces = self.interfaces(t);
        if erased {
            for it in &mut interfaces {
                *it = self.erasure(it);
            }
        }
        for it in interfaces {
            let Type::Class(c) = &it else {
                continue;
            };
            if let Some(old) = seen.insert(c.class, it.clone()) {
                let old_params = all_params(&old);
                let new_params = all_params(&it);
                let equivalent = old_params.len() == new_params.len()
                    && old_params
                        .iter()
                        .zip(&new_params)
                        .all(|(a, b)| self.contains_type_equivalent(a, b, &[]));
                if !equivalent {
                    out.push((c.class, old_params, new_params));
                }
            }
            self.collect_class_bound_conflicts(&it, erased, seen, out, depth + 1);
        }
        let Some(mut st) = self.supertype(t) else {
            return;
        };
        if is_class && !matches!(st, Type::Class(_)) {
            return;
        }
        if erased {
            st = self.erasure(&st);
        }
        self.collect_class_bound_conflicts(&st, erased, seen, out, depth + 1);
    }

    pub fn direct_supertypes(&self, t: &Type) -> Vec<Type> {
        match t {
            Type::Intersection(i) => i.explicit_components().to_vec(),
            _ => {
                let mut out = Vec::new();
                if let Some(s) = self.supertype(t)
                    && &s != t
                {
                    out.push(s);
                }
                out.extend(self.interfaces(t));
                out
            }
        }
    }

    pub fn as_super(&self, t: &Type, sym: ClassId) -> Option<Type> {
        if sym == self.syms.object {
            return Some(self.object_type());
        }
        match t {
            Type::Class(c) => {
                if c.class == sym {
                    return Some(t.clone());
                }
                let generic = self.class_as_super(c.class, sym)?;
                Some(self.instantiate_member_owned(t, c.class, generic))
            }
            Type::Array(_) => {
                let target = self.declared_type(sym);
                self.is_subtype(t, &target).then_some(target)
            }
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                let upper = self.upper_bound(t);
                if matches!(t, Type::Infer(_)) && matches!(upper, Type::Infer(_)) {
                    return None;
                }
                self.as_super(&upper, sym)
            }
            Type::Intersection(i) => {
                if let Some(first) = i.components.first()
                    && let Some(x) = self.as_super(first, sym)
                {
                    return Some(x);
                }
                if self.is_interface(sym) {
                    for c in i.components.iter().skip(1) {
                        if let Some(x) = self.as_super(c, sym) {
                            return Some(x);
                        }
                    }
                }
                None
            }
            Type::Error => Some(Type::Error),
            _ => None,
        }
    }

    pub(crate) fn as_super_var(&self, t: &Type, var: &Type) -> Option<Type> {
        if t == var {
            return Some(t.clone());
        }
        match t {
            Type::TypeVar(_) | Type::Captured(_) => {
                let upper = self.upper_bound(t);
                self.as_super_var(&upper, var)
            }
            Type::Intersection(i) => i.components.iter().find_map(|c| self.as_super_var(c, var)),
            _ => None,
        }
    }

    pub(crate) fn class_as_super(&self, class: ClassId, sym: ClassId) -> Option<Type> {
        if class == sym {
            return Some(self.declared_type(class));
        }
        let key = crate::types::pair_key(class, sym);
        if let Some(found) = self.as_super_cache.get(self.model, &key) {
            return found;
        }
        self.class_as_super_miss(class, sym)
    }

    fn class_as_super_miss(&self, class: ClassId, sym: ClassId) -> Option<Type> {
        let reentrant = AS_SUPER_SEEN.with(|s| {
            let mut s = s.borrow_mut();
            if s.contains(&class) {
                true
            } else {
                s.push(class);
                false
            }
        });
        if reentrant {
            return None;
        }
        let compute = || self.compute_class_as_super(class, sym);
        let (result, reads) = self.model.logged_reads(compute);
        AS_SUPER_SEEN.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(p) = s.iter().rposition(|c| *c == class) {
                s.remove(p);
            }
        });
        let key = crate::types::pair_key(class, sym);
        self.as_super_cache.insert(key, result.clone(), reads);
        result
    }

    fn compute_class_as_super(&self, class: ClassId, sym: ClassId) -> Option<Type> {
        let me = self.declared_type(class);
        if let Some(st) = self.supertype(&me)
            && matches!(st, Type::Class(_) | Type::TypeVar(_))
            && let Some(x) = self.as_super(&st, sym)
        {
            return Some(x);
        }
        if self.is_interface(sym) {
            for i in self.interfaces(&me) {
                if matches!(i, Type::Error) {
                    continue;
                }
                if let Some(x) = self.as_super(&i, sym) {
                    return Some(x);
                }
            }
        }
        None
    }

    pub fn is_subclass(&self, class: ClassId, base: ClassId) -> bool {
        if class == base || base == self.syms.object {
            return true;
        }
        let key = crate::types::pair_key(class, base);
        if let Some(found) = self
            .as_super_cache
            .get_with(self.model, &key, Option::is_some)
        {
            return found;
        }
        self.class_as_super_miss(class, base).is_some()
    }

    pub fn as_outer_super(&self, t: &Type, sym: ClassId) -> Option<Type> {
        let mut cur = Some(t.clone());
        while let Some(t1) = cur {
            if let Some(s) = self.as_super(&t1, sym) {
                return Some(s);
            }
            cur = self.enclosing_type(&t1).cloned();
        }
        None
    }

    pub fn as_enclosing_super(&self, t: &Type, sym: ClassId) -> Option<Type> {
        let mut cur = Some(t.clone());
        while let Some(t1) = cur {
            if let Some(s) = self.as_super(&t1, sym) {
                return Some(s);
            }
            cur = match t1.class_id().and_then(|c| self.info(c)).map(|i| i.nesting) {
                Some(Nesting::Member { outer })
                | Some(Nesting::Local { enclosing: outer })
                | Some(Nesting::Anonymous { enclosing: outer }) => Some(self.declared_type(outer)),
                _ => None,
            };
        }
        None
    }

    pub fn member_type_of(
        &self,
        site: &Type,
        owner: ClassId,
        member: &Type,
        is_static: bool,
    ) -> Type {
        if is_static {
            return member.clone();
        }
        match site {
            Type::Wildcard(_) => {
                let u = self.wild_upper_bound(site);
                self.member_type_of(&u, owner, member, is_static)
            }
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) => {
                let u = self.upper_bound(site);
                self.member_type_of(&u, owner, member, is_static)
            }
            Type::Class(_) | Type::Intersection(_) => {
                let formals = self.formals(owner);
                if formals.is_empty() {
                    return member.clone();
                }
                let Some(base) = self.as_outer_super(site, owner) else {
                    return member.clone();
                };
                let base = if matches!(site, Type::Intersection(_)) {
                    match self.capture_opt(&base) {
                        Some(captured) => captured,
                        None => base,
                    }
                } else {
                    base
                };
                let base_params = self.allparams(&base);
                if base_params.is_empty() {
                    self.erasure(member)
                } else {
                    self.subst(member, &formals, &base_params)
                }
            }
            _ => member.clone(),
        }
    }

    pub fn field_type(&self, site: &Type, field: FieldId) -> Type {
        let Some(info) = self.model.field(field) else {
            return Type::Error;
        };
        self.member_type_of(
            site,
            field.class,
            &info.ty,
            info.flags.contains(Flags::STATIC),
        )
    }

    pub fn member_class_type(&self, site: &Type, class: ClassId) -> Type {
        let Some(info) = self.info(class) else {
            return Type::class(class);
        };
        let declared = self.declared_type(class);
        match info.nesting {
            Nesting::Member { outer } if self.outer_instance_class(class).is_some() => {
                self.member_type_of(site, outer, &declared, false)
            }
            _ => declared,
        }
    }

    pub fn is_primitive_subrange(&self, from: PrimitiveType, to: PrimitiveType) -> bool {
        use PrimitiveType::*;
        let rank = |p: PrimitiveType| match p {
            Byte => Some(0),
            Short => Some(1),
            Char => Some(1),
            Int => Some(2),
            Long => Some(3),
            Float => Some(4),
            Double => Some(5),
            Boolean => None,
        };
        if from == to {
            return true;
        }
        match (from, to) {
            (Boolean, _) | (_, Boolean) => false,
            (Char, Short) | (Short, Char) | (Byte, Char) => false,
            _ => match (rank(from), rank(to)) {
                (Some(a), Some(b)) => a < b,
                _ => false,
            },
        }
    }
}

fn raw_site(t: &Type) -> bool {
    matches!(t, Type::Class(_)) && !crate::types::has_any_params(t)
}

fn all_params(t: &Type) -> Vec<Type> {
    match t {
        Type::Class(c) => {
            let mut out = c.outer.as_ref().map(all_params).unwrap_or_default();
            out.extend(c.args.iter().cloned());
            out
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use merapi_model::{
        ClassId, ClassInfo, ClassSource, Flags, Model, ModelOptions, ModuleId, Nesting,
        PrimitiveType, SourceCompleter, Type, TypeVarId, TypeVarInfo, TypeVarOwner,
    };
    use merapi_span::Symbol;

    use crate::types::Types;

    struct Variadic {
        count: usize,
        superclass: Option<Type>,
    }

    impl SourceCompleter for Variadic {
        fn complete(&self, model: &Model, class: ClassId) -> merapi_model::Result<ClassInfo> {
            let params: Vec<TypeVarId> = (0..self.count)
                .map(|i| TypeVarId {
                    class,
                    index: i as u32,
                })
                .collect();
            let type_vars: Vec<TypeVarInfo> = params
                .iter()
                .map(|_| TypeVarInfo {
                    name: Symbol::intern("T"),
                    owner: TypeVarOwner::Class(class),
                    class_bound: None,
                    interface_bounds: Box::new([]),
                    requires_identity: false,
                    bound_diagnosed: false,
                    no_first_bound: false,
                    missing_first_bound: None,
                })
                .collect();
            Ok(ClassInfo {
                name: model.class_name(class),
                module: model.class_module(class),
                package: model.class_package(class),
                major_version: 69,
                minor_version: 0,
                flags: Flags::PUBLIC,
                simple_name: Symbol::intern("C"),
                nesting: Nesting::TopLevel,
                superclass: self.superclass.clone(),
                interfaces: Box::new([]),
                type_params: params.into_boxed_slice(),
                type_vars: type_vars.into_boxed_slice(),
                generic_signature: true,
                fields: Box::new([]),
                methods: Box::new([]),
                member_classes: Box::new([]),
                member_names: Box::new([]),
                enclosing_method: None,
                nest_host: None,
                nest_members: Box::new([]),
                permitted_subclasses: Box::new([]),
                record_components: Box::new([]),
                source_file: None,
                annotation_meta: Default::default(),
                annotation_types: Box::new([]),
                type_annos: None,
            })
        }
    }

    #[test]
    fn instantiated_member_params_aligns_mismatched_arities() {
        let model = Model::new(ModelOptions::default()).unwrap();
        let define = |name: &str, count: usize| {
            model
                .define_class(
                    ModuleId::UNNAMED,
                    name,
                    ClassSource::Source(Arc::new(Variadic {
                        count,
                        superclass: None,
                    })),
                )
                .unwrap()
        };
        let two = define("q/Two", 2);
        let one = define("q/One", 1);
        let base = define("q/Base", 1);
        let types = Types::new(&model);
        let int = Type::Primitive(PrimitiveType::Int);
        let long = Type::Primitive(PrimitiveType::Long);
        let site_two = Type::parameterized(two, vec![int.clone()], None);
        let member_two = Type::parameterized(
            base,
            vec![Type::TypeVar(TypeVarId {
                class: two,
                index: 1,
            })],
            None,
        );
        assert_eq!(
            types.instantiated_member_params(&site_two, two, &member_two),
            vec![int.clone()]
        );
        let site_one = Type::parameterized(one, vec![int.clone(), long.clone()], None);
        let member_one = Type::parameterized(
            base,
            vec![Type::TypeVar(TypeVarId {
                class: one,
                index: 0,
            })],
            None,
        );
        assert_eq!(
            types.instantiated_member_params(&site_one, one, &member_one),
            vec![long]
        );
    }

    #[test]
    fn member_subst_erases_synthetic_object() {
        let model = Model::new(ModelOptions::default()).unwrap();
        let object = model
            .define_class(
                ModuleId::UNNAMED,
                "java/lang/Object",
                ClassSource::Source(Arc::new(Variadic {
                    count: 1,
                    superclass: None,
                })),
            )
            .unwrap();
        let types = Types::new(&model);
        let site = Type::parameterized(object, vec![Type::Primitive(PrimitiveType::Int)], None);
        assert!(matches!(
            types.member_subst(&site, object),
            crate::methods::MemberSubst::Erase
        ));
    }

    #[test]
    fn member_subst_uses_ancestor_fast_path() {
        let model = Model::new(ModelOptions::default()).unwrap();
        let object = model.object_class();
        let base = model
            .define_class(
                ModuleId::UNNAMED,
                "q/Base",
                ClassSource::Source(Arc::new(Variadic {
                    count: 1,
                    superclass: None,
                })),
            )
            .unwrap();
        let sub = model
            .define_class(
                ModuleId::UNNAMED,
                "q/Sub",
                ClassSource::Source(Arc::new(Variadic {
                    count: 0,
                    superclass: Some(Type::parameterized(base, vec![Type::class(object)], None)),
                })),
            )
            .unwrap();
        let types = Types::new(&model);
        let subst = types.member_subst(&Type::class(sub), base);
        match subst {
            crate::methods::MemberSubst::Subst(from, to) => {
                assert_eq!(
                    &*from,
                    &[Type::TypeVar(TypeVarId {
                        class: base,
                        index: 0
                    })]
                );
                assert_eq!(to, vec![Type::class(object)]);
            }
            _ => panic!("expected ancestor substitution"),
        }
    }
}
