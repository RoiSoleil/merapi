use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{ClassId, Flags, MethodInfo, Type};
use merapi_span::{Span, Symbol, TextRange, TextSize};
use merapi_syntax::ast::{self, AstNode};

use crate::attr::ClassCx;
use crate::enter::{MethodSource, node_span};
use crate::generics::TypeOps;
use crate::ir::*;
use crate::messages;
use rustc_hash::FxHashSet;

struct Meth<'m> {
    owner: ClassId,
    info: &'m MethodInfo,
}

fn protection(flags: Flags) -> u8 {
    if flags.contains(Flags::PRIVATE) {
        3
    } else if flags.contains(Flags::PROTECTED) {
        1
    } else if flags.contains(Flags::PUBLIC) {
        0
    } else {
        2
    }
}

impl ClassCx<'_> {
    fn is_interface_class(&self, c: ClassId) -> bool {
        self.types.is_interface(c)
    }

    fn erased(&self, ts: &[Type]) -> Vec<Type> {
        ts.iter().map(|t| t.erasure(self.model)).collect()
    }

    fn overridable_in(&self, other: &Meth<'_>, origin: ClassId) -> bool {
        let f = other.info.flags;
        let origin_interface = self.is_interface_class(origin);
        if f.contains(Flags::PRIVATE) {
            false
        } else if f.contains(Flags::PUBLIC) {
            !self.is_interface_class(other.owner) || !f.contains(Flags::STATIC)
        } else if f.contains(Flags::PROTECTED) {
            !origin_interface
        } else {
            !origin_interface
                && self.model.class_package(other.owner) == self.model.class_package(origin)
        }
    }

    fn overrides(&self, m: &Meth<'_>, other: &Meth<'_>, origin: ClassId) -> bool {
        if m.info.name != other.info.name
            || m.info.is_constructor()
            || other.info.is_constructor()
            || m.info.is_static_init()
            || other.info.is_static_init()
        {
            return false;
        }
        if m.owner == other.owner && std::ptr::eq(m.info, other.info) {
            return true;
        }
        if self.overridable_in(other, m.owner) && self.types.is_subclass(m.owner, other.owner) {
            return self.params_in(m, m.owner) == self.params_in(other, m.owner);
        }
        let same_params = self.params_in(m, origin) == self.params_in(other, origin);
        !m.info.flags.contains(Flags::ABSTRACT)
            && other
                .info
                .flags
                .intersects(Flags(Flags::ABSTRACT.0 | Flags::DEFAULT.0))
            && self.overridable_in(other, origin)
            && self.is_member_of(m, origin)
            && same_params
    }

    fn is_member_of(&self, m: &Meth<'_>, c: ClassId) -> bool {
        if m.owner == c {
            return true;
        }
        if !self.types.is_subclass(c, m.owner) {
            return false;
        }
        let f = m.info.flags;
        if f.contains(Flags::PUBLIC) {
            true
        } else if f.contains(Flags::PRIVATE) {
            false
        } else if f.contains(Flags::PROTECTED) {
            !self.is_interface_class(c)
        } else {
            self.model.class_package(m.owner) == self.model.class_package(c)
                && !self.is_interface_class(c)
        }
    }

    fn params_in(&self, m: &Meth<'_>, site: ClassId) -> Vec<Type> {
        let params: Vec<&Type> = m.info.params.iter().collect();
        self.types
            .method_member_erasures(site, m.owner, &m.info.type_params, &params)
    }

    fn ret_in(&self, m: &Meth<'_>) -> Type {
        self.types
            .method_member_erasures(self.class, m.owner, &m.info.type_params, &[&m.info.ret])
            .remove(0)
    }

    fn method_desc(&self, m: &Meth<'_>) -> String {
        let params = m.info.params.to_vec();
        if m.info.is_constructor() {
            format!(
                "{}({})",
                self.types.simple_name(m.owner),
                self.types.display_list(&params)
            )
        } else {
            format!("{}({})", m.info.name, self.types.display_list(&params))
        }
    }

    fn cannot_override(&self, m: &Meth<'_>, other: &Meth<'_>, hide: bool) -> String {
        let verb = if hide {
            "cannot hide"
        } else if !self.is_interface_class(other.owner) {
            "cannot override"
        } else if !self.is_interface_class(m.owner) {
            "cannot implement"
        } else {
            "clashes with"
        };
        format!(
            "{} in {} {} {} in {}",
            self.method_desc(m),
            self.types.simple_name(m.owner),
            verb,
            self.method_desc(other),
            self.types.simple_name(other.owner)
        )
    }

    fn override_error(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        key: MessageKey,
        frag: String,
        extra: Vec<String>,
    ) {
        let mut d = Diagnostic::error(key).at(Span::new(self.file, TextRange::empty(pos)));
        d.args = vec![frag];
        d.args.extend(extra);
        out.push(d);
    }

    fn is_unchecked(&self, t: &Type) -> bool {
        let syms = self.syms;
        self.types
            .is_subtype(t, &Type::class(syms.runtime_exception))
            || self.types.is_subtype(t, &Type::class(syms.error))
    }

    fn check_override_pair(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        other: &Meth<'_>,
    ) {
        let mf = m.info.flags;
        let of = other.info.flags;
        if mf.intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
            || of.contains(Flags::SYNTHETIC)
        {
            return;
        }
        if mf.contains(Flags::STATIC) && !of.contains(Flags::STATIC) {
            let frag = self.cannot_override(m, other, false);
            self.override_error(out, pos, messages::OVERRIDE_STATIC, frag, vec![]);
            return;
        }
        if of.contains(Flags::FINAL) || (!mf.contains(Flags::STATIC) && of.contains(Flags::STATIC))
        {
            let mut set = Vec::new();
            if of.contains(Flags::STATIC) {
                set.push("static");
            }
            if of.contains(Flags::FINAL) {
                set.push("final");
            }
            let frag = self.cannot_override(m, other, false);
            self.override_error(out, pos, messages::OVERRIDE_METH, frag, vec![set.join(" ")]);
            return;
        }
        if protection(mf) > protection(of) {
            let was = if of.contains(Flags::PUBLIC) {
                "public"
            } else if of.contains(Flags::PROTECTED) {
                "protected"
            } else if of.contains(Flags::PRIVATE) {
                "private"
            } else {
                "package"
            };
            let frag = self.cannot_override(m, other, false);
            self.override_error(
                out,
                pos,
                messages::OVERRIDE_WEAKER_ACCESS,
                frag,
                vec![was.to_string()],
            );
            return;
        }
        let mres = self.ret_in(m);
        let ores = self.ret_in(other);
        if !self.return_substitutable(m, other) {
            let hide = mf.contains(Flags::STATIC) && of.contains(Flags::STATIC);
            let frag = self.cannot_override(m, other, hide);
            self.override_error(
                out,
                pos,
                messages::OVERRIDE_INCOMPATIBLE_RET,
                frag,
                vec![self.types.display(&mres), self.types.display(&ores)],
            );
            return;
        }
        let othrown = self.erased(&other.info.throws);
        let unhandled: Vec<Type> = self
            .erased(&m.info.throws)
            .into_iter()
            .filter(|t| {
                !matches!(t, Type::TypeVar(_))
                    && !self.is_unchecked(t)
                    && !othrown.iter().any(|o| self.types.is_subtype(t, o))
            })
            .collect();
        if let Some(t) = unhandled.last() {
            let frag = self.cannot_override(m, other, false);
            self.override_error(
                out,
                pos,
                messages::OVERRIDE_METH_DOESNT_THROW,
                frag,
                vec![self.types.display(t)],
            );
            return;
        }
        self.override_lints(out, pos, m, other);
    }

    fn override_lints(
        &self,
        out: &mut Vec<Diagnostic>,
        pos: TextSize,
        m: &Meth<'_>,
        other: &Meth<'_>,
    ) {
        let at = Span::new(self.file, TextRange::empty(pos));
        let mf = m.info.flags;
        let of = other.info.flags;
        if mf.contains(Flags::VARARGS) != of.contains(Flags::VARARGS) {
            let desc = |x: &Meth<'_>| {
                let text = self.method_desc(x);
                if x.info.flags.contains(Flags::VARARGS)
                    && let Some(base) = text.strip_suffix("[])")
                {
                    format!("{base}...)")
                } else {
                    text
                }
            };
            let verb = if self.is_interface_class(other.owner) && !self.is_interface_class(m.owner)
            {
                "implements"
            } else {
                "overrides"
            };
            let frag = format!(
                "{} in {} {verb} {} in {}",
                desc(m),
                self.types.simple_name(m.owner),
                desc(other),
                self.types.simple_name(other.owner)
            );
            let key = if mf.contains(Flags::VARARGS) {
                crate::lint_messages::OVERRIDE_VARARGS_MISSING
            } else {
                crate::lint_messages::OVERRIDE_VARARGS_EXTRA
            };
            out.push(Diagnostic::warning(key).arg(frag).lint("overrides").at(at));
        }
        let removal = of.contains(Flags::DEPRECATED_REMOVAL);
        let deprecated = of.contains(Flags::DEPRECATED)
            && !mf.intersects(Flags(Flags::DEPRECATED.0 | Flags::DEPRECATED_REMOVAL.0));
        if !(removal || deprecated)
            || self.outermost_class(m.owner) == self.outermost_class(other.owner)
            || self.deprecated_override_ignorable(other)
        {
            return;
        }
        let (key, category) = if removal {
            (messages::HAS_BEEN_DEPRECATED_FOR_REMOVAL, "removal")
        } else {
            (messages::HAS_BEEN_DEPRECATED, "deprecation")
        };
        out.push(
            Diagnostic::warning(key)
                .arg(self.method_desc(other))
                .arg(self.types.simple_name(other.owner))
                .lint(category)
                .at(at),
        );
    }

    fn outermost_class(&self, class: ClassId) -> ClassId {
        let mut c = class;
        for _ in 0..64 {
            match self.model.complete(c).map(|i| i.nesting) {
                Ok(merapi_model::Nesting::Member { outer }) => c = outer,
                Ok(
                    merapi_model::Nesting::Local { enclosing }
                    | merapi_model::Nesting::Anonymous { enclosing },
                ) => c = enclosing,
                _ => break,
            }
        }
        c
    }

    fn deprecated_override_ignorable(&self, other: &Meth<'_>) -> bool {
        let Some(st) = self.info.superclass_id() else {
            return true;
        };
        let stimpl = self.implementation(other, st);
        if self.is_interface_class(other.owner) {
            if self.direct_interfaces(self.class).contains(&other.owner) {
                false
            } else {
                stimpl.is_some()
            }
        } else {
            !stimpl.is_some_and(|i| i.owner == other.owner && std::ptr::eq(i.info, other.info))
        }
    }

    fn method_pos(&self, index: usize) -> Option<TextSize> {
        let MethodSource::Declared { member } = *self.header.methods.get(index)? else {
            return None;
        };
        let m = self.sources.members(self.index).into_iter().nth(member)?;
        match m {
            ast::Member::MethodDecl(d) => d.name().map(|t| t.text_range().start()),
            ast::Member::ConstructorDecl(d) => d.name().map(|t| t.text_range().start()),
            _ => None,
        }
    }

    fn class_pos(&self) -> TextSize {
        self.sources
            .decl(self.index)
            .map(|d| crate::enter::decl_keyword_pos(&d))
            .unwrap_or_default()
    }

    fn superclass_chain(&self, from: ClassId) -> Vec<ClassId> {
        let mut out = Vec::new();
        let mut c = Some(from);
        while let Some(id) = c {
            out.push(id);
            c = self.model.complete(id).ok().and_then(|i| i.superclass_id());
        }
        out
    }

    fn direct_interfaces(&self, c: ClassId) -> Vec<ClassId> {
        self.model
            .complete(c)
            .map(|i| i.interfaces.iter().filter_map(Type::class_id).collect())
            .unwrap_or_default()
    }

    fn implementation<'m>(&'m self, abs: &Meth<'_>, origin: ClassId) -> Option<Meth<'m>> {
        for c in self.superclass_chain(origin) {
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            let mut best = None;
            for m in info.methods.iter() {
                if m.flags
                    .intersects(Flags(Flags::SYNTHETIC.0 | Flags::BRIDGE.0))
                {
                    continue;
                }
                let cand = Meth { owner: c, info: m };
                if self.overrides(&cand, abs, origin) {
                    let concrete = !m.flags.contains(Flags::ABSTRACT);
                    best = Some(cand);
                    if concrete {
                        break;
                    }
                }
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }

    pub fn check_implementations(&self) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let origin = self.class;
        let origin_interface = self.info.is_interface();
        let Ok(closure) = self.model.self_and_supertypes(origin) else {
            return out;
        };
        for lc in closure {
            let Ok(linfo) = self.model.complete(lc) else {
                continue;
            };
            if !linfo.flags.contains(Flags::ABSTRACT) {
                continue;
            }
            for absm in linfo.methods.iter().rev() {
                if !absm.flags.contains(Flags::ABSTRACT) || absm.flags.contains(Flags::STATIC) {
                    continue;
                }
                let abs = Meth {
                    owner: lc,
                    info: absm,
                };
                let Some(imp) = self.implementation(&abs, origin) else {
                    continue;
                };
                if imp.owner == abs.owner && std::ptr::eq(imp.info, abs.info) {
                    continue;
                }
                if self.is_interface_class(imp.owner) != origin_interface {
                    continue;
                }
                let pos = if imp.owner == origin {
                    self.info
                        .methods
                        .iter()
                        .position(|m| std::ptr::eq(m, imp.info))
                        .and_then(|i| self.method_pos(i))
                        .unwrap_or_else(|| self.class_pos())
                } else {
                    self.class_pos()
                };
                self.check_override_pair(&mut out, pos, &imp, &abs);
            }
        }
        out
    }

    fn sites_for_override(&self) -> Vec<ClassId> {
        let mut sites = Vec::new();
        for (i, t) in self.superclass_chain(self.class).into_iter().enumerate() {
            if i > 0 && !sites.contains(&t) {
                sites.push(t);
            }
            for d in self.direct_interfaces(t) {
                if !sites.contains(&d) {
                    sites.push(d);
                }
            }
        }
        sites
    }

    pub fn check_method_override(&self, index: usize, member: &ast::Member) -> Vec<Diagnostic> {
        let mut out = Vec::new();
        let Some(minfo) = self.info.methods.get(index) else {
            return out;
        };
        if minfo.is_constructor() {
            out.extend(self.sources.throws_diagnostics_in(
                self.model,
                self.header,
                Some(member.syntax().text_range()),
            ));
            return out;
        }
        let m = Meth {
            owner: self.class,
            info: minfo,
        };
        let pos = self.method_pos(index).unwrap_or_else(|| self.class_pos());
        let accessor = self.info.flags.contains(Flags::RECORD)
            && minfo.params.is_empty()
            && self
                .info
                .record_components
                .iter()
                .any(|rc| rc.name == minfo.name);
        for site in self.sites_for_override() {
            let Ok(sinfo) = self.model.complete(site) else {
                continue;
            };
            for other in sinfo.methods.iter().filter(|o| o.name == minfo.name) {
                let other = Meth {
                    owner: site,
                    info: other,
                };
                if self.overrides(&m, &other, self.class)
                    && !other.info.flags.contains(Flags::ABSTRACT)
                {
                    self.check_override_pair(&mut out, pos, &m, &other);
                }
            }
        }
        if let Some(at) = self.override_annotation(member)
            && !minfo.flags.contains(Flags::STATIC)
            && !accessor
            && !self.is_overrider(&m)
        {
            out.push(
                Diagnostic::error(messages::METHOD_DOES_NOT_OVERRIDE_SUPERCLASS)
                    .arg(self.method_desc(&m))
                    .arg(self.types.class_display(self.class))
                    .at(node_span(self.file, at, member.syntax())),
            );
        } else if self.override_annotation(member).is_none()
            && !minfo.flags.contains(Flags::PRIVATE)
            && self.sources.classes()[self.index]
                .anon_info()
                .is_some_and(|a| a.diamond)
            && !self.is_overrider(&m)
        {
            out.push(
                Diagnostic::error(messages::ANONYMOUS_DIAMOND_METHOD_DOES_NOT_OVERRIDE_SUPERCLASS)
                    .arg("(due to <>, every non-private method declared in this anonymous class must override or implement a method from a supertype)")
                    .arg(self.method_desc(&m))
                    .arg(self.types.type_class_display(self.class))
                    .at(Span::new(self.file, TextRange::empty(pos))),
            );
        } else if let Some(at) = self.override_annotation(member)
            && minfo.flags.contains(Flags::STATIC)
        {
            out.push(
                Diagnostic::error(messages::STATIC_METHODS_CANNOT_BE_ANNOTATED_WITH_OVERRIDE)
                    .arg(self.method_desc(&m))
                    .arg(self.types.class_display(self.class))
                    .at(node_span(self.file, at, member.syntax())),
            );
        }
        out.extend(self.sources.throws_diagnostics_in(
            self.model,
            self.header,
            Some(member.syntax().text_range()),
        ));
        self.body_checks(minfo, member, pos, &mut out);
        out
    }

    fn body_checks(
        &self,
        minfo: &MethodInfo,
        member: &ast::Member,
        pos: TextSize,
        out: &mut Vec<Diagnostic>,
    ) {
        let ast::Member::MethodDecl(decl) = member else {
            return;
        };
        let at = Span::new(self.file, TextRange::empty(pos));
        let f = minfo.flags;
        match decl.body() {
            None => {
                if f.contains(Flags::DEFAULT)
                    || !f.intersects(Flags(Flags::ABSTRACT.0 | Flags::NATIVE.0))
                {
                    let m = Meth {
                        owner: self.class,
                        info: minfo,
                    };
                    out.push(
                        Diagnostic::error(messages::MISSING_METHOD_BODY)
                            .arg(self.method_desc(&m))
                            .arg(self.types.simple_name(self.class))
                            .at(at),
                    );
                }
            }
            Some(body) => {
                let abstract_only = f.contains(Flags::ABSTRACT)
                    && !f.intersects(Flags(Flags::DEFAULT.0 | Flags::PRIVATE.0));
                if abstract_only && self.info.is_interface() {
                    let body_pos = crate::attr::start(body.syntax());
                    out.push(
                        Diagnostic::error(messages::INTF_METH_CANT_HAVE_BODY)
                            .at(Span::new(self.file, TextRange::empty(body_pos))),
                    );
                } else if abstract_only {
                    out.push(Diagnostic::error(messages::ABSTRACT_METH_CANT_HAVE_BODY).at(at));
                } else if f.contains(Flags::NATIVE) {
                    out.push(Diagnostic::error(messages::NATIVE_METH_CANT_HAVE_BODY).at(at));
                }
            }
        }
    }

    fn return_substitutable(&self, m: &Meth<'_>, other: &Meth<'_>) -> bool {
        let mres = self.ret_in(m);
        let ores = self.ret_in(other);
        mres == ores
            || (!mres.is_primitive()
                && !ores.is_primitive()
                && !matches!(mres, Type::Void)
                && !matches!(ores, Type::Void)
                && self.types.is_subtype(&mres, &ores))
    }

    fn is_overrider(&self, m: &Meth<'_>) -> bool {
        let Ok(mut closure) = self.model.self_and_supertypes(self.class) else {
            return false;
        };
        if self.info.is_interface() && !closure.contains(&self.syms.object) {
            closure.push(self.syms.object);
        }
        for c in closure.into_iter().skip(1) {
            let Ok(info) = self.model.complete(c) else {
                continue;
            };
            for o in info
                .methods
                .iter()
                .filter(|o| o.name == m.info.name && !o.flags.contains(Flags::STATIC))
            {
                let other = Meth { owner: c, info: o };
                if !self.return_substitutable(m, &other) {
                    continue;
                }
                let ok = if c == self.syms.object && self.info.is_interface() {
                    o.flags.contains(Flags::PUBLIC)
                        && self.erased(&m.info.params) == self.erased(&o.params)
                } else {
                    self.overrides(m, &other, self.class)
                };
                if ok {
                    return true;
                }
            }
        }
        false
    }

    fn override_annotation(&self, member: &ast::Member) -> Option<TextSize> {
        let mods = match member {
            ast::Member::MethodDecl(d) => d.modifiers()?,
            _ => return None,
        };
        for a in mods.annotations() {
            let Some(name) = a.name() else {
                continue;
            };
            let text = name.text();
            let found = match text.as_str() {
                "Override" => matches!(
                    self.scope.find_type("Override"),
                    crate::enter::Lookup::Found(c) if self.model.class_name(c).as_str() == "java/lang/Override"
                ),
                "java.lang.Override" => true,
                _ => false,
            };
            if found {
                return Some(crate::attr::start(a.syntax()));
            }
        }
        None
    }
}

