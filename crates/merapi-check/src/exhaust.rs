use std::rc::Rc;

use merapi_model::{ClassId, Flags, Type};
use merapi_span::Symbol;

use crate::attr::Attr;
use crate::generics::TypeOps;
use crate::ir::*;

const DIAMOND_HIERARCHIES_SINCE: u32 = 26;
const COVERED_PERMITTED_SINCE: u32 = 27;
const REDUCED_RECORD_SOURCES_SINCE: u32 = 26;
const REPLACED_NESTED_SOURCES_SINCE: u32 = 27;
const MAX_SEALED_DEPTH: u32 = 1000;

#[derive(Clone, Debug)]
enum Pd {
    Binding(Type, Sources),
    Record {
        class: ClassId,
        ty: Type,
        comps: Vec<Type>,
        nested: Vec<Pd>,
        sources: Sources,
    },
}

type Sources = Option<Rc<[Pd]>>;

impl Pd {
    fn binding(ty: Type) -> Pd {
        Pd::Binding(ty, None)
    }

    fn sources(&self) -> &[Pd] {
        let (Pd::Binding(_, sources) | Pd::Record { sources, .. }) = self;
        sources.as_deref().unwrap_or_default()
    }
}

impl PartialEq for Pd {
    fn eq(&self, other: &Pd) -> bool {
        match (self, other) {
            (Pd::Binding(a, _), Pd::Binding(b, _)) => a == b,
            (
                Pd::Record { class, nested, .. },
                Pd::Record {
                    class: other_class,
                    nested: other_nested,
                    ..
                },
            ) => class == other_class && nested == other_nested,
            _ => false,
        }
    }
}

fn set_eq(a: &[Pd], b: &[Pd]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(x))
}

fn add(set: &mut Vec<Pd>, p: Pd) {
    if !set.contains(&p) {
        set.push(p);
    }
}

impl<'a, 'c> Attr<'a, 'c> {
    pub(crate) fn exhausts(
        &mut self,
        seltype: &Type,
        uncaptured: bool,
        cases: &[Case],
        boolean_switch: bool,
        selector_at: Option<merapi_span::Span>,
    ) -> (bool, Vec<String>) {
        let captured = match self.types().mt {
            Some(mt) if !self.syms().ecj && !uncaptured => mt.capture(seltype),
            _ => seltype.clone(),
        };
        let seltype = &captured;
        let mut patterns: Vec<Pd> = Vec::new();
        let mut enums: Vec<(ClassId, Vec<Symbol>)> = Vec::new();
        let mut booleans = vec![0, 1];
        for c in cases {
            let unguarded = c
                .guard
                .as_ref()
                .is_none_or(|g| g.constant.as_ref().and_then(Const::as_bool) == Some(true));
            if !unguarded {
                continue;
            }
            for (l, _) in &c.pats {
                match l {
                    CaseLabel::Pattern(p) => {
                        for comp in self.components(seltype) {
                            let pd = self.make_pd(&comp, p);
                            add(&mut patterns, pd);
                        }
                    }
                    CaseLabel::Const(k, _) => {
                        if boolean_switch && let Some(v) = k.as_int() {
                            booleans.retain(|b| *b != v);
                        }
                    }
                    CaseLabel::Enum { class, name } => {
                        let idx = match enums.iter().position(|(e, _)| e == class) {
                            Some(i) => i,
                            None => {
                                enums.push((*class, self.enum_constant_names(*class)));
                                enums.len() - 1
                            }
                        };
                        enums[idx].1.retain(|n| n != name);
                    }
                    CaseLabel::Null => {}
                }
            }
        }
        if boolean_switch && booleans.is_empty() {
            return (true, Vec::new());
        }
        for (e, remaining) in &enums {
            if remaining.is_empty() {
                add(&mut patterns, Pd::binding(Type::class(*e)));
            }
        }
        if self.cx.sources.options.ecj.active && matches!(seltype, Type::Intersection(_)) {
            let covered = patterns.iter().any(|p| match p {
                Pd::Binding(t, _) => {
                    !enums.iter().any(|(e, _)| Some(*e) == t.class_id())
                        && self
                            .components(seltype)
                            .iter()
                            .any(|c| self.bp_covered(c, p))
                }
                Pd::Record { .. } => false,
            });
            return (covered, Vec::new());
        }
        if !self.syms().ecj && self.permitted_completion_failure(seltype, selector_at) {
            return (true, Vec::new());
        }
        let (covered, incomplete) = self.coverage(seltype, patterns.clone());
        if covered {
            return (true, Vec::new());
        }
        let _ = incomplete;
        let mut missing = self.missing_patterns(seltype, &patterns);
        let mut out: Vec<String> = Vec::new();
        for m in missing.drain(..) {
            if let Pd::Binding(t, _) = &m
                && let Some(c) = t.class_id()
                && let Some((_, remaining)) = enums.iter().find(|(e, _)| *e == c)
            {
                let shown = self.pd_type(t);
                for n in remaining {
                    out.push(format!("{shown}.{n}"));
                }
                continue;
            }
            out.push(self.pd_display(&m));
        }
        out.sort();
        out.dedup();
        (false, out)
    }

