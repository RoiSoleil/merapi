use merapi_model::{ClassId, Flags, PrimitiveType, Type};
use merapi_span::{Span, Symbol, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use crate::attr::{Attr, LocalInfo, is_var, pref, start};
use crate::enter::node_span;
use crate::generics::{Conversion, TypeOps};
use crate::ir::*;
use crate::messages;

#[derive(Clone, Debug, Default)]
pub(crate) struct Bindings {
    pub when_true: Vec<LocalId>,
    pub when_false: Vec<LocalId>,
    pub null_pattern: bool,
}

impl Bindings {
    pub fn is_empty(&self) -> bool {
        self.when_true.is_empty() && self.when_false.is_empty() && !self.null_pattern
    }

    pub fn negate(self) -> Bindings {
        Bindings {
            when_true: self.when_false,
            when_false: self.when_true,
            null_pattern: false,
        }
    }
}

pub(crate) fn pattern_flips(root: &SyntaxNode) -> rustc_hash::FxHashSet<TextSize> {
    struct Scan {
        frames: Vec<Vec<TextSize>>,
        flipped: rustc_hash::FxHashSet<TextSize>,
        suppressed: usize,
    }
    impl Scan {
        fn flush(&mut self) {
            for frame in &mut self.frames {
                frame.clear();
            }
        }
        fn close_frame(&mut self) {
            let pending = self.frames.pop().unwrap_or_default();
            self.flipped.extend(pending);
        }
        fn walk_children(&mut self, node: &SyntaxNode) {
            for child in node.children() {
                self.walk(&child);
            }
        }
        fn walk(&mut self, node: &SyntaxNode) {
            match node.kind() {
                CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL => {
                    self.flush();
                    self.frames.push(Vec::new());
                    self.walk_children(node);
                    self.close_frame();
                }
                CLASS_BODY
                    if matches!(
                        node.parent().map(|p| p.kind()),
                        Some(NEW_EXPR | ENUM_CONSTANT)
                    ) =>
                {
                    self.flush();
                    self.frames.push(Vec::new());
                    self.walk_children(node);
                    self.close_frame();
                }
                INITIALIZER | ENUM_CONSTANT => {
                    self.flush();
                    self.suppressed += 1;
                    self.walk_children(node);
                    self.suppressed -= 1;
                }
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                    if node.children().any(|c| c.kind() == BLOCK) {
                        self.flush();
                    }
                    self.walk_children(node);
                }
                LOCAL_VAR_DECL | CATCH_PARAMETER | RESOURCE => {
                    self.flush();
                    self.walk_children(node);
                }
                VARIABLE_DECLARATOR => {
                    if node.parent().is_some_and(|p| p.kind() == FIELD_DECL)
                        && ast::VariableDeclarator::cast(node.clone())
                            .is_some_and(|d| d.initializer().is_some())
                    {
                        self.flush();
                    }
                    self.walk_children(node);
                }
                TYPE_PATTERN => {
                    self.flush();
                    if self.suppressed == 0
                        && let Some(name) =
                            ast::TypePattern::cast(node.clone()).and_then(|t| t.name())
                        && name.text() != "_"
                        && let Some(frame) = self.frames.last_mut()
                    {
                        frame.push(name.text_range().start());
                    }
                }
                FOREACH_STMT => {
                    let mut deferred = None;
                    for child in node.children() {
                        if child.kind() == LOCAL_VAR_DECL {
                            deferred = Some(child);
                        } else {
                            self.walk(&child);
                        }
                    }
                    if let Some(child) = deferred {
                        self.walk(&child);
                    }
                }
                _ => self.walk_children(node),
            }
        }
    }
    let mut scan = Scan {
        frames: Vec::new(),
        flipped: rustc_hash::FxHashSet::default(),
        suppressed: 0,
    };
    scan.walk(root);
    scan.flipped
}

impl<'a, 'c> Attr<'a, 'c> {
    pub(crate) fn take_bindings(&mut self) -> Bindings {
        std::mem::take(&mut self.bindings)
    }

    fn binding_name(&self, id: LocalId) -> Symbol {
        self.locals[id.index()].name
    }

    fn clash(&mut self, at: Span, id: LocalId) {
        if !self.clashes.contains(&id) {
            self.error(messages::MATCH_BINDING_EXISTS, at, &[]);
            self.clashes.push(id);
        }
    }

