use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, ModuleId, Nesting, PrimitiveType, Type};
use merapi_span::{FileId, Span, Symbol, TextRange};
use rustc_hash::FxHashMap;

use crate::ir::*;
use crate::types::Types;

const ARRAY_FOREACH_CAST_SINCE: u32 = 27;

#[derive(Default)]
struct Descriptors {
    fields: FxHashMap<(ModuleId, Symbol), Type>,
    methods: FxHashMap<(ModuleId, Symbol), (Vec<Type>, Type)>,
}

pub struct TransTypes<'a, 'b> {
    types: &'a Types<'a>,
    locals: &'b [LocalVar],
    ret: Type,
    descriptors: Descriptors,
    yields: Vec<(TargetId, Type)>,
    erased_yields: bool,
    array_foreach_cast: bool,
    class: Option<(ClassId, FileId)>,
    moved_casts: u32,
    diags: Vec<Diagnostic>,
}

fn take(e: &mut Expr) -> Expr {
    std::mem::replace(e, Expr::error(e.pos))
}

#[inline]
fn updates_field(e: &Expr) -> bool {
    matches!(
        e.kind,
        ExprKind::CompoundAssign { .. } | ExprKind::IncDec { prefix: true, .. }
    )
}

fn boxed_take(e: &mut Box<Expr>) -> Expr {
    take(e)
}

impl<'a, 'b> TransTypes<'a, 'b> {
    pub fn new(types: &'a Types<'a>, locals: &'b [LocalVar], ret: &Type) -> TransTypes<'a, 'b> {
        TransTypes {
            types,
            locals,
            ret: types.erasure(ret),
            descriptors: Descriptors::default(),
            yields: Vec::new(),
            erased_yields: true,
            array_foreach_cast: true,
            class: None,
            moved_casts: 0,
            diags: Vec::new(),
        }
    }

    fn outermost(&self, mut class: ClassId) -> ClassId {
        for _ in 0..64 {
            match self.types.model.complete(class).map(|i| i.nesting) {
                Ok(Nesting::Member { outer }) => class = outer,
                Ok(Nesting::Local { enclosing } | Nesting::Anonymous { enclosing }) => {
                    class = enclosing
                }
                _ => break,
            }
        }
        class
    }

    fn inner_subclass(&self, mut class: ClassId, base: ClassId) -> bool {
        for _ in 0..64 {
            if self.types.is_subclass(class, base) {
                return true;
            }
            match self.types.model.complete(class).map(|i| i.nesting) {
                Ok(Nesting::Member { outer }) => class = outer,
                Ok(Nesting::Local { enclosing } | Nesting::Anonymous { enclosing }) => {
                    class = enclosing
                }
                _ => return false,
            }
        }
        false
    }

    fn hidden_from(&self, from: ClassId, c: ClassId) -> bool {
        let model = self.types.model;
        let Ok(info) = model.complete(c) else {
            return false;
        };
        let flags = info.flags;
        match info.nesting {
            Nesting::TopLevel => {
                !flags.contains(Flags::PUBLIC)
                    && model.class_package(from) != model.class_package(c)
            }
            Nesting::Member { outer } => {
                !(flags.contains(Flags::PUBLIC)
                    || if flags.contains(Flags::PRIVATE) {
                        self.outermost(from) == self.outermost(c)
                    } else {
                        model.class_package(from) == model.class_package(c)
                            || flags.contains(Flags::PROTECTED) && self.inner_subclass(from, outer)
                    })
            }
            _ => false,
        }
    }

    fn check_cast_access(&mut self, target: &Type, pos: merapi_span::TextSize) {
        let Some((from, file)) = self.class else {
            return;
        };
        let Some(c) = target.class_id() else {
            return;
        };
        let model = self.types.model;
        let Ok(info) = model.complete(c) else {
            return;
        };
        let flags = info.flags;
        if !self.hidden_from(from, c) {
            return;
        }
        if self.types.syms.ecj {
            self.diags.push(
                Diagnostic::error(crate::messages::ECJ_TYPE_NOT_VISIBLE)
                    .arg(crate::unused::Short(model).short_class(c))
                    .at(Span::new(file, TextRange::empty(pos))),
            );
            return;
        }
        let owner = match info.nesting {
            Nesting::Member { outer } => self.types.class_symbol(outer),
            Nesting::TopLevel => model
                .package_name(model.class_package(c))
                .as_str()
                .replace('/', "."),
            _ => return,
        };
        let key = if flags.contains(Flags::PRIVATE) {
            crate::messages::PRIVATE_ACCESS
        } else if flags.contains(Flags::PROTECTED) {
            crate::messages::PROTECTED_ACCESS
        } else {
            crate::messages::NOT_PUBLIC_ACCESS
        };
        self.diags.push(
            Diagnostic::error(key)
                .arg(self.types.class_symbol(c))
                .arg(owner)
                .at(Span::new(file, TextRange::empty(pos))),
        );
    }

