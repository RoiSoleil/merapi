use std::collections::BTreeSet;
use std::sync::Arc;

use merapi_model::{ClassId, Flags, Type, TypeVarId, Wildcard};
use merapi_span::{Symbol, TextSize};

use crate::attr::Attr;
use crate::generics::{Conversion, TypeOps};
use crate::ir::*;

const MAX_AVATARS: usize = 4096;
const MAX_MISSING: usize = 10_000;

struct Column {
    ty: Type,
    children: Vec<usize>,
    error: bool,
    unnamed: bool,
}

struct Slot {
    ty: Type,
    next: Option<usize>,
    nested: Option<usize>,
    unconditional: bool,
}

struct RecordNode {
    ty: Type,
    first: Option<usize>,
}

#[derive(Default)]
struct Coverage {
    columns: Vec<Column>,
    slots: Vec<Slot>,
    records: Vec<RecordNode>,
    missing: BTreeSet<String>,
    unnameable: bool,
    inferred: Vec<TextSize>,
}

struct Alternative {
    parts: Vec<String>,
    leaf: Option<usize>,
    missing: bool,
    unnameable: bool,
}

fn unguarded(c: &Case) -> bool {
    c.guard
        .as_ref()
        .is_none_or(|g| g.constant.as_ref().and_then(Const::as_bool) == Some(true))
}

fn prepend(head: &str, tail: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(tail.len() + 1);
    out.push(head.to_string());
    out.extend(tail);
    out
}

impl Coverage {
    fn column(&mut self, ty: Type) -> usize {
        self.columns.push(Column {
            ty,
            children: Vec::new(),
            error: false,
            unnamed: false,
        });
        self.columns.len() - 1
    }

    fn mark_unnamed(&mut self, column: usize) {
        let mut todo = vec![column];
        while let Some(c) = todo.pop() {
            if std::mem::replace(&mut self.columns[c].unnamed, true) {
                continue;
            }
            for &slot in &self.columns[c].children {
                let slot = &self.slots[slot];
                todo.extend(slot.nested.and_then(|r| self.records[r].first));
                todo.extend(slot.next);
            }
        }
    }
}

impl Attr<'_, '_> {
    pub(crate) fn ecj_exhausts(
        &self,
        seltype: &Type,
        cases: &[Case],
        inferred: Vec<TextSize>,
    ) -> (bool, Vec<String>) {
        let labels = || {
            cases
                .iter()
                .flat_map(|c| c.pats.iter().map(move |p| (c, p)))
        };
        let mut patterns: Vec<&Pattern> = Vec::new();
        let mut constants: Vec<(ClassId, Symbol)> = Vec::new();
        let mut has_records = false;
        for (case, (label, _)) in labels() {
            match label {
                CaseLabel::Pattern(p) => {
                    has_records |= matches!(p.kind, PatternKind::Record { .. });
                    if unguarded(case) && !matches!(p.ty, Type::Error) {
                        patterns.push(p);
                    }
                }
                CaseLabel::Enum { class, name } => constants.push((*class, *name)),
                _ => {}
            }
        }
        let mut coverage = Coverage {
            inferred,
            ..Coverage::default()
        };
        let captured = match self.types().mt {
            Some(mt) => mt.capture(seltype),
            None => seltype.clone(),
        };
        if patterns
            .iter()
            .any(|p| self.ecj_covers_type(p, &captured, &coverage.inferred))
        {
            return (true, Vec::new());
        }

        let covered = if self.ecj_sealed(seltype) {
            self.ecj_covers_sealed(seltype, &patterns, &constants, has_records, &mut coverage)
        } else {
            has_records
                && self.ecj_record(seltype).is_some()
                && !self.ecj_components(seltype).is_empty()
                && self.ecj_covers_record(seltype, &patterns, &mut coverage)
        };
        if coverage.unnameable {
            coverage.missing.clear();
        }
        (covered, coverage.missing.into_iter().collect())
    }

    fn ecj_flags(&self, class: ClassId) -> Flags {
        self.model()
            .complete(class)
            .map_or(Flags(0), |info| info.flags)
    }

