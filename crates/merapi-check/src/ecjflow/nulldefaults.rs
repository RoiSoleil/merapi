use merapi_diag::{Diagnostic, MessageKey};
use merapi_model::{ClassId, Flags};
use merapi_span::{FileId, Span, Symbol, TextRange};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::SyntaxNode;
use merapi_syntax::ast::{self, AstNode};

use super::facts::NullFacts;
use super::nullbounds::{annotation_tag, annotation_tags, type_location};
use super::nulls::{self, MASK, NKind, NONNULL, NType, Nulls};
use crate::ecj_messages as em;
use crate::enter::{Lookup, Sources};
use crate::ir::{ClassUnit, Initializer, LocalVar, MethodKind};

enum Target {
    Type(ClassId),
    Method(ClassId, Symbol, Symbol),
    Field(Symbol),
    Local(Symbol),
    Package(ClassId),
}

struct Checker<'a, 'b> {
    n: &'b Nulls<'a>,
    sources: &'b Sources,
    facts: Option<&'b NullFacts>,
    file_index: usize,
    file: FileId,
    out: Vec<Diagnostic>,
}

pub fn missing_defaults(
    sources: &Sources,
    types: &crate::types::Types<'_>,
    env: &nulls::NullEnv<'_>,
) -> Vec<Diagnostic> {
    let n = Nulls::new(types.model, sources, env, types.mt);
    let options = &env.options;
    let annotations: Vec<&str> = [
        &options.nonnull,
        &options.nullable,
        &options.nonnull_by_default,
    ]
    .into_iter()
    .flatten()
    .filter_map(|name| Some(name.rsplit_once('.')?.0))
    .collect();
    let mut packages: Vec<Symbol> = Vec::new();
    let described = |f: &crate::enter::FileData| {
        f.path
            .file_name()
            .is_some_and(|name| name == "package-info.java")
    };
    let infos: Vec<Symbol> = sources
        .files
        .iter()
        .filter(|f| described(f))
        .map(|f| f.package)
        .collect();
    let mut out = Vec::new();
    for f in &sources.files {
        let root = SyntaxNode::new_root(f.green.clone());
        let mut tops = f.classes.iter().filter_map(|&i| {
            let node = sources.class_node(i)?;
            crate::enter::class_decl_kind(node.kind()).then_some((node, sources.classes()[i].id))
        });
        if f.package.as_str().is_empty() {
            for (node, class) in tops {
                if node.parent().as_ref() != Some(&root) || n.class_default_own(class).is_some() {
                    continue;
                }
                let Some(range) = crate::check::ecj_type_name_range(&node) else {
                    continue;
                };
                out.push(
                    Diagnostic::warning(em::MISSING_NULL_DEFAULT_ON_TYPE)
                        .arg(crate::unused::Short(types.model).short_class(class))
                        .at(Span::new(f.file, range)),
                );
            }
            continue;
        }
        let shown = f.package.as_str().replace('/', ".");
        let info = described(f);
        let reported = packages.contains(&f.package);
        if reported || annotations.contains(&shown.as_str()) || !info && infos.contains(&f.package)
        {
            continue;
        }
        let name = format!("{}/package-info", f.package.as_str());
        let found = types.model.find(&name);
        let missing = match (info, tops.next()) {
            (true, _) => found.is_none_or(|p| n.class_default_own(p).is_none()),
            (false, None) => false,
            (false, Some(_)) => found.is_none(),
        };
        let declared = root
            .children()
            .find(|c| c.kind() == PACKAGE_DECL)
            .and_then(|d| d.children().find(|c| c.kind() == NAME));
        if let Some(declared) = declared.filter(|_| missing) {
            packages.push(f.package);
            out.push(
                Diagnostic::warning(em::MISSING_NULL_DEFAULT_ON_PACKAGE)
                    .arg(shown)
                    .at(Span::new(f.file, crate::unused::trimmed_range(&declared))),
            );
        }
    }
    out
}

pub(super) fn check_unit<'a, 'b>(
    n: &'b Nulls<'a>,
    sources: &'b Sources,
    unit: &'b ClassUnit,
    facts: Option<&'b NullFacts>,
) -> Vec<Diagnostic> {
    let Some(index) = sources.class_index(unit.class) else {
        return Vec::new();
    };
    let Some(node) = sources.class_node(index) else {
        return Vec::new();
    };
    let mut c = Checker {
        n,
        sources,
        facts,
        file_index: sources.classes()[index].file,
        file: unit.file,
        out: Vec::new(),
    };
    if let Some(bits) = n.class_default_own(unit.class) {
        c.check(&node, bits, &node);
    }
    let root = node.ancestors().last().unwrap_or_else(|| node.clone());
    for mu in &unit.methods {
        if mu.flags.intersects(Flags::SYNTHETIC | Flags::BRIDGE)
            || matches!(
                mu.kind,
                MethodKind::Constructor {
                    generated: true,
                    ..
                }
            )
        {
            continue;
        }
        let Some(decl) = root
            .token_at_offset(mu.pos)
            .right_biased()
            .and_then(|t| t.parent())
            .filter(|p| {
                matches!(
                    p.kind(),
                    METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
                )
            })
        else {
            continue;
        };
        if let Some(bits) = n.method_default_own(unit.class, mu.name, mu.descriptor) {
            c.check(&decl, bits, &decl);
        }
        c.redundant_method(unit.class, mu, &decl);
        let params = decl
            .children()
            .find(|p| p.kind() == PARAMETER_LIST)
            .into_iter()
            .flat_map(|l| l.children().filter(|p| p.kind() == PARAMETER))
            .filter(|p| !p.children_with_tokens().any(|e| e.kind() == THIS_KW));
        for (i, p) in params.enumerate() {
            if let Some(bits) = n.param_default_own(unit.class, mu.name, mu.descriptor, i) {
                c.check(&p, bits, &p);
            }
        }
    }
    let body = if matches!(node.kind(), CLASS_BODY | ENUM_BODY) {
        Some(node.clone())
    } else {
        node.children()
            .find(|b| matches!(b.kind(), CLASS_BODY | ENUM_BODY))
    };
    if let Some(header) = node.children().find(|h| h.kind() == RECORD_HEADER) {
        for rc in header.children().filter(|r| r.kind() == RECORD_COMPONENT) {
            if let Some(name) = rc
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .filter(|t| t.kind() == IDENT)
                .last()
            {
                let name = Symbol::intern(name.text());
                c.redundant_variable(unit.class, name, &rc, nulls::LOC_RECORD_COMPONENT);
            }
        }
    }
    if let Some(body) = body {
        for f in body.children().filter(|f| f.kind() == FIELD_DECL) {
            if let Some(name) = declarator_name(&f) {
                c.redundant_variable(unit.class, name, &f, nulls::LOC_FIELD);
            }
            if let Some(name) = declarator_name(&f)
                && let Some(bits) = n.field_default(unit.class, name)
            {
                c.check(&f, bits, &f);
            }
        }
        let mut locals = Vec::new();
        collect_locals(&c, &body, &mut locals);
        for l in locals {
            if let Some(var) = c.local(unit, &l, l.text_range())
                && let Some(bits) = n.local_default(&var.decl_annos)
            {
                c.check(&l, bits, &l);
            }
        }
    }
    c.validate_tree(&node);
    c.type_declaration(&node);
    if n.type_use {
        c.type_refs(&node);
    }
    c.out
}

