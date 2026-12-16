use merapi_diag::Diagnostic;
use merapi_model::{ClassId, TypeVarId};
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use rustc_hash::FxHashSet;

use super::nulls::{self, MASK, Mode, NKind, NType, Nulls, Severity};
use crate::ecj_messages as em;
use crate::enter::{Lookup, Sources};
use crate::ir::ClassUnit;

struct Bounds<'a, 'b> {
    n: &'b Nulls<'a>,
    sources: &'a Sources,
    units: &'b [ClassUnit],
    file: FileId,
    file_index: usize,
    seen: FxHashSet<(TextSize, TypeVarId)>,
    out: Vec<Diagnostic>,
}

fn is_type(kind: merapi_syntax::SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS_TYPE | WILDCARD_TYPE | ARRAY_TYPE | PRIMITIVE_TYPE
    )
}

pub(super) fn type_children(node: &SyntaxNode) -> Vec<SyntaxNode> {
    node.children().filter(|c| is_type(c.kind())).collect()
}

pub(super) fn check_file(
    n: &Nulls<'_>,
    sources: &Sources,
    units: &[ClassUnit],
    file: FileId,
    root: &SyntaxNode,
) -> Vec<Diagnostic> {
    let refs: Vec<(TextSize, TextSize, merapi_model::Type)> =
        match sources.ecj_type_refs.lock().get(&file) {
            Some(m) => m.iter().map(|(s, (e, t))| (*s, *e, t.clone())).collect(),
            None => return Vec::new(),
        };
    let Some(file_index) = units
        .iter()
        .find_map(|u| sources.class_index(u.class))
        .map(|i| sources.classes()[i].file)
    else {
        return Vec::new();
    };
    let mut b = Bounds {
        n,
        sources,
        units,
        file,
        file_index,
        seen: FxHashSet::default(),
        out: Vec::new(),
    };
    let owned: Vec<TextRange> = units
        .iter()
        .filter(|u| u.file == file)
        .filter_map(|u| sources.class_index(u.class))
        .filter_map(|i| sources.class_node(i))
        .map(|n| n.text_range())
        .collect();
    let owns = |r: TextRange| owned.iter().any(|o| o.contains_range(r));
    let mut refs = refs;
    refs.sort_by_key(|r| r.0);
    for (start, end, ty) in refs {
        let range = TextRange::new(start, end);
        if !root.text_range().contains_range(range) || !owns(range) {
            continue;
        }
        let mut node = match root.covering_element(range) {
            rowan::NodeOrToken::Node(n) => n,
            rowan::NodeOrToken::Token(t) => match t.parent() {
                Some(p) => p,
                None => continue,
            },
        };
        let mut found = None;
        loop {
            if node.text_range() == range && is_type(node.kind()) {
                found = Some(node.clone());
            }
            match node.parent() {
                Some(p) if p.text_range() == range => node = p,
                _ => break,
            }
        }
        let Some(node) = found else {
            continue;
        };
        if !has_type_arguments(&node) {
            continue;
        }
        let mut nt = n.from_type(&ty);
        b.annotate(&mut nt, &node);
        let bits = b.site_default(&node);
        n.apply_nested_defaults(&mut nt, bits);
        b.check(&node, &nt);
    }
    let calls: Vec<_> = match sources.ecj_call_targs.lock().get(&file) {
        Some(m) => m.iter().map(|(s, v)| (*s, v.clone())).collect(),
        None => Vec::new(),
    };
    for (start, (class, name, desc, types)) in calls {
        if !root.text_range().contains(start) || !owns(TextRange::empty(start)) {
            continue;
        }
        let Some(list) = root
            .token_at_offset(start)
            .right_biased()
            .and_then(|t| t.parent())
            .filter(|p| p.kind() == TYPE_ARGUMENTS && p.text_range().start() == start)
        else {
            continue;
        };
        b.check_call(&list, class, name, desc, &types);
    }
    b.out
}