    pub(crate) fn ecj_bounds(&self, t: &Type) -> Vec<Type> {
        let upper = match self.types().mt {
            Some(mt) => mt.upper_bound(t),
            None => self.types().upper_bound(t),
        };
        match &upper {
            Type::Intersection(i) => i.explicit_components().to_vec(),
            _ if upper == *t => Vec::new(),
            _ => vec![upper],
        }
    }

    pub(crate) fn ecj_sealed(&self, t: &Type) -> bool {
        match t {
            Type::Class(c) => self.ecj_flags(c.class).contains(Flags::SEALED),
            Type::TypeVar(_) | Type::Captured(_) => {
                self.ecj_bounds(t).iter().any(|b| self.ecj_sealed(b))
            }
            _ => false,
        }
    }

    fn ecj_abstract_sealed(&self, t: &Type) -> bool {
        let Type::Class(c) = t else {
            return false;
        };
        let flags = self.ecj_flags(c.class);
        flags.contains(Flags::SEALED)
            && (flags.contains(Flags::ABSTRACT) || flags.contains(Flags::INTERFACE))
    }

    fn ecj_record(&self, t: &Type) -> Option<ClassId> {
        let Type::Class(c) = t else {
            return None;
        };
        self.ecj_flags(c.class)
            .contains(Flags::RECORD)
            .then_some(c.class)
    }

    fn ecj_components(&self, t: &Type) -> Vec<Type> {
        let Some(class) = self.ecj_record(t) else {
            return Vec::new();
        };
        let Ok(info) = self.model().complete(class) else {
            return Vec::new();
        };
        info.record_components
            .iter()
            .map(|c| self.types().member_type(t, class, &c.ty))
            .collect()
    }

    fn ecj_erasure_fits(&self, t: &Type, s: &Type) -> bool {
        let types = self.types();
        let (t, s) = (types.erasure(t), types.erasure(s));
        match (&t, &s) {
            (Type::Primitive(from), Type::Primitive(to)) => {
                from == to || crate::types::prim_widens(*from, *to)
            }
            _ => t == s || types.is_subtype(&t, &s),
        }
    }

    fn ecj_covers_type(&self, p: &Pattern, t: &Type, inferred: &[TextSize]) -> bool {
        let PatternKind::Record { record, components } = &p.kind else {
            return !matches!(p.ty, Type::Error) && self.ecj_type_covered(t, &p.ty);
        };
        if self.ecj_record(t) != Some(*record) {
            return false;
        }
        let own = self.ecj_components(&p.ty);
        let wild = matches!(t, Type::Class(c)
            if c.args.iter().any(|a| matches!(a, Type::Wildcard(_))));
        let declared = match p.ty == *t && !wild {
            true => own.clone(),
            false => self.ecj_uncaptured_components(t),
        };
        own.len() == components.len()
            && components
                .iter()
                .zip(own.iter().zip(&declared))
                .all(|(c, (own, declared))| {
                    match is_record(&c.pattern) || !from_component(&c.pattern, inferred) {
                        true => self.ecj_covers_type(&c.pattern, declared, inferred),
                        false => self.ecj_type_covered(declared, own),
                    }
                })
    }