impl Checker<'_, '_> {
    fn validate_tree(&mut self, node: &SyntaxNode) {
        for child in node.children() {
            if self.sources.class_at(self.file_index, &child).is_some() {
                continue;
            }
            self.validate_node(&child);
            self.validate_tree(&child);
        }
    }

    fn validate_node(&mut self, node: &SyntaxNode) {
        match node.kind() {
            METHOD_DECL
            | FIELD_DECL
            | PARAMETER
            | LOCAL_VAR_DECL
            | RECORD_COMPONENT
            | CONSTRUCTOR_DECL
            | COMPACT_CONSTRUCTOR_DECL => self.validate_decl(node),
            PRIMITIVE_TYPE | CLASS_TYPE | ARRAY_TYPE | WILDCARD_TYPE => {
                self.validate_type_node(node)
            }
            DIMS => self.validate_dims(node),
            DIM_EXPR => {
                let annos = self.null_annotations(node);
                if !annos.is_empty() {
                    self.check_conflict(&annos, true);
                }
            }
            ARRAY_CREATION_EXPR => self.validate_array_creation(node),
            _ => {}
        }
    }

    fn modifier_annos(&self, decl: &SyntaxNode) -> Vec<(SyntaxNode, u8, ClassId)> {
        let Some(m) = decl.children().find(|c| c.kind() == MODIFIERS) else {
            return Vec::new();
        };
        self.null_annotations(&m)
    }

    fn annotation_simple(&self, class: ClassId) -> String {
        self.n
            .model
            .class_name(class)
            .as_str()
            .rsplit(['/', '$'])
            .next()
            .unwrap_or_default()
            .to_string()
    }

    fn check_conflict(&mut self, annos: &[(SyntaxNode, u8, ClassId)], span_first: bool) -> bool {
        let mut seen = 0u8;
        for (i, (a, tag, _)) in annos.iter().enumerate() {
            if seen != 0 && seen != *tag {
                let nn = self.n.nonnull_name.clone();
                let nl = self.n.nullable_name.clone();
                let range = if span_first {
                    let first = annos[0].0.text_range();
                    TextRange::new(first.start(), crate::unused::trimmed_range(a).end())
                } else {
                    crate::unused::trimmed_range(a)
                };
                self.out.push(
                    Diagnostic::warning(em::CONTRADICTORY_NULL_ANNOTATIONS)
                        .arg(nn)
                        .arg(nl)
                        .at(Span::new(self.file, range)),
                );
                let _ = i;
                return true;
            }
            seen |= *tag;
        }
        false
    }

    fn leaf_type(ty: &SyntaxNode) -> SyntaxNode {
        let mut t = ty.clone();
        while t.kind() == ARRAY_TYPE {
            let Some(c) = t.children().find(|c| is_type(c.kind())) else {
                break;
            };
            t = c;
        }
        t
    }