    fn pd_display(&self, p: &Pd) -> String {
        match p {
            Pd::Binding(t, _) => {
                let shown = match t {
                    Type::TypeVar(_) => self.display(t),
                    _ => self.display(&self.types().erasure(t)),
                };
                format!("{shown} _")
            }
            Pd::Record { ty, nested, .. } => {
                let inner: Vec<String> = nested.iter().map(|n| self.pd_display(n)).collect();
                format!(
                    "{}({})",
                    self.display(&self.types().erasure(ty)),
                    inner.join(",")
                )
            }
        }
    }

    fn pd_type(&self, t: &Type) -> String {
        match t {
            Type::TypeVar(_) => self.display(t),
            _ => match self.types().erasure(t).class_id() {
                Some(c) => self.types().class_symbol(c),
                None => self.display(&self.types().erasure(t)),
            },
        }
    }

    fn components(&self, t: &Type) -> Vec<Type> {
        match t {
            Type::Intersection(i) => i
                .components
                .iter()
                .flat_map(|c| self.components(c))
                .collect(),
            Type::TypeVar(_) | Type::Captured(_) => {
                let up = match self.types().mt {
                    Some(mt) => mt.upper_bound(t),
                    None => self.types().upper_bound(t),
                };
                if &up == t {
                    vec![t.clone()]
                } else {
                    self.components(&up)
                }
            }
            _ => vec![t.clone()],
        }
    }

    fn erased(&self, t: &Type) -> Type {
        self.types().erasure(t)
    }

    fn sub_erasure(&self, t: &Type, s: &Type) -> bool {
        let te = self.erased(t);
        let se = self.erased(s);
        te == se || self.types().is_subtype(&te, &se)
    }

    fn make_pd(&self, sel: &Type, p: &Pattern) -> Pd {
        match &p.kind {
            PatternKind::Binding(_) => {
                let ty = if !sel.is_primitive() && self.types().is_subtype(sel, &p.ty) {
                    sel.clone()
                } else {
                    p.ty.clone()
                };
                Pd::binding(self.erased(&ty))
            }
            PatternKind::Any => Pd::binding(self.erased(sel)),
            PatternKind::Record { record, components } => {
                let erased: Vec<Type> = components.iter().map(|c| self.erased(&c.ty)).collect();
                let nested = components
                    .iter()
                    .zip(erased.iter())
                    .map(|(c, t)| match (t, &c.pattern.ty) {
                        (Type::Primitive(from), Type::Primitive(to))
                            if self.syms().ecj && crate::types::prim_widens(*from, *to) =>
                        {
                            Pd::binding(t.clone())
                        }
                        _ => self.make_pd(t, &c.pattern),
                    })
                    .collect();
                Pd::Record {
                    class: *record,
                    ty: self.erased(&p.ty),
                    comps: match self.syms().ecj {
                        true => erased,
                        false => self.instantiated_components(&p.ty, *record, components),
                    },
                    nested,
                    sources: None,
                }
            }
        }
    }