    fn parse_one(&self, owner: Option<ClassId>, s: &str) -> (Type, usize) {
        let bytes = s.as_bytes();
        let mut dims = 0;
        while bytes.get(dims) == Some(&b'[') {
            dims += 1;
        }
        let (mut ty, len) = match bytes.get(dims) {
            Some(b'L') => {
                let end = s[dims..].find(';').map_or(s.len(), |e| e + dims);
                let name = &s[dims + 1..end];
                let class = match owner {
                    Some(owner) => self.types.model.enter_class_in(Some(owner), name),
                    None => self
                        .types
                        .model
                        .find_in_any_module(name)
                        .unwrap_or_else(|| self.types.model.enter_class(ModuleId::UNNAMED, name)),
                };
                (Type::class(class), end + 1)
            }
            Some(b'V') => (Type::Void, dims + 1),
            Some(&c) => (
                PrimitiveType::from_descriptor(c).map_or(Type::Error, Type::Primitive),
                dims + 1,
            ),
            None => (Type::Error, dims),
        };
        for _ in 0..dims {
            ty = Type::array(ty);
        }
        (ty, len)
    }

    fn field_type(&mut self, owner: ClassId, desc: Symbol) -> Type {
        let key = (self.types.model.class_module(owner), desc);
        if let Some(t) = self.descriptors.fields.get(&key) {
            return t.clone();
        }
        let t = self.parse_one(Some(owner), desc.as_str()).0;
        self.descriptors.fields.insert(key, t.clone());
        t
    }

    fn parse_method_type(&self, owner: ClassId, desc: Symbol) -> (Vec<Type>, Type) {
        let s = desc.as_str();
        let mut params = Vec::new();
        let mut i = 1;
        while i < s.len() && s.as_bytes()[i] != b')' {
            let (t, len) = self.parse_one(Some(owner), &s[i..]);
            if len == 0 {
                break;
            }
            params.push(t);
            i += len;
        }
        let ret = self.parse_one(Some(owner), s.get(i + 1..).unwrap_or("V")).0;
        (params, ret)
    }

    fn method_type(&mut self, owner: ClassId, desc: Symbol) -> (Vec<Type>, Type) {
        let key = (self.types.model.class_module(owner), desc);
        if let Some(t) = self.descriptors.methods.get(&key) {
            return t.clone();
        }
        let out = self.parse_method_type(owner, desc);
        self.descriptors.methods.insert(key, out.clone());
        out
    }

    fn method_ret(&mut self, owner: ClassId, desc: Symbol) -> Type {
        let key = (self.types.model.class_module(owner), desc);
        if let Some(t) = self.descriptors.methods.get(&key) {
            return t.1.clone();
        }
        let out = self.parse_method_type(owner, desc);
        let ret = out.1.clone();
        self.descriptors.methods.insert(key, out);
        ret
    }