    fn primitive_text(ty: &SyntaxNode) -> Option<String> {
        if ty.kind() != PRIMITIVE_TYPE {
            return None;
        }
        let text = ty
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() != WHITESPACE)
            .last()?
            .text()
            .to_string();
        (!text.is_empty()).then_some(text)
    }

    fn is_var_type(ty: &SyntaxNode) -> bool {
        ty.kind() == CLASS_TYPE
            && !ty.children().any(|c| is_type(c.kind()))
            && ty
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .any(|t| t.kind() == IDENT && t.text() == "var")
    }

    fn inferred_primitive(&self, ty: &SyntaxNode) -> Option<String> {
        if !Self::is_var_type(ty) {
            return None;
        }
        let decl = ty.ancestors().skip(1).find(|a| {
            matches!(
                a.kind(),
                LOCAL_VAR_DECL | PARAMETER | FIELD_DECL | RECORD_COMPONENT
            )
        })?;
        let pos = match decl.kind() {
            LOCAL_VAR_DECL => decl
                .children()
                .find(|d| d.kind() == VARIABLE_DECLARATOR)
                .and_then(|d| {
                    d.children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .find(|t| t.kind() == IDENT)
                        .map(|t| t.text_range().start())
                })?,
            _ => decl
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .filter(|t| t.kind() == IDENT)
                .last()
                .map(|t| t.text_range().start())?,
        };
        let t = self.facts?.decls.get(&pos)?;
        match &t.kind {
            NKind::Prim(p) => Some((*p).to_string()),
            _ => None,
        }
    }

    fn annotated_primitive(&self, ty: &SyntaxNode) -> Option<String> {
        let leaf = Self::leaf_type(ty);
        match leaf.kind() {
            PRIMITIVE_TYPE => Self::primitive_text(&leaf),
            VOID_TYPE => Some("void".to_string()),
            CLASS_TYPE => self.inferred_primitive(&leaf),
            _ => None,
        }
    }

    fn report_unsupported(&mut self, a: &SyntaxNode, class: ClassId) {
        let name = self.annotation_simple(class);
        self.out.push(
            Diagnostic::error(em::NULL_ANNOTATION_UNSUPPORTED_LOCATION)
                .arg(name)
                .at(Span::new(self.file, crate::unused::trimmed_range(a))),
        );
    }

    fn validate_array_creation(&mut self, node: &SyntaxNode) {
        if !self.n.type_use || node.children().any(|c| c.kind() == ARRAY_INITIALIZER) {
            return;
        }
        let has_dim_annotation = node
            .children()
            .filter(|c| matches!(c.kind(), DIM_EXPR | DIMS))
            .any(|c| c.descendants().any(|d| d.kind() == ANNOTATION));
        if !has_dim_annotation {
            return;
        }
        let Some(facts) = self.facts else {
            return;
        };
        let Some(nt) = facts.exprs.get(&crate::attr::pref(node)) else {
            return;
        };
        let dim_exprs: Vec<SyntaxNode> = node.children().filter(|c| c.kind() == DIM_EXPR).collect();
        let Some(last) = dim_exprs.last() else {
            return;
        };
        let last_dim = dim_exprs.len() - 1;
        let mut elem = nt;
        for _ in 0..=last_dim {
            let NKind::Array(c) = &elem.kind else {
                return;
            };
            elem = c;
        }
        if elem.tag & nulls::MASK != nulls::NONNULL {
            return;
        }
        let Some(expr) = last.children().find(|c| ast::Expr::can_cast(c.kind())) else {
            return;
        };
        if super::int_literal_zero(&expr) {
            return;
        }
        let brackets: Vec<_> = last
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == L_BRACK || t.kind() == R_BRACK)
            .collect();
        let (Some(l), Some(r)) = (brackets.first(), brackets.last()) else {
            return;
        };
        let range = TextRange::new(l.text_range().start(), r.text_range().end());
        let shown = self.n.render(elem, true);
        let mut d = Diagnostic::warning(em::NONNULL_ARRAY_CONTENT_NOT_INITIALIZED)
            .arg(shown)
            .at(Span::new(self.file, range));
        d.severity = merapi_diag::Severity::Info;
        self.out.push(d);
    }

    fn validate_dims(&mut self, node: &SyntaxNode) {
        let mut group: Vec<(SyntaxNode, u8, ClassId)> = Vec::new();
        for e in node.children_with_tokens() {
            match e {
                rowan::NodeOrToken::Node(n) if n.kind() == ANNOTATION => {
                    if let Some((tag, class)) =
                        annotation_tag(self.n, self.sources, self.file_index, &n)
                    {
                        group.push((n, tag, class));
                    }
                }
                rowan::NodeOrToken::Token(t) if t.kind() == L_BRACK => {
                    if !group.is_empty() {
                        self.check_conflict(&group, true);
                    }
                    group.clear();
                }
                _ => {}
            }
        }
    }

    fn validate_decl(&mut self, decl: &SyntaxNode) {
        let annos = self.modifier_annos(decl);
        if annos.is_empty() {
            return;
        }
        let conflict = self.check_conflict(&annos, false);
        if matches!(decl.kind(), CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL) {
            if !conflict {
                for (a, _, class) in &annos {
                    self.report_unsupported(a, *class);
                }
            }
            return;
        }
        let direct = self.null_annotations(decl);
        if !conflict && !direct.is_empty() && self.check_conflict(&direct, true) {
            return;
        }
        let Some(ty) = decl.children().find(|t| is_type(t.kind())) else {
            return;
        };
        let Some(prim) = self.annotated_primitive(&ty) else {
            return;
        };
        if decl.kind() == METHOD_DECL && prim == "void" && self.n.type_use {
            return;
        }
        let type_use_annos: Vec<&(SyntaxNode, u8, ClassId)> = annos
            .iter()
            .filter(|(_, _, class)| self.has_type_use_target(*class))
            .collect();
        let ty_range = crate::unused::trimmed_range(&ty);
        if !type_use_annos.is_empty() {
            let bits = type_use_annos.iter().fold(0u8, |b, (_, tag, _)| b | *tag);
            let name = if bits == nulls::NONNULL {
                self.n.nonnull_name.clone()
            } else {
                self.n.nullable_name.clone()
            };
            let type_bit = if bits == nulls::NULLABLE {
                nulls::NULLABLE
            } else {
                nulls::NONNULL
            };
            let last = type_use_annos.last().expect("not empty");
            let range = if last.1 == type_bit {
                crate::unused::trimmed_range(&last.0)
            } else {
                ty_range
            };
            self.out.push(
                Diagnostic::error(em::ILLEGAL_ANNOTATION_FOR_BASE_TYPE)
                    .arg(name)
                    .arg(prim)
                    .at(Span::new(self.file, range)),
            );
            return;
        }
        if conflict || self.n.type_use {
            return;
        }
        let (a, tag, _) = &annos[0];
        let name = if *tag == nulls::NONNULL {
            self.n.nonnull_name.clone()
        } else {
            self.n.nullable_name.clone()
        };
        self.out.push(
            Diagnostic::error(em::ILLEGAL_ANNOTATION_FOR_BASE_TYPE)
                .arg(name)
                .arg(prim)
                .at(Span::new(self.file, crate::unused::trimmed_range(a))),
        );
    }

    fn has_type_use_target(&self, class: ClassId) -> bool {
        self.n
            .model
            .complete(class)
            .ok()
            .and_then(|i| i.annotation_meta.targets.clone())
            .is_some_and(|t| t.iter().any(|s| s.as_str() == "TYPE_USE"))
    }

    fn validate_type_node(&mut self, node: &SyntaxNode) {
        let annos = self.null_annotations(node);
        if annos.is_empty() {
            return;
        }
        if self.check_conflict(&annos, node.kind() != WILDCARD_TYPE) {
            return;
        }
        if node.kind() != PRIMITIVE_TYPE {
            return;
        }
        let Some(prim) = Self::primitive_text(node) else {
            return;
        };
        let (a, tag, class) = &annos[0];
        let mut array = false;
        let mut in_type_arg = false;
        for anc in node.ancestors().skip(1) {
            if anc.kind() == ARRAY_TYPE {
                array = true;
                continue;
            }
            if anc.kind() == TYPE_ARGUMENTS {
                in_type_arg = true;
            }
            break;
        }
        let name = if in_type_arg && array && *tag == nulls::NONNULL {
            self.n.nullable_name.clone()
        } else {
            self.annotation_simple(*class)
        };
        self.out.push(
            Diagnostic::error(em::ILLEGAL_ANNOTATION_FOR_BASE_TYPE)
                .arg(name)
                .arg(prim)
                .at(Span::new(self.file, crate::unused::trimmed_range(a))),
        );
    }
}