    fn instantiated_components(
        &self,
        ty: &Type,
        record: ClassId,
        components: &[RecordComponentPattern],
    ) -> Vec<Type> {
        match (self.types().mt, self.model().complete(record)) {
            (Some(mt), Ok(info)) if info.record_components.len() == components.len() => info
                .record_components
                .iter()
                .map(|c| {
                    let found = mt.member_type_of(ty, record, &c.ty, false);
                    match (&found, &c.ty) {
                        (Type::Wildcard(w), Type::TypeVar(v)) => match &**w {
                            merapi_model::Wildcard::Extends(b) => b.clone(),
                            _ => mt.type_var_upper(*v),
                        },
                        _ => found,
                    }
                })
                .collect(),
            _ => components.iter().map(|c| c.ty.clone()).collect(),
        }
    }

    fn class_flags(&self, c: ClassId) -> Flags {
        self.model()
            .complete(c)
            .map(|i| i.flags)
            .unwrap_or(Flags(0))
    }

    fn permitted_completion_failure(
        &mut self,
        seltype: &Type,
        at: Option<merapi_span::Span>,
    ) -> bool {
        let mut todo = self.base_classes(seltype);
        let mut seen = Vec::new();
        while let Some(cur) = todo.pop() {
            if seen.contains(&cur) {
                continue;
            }
            seen.push(cur);
            if !self.is_sealed_abstract(cur) {
                continue;
            }
            for p in self.permitted(cur) {
                if self.model().complete(p).is_err() || self.model().is_missing(p) {
                    if let Some(at) = at {
                        let mut d = crate::enter::missing_class_file(self.model(), p, at);
                        d.lower = true;
                        self.diags.push(d);
                    }
                    return true;
                }
                todo.push(p);
            }
        }
        false
    }

    fn is_sealed_abstract(&self, c: ClassId) -> bool {
        let f = self.class_flags(c);
        f.contains(Flags::SEALED) && (f.contains(Flags::ABSTRACT) || f.contains(Flags::INTERFACE))
    }

    fn permitted(&self, c: ClassId) -> Vec<ClassId> {
        self.model()
            .complete(c)
            .map(|i| i.permitted_subclasses.to_vec())
            .unwrap_or_default()
    }

    fn instantiate_for(&self, target: &Type, c: ClassId) -> Option<Type> {
        if self.syms().ecj && self.types().type_params(c).is_empty() {
            return Some(Type::class(c));
        }
        let declared = self.types().this_type(c);
        if !merapi_types::has_any_params(&declared) {
            return Some(declared);
        }
        self.instantiate_pattern_type(target, c)
    }

    fn applicable_subtype(&self, target: &Type, c: ClassId) -> bool {
        match self.instantiate_for(target, c) {
            Some(t) => self.types().is_castable(target, &t),
            None => false,
        }
    }

    fn base_classes(&self, t: &Type) -> Vec<ClassId> {
        match t {
            Type::Class(c) => vec![c.class],
            Type::TypeVar(_) | Type::Captured(_) | Type::Intersection(_) => self
                .components(t)
                .iter()
                .filter_map(|c| self.erased(c).class_id())
                .collect(),
            _ => Vec::new(),
        }
    }

    fn all_permitted(&self, root: ClassId, target: &Type) -> Vec<ClassId> {
        let mut out = Vec::new();
        let mut todo = vec![root];
        while let Some(cur) = todo.pop() {
            if self.is_sealed_abstract(cur) {
                for p in self.permitted(cur) {
                    if !out.contains(&p) && self.applicable_subtype(target, p) {
                        todo.push(p);
                        out.push(p);
                    }
                }
            }
        }
        out
    }

    fn permitted_closure(&self, root: &Type) -> Vec<ClassId> {
        let mut out = Vec::new();
        let mut todo = self.base_classes(root);
        while let Some(cur) = todo.pop() {
            if self.is_sealed_abstract(cur) {
                for p in self.permitted(cur) {
                    if !out.contains(&p) {
                        todo.push(p);
                        out.push(p);
                    }
                }
            }
        }
        out
    }

