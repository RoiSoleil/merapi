use std::sync::Arc;

use merapi_model::{ClassType, Type, Wildcard};

use crate::types::Types;

enum Bound {
    Cycle,
    Missing,
    Found(Type),
}

fn array(mut t: Type, dimensions: usize) -> Type {
    for _ in 0..dimensions {
        t = Type::array(t);
    }
    t
}

fn leaf(t: &Type) -> (&Type, usize) {
    let (mut t, mut dimensions) = (t, 0);
    while let Type::Array(e) = t {
        t = e;
        dimensions += 1;
    }
    (t, dimensions)
}

fn wildcard(w: Wildcard) -> Type {
    Type::Wildcard(Arc::new(w))
}

fn note(out: &mut Vec<(Type, Vec<Type>)>, erased: &Type, invocation: Type) {
    match out.iter_mut().find(|(e, _)| e == erased) {
        Some((_, found)) if found.contains(&invocation) => {}
        Some((_, found)) => found.push(invocation),
        None => out.push((erased.clone(), vec![invocation])),
    }
}

fn well_known_id(name: &str) -> Option<u32> {
    Some(match name {
        "java/lang/Object" => 1,
        "java/lang/String" => 11,
        "java/lang/Class" => 16,
        "java/lang/StringBuffer" => 17,
        "java/lang/Error" => 19,
        "java/lang/Throwable" => 21,
        "java/lang/RuntimeException" => 24,
        "java/lang/Exception" => 25,
        "java/lang/Byte" => 26,
        "java/lang/Short" => 27,
        "java/lang/Character" => 28,
        "java/lang/Integer" => 29,
        "java/lang/Long" => 30,
        "java/lang/Float" => 31,
        "java/lang/Double" => 32,
        "java/lang/Boolean" => 33,
        "java/lang/Void" => 34,
        "java/lang/Cloneable" => 36,
        "java/io/Serializable" => 37,
        "java/lang/Iterable" => 38,
        "java/util/Iterator" => 39,
        "java/lang/StringBuilder" => 40,
        "java/lang/Enum" => 41,
        "java/util/Collection" => 59,
        "java/util/List" => 92,
        _ => return None,
    })
}