struct Cycles<'a> {
    calls: &'a [(Symbol, Symbol, TextSize)],
    map: Vec<(Symbol, Symbol)>,
    locked: FxHashSet<Symbol>,
    acyclic: FxHashSet<Symbol>,
    out: Vec<Diagnostic>,
    file: merapi_span::FileId,
}

impl Cycles<'_> {
    fn check(&mut self, ctor: Option<Symbol>) {
        let Some(c) = ctor else {
            return;
        };
        if self.acyclic.contains(&c) {
            return;
        }
        if self.locked.contains(&c) {
            if let Some((_, _, pos)) = self.calls.iter().find(|(_, callee, _)| *callee == c) {
                self.out.push(
                    Diagnostic::error(messages::RECURSIVE_CTOR_INVOCATION)
                        .at(Span::new(self.file, TextRange::empty(*pos))),
                );
            }
        } else {
            self.locked.insert(c);
            let next = self
                .map
                .iter()
                .position(|(a, _)| *a == c)
                .map(|i| self.map.remove(i).1);
            self.check(next);
            self.locked.remove(&c);
        }
        self.acyclic.insert(c);
    }
}

pub fn cyclic_constructors(unit: &ClassUnit) -> Vec<Diagnostic> {
    let mut calls: Vec<(Symbol, Symbol, TextSize)> = Vec::new();
    let mut acyclic = FxHashSet::default();
    for m in &unit.methods {
        let MethodKind::Constructor { calls_this, .. } = m.kind else {
            continue;
        };
        let call = m
            .body
            .as_ref()
            .and_then(|b| b.stmts.first())
            .and_then(|first| match &first.kind {
                StmtKind::Expr(Expr {
                    kind: ExprKind::Invoke { method, .. },
                    ..
                }) => Some((method.descriptor, first.pos)),
                _ => None,
            });
        match call {
            Some((callee, pos)) if calls_this => calls.push((m.descriptor, callee, pos)),
            _ => {
                acyclic.insert(m.descriptor);
            }
        }
    }
    let mut c = Cycles {
        calls: &calls,
        map: calls.iter().map(|(a, b, _)| (*a, *b)).collect(),
        locked: FxHashSet::default(),
        acyclic,
        out: Vec::new(),
        file: unit.file,
    };
    for (caller, _, _) in &calls {
        c.check(Some(*caller));
    }
    c.out
}