    fn leaf_permitted(&self, root: &Type, target: &Type) -> Vec<ClassId> {
        let mut out = Vec::new();
        let mut todo = self.base_classes(root);
        let mut seen = Vec::new();
        while let Some(cur) = todo.pop() {
            if seen.contains(&cur) {
                continue;
            }
            seen.push(cur);
            if self.is_sealed_abstract(cur) {
                for p in self.permitted(cur) {
                    if self.applicable_subtype(target, p) {
                        todo.push(p);
                    }
                }
            } else if !out.contains(&cur) {
                out.push(cur);
            }
        }
        out
    }

    fn direct_supertypes(&self, t: &Type) -> Vec<Type> {
        let Some(c) = t.class_id() else {
            return Vec::new();
        };
        let Ok(info) = self.model().complete(c) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(s) = &info.superclass {
            out.push(s.clone());
        }
        out.extend(info.interfaces.iter().cloned());
        out
    }

    fn reduce_bindings(&self, sel: &Type, patterns: &[Pd]) -> Vec<Pd> {
        let existing: Vec<ClassId> = patterns
            .iter()
            .filter_map(|p| match p {
                Pd::Binding(t, _) => t.class_id(),
                _ => None,
            })
            .collect();
        for one in patterns {
            let Pd::Binding(one_ty, _) = one else {
                continue;
            };
            let mut to_add = Vec::new();
            for sup in self.direct_supertypes(one_ty) {
                let Some(clazz) = self.erased(&sup).class_id() else {
                    continue;
                };
                if !self.is_sealed_abstract(clazz) || existing.contains(&clazz) {
                    continue;
                }
                let clazz_ty = Type::class(clazz);
                if !self
                    .components(sel)
                    .iter()
                    .any(|c| self.sub_erasure(&clazz_ty, c))
                {
                    continue;
                }
                let permitted = self.all_permitted(clazz, sel);
                let mut pending = permitted.clone();
                for other in patterns {
                    let Pd::Binding(ot, _) = other else {
                        continue;
                    };
                    pending.retain(|p| !self.sub_erasure(&Type::class(*p), ot));
                    if !self.syms().ecj && self.cx.sources.options.javac < DIAMOND_HIERARCHIES_SINCE
                    {
                        let closure = self.permitted_closure(ot);
                        pending.retain(|p| {
                            let pending = Type::class(*p);
                            !closure
                                .iter()
                                .any(|c| self.sub_erasure(&Type::class(*c), &pending))
                        });
                        continue;
                    }
                    let abstract_other = ot.class_id().is_some_and(|c| {
                        let f = self.class_flags(c);
                        f.contains(Flags::ABSTRACT) || f.contains(Flags::INTERFACE)
                    });
                    if abstract_other {
                        pending.retain(|pend| {
                            !permitted.iter().any(|perm| {
                                self.sub_erasure(&Type::class(*perm), ot)
                                    && self.sub_erasure(&Type::class(*perm), &Type::class(*pend))
                            })
                        });
                    }
                }
                if pending.is_empty() {
                    to_add.push(Pd::binding(clazz_ty));
                }
            }
            if !to_add.is_empty() {
                let mut out = patterns.to_vec();
                for p in to_add {
                    add(&mut out, p);
                }
                return out;
            }
        }
        patterns.to_vec()
    }

    fn nested_equivalent(&self, a: &[Pd], b: &[Pd], mismatch: usize, hashes: bool) -> bool {
        for i in 0..a.len() {
            if i == mismatch || a[i] == b[i] {
                continue;
            }
            if hashes {
                return false;
            }
            let Pd::Binding(cand, _) = &b[i] else {
                return false;
            };
            match &a[i] {
                Pd::Binding(ex, _) => {
                    if !self.sub_erasure(ex, cand) {
                        return false;
                    }
                }
                Pd::Record { .. } => {
                    if self.cx.sources.options.javac < REDUCED_RECORD_SOURCES_SINCE {
                        return false;
                    }
                    let mut pending: Vec<&Pd> = b[i].sources().iter().collect();
                    loop {
                        match pending.pop() {
                            Some(replaced) if *replaced == a[i] => break,
                            Some(replaced) => pending.extend(replaced.sources()),
                            None => return false,
                        }
                    }
                }
            }
        }
        true
    }