fn collect_locals(c: &Checker<'_, '_>, node: &SyntaxNode, out: &mut Vec<SyntaxNode>) {
    for child in node.children() {
        if c.sources.class_at(c.file_index, &child).is_some() {
            continue;
        }
        if child.kind() == LOCAL_VAR_DECL {
            out.push(child.clone());
        }
        collect_locals(c, &child, out);
    }
}

fn declarator_name(node: &SyntaxNode) -> Option<Symbol> {
    declarator_name_at(node, node.text_range())
}

fn declarator_name_at(node: &SyntaxNode, at: TextRange) -> Option<Symbol> {
    let mut declarators = node
        .children()
        .filter(|d| d.kind() == VARIABLE_DECLARATOR)
        .peekable();
    let first = declarators.peek().cloned();
    declarators
        .find(|d| d.text_range().contains_range(at))
        .or(first)?
        .children_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| t.kind() == IDENT)
        .map(|t| Symbol::intern(t.text()))
}

fn is_type(kind: merapi_syntax::SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS_TYPE | WILDCARD_TYPE | ARRAY_TYPE | PRIMITIVE_TYPE | VOID_TYPE
    )
}

impl Checker<'_, '_> {
    fn applies(&self, ty: &NType, bits: u32, location: u32) -> bool {
        bits != nulls::UNSPECIFIED
            && bits & location != 0
            && ty.is_reference()
            && (!self.n.type_use || ty.accepts_default())
    }

    fn non_null_start(&self, decl: &SyntaxNode) -> Option<merapi_span::TextSize> {
        decl.children()
            .find(|c| c.kind() == MODIFIERS)?
            .children()
            .filter(|a| a.kind() == ANNOTATION)
            .filter(|a| {
                annotation_tag(self.n, self.sources, self.file_index, a)
                    .is_some_and(|(tag, _)| tag == NONNULL)
            })
            .last()
            .map(|a| a.text_range().start())
    }

    fn redundant(&mut self, start: merapi_span::TextSize, end: merapi_span::TextSize) {
        self.out.push(
            Diagnostic::warning(em::REDUNDANT_NULL_ANNOTATION)
                .at(Span::new(self.file, TextRange::new(start, end.max(start)))),
        );
    }

    fn redundant_variable(&mut self, c: ClassId, name: Symbol, decl: &SyntaxNode, location: u32) {
        let n = self.n;
        let Some(f) = n.field_explicit(c, name, location) else {
            return;
        };
        let bits = n
            .field_default(c, name)
            .unwrap_or_else(|| n.class_default(c));
        let explicit = f.ty.tag & MASK == NONNULL || (!n.type_use && f.decl_tag & MASK == NONNULL);
        if !explicit || !self.applies(&f.ty, bits, location) {
            return;
        }
        let Some(ty) = decl.children().find(|t| is_type(t.kind())) else {
            return;
        };
        let range = type_location(&ty);
        let start = self.non_null_start(decl).unwrap_or(range.start());
        self.redundant(start, range.end());
    }