impl Types<'_> {
    pub(crate) fn ecj_type_rank(&self, t: &Type) -> (u32, bool) {
        let captured = crate::types::mentions(t, &mut |x| matches!(x, Type::Captured(_)));
        let known = match t {
            Type::Class(c) if c.args.is_empty() => {
                well_known_id(self.model.class_name(c.class).as_str())
            }
            _ => None,
        };
        (known.unwrap_or(u32::MAX), captured)
    }

    pub(crate) fn ecj_lub(&self, ts: &[Type]) -> Type {
        if ts.iter().all(|t| matches!(t, Type::Null)) {
            return Type::Null;
        }
        match self.ecj_lower_upper_bound(ts, &[]) {
            Bound::Found(t) => t,
            Bound::Cycle | Bound::Missing => Type::Error,
        }
    }

    fn ecj_equivalent(&self, t: &Type, s: &Type) -> bool {
        t == s
            || matches!((t, s), (Type::Class(a), Type::Class(b)) if a.class == b.class)
                && self.is_subtype_no_capture(t, s)
    }

    fn ecj_lower_upper_bound(&self, ts: &[Type], stack: &[Vec<Type>]) -> Bound {
        let ts: Vec<Type> = ts
            .iter()
            .filter(|t| !matches!(t, Type::Null))
            .cloned()
            .collect();
        if let [only] = &ts[..] {
            return Bound::Found(only.clone());
        }
        let seen = |known: &Vec<Type>| {
            known.len() >= ts.len()
                && ts
                    .iter()
                    .all(|t| known.iter().any(|k| self.ecj_equivalent(k, t)))
        };
        if stack.iter().any(seen) {
            return Bound::Cycle;
        }
        let mut stack = stack.to_vec();
        stack.push(ts.clone());
        let mut invocations = Vec::new();
        let Some(candidates) = self.ecj_erased_candidates(&ts, &mut invocations) else {
            return Bound::Missing;
        };
        let mut found = Vec::with_capacity(candidates.len());
        for erased in candidates {
            let known = invocations.iter().find(|(e, _)| *e == erased);
            let Some(t) =
                self.ecj_containing_invocation(&erased, known.map(|(_, i)| &i[..]), &stack)
            else {
                return Bound::Missing;
            };
            found.push(t);
        }
        let Some(dimensions) = found.first().map(|t| leaf(t).1) else {
            return Bound::Missing;
        };
        if found.iter().any(|t| leaf(t).1 != dimensions) {
            return Bound::Missing;
        }
        let object = |t: &Type| self.is_object_type(leaf(t).0);
        match &found[..] {
            [only] => return Bound::Found(only.clone()),
            [first, second] if object(second) => return Bound::Found(first.clone()),
            [first, second] if object(first) => return Bound::Found(second.clone()),
            _ => {}
        }
        let leaves = found.iter().map(|t| leaf(t).0.clone());
        let (interfaces, classes): (Vec<Type>, Vec<Type>) =
            leaves.partition(|t| self.is_interface_type(t));
        let Some(class) = classes.into_iter().next() else {
            return Bound::Found(array(self.make_intersection(interfaces), dimensions));
        };
        let mut components = vec![class];
        let explicit = !self.is_object_type(&components[0]);
        components.retain(|_| explicit);
        components.extend(interfaces);
        Bound::Found(array(self.make_intersection(components), dimensions))
    }

    fn ecj_super(&self, t: &Type, s: &Type) -> Option<Type> {
        match s {
            Type::Array(target) => match t {
                Type::Array(found) => match (found.is_primitive(), target.is_primitive()) {
                    (false, false) => self.ecj_super(found, target).map(Type::array),
                    _ => (t == s).then(|| t.clone()),
                },
                Type::Captured(c) => self.ecj_super(c.upper(), s),
                _ => None,
            },
            Type::Class(c) => match t {
                t if t.is_primitive() => None,
                _ => self.as_super(t, c.class),
            },
            _ => self.as_super_var(t, s),
        }
    }

    fn ecj_lub_supertypes(&self, t: &Type) -> Vec<Type> {
        let (found, dimensions) = leaf(t);
        if dimensions > 0 && (found.is_primitive() || self.is_object_type(found)) {
            if dimensions > 1 && !found.is_primitive() {
                return vec![array(found.clone(), dimensions - 1)];
            }
            return vec![
                Type::class(self.syms.serializable),
                Type::class(self.syms.cloneable),
                self.object_type(),
            ];
        }
        if let Type::Captured(c) = found
            && matches!(c.upper(), Type::Array(_))
        {
            return vec![array(c.upper().clone(), dimensions)];
        }
        let mut supertypes = match found {
            Type::Intersection(i) => i.explicit_components().to_vec(),
            _ => self.interfaces(found),
        };
        if !matches!(found, Type::Intersection(_)) {
            supertypes.extend(self.supertype(found).filter(|s| s != found));
        }
        supertypes
            .into_iter()
            .map(|s| array(s, dimensions))
            .collect()
    }

    fn ecj_lub_erasure(&self, t: &Type) -> Type {
        match leaf(t).0 {
            Type::TypeVar(_) | Type::Captured(_) | Type::Infer(_) | Type::Intersection(_) => {
                t.clone()
            }
            _ => self.erasure(t),
        }
    }

    fn ecj_erased_candidates(
        &self,
        ts: &[Type],
        invocations: &mut Vec<(Type, Vec<Type>)>,
    ) -> Option<Vec<Type>> {
        let (first, others) = ts.split_first()?;
        if ts.iter().any(Type::is_primitive) {
            return None;
        }
        let mut visited = vec![first.clone()];
        let mut next = 0;
        while let Some(t) = visited.get(next).cloned() {
            let erased = self.ecj_lub_erasure(&t);
            if erased != t || self.is_raw(leaf(&t).0) {
                match invocations.iter_mut().find(|(e, _)| *e == erased) {
                    Some((_, found)) => *found = vec![t.clone()],
                    None => invocations.push((erased, vec![t.clone()])),
                }
            }
            for s in self.ecj_lub_supertypes(&t) {
                if !visited.contains(&s) {
                    visited.push(s);
                }
            }
            next += 1;
        }
        let mut erased: Vec<Type> = Vec::with_capacity(visited.len());
        for t in &visited {
            let t = self.ecj_lub_erasure(t);
            if !erased.contains(&t) && !matches!(t, Type::Intersection(_)) {
                erased.push(t);
            }
        }
        for other in others {
            erased.retain(|e| {
                let found = match e == other {
                    true => Some(e.clone()),
                    false => self.ecj_super(other, e),
                };
                let Some(found) = found else {
                    return false;
                };
                note(invocations, e, found);
                true
            });
        }
        let mut kept = vec![true; erased.len()];
        for i in 0..erased.len() {
            for j in 0..erased.len() {
                if i == j || !kept[i] || !kept[j] {
                    continue;
                }
                let ((a, x), (b, y)) = (leaf(&erased[i]), leaf(&erased[j]));
                let root = x == y && self.is_object_type(b) && self.is_interface_type(a);
                if !root && self.ecj_super(&erased[i], &erased[j]).is_some() {
                    kept[j] = false;
                }
            }
        }
        let mut kept = kept.into_iter();
        erased.retain(|_| kept.next() == Some(true));
        (!erased.is_empty()).then_some(erased)
    }

    fn ecj_containing_invocation(
        &self,
        erased: &Type,
        invocations: Option<&[Type]>,
        stack: &[Vec<Type>],
    ) -> Option<Type> {
        let (first, others) = match invocations {
            None | Some([]) => return Some(erased.clone()),
            Some([only]) => return Some(only.clone()),
            Some([first, others @ ..]) => (first, others),
        };
        let (Type::Class(class), dimensions) = leaf(erased) else {
            return Some(erased.clone());
        };
        if self.own_type_params(class.class).is_empty() {
            return Some(erased.clone());
        }
        let raw = |t: &&Type| matches!(leaf(t).0, Type::Class(c) if c.args.is_empty());
        if let Some(raw) = invocations.into_iter().flatten().find(raw) {
            return Some(raw.clone());
        }
        let Type::Class(best) = leaf(first).0 else {
            return Some(erased.clone());
        };
        let mut arguments = best.args.to_vec();
        for other in others {
            let Type::Class(other) = leaf(other).0 else {
                continue;
            };
            for (u, v) in arguments.iter_mut().zip(&other.args) {
                *u = self.ecj_containing_argument(u, v, stack)?;
            }
        }
        let least = Type::Class(Arc::new(ClassType {
            class: class.class,
            args: arguments.into_boxed_slice(),
            outer: best.outer.clone(),
            union: false,
        }));
        Some(array(least, dimensions))
    }

    fn ecj_containing_argument(&self, u: &Type, v: &Type, stack: &[Vec<Type>]) -> Option<Type> {
        if u == v {
            return Some(u.clone());
        }
        let upper = |t: &Type| match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Extends(b) => Some(b.clone()),
                _ => None,
            },
            t => Some(t.clone()),
        };
        let lower = |t: &Type| match t {
            Type::Wildcard(w) => match &**w {
                Wildcard::Super(b) => Some(b.clone()),
                _ => None,
            },
            t => Some(t.clone()),
        };
        if let (Some(a), Some(b)) = (upper(u), upper(v)) {
            return match self.ecj_lower_upper_bound(&[a, b], stack) {
                Bound::Found(t) => Some(wildcard(Wildcard::Extends(t))),
                Bound::Cycle => Some(wildcard(Wildcard::Unbounded)),
                Bound::Missing => None,
            };
        }
        if let (Some(a), Some(b)) = (lower(u), lower(v)) {
            let bound = match self.glb(&a, &b) {
                Type::Error => return None,
                Type::Intersection(i) => i.explicit_components().first()?.clone(),
                t => t,
            };
            return Some(wildcard(Wildcard::Super(bound)));
        }
        if let (Some(a), Some(b)) = (upper(u), lower(v)) {
            return Some(match a == b {
                true => a,
                false => wildcard(Wildcard::Unbounded),
            });
        }
        Some(wildcard(Wildcard::Extends(self.object_type())))
    }
}