    fn reduce_nested(&self, patterns: &[Pd], hashes: bool) -> Vec<Pd> {
        let mut classes: Vec<ClassId> = Vec::new();
        for p in patterns {
            if let Pd::Record { class, .. } = p
                && !classes.contains(class)
            {
                classes.push(*class);
            }
        }
        for class in classes {
            let group: Vec<Pd> = patterns
                .iter()
                .filter(|p| matches!(p, Pd::Record { class: c, .. } if *c == class))
                .cloned()
                .collect();
            let count = self
                .model()
                .complete(class)
                .map(|i| i.record_components.len())
                .unwrap_or(0);
            let mut current = group.clone();
            for m in 0..count {
                let candidates: Vec<Pd> = current
                    .iter()
                    .filter(|p| matches!(p, Pd::Record { nested, .. } if nested.len() == count))
                    .cloned()
                    .collect();
                for (fi, one) in candidates.iter().enumerate() {
                    let Pd::Record {
                        nested: one_nested,
                        comps,
                        ty,
                        ..
                    } = one
                    else {
                        continue;
                    };
                    let mut join = vec![one.clone()];
                    for (ni, other) in candidates.iter().enumerate() {
                        if fi == ni {
                            continue;
                        }
                        if let Pd::Record { nested: on, .. } = other
                            && self.nested_equivalent(one_nested, on, m, hashes)
                        {
                            join.push(other.clone());
                        }
                    }
                    let mut nested_set: Vec<Pd> = Vec::new();
                    for j in &join {
                        if let Pd::Record { nested, .. } = j {
                            add(&mut nested_set, nested[m].clone());
                        }
                    }
                    let mut updated = self.reduce_nested(&nested_set, hashes);
                    updated = self.reduce_records(&updated);
                    updated = self.remove_covered_records(&updated);
                    let comp_ty = comps.get(m).cloned().unwrap_or(Type::Error);
                    updated = self.reduce_bindings(&comp_ty, &updated);
                    if !set_eq(&nested_set, &updated) {
                        let sources: Sources = (self.cx.sources.options.javac
                            >= REPLACED_NESTED_SOURCES_SINCE)
                            .then(|| join.as_slice().into());
                        if hashes {
                            current.retain(|c| !join.contains(c));
                        }
                        for u in updated {
                            let mut nn = one_nested.clone();
                            nn[m] = u;
                            add(
                                &mut current,
                                Pd::Record {
                                    class,
                                    ty: ty.clone(),
                                    comps: comps.clone(),
                                    nested: nn,
                                    sources: sources.clone(),
                                },
                            );
                        }
                    }
                }
            }
            if !set_eq(&current, &group) {
                let mut result: Vec<Pd> = patterns
                    .iter()
                    .filter(|p| !group.contains(p))
                    .cloned()
                    .collect();
                for c in current {
                    add(&mut result, c);
                }
                return result;
            }
        }
        patterns.to_vec()
    }

    fn reduce_records(&self, patterns: &[Pd]) -> Vec<Pd> {
        let mut out = Vec::new();
        for p in patterns {
            add(&mut out, self.reduce_record(p));
        }
        out
    }

    fn reduce_record(&self, p: &Pd) -> Pd {
        let Pd::Record {
            class,
            ty,
            comps,
            nested,
            ..
        } = p
        else {
            return p.clone();
        };
        if comps.len() != nested.len() {
            return p.clone();
        }
        let mut reduced = nested.clone();
        let mut changed = false;
        let mut covered = true;
        for i in 0..comps.len() {
            let n = self.reduce_record(&nested[i]);
            if n != nested[i] {
                changed = true;
                reduced[i] = n.clone();
            }
            covered &= self.check_covered(&comps[i], std::slice::from_ref(&n));
        }
        let sources = || Some(Rc::from([p.clone()]));
        if covered {
            Pd::Binding(ty.clone(), sources())
        } else if changed {
            Pd::Record {
                class: *class,
                ty: ty.clone(),
                comps: comps.clone(),
                nested: reduced,
                sources: sources(),
            }
        } else {
            p.clone()
        }
    }