    #[cold]
    #[inline(never)]
    fn stored_type(&mut self, e: &Expr) -> Option<Type> {
        let (ExprKind::CompoundAssign { target, .. }
        | ExprKind::IncDec {
            target,
            prefix: true,
            ..
        }) = &e.kind
        else {
            return None;
        };
        let mut target = &**target;
        while let ExprKind::Seq { then, .. } = &target.kind {
            target = then;
        }
        match &target.kind {
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. }
                if target.ty.is_reference() =>
            {
                Some(self.field_type(field.owner, field.descriptor))
            }
            _ => None,
        }
    }

    fn accepts_stored(&mut self, e: &Expr, declared: &Type) -> bool {
        self.stored_type(e)
            .is_some_and(|ty| !self.needs_checkcast(&ty, declared))
    }

    #[cold]
    #[inline(never)]
    fn argument_type(&mut self, e: &Expr, param: Type, method: &MemberRef, i: usize) -> Type {
        if self.stored_type(e).is_some()
            && let Some(declared) = self
                .method_type(method.owner, method.descriptor)
                .0
                .get(i)
                .cloned()
            && self.accepts_stored(e, &declared)
        {
            return declared;
        }
        param
    }

    #[inline]
    fn erases_to_string(&self, t: &Type) -> bool {
        self.types.syms.is_string(t)
            || matches!(
                t,
                Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_)
            ) && self.types.syms.is_string(&self.erase(t))
    }

    fn is_erased(t: &Type) -> bool {
        match t {
            Type::Primitive(_) | Type::Void | Type::Null | Type::Error => true,
            Type::Class(c) => c.args.is_empty() && c.outer.is_none() && !c.union,
            Type::Array(c) => Self::is_erased(c),
            _ => false,
        }
    }

    #[inline]
    fn erase(&self, t: &Type) -> Type {
        if Self::is_erased(t) {
            t.clone()
        } else {
            self.types.erasure(t)
        }
    }

    fn erase_in_place(&self, t: &mut Type) {
        if !Self::is_erased(t) {
            *t = self.types.erasure(t);
        }
    }

    fn assignable(&self, s: &Type, t: &Type) -> bool {
        s == t
            || matches!(s, Type::Null | Type::Error)
            || matches!(t, Type::Error)
            || t.class_id() == Some(self.types.syms.object)
            || self.types.is_subtype(s, t)
    }

    fn convertible(&self, s: &Type, t: &Type) -> bool {
        match self.types.mt {
            Some(mt) => mt.is_convertible(s, t, &mut merapi_types::Warner::new()),
            None => self.assignable(s, &self.erase(t)),
        }
    }

    fn needs_checkcast(&self, s: &Type, t: &Type) -> bool {
        if !t.is_reference() || s.is_primitive() || matches!(s, Type::Error | Type::Void) {
            return false;
        }
        let s = self.erase(s);
        if s == *t || t.class_id() == Some(self.types.syms.object) {
            return false;
        }
        matches!(t, Type::Array(_)) || matches!(s, Type::Null) || !self.types.is_subtype(&s, t)
    }

    pub fn expr(&mut self, e: Expr, pt: Option<&Type>) -> Expr {
        let orig = pt.is_some_and(Type::is_primitive).then(|| e.ty.clone());
        let casts = self.moved_casts;
        let mut e = self.inner(e, pt);
        if self.moved_casts != casts {
            e.follow_leading();
        }
        if e.ty.is_primitive() || matches!(e.ty, Type::Void | Type::Null | Type::Error) {
            return e;
        }
        let target = match pt {
            Some(p) if p.is_primitive() => self.erase(orig.as_ref().expect("primitive target")),
            Some(p) => p.clone(),
            None => return e,
        };
        if let ExprKind::CompoundAssign { target: field, .. }
        | ExprKind::IncDec {
            target: field,
            prefix: true,
            ..
        } = &e.kind
            && self.needs_checkcast(&field.ty, &target)
            && !target
                .class_id()
                .is_some_and(|c| self.types.is_interface(c))
            && self.assignable(&e.ty, &target)
        {
            let pos = e.pos;
            let mut out = Expr::new(ExprKind::CheckCast(Box::new(e)), target, pos);
            out.literal = true;
            return out;
        }
        self.retype(e, target)
    }

    fn retype(&mut self, e: Expr, target: Type) -> Expr {
        if target.is_primitive() || self.assignable(&e.ty, &target) {
            return e;
        }
        if !self.types.syms.ecj && is_functional(&e) {
            return e;
        }
        self.cast(e, target)
    }

    fn cast(&mut self, e: Expr, target: Type) -> Expr {
        let pos = e.pos;
        let same_class = match (target.class_id(), e.ty.class_id()) {
            (Some(t), Some(s)) => {
                t == s || self.types.model.class_name(t) == self.types.model.class_name(s)
            }
            _ => false,
        };
        if !same_class {
            self.check_cast_access(&target, pos);
        }
        if e.start() != pos {
            self.moved_casts += 1;
        }
        Expr::new(ExprKind::CheckCast(Box::new(e)), target, pos)
    }

    #[cold]
    #[inline(never)]
    fn stored_branches(
        &mut self,
        branches: [&mut Box<Expr>; 2],
        ty: Type,
        pt: Option<&Type>,
    ) -> Type {
        let kept = pt.filter(|pt| {
            self.erased_yields
                && !self.types.syms.ecj
                && pt.is_reference()
                && ty.is_reference()
                && self.assignable(&ty, pt)
        });
        let mut result = &ty;
        for branch in branches {
            let target = kept.filter(|pt| self.accepts_stored(branch, pt));
            result = target.unwrap_or(result);
            self.sub(branch, Some(target.unwrap_or(&ty)));
        }
        result.clone()
    }

    fn sub(&mut self, e: &mut Box<Expr>, pt: Option<&Type>) {
        let v = boxed_take(e);
        **e = self.expr(v, pt);
    }

    fn sub_erased(&mut self, e: &mut Box<Expr>) {
        let pt = self.erase(&e.ty);
        self.sub(e, Some(&pt));
    }

    fn selected(&mut self, first: &mut Box<Expr>, then: &Expr) {
        match then.kind {
            ExprKind::StaticField { .. }
            | ExprKind::Invoke {
                kind: InvokeKind::Static,
                ..
            } => self.sub_erased(first),
            _ => self.sub(first, None),
        }
    }

    fn lvalue(&mut self, mut e: Expr) -> Expr {
        let casts = self.moved_casts;
        match &mut e.kind {
            ExprKind::Local(id) => {
                e.ty = self.erase(&self.locals[id.index()].ty);
            }
            ExprKind::Field {
                receiver, field, ..
            } => {
                self.sub_erased(receiver);
                e.ty = self.field_type(field.owner, field.descriptor);
            }
            ExprKind::StaticField { field, .. } => {
                e.ty = self.field_type(field.owner, field.descriptor);
            }
            ExprKind::ArrayElement { array, index } => {
                self.sub_erased(array);
                self.sub(index, None);
                e.ty = match &array.ty {
                    Type::Array(c) => (**c).clone(),
                    _ => self.erase(&e.ty),
                };
            }
            ExprKind::Seq { first, then } => {
                self.selected(first, then);
                let t = boxed_take(then);
                **then = self.lvalue(t);
                e.ty = then.ty.clone();
            }
            _ => {
                e = self.inner(e, None);
            }
        }
        if self.moved_casts != casts {
            e.follow_leading();
        }
        e
    }

    fn inner(&mut self, mut e: Expr, pt: Option<&Type>) -> Expr {
        let types = self.types;
        match &mut e.kind {
            ExprKind::Const
            | ExprKind::Null
            | ExprKind::This
            | ExprKind::AssertionsDisabled
            | ExprKind::OuterThis { .. }
            | ExprKind::Captured { .. }
            | ExprKind::Error => {
                self.erase_in_place(&mut e.ty);
            }
            ExprKind::NullCheck(a) if e.literal => {
                e.literal = false;
                self.erase_in_place(&mut e.ty);
                let v = boxed_take(a);
                let v = self.expr(v, None);
                **a = self.cast(v, e.ty.clone());
            }
            ExprKind::NullCheck(a) | ExprKind::SelectorCheck(a) | ExprKind::Guarded(a) => {
                self.sub_erased(a);
                self.erase_in_place(&mut e.ty);
            }
            ExprKind::Bootstrap(call) => {
                for a in call.args.iter_mut() {
                    let v = take(a);
                    let pt = self.erase(&v.ty);
                    *a = self.expr(v, Some(&pt));
                }
                self.erase_in_place(&mut e.ty);
            }
            ExprKind::ClassLit(t) => {
                self.erase_in_place(t);
                self.erase_in_place(&mut e.ty);
            }
            ExprKind::Local(_) | ExprKind::StaticField { .. } | ExprKind::Field { .. } => {
                return self.lvalue(e);
            }
            ExprKind::ArrayElement { .. } => return self.lvalue(e),
            ExprKind::ArrayLength(a) => self.sub_erased(a),
            ExprKind::Invoke {
                receiver,
                method,
                args,
                param_types,
                ..
            } => {
                if let Some(r) = receiver {
                    self.sub_erased(r);
                }
                let owner = method.owner;
                let descriptor = method.descriptor;
                if param_types.len() == args.len() {
                    let ret = self.method_ret(owner, descriptor);
                    for (i, (a, p)) in args.iter_mut().zip(param_types.iter()).enumerate() {
                        let mut target = self.erase(p);
                        if updates_field(a) {
                            target = self.argument_type(a, target, method, i);
                        }
                        let v = take(a);
                        *a = self.expr(v, Some(&target));
                    }
                    e.ty = ret;
                } else {
                    let (declared, ret) = self.method_type(owner, descriptor);
                    for (a, p) in args.iter_mut().zip(declared.iter()) {
                        let v = take(a);
                        *a = self.expr(v, Some(p));
                    }
                    e.ty = ret;
                }
            }
            ExprKind::New {
                args,
                param_types,
                ctor,
                ..
            } => {
                let owner = ctor.owner;
                let descriptor = ctor.descriptor;
                if param_types.len() == args.len() {
                    for (i, (a, p)) in args.iter_mut().zip(param_types.iter()).enumerate() {
                        let mut target = self.erase(p);
                        if updates_field(a) {
                            target = self.argument_type(a, target, ctor, i);
                        }
                        let v = take(a);
                        *a = self.expr(v, Some(&target));
                    }
                } else {
                    let (declared, _) = self.method_type(owner, descriptor);
                    for (a, p) in args.iter_mut().zip(declared.iter()) {
                        let v = take(a);
                        *a = self.expr(v, Some(p));
                    }
                }
                self.erase_in_place(&mut e.ty);
            }
            ExprKind::NewArray { dims } => {
                for d in dims.iter_mut() {
                    let v = take(d);
                    *d = self.expr(v, None);
                }
                self.erase_in_place(&mut e.ty);
            }
            ExprKind::ArrayLiteral { elements } => {
                let ty = self.erase(&e.ty);
                let component = match &ty {
                    Type::Array(c) => Some((**c).clone()),
                    _ => None,
                };
                for el in elements.iter_mut() {
                    let v = take(el);
                    *el = self.expr(v, component.as_ref());
                }
                e.ty = ty;
            }
            ExprKind::Unary { operand, .. } => self.sub(operand, None),
            ExprKind::Not(x) => self.sub(x, None),
            ExprKind::Convert { expr, .. } => self.sub(expr, None),
            ExprKind::Box { expr, .. } => self.sub(expr, None),
            ExprKind::Unbox { expr, prim } => {
                let boxed = types.syms.boxed(*prim);
                self.sub(expr, Some(&boxed));
            }
            ExprKind::Binary { lhs, rhs, .. }
            | ExprKind::RefCompare { lhs, rhs, .. }
            | ExprKind::CondAnd(lhs, rhs)
            | ExprKind::CondOr(lhs, rhs) => {
                self.sub(lhs, None);
                self.sub(rhs, None);
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                let ty = self.erase(&e.ty);
                self.sub(cond, None);
                if updates_field(then) || updates_field(otherwise) {
                    e.ty = self.stored_branches([then, otherwise], ty, pt);
                } else {
                    self.sub(then, Some(&ty));
                    self.sub(otherwise, Some(&ty));
                    e.ty = ty;
                }
            }
            ExprKind::InstanceOf { expr, test } => {
                self.sub(expr, None);
                self.erase_in_place(test);
            }
            ExprKind::PatternTest {
                expr,
                pattern,
                unerased,
            } => {
                let original = self.erase(&expr.ty);
                self.sub(expr, None);
                if pattern.ty.is_primitive() && expr.ty != original {
                    *unerased = Some(original);
                }
            }
            ExprKind::Switch(sw) => {
                let ty = self.erase(&e.ty);
                let boolean = Type::Primitive(PrimitiveType::Boolean);
                self.at_erased(&mut sw.selector);
                let pt = if self.erased_yields {
                    ty.clone()
                } else {
                    e.ty.clone()
                };
                self.yields.push((sw.target, pt));
                for c in sw.cases.iter_mut() {
                    if let Some(g) = &mut c.guard {
                        self.at(g, Some(&boolean));
                    }
                    for st in c.stmts.iter_mut() {
                        self.stmt(st);
                    }
                }
                self.yields.pop();
                e.ty = ty;
            }
            ExprKind::Let { stmts, expr } => {
                for st in stmts.iter_mut() {
                    self.stmt(st);
                }
                self.sub_erased(expr);
                e.ty = expr.ty.clone();
            }
            ExprKind::CheckCast(inner) => {
                let target = self.erase(&e.ty);
                let v = boxed_take(inner);
                let mut v = if target.is_primitive() {
                    self.expr(v, Some(&target))
                } else if e.literal {
                    let view = self.erase(&v.ty);
                    let v = self.expr(v, Some(&view));
                    if !self.assignable(&v.ty, &target) {
                        self.check_cast_access(&target, e.pos);
                    }
                    v
                } else {
                    self.inner(v, None)
                };
                if let Type::Intersection(i) = &e.ty
                    && !types.syms.ecj
                {
                    let expected = pt.and_then(Type::class_id);
                    for c in i.explicit_components() {
                        let component = self.erase(c);
                        if component != target
                            && (expected.is_none() || expected != component.class_id())
                            && !self.assignable(&v.ty, &component)
                        {
                            v = Expr::new(ExprKind::CheckCast(Box::new(v)), component, e.pos);
                        }
                    }
                }
                e.literal = !self.needs_checkcast(&v.ty, &target);
                **inner = v;
                e.ty = target;
            }
            ExprKind::StringConcat(parts) => {
                let string = types.syms.string_type();
                for p in parts.iter_mut() {
                    let v = take(p);
                    let pt = (self.erases_to_string(&v.ty)
                        && !matches!(v.kind, ExprKind::CompoundAssign { .. }))
                    .then_some(&string);
                    *p = self.expr(v, pt);
                }
                e.ty = string;
            }
            ExprKind::Seq { first, then } => {
                self.selected(first, then);
                let t = boxed_take(then);
                **then = self.inner(t, None);
                e.ty = then.ty.clone();
            }
            ExprKind::Assign { target, value } => {
                let t = boxed_take(target);
                **target = self.lvalue(t);
                let pt = target.ty.clone();
                self.sub(value, Some(&pt));
                e.ty = pt;
            }
            ExprKind::CompoundAssign {
                target,
                value,
                operand,
                ..
            } => {
                let t = boxed_take(target);
                let view = self.erase(&t.ty);
                **target = self.lvalue(t);
                let string = types.syms.string_type();
                let pt = (*operand == Operand::String
                    && self.erases_to_string(&value.ty)
                    && !matches!(value.kind, ExprKind::CompoundAssign { .. }))
                .then_some(&string);
                self.sub(value, pt);
                e.ty = view;
            }
            ExprKind::IncDec { target, .. } => {
                let t = boxed_take(target);
                let view = self.erase(&t.ty);
                **target = self.lvalue(t);
                e.ty = view;
            }
            ExprKind::Lambda(l) => {
                let ret = self.erase(&l.func.desc_ret);
                let saved = std::mem::replace(&mut self.ret, ret);
                self.block(&mut l.body);
                self.ret = saved;
                e.ty = Type::class(l.func.iface);
            }
            ExprKind::MethodRef(m) => {
                if let Some(r) = &mut m.receiver {
                    let erased = self.erase(&r.ty);
                    let owner = Type::class(m.method.owner);
                    let compound =
                        !self.types.syms.ecj && self.types.upper_intersection(&r.ty).is_some();
                    let target = if !compound && self.types.is_subtype(&erased, &owner) {
                        erased
                    } else {
                        owner
                    };
                    match &mut r.kind {
                        ExprKind::NullCheck(inner) => {
                            self.sub(inner, Some(&target));
                            r.ty = match compound {
                                true => inner.ty.clone(),
                                false => target,
                            };
                        }
                        _ => self.sub(r, Some(&target)),
                    }
                }
                e.ty = Type::class(m.func.iface);
            }
            ExprKind::Indy(i) => {
                for a in i.args.iter_mut() {
                    let pt = self.erase(&a.ty);
                    let v = take(a);
                    *a = self.expr(v, Some(&pt));
                }
                e.ty = Type::class(i.func.iface);
            }
        }
        e
    }

    pub fn block(&mut self, b: &mut Block) {
        for s in b.stmts.iter_mut() {
            self.stmt(s);
        }
    }

    fn opt(&mut self, e: &mut Option<Expr>, pt: Option<&Type>) {
        if let Some(x) = e.take() {
            *e = Some(self.expr(x, pt));
        }
    }

    fn at(&mut self, e: &mut Expr, pt: Option<&Type>) {
        let v = take(e);
        *e = self.expr(v, pt);
    }

    fn retype_yield(&mut self, value: &mut Expr, pt: Type) {
        if value.ty.is_primitive() || pt.is_primitive() {
            return;
        }
        let v = take(value);
        *value = if self.erased_yields {
            self.retype(v, pt)
        } else if self.convertible(&v.ty, &pt) {
            v
        } else {
            let target = self.erase(&pt);
            self.cast(v, target)
        };
    }

    fn at_erased(&mut self, e: &mut Expr) {
        let pt = self.erase(&e.ty);
        self.at(e, Some(&pt));
    }

    fn iterated_element(&self, init: &Option<Expr>) -> bool {
        matches!(
            init,
            Some(Expr {
                kind: ExprKind::CheckCast(call),
                ..
            }) if matches!(
                &call.kind,
                ExprKind::Invoke {
                    receiver: Some(r),
                    ..
                } if matches!(r.kind, ExprKind::Local(id) if self.locals[id.index()].synthetic)
            )
        )
    }

    pub fn stmt(&mut self, s: &mut Stmt) {
        let boolean = Type::Primitive(PrimitiveType::Boolean);
        match &mut s.kind {
            StmtKind::Expr(e) => self.at(e, None),
            StmtKind::Local { local, init } => {
                if init.is_some() {
                    let pt = self.erase(&self.locals[local.index()].ty);
                    let mark = self.diags.len();
                    self.opt(init, Some(&pt));
                    if self.diags.len() > mark && self.iterated_element(init) {
                        if self.array_foreach_cast || self.types.syms.ecj {
                            self.diags[mark..].iter_mut().for_each(|d| d.lower = true);
                        } else {
                            self.diags.truncate(mark);
                        }
                    }
                }
            }
            StmtKind::Block(b) | StmtKind::PatternCatch { body: b, .. } => self.block(b),
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.at(cond, Some(&boolean));
                self.stmt(then);
                if let Some(o) = otherwise {
                    self.stmt(o);
                }
            }
            StmtKind::While { cond, body, .. } | StmtKind::DoWhile { cond, body, .. } => {
                self.at(cond, Some(&boolean));
                self.stmt(body);
            }
            StmtKind::For {
                init,
                cond,
                update,
                body,
                ..
            } => {
                for i in init.iter_mut() {
                    self.stmt(i);
                }
                self.opt(cond, Some(&boolean));
                for u in update.iter_mut() {
                    self.stmt(u);
                }
                self.stmt(body);
            }
            StmtKind::ForEachArray {
                var,
                array,
                cast,
                body,
                ..
            } => {
                self.at_erased(array);
                if self.array_foreach_cast
                    && let Type::Array(component) = &array.ty
                    && component.is_reference()
                {
                    let ty = self.erase(&self.locals[var.index()].ty);
                    *cast = ty.is_reference() && !self.assignable(component, &ty);
                }
                self.stmt(body);
            }
            StmtKind::Labeled { body, .. } => self.stmt(body),
            StmtKind::Return(e) => {
                if e.is_some() {
                    let ret = self.ret.clone();
                    self.opt(e, Some(&ret));
                }
            }
            StmtKind::Throw(e) => self.at_erased(e),
            StmtKind::Try(t) => {
                for r in t.resources.iter_mut() {
                    let pt = self.erase(&self.locals[r.var.index()].ty);
                    self.at(&mut r.init, Some(&pt));
                }
                self.block(&mut t.body);
                for c in t.catches.iter_mut() {
                    self.block(&mut c.body);
                }
                if let Some(f) = &mut t.finalizer {
                    self.block(f);
                }
            }
            StmtKind::Switch(sw) => {
                self.at_erased(&mut sw.selector);
                for c in sw.cases.iter_mut() {
                    if let Some(g) = &mut c.guard {
                        self.at(g, Some(&boolean));
                    }
                    for st in c.stmts.iter_mut() {
                        self.stmt(st);
                    }
                }
            }
            StmtKind::Yield { target, value } => {
                let pt = self
                    .yields
                    .iter()
                    .rev()
                    .find(|(t, _)| t == target)
                    .map(|(_, t)| t.clone());
                if self.types.syms.ecj {
                    self.at(value, pt.as_ref());
                    return;
                }
                self.at_erased(value);
                if let Some(pt) = pt {
                    self.retype_yield(value, pt);
                }
            }
            StmtKind::Synchronized { lock, body, .. } => {
                match updates_field(lock)
                    .then(|| self.stored_type(lock))
                    .flatten()
                {
                    Some(ty) => self.at(lock, Some(&ty)),
                    None => self.at_erased(lock),
                }
                self.block(body);
            }
            StmtKind::Assert { cond, detail, .. } => {
                self.at(cond, Some(&boolean));
                if let Some(d) = detail {
                    self.at_erased(d);
                }
            }
            StmtKind::Break(_)
            | StmtKind::Continue(_)
            | StmtKind::Empty
            | StmtKind::LocalClass { .. } => {}
        }
    }
}