    fn redundant_method(&mut self, c: ClassId, mu: &crate::ir::MethodUnit, decl: &SyntaxNode) {
        let n = self.n;
        if decl.kind() == CONSTRUCTOR_DECL && !decl.children().any(|p| p.kind() == PARAMETER_LIST) {
            return;
        }
        let Some(m) = n.method_explicit(c, mu.name, mu.descriptor) else {
            return;
        };
        let params = decl
            .children()
            .find(|p| p.kind() == PARAMETER_LIST)
            .into_iter()
            .flat_map(|l| l.children().filter(|p| p.kind() == PARAMETER))
            .filter(|p| !p.children_with_tokens().any(|e| e.kind() == THIS_KW));
        for (i, p) in params.enumerate() {
            let Some(ty) = m.params.get(i) else {
                continue;
            };
            let bits = n.param_default(c, mu.name, mu.descriptor, i);
            if n.type_use {
                if !self.applies(ty, bits, nulls::LOC_PARAMETER) {
                    continue;
                }
                let (Some(start), Some(t)) = (
                    self.non_null_start(&p),
                    p.children().find(|t| is_type(t.kind())),
                ) else {
                    continue;
                };
                if matches!(ty.kind, NKind::Array(_)) {
                    continue;
                }
                self.redundant(start, type_location(&t).end());
                continue;
            }
            let tag = ty.tag | m.param_decl_tags.get(i).copied().unwrap_or(0);
            if tag & MASK != NONNULL || !self.applies(ty, bits, nulls::LOC_PARAMETER) {
                continue;
            }
            let Some(name) = p
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .filter(|t| t.kind() == IDENT)
                .last()
            else {
                continue;
            };
            self.redundant(p.text_range().start(), name.text_range().end());
        }
        if decl.kind() != METHOD_DECL {
            return;
        }
        let tag = if n.type_use {
            m.ret.tag
        } else {
            m.ret.tag | m.decl_tag
        };
        let bits = n.method_default(c, mu.name, mu.descriptor);
        if tag & MASK != NONNULL || !self.applies(&m.ret, bits, nulls::LOC_RETURN) {
            return;
        }
        let Some(ty) = decl.children().find(|t| is_type(t.kind())) else {
            return;
        };
        let range = type_location(&ty);
        let start = self
            .non_null_start(decl)
            .or_else(|| self.top_non_null(&ty))
            .or_else(|| {
                (ty.kind() != ARRAY_TYPE)
                    .then(|| self.last_non_null(decl))
                    .flatten()
            })
            .unwrap_or(range.start());
        self.redundant(start, range.end());
    }

    fn type_refs(&mut self, node: &SyntaxNode) {
        for child in node.children() {
            if self.sources.class_at(self.file_index, &child).is_some() {
                continue;
            }
            match child.kind() {
                TYPE_ARGUMENTS => {
                    for t in child.children().filter(|t| is_type(t.kind())) {
                        if t.kind() == WILDCARD_TYPE {
                            if let Some(b) = t.children().find(|b| is_type(b.kind())) {
                                self.type_ref(&b, nulls::LOC_TYPE_BOUND);
                                self.wildcard_bound(&t, &b);
                            }
                        } else {
                            self.type_ref(&t, nulls::LOC_TYPE_ARGUMENT);
                        }
                    }
                }
                TYPE_PARAMETER => self.type_parameter(&child),
                TYPE_BOUND => {
                    for b in child.children().filter(|b| is_type(b.kind())) {
                        self.type_ref(&b, nulls::LOC_TYPE_BOUND);
                    }
                }
                ARRAY_TYPE if node.kind() != ARRAY_TYPE => self.array_contents(&child),
                FIELD_DECL | METHOD_DECL | PARAMETER | LOCAL_VAR_DECL | RECORD_COMPONENT => {
                    self.declaration_array(&child);
                    self.varargs_contents(&child);
                    self.qualifying_type(&child);
                }
                NEW_EXPR => self.allocation(&child),
                RECEIVER_PARAMETER => {
                    if let Some(ty) = child.children().find(|t| is_type(t.kind()))
                        && (self.has_null(&ty) || self.has_null_modifier(&child))
                    {
                        let start = crate::unused::trimmed_range(&child).start();
                        self.unsupported_at(TextRange::new(start, ty.text_range().end()));
                    }
                }
                METHOD_REF => {
                    if let Some(ty) = child.children().next().filter(|t| is_type(t.kind()))
                        && self.has_null(&ty)
                    {
                        self.unsupported_at(ty.text_range());
                    }
                }
                THROWS_CLAUSE => {
                    for ty in child.children().filter(|t| is_type(t.kind())) {
                        if self.has_null(&ty) {
                            self.unsupported_at(ty.text_range());
                        }
                    }
                }
                CATCH_PARAMETER => {
                    if let Some(ty) = child
                        .children()
                        .find(|t| is_type(t.kind()) || t.kind() == UNION_TYPE)
                        && (self.has_null(&ty) || self.has_null_modifier(&child))
                    {
                        self.unsupported_at(ty.text_range());
                    }
                }
                _ => {}
            }
            self.type_refs(&child);
        }
    }

    fn null_annotations(&self, node: &SyntaxNode) -> Vec<(SyntaxNode, u8, ClassId)> {
        node.children()
            .filter(|a| a.kind() == ANNOTATION)
            .filter_map(|a| {
                annotation_tag(self.n, self.sources, self.file_index, &a).map(|(t, c)| (a, t, c))
            })
            .collect()
    }

    fn has_null(&self, ty: &SyntaxNode) -> bool {
        ty.descendants()
            .filter(|a| a.kind() == ANNOTATION)
            .any(|a| annotation_tag(self.n, self.sources, self.file_index, &a).is_some())
    }

    fn has_null_modifier(&self, decl: &SyntaxNode) -> bool {
        decl.children()
            .find(|m| m.kind() == MODIFIERS)
            .is_some_and(|m| !self.null_annotations(&m).is_empty())
    }

    fn unsupported_at(&mut self, range: TextRange) {
        self.out.push(
            Diagnostic::error(em::NULL_ANNOTATION_UNSUPPORTED_LOCATION_AT_TYPE)
                .at(Span::new(self.file, range)),
        );
    }

    fn unsupported_annotation(
        &mut self,
        a: &SyntaxNode,
        class: ClassId,
        key: MessageKey,
        warn: bool,
    ) {
        let name = self
            .n
            .model
            .class_name(class)
            .as_str()
            .rsplit(['/', '$'])
            .next()
            .unwrap_or_default()
            .to_string();
        let d = if warn {
            Diagnostic::warning(key)
        } else {
            Diagnostic::error(key)
        };
        self.out.push(
            d.at(Span::new(self.file, crate::unused::trimmed_range(a)))
                .arg(name),
        );
    }