    fn intersection(&mut self, at: Span, a: &[LocalId], b: &[LocalId]) -> Vec<LocalId> {
        let mut out = Vec::new();
        for &v1 in a {
            for &v2 in b {
                if self.binding_name(v1) == self.binding_name(v2)
                    && !self.clashes.contains(&v1)
                    && !self.clashes.contains(&v2)
                {
                    self.error(messages::MATCH_BINDING_EXISTS, at, &[]);
                    self.clashes.push(v2);
                    out.push(v2);
                }
            }
        }
        out
    }

    fn union(&mut self, at: Span, lists: &[&[LocalId]]) -> Vec<LocalId> {
        let mut out: Vec<LocalId> = Vec::new();
        for list in lists {
            for &v in *list {
                for &o in out.clone().iter() {
                    if self.binding_name(o) == self.binding_name(v)
                        && !self.clashes.contains(&o)
                        && !self.clashes.contains(&v)
                    {
                        self.clash(at, v);
                    }
                }
                out.push(v);
            }
        }
        out
    }

    pub(crate) fn and_bindings(&mut self, at: Span, l: &Bindings, r: &Bindings) -> Bindings {
        if l.is_empty() && r.is_empty() {
            return Bindings::default();
        }
        let when_true = self.union(at, &[&l.when_true, &r.when_true]);
        let when_false = self.intersection(at, &l.when_false, &r.when_false);
        Bindings {
            when_true,
            when_false,
            null_pattern: false,
        }
    }

    pub(crate) fn or_bindings(&mut self, at: Span, l: &Bindings, r: &Bindings) -> Bindings {
        if l.is_empty() && r.is_empty() {
            return Bindings::default();
        }
        let when_true = self.intersection(at, &l.when_true, &r.when_true);
        let when_false = self.union(at, &[&l.when_false, &r.when_false]);
        Bindings {
            when_true,
            when_false,
            null_pattern: false,
        }
    }

    pub(crate) fn conditional_bindings(
        &mut self,
        at: Span,
        c: &Bindings,
        t: &Bindings,
        f: &Bindings,
    ) -> Bindings {
        if c.is_empty() && t.is_empty() && f.is_empty() {
            return Bindings::default();
        }
        let xtzt = self.intersection(at, &c.when_true, &f.when_true);
        let xfyt = self.intersection(at, &c.when_false, &t.when_true);
        let ytzt = self.intersection(at, &t.when_true, &f.when_true);
        let xtzf = self.intersection(at, &c.when_true, &f.when_false);
        let xfyf = self.intersection(at, &c.when_false, &t.when_false);
        let yfzf = self.intersection(at, &t.when_false, &f.when_false);
        let when_true = self.union(at, &[&ytzt, &xtzt, &xfyt]);
        let when_false = self.union(at, &[&yfzf, &xtzf, &xfyf]);
        Bindings {
            when_true,
            when_false,
            null_pattern: false,
        }
    }

    pub(crate) fn case_bindings(
        &mut self,
        at: Span,
        prev: Option<Bindings>,
        current: Bindings,
    ) -> Bindings {
        let Some(prev) = prev else {
            return current;
        };
        if prev.null_pattern {
            return current;
        }
        if current.null_pattern {
            return prev;
        }
        let when_true = self.intersection(at, &prev.when_true, &current.when_true);
        let when_false = self.intersection(at, &prev.when_false, &current.when_false);
        Bindings {
            when_true,
            when_false,
            null_pattern: false,
        }
    }

    pub(crate) fn in_bindings<R>(&mut self, ids: &[LocalId], f: impl FnOnce(&mut Self) -> R) -> R {
        self.scopes.push(ids.to_vec());
        let r = f(self);
        self.scopes.pop();
        r
    }

    pub(crate) fn preserve_bindings(&mut self, ids: &[LocalId]) {
        if ids.is_empty() {
            return;
        }
        for &id in ids {
            self.preserved.push((id, self.scopes.len()));
            self.locals[id.index()].kind = VarKind::PreservedBinding;
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.extend_from_slice(ids);
        }
    }