pub(super) fn annotation_tags(
    n: &Nulls<'_>,
    sources: &Sources,
    file_index: usize,
    node: &SyntaxNode,
) -> Vec<(u8, ClassId)> {
    node.children()
        .filter(|c| c.kind() == ANNOTATION)
        .filter_map(|a| annotation_tag(n, sources, file_index, &a))
        .collect()
}

pub(super) fn annotation_tag(
    n: &Nulls<'_>,
    sources: &Sources,
    file_index: usize,
    a: &SyntaxNode,
) -> Option<(u8, ClassId)> {
    let class = annotation_class(n, sources, file_index, a)?;
    let tag = n.anno_tag(class) & MASK;
    (tag != 0).then_some((tag, class))
}

pub(super) fn annotation_class(
    n: &Nulls<'_>,
    sources: &Sources,
    file_index: usize,
    a: &SyntaxNode,
) -> Option<ClassId> {
    let name = a.children().find(|c| c.kind() == NAME)?;
    let segments: Vec<String> = name
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == IDENT)
        .map(|t| t.text().to_string())
        .collect();
    let index = a
        .ancestors()
        .find_map(|x| sources.class_at(file_index, &x))?;
    let scope = sources.type_scope(n.model, index);
    if segments.len() == 1 {
        match scope.lookup_type_in_scope(&segments[0], a) {
            Lookup::Found(c) => Some(c),
            _ => None,
        }
    } else {
        scope.resolve_dotted(&segments, a)
    }
}

pub(super) fn type_location(node: &SyntaxNode) -> TextRange {
    if node.kind() == CLASS_TYPE && node.children().any(|c| c.kind() == TYPE_ARGUMENTS) {
        let end = node
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == IDENT)
            .last()
            .map_or(node.text_range().end(), |t| t.text_range().end());
        return TextRange::new(node.text_range().start(), end);
    }
    node.text_range()
}

pub(super) fn annotate(
    n: &Nulls<'_>,
    sources: &Sources,
    file_index: usize,
    nt: &mut NType,
    node: &SyntaxNode,
) {
    match node.kind() {
        CLASS_TYPE => {
            let tags = annotation_tags(n, sources, file_index, node);
            let path = match &nt.kind {
                NKind::Class { class, .. } => vec![(1u8, 0u8); n.inner_depth(*class)],
                _ => Vec::new(),
            };
            for (tag, c) in tags {
                n.place(nt, &path, tag, Some(c));
            }
            if let NKind::Class { args, outer, .. } = &mut nt.kind {
                if let Some(ta) = node.children().find(|c| c.kind() == TYPE_ARGUMENTS) {
                    for (an, a) in type_children(&ta).iter().zip(args.iter_mut()) {
                        annotate(n, sources, file_index, a, an);
                    }
                }
                if let (Some(o), Some(q)) =
                    (outer, node.children().find(|c| c.kind() == CLASS_TYPE))
                {
                    annotate(n, sources, file_index, o, &q);
                }
            }
        }
        WILDCARD_TYPE => {
            for (tag, c) in annotation_tags(n, sources, file_index, node) {
                n.place(nt, &[], tag, Some(c));
            }
            if let NKind::Wildcard(_, Some(b)) = &mut nt.kind
                && let Some(bn) = type_children(node).first()
            {
                annotate(n, sources, file_index, b, bn);
            }
        }
        ARRAY_TYPE => {
            let mut chain = vec![node.clone()];
            while let Some(e) = type_children(chain.last().unwrap()).first().cloned() {
                if e.kind() != ARRAY_TYPE {
                    break;
                }
                chain.push(e);
            }
            let count = chain.len();
            for (k, an) in chain.iter().enumerate() {
                let tags = annotation_tags(n, sources, file_index, an);
                if tags.is_empty() {
                    continue;
                }
                let cur = descend(nt, count - 1 - k);
                for (tag, c) in tags {
                    n.place(cur, &[], tag, Some(c));
                }
            }
            if nt.dims() < count {
                return;
            }
            let cur = descend(nt, count);
            if let Some(leaf) = type_children(chain.last().unwrap()).first() {
                annotate(n, sources, file_index, cur, leaf);
            }
        }
        PRIMITIVE_TYPE => {
            for (tag, c) in annotation_tags(n, sources, file_index, node) {
                n.place(nt, &[], tag, Some(c));
            }
        }
        _ => {}
    }
}