fn is_functional(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lambda(_) | ExprKind::MethodRef(_) => true,
        ExprKind::Seq { then, .. } => is_functional(then),
        _ => false,
    }
}

impl TransTypes<'_, '_> {
    fn hides(&self, from: ClassId, t: &Type) -> bool {
        if let Type::Intersection(i) = t
            && i.components.iter().any(|c| self.hides(from, c))
        {
            return true;
        }
        self.types
            .erasure(t)
            .class_id()
            .is_some_and(|c| self.hidden_from(from, c))
    }

    fn member_hides(&self, from: ClassId, m: &MemberRef) -> bool {
        if self.hidden_from(from, m.owner) {
            return true;
        }
        let desc = m.descriptor.as_str();
        let mut at = usize::from(desc.starts_with('('));
        while at < desc.len() {
            if desc.as_bytes()[at] == b')' {
                at += 1;
                continue;
            }
            let (ty, len) = self.parse_one(Some(m.owner), &desc[at..]);
            if len == 0 || self.hides(from, &ty) {
                return len != 0;
            }
            at += len;
        }
        false
    }

    fn functional_hides(&self, from: ClassId, f: &Functional) -> bool {
        self.hidden_from(from, f.iface)
            || f.markers.iter().any(|&c| self.hidden_from(from, c))
            || self.hides(from, &f.target)
            || self.hides(from, &f.desc_ret)
            || f.desc_params.iter().any(|t| self.hides(from, t))
    }