    fn declare_binding(
        &mut self,
        name: Symbol,
        ty: Type,
        pos: TextSize,
        at: Span,
        is_final: bool,
    ) -> LocalId {
        self.check_local_hiding(name, VarKind::Binding, pos);
        let id = LocalId(self.locals.len() as u32);
        if self.cx.sources.options.ecj.active {
            if let Some(existing) = self.lookup_local(name) {
                let (kind, owner) = self.owner_desc.clone();
                let outside_lambda = self
                    .lambda_start
                    .is_some_and(|first| existing.index() < first);
                let key = if outside_lambda {
                    messages::LAMBDA_REDECLARES_LOCAL
                } else {
                    messages::ALREADY_DEFINED_LOCAL
                };
                self.error(key, at, &[name.to_string(), kind.to_string(), owner]);
            }
        }
        let found = self
            .scopes
            .iter()
            .enumerate()
            .rev()
            .find_map(|(depth, scope)| {
                scope
                    .iter()
                    .rev()
                    .find(|id| self.locals[id.index()].name == name)
                    .map(|&id| (id, depth))
            });
        if let Some((existing, depth)) = found.filter(|_| !self.cx.sources.options.ecj.active) {
            if self.locals[existing.index()].kind == VarKind::Binding
                && self.record_scope.is_none_or(|r| depth >= r)
                && !self.clashes.contains(&existing)
            {
                if !matches!(ty, Type::Error) {
                    self.error(messages::MATCH_BINDING_EXISTS, at, &[]);
                    self.clashes.push(id);
                }
            } else if !self.clashes.contains(&existing) {
                let (kind, owner) = self.owner_desc.clone();
                let outside_lambda = self
                    .lambda_start
                    .is_some_and(|first| existing.index() < first);
                let key = if outside_lambda {
                    messages::LAMBDA_REDECLARES_LOCAL
                } else {
                    messages::ALREADY_DEFINED_LOCAL
                };
                self.error(key, at, &[name.to_string(), kind.to_string(), owner]);
            }
        }
        self.locals.push(LocalVar {
            name,
            ty,
            pos,
            synthetic: false,
            is_final,
            kind: VarKind::Binding,
            annos: Vec::new(),
        });
        self.info.push(LocalInfo {
            is_final,
            constant: None,
            has_init: true,
            kind: VarKind::Binding,
        });
        id
    }

    pub(crate) fn instanceof_pattern(
        &mut self,
        i: &ast::InstanceofExpr,
        pat: &ast::Pattern,
    ) -> Expr {
        let node = i.syntax();
        let pos = pref(node);
        let bool_ty = Type::Primitive(PrimitiveType::Boolean);
        let Some(e) = i.expr() else {
            return Expr::error(pos);
        };
        let v = self.value(&e);
        let expr_ty = v.ty.clone();
        let removed = self.primitive_patterns_removed();
        if expr_ty.is_primitive() && !removed {
            self.check_preview_primitive(e.syntax());
        } else if !v.is_error() && !expr_ty.is_reference() {
            let at = self.span_of(e.syntax());
            let shown = self.display(&expr_ty);
            self.error(messages::TYPE_FOUND_REQ_REFERENCE, at, &[shown]);
            let pattern = self.pattern(pat, &Type::Error);
            if removed && pattern.ty.is_primitive() {
                self.class_or_array_required(pat.syntax(), &pattern.ty);
            }
            self.bindings = Bindings::default();
            if removed && expr_ty.is_primitive() {
                self.bindings.when_true = std::mem::take(&mut self.pattern_bindings);
            }
            return Expr::new(ExprKind::Error, bool_ty, pos);
        }
        let pattern = self.pattern(pat, &expr_ty);
        let bindings = std::mem::take(&mut self.pattern_bindings);
        let rejected = pattern.ty.is_primitive() && removed;
        if rejected {
            self.class_or_array_required(pat.syntax(), &pattern.ty);
        }
        let mut target = pattern.ty.clone();
        let is_record = matches!(pattern.kind, PatternKind::Record { .. });
        let mut failed = rejected || v.is_error() || matches!(target, Type::Error);
        if !failed && !is_record && self.types().is_subtype(&expr_ty, &target) {
            self.instanceof_feature(
                node,
                crate::features::Feature::UnconditionalPatternsInInstanceof,
            );
        }
        if !failed
            && !target.is_primitive()
            && !self.types().is_reifiable(&target)
            && self.reifiable_instanceof(node, self.span_of(e.syntax()), &expr_ty, &target)
                == Some(false)
        {
            target = Type::Error;
            failed = true;
        }
        if !failed && !target.is_primitive() && !self.types().is_reifiable(&target) {
            let at = self.span_of(e.syntax());
            if !self.castable_pattern(at, &expr_ty, &target) {
                target = Type::Error;
                failed = true;
            }
        }
        if !failed && !self.types().is_castable(&expr_ty, &target) {
            let at = self.span_of(e.syntax());
            let args = [self.display(&expr_ty), self.display(&target)];
            self.error(messages::INCOMPATIBLE_TYPES, at, &args);
            failed = true;
        }
        self.bindings = Bindings {
            when_true: bindings,
            when_false: Vec::new(),
            null_pattern: false,
        };
        if failed {
            return Expr::new(ExprKind::Error, bool_ty, pos);
        }
        Expr::new(
            ExprKind::PatternTest {
                expr: Box::new(v),
                pattern: Box::new(pattern),
            },
            bool_ty,
            pos,
        )
    }