    fn ecj_type_covered(&self, t: &Type, pattern: &Type) -> bool {
        match t {
            _ if t == pattern => true,
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) => self.ecj_type_covered(b, pattern),
                _ => pattern.class_id() == Some(self.syms().object),
            },
            _ => {
                let object = self.syms().object;
                let known = match t {
                    Type::TypeVar(_) | Type::Captured(_) => {
                        let mut bounds = self.ecj_bounds(t).into_iter();
                        bounds.find(|b| self.syms().unboxed(b).is_some())
                    }
                    _ => None,
                };
                let t = known.as_ref().unwrap_or(t);
                let value = match t {
                    _ if !self.cx.preview => None,
                    Type::Primitive(p) => Some(*p),
                    _ => self.syms().unboxed(t),
                };
                match (value, pattern) {
                    (Some(from), Type::Primitive(to)) => {
                        let from = Type::Primitive(from);
                        from == *pattern
                            || self
                                .types()
                                .is_unconditionally_exact(&from, &Type::Primitive(*to))
                    }
                    (Some(from), _) if t.is_primitive() => {
                        pattern.class_id() == Some(object)
                            || self.types().is_subtype(&self.syms().boxed(from), pattern)
                    }
                    _ => {
                        t == pattern
                            || !t.is_primitive()
                                && !pattern.is_primitive()
                                && self.types().is_subtype(t, pattern)
                    }
                }
            }
        }
    }

    fn ecj_uncaptured_components(&self, t: &Type) -> Vec<Type> {
        let (Some(class), Type::Class(c)) = (self.ecj_record(t), t) else {
            return Vec::new();
        };
        let types = self.types();
        let params = types.type_params(class);
        if params.len() != c.args.len() {
            return self.ecj_components(t);
        }
        let Ok(info) = self.model().complete(class) else {
            return Vec::new();
        };
        info.record_components
            .iter()
            .map(|rc| types.subst(&rc.ty, params, &c.args))
            .collect()
    }

    pub(crate) fn ecj_permitted(&self, t: &Type) -> Vec<Type> {
        let types = self.types();
        match t {
            Type::Class(c) => {
                let Ok(info) = self.model().complete(c.class) else {
                    return Vec::new();
                };
                let permitted = info.permitted_subclasses.iter().copied();
                if types.type_params(c.class).is_empty() {
                    return permitted.map(Type::class).collect();
                }
                permitted
                    .filter_map(|p| self.ecj_permitted_type(t, c.class, p))
                    .collect()
            }
            Type::TypeVar(_) | Type::Captured(_) => {
                let bounds = self.ecj_bounds(t);
                let object = self.syms().object;
                let fits = |p: &Type| {
                    bounds.iter().all(|b| {
                        b.class_id() == Some(object)
                            || types.is_subtype_unchecked(p, b) != Conversion::No
                    })
                };
                let mut out: Vec<Type> = Vec::new();
                for bound in bounds.iter().filter(|b| self.ecj_sealed(b)) {
                    for p in self.ecj_permitted(bound) {
                        if !out.contains(&p) && fits(&p) {
                            out.push(p);
                        }
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }

    fn ecj_permitted_type(&self, t: &Type, class: ClassId, permitted: ClassId) -> Option<Type> {
        let types = self.types();
        let declared = types.this_type(permitted);
        let found = types.as_super(&declared, class)?;
        if self.ecj_provably_distinct(&found, t) == Some(true) {
            return None;
        }
        let mut map: Vec<(TypeVarId, Type)> = Vec::new();
        let (mut formal, mut actual) = (Some(&found), Some(t));
        while let (Some(Type::Class(f)), Some(Type::Class(a))) = (formal, actual) {
            for (f, a) in f.args.iter().zip(a.args.iter()) {
                if let Type::TypeVar(v) = f {
                    match map.iter_mut().find(|(k, _)| k == v) {
                        Some(entry) => entry.1 = a.clone(),
                        None => map.push((*v, a.clone())),
                    }
                }
            }
            (formal, actual) = (f.outer.as_ref(), a.outer.as_ref());
        }
        let mut params: Vec<TypeVarId> = Vec::new();
        let mut level = Some(&declared);
        while let Some(Type::Class(c)) = level {
            params.extend(c.args.iter().filter_map(|a| match a {
                Type::TypeVar(v) => Some(*v),
                _ => None,
            }));
            level = c.outer.as_ref();
        }
        let args: Vec<Type> = params
            .iter()
            .map(|p| match map.iter().find(|(k, _)| k == p) {
                Some((_, a)) => a.clone(),
                None => Type::Wildcard(Arc::new(Wildcard::Unbounded)),
            })
            .collect();
        Some(types.subst(&declared, &params, &args))
    }

    fn ecj_avatars(&self, t: &Type) -> Vec<Type> {
        let mut out = self.ecj_permitted(t);
        if let Type::Class(c) = t {
            let flags = self.ecj_flags(c.class);
            let closed = [Flags::INTERFACE, Flags::ABSTRACT, Flags::ENUM];
            if !closed.into_iter().any(|f| flags.contains(f)) {
                out.push(t.clone());
            }
        }
        let mut next = 0;
        while next < out.len() && out.len() < MAX_AVATARS {
            if self.ecj_sealed(&out[next]) {
                for p in self.ecj_permitted(&out[next].clone()) {
                    if !out.contains(&p) {
                        out.push(p);
                    }
                }
            }
            next += 1;
        }
        out
    }

    fn ecj_covers_sealed(
        &self,
        sealed: &Type,
        patterns: &[&Pattern],
        constants: &[(ClassId, Symbol)],
        has_records: bool,
        coverage: &mut Coverage,
    ) -> bool {
        let mut covered = true;
        let mut avatars = self.ecj_avatars(sealed);
        avatars.sort_by_cached_key(|t| self.ecj_simple_type(t));
        for next in avatars {
            if self.ecj_abstract_sealed(&next) {
                continue;
            }
            let class = next.class_id();
            if let Some(class) = class.filter(|c| self.ecj_flags(*c).contains(Flags::ENUM))
                && self
                    .enum_constant_names(class)
                    .iter()
                    .all(|n| constants.contains(&(class, *n)))
            {
                continue;
            }
            let mut detailed = false;
            let found = match self.ecj_record(&next) {
                Some(record) if has_records => {
                    let whole = patterns
                        .iter()
                        .any(|p| !is_record(p) && self.ecj_erasure_fits(&next, &p.ty));
                    let named = patterns
                        .iter()
                        .rev()
                        .find(|p| is_record(p) && p.ty.class_id() == Some(record));
                    whole
                        || named.is_some_and(|p| {
                            detailed = true;
                            self.ecj_covers_record(&p.ty, patterns, coverage)
                        })
                }
                _ => patterns.iter().any(|p| self.ecj_erasure_fits(&next, &p.ty)),
            };
            if !found {
                covered = false;
                if !detailed {
                    coverage.unnameable |= !self.ecj_nameable(&next);
                    let shown = format!("{} _", self.ecj_simple_type(&next));
                    coverage.missing.insert(shown);
                }
            }
        }
        covered
    }

    fn ecj_covers_record(
        &self,
        record: &Type,
        patterns: &[&Pattern],
        coverage: &mut Coverage,
    ) -> bool {
        let head = self.ecj_record_node(record.clone(), coverage);
        for p in patterns {
            self.ecj_add_record(head, p, coverage);
        }
        let covered = (0..coverage.columns.len()).all(|c| self.ecj_column_covered(c, coverage));
        if !covered && !coverage.unnameable {
            let mut path = Vec::new();
            for found in self.ecj_record_alternatives(head, &mut path, coverage) {
                if found.missing {
                    if found.unnameable {
                        coverage.unnameable = true;
                        break;
                    }
                    coverage.missing.extend(found.parts);
                }
            }
        }
        covered
    }

    fn ecj_record_node(&self, ty: Type, coverage: &mut Coverage) -> usize {
        let first = self.ecj_components(&ty).into_iter().next();
        let first = first.map(|t| coverage.column(t));
        coverage.records.push(RecordNode { ty, first });
        coverage.records.len() - 1
    }

    fn ecj_add_record(&self, node: usize, p: &Pattern, coverage: &mut Coverage) -> Vec<usize> {
        let RecordNode { ty, first } = &coverage.records[node];
        let (PatternKind::Record { record, components }, Some(first)) = (&p.kind, *first) else {
            return Vec::new();
        };
        if ty.class_id() != Some(*record) {
            return Vec::new();
        }
        let types = self.ecj_components(&p.ty);
        let mut columns = vec![first];
        let mut leaves = Vec::new();
        for (i, c) in components.iter().enumerate() {
            if i > 0 {
                let Some(ty) = types.get(i) else {
                    return Vec::new();
                };
                columns = std::mem::take(&mut leaves);
                for slot in &mut columns {
                    let next = match coverage.slots[*slot].next {
                        Some(next) => next,
                        None => {
                            let next = coverage.column(ty.clone());
                            coverage.slots[*slot].next = Some(next);
                            next
                        }
                    };
                    *slot = next;
                }
            }
            let unnamed = matches!(
                c.pattern.kind,
                PatternKind::Any | PatternKind::Binding(None)
            );
            let whole = i > 0 && unnamed && !self.ecj_components(&c.pattern.ty).is_empty();
            for &column in &columns {
                if whole {
                    coverage.mark_unnamed(column);
                }
                leaves.extend(self.ecj_add_component(column, c, types.get(i), coverage));
            }
        }
        leaves
    }

    fn ecj_add_component(
        &self,
        column: usize,
        component: &RecordComponentPattern,
        declared: Option<&Type>,
        coverage: &mut Coverage,
    ) -> Vec<usize> {
        let pattern = &component.pattern;
        if matches!(pattern.ty, Type::Error) {
            coverage.columns[column].error = true;
            return Vec::new();
        }
        let types = self.types();
        let ty = match declared {
            Some(t) if from_component(pattern, &coverage.inferred) => t.clone(),
            _ => pattern.ty.clone(),
        };
        let same = |coverage: &Coverage, t: &Type| {
            let erased = types.erasure(t);
            let children = coverage.columns[column].children.iter().copied();
            let mut children = children;
            children.find(|&c| types.erasure(&coverage.slots[c].ty) == erased)
        };
        let add = |coverage: &mut Coverage, t: Type| {
            let front = types.is_subtype(&coverage.columns[column].ty, &t);
            coverage.slots.push(Slot {
                ty: t,
                next: None,
                nested: None,
                unconditional: false,
            });
            let slot = coverage.slots.len() - 1;
            let children = &mut coverage.columns[column].children;
            children.insert(if front { 0 } else { children.len() }, slot);
            slot
        };
        let mut slots = Vec::new();
        if let Some(child) = same(coverage, &ty) {
            slots.push(child);
        } else if self.ecj_abstract_sealed(&ty) && !self.ecj_permitted(&ty).is_empty() {
            for permitted in self.ecj_permitted(&ty) {
                let child = match same(coverage, &permitted) {
                    Some(child) => child,
                    None => add(coverage, permitted),
                };
                slots.push(child);
            }
        } else {
            slots.push(add(coverage, ty.clone()));
        }
        let Some(&child) = slots.last() else {
            return slots;
        };
        if is_record(pattern) && !self.ecj_components(&pattern.ty).is_empty() {
            let nested = match coverage.slots[child].nested {
                Some(nested) => nested,
                None => {
                    let nested = self.ecj_record_node(ty, coverage);
                    coverage.slots[child].nested = Some(nested);
                    nested
                }
            };
            slots.pop();
            slots.extend(self.ecj_add_record(nested, pattern, coverage));
        } else {
            coverage.slots[child].unconditional = true;
        }
        slots
    }

    fn ecj_column_covered(&self, column: usize, coverage: &Coverage) -> bool {
        let column = &coverage.columns[column];
        if column.error || column.unnamed {
            return !column.error;
        }
        let found = |t: &Type| {
            let mut children = column.children.iter();
            children.any(|&c| self.ecj_erasure_fits(t, &coverage.slots[c].ty))
        };
        if !self.ecj_sealed(&column.ty) {
            return found(&column.ty);
        }
        self.ecj_avatars(&column.ty).iter().all(|t| {
            found(t)
                || self.ecj_sealed(t) && {
                    let avatars = self.ecj_avatars(t);
                    !avatars.is_empty() && avatars.iter().all(found)
                }
        })
    }

    fn ecj_record_alternatives(
        &self,
        node: usize,
        path: &mut Vec<ClassId>,
        coverage: &Coverage,
    ) -> Vec<Alternative> {
        let RecordNode { ty, first } = &coverage.records[node];
        let Some(class) = ty.class_id().filter(|c| !path.contains(c)) else {
            return Vec::new();
        };
        path.push(class);
        let name = self.ecj_simple_type(ty);
        let hidden = !self.ecj_nameable(ty);
        let types = self.ecj_components(ty);
        let mut found = self.ecj_column_alternatives(&types, *first, None, path, coverage);
        for alternative in &mut found {
            alternative.parts = vec![format!("{name}({})", alternative.parts.join(","))];
            alternative.unnameable |= hidden;
        }
        path.pop();
        found
    }

    fn ecj_column_alternatives(
        &self,
        types: &[Type],
        column: Option<usize>,
        leaf: Option<usize>,
        path: &mut Vec<ClassId>,
        coverage: &Coverage,
    ) -> Vec<Alternative> {
        let rest = |types: &[Type]| -> (Vec<String>, bool) {
            let shown = types
                .iter()
                .map(|t| format!("{} _", self.ecj_simple_type(t)));
            (shown.collect(), types.iter().any(|t| !self.ecj_nameable(t)))
        };
        let Some((ty, others)) = types.split_first() else {
            return vec![Alternative {
                parts: Vec::new(),
                leaf,
                missing: false,
                unnameable: false,
            }];
        };
        let Some(column) = column else {
            let (parts, unnameable) = rest(types);
            return vec![Alternative {
                parts,
                leaf: None,
                missing: true,
                unnameable,
            }];
        };
        let mut universe: Vec<Type> = match self.ecj_sealed(ty) {
            true => self.ecj_avatars(ty),
            false => vec![ty.clone()],
        };
        if self.ecj_sealed(ty) {
            universe.retain(|t| !self.ecj_abstract_sealed(t));
        }
        universe.sort_by_cached_key(|t| self.ecj_simple_type(t));
        let mut out = Vec::new();
        for u in universe {
            if out.len() > MAX_MISSING {
                break;
            }
            let shown = format!("{} _", self.ecj_simple_type(&u));
            let hidden = !self.ecj_nameable(&u);
            let missing = |head: &str, hidden: bool| {
                let (parts, unnameable) = rest(others);
                Alternative {
                    parts: prepend(head, parts),
                    leaf: None,
                    missing: true,
                    unnameable: hidden || unnameable,
                }
            };
            let children = &coverage.columns[column].children;
            let child = children
                .iter()
                .find(|&&c| self.ecj_erasure_fits(&u, &coverage.slots[c].ty));
            let Some(&child) = child else {
                out.push(missing(&shown, hidden));
                continue;
            };
            let slot = &coverage.slots[child];
            let inner = match slot.nested.filter(|_| !slot.unconditional) {
                Some(nested) => self.ecj_record_alternatives(nested, path, coverage),
                None => vec![Alternative {
                    parts: vec![shown],
                    leaf: Some(child),
                    missing: false,
                    unnameable: hidden,
                }],
            };
            for found in inner {
                let head = found.parts.first().map_or("", String::as_str);
                if found.missing {
                    out.push(missing(head, found.unnameable));
                    continue;
                }
                let next = found.leaf.and_then(|l| coverage.slots[l].next);
                let tails = self.ecj_column_alternatives(others, next, found.leaf, path, coverage);
                out.extend(tails.into_iter().map(|tail| Alternative {
                    parts: prepend(head, tail.parts),
                    leaf: tail.leaf,
                    missing: tail.missing,
                    unnameable: found.unnameable || tail.unnameable,
                }));
            }
        }
        out
    }

    fn ecj_simple_type(&self, t: &Type) -> String {
        match t {
            Type::Class(c) => self.types().simple_name(c.class),
            Type::Array(e) => format!("{}[]", self.ecj_simple_type(e)),
            _ => self.ecj_short_type(t),
        }
    }

    fn ecj_nameable(&self, t: &Type) -> bool {
        match t {
            Type::Array(e) => self.ecj_nameable(e),
            Type::Class(c) => self.site_class_accessible(c.class),
            _ => true,
        }
    }
}

fn from_component(p: &Pattern, inferred: &[TextSize]) -> bool {
    matches!(p.kind, PatternKind::Any) || inferred.contains(&p.pos) && !is_record(p)
}

fn is_record(p: &Pattern) -> bool {
    matches!(p.kind, PatternKind::Record { .. })
}
