use merapi_model::{ClassId, Flags, MethodId, Type};
use merapi_span::Span;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::attr::{Attr, ClassCx};
use crate::enter::MethodSource;
use crate::lint_messages as lm;
use merapi_syntax::ast::{self, AstNode};

const FIRST: u8 = 1;
const SECOND: u8 = 2;

fn compare_and_remove<T: Copy>(list: &mut Vec<T>, mut comparer: impl FnMut(T, T) -> u8) {
    let mut i1 = 0usize;
    while list.len() > 1 && i1 < list.len() - 1 {
        let item1 = list[i1];
        let mut i2 = i1 + 1;
        let mut removed_first = false;
        while i2 < list.len() {
            let item2 = list[i2];
            let flags = comparer(item1, item2);
            if flags & SECOND != 0 {
                list.remove(i2);
            } else {
                i2 += 1;
            }
            if flags & FIRST != 0 {
                list.remove(i1);
                removed_first = true;
                break;
            }
        }
        if !removed_first {
            i1 += 1;
        }
    }
}

fn remove_preempted<T: Copy>(list: &mut Vec<T>, preempts: impl Fn(T, T) -> bool) {
    compare_and_remove(list, |a, b| {
        let mut flags = 0;
        if preempts(a, b) {
            flags |= SECOND;
        }
        if preempts(b, a) {
            flags |= FIRST;
        }
        flags
    });
}

impl Attr<'_, '_> {
    fn closure(&self, class: ClassId, seen: &mut FxHashSet<ClassId>, out: &mut Vec<MethodId>) {
        if !seen.insert(class) {
            return;
        }
        let model = self.model();
        if let Ok(info) = model.complete(class) {
            for i in (0..info.methods.len()).rev() {
                out.push(MethodId {
                    class,
                    index: i as u32,
                });
            }
            if let Some(s) = info.superclass_id() {
                self.closure(s, seen, out);
            }
            for i in info.interfaces.iter().rev() {
                if let Some(c) = i.class_id() {
                    self.closure(c, seen, out);
                }
            }
        }
        seen.remove(&class);
    }

    fn ambiguous_overload(&self, site: &Type, m1: MethodId, m2: MethodId) -> bool {
        let Some(mt) = self.types().mt else {
            return false;
        };
        if m1 == m2 {
            return false;
        }
        let t1 = mt.method_type(site, m1);
        let mut t2 = (*mt.method_type(site, m2)).clone();
        if t1.is_generic() && t2.is_generic() && mt.has_same_bounds(&t1, &t2) {
            t2 = mt.subst_method_type(&t2, &t2.tvar_types(), &t1.tvar_types());
        }
        let max = t1.params.len().max(t2.params.len());
        let adjust = |params: &[Type], m: MethodId| -> Vec<Type> {
            let mut out = params.to_vec();
            if mt.method_flags(m).contains(Flags::VARARGS)
                && let Some(Type::Array(elem)) = out.last().cloned()
            {
                out.pop();
                out.push((*elem).clone());
                while out.len() < max {
                    out.push((*elem).clone());
                }
            }
            out
        };
        let a1 = adjust(&t1.params, m1);
        let a2 = adjust(&t2.params, m2);
        if a1.len() != a2.len() {
            return false;
        }
        let types = self.types();
        let mut ambiguous = false;
        for (s, t) in a1.iter().zip(&a2) {
            if !types.is_subtype(t, s) && !types.is_subtype(s, t) {
                let functional = |ty: &Type| match ty {
                    Type::Class(c) => mt.is_functional_interface(c.class),
                    _ => false,
                };
                let arity = |ty: &Type| mt.find_descriptor_type(ty).ok().map(|d| d.params.len());
                if functional(s)
                    && functional(t)
                    && arity(s).is_some_and(|n| n > 0)
                    && arity(s) == arity(t)
                {
                    ambiguous = true;
                } else {
                    return false;
                }
            }
        }
        ambiguous
    }