    pub(crate) fn castable_pattern(&mut self, at: Span, expr_ty: &Type, patt_ty: &Type) -> bool {
        if matches!(expr_ty, Type::Error) || matches!(patt_ty, Type::Error) {
            return false;
        }
        let conv = self.types().is_castable_conv(expr_ty, patt_ty);
        let shown = |a: &Self| {
            if a.cx.sources.options.ecj.active || !matches!(expr_ty, Type::Class(_)) {
                expr_ty.clone()
            } else {
                a.mref_capture(at.range.start(), crate::mref::CAPTURE_ARG, expr_ty)
            }
        };
        if conv == Conversion::No {
            let args = [self.display(&shown(self)), self.display(patt_ty)];
            self.error(messages::INCOMPATIBLE_TYPES, at, &args);
            return false;
        }
        if expr_ty.is_primitive() || patt_ty.is_primitive() {
            if self.primitive_patterns_removed()
                && !(expr_ty.is_primitive() && patt_ty.is_primitive() && expr_ty == patt_ty)
            {
                let args = [self.display(expr_ty), self.display(patt_ty)];
                self.error(messages::PATTERN_NOT_APPLICABLE, at, &args);
                return false;
            }
            if !self.types().primitive_pattern_castable(expr_ty, patt_ty) {
                let args = [self.display(&shown(self)), self.display(patt_ty)];
                self.error(messages::INCOMPATIBLE_TYPES, at, &args);
                return false;
            }
            return true;
        }
        if conv == Conversion::Unchecked {
            let args = [self.display(&shown(self)), self.display(patt_ty)];
            self.error(messages::INSTANCEOF_REIFIABLE_NOT_SAFE, at, &args);
            return false;
        }
        true
    }