    fn remove_covered_records(&self, patterns: &[Pd]) -> Vec<Pd> {
        let bindings: Vec<ClassId> = patterns
            .iter()
            .filter_map(|p| match p {
                Pd::Binding(t, _) => t.class_id(),
                _ => None,
            })
            .collect();
        patterns
            .iter()
            .filter(|p| !matches!(p, Pd::Record { class, .. } if bindings.contains(class)))
            .cloned()
            .collect()
    }

    fn check_covered(&self, sel: &Type, patterns: &[Pd]) -> bool {
        self.components(sel)
            .iter()
            .any(|c| self.covered_by(c, patterns, 0))
    }

    fn bp_covered(&self, comp: &Type, p: &Pd) -> bool {
        match p {
            Pd::Binding(t, _) => {
                let s = self.erased(comp);
                let t = self.erased(t);
                if t.is_primitive() && !s.is_primitive() {
                    self.syms().unboxed(&s).is_some_and(|from| {
                        self.types()
                            .is_unconditionally_exact(&Type::Primitive(from), &t)
                    })
                } else if s.is_primitive() || t.is_primitive() {
                    self.types().is_unconditionally_exact(&s, &t)
                        || (t.is_primitive()
                            && self.syms().unboxed(&s).map(Type::Primitive) == Some(t.clone()))
                } else {
                    self.types().is_subtype(&s, &t)
                }
            }
            Pd::Record { .. } => false,
        }
    }

    fn covered_by(&self, sel: &Type, patterns: &[Pd], depth: u32) -> bool {
        if depth > MAX_SEALED_DEPTH {
            return false;
        }
        crate::enter::guarded(|| self.covered_at(sel, patterns, depth))
    }

    fn covered_at(&self, sel: &Type, patterns: &[Pd], depth: u32) -> bool {
        let recursive = self.syms().ecj || self.cx.sources.options.javac >= COVERED_PERMITTED_SINCE;
        for p in patterns {
            if self.bp_covered(sel, p) {
                return true;
            }
            if recursive
                && let Some(c) = self.erased(sel).class_id()
                && self.is_sealed_abstract(c)
            {
                return self
                    .permitted(c)
                    .into_iter()
                    .filter(|s| self.applicable_subtype(sel, *s))
                    .all(|s| {
                        let inst = self.instantiate_for(sel, s).unwrap_or(Type::class(s));
                        self.covered_by(&inst, patterns, depth + 1)
                    });
            }
        }
        false
    }

    fn coverage(&self, sel: &Type, mut patterns: Vec<Pd>) -> (bool, Vec<Pd>) {
        let mut hashes = true;
        let mut seen: Vec<Vec<Pd>> = Vec::new();
        loop {
            let mut updated = self.reduce_bindings(sel, &patterns);
            updated = self.reduce_nested(&updated, hashes);
            updated = self.reduce_records(&updated);
            updated = self.remove_covered_records(&updated);
            let mut repeat = !set_eq(&updated, &patterns);
            if self.check_covered(sel, &patterns) {
                return (true, Vec::new());
            }
            if !repeat {
                repeat = hashes && !seen.iter().any(|s| set_eq(s, &updated));
                if repeat {
                    seen.push(updated.clone());
                }
                hashes = false;
            } else {
                hashes = true;
            }
            patterns = updated;
            if !repeat {
                break;
            }
        }
        if self.check_covered(sel, &patterns) {
            return (true, Vec::new());
        }
        (false, patterns)
    }

    fn missing_patterns(&self, sel: &Type, base: &[Pd]) -> Vec<Pd> {
        let sel_e = self.erased(sel);
        let Some(c) = sel_e.class_id() else {
            return vec![Pd::binding(sel_e)];
        };
        if !self.is_sealed_abstract(c) {
            return self.expand_record(&sel_e, base);
        }
        let leaves = self.leaf_permitted(&sel_e, sel);
        let mut missing: Vec<Pd> = Vec::new();
        for l in &leaves {
            let lt = Type::class(*l);
            if self.covered_by(&lt, base, 0) {
                continue;
            }
            for m in self.expand_record(&lt, base) {
                add(&mut missing, m);
            }
        }
        if missing.is_empty() {
            return vec![Pd::binding(sel_e)];
        }
        let all_leaves_missing = leaves
            .iter()
            .all(|l| missing.contains(&Pd::binding(Type::class(*l))));
        if all_leaves_missing && missing.len() == leaves.len() {
            return vec![Pd::binding(sel_e)];
        }
        missing
    }