    fn method_shown(&self, site: &Type, m: MethodId) -> (String, Vec<Type>) {
        let Some(mt) = self.types().mt else {
            return (String::new(), Vec::new());
        };
        let t = mt.method_type(site, m);
        let model = self.model();
        let info = model.method(m);
        let name = info.map(|i| i.name.to_string()).unwrap_or_default();
        let mut params = self.types().display_list(&t.params);
        if info.is_some_and(|i| i.is_varargs()) && params.ends_with("[]") {
            params.truncate(params.len() - 2);
            params.push_str("...");
        }
        let tvars = t.tvar_types();
        let prefix = if tvars.is_empty() {
            String::new()
        } else {
            format!("<{}>", self.types().display_list(&tvars))
        };
        let mut all = tvars;
        all.extend(t.params.iter().cloned());
        (format!("{prefix}{name}({params})"), all)
    }

    fn warn_ambiguous_overload(&mut self, site: &Type, m1: MethodId, m2: MethodId, at: Span) {
        let (_, tys1) = self.method_shown(site, m1);
        let (_, tys2) = self.method_shown(site, m2);
        let mut tys = tys1;
        tys.extend(tys2);
        let owner = |c: ClassId| {
            let s = self.types().class_symbol(c);
            if self.types().syms.raw {
                s
            } else {
                merapi_diag::names::strip(&s, self.types())
                    .rsplit('.')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            }
        };
        let args = self.numbered(&tys, || {
            let (a, _) = self.method_shown(site, m1);
            let (b, _) = self.method_shown(site, m2);
            vec![
                a,
                owner(m1.class),
                b,
                format!("{}{}", owner(m2.class), self.where_clause(&tys)),
            ]
        });
        self.warn("overloads", lm::POTENTIALLY_AMBIGUOUS_OVERLOAD, at, &args);
    }

    pub(crate) fn lint_intersection(&mut self, bounds: &[Type], at: Span) {
        let Some(mt) = self.types().mt else {
            return;
        };
        let lints = self.cx.sources.options.lints;
        if bounds.len() < 2 || !bounds.iter().all(|t| matches!(t, Type::Class(_))) {
            return;
        }
        let site = mt.make_intersection(bounds.to_vec());
        if lints & const { crate::lint::category_bit("overloads") } != 0 {
            self.lint_intersection_overloads(mt, &site, bounds, at);
        }
        if lints & const { crate::lint::category_bit("try") } != 0 {
            self.lint_intersection_close(&site, at);
        }
    }

    fn lint_intersection_overloads(
        &mut self,
        mt: &merapi_types::Types<'_>,
        site: &Type,
        bounds: &[Type],
        at: Span,
    ) {
        let object = self.syms().object;
        let mut groups: std::collections::BTreeMap<String, Vec<MethodId>> = Default::default();
        for m in self.cx.intersection_members(mt, site) {
            if m.class != object
                && let Some(info) = self.model().method(m)
                && !info.flags.contains(Flags::SYNTHETIC)
            {
                groups.entry(info.name.to_string()).or_default().push(m);
            }
        }
        let direct: Vec<Type> = bounds
            .iter()
            .filter_map(Type::class_id)
            .filter(|&c| c != object)
            .map(|c| mt.declared_type(c))
            .collect();
        let mut found = Vec::new();
        for list in groups.values_mut() {
            let inherited = |t: &Type, m: MethodId| {
                let erased = self.types().erasure(t);
                self.types().is_subtype(&erased, &Type::class(m.class))
            };
            remove_preempted(list, |a, b| {
                self.cx.preempts_in_intersection(mt, site, a, b)
            });
            compare_and_remove(list, |m1, m2| {
                if !self.ambiguous_overload(site, m1, m2)
                    || direct.iter().any(|t| {
                        inherited(t, m1) && inherited(t, m2) && self.ambiguous_overload(t, m1, m2)
                    })
                {
                    return 0;
                }
                found.push((m1, m2));
                FIRST | SECOND
            });
        }
        for (m1, m2) in found {
            self.warn_ambiguous_overload(site, m1, m2, at);
        }
    }