    fn expr_hides(&self, from: ClassId, e: &Expr) -> bool {
        if self.hides(from, &e.ty) {
            return true;
        }
        match &e.kind {
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
                self.member_hides(from, field)
            }
            ExprKind::Invoke {
                method,
                param_types,
                ..
            } => self.member_hides(from, method) || param_types.iter().any(|t| self.hides(from, t)),
            ExprKind::New {
                ctor, param_types, ..
            } => self.member_hides(from, ctor) || param_types.iter().any(|t| self.hides(from, t)),
            ExprKind::Lambda(l) => self.functional_hides(from, &l.func),
            ExprKind::MethodRef(m) => {
                self.functional_hides(from, &m.func) || self.member_hides(from, &m.method)
            }
            ExprKind::Indy(i) => {
                self.functional_hides(from, &i.func) || self.member_hides(from, &i.implementation)
            }
            _ => false,
        }
    }
}

pub fn ecj_cast_errors(types: &Types<'_>, unit: &ClassUnit) -> Vec<Diagnostic> {
    let tt = TransTypes::new(types, &[], &Type::Void);
    let mut hidden = false;
    crate::nested::walk_unit(unit, &mut |e, _| {
        hidden = hidden || tt.expr_hides(unit.class, e);
    });
    if !hidden {
        return Vec::new();
    }
    translate_class(types, &mut unit.clone(), 0)
}