    pub(crate) fn instanceof_feature(
        &mut self,
        node: &SyntaxNode,
        feature: crate::features::Feature,
    ) -> bool {
        let level = self.cx.sources.options.source;
        if feature.allowed_in(level) {
            return false;
        }
        let pos = node
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| t.kind() == merapi_syntax::SyntaxKind::INSTANCEOF_KW)
            .map_or_else(|| pref(node), |t| t.text_range().start());
        let at = Span::new(self.cx.file, merapi_span::TextRange::empty(pos));
        self.diags.push(feature.diagnostic(level, at));
        true
    }

    pub(crate) fn reifiable_instanceof(
        &mut self,
        node: &SyntaxNode,
        at: Span,
        expr_ty: &Type,
        test: &Type,
    ) -> Option<bool> {
        let feature = crate::features::Feature::ReifiableTypesInstanceof;
        if feature.allowed_in(self.cx.sources.options.source) {
            return None;
        }
        if self.cx.sources.options.ecj.active {
            self.instanceof_feature(node, feature);
            return Some(false);
        }
        if self.cx.reifiable_reported.get() {
            return Some(self.castable_pattern(at, expr_ty, test));
        }
        self.instanceof_feature(node, feature);
        if !self.speculative {
            self.cx.reifiable_reported.set(true);
        }
        let index = self.diags.len() - 1;
        let mark = self.diags.len();
        self.castable_pattern(at, expr_ty, test);
        let fallback: Vec<_> = self.diags.drain(mark..).collect();
        self.diags[index].fallback = fallback;
        Some(false)
    }

    pub(crate) fn primitive_patterns_removed(&self) -> bool {
        self.cx.sources.options.javac >= 28
    }

    pub(crate) fn value_classes_enabled(&self) -> bool {
        let options = &self.cx.sources.options;
        self.cx.preview && options.javac >= 28 && options.source >= 28
    }

    pub(crate) fn class_or_array_required(&mut self, node: &SyntaxNode, ty: &Type) {
        let at = self.span_of(node);
        let shown = self.display(ty);
        self.error(messages::TYPE_FOUND_REQ_CLASS_ARRAY, at, &[shown]);
    }

    pub(crate) fn check_preview_primitive(&mut self, node: &SyntaxNode) {
        let at = self.span_of(node);
        self.check_preview_primitive_at(node, at);
    }

    pub(crate) fn check_preview_primitive_at(&mut self, _node: &SyntaxNode, at: Span) {
        let options = &self.cx.sources.options;
        if options.ecj.active {
            if self.cx.preview {
                self.cx.uses_preview.set(true);
                return;
            }
            self.error(
                messages::PREVIEW_FEATURE_DISABLED_PLURAL,
                at,
                &["primitive patterns".to_string()],
            );
            return;
        }
        let lang = crate::features::Lang::new(options.source, options.javac, options.preview);
        if let Some(d) = lang.check(crate::features::Feature::PrimitivePatterns, at) {
            if d.severity == merapi_diag::Severity::Error {
                self.diags.push(d);
            } else {
                self.warn("preview", d.key, at, &d.args);
                self.cx.uses_preview.set(true);
            }
        }
    }

    pub(crate) fn pattern(&mut self, p: &ast::Pattern, target: &Type) -> Pattern {
        self.pattern_bindings.clear();
        self.pattern_inner(p, target, true)
    }

    fn pattern_inner(&mut self, p: &ast::Pattern, target: &Type, top: bool) -> Pattern {
        let node = p.syntax();
        let pos = start(node);
        match p {
            ast::Pattern::MatchAllPattern(_) => Pattern {
                kind: PatternKind::Any,
                ty: target.clone(),
                pos,
            },
            ast::Pattern::TypePattern(tp) => {
                let is_final = tp.modifiers().is_some_and(|m| m.has(FINAL_KW));
                let (ty, annos, preceding_len) = match tp.ty() {
                    Some(ast::Type::ClassType(c)) if is_var(&c) => {
                        let ty = if top && self.cx.sources.options.ecj.active {
                            let at = self.span_of(c.syntax());
                            self.error(messages::VAR_NOT_ALLOWED_HERE, at, &[]);
                            Type::Error
                        } else if top && node.parent().is_some_and(|p| p.kind() != CASE_PATTERN) {
                            Type::Error
                        } else {
                            self.identity_type_at(target, start(c.syntax()));
                            target.clone()
                        };
                        (ty, Vec::new(), 0)
                    }
                    Some(t) => {
                        let ty = self.resolve_type_node(&t);
                        self.validate_type(&t, &ty, true);
                        self.identity_type_node(&ty, t.syntax());
                        let (annos, preceding_len) =
                            self.collect_type_annos_parts(tp.syntax(), &t, &ty, Vec::new());
                        (ty, annos, preceding_len)
                    }
                    None => (Type::Error, Vec::new(), 0),
                };
                if ty.is_primitive()
                    && !self.primitive_patterns_removed()
                    && (top || (ty != *target && !matches!(target, Type::Error)))
                {
                    self.check_preview_primitive(node);
                }
                let name = tp.name();
                let var = match &name {
                    Some(tok) if tok.kind() == UNDERSCORE || tok.text() == "_" => None,
                    Some(tok) => {
                        let name = Symbol::intern(&ast::token_name(tok));
                        let npos = tok.text_range().start();
                        let at = node_span(self.cx.file, npos, node);
                        let id = self.declare_binding(name, ty.clone(), npos, at, is_final);
                        let mut annos = annos.clone();
                        if preceding_len > 0
                            && self.cx.sources.options.javac == 27
                            && !self.cx.sources.options.ecj.active
                            && self.cx.pattern_flips().contains(&npos)
                        {
                            annos.rotate_left(preceding_len);
                        }
                        self.locals[id.index()].annos = annos;
                        self.pattern_bindings.push(id);
                        Some(id)
                    }
                    None => None,
                };
                Pattern {
                    kind: PatternKind::Binding(var),
                    ty,
                    pos,
                }
            }
            ast::Pattern::RecordPattern(rp) => self.record_pattern(rp, target, pos),
        }
    }

    fn record_pattern(&mut self, rp: &ast::RecordPattern, target: &Type, pos: TextSize) -> Pattern {
        let node = rp.syntax();
        let nested = rp.components();
        let at = self.span_at(pos, node);
        let ty = match rp.ty() {
            Some(ast::Type::ClassType(c)) if is_var(&c) => {
                self.error(messages::DECONSTRUCTION_PATTERN_VAR_NOT_ALLOWED, at, &[]);
                Type::Error
            }
            Some(t) => {
                let ty = self.resolve_type_node(&t);
                match ty.class_id() {
                    Some(c) if self.types().is_generic(c) && self.types().is_raw(&ty) => {
                        match self.instantiate_pattern_type(target, c) {
                            Some(t) => t,
                            None => {
                                self.error(messages::PATTERN_TYPE_CANNOT_INFER, at, &[]);
                                ty
                            }
                        }
                    }
                    _ => {
                        self.validate_type(&t, &ty, true);
                        ty
                    }
                }
            }
            None => Type::Error,
        };
        let record = ty.class_id().filter(|c| {
            self.model()
                .complete(*c)
                .is_ok_and(|i| i.flags.contains(Flags::RECORD))
        });
        let mut components = Vec::new();
        let expected: Vec<(Symbol, Symbol, Type)> = match record {
            Some(r) => {
                let site = match self.types().mt {
                    Some(mt) => mt.capture(&ty),
                    None => ty.clone(),
                };
                let info = self.model().complete(r).ok();
                info.map(|i| {
                    i.record_components
                        .iter()
                        .map(|rc| {
                            let mty = self.types().member_type(&site, r, &rc.ty);
                            (rc.name, rc.descriptor, self.upward(&mty))
                        })
                        .collect()
                })
                .unwrap_or_default()
            }
            None => {
                if !matches!(ty, Type::Error) {
                    let shown = self
                        .types()
                        .class_symbol(ty.class_id().unwrap_or(self.cx.class));
                    let shown = match &ty {
                        Type::Class(_) => shown,
                        other => self.display(other),
                    };
                    self.error(messages::DECONSTRUCTION_PATTERN_ONLY_RECORDS, at, &[shown]);
                }
                Vec::new()
            }
        };
        let mut out_bindings = Vec::new();
        let mut nested_types = Vec::new();
        self.scopes.push(Vec::new());
        let saved_record_scope = self.record_scope.replace(self.scopes.len() - 1);
        for (i, np) in nested.iter().enumerate() {
            let (cty, accessor) = match expected.get(i) {
                Some((name, desc, t)) => (
                    t.clone(),
                    record.map(|r| MemberRef {
                        owner: r,
                        name: *name,
                        descriptor: Symbol::intern(&format!("(){}", desc)),
                        owner_is_interface: false,
                    }),
                ),
                None => (Type::Error, None),
            };
            let saved = std::mem::take(&mut self.pattern_bindings);
            let p = self.pattern_inner(np, &cty, false);
            let inner = std::mem::replace(&mut self.pattern_bindings, saved);
            if expected.get(i).is_some()
                && !matches!(p.ty, Type::Error)
                && !matches!(cty, Type::Error)
            {
                let pat_at = self.span_at(start(np.syntax()), np.syntax());
                if p.ty.is_primitive() || cty.is_primitive() {
                    if !(p.ty.is_primitive() && cty.is_primitive() && p.ty == cty) {
                        if self.types().is_castable_conv(&cty, &p.ty) == Conversion::No {
                            let args = [self.display(&cty), self.display(&p.ty)];
                            self.error(messages::INCOMPATIBLE_TYPES, pat_at, &args);
                        } else if self.primitive_patterns_removed() {
                            let args = [self.display(&cty), self.display(&p.ty)];
                            self.error(messages::PATTERN_NOT_APPLICABLE, pat_at, &args);
                        }
                    }
                } else {
                    self.castable_pattern(pat_at, &cty, &p.ty);
                }
            }
            let shown = match (
                &p.ty,
                ast::TypePattern::cast(np.syntax().clone()).and_then(|t| t.ty()),
            ) {
                (Type::Error, Some(ast::Type::ClassType(c))) if is_var(&c) => {
                    if self.types().syms.raw {
                        "compiler.misc.type.none".to_string()
                    } else {
                        "<none>".to_string()
                    }
                }
                (Type::Error, Some(t)) => t.syntax().text().to_string().trim().to_string(),
                (ty, _) => self.display(ty),
            };
            nested_types.push(shown);
            if let Some(scope) = self.scopes.last_mut() {
                scope.extend_from_slice(&inner);
            }
            out_bindings.extend_from_slice(&inner);
            if let Some(accessor) = accessor {
                components.push(RecordComponentPattern {
                    accessor,
                    ty: cty,
                    pattern: p,
                });
            }
        }
        self.record_scope = saved_record_scope;
        self.scopes.pop();
        if record.is_some() && expected.len() != nested.len() {
            let req = expected
                .iter()
                .map(|(_, _, t)| self.display(t))
                .collect::<Vec<_>>()
                .join(",");
            let found = nested_types.join(",");
            self.error(
                messages::INCORRECT_NUMBER_OF_NESTED_PATTERNS,
                at,
                &[req, found],
            );
        }
        self.pattern_bindings.extend(out_bindings);
        let kind = match record {
            Some(r) if expected.len() == nested.len() => PatternKind::Record {
                record: r,
                components,
            },
            _ => {
                return Pattern {
                    kind: PatternKind::Binding(None),
                    ty: Type::Error,
                    pos,
                };
            }
        };
        Pattern { kind, ty, pos }
    }

    pub(crate) fn instantiate_pattern_type(&self, expr: &Type, record: ClassId) -> Option<Type> {
        let types = self.types();
        if expr.class_id() == Some(record) {
            return Some(expr.clone());
        }
        let params: Vec<_> = types.type_params(record).to_vec();
        let declared = types.this_type(record);
        let mut inst: Vec<Option<Type>> = vec![None; params.len()];
        let mut todo = vec![expr.clone()];
        let mut seen_vars = Vec::new();
        while let Some(cur) = todo.pop() {
            match &cur {
                Type::Intersection(parts) => todo.extend(parts.components.iter().cloned()),
                Type::TypeVar(v) => {
                    if !seen_vars.contains(v) {
                        seen_vars.push(*v);
                        todo.extend(types.type_var_bounds(*v));
                    }
                }
                Type::Class(c) if !c.args.is_empty() => {
                    let sup = types.as_super(&declared, c.class)?;
                    let Some(sc) = sup.as_class() else {
                        continue;
                    };
                    for (sa, ea) in sc.args.iter().zip(c.args.iter()) {
                        if let Type::TypeVar(v) = sa
                            && let Some(i) = params.iter().position(|p| p == v)
                        {
                            if inst[i].is_none() {
                                inst[i] = Some(ea.clone());
                            }
                        } else if !types.is_same_type(sa, ea) && !mentions_params(sa, &params) {
                            return None;
                        }
                    }
                }
                _ => {}
            }
        }
        for (p, t) in params.iter().zip(&inst) {
            if let Some(t @ Type::Class(_)) = t {
                for b in types.type_var_bounds(*p) {
                    if !mentions_params(&b, &params) && !types.is_subtype(t, &b) {
                        return None;
                    }
                }
            }
        }
        let args: Vec<Type> = params
            .iter()
            .zip(inst)
            .map(|(p, t)| {
                t.unwrap_or_else(|| {
                    let bounds = types.type_var_bounds(*p);
                    let object = self.syms().object_type();
                    match bounds.first() {
                        Some(b) if *b != object && !mentions_params(b, &params) => Type::Wildcard(
                            std::sync::Arc::new(merapi_model::Wildcard::Extends(b.clone())),
                        ),
                        _ => Type::Wildcard(std::sync::Arc::new(merapi_model::Wildcard::Unbounded)),
                    }
                })
            })
            .collect();
        Some(types.subst(&declared, &params, &args))
    }
}

fn mentions_params(t: &Type, params: &[merapi_model::TypeVarId]) -> bool {
    match t {
        Type::TypeVar(v) => params.contains(v),
        Type::Class(c) => c.args.iter().any(|a| mentions_params(a, params)),
        Type::Array(c) => mentions_params(c, params),
        Type::Wildcard(w) => match w.as_ref() {
            merapi_model::Wildcard::Extends(b) | merapi_model::Wildcard::Super(b) => {
                mentions_params(b, params)
            }
            _ => false,
        },
        _ => false,
    }
}