    pub(crate) fn lint_overloads(&mut self, cx: &ClassCx<'_>, members: &[ast::Member]) {
        let Some(mt) = self.types().mt else {
            return;
        };
        let site = cx.class;
        let model = self.model();
        if cx.info.flags.contains(Flags::ANNOTATION) {
            return;
        }
        let object = self.syms().object;
        let mut all = Vec::new();
        self.closure(site, &mut FxHashSet::default(), &mut all);
        let mut names: Vec<String> = Vec::new();
        let mut groups: FxHashMap<String, Vec<MethodId>> = FxHashMap::default();
        for m in all {
            if m.class == object {
                continue;
            }
            let Some(info) = model.method(m) else {
                continue;
            };
            if info.is_constructor()
                || info.name.as_str() == "<clinit>"
                || info.flags.contains(Flags::SYNTHETIC)
                || !mt.is_inherited_in(m, site)
            {
                continue;
            }
            let name = info.name.to_string();
            groups
                .entry(name.clone())
                .or_insert_with(|| {
                    names.push(name);
                    Vec::new()
                })
                .push(m);
        }
        names.sort();
        let site_type = cx.this_type.clone();
        let overrides = |a: MethodId, b: MethodId| mt.overrides(a, b, site, false);
        let mut overridden: FxHashMap<MethodId, Vec<MethodId>> = FxHashMap::default();
        for name in &names {
            let list = &groups[name];
            for &m in list {
                if m.class != site {
                    continue;
                }
                let mut o: Vec<MethodId> = list
                    .iter()
                    .copied()
                    .filter(|&m2| m2 != m && overrides(m, m2))
                    .collect();
                remove_preempted(&mut o, overrides);
                overridden.insert(m, o);
            }
        }
        let mut direct: Vec<Type> = Vec::new();
        if let Some(s) = cx.info.superclass_id()
            && s != object
        {
            direct.push(mt.declared_type(s));
        }
        for i in cx.info.interfaces.iter() {
            if let Some(c) = i.class_id() {
                direct.push(mt.declared_type(c));
            }
        }
        let types = self.types();
        let responsible = |m1: MethodId, m2: MethodId| -> bool {
            let o1 = overridden.get(&m1);
            let o2 = overridden.get(&m2);
            if o1.is_some_and(|o| o.is_empty()) || o2.is_some_and(|o| o.is_empty()) {
                return true;
            }
            let s1 = o1.cloned().unwrap_or_else(|| vec![m1]);
            let s2 = o2.cloned().unwrap_or_else(|| vec![m2]);
            !direct.iter().any(|stype| {
                let erased = types.erasure(stype);
                for &a in &s1 {
                    if !types.is_subtype(&erased, &Type::class(a.class)) {
                        continue;
                    }
                    for &b in &s2 {
                        if !types.is_subtype(&erased, &Type::class(b.class)) {
                            continue;
                        }
                        if self.ambiguous_overload(stype, a, b) {
                            return true;
                        }
                    }
                }
                false
            })
        };
        let bit = const { crate::lint::category_bit("overloads") };
        let header = cx.header;
        let suppressed = |m: MethodId| -> bool {
            if m.class != site {
                return false;
            }
            match header.methods.get(m.index as usize) {
                Some(MethodSource::Declared { member }) => {
                    let mods = match members.get(*member) {
                        Some(ast::Member::MethodDecl(d)) => d.modifiers(),
                        _ => None,
                    };
                    crate::lint::suppressions(mods.as_ref()) & bit != 0
                }
                _ => false,
            }
        };
        let decl_pos = |m: MethodId| match header.methods.get(m.index as usize) {
            Some(MethodSource::Declared { member }) => members
                .get(*member)
                .map(|mem| crate::lints::name_pos(mem.syntax())),
            _ => None,
        };
        let mut found: Vec<(MethodId, MethodId)> = Vec::new();
        for name in &names {
            let mut list = groups.remove(name).unwrap_or_default();
            remove_preempted(&mut list, overrides);
            list.retain(|&m| !suppressed(m));
            compare_and_remove(&mut list, |m1, m2| {
                if !self.ambiguous_overload(&site_type, m1, m2) || !responsible(m1, m2) {
                    return 0;
                }
                found.push((m1, m2));
                FIRST | SECOND
            });
        }
        for (m1, m2) in found {
            let pos = if m1.class == site {
                decl_pos(m1)
            } else if m2.class == site {
                decl_pos(m2)
            } else {
                None
            };
            let pos = pos.unwrap_or(cx.sources.class_pos(cx.index));
            let Some(node) = cx.sources.class_node(cx.index) else {
                continue;
            };
            let at = self.span_at(pos, &node);
            self.warn_ambiguous_overload(&site_type, m1, m2, at);
        }
    }
}
