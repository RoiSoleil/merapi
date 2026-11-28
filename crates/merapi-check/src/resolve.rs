use merapi_diag::MessageKey;
use merapi_model::{
    ClassId, ConstValue, FieldId, FieldLookup, Flags, ModuleId, PrimitiveType, Type,
};
use merapi_span::{Span, Symbol, TextSize};
use merapi_syntax::SyntaxNode;
use merapi_syntax::SyntaxToken;
use merapi_syntax::ast;

use crate::attr::{Attr, ClassCx};
use crate::enter::Lookup;
use crate::ir::*;
use crate::messages;
use crate::types::prim_widens;

pub enum Resolved {
    Value(Expr),
    Type(ClassId),
    Package(String),
    Error,
}

#[derive(Clone, Debug)]
pub struct Cand {
    pub owner: ClassId,
    pub name: Symbol,
    pub params: Vec<Type>,
    pub varargs: bool,
    pub flags: Flags,
    pub ret: Type,
    pub descriptor: Symbol,
    pub thrown: Box<[Type]>,
}

pub fn thrown_types(info: &merapi_model::MethodInfo, model: &merapi_model::Model) -> Box<[Type]> {
    info.throws
        .iter()
        .filter(|t| !matches!(t, Type::TypeVar(_)))
        .map(|t| t.erasure(model))
        .collect()
}

impl Cand {
    pub fn is_static(&self) -> bool {
        self.flags.contains(Flags::STATIC)
    }

    fn vararg_param(&self, i: usize) -> Type {
        let n = self.params.len();
        if i + 1 < n {
            return self.params[i].clone();
        }
        match self.params.last() {
            Some(Type::Array(c)) => (**c).clone(),
            Some(t) => t.clone(),
            None => Type::Error,
        }
    }
}