pub fn translate_class(types: &Types<'_>, unit: &mut ClassUnit, javac: u32) -> Vec<Diagnostic> {
    crate::types::clear_captures();
    let class = Some((unit.class, unit.file));
    let erased_yields = types.syms.ecj || javac >= 25;
    let array_foreach_cast = javac >= ARRAY_FOREACH_CAST_SINCE;
    let mut diags = Vec::new();
    let mut descriptors = Descriptors::default();
    for m in unit.methods.iter_mut() {
        let Some(body) = &mut m.body else {
            continue;
        };
        let mut tt = TransTypes::new(types, &m.locals, &m.ret);
        tt.class = class;
        tt.descriptors = std::mem::take(&mut descriptors);
        tt.erased_yields = erased_yields;
        tt.array_foreach_cast = array_foreach_cast;
        tt.block(body);
        diags.append(&mut tt.diags);
        descriptors = tt.descriptors;
    }
    for init in unit.initializers.iter_mut() {
        match init {
            Initializer::Field {
                field,
                value,
                locals,
                ..
            } => {
                let mut tt = TransTypes::new(types, locals, &Type::Void);
                tt.class = class;
                tt.descriptors = std::mem::take(&mut descriptors);
                tt.erased_yields = erased_yields;
                tt.array_foreach_cast = array_foreach_cast;
                let pt = tt.field_type(field.owner, field.descriptor);
                let v = take(value);
                *value = tt.expr(v, Some(&pt));
                diags.append(&mut tt.diags);
                descriptors = tt.descriptors;
            }
            Initializer::Block { locals, body, .. } => {
                let mut tt = TransTypes::new(types, locals, &Type::Void);
                tt.class = class;
                tt.descriptors = std::mem::take(&mut descriptors);
                tt.erased_yields = erased_yields;
                tt.array_foreach_cast = array_foreach_cast;
                tt.block(body);
                diags.append(&mut tt.diags);
                descriptors = tt.descriptors;
            }
        }
    }
    diags
}