    fn type_declaration(&mut self, node: &SyntaxNode) {
        let Some(m) = node.children().find(|m| m.kind() == MODIFIERS) else {
            return;
        };
        let warn = node.kind() == ANNOTATION_TYPE_DECL;
        for (a, _, c) in self.null_annotations(&m) {
            if !self.allows_type_declaration(c) {
                continue;
            }
            self.unsupported_annotation(&a, c, em::NULL_ANNOTATION_UNSUPPORTED_LOCATION, warn);
        }
    }

    fn allows_type_declaration(&self, c: ClassId) -> bool {
        match self
            .n
            .model
            .complete(c)
            .ok()
            .and_then(|i| i.annotation_meta.targets.clone())
        {
            None => true,
            Some(t) => t
                .iter()
                .any(|s| matches!(s.as_str(), "TYPE" | "TYPE_USE" | "ANNOTATION_TYPE")),
        }
    }

    fn allocation(&mut self, new: &SyntaxNode) {
        let Some(ty) = new.children().find(|t| t.kind() == CLASS_TYPE) else {
            return;
        };
        let found = self.null_annotations(&ty);
        let bits = found.iter().fold(0, |acc, (_, t, _)| acc | t);
        if let Some((a, _, c)) = found.into_iter().find(|(_, t, _)| t & bits != 0) {
            self.unsupported_annotation(&a, c, em::NULL_ANNOTATION_UNSUPPORTED_LOCATION, false);
        }
    }

    fn qualifying_type(&mut self, decl: &SyntaxNode) {
        let Some(m) = decl.children().find(|m| m.kind() == MODIFIERS) else {
            return;
        };
        let Some(decl_ty) = decl
            .children()
            .find(|t| matches!(t.kind(), CLASS_TYPE | ARRAY_TYPE))
        else {
            return;
        };
        let mut ty = decl_ty.clone();
        while ty.kind() == ARRAY_TYPE {
            let Some(c) = ty.children().find(|t| is_type(t.kind())) else {
                return;
            };
            ty = c;
        }
        if ty.kind() != CLASS_TYPE || !ty.children().any(|q| q.kind() == CLASS_TYPE) {
            return;
        }
        let Some(class) = self.resolved_class(&decl_ty) else {
            return;
        };
        if !self.sources.has_outer_instance(self.n.model, class) {
            return;
        }
        for (a, _, c) in self.null_annotations(&m) {
            self.unsupported_annotation(&a, c, em::NULL_ANNOTATION_AT_QUALIFYING_TYPE, false);
        }
    }

    fn resolved_class(&self, ty: &SyntaxNode) -> Option<ClassId> {
        let range = ty.text_range();
        let refs = self.sources.ecj_type_refs.lock();
        let (end, t) = refs.get(&self.file)?.get(&range.start())?;
        if *end != range.end() {
            return None;
        }
        let mut t = t;
        while let merapi_model::Type::Array(c) = t {
            t = c.as_ref();
        }
        match t {
            merapi_model::Type::Class(ct) => Some(ct.class),
            _ => None,
        }
    }

    fn wildcard_bound(&mut self, w: &SyntaxNode, b: &SyntaxNode) {
        let own = self.tags(w) & MASK;
        let top = self.top(b);
        let bound = self.tags(&top);
        let (clash, previous) = if w.children_with_tokens().any(|e| e.kind() == SUPER_KW) {
            (nulls::NULLABLE, NONNULL)
        } else {
            (NONNULL, nulls::NULLABLE)
        };
        if own != previous || bound & clash == 0 {
            return;
        }
        let leaf = if b.kind() == ARRAY_TYPE {
            Self::array_chain(b)
                .last()
                .and_then(|l| l.children().find(|c| is_type(c.kind())))
        } else {
            Some(b.clone())
        };
        let Some(a) = leaf.iter().flat_map(|l| l.children()).find(|a| {
            a.kind() == ANNOTATION
                && annotation_tag(self.n, self.sources, self.file_index, a)
                    .is_some_and(|(tag, _)| tag == clash)
        }) else {
            return;
        };
        let name = if previous == NONNULL {
            self.n.nonnull_name.clone()
        } else {
            self.n.nullable_name.clone()
        };
        self.out.push(
            Diagnostic::warning(em::CONTRADICTORY_NULL_ANNOTATIONS_ON_BOUND)
                .arg(name)
                .at(Span::new(self.file, a.text_range())),
        );
    }

    fn has_default(&self, node: &SyntaxNode, location: u32) -> bool {
        self.enclosing(node)
            .is_some_and(|(bits, _)| bits != nulls::UNSPECIFIED && bits & location != 0)
    }

    fn tags(&self, node: &SyntaxNode) -> u8 {
        annotation_tags(self.n, self.sources, self.file_index, node)
            .iter()
            .fold(0, |acc, (tag, _)| acc | tag)
    }

    fn last_non_null(&self, node: &SyntaxNode) -> Option<merapi_span::TextSize> {
        node.children()
            .filter(|a| a.kind() == ANNOTATION)
            .filter(|a| {
                annotation_tag(self.n, self.sources, self.file_index, a)
                    .is_some_and(|(tag, _)| tag == NONNULL)
            })
            .last()
            .map(|a| a.text_range().start())
    }

    fn array_chain(node: &SyntaxNode) -> Vec<SyntaxNode> {
        let mut chain = vec![node.clone()];
        while let Some(e) = chain
            .last()
            .and_then(|l| l.children().find(|c| is_type(c.kind())))
        {
            if e.kind() != ARRAY_TYPE {
                break;
            }
            chain.push(e);
        }
        chain
    }