pub enum Selection {
    Found(usize, u8),
    Ambiguous(usize, usize),
    None,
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

pub fn first_unimplemented(cx: &ClassCx<'_>) -> Option<(String, ClassId)> {
    let model = cx.model;
    let supers = model.self_and_supertypes(cx.class).ok()?;
    for &s in supers.iter().skip(1) {
        let Ok(info) = model.complete(s) else {
            continue;
        };
        for m in info.methods.iter() {
            if !m.flags.contains(Flags::ABSTRACT) || m.flags.contains(Flags::STATIC) {
                continue;
            }
            let erased: Vec<Type> = m.params.iter().map(|p| p.erasure(model)).collect();
            let implemented = supers.iter().any(|&c| {
                model.complete(c).is_ok_and(|ci| {
                    ci.methods.iter().any(|o| {
                        o.name == m.name
                            && !o.flags.contains(Flags::ABSTRACT)
                            && !o.flags.contains(Flags::STATIC)
                            && o.params.len() == erased.len()
                            && o.params
                                .iter()
                                .zip(&erased)
                                .all(|(a, b)| a.erasure(model) == *b)
                    })
                })
            });
            if !implemented {
                let desc = format!("{}({})", m.name, cx.types.display_list(&erased));
                return Some((desc, s));
            }
        }
    }
    None
}

impl Attr<'_, '_> {
    pub fn accessible(&self, owner: ClassId, flags: Flags, site: ClassId) -> bool {
        let model = self.model();
        let me = self.cx.class;
        if flags.contains(Flags::PUBLIC) || owner == me {
            return true;
        }
        if flags.contains(Flags::PRIVATE) {
            return false;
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
        self.types().is_subclass(me, owner)
            && !self.cx.info.is_interface()
            && (flags.contains(Flags::STATIC) || self.types().is_subclass(site, me))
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

    pub fn class_accessible(&self, class: ClassId) -> bool {
        let package = self.cx.sources.files[self.cx.scope.file_index].package;
        self.cx.sources.class_visible(self.model(), class, package)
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

    pub fn field_expr(
        &mut self,
        site: ClassId,
        field: FieldId,
        receiver: Option<Expr>,
        pos: TextSize,
        at: Span,
        explicit_type: bool,
    ) -> Expr {
        let model = self.model();
        let Some(info) = model.field(field) else {
            return Expr::error(pos);
        };
        let ty = info.ty.erasure(model);
        let name = info.name;
        let is_static = info.flags.contains(Flags::STATIC);
        let flags = info.flags;
        let descriptor = Symbol::intern(&ty.descriptor(model));
        let is_super = receiver.as_ref().is_some_and(|r| {
            matches!(r.kind, ExprKind::This) && r.ty != Type::class(self.cx.class)
        });
        let prev = std::mem::replace(&mut self.select_super, is_super);
        let ok = self.accessible(field.class, flags, site);
        self.select_super = prev;
        if !ok {
            let key = Self::access_error_key(flags);
            let owner = self.types().simple_name(field.class);
            self.error(key, at, &[name.to_string(), owner]);
            return Expr::error(pos);
        }
        let owner_is_interface = self.types().is_interface(site);
        let member = MemberRef {
            owner: site,
            name,
            descriptor,
            owner_is_interface,
        };
        let constant = self.field_constant(field, &ty);
        let this_type = Type::class(self.cx.class);
        let named = match &receiver {
            None => !explicit_type,
            Some(r) => matches!(r.kind, ExprKind::This) && r.ty == this_type,
        };
        if is_static {
            let mut e = Expr::new(
                ExprKind::StaticField {
                    field: member,
                    named,
                },
                ty,
                pos,
            );
            e.constant = constant;
            match receiver {
                Some(r) if !matches!(r.kind, ExprKind::This) => Expr::new(
                    ExprKind::Seq {
                        first: Box::new(r),
                        then: Box::new(e.clone()),
                    },
                    e.ty.clone(),
                    pos,
                ),
                _ => e,
            }
        } else {
            if explicit_type {
                self.error(messages::NON_STATIC_VAR, at, &[name.to_string()]);
                return Expr::error(pos);
            }
            let receiver = match receiver {
                Some(r) => r,
                None => {
                    if self.is_static {
                        self.error(messages::NON_STATIC_VAR, at, &[name.to_string()]);
                        return Expr::error(pos);
                    }
                    if self.in_prologue {
                        self.error(
                            messages::CANT_REF_BEFORE_CTOR_CALLED,
                            at,
                            &[name.to_string()],
                        );
                    }
                    Expr::new(ExprKind::This, Type::class(self.cx.class), pos)
                }
            };
            let mut e = Expr::new(
                ExprKind::Field {
                    receiver: Box::new(receiver),
                    field: member,
                    named,
                },
                ty,
                pos,
            );
            if constant.is_some()
                && matches!(e.kind, ExprKind::Field { ref receiver, .. } if matches!(receiver.kind, ExprKind::This))
            {
                e.constant = constant;
            }
            e
        }
    }

    pub fn local_expr(&self, id: LocalId, pos: TextSize) -> Expr {
        let ty = self.locals[id.index()].ty.clone();
        let mut e = Expr::new(ExprKind::Local(id), ty, pos);
        e.constant = self.info[id.index()].constant.clone();
        e
    }

    pub fn resolve_simple(
        &mut self,
        tok: &SyntaxToken,
        node: &SyntaxNode,
        allow_type: bool,
        allow_pkg: bool,
    ) -> Resolved {
        let name = ast::token_name(tok).to_string();
        let sym = Symbol::intern(&name);
        let pos = tok.text_range().start();
        let at = self.span_at(pos, node);
        if let Some(id) = self.lookup_local(sym) {
            return Resolved::Value(self.local_expr(id, pos));
        }
        let model = self.model();
        let mut inaccessible = None;
        if let Ok(FieldLookup::Found(f)) = model.find_field(self.cx.class, &name) {
            let visible = model
                .field(f)
                .is_some_and(|i| self.accessible(f.class, i.flags, self.cx.class));
            if visible || !(allow_type || allow_pkg) {
                let e = self.field_expr(self.cx.class, f, None, pos, at, false);
                return Resolved::Value(e);
            }
            inaccessible = Some(f);
        }
        let scope = self.cx.sources.scope(model, self.cx.scope.file_index);
        let statics: Vec<ClassId> = scope
            .static_single
            .iter()
            .filter(|(_, n)| *n == sym)
            .map(|(c, _)| *c)
            .chain(scope.static_on_demand.iter().copied())
            .collect();
        for c in statics {
            if let Ok(FieldLookup::Found(f)) = model.find_field(c, &name)
                && model
                    .field(f)
                    .is_some_and(|i| i.flags.contains(Flags::STATIC))
            {
                let e = self.field_expr(c, f, None, pos, at, true);
                return Resolved::Value(e);
            }
        }
        if allow_type {
            match self.cx.scope.find_type(&name) {
                Lookup::Found(c) => return Resolved::Type(c),
                Lookup::Ambiguous | Lookup::NotFound => {}
            }
        }
        if allow_pkg {
            return Resolved::Package(name);
        }
        if let Some(f) = inaccessible {
            let e = self.field_expr(self.cx.class, f, None, pos, at, false);
            return Resolved::Value(e);
        }
        let location = self.location();
        self.error(messages::CANT_RESOLVE_VAR, at, &[name, location]);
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
        let name = ast::token_name(tok).to_string();
        let pos = crate::attr::pref(node);
        let at = self.span_at(pos, node);
        let model = self.model();
        match site {
            Resolved::Error => Resolved::Error,
            Resolved::Package(p) => {
                let internal = format!("{}/{}", p.replace('.', "/"), name);
                if let Some(c) = model.find(&internal) {
                    if !self.class_accessible(c) {
                        self.error(messages::CLASS_NOT_PUBLIC, at, &[name, p]);
                        return Resolved::Error;
                    }
                    return Resolved::Type(c);
                }
                if allow_pkg {
                    return Resolved::Package(format!("{p}.{name}"));
                }
                let pid = model.lookup_package(ModuleId::UNNAMED, &p.replace('.', "/"));
                let has_sources = self
                    .cx
                    .sources
                    .files
                    .iter()
                    .any(|f| f.package.as_str() == p.replace('.', "/"));
                if !model.package_exists(pid) && !has_sources {
                    self.error(messages::PACKAGE_DOES_NOT_EXIST, at, &[p]);
                } else {
                    self.error(
                        messages::CANT_RESOLVE_TYPE,
                        at,
                        &[name, format!("package {p}")],
                    );
                }
                Resolved::Error
            }
            Resolved::Type(c) => {
                if let Ok(FieldLookup::Found(f)) = model.find_field(c, &name) {
                    return Resolved::Value(self.field_expr(c, f, None, pos, at, true));
                }
                if allow_type && let Some(m) = self.cx.scope.member_type(c, &name) {
                    return Resolved::Type(m);
                }
                let location = self.types().location(c);
                self.error(messages::CANT_RESOLVE_VAR, at, &[name, location]);
                Resolved::Error
            }
            Resolved::Value(e) => {
                if e.is_error() {
                    return Resolved::Error;
                }
                match &e.ty {
                    Type::Array(_) if name == "length" => Resolved::Value(Expr::new(
                        ExprKind::ArrayLength(Box::new(e)),
                        Type::Primitive(PrimitiveType::Int),
                        pos,
                    )),
                    Type::Class(c) => {
                        let class = c.class;
                        if let Ok(FieldLookup::Found(f)) = model.find_field(class, &name) {
                            return Resolved::Value(self.field_expr(
                                class,
                                f,
                                Some(e),
                                pos,
                                at,
                                false,
                            ));
                        }
                        let location = self.value_location(&e, site_node);
                        self.error(messages::CANT_RESOLVE_VAR, at, &[name, location]);
                        Resolved::Error
                    }
                    Type::Primitive(p) => {
                        self.error(messages::CANT_DEREF, at, &[p.keyword().to_string(), name]);
                        Resolved::Error
                    }
                    other => {
                        let location = format!("class {}", self.display(other));
                        self.error(messages::CANT_RESOLVE_VAR, at, &[name, location]);
                        Resolved::Error
                    }
                }
            }
        }
    }

    pub fn value_location(&self, e: &Expr, site_node: &SyntaxNode) -> String {
        let var_name = match &e.kind {
            ExprKind::Local(id) => Some(self.locals[id.index()].name.to_string()),
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
                Some(field.name.to_string())
            }
            _ => None,
        };
        let _ = site_node;
        match (var_name, e.ty.class_id()) {
            (Some(n), _) => format!("variable {} of type {}", n, self.display(&e.ty)),
            (None, Some(c)) => self.types().location(c),
            (None, None) => format!("class {}", self.display(&e.ty)),
        }
    }

    pub fn method_candidates(&self, site: ClassId, name: &str) -> (Vec<Cand>, Option<Flags>) {
        let model = self.model();
        let mut out: Vec<Cand> = Vec::new();
        let mut hidden = None;
        let mut ids = model.methods_named(site, name).unwrap_or_default();
        if self.types().is_interface(site) {
            ids.extend(
                model
                    .declared_methods(self.syms().object, name)
                    .unwrap_or_default(),
            );
        }
        for id in ids {
            let Some(info) = model.method(id) else {
                continue;
            };
            if info
                .flags
                .intersects(Flags(Flags::BRIDGE.0 | Flags::SYNTHETIC.0))
            {
                continue;
            }
            if id.class != site
                && info.flags.contains(Flags::STATIC)
                && self.types().is_interface(id.class)
            {
                continue;
            }
            let params: Vec<Type> = info.params.iter().map(|p| p.erasure(model)).collect();
            if let Some(i) = out
                .iter()
                .position(|c| c.params == params && c.name == info.name)
            {
                if out[i].flags.contains(Flags::ABSTRACT) && info.flags.contains(Flags::ABSTRACT) {
                    let other = thrown_types(info, model);
                    let merged = self.intersect_thrown(&out[i].thrown, &other);
                    out[i].thrown = merged.into_boxed_slice();
                }
                continue;
            }
            if !self.accessible(id.class, info.flags, site) {
                hidden = hidden.or(Some(info.flags));
                continue;
            }
            out.push(Cand {
                owner: id.class,
                name: info.name,
                params,
                varargs: info.is_varargs(),
                flags: info.flags,
                ret: info.ret.erasure(model),
                descriptor: info.descriptor,
                thrown: thrown_types(info, model),
            });
        }
        (out, hidden)
    }

    fn intersect_thrown(&self, a: &[Type], b: &[Type]) -> Vec<Type> {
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

    pub fn ctor_candidates(&self, class: ClassId) -> (Vec<Cand>, Option<Flags>) {
        let model = self.model();
        let mut out = Vec::new();
        let mut hidden = None;
        for id in model.declared_methods(class, "<init>").unwrap_or_default() {
            let Some(info) = model.method(id) else {
                continue;
            };
            if info.flags.contains(Flags::SYNTHETIC) {
                continue;
            }
            if !self.accessible(class, info.flags, class) {
                hidden = hidden.or(Some(info.flags));
                continue;
            }
            out.push(Cand {
                owner: class,
                name: info.name,
                params: info.params.iter().map(|p| p.erasure(model)).collect(),
                varargs: info.is_varargs(),
                flags: info.flags,
                ret: Type::Void,
                descriptor: info.descriptor,
                thrown: thrown_types(info, model),
            });
        }
        (out, hidden)
    }

    pub fn compatible(&self, arg: &Expr, param: &Type, loose: bool) -> bool {
        let syms = self.syms();
        match (&arg.ty, param) {
            (Type::Error, _) | (_, Type::Error) => true,
            (Type::Primitive(a), Type::Primitive(b)) => prim_widens(*a, *b),
            (Type::Primitive(a), t) => loose && self.types().is_subtype(&syms.boxed(*a), t),
            (s, Type::Primitive(b)) => loose && syms.unboxed(s).is_some_and(|a| prim_widens(a, *b)),
            (Type::Void, _) => false,
            (s, t) => self.types().is_subtype(s, t),
        }
    }

    fn applicable(&self, c: &Cand, args: &[Expr], phase: u8) -> bool {
        match phase {
            1 | 2 => {
                c.params.len() == args.len()
                    && args
                        .iter()
                        .zip(&c.params)
                        .all(|(a, p)| self.compatible(a, p, phase == 2))
            }
            _ => {
                c.varargs
                    && args.len() + 1 >= c.params.len()
                    && args
                        .iter()
                        .enumerate()
                        .all(|(i, a)| self.compatible(a, &c.vararg_param(i), true))
            }
        }
    }

    fn more_specific(&self, m1: &Cand, m2: &Cand, phase: u8, k: usize) -> bool {
        let types = self.types();
        if phase < 3 {
            return m1.params.len() == m2.params.len()
                && m1
                    .params
                    .iter()
                    .zip(&m2.params)
                    .all(|(a, b)| types.is_subtype(a, b));
        }
        let ok = (0..k).all(|i| types.is_subtype(&m1.vararg_param(i), &m2.vararg_param(i)));
        if m2.params.len() == k + 1 {
            ok && types.is_subtype(&m1.vararg_param(k), &m2.vararg_param(k))
        } else {
            ok
        }
    }

    pub fn select(&self, cands: &[Cand], args: &[Expr]) -> Selection {
        for phase in 1..=3u8 {
            let applicable: Vec<usize> = (0..cands.len())
                .filter(|&i| self.applicable(&cands[i], args, phase))
                .collect();
            if applicable.is_empty() {
                continue;
            }
            let k = args.len();
            let maximal: Vec<usize> = applicable
                .iter()
                .copied()
                .filter(|&i| {
                    !applicable.iter().any(|&j| {
                        j != i
                            && self.more_specific(&cands[j], &cands[i], phase, k)
                            && !self.more_specific(&cands[i], &cands[j], phase, k)
                    })
                })
                .collect();
            if maximal.len() == 1 {
                return Selection::Found(maximal[0], phase);
            }
            if maximal.is_empty() {
                return Selection::Ambiguous(applicable[0], applicable[1]);
            }
            let same = maximal
                .iter()
                .all(|&i| cands[i].params == cands[maximal[0]].params);
            if same {
                let chosen = maximal
                    .iter()
                    .copied()
                    .find(|&i| !cands[i].flags.contains(Flags::ABSTRACT))
                    .unwrap_or(maximal[0]);
                return Selection::Found(chosen, phase);
            }
            return Selection::Ambiguous(maximal[0], maximal[1]);
        }
        Selection::None
    }

    pub fn conversion_text(&self, arg: &Expr, param: &Type) -> String {
        let lossy = matches!(
            (&arg.ty, param),
            (Type::Primitive(a), Type::Primitive(b))
                if *a != PrimitiveType::Boolean && *b != PrimitiveType::Boolean
        );
        if lossy {
            format!(
                "possible lossy conversion from {} to {}",
                self.display(&arg.ty),
                self.display(param)
            )
        } else {
            format!(
                "{} cannot be converted to {}",
                self.display(&arg.ty),
                self.display(param)
            )
        }
    }

    pub fn mismatch_reason(&self, c: &Cand, args: &[Expr]) -> String {
        let n = c.params.len();
        if c.varargs && args.len() + 1 >= n {
            for (i, a) in args.iter().enumerate() {
                let p = c.vararg_param(i);
                if !self.compatible(a, &p, true) {
                    return format!("varargs mismatch; {}", self.conversion_text(a, &p));
                }
            }
        }
        if args.len() != n {
            return "actual and formal argument lists differ in length".to_string();
        }
        for (a, p) in args.iter().zip(&c.params) {
            if !self.compatible(a, p, true) {
                return format!("argument mismatch; {}", self.conversion_text(a, p));
            }
        }
        "argument mismatch".to_string()
    }

    pub fn arg_list(&self, args: &[Expr]) -> String {
        let types: Vec<Type> = args.iter().map(|a| a.ty.clone()).collect();
        self.types().display_list(&types)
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
        let kind = if ctor { "constructor" } else { "method" };
        let shown = if ctor {
            self.types().simple_name(site)
        } else {
            name.to_string()
        };
        let args_text = if args.is_empty() {
            "no arguments".to_string()
        } else {
            self.arg_list(args)
        };
        if cands.len() == 1 {
            let c = &cands[0];
            let required = if c.params.is_empty() {
                "no arguments".to_string()
            } else {
                self.types().display_list(&c.params)
            };
            let reason = self.mismatch_reason(c, args);
            let key = if ctor {
                messages::CANT_APPLY_CTOR
            } else {
                messages::CANT_APPLY_METHOD
            };
            let owner = c.owner;
            self.error(
                key,
                at,
                &[
                    shown,
                    String::new(),
                    self.types().kind_name(owner).to_string(),
                    self.types().simple_name(owner),
                    required,
                    args_text,
                    reason,
                ],
            );
            return;
        }
        let mut details = String::new();
        for c in cands {
            let owner = self.types().simple_name(c.owner);
            let sig = if ctor {
                format!("{}({})", owner, self.types().display_list(&c.params))
            } else {
                format!(
                    "{}.{}({})",
                    owner,
                    c.name,
                    self.types().display_list(&c.params)
                )
            };
            details.push_str(&format!(
                "\n    {kind} {sig} is not applicable\n      ({})",
                self.mismatch_reason(c, args)
            ));
        }
        let location = self.types().simple_name(site);
        self.error(
            messages::CANT_APPLY_SYMBOLS,
            at,
            &[
                kind.to_string(),
                shown,
                self.arg_list(args),
                details,
                location,
            ],
        );
    }

    pub fn report_ambiguous(&mut self, a: &Cand, b: &Cand, name: &str, at: Span) {
        let types = self.types();
        let describe = |c: &Cand| {
            let kind = if c.name.as_str() == "<init>" {
                "constructor"
            } else {
                "method"
            };
            let shown = if c.name.as_str() == "<init>" {
                types.simple_name(c.owner)
            } else {
                c.name.to_string()
            };
            format!("{kind} {}({})", shown, types.display_list(&c.params))
        };
        let args = [
            name.to_string(),
            describe(a),
            types.simple_name(a.owner),
            describe(b),
            types.simple_name(b.owner),
            types.display_list(&a.params),
        ];
        self.error(messages::REF_AMBIGUOUS, at, &args);
    }

    pub fn convert_args(&self, c: &Cand, phase: u8, args: Vec<Expr>, pos: TextSize) -> Vec<Expr> {
        if phase < 3 {
            return args
                .into_iter()
                .zip(&c.params)
                .map(|(a, p)| self.coerce(a, p))
                .collect();
        }
        let n = c.params.len();
        let mut out = Vec::with_capacity(n);
        let mut rest = Vec::new();
        for (i, a) in args.into_iter().enumerate() {
            let p = c.vararg_param(i);
            let a = self.coerce(a, &p);
            if i + 1 < n {
                out.push(a);
            } else {
                rest.push(a);
            }
        }
        let array_ty = c.params.last().cloned().unwrap_or(Type::Error);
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
        let owner = if c.owner == self.syms().object && !c.is_static() {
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