fn descend(nt: &mut NType, levels: usize) -> &mut NType {
    if levels == 0 || !matches!(nt.kind, NKind::Array(_)) {
        return nt;
    }
    match &mut nt.kind {
        NKind::Array(c) => descend(c, levels - 1),
        _ => unreachable!(),
    }
}

fn has_type_arguments(node: &SyntaxNode) -> bool {
    node.descendants().any(|d| d.kind() == TYPE_ARGUMENTS)
}

impl Bounds<'_, '_> {
    fn scope_class(&self, node: &SyntaxNode) -> Option<usize> {
        node.ancestors()
            .find_map(|a| self.sources.class_at(self.file_index, &a))
    }

    fn annotate(&self, nt: &mut NType, node: &SyntaxNode) {
        annotate(self.n, self.sources, self.file_index, nt, node);
    }

    fn site_default(&self, node: &SyntaxNode) -> u32 {
        for a in node.ancestors() {
            match a.kind() {
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                    let Some(pos) = a
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .find(|t| t.kind() == IDENT)
                        .map(|t| t.text_range().start())
                    else {
                        continue;
                    };
                    for u in self.units {
                        if let Some(m) = u.methods.iter().find(|m| m.pos == pos) {
                            return self.n.method_default(u.class, m.name, m.descriptor);
                        }
                    }
                }
                FIELD_DECL => {
                    let name = a
                        .children()
                        .find(|c| c.kind() == VARIABLE_DECLARATOR)
                        .and_then(|d| {
                            d.children_with_tokens()
                                .filter_map(|e| e.into_token())
                                .find(|t| t.kind() == IDENT)
                        });
                    if let (Some(name), Some(index)) = (name, self.scope_class(&a)) {
                        let class = self.sources.classes()[index].id;
                        let sym = merapi_span::Symbol::intern(name.text());
                        return self
                            .n
                            .field_default(class, sym)
                            .unwrap_or_else(|| self.n.class_default(class));
                    }
                }
                _ => {
                    if let Some(index) = self.sources.class_at(self.file_index, &a) {
                        return self.n.class_default(self.sources.classes()[index].id);
                    }
                }
            }
        }
        0
    }

    fn check(&mut self, node: &SyntaxNode, nt: &NType) {
        match (node.kind(), &nt.kind) {
            (CLASS_TYPE, NKind::Class { class, args, outer }) => {
                if let Some(ta) = node.children().find(|c| c.kind() == TYPE_ARGUMENTS) {
                    let arg_nodes = type_children(&ta);
                    let params = self.n.class_params(*class);
                    if arg_nodes.len() == args.len() && params.len() == args.len() {
                        let mut map = Vec::new();
                        self.outer_map(outer.as_deref(), &mut map);
                        map.extend(params.iter().copied().zip(args.iter().cloned()));
                        for i in 0..args.len() {
                            if self.bound_problem(params[i], &args[i], &map) {
                                self.report(&arg_nodes[i], params[i], &args[i]);
                            }
                        }
                        for (an, a) in arg_nodes.iter().zip(args.iter()) {
                            self.check(an, a);
                        }
                    }
                }
                if let (Some(o), Some(q)) =
                    (outer, node.children().find(|c| c.kind() == CLASS_TYPE))
                {
                    self.check(&q, o);
                }
            }
            (WILDCARD_TYPE, NKind::Wildcard(_, Some(b))) => {
                if let Some(bn) = type_children(node).first() {
                    self.check(bn, b);
                }
            }
            (ARRAY_TYPE, NKind::Array(_)) => {
                let mut leaf = node.clone();
                let mut cur = nt;
                while leaf.kind() == ARRAY_TYPE {
                    let Some(e) = type_children(&leaf).first().cloned() else {
                        return;
                    };
                    leaf = e;
                    match &cur.kind {
                        NKind::Array(c) => cur = c,
                        _ => return,
                    }
                }
                self.check(&leaf, cur);
            }
            _ => {}
        }
    }

    fn check_call(
        &mut self,
        list: &SyntaxNode,
        class: ClassId,
        name: merapi_span::Symbol,
        desc: merapi_span::Symbol,
        types: &[merapi_model::Type],
    ) {
        let Ok(info) = self.n.model.complete(class) else {
            return;
        };
        let Some(m) = info
            .methods
            .iter()
            .find(|m| m.name == name && m.descriptor == desc)
        else {
            return;
        };
        let params = m.type_params.to_vec();
        let nodes = type_children(list);
        if nodes.len() != types.len() || params.len() != types.len() {
            return;
        }
        let bits = self.site_default(list);
        let args: Vec<NType> = nodes
            .iter()
            .zip(types)
            .map(|(node, t)| {
                let mut nt = self.n.from_type(t);
                self.annotate(&mut nt, node);
                self.n
                    .apply_defaults(&mut nt, bits, nulls::LOC_TYPE_ARGUMENT);
                nt
            })
            .collect();
        let map: Vec<(TypeVarId, NType)> =
            params.iter().copied().zip(args.iter().cloned()).collect();
        for i in 0..args.len() {
            if self.var_has_null_annotations(params[i])
                && self
                    .bound_severity(params[i], &args[i], &map)
                    .is_any_mismatch()
            {
                self.report(&nodes[i], params[i], &args[i]);
            }
            self.check(&nodes[i], &args[i]);
        }
    }

    fn var_has_null_annotations(&self, v: TypeVarId) -> bool {
        if self.n.var_tag(v) & MASK != 0 {
            return true;
        }
        let (class_bound, interfaces) = self.n.var_bounds(v);
        class_bound
            .iter()
            .chain(interfaces.iter())
            .any(Self::explicit_annotations)
    }

    fn outer_map(&self, outer: Option<&NType>, map: &mut Vec<(TypeVarId, NType)>) {
        let Some(o) = outer else {
            return;
        };
        if let NKind::Class { class, args, outer } = &o.kind {
            self.outer_map(outer.as_deref(), map);
            let params = self.n.class_params(*class);
            if params.len() == args.len() {
                map.extend(params.into_iter().zip(args.iter().cloned()));
            }
        }
    }

    fn explicit_annotations(t: &NType) -> bool {
        if t.tag & MASK != 0 && t.tag & nulls::IMPLICIT == 0 {
            return true;
        }
        match &t.kind {
            NKind::Class { args, outer, .. } => {
                args.iter().any(Self::explicit_annotations)
                    || outer.as_deref().is_some_and(Self::explicit_annotations)
            }
            NKind::Array(c) => Self::explicit_annotations(c),
            NKind::Wildcard(_, Some(b)) => Self::explicit_annotations(b),
            _ => false,
        }
    }

    fn bound_problem(&self, v: TypeVarId, arg: &NType, map: &[(TypeVarId, NType)]) -> bool {
        let NKind::Wildcard(kind, bound) = &arg.kind else {
            return self.plain_bound_problem(v, arg, map);
        };
        let annotated = Self::explicit_annotations(arg);
        match (kind, bound) {
            (1, Some(b)) => {
                let (_, interfaces) = self.n.var_bounds(v);
                annotated
                    && (!self.n.is_interface(b) || !interfaces.is_empty())
                    && self.null_bound_check(v, arg, map)
            }
            (2, Some(b)) => {
                let object_bound = match &b.kind {
                    NKind::Var(w) => self.n.var_bounds(*w).0.is_none_or(|c| self.n.is_object(&c)),
                    _ => false,
                };
                if object_bound {
                    return self.null_bound_check(v, arg, map);
                }
                let mut bound = (**b).clone();
                if arg.tag & MASK != 0 && arg.tag & nulls::IMPLICIT == 0 {
                    bound.tag = arg.tag & MASK;
                    bound.anno = arg.anno;
                }
                self.plain_bound_problem(v, &bound, map)
            }
            _ => annotated && self.null_bound_check(v, arg, map),
        }
    }

    fn plain_bound_problem(&self, v: TypeVarId, arg: &NType, map: &[(TypeVarId, NType)]) -> bool {
        plain_bound_problem(self.n, v, arg, map)
    }

    fn null_bound_check(&self, v: TypeVarId, arg: &NType, map: &[(TypeVarId, NType)]) -> bool {
        null_bound_check(self.n, v, arg, map)
    }

    fn bound_severity(&self, v: TypeVarId, arg: &NType, map: &[(TypeVarId, NType)]) -> Severity {
        bound_severity(self.n, v, arg, map)
    }

    fn report(&mut self, node: &SyntaxNode, v: TypeVarId, arg: &NType) {
        let range = type_location(node);
        if !self.seen.insert((range.start(), v)) {
            return;
        }
        let var = self.n.render(
            &NType {
                tag: self.n.var_tag(v),
                anno: None,
                kind: NKind::Var(v),
            },
            true,
        );
        let shown = self.n.render(arg, true);
        let mut d =
            Diagnostic::warning(em::NULLITY_MISMATCH_TYPE_ARGUMENT).at(Span::new(self.file, range));
        d.args = vec![var, shown];
        self.out.push(d);
    }
}