    fn top(&self, ty: &SyntaxNode) -> SyntaxNode {
        if ty.kind() == ARRAY_TYPE {
            return Self::array_chain(ty).pop().unwrap_or_else(|| ty.clone());
        }
        ty.clone()
    }

    fn top_non_null(&self, ty: &SyntaxNode) -> Option<merapi_span::TextSize> {
        self.last_non_null(&self.top(ty))
    }

    fn is_type_var(&self, ty: &SyntaxNode) -> Option<bool> {
        match ty.kind() {
            ARRAY_TYPE => Some(false),
            CLASS_TYPE => {
                if ty.children().any(|c| c.kind() == CLASS_TYPE) {
                    return Some(false);
                }
                let name = ty
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .find(|t| t.kind() == IDENT)?;
                let index = ty
                    .ancestors()
                    .find_map(|a| self.sources.class_at(self.file_index, &a))?;
                let scope = self.sources.type_scope(self.n.model, index);
                match scope.lookup_type_in_scope(name.text(), ty) {
                    Lookup::TypeVar(..) => Some(true),
                    Lookup::Found(_) => Some(false),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn type_ref(&mut self, ty: &SyntaxNode, location: u32) {
        if self.is_type_var(ty) != Some(false) {
            return;
        }
        if self.tags(&self.top(ty)) & MASK != NONNULL || !self.has_default(ty, location) {
            return;
        }
        let range = type_location(ty);
        let start = self.top_non_null(ty).unwrap_or(range.start());
        self.redundant(start, range.end());
    }

    fn type_parameter(&mut self, tp: &SyntaxNode) {
        if self.tags(tp) & MASK != NONNULL || !self.has_default(tp, nulls::LOC_TYPE_PARAMETER) {
            return;
        }
        let (Some(start), Some(name)) = (
            self.last_non_null(tp),
            tp.children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == IDENT),
        ) else {
            return;
        };
        self.redundant(start, name.text_range().end());
    }

    fn varargs_end(decl: &SyntaxNode) -> Option<merapi_span::TextSize> {
        if decl.kind() != PARAMETER {
            return None;
        }
        decl.children_with_tokens()
            .find(|e| e.kind() == ELLIPSIS)
            .map(|e| e.text_range().end())
    }

    fn array_contents(&mut self, ty: &SyntaxNode) {
        let varargs = ty.parent().and_then(|p| Self::varargs_end(&p));
        let mut dims = Self::array_chain(ty);
        if let (Some(_), Some(p)) = (varargs, ty.parent()) {
            dims.insert(0, p);
        }
        self.dims_contents(ty, dims, varargs.unwrap_or(ty.text_range().end()));
    }

    fn varargs_contents(&mut self, decl: &SyntaxNode) {
        let (Some(end), Some(ty)) = (
            Self::varargs_end(decl),
            decl.children().find(|t| is_type(t.kind())),
        ) else {
            return;
        };
        if ty.kind() != ARRAY_TYPE {
            self.dims_contents(&ty, vec![decl.clone()], end);
        }
    }

    fn dims_contents(
        &mut self,
        ty: &SyntaxNode,
        dims: Vec<SyntaxNode>,
        end: merapi_span::TextSize,
    ) {
        let found: Vec<_> = dims
            .iter()
            .filter(|dim| self.tags(dim) & MASK == NONNULL)
            .filter_map(|dim| self.last_non_null(dim))
            .collect();
        if found.is_empty() || !self.has_default(ty, nulls::LOC_ARRAY_CONTENTS) {
            return;
        }
        for start in found {
            self.redundant(start, end);
        }
    }

    fn declaration_array(&mut self, decl: &SyntaxNode) {
        let varargs = Self::varargs_end(decl);
        let Some(ty) = decl
            .children()
            .find(|t| t.kind() == ARRAY_TYPE || (varargs.is_some() && is_type(t.kind())))
        else {
            return;
        };
        let Some(start) = self.non_null_start(decl) else {
            return;
        };
        let leaf = if ty.kind() == ARRAY_TYPE {
            Self::array_chain(&ty)
                .last()
                .and_then(|l| l.children().find(|c| is_type(c.kind())))
        } else {
            Some(ty.clone())
        };
        if leaf.is_none_or(|l| l.kind() == PRIMITIVE_TYPE || self.tags(&l) & nulls::NULLABLE != 0) {
            return;
        }
        if self.has_default(&ty, nulls::LOC_ARRAY_CONTENTS) {
            self.redundant(start, varargs.unwrap_or(ty.text_range().end()));
        }
    }

    fn class_of(&self, node: &SyntaxNode) -> Option<ClassId> {
        node.ancestors()
            .find_map(|a| self.sources.class_at(self.file_index, &a))
            .map(|i| self.sources.classes()[i].id)
    }

    fn local(&self, unit: &ClassUnit, decl: &SyntaxNode, at: TextRange) -> Option<LocalVar> {
        let name = declarator_name_at(decl, at)?;
        let range = decl.text_range();
        let inits = unit.initializers.iter().flat_map(|i| match i {
            Initializer::Field { locals, .. } | Initializer::Block { locals, .. } => locals.iter(),
        });
        unit.methods
            .iter()
            .flat_map(|m| m.locals.iter())
            .chain(inits)
            .find(|l| l.name == name && range.contains(l.pos))
            .cloned()
    }

    fn method_of(&self, decl: &SyntaxNode) -> Option<(ClassId, Symbol, Symbol)> {
        let class = self.class_of(decl)?;
        let unit = self.n.env.units.get(&class)?;
        let range = decl.text_range();
        unit.methods
            .iter()
            .filter(|m| {
                !matches!(
                    m.kind,
                    MethodKind::Constructor {
                        generated: true,
                        ..
                    }
                )
            })
            .find(|m| {
                range.contains(m.pos)
                    && decl
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .any(|t| t.text_range().start() == m.pos)
            })
            .map(|m| (class, m.name, m.descriptor))
    }

    fn enclosing(&self, from: &SyntaxNode) -> Option<(u32, Target)> {
        let mut last_class = self.class_of(from);
        for a in from.ancestors().skip(1) {
            if let Some(i) = self.sources.class_at(self.file_index, &a) {
                let id = self.sources.classes()[i].id;
                last_class = Some(id);
                if let Some(b) = self.n.class_default_own(id) {
                    return Some((b, Target::Type(id)));
                }
                continue;
            }
            match a.kind() {
                LOCAL_VAR_DECL => {
                    let class = self.class_of(&a)?;
                    let unit = self.n.env.units.get(&class)?;
                    if let Some(var) = self.local(unit, &a, from.text_range())
                        && let Some(b) = self.n.local_default(&var.decl_annos)
                    {
                        return Some((b, Target::Local(var.name)));
                    }
                }
                FIELD_DECL => {
                    let class = self.class_of(&a)?;
                    let name = declarator_name_at(&a, from.text_range())?;
                    if let Some(b) = self.n.field_default(class, name) {
                        return Some((b, Target::Field(name)));
                    }
                }
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                    if let Some((class, name, desc)) = self.method_of(&a)
                        && let Some(b) = self.n.method_default_own(class, name, desc)
                    {
                        return Some((b, Target::Method(class, name, desc)));
                    }
                }
                COMPILATION_UNIT => {
                    let class = last_class?;
                    let b = self.n.package_default(class);
                    return (b != 0).then_some((b, Target::Package(class)));
                }
                _ => {}
            }
        }
        None
    }

    fn check(&mut self, decl: &SyntaxNode, bits: u32, from: &SyntaxNode) {
        let Some((enclosing, target)) = self.enclosing(from) else {
            return;
        };
        if enclosing != bits {
            return;
        }
        let Some(range) = self.annotation_range(decl) else {
            return;
        };
        let (key, arg): (MessageKey, String) = match target {
            Target::Type(c) => (
                em::REDUNDANT_NULL_DEFAULT_ANNOTATION_TYPE,
                self.type_name(c, true),
            ),
            Target::Method(c, name, desc) => (
                em::REDUNDANT_NULL_DEFAULT_ANNOTATION_METHOD,
                self.method_name(c, name, desc, !self.own_method(decl, c, name, desc)),
            ),
            Target::Field(name) => (
                em::REDUNDANT_NULL_DEFAULT_ANNOTATION_FIELD,
                name.as_str().to_string(),
            ),
            Target::Local(name) => (
                em::REDUNDANT_NULL_DEFAULT_ANNOTATION_LOCAL,
                name.as_str().to_string(),
            ),
            Target::Package(c) => (
                em::REDUNDANT_NULL_DEFAULT_ANNOTATION_PACKAGE,
                self.n
                    .model
                    .package_name(self.n.model.class_package(c))
                    .as_str()
                    .replace('/', "."),
            ),
        };
        self.out.push(
            Diagnostic::warning(key)
                .arg(arg)
                .at(Span::new(self.file, range)),
        );
    }

    fn type_name(&self, c: ClassId, generics: bool) -> String {
        let model = self.n.model;
        let Ok(info) = model.complete(c) else {
            return self.n.short_class_name(c);
        };
        let mut name = match info.nesting {
            merapi_model::Nesting::Member { outer } => format!(
                "{}.{}",
                self.type_name(outer, generics && !info.flags.contains(Flags::STATIC)),
                info.simple_name.as_str()
            ),
            _ => info.simple_name.as_str().to_string(),
        };
        if generics && !info.type_params.is_empty() {
            let vars: Vec<String> = info
                .type_params
                .iter()
                .filter_map(|v| model.type_var_info(*v).map(|i| i.name.as_str().to_string()))
                .collect();
            name = format!("{name}<{}>", vars.join(","));
        }
        name
    }

    fn own_method(&self, decl: &SyntaxNode, c: ClassId, name: Symbol, desc: Symbol) -> bool {
        decl.kind() == PARAMETER
            && decl
                .ancestors()
                .find(|a| {
                    matches!(
                        a.kind(),
                        METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL
                    )
                })
                .and_then(|m| self.method_of(&m))
                == Some((c, name, desc))
    }

    fn method_name(&self, c: ClassId, name: Symbol, desc: Symbol, resolved: bool) -> String {
        let n = self.n;
        let head = if name.as_str() == "<init>" {
            n.short_class_name(c)
        } else {
            name.as_str().to_string()
        };
        if !resolved {
            return format!("{head}()");
        }
        let Ok(info) = n.model.complete(c) else {
            return format!("{head}()");
        };
        let Some(m) = info
            .methods
            .iter()
            .find(|m| m.name == name && m.descriptor == desc)
        else {
            return format!("{head}()");
        };
        let params: Vec<String> = m
            .params
            .iter()
            .map(|t| n.render_plain(&n.from_type(t), true))
            .collect();
        format!("{head}({})", params.join(", "))
    }

    fn annotation_range(&self, decl: &SyntaxNode) -> Option<TextRange> {
        let modifiers = decl.children().find(|c| c.kind() == MODIFIERS)?;
        let a = modifiers
            .children()
            .filter(|c| c.kind() == ANNOTATION)
            .filter(|a| self.is_nnbd(a))
            .last()?;
        let name = a.children().find(|c| c.kind() == NAME)?;
        Some(TextRange::new(
            a.text_range().start(),
            name.text_range().end(),
        ))
    }

    fn is_nnbd(&self, a: &SyntaxNode) -> bool {
        super::nullbounds::annotation_class(self.n, self.sources, self.file_index, a)
            .is_some_and(|c| self.n.is_nnbd(c))
    }
}