    fn expand_record(&self, t: &Type, base: &[Pd]) -> Vec<Pd> {
        let Some(c) = t.class_id() else {
            return vec![Pd::binding(t.clone())];
        };
        let bases: Vec<&Pd> = base
            .iter()
            .filter(|p| matches!(p, Pd::Record { class, .. } if *class == c))
            .collect();
        let Some(Pd::Record { comps, ty, .. }) = bases.first().map(|p| (*p).clone()) else {
            return vec![Pd::binding(t.clone())];
        };
        let mut combos: Vec<Vec<Type>> = vec![Vec::new()];
        for comp in &comps {
            let erased = self.erased(comp);
            let options: Vec<Type> = match erased.class_id() {
                Some(cc) if self.is_sealed_abstract(cc) => self
                    .leaf_permitted(comp, comp)
                    .into_iter()
                    .map(Type::class)
                    .collect(),
                _ => vec![erased],
            };
            let mut next = Vec::new();
            for existing in &combos {
                for o in &options {
                    let mut e = existing.clone();
                    e.push(o.clone());
                    next.push(e);
                }
            }
            combos = next;
        }
        let mut out = Vec::new();
        for combo in combos {
            let covered = bases.iter().any(|b| {
                let Pd::Record { nested, .. } = b else {
                    return false;
                };
                nested
                    .iter()
                    .zip(combo.iter())
                    .all(|(n, ct)| self.covered_by(ct, std::slice::from_ref(n), 0))
            });
            if !covered {
                out.push(Pd::Record {
                    class: c,
                    ty: ty.clone(),
                    comps: comps.clone(),
                    nested: combo.into_iter().map(Pd::binding).collect(),
                    sources: None,
                });
            }
        }
        if out.is_empty() {
            vec![Pd::binding(t.clone())]
        } else {
            self.collapse(out, &comps)
        }
    }

    fn collapse(&self, mut combos: Vec<Pd>, comps: &[Type]) -> Vec<Pd> {
        loop {
            let mut changed = false;
            'outer: for col in 0..comps.len() {
                let erased = self.erased(&comps[col]);
                let leaves: Vec<Type> = match erased.class_id() {
                    Some(cc) if self.is_sealed_abstract(cc) => self
                        .leaf_permitted(&comps[col], &comps[col])
                        .into_iter()
                        .map(Type::class)
                        .collect(),
                    _ => continue,
                };
                for i in 0..combos.len() {
                    let Pd::Record { nested: ni, .. } = &combos[i] else {
                        continue;
                    };
                    let group: Vec<usize> = (0..combos.len())
                        .filter(|j| match &combos[*j] {
                            Pd::Record { nested: nj, .. } => {
                                (0..ni.len()).all(|k| k == col || nj[k] == ni[k])
                            }
                            _ => false,
                        })
                        .collect();
                    let covered = leaves.iter().all(|l| {
                        group.iter().any(|j| match &combos[*j] {
                            Pd::Record { nested, .. } => nested[col] == Pd::binding(l.clone()),
                            _ => false,
                        })
                    });
                    if covered && group.len() > 1 {
                        let mut merged = combos[i].clone();
                        if let Pd::Record { nested, .. } = &mut merged {
                            nested[col] = Pd::binding(erased);
                        }
                        let mut next: Vec<Pd> = Vec::new();
                        for (j, c) in combos.iter().enumerate() {
                            if j == group[0] {
                                add(&mut next, merged.clone());
                            } else if !group.contains(&j) {
                                add(&mut next, c.clone());
                            }
                        }
                        combos = next;
                        changed = true;
                        break 'outer;
                    }
                }
            }
            if !changed {
                return combos;
            }
        }
    }
}