pub(super) fn plain_bound_problem(
    n: &Nulls<'_>,
    v: TypeVarId,
    arg: &NType,
    map: &[(TypeVarId, NType)],
) -> bool {
    let (class_bound, interfaces) = n.var_bounds(v);
    let mut problem = false;
    if class_bound.as_ref().is_some_and(|c| !n.is_object(c)) {
        problem |= null_bound_check(n, v, arg, map);
    }
    if !interfaces.is_empty() {
        problem |= null_bound_check(n, v, arg, map);
    }
    if !problem {
        let bits = n.var_tag(v) & MASK;
        if bits != 0 && bits != MASK && bits != arg.tag & MASK {
            problem = true;
        }
    }
    problem
}

fn null_bound_check(n: &Nulls<'_>, v: TypeVarId, arg: &NType, map: &[(TypeVarId, NType)]) -> bool {
    let severity = bound_severity(n, v, arg, map);
    severity.is_any_mismatch() && severity != Severity::UncheckedToUnannotated
}

fn bound_severity(
    n: &Nulls<'_>,
    v: TypeVarId,
    arg: &NType,
    map: &[(TypeVarId, NType)],
) -> Severity {
    let required = NType {
        tag: n.var_tag(v),
        anno: None,
        kind: NKind::Var(v),
    };
    if let NKind::Var(w) = &arg.kind
        && *w == v
        && arg.tag & MASK == required.tag & MASK
    {
        return Severity::Ok;
    }
    let mut severity = Severity::Ok;
    let (class_bound, interfaces) = n.var_bounds(v);
    for b in class_bound.iter().chain(interfaces.iter()) {
        let req = n.subst(b, map);
        let prov = match &req.kind {
            NKind::Class { class, .. } => match n.as_super(arg, *class) {
                Some(mut sup) => {
                    sup.tag = arg.tag;
                    sup.anno = arg.anno;
                    sup
                }
                None => match &arg.kind {
                    NKind::Var(w) => {
                        let (c, rest) = n.var_bounds(*w);
                        c.into_iter()
                            .chain(rest)
                            .find_map(|wb| n.as_super(&wb, *class))
                            .map(|mut sup| {
                                sup.tag = arg.tag;
                                sup.anno = arg.anno;
                                sup
                            })
                            .unwrap_or_else(|| arg.clone())
                    }
                    _ => arg.clone(),
                },
            },
            _ => arg.clone(),
        };
        let m = nulls::analyse(&req, &prov, -1, Mode::BoundSuperCheck, true, Some(n), &[]);
        severity = severity.max(m.severity);
        if severity == Severity::Mismatch {
            return severity;
        }
    }
    let m = nulls::analyse(&required, arg, -1, Mode::BoundCheck, true, Some(n), &[]);
    severity.max(m.severity)
}
