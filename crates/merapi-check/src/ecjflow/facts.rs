use merapi_diag::Diagnostic;
use merapi_model::{ClassId, Flags, PrimitiveType, Type};
use merapi_span::{FileId, Span, TextRange, TextSize};
use rustc_hash::{FxHashMap, FxHashSet};

use super::info::Var;
use super::nulls::{NKind, NONNULL, NType, Nulls};
use crate::ir::{
    BinaryOp, Block, ClassUnit, Expr, ExprKind, Initializer, InvokeKind, LocalVar, Operand, Stmt,
    StmtKind,
};
use crate::types::Types;
use crate::unused::Short;

#[derive(Clone, Debug)]
pub struct Local {
    pub var: Var,
    pub name: String,
    pub frame: u32,
    pub param: bool,
    pub pos: TextSize,
    pub resource: bool,
}

pub const CLOSEABLE: u8 = 1;
pub const RESOURCE_FREE: u8 = 2;
pub const WRAPPER: u8 = 4;

#[derive(Clone, Copy, Debug, Default)]
pub struct Call {
    pub is_static: bool,
    pub closing: bool,
    pub owning_receiver: bool,
    pub close_helper: usize,
    pub fluent: bool,
    pub fluent_missing: Option<(ClassId, Option<ClassId>)>,
    pub files: bool,
    pub declaring: Option<ClassId>,
}

#[derive(Default)]
pub struct Facts {
    pub booleans: FxHashMap<TextSize, bool>,
    pub constants: FxHashSet<TextSize>,
    pub locals: FxHashMap<TextSize, Local>,
    pub decls: FxHashMap<TextSize, Local>,
    pub unboxed: FxHashMap<TextSize, String>,
    pub boxed: FxHashSet<TextSize>,
    pub static_calls: FxHashSet<TextSize>,
    pub raises: FxHashMap<TextSize, Raise>,
    pub throw_raises: FxHashMap<TextSize, Raise>,
    pub unchecked_catches: FxHashSet<TextSize>,
    pub asserts: FxHashMap<TextSize, Vec<AssertKind>>,
    pub string_compounds: FxHashSet<TextSize>,
    pub static_fields: FxHashSet<TextSize>,
    pub field_owners: FxHashMap<TextSize, merapi_model::ClassId>,
    pub string_concats: FxHashSet<TextSize>,
    pub numeric_binaries: FxHashSet<TextSize>,
    pub float_compares: FxHashSet<TextSize>,
    pub primitive_compares: FxHashSet<TextSize>,
    pub frame_sizes: FxHashMap<u32, u32>,
    pub closeables: FxHashMap<TextSize, u8>,
    pub closeable_refs: FxHashMap<TextSize, u8>,
    pub null_typed: FxHashSet<TextSize>,
    pub silent_missing: FxHashMap<TextSize, ClassId>,
    missing_super: FxHashMap<ClassId, Option<ClassId>>,
    pub calls: FxHashMap<TextSize, Call>,
    pub owning_calls: FxHashMap<TextSize, (u8, Vec<u8>, u8)>,
    pub method_tags: FxHashMap<TextSize, u8>,
    pub lambda_tags: FxHashMap<TextSize, u8>,
    pub owning_params: FxHashSet<TextSize>,
    pub owning_simple: String,
    pub field_tags: FxHashMap<(TextSize, String), u8>,
    pub field_refs: FxHashMap<TextSize, (ClassId, String, u8)>,
    pub supers: FxHashMap<ClassId, Vec<ClassId>>,
    pub field_infos: Vec<Diagnostic>,
    pub closing_fields: FxHashMap<TextSize, Vec<(ClassId, String, TextRange)>>,
    pub lines: Vec<u32>,
    pub nulls: Option<Box<NullFacts>>,
}

#[derive(Default)]
pub struct NullFacts {
    pub exprs: FxHashMap<TextSize, NType>,
    pub calls: FxHashMap<TextSize, NullCall>,
    pub decls: FxHashMap<TextSize, NType>,
    pub returns: FxHashMap<TextSize, NType>,
    pub fields: FxHashMap<TextSize, NullField>,
    pub field_decls: FxHashMap<TextSize, NullField>,
    pub lambda_returns: FxHashMap<TextSize, NType>,
    pub functionals: FxHashMap<TextSize, (ClassId, merapi_span::Symbol, merapi_span::Symbol)>,
    pub method_refs: FxHashMap<TextSize, NullMethodRef>,
    pub array_initializers: FxHashMap<TextSize, NType>,
    pub cast_types: FxHashMap<TextSize, NType>,
}

pub struct NullMethodRef {
    pub owner: ClassId,
    pub name: merapi_span::Symbol,
    pub descriptor: merapi_span::Symbol,
    pub unbound: bool,
    pub receiver: Option<NType>,
    pub array_clone: Option<NType>,
}

pub struct NullCall {
    pub params: Vec<NType>,
    pub ret: NType,
    pub varargs: bool,
    pub decl_tag: u8,
    pub param_decl_tags: Vec<u8>,
    pub readable: String,
    pub legacy: Option<(String, String, bool)>,
    pub generic: bool,
    pub bound_problems: Vec<(String, String)>,
    pub poly: bool,
}

pub struct NullField {
    pub name: String,
    pub ty: NType,
    pub decl_tag: u8,
}

pub struct OwningNames<'a> {
    pub sources: &'a crate::enter::Sources,
    pub model: &'a merapi_model::Model,
    pub owning: &'a str,
    pub not_owning: &'a str,
    pub wrapper_cache: std::cell::RefCell<FxHashMap<ClassId, bool>>,
}

impl OwningNames<'_> {
    fn matches(name: &str, full: &str) -> bool {
        let name: String = name.chars().filter(|c| !c.is_whitespace()).collect();
        name == full || full.rsplit('.').next() == Some(name.as_str())
    }

    fn tags(&self, mods: Option<merapi_syntax::ast::Modifiers>) -> u8 {
        let mut tags = 0;
        if let Some(m) = mods {
            for a in m.annotations() {
                let Some(n) = a.name() else {
                    continue;
                };
                let t = n.text().to_string();
                if Self::matches(&t, self.owning) {
                    tags |= super::leak::TAG_OWNING;
                } else if Self::matches(&t, self.not_owning) {
                    tags |= super::leak::TAG_NOT_OWNING;
                }
            }
        }
        tags
    }

    fn tags_from_symbols(&self, names: &[merapi_span::Symbol]) -> u8 {
        let mut tags = 0;
        for name in names {
            let raw = name.as_str();
            let dotted = raw
                .strip_prefix('L')
                .and_then(|s| s.strip_suffix(';'))
                .map_or_else(|| raw.to_string(), |s| s.replace('/', "."));
            let simple = dotted.rsplit('.').next().unwrap_or(&dotted);
            if Self::matches(&dotted, self.owning) || Self::matches(simple, self.owning) {
                tags |= super::leak::TAG_OWNING;
            } else if Self::matches(&dotted, self.not_owning)
                || Self::matches(simple, self.not_owning)
            {
                tags |= super::leak::TAG_NOT_OWNING;
            }
        }
        tags
    }

    fn is_wrapper_class(&self, types: &Types<'_>, class: ClassId) -> bool {
        if let Some(v) = self.wrapper_cache.borrow().get(&class) {
            return *v;
        }
        let v = self.detect_wrapper_class(types, class);
        if self.model.complete(class).is_ok() {
            self.wrapper_cache.borrow_mut().insert(class, v);
        }
        v
    }

    fn detect_wrapper_class(&self, types: &Types<'_>, class: ClassId) -> bool {
        let Ok(info) = self.model.complete(class) else {
            return false;
        };
        if info.is_interface() {
            return false;
        }
        let auto = Type::class(types.syms.auto_closeable);
        if !types.is_subtype(&Type::class(class), &auto) {
            return false;
        }
        if self.class_tags(class) & super::leak::TAG_NOT_OWNING != 0 {
            return false;
        }
        let mut syntax_tags: FxHashMap<String, u8> = FxHashMap::default();
        for (_, owner, name, tags, _) in self.fields(class) {
            if owner == class {
                syntax_tags.insert(name, tags);
            }
        }
        let mut resource_fields = 0;
        for f in &info.fields {
            let tags = syntax_tags
                .get(f.name.as_str())
                .copied()
                .unwrap_or_else(|| self.tags_from_symbols(&f.annotation_types));
            if tags & super::leak::TAG_OWNING == 0 {
                continue;
            }
            let erased = types.erasure(&f.ty);
            if types.is_subtype(&erased, &auto) {
                resource_fields += 1;
            }
        }
        if resource_fields != 1 {
            return false;
        }
        let mut source_ctors: Vec<u8> = Vec::new();
        for m in self.members(class) {
            if m.kind() == merapi_syntax::SyntaxKind::CONSTRUCTOR_DECL {
                let (_, params, _) = self.decl_tags(&m);
                source_ctors.push(params.first().map_or(0, |p| p.1));
            }
        }
        let mut any_ctor = false;
        let mut ctor_idx = 0;
        for m in &info.methods {
            if !m.is_constructor() {
                continue;
            }
            let src_tags = source_ctors.get(ctor_idx).copied();
            ctor_idx += 1;
            if m.flags.contains(Flags::PRIVATE) || m.params.is_empty() {
                continue;
            }
            any_ctor = true;
            let erased = types.erasure(&m.params[0]);
            if !types.is_subtype(&erased, &auto) {
                return false;
            }
            let owning =
                m.parameter_annotation_types.first().is_some_and(|names| {
                    self.tags_from_symbols(names) & super::leak::TAG_OWNING != 0
                }) || src_tags.is_some_and(|t| t & super::leak::TAG_OWNING != 0)
                    || whitelist_for(types, class, 0) & WRAPPER != 0;
            if !owning {
                return false;
            }
        }
        any_ctor
    }

    fn return_owning_ann(
        &self,
        m: &merapi_syntax::SyntaxNode,
        name_start: TextSize,
    ) -> Option<merapi_syntax::SyntaxNode> {
        use merapi_syntax::SyntaxKind::*;
        for child in m.children() {
            if child.text_range().start() >= name_start {
                break;
            }
            if child.kind() == TYPE_PARAMETERS {
                continue;
            }
            if let Some(a) = child.children().find(|n| {
                n.kind() == ANNOTATION
                    && n.children()
                        .next()
                        .is_some_and(|c| Self::matches(&c.text().to_string(), self.owning))
            }) {
                return Some(a);
            }
        }
        None
    }

    fn exact_param_tags(
        &self,
        types: &Types<'_>,
        declaring: ClassId,
        name: &str,
        descriptor: &str,
    ) -> Option<(Vec<u8>, bool, bool)> {
        use merapi_syntax::SyntaxKind::*;
        use merapi_syntax::ast::{AstNode, MethodDecl};

        let model = self.model;
        let mid = model
            .methods_named(declaring, name)
            .ok()?
            .into_iter()
            .find(|m| {
                model
                    .method(*m)
                    .is_some_and(|i| i.descriptor.as_str() == descriptor)
            })?;
        let info = model.method(mid)?;
        let arity = info.params.len();
        let auto = Type::class(types.syms.auto_closeable);
        let closeable0 = info
            .params
            .first()
            .is_some_and(|p| types.is_subtype(&types.erasure(p), &auto));
        if self.sources.class_index(declaring).is_none() {
            return Some((
                (0..arity)
                    .map(|i| {
                        info.parameter_annotation_types
                            .get(i)
                            .map_or(0, |n| self.tags_from_symbols(n))
                    })
                    .collect(),
                closeable0,
                self.tags_from_symbols(&info.annotation_types) & super::leak::TAG_OWNING != 0,
            ));
        }
        let expected_all: Vec<String> = info
            .params
            .iter()
            .map(|p| simple_type_name(types, p))
            .collect();
        let mut cands: Vec<(Vec<u8>, Vec<String>, bool)> = Vec::new();
        for m in self.members(declaring) {
            let is_ctor = m.kind() == CONSTRUCTOR_DECL;
            let mname = if is_ctor {
                "<init>".to_string()
            } else {
                MethodDecl::cast(m.clone())
                    .and_then(|d| d.name())
                    .map(|t| t.text().to_string())
                    .unwrap_or_default()
            };
            if mname != name {
                continue;
            }
            let (_, params, _) = self.decl_tags(&m);
            if params.len() != arity {
                continue;
            }
            let tags: Vec<u8> = params.iter().map(|p| p.1).collect();
            let ret_owning = if is_ctor {
                false
            } else {
                MethodDecl::cast(m.clone())
                    .and_then(|d| d.name())
                    .is_some_and(|t| self.return_owning_ann(&m, t.text_range().start()).is_some())
            };
            let simple_all = syntax_param_simple_names(&m);
            cands.push((tags, simple_all, ret_owning));
        }
        if cands.len() == 1 {
            let (tags, _, ret) = cands.into_iter().next().unwrap();
            return Some((tags, closeable0, ret));
        }
        let filtered: Vec<(Vec<u8>, Vec<String>, bool)> = cands
            .into_iter()
            .filter(|(_, s, _)| *s == expected_all)
            .collect();
        if filtered.len() == 1 {
            let (tags, _, ret) = filtered.into_iter().next().unwrap();
            Some((tags, closeable0, ret))
        } else {
            None
        }
    }

    fn owning_field_infos(&self, types: &Types<'_>, unit: &ClassUnit) -> Vec<Diagnostic> {
        use merapi_syntax::SyntaxKind::*;
        use merapi_syntax::ast::{AstNode, EnumConstant, FieldDecl};

        use crate::ecj_messages as em;
        let mut out = Vec::new();
        let Some(index) = self.sources.class_index(unit.class) else {
            return out;
        };
        let Some(node) = self.sources.class_node(index) else {
            return out;
        };
        let Ok(info) = self.model.complete(unit.class) else {
            return out;
        };
        let simple = self.owning.rsplit('.').next().unwrap_or(self.owning);
        let class_closeable = types.is_subtype(
            &Type::class(unit.class),
            &Type::class(types.syms.auto_closeable),
        );
        let has_close = info
            .methods
            .iter()
            .any(|m| m.name.as_str() == "close" && m.params.is_empty());
        let mut first_owning: Option<TextRange> = None;
        for body in self.bodies(&node) {
            if body.kind() == ENUM_BODY {
                let bits = closeable_bits_for(types, Some(self), &Type::class(unit.class));
                if bits & CLOSEABLE != 0 && bits & RESOURCE_FREE == 0 {
                    for c in body.children().filter_map(EnumConstant::cast) {
                        if let Some(name_tok) = c.name() {
                            out.push(
                                Diagnostic::warning(em::STATIC_RESOURCE_FIELD)
                                    .at(Span::new(unit.file, name_tok.text_range())),
                            );
                        }
                    }
                }
            }
            for f in body.children().filter_map(FieldDecl::cast) {
                let tags = self.tags(f.modifiers());
                for d in f.declarators() {
                    let Some(name_tok) = d.name() else {
                        continue;
                    };
                    let Some(fi) = info
                        .fields
                        .iter()
                        .find(|fi| fi.name.as_str() == name_tok.text())
                    else {
                        continue;
                    };
                    let range = name_tok.text_range();
                    let is_static = fi.flags.contains(Flags::STATIC);
                    if !is_static
                        && first_owning.is_none()
                        && class_closeable
                        && tags & super::leak::TAG_OWNING != 0
                    {
                        first_owning = Some(range);
                    }
                    let bits = closeable_bits_for(types, Some(self), &fi.ty);
                    if bits & CLOSEABLE == 0 || bits & RESOURCE_FREE != 0 {
                        continue;
                    }
                    if is_static {
                        out.push(
                            Diagnostic::warning(em::STATIC_RESOURCE_FIELD)
                                .at(Span::new(unit.file, range)),
                        );
                        continue;
                    }
                    if tags == 0 {
                        out.push(
                            Diagnostic::warning(em::NOT_OWNING_RESOURCE_FIELD)
                                .arg(simple.to_string())
                                .at(Span::new(unit.file, range)),
                        );
                    } else if tags == super::leak::TAG_OWNING && !class_closeable {
                        out.push(
                            Diagnostic::warning(em::OWNING_FIELD_IN_NON_RESOURCE_CLASS)
                                .arg(simple.to_string())
                                .at(Span::new(unit.file, range)),
                        );
                    }
                }
            }
        }
        if let Some(range) = first_owning
            && !has_close
        {
            out.push(
                Diagnostic::warning(em::OWNING_FIELD_SHOULD_IMPLEMENT_CLOSE)
                    .arg(simple.to_string())
                    .at(Span::new(unit.file, range)),
            );
        }
        out
    }

    fn owning_override_infos(&self, types: &Types<'_>, unit: &ClassUnit) -> Vec<Diagnostic> {
        use merapi_syntax::SyntaxKind::*;
        use merapi_syntax::ast::{AstNode, MethodDecl, ParameterList};

        use crate::ecj_messages as em;

        let mut out = Vec::new();
        let Ok(myinfo) = self.model.complete(unit.class) else {
            return out;
        };
        let simple = self.owning.rsplit('.').next().unwrap_or(self.owning);
        let mut branches: Vec<Vec<ClassId>> = Vec::new();
        {
            let mut chain: Vec<ClassId> = Vec::new();
            let mut seen = FxHashSet::default();
            let mut cur = myinfo.superclass_id();
            while let Some(c) = cur {
                if !seen.insert(c) || chain.len() > 64 {
                    break;
                }
                chain.push(c);
                cur = self.model.complete(c).ok().and_then(|i| i.superclass_id());
            }
            branches.push(chain);
        }
        for iface in myinfo.interfaces.iter().filter_map(|t| t.class_id()) {
            let mut branch: Vec<ClassId> = vec![iface];
            let mut seen = FxHashSet::default();
            seen.insert(iface);
            let mut queue: Vec<ClassId> = vec![iface];
            let mut qi = 0;
            while qi < queue.len() {
                let c = queue[qi];
                qi += 1;
                if let Ok(info) = self.model.complete(c) {
                    for t in info.interfaces.iter().filter_map(|t| t.class_id()) {
                        if seen.insert(t) {
                            branch.push(t);
                            queue.push(t);
                        }
                    }
                }
            }
            branches.push(branch);
        }
        let owns = |tags: &[u8], closeable0: bool, declaring: ClassId, i: usize| {
            tags.get(i)
                .is_some_and(|t| t & super::leak::TAG_OWNING != 0)
                || (i == 0
                    && closeable0
                    && tags.iter().all(|t| *t == 0)
                    && (whitelist_for(types, declaring, 0) & WRAPPER != 0
                        || self.is_wrapper_class(types, declaring)))
        };
        fn params_desc(d: &str) -> &str {
            match d.find(')') {
                Some(p) => &d[..=p],
                None => d,
            }
        }
        for m in self.members(unit.class) {
            if m.kind() != METHOD_DECL {
                continue;
            }
            let Some(md) = MethodDecl::cast(m.clone()) else {
                continue;
            };
            let Some(name_tok) = md.name() else {
                continue;
            };
            let name = name_tok.text().to_string();
            let (mtags_all, params, _) = self.decl_tags(&m);
            let arity = params.len();
            let mut mine: Option<(Vec<u8>, bool, bool, String)> = None;
            let syntax_simple = syntax_param_simple_names(&m);
            if let Ok(ids) = self.model.methods_named(unit.class, &name) {
                for mid in ids {
                    let Some(mi) = self.model.method(mid) else {
                        continue;
                    };
                    if mi.params.len() != arity {
                        continue;
                    }
                    let expected: Vec<String> = mi
                        .params
                        .iter()
                        .map(|p| simple_type_name(types, p))
                        .collect();
                    if expected != syntax_simple {
                        continue;
                    }
                    if let Some(found) =
                        self.exact_param_tags(types, unit.class, &name, mi.descriptor.as_str())
                    {
                        mine = Some((
                            found.0,
                            found.1,
                            found.2 || mtags_all & super::leak::TAG_OWNING != 0,
                            mi.descriptor.to_string(),
                        ));
                        break;
                    }
                }
            }
            let Some((mtags, mclose0, mret, mdesc)) = mine else {
                continue;
            };
            let param_ranges: Vec<TextRange> = m
                .children()
                .find_map(ParameterList::cast)
                .map(|l| {
                    l.params()
                        .filter_map(|p| p.name())
                        .map(|t| t.text_range())
                        .collect()
                })
                .unwrap_or_default();
            let ret_ann = self.return_owning_ann(&m, name_tok.text_range().start());
            let header_span = {
                let mut end = name_tok.text_range().end();
                for c in m
                    .children()
                    .filter(|c| matches!(c.kind(), PARAMETER_LIST | THROWS_CLAUSE | DIMS))
                {
                    end = end.max(c.text_range().end());
                }
                TextRange::new(name_tok.text_range().start(), end)
            };
            let ret_span = ret_ann
                .as_ref()
                .map(|a| a.text_range())
                .unwrap_or(header_span);
            let my_static = md.modifiers().is_some_and(|mods| {
                mods.syntax()
                    .descendants_with_tokens()
                    .filter_map(|t| t.into_token())
                    .any(|t| t.kind() == STATIC_KW)
            });
            let mut checked_declaring: FxHashSet<ClassId> = FxHashSet::default();
            for branch in &branches {
                'branch: for anc in branch {
                    let Ok(ainfo) = self.model.complete(*anc) else {
                        continue;
                    };
                    let Some(im) = ainfo.methods.iter().find(|im| {
                        im.name.as_str() == name
                            && params_desc(im.descriptor.as_str()) == params_desc(&mdesc)
                            && !im.flags.contains(Flags::PRIVATE)
                            && (im.flags.contains(Flags::PUBLIC)
                                || im.flags.contains(Flags::PROTECTED)
                                || ainfo.package == myinfo.package)
                            && im.flags.contains(Flags::STATIC) == my_static
                    }) else {
                        continue;
                    };
                    if !checked_declaring.insert(*anc) {
                        break 'branch;
                    }
                    if !(im.flags.contains(Flags::ABSTRACT)
                        || im.flags.contains(Flags::PUBLIC)
                        || !myinfo.is_interface())
                    {
                        break 'branch;
                    }
                    let Some((itags, iclose0, iret)) =
                        self.exact_param_tags(types, *anc, &name, im.descriptor.as_str())
                    else {
                        break 'branch;
                    };
                    let inherited_ret = iret
                        || self
                            .lookup(*anc, &name, arity)
                            .is_some_and(|t| t.0 & super::leak::TAG_OWNING != 0);
                    for i in 0..mtags.len().min(itags.len()) {
                        if owns(&itags, iclose0, *anc, i)
                            && !owns(&mtags, mclose0, unit.class, i)
                            && let Some(range) = param_ranges.get(i)
                        {
                            out.push(
                                Diagnostic::warning(em::OVERRIDE_REDUCING_PARAM_OWNING)
                                    .arg(simple.to_string())
                                    .at(Span::new(unit.file, *range)),
                            );
                        }
                    }
                    if mret && !inherited_ret {
                        out.push(
                            Diagnostic::warning(em::OVERRIDE_ADDING_RETURN_OWNING)
                                .arg(simple.to_string())
                                .at(Span::new(unit.file, ret_span)),
                        );
                    }
                    break;
                }
            }
        }
        out
    }

    fn closing_method_fields(
        &self,
        types: &Types<'_>,
        unit: &ClassUnit,
    ) -> Vec<(TextSize, merapi_model::ClassId, String, TextRange)> {
        use merapi_syntax::SyntaxKind::*;
        use merapi_syntax::ast::AstNode;

        let mut out = Vec::new();
        let auto = Type::class(types.syms.auto_closeable);
        if !types.is_subtype(&Type::class(unit.class), &auto) {
            return out;
        }
        let mut fields: Vec<(merapi_model::ClassId, String)> = Vec::new();
        for (_, owner, name, tags, is_static) in self.fields(unit.class) {
            if is_static || tags & super::leak::TAG_OWNING == 0 {
                continue;
            }
            let ty = self.model.complete(owner).ok().and_then(|i| {
                i.fields
                    .iter()
                    .find(|f| f.name.as_str() == name.as_str())
                    .map(|f| f.ty.clone())
            });
            if let Some(ty) = ty {
                let bits = closeable_bits_for(types, Some(self), &ty);
                if bits & CLOSEABLE != 0 && bits & RESOURCE_FREE == 0 {
                    fields.push((owner, name));
                }
            }
        }
        if fields.is_empty() {
            return out;
        }
        for m in self.members(unit.class) {
            if m.kind() != METHOD_DECL {
                continue;
            }
            let Some(md) = merapi_syntax::ast::MethodDecl::cast(m.clone()) else {
                continue;
            };
            let Some(name_tok) = md.name() else {
                continue;
            };
            let (_, params, receiver) = self.decl_tags(&m);
            let is_close = name_tok.text() == "close" && params.is_empty();
            if !is_close && receiver & super::leak::TAG_OWNING == 0 {
                continue;
            }
            let range = name_tok.text_range();
            let mut end = range.end();
            for c in m.children().filter(|c| {
                matches!(
                    c.kind(),
                    merapi_syntax::SyntaxKind::PARAMETER_LIST
                        | merapi_syntax::SyntaxKind::THROWS_CLAUSE
                        | merapi_syntax::SyntaxKind::DIMS
                )
            }) {
                end = end.max(c.text_range().end());
            }
            let range = TextRange::new(range.start(), end);
            for (owner, name) in &fields {
                out.push((range.start(), *owner, name.clone(), range));
            }
        }
        out
    }

    fn decl_tags(&self, decl: &merapi_syntax::SyntaxNode) -> (u8, Vec<(TextSize, u8)>, u8) {
        use merapi_syntax::ast::{AstNode, Modifiers, Parameter, ParameterList};
        let mods = decl.children().find_map(Modifiers::cast);
        let list = decl.children().find_map(ParameterList::cast);
        let receiver = list.as_ref().and_then(|l| l.receiver()).map_or(0, |r| {
            self.tags(r.syntax().children().find_map(Modifiers::cast))
        });
        let params = list
            .map(|l| {
                l.params()
                    .map(|p: Parameter| {
                        let pos = p
                            .name()
                            .map_or(p.syntax().text_range().start(), |n| n.text_range().start());
                        (pos, self.tags(p.modifiers()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        (self.tags(mods), params, receiver)
    }

    fn bodies(&self, node: &merapi_syntax::SyntaxNode) -> Vec<merapi_syntax::SyntaxNode> {
        use merapi_syntax::SyntaxKind::*;
        if matches!(node.kind(), CLASS_BODY | ENUM_BODY) {
            return vec![node.clone()];
        }
        node.children()
            .filter(|c| matches!(c.kind(), CLASS_BODY | ENUM_BODY))
            .collect()
    }

    fn members(&self, class: merapi_model::ClassId) -> Vec<merapi_syntax::SyntaxNode> {
        use merapi_syntax::SyntaxKind::*;
        let Some(index) = self.sources.class_index(class) else {
            return Vec::new();
        };
        let Some(node) = self.sources.class_node(index) else {
            return Vec::new();
        };
        self.bodies(&node)
            .into_iter()
            .flat_map(|b| b.children().collect::<Vec<_>>())
            .filter(|m| matches!(m.kind(), METHOD_DECL | CONSTRUCTOR_DECL))
            .collect()
    }

    fn class_tags(&self, class: merapi_model::ClassId) -> u8 {
        use merapi_syntax::ast::{AstNode, Modifiers};
        if let Some(index) = self.sources.class_index(class)
            && let Some(node) = self.sources.class_node(index)
        {
            return self.tags(node.children().find_map(Modifiers::cast));
        }
        match self.model.complete(class) {
            Ok(info) => self.tags_from_symbols(&info.annotation_types),
            Err(_) => 0,
        }
    }

    fn fields(
        &self,
        class: merapi_model::ClassId,
    ) -> Vec<(TextSize, merapi_model::ClassId, String, u8, bool)> {
        use merapi_syntax::SyntaxKind::*;
        use merapi_syntax::ast::{AstNode, FieldDecl};
        let Some(index) = self.sources.class_index(class) else {
            return Vec::new();
        };
        let Some(node) = self.sources.class_node(index) else {
            return Vec::new();
        };
        let body_start = self
            .bodies(&node)
            .first()
            .map(|b| b.text_range().start())
            .unwrap_or_else(|| node.text_range().start());
        let mut out = Vec::new();
        let mut seen = rustc_hash::FxHashSet::default();
        let mut cur = Some(class);
        while let Some(c) = cur {
            if !seen.insert(c) {
                break;
            }
            if let Some(idx) = self.sources.class_index(c)
                && let Some(n) = self.sources.class_node(idx)
            {
                for body in self.bodies(&n) {
                    for f in body.children().filter_map(FieldDecl::cast) {
                        let tags = self.tags(f.modifiers());
                        let is_static = f.modifiers().is_some_and(|m| {
                            m.syntax()
                                .descendants_with_tokens()
                                .filter_map(|t| t.into_token())
                                .any(|t| t.kind() == STATIC_KW)
                        });
                        for d in f.declarators() {
                            if let Some(name) = d.name() {
                                out.push((body_start, c, name.text().to_string(), tags, is_static));
                            }
                        }
                    }
                }
            } else if let Ok(info) = self.model.complete(c) {
                for f in &info.fields {
                    out.push((
                        body_start,
                        c,
                        f.name.to_string(),
                        self.tags_from_symbols(&f.annotation_types),
                        f.flags.contains(Flags::STATIC),
                    ));
                }
            }
            cur = self.model.superclass(c).ok().flatten();
        }
        out
    }

    fn field_tags(&self, class: merapi_model::ClassId, name: &str) -> Option<u8> {
        use merapi_syntax::ast::{AstNode, FieldDecl};
        if let Some(idx) = self.sources.class_index(class)
            && let Some(node) = self.sources.class_node(idx)
        {
            for body in self.bodies(&node) {
                for f in body.children().filter_map(FieldDecl::cast) {
                    if f.declarators()
                        .filter_map(|d| d.name())
                        .any(|n| n.text() == name)
                    {
                        return Some(self.tags(f.modifiers()));
                    }
                }
            }
            return None;
        }
        self.model
            .complete(class)
            .ok()?
            .fields
            .iter()
            .find(|f| f.name.as_str() == name)
            .map(|f| self.tags_from_symbols(&f.annotation_types))
    }

    fn lookup(
        &self,
        class: merapi_model::ClassId,
        name: &str,
        count: usize,
    ) -> Option<(u8, Vec<u8>, u8)> {
        use merapi_syntax::SyntaxKind::*;
        use merapi_syntax::ast::{AstNode, MethodDecl};
        for m in self.members(class) {
            let matches_name = if name == "<init>" {
                m.kind() == CONSTRUCTOR_DECL
            } else {
                m.kind() == METHOD_DECL
                    && MethodDecl::cast(m.clone())
                        .and_then(|d| d.name())
                        .is_some_and(|n| n.text() == name)
            };
            if !matches_name {
                continue;
            }
            let (tags, params, receiver) = self.decl_tags(&m);
            if params.len() == count {
                return Some((tags, params.into_iter().map(|(_, t)| t).collect(), receiver));
            }
        }
        if self.sources.class_index(class).is_none()
            && let Ok(info) = self.model.complete(class)
        {
            for m in &info.methods {
                let matches_name = if name == "<init>" {
                    m.is_constructor()
                } else {
                    m.name.as_str() == name
                };
                if matches_name && m.params.len() == count {
                    let params = (0..count)
                        .map(|i| {
                            m.parameter_annotation_types
                                .get(i)
                                .map_or(0, |names| self.tags_from_symbols(names))
                        })
                        .collect();
                    return Some((
                        self.tags_from_symbols(&m.annotation_types),
                        params,
                        self.tags_from_symbols(&m.receiver_annotation_types),
                    ));
                }
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssertKind {
    None,
    True,
    False,
    Null,
    NonNull,
    ArgNonNullIfTrue,
    ArgNonNullIfTrueNegatable,
    ArgNullIfTrue,
}

#[derive(Clone, Debug, Default)]
pub struct Raise {
    pub handlers: Vec<(TextSize, Vec<usize>)>,
    pub caught: bool,
}

struct TryFrame {
    key: TextSize,
    catches: Vec<Vec<Type>>,
}

fn compared_field(e: &Expr) -> Option<(TextSize, &crate::ir::MemberRef)> {
    match &e.kind {
        ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => Some((e.pos, field)),
        ExprKind::CheckCast(e)
        | ExprKind::NullCheck(e)
        | ExprKind::Convert { expr: e, .. }
        | ExprKind::Box { expr: e, .. }
        | ExprKind::Unbox { expr: e, .. }
        | ExprKind::Let { expr: e, .. }
        | ExprKind::Seq { then: e, .. }
        | ExprKind::Assign { target: e, .. }
        | ExprKind::IncDec { target: e, .. } => compared_field(e),
        _ => None,
    }
}

struct Collect<'a> {
    facts: &'a mut Facts,
    locals: &'a [LocalVar],
    frame: u32,
    frames: &'a FxHashMap<u32, &'a [LocalVar]>,
    short: Short<'a>,
    types: &'a Types<'a>,
    tries: Vec<TryFrame>,
    leak: bool,
    owning: Option<&'a OwningNames<'a>>,
    nulls: Option<&'a Nulls<'a>>,
    null_bits: u32,
    null_targets: std::cell::RefCell<FxHashMap<TextSize, NType>>,
    null_lowers: std::cell::RefCell<FxHashMap<TextSize, (Vec<NType>, bool)>>,
    null_bound_problems: std::cell::RefCell<FxHashMap<TextSize, Vec<(String, String)>>>,
    null_return: Option<NType>,
    null_yield: Option<NType>,
    class: ClassId,
}

fn is_base(t: &Type) -> bool {
    matches!(t, Type::Primitive(_))
}

fn syntax_param_simple_names(m: &merapi_syntax::SyntaxNode) -> Vec<String> {
    use merapi_syntax::ast::{AstNode, ParameterList};
    m.children()
        .find_map(ParameterList::cast)
        .map(|l| {
            l.params()
                .map(|p| {
                    let Some(name_tok) = p.name() else {
                        return String::new();
                    };
                    let node = p.syntax();
                    let cut = u32::from(name_tok.text_range().start() - node.text_range().start())
                        as usize;
                    let full = node.text().to_string();
                    let ty_text = full.get(..cut).unwrap_or_default();
                    let mut last = "";
                    for t in ty_text.split_whitespace() {
                        if !t.starts_with('@') {
                            last = t;
                        }
                    }
                    let last = last.trim_end_matches('>');
                    let simple = last.rsplit('.').next().unwrap_or_default();
                    if last.ends_with("[]") || last.ends_with("...") {
                        format!(
                            "{}[]",
                            simple.trim_end_matches("[]").trim_end_matches("...")
                        )
                    } else {
                        simple.to_string()
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn simple_type_name(types: &Types<'_>, t: &Type) -> String {
    let erased = types.erasure(t);
    match erased {
        Type::Primitive(p) => match p {
            PrimitiveType::Boolean => "boolean",
            PrimitiveType::Byte => "byte",
            PrimitiveType::Char => "char",
            PrimitiveType::Short => "short",
            PrimitiveType::Int => "int",
            PrimitiveType::Long => "long",
            PrimitiveType::Float => "float",
            PrimitiveType::Double => "double",
        }
        .to_string(),
        Type::Array(inner) => format!("{}[]", simple_type_name(types, &inner)),
        other => match other.class_id() {
            Some(c) => types
                .model
                .class_name(c)
                .as_str()
                .replace('/', ".")
                .rsplit(['.', '$'])
                .next()
                .unwrap_or_default()
                .to_string(),
            None => String::new(),
        },
    }
}

fn closeable_bits_for(types: &Types<'_>, owning: Option<&OwningNames<'_>>, t: &Type) -> u8 {
    if matches!(t, Type::Null | Type::Primitive(_) | Type::Array(_)) {
        return 0;
    }
    let auto = Type::class(types.syms.auto_closeable);
    let erased = types.erasure(t);
    if !types.is_subtype(&erased, &auto) {
        return 0;
    }
    match (t, erased.class_id()) {
        (Type::Class(_), Some(c))
            if owning.is_some_and(|o| o.class_tags(c) & super::leak::TAG_NOT_OWNING != 0) =>
        {
            CLOSEABLE | RESOURCE_FREE
        }
        (Type::Class(_), Some(c)) => {
            let white = whitelist_for(types, c, 0);
            let white = if white == 0 && owning.is_some_and(|o| o.is_wrapper_class(types, c)) {
                WRAPPER
            } else {
                white
            };
            CLOSEABLE | white
        }
        _ => CLOSEABLE,
    }
}

fn whitelist_for(types: &Types<'_>, c: merapi_model::ClassId, depth: u32) -> u8 {
    let model = types.model;
    let name = model.class_name(c).as_str().replace('/', ".");
    let Ok(info) = model.complete(c) else {
        return 0;
    };
    if info.is_interface() {
        return match name.as_str() {
            "java.util.stream.Stream"
            | "java.util.stream.DoubleStream"
            | "java.util.stream.LongStream"
            | "java.util.stream.IntStream" => RESOURCE_FREE,
            _ => 0,
        };
    }
    let parts: Vec<&str> = name.split('.').collect();
    match parts.as_slice() {
        ["java", "io", simple] => {
            if matches!(
                *simple,
                "BufferedInputStream"
                    | "BufferedOutputStream"
                    | "BufferedReader"
                    | "BufferedWriter"
                    | "InputStreamReader"
                    | "PrintWriter"
                    | "LineNumberReader"
                    | "DataInputStream"
                    | "DataOutputStream"
                    | "ObjectInputStream"
                    | "ObjectOutputStream"
                    | "FilterInputStream"
                    | "FilterOutputStream"
                    | "PushbackInputStream"
                    | "SequenceInputStream"
                    | "PrintStream"
                    | "PushbackReader"
                    | "OutputStreamWriter"
            ) {
                return WRAPPER;
            }
            if matches!(
                *simple,
                "StringReader"
                    | "StringWriter"
                    | "ByteArrayInputStream"
                    | "ByteArrayOutputStream"
                    | "CharArrayReader"
                    | "CharArrayWriter"
                    | "StringBufferInputStream"
            ) {
                return RESOURCE_FREE;
            }
        }
        ["java", "util", "zip", simple] => {
            if matches!(
                *simple,
                "GZIPInputStream"
                    | "InflaterInputStream"
                    | "DeflaterInputStream"
                    | "CheckedInputStream"
                    | "ZipInputStream"
                    | "JarInputStream"
                    | "GZIPOutputStream"
                    | "InflaterOutputStream"
                    | "DeflaterOutputStream"
                    | "CheckedOutputStream"
                    | "ZipOutputStream"
                    | "JarOutputStream"
            ) {
                return WRAPPER;
            }
        }
        ["one", "util", "streamex", simple] => {
            if matches!(
                *simple,
                "StreamEx" | "IntStreamEx" | "DoubleStreamEx" | "LongStreamEx" | "EntryStream"
            ) {
                return RESOURCE_FREE;
            }
        }
        _ => {}
    }
    if matches!(
        name.as_str(),
        "java.security.DigestInputStream"
            | "java.security.DigestOutputStream"
            | "java.beans.XMLEncoder"
            | "java.beans.XMLDecoder"
            | "javax.sound.sampled.AudioInputStream"
    ) {
        return WRAPPER;
    }
    let Some(sup) = info.superclass_id() else {
        return 0;
    };
    if sup == types.syms.object || depth > 32 {
        return 0;
    }
    if info
        .methods
        .iter()
        .any(|m| m.name.as_str() == "close" && m.params.is_empty())
    {
        return 0;
    }
    whitelist_for(types, sup, depth + 1)
}

impl Collect<'_> {
    fn local(&self, id: u32) -> Option<Local> {
        self.frame_local(self.frame, self.locals, id)
    }

    fn frame_local(&self, frame: u32, locals: &[LocalVar], id: u32) -> Option<Local> {
        let l = locals.get(id as usize)?;
        Some(Local {
            var: Var {
                slot: id,
                base: is_base(&l.ty),
                constant: false,
            },
            name: l.name.to_string(),
            frame,
            param: matches!(l.kind, crate::ir::VarKind::Param),
            pos: l.pos,
            resource: matches!(l.kind, crate::ir::VarKind::Resource),
        })
    }

    fn raise(&self, raised: &[Type]) -> Option<Raise> {
        if raised.is_empty() {
            return None;
        }
        let mut remaining: Vec<Option<&Type>> = raised.iter().map(Some).collect();
        let mut out = Raise::default();
        for frame in self.tries.iter().rev() {
            let mut recorded = Vec::new();
            let mut caught = vec![false; remaining.len()];
            for (ci, alts) in frame.catches.iter().enumerate() {
                for c in alts {
                    for (ri, r) in remaining.iter().enumerate() {
                        let Some(r) = r else { continue };
                        if self.types.is_subtype(r, c) {
                            recorded.push(ci);
                            caught[ri] = true;
                        } else if self.types.is_subtype(c, r) {
                            recorded.push(ci);
                        }
                    }
                }
            }
            for (ri, c) in caught.iter().enumerate() {
                if *c {
                    remaining[ri] = None;
                }
            }
            out.handlers.push((frame.key, recorded));
            if remaining.iter().all(|r| r.is_none()) {
                out.caught = true;
                break;
            }
        }
        Some(out)
    }

    fn assert_kind(
        &self,
        method: &crate::ir::MemberRef,
        index: usize,
        param: Option<&Type>,
        arg: &Expr,
    ) -> AssertKind {
        let Some(param) = param else {
            return AssertKind::None;
        };
        let owner = self.types.model.class_name(method.owner);
        let owner = owner.as_str().replace('.', "/");
        let name = method.name.as_str();
        let boolean = matches!(param, Type::Primitive(PrimitiveType::Boolean));
        let object = param.class_id() == Some(self.types.syms.object);
        let declared = || {
            let info = self.types.model.complete(method.owner).ok()?;
            let same = |m: &&merapi_model::MethodInfo| {
                m.name == method.name && m.descriptor == method.descriptor
            };
            info.methods.iter().find(same)?.params.get(index).cloned()
        };
        let tvar = || matches!(declared(), Some(Type::TypeVar(_)));
        let local = matches!(arg.kind, ExprKind::Local(_));
        match owner.as_str() {
            "org/eclipse/core/runtime/Assert" => {
                if boolean {
                    return AssertKind::True;
                }
                if object && name == "isNotNull" {
                    return AssertKind::NonNull;
                }
            }
            "junit/framework/Assert" | "org/junit/Assert" | "org/junit/jupiter/api/Assertions" => {
                if boolean {
                    if name == "assertTrue" {
                        return AssertKind::True;
                    }
                    if name == "assertFalse" {
                        return AssertKind::False;
                    }
                } else if object {
                    if name == "assertNotNull" {
                        return AssertKind::NonNull;
                    }
                    if name == "assertNull" {
                        return AssertKind::Null;
                    }
                }
            }
            "org/apache/commons/lang/Validate" => {
                if boolean {
                    if name == "isTrue" {
                        return AssertKind::True;
                    }
                } else if object && name == "notNull" {
                    return AssertKind::NonNull;
                }
            }
            "org/apache/commons/lang3/Validate" => {
                if boolean {
                    if name == "isTrue" {
                        return AssertKind::True;
                    }
                } else if name == "notNull" && tvar() {
                    return AssertKind::NonNull;
                }
            }
            "com/google/common/base/Preconditions" => {
                if boolean {
                    if name == "checkArgument" || name == "checkState" {
                        return AssertKind::True;
                    }
                } else if name == "checkNotNull" && tvar() {
                    return AssertKind::NonNull;
                }
            }
            "java/util/Objects" => {
                if name == "requireNonNull" && tvar() {
                    return AssertKind::NonNull;
                }
                if local {
                    if name == "nonNull" {
                        return AssertKind::ArgNonNullIfTrueNegatable;
                    }
                    if name == "isNull" {
                        return AssertKind::ArgNullIfTrue;
                    }
                }
            }
            "java/lang/Class" if name == "isInstance" && local => {
                return AssertKind::ArgNonNullIfTrue;
            }
            _ => {}
        }
        AssertKind::None
    }

    fn leak_facts(&mut self, e: &Expr) {
        if matches!(e.ty, Type::Null) {
            self.facts.null_typed.insert(e.pos);
        }
        if matches!(e.kind, ExprKind::MethodRef(_)) {
            let bits = self.closeable_bits(&e.ty);
            self.facts.closeable_refs.insert(e.pos, bits);
            return;
        }
        let new_class = match &e.kind {
            ExprKind::New { class, .. } => Some(*class),
            _ => None,
        };
        if let Some(class) = new_class {
            let bits = self.closeable_bits(&Type::class(class));
            self.facts.closeables.insert(e.pos, bits);
        } else if !self.facts.closeables.contains_key(&e.pos) {
            let bits = self.closeable_bits(&e.ty);
            self.facts.closeables.insert(e.pos, bits);
        }
        if let Some(class) = new_class.or_else(|| e.ty.class_id())
            && crate::enter::is_binary_class(self.types.model, class)
        {
            let model = self.types.model;
            let missing =
                *self.facts.missing_super.entry(class).or_insert_with(|| {
                    crate::enter::ecj_superclass_missing(model, class).map(|m| m.0)
                });
            if let Some(missing) = missing {
                self.facts.silent_missing.insert(e.pos, missing);
            }
        }
        if let Some(o) = self.owning
            && let ExprKind::New {
                class, args, ctor, ..
            } = &e.kind
            && let Some(mut tags) = o.lookup(*class, "<init>", args.len())
        {
            self.wrapper_param0(*class, "<init>", ctor.descriptor.as_str(), &mut tags);
            self.facts.owning_calls.insert(e.pos, tags);
        }
        if let ExprKind::Invoke {
            kind, method, args, ..
        } = &e.kind
        {
            let model = self.types.model;
            let name = method.name.as_str();
            let declaring = model
                .methods_named(method.owner, name)
                .ok()
                .and_then(|ms| {
                    ms.into_iter().find(|m| {
                        model
                            .method(*m)
                            .is_some_and(|i| i.descriptor == method.descriptor)
                    })
                })
                .map_or(method.owner, |m| m.class);
            let owner = model.class_name(declaring).as_str().replace('/', ".");
            let is_static = matches!(kind, InvokeKind::Static);
            let auto = Type::class(self.types.syms.auto_closeable);
            let closing = !is_static
                && name == "close"
                && method.descriptor.as_str().starts_with("()")
                && self.types.is_subtype(&Type::class(declaring), &auto);
            let helper = match (owner.as_str(), name) {
                ("com.google.common.io.Closeables", "closeQuietly" | "close")
                | ("org.apache.commons.io.IOUtils", "closeQuietly")
                | (
                    "org.apache.commons.dbutils.DbUtils",
                    "close"
                    | "commitAndClose"
                    | "commitAndCloseQuietly"
                    | "rollbackAndClose"
                    | "rollbackAndCloseQuietly",
                ) => 1,
                ("org.apache.commons.dbutils.DbUtils", "closeQuietly") => 3,
                _ => 0,
            };
            let close_helper = if is_static
                && args
                    .first()
                    .is_some_and(|a| self.closeable_bits(&a.ty) != 0)
            {
                helper
            } else {
                0
            };
            let mut owning_receiver = false;
            if let Some(o) = self.owning
                && let Some(mut tags) = o.lookup(declaring, name, args.len())
            {
                self.wrapper_param0(declaring, name, method.descriptor.as_str(), &mut tags);
                owning_receiver = tags.2 & super::leak::TAG_OWNING != 0
                    && self.types.is_subtype(&Type::class(declaring), &auto);
                self.facts.owning_calls.insert(e.pos, tags);
            }
            let fluent = !is_static && self.fluent(declaring, &e.ty);
            let fluent_missing = if is_static {
                None
            } else {
                self.fluent_missing(declaring, &e.ty)
                    .filter(|(missing, _)| !self.signature_mentions(declaring, name, *missing))
            };
            self.facts.calls.insert(
                e.pos,
                Call {
                    is_static,
                    closing,
                    owning_receiver,
                    close_helper,
                    fluent,
                    fluent_missing,
                    files: owner == "java.nio.file.Files",
                    declaring: Some(declaring),
                },
            );
        }
    }

    fn fluent(&self, owner: merapi_model::ClassId, ret: &Type) -> bool {
        let Some(ret) = ret.class_id() else {
            return false;
        };
        let model = self.types.model;
        let mut current = Some(owner);
        let mut guard = 0;
        while let Some(c) = current {
            if c == ret {
                let name = model.class_name(c).as_str().replace('/', ".");
                return matches!(
                    name.as_str(),
                    "java.io.CharArrayWriter"
                        | "java.io.Console"
                        | "java.io.PrintStream"
                        | "java.io.PrintWriter"
                        | "java.io.StringWriter"
                        | "java.io.Writer"
                        | "java.nio.channels.AsynchronousFileChannel"
                        | "java.nio.channels.AsynchronousServerSocketChannel"
                        | "java.nio.channels.FileChannel"
                        | "java.nio.channels.NetworkChannel"
                        | "java.nio.channels.SeekableByteChannel"
                        | "java.nio.channels.SelectableChannel"
                        | "java.nio.channels.Selector"
                        | "java.nio.channels.ServerSocketChannel"
                        | "java.util.Formatter"
                        | "java.util.Scanner"
                );
            }
            guard += 1;
            if guard > 64 {
                break;
            }
            current = model.superclass(c).ok().flatten();
        }
        false
    }

    fn signature_mentions(&self, owner: ClassId, name: &str, missing: ClassId) -> bool {
        let model = self.types.model;
        let methods = model.methods_named(owner, name).unwrap_or_default();
        methods.into_iter().any(|m| {
            model.method(m).is_some_and(|i| {
                let mut types = i.params.iter().chain(std::iter::once(&i.ret));
                types.any(|t| t.class_id() == Some(missing))
            })
        })
    }

    fn fluent_missing(
        &self,
        owner: merapi_model::ClassId,
        ret: &Type,
    ) -> Option<(merapi_model::ClassId, Option<merapi_model::ClassId>)> {
        let model = self.types.model;
        if !crate::enter::is_binary_class(model, owner) {
            return None;
        }
        let ret = ret.class_id();
        let mut seen = rustc_hash::FxHashSet::default();
        let mut current = owner;
        while seen.insert(current) && Some(current) != ret {
            let sup = model.complete(current).ok()?.superclass_id()?;
            if crate::enter::is_unresolved_class(model, sup) {
                return Some((sup, (current == owner).then_some(current)));
            }
            current = sup;
        }
        None
    }

    fn closeable_bits(&self, t: &Type) -> u8 {
        closeable_bits_for(self.types, self.owning, t)
    }

    fn wrapper_param0(
        &self,
        declaring: ClassId,
        name: &str,
        descriptor: &str,
        tags: &mut (u8, Vec<u8>, u8),
    ) {
        if tags.1.is_empty() {
            return;
        }
        let Some(o) = self.owning else {
            return;
        };
        if whitelist_for(self.types, declaring, 0) & WRAPPER == 0
            && !o.is_wrapper_class(self.types, declaring)
        {
            return;
        }
        let Some((exact, closeable0, _)) =
            o.exact_param_tags(self.types, declaring, name, descriptor)
        else {
            return;
        };
        if !closeable0 || !exact.iter().all(|t| *t == 0) {
            return;
        }
        tags.1[0] = super::leak::TAG_OWNING;
    }

    fn unchecked(&self, t: &Type) -> bool {
        let syms = self.types.syms;
        if let Some(c) = t.class_id()
            && (c == syms.exception || c == syms.throwable || c == syms.object)
        {
            return true;
        }
        self.types
            .is_subtype(t, &Type::class(syms.runtime_exception))
            || self.types.is_subtype(t, &Type::class(syms.error))
    }

    fn try_stmt(&mut self, t: &crate::ir::TryStmt) {
        let frame = t.catches.first().map(|c| TryFrame {
            key: self.locals.get(c.param.0 as usize).map_or(c.pos, |l| l.pos),
            catches: t
                .catches
                .iter()
                .map(|c| c.types.iter().map(|(t, _)| t.clone()).collect())
                .collect(),
        });
        for c in &t.catches {
            if c.types.iter().any(|(ty, _)| self.unchecked(ty))
                && let Some(l) = self.locals.get(c.param.0 as usize)
            {
                self.facts.unchecked_catches.insert(l.pos);
            }
        }
        let pushed = frame.is_some();
        if let Some(f) = frame {
            self.tries.push(f);
        }
        for r in &t.resources {
            self.expr(&r.init);
        }
        self.block(&t.body);
        if pushed {
            self.tries.pop();
        }
        for c in &t.catches {
            self.block(&c.body);
        }
        if let Some(f) = &t.finalizer {
            self.block(f);
        }
    }

    fn declare_all(&mut self) {
        if let Some(n) = self.nulls {
            let bits = self.null_bits;
            let nf = self.facts.nulls.get_or_insert_with(Default::default);
            for l in self.locals.iter().filter(|l| !l.synthetic) {
                nf.decls
                    .entry(l.pos)
                    .or_insert_with(|| n.local_type(&l.ty, &l.annos, &l.decl_annos, bits));
            }
        }
        for (i, l) in self.locals.iter().enumerate() {
            if l.synthetic {
                continue;
            }
            if let Some(local) = self.local(i as u32) {
                self.facts.decls.entry(l.pos).or_insert(local);
            }
        }
    }

    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        if let Some(n) = self.nulls {
            match &s.kind {
                StmtKind::Local {
                    local,
                    init: Some(init),
                } if !self
                    .locals
                    .get(local.0 as usize)
                    .is_none_or(|l| l.synthetic) =>
                {
                    if !n.type_use {
                        let target = self.null_local(self.frame, local.0);
                        self.null_targets.get_mut().insert(init.pos, target);
                    } else if self.local_is_var(local.0) {
                        let ty = self.ntype(init);
                        let pos = self.locals[local.0 as usize].pos;
                        let nf = self.facts.nulls.get_or_insert_with(Default::default);
                        nf.decls.insert(pos, ty);
                    } else {
                        let target = self.null_local(self.frame, local.0);
                        self.null_targets.get_mut().insert(init.pos, target);
                        if let ExprKind::ArrayLiteral { .. } = init.kind
                            && let Some(l) = self.locals.get(local.0 as usize)
                        {
                            let explicit = n.local_explicit_type(&l.ty, &l.annos, &l.decl_annos);
                            let nf = self.facts.nulls.get_or_insert_with(Default::default);
                            nf.array_initializers.insert(init.pos, explicit);
                        }
                    }
                }
                StmtKind::Return(Some(e)) => {
                    if let Some(r) = self.null_return.clone() {
                        self.null_targets.get_mut().insert(e.pos, r);
                    }
                }
                StmtKind::Yield { value, .. } => {
                    if let Some(r) = self.null_yield.clone() {
                        self.null_targets.get_mut().insert(value.pos, r);
                    }
                }
                _ => {}
            }
        }
        self.stmt_inner(s);
    }

    fn stmt_inner(&mut self, s: &Stmt) {
        if let StmtKind::Try(t) = &s.kind {
            self.try_stmt(t);
            return;
        }
        if let StmtKind::Throw(e) = &s.kind
            && let Some(r) = self.raise(std::slice::from_ref(&e.ty))
        {
            self.facts.throw_raises.insert(e.pos, r);
        }
        if let Some(n) = self.nulls
            && let StmtKind::Local {
                local,
                init: Some(init),
            } = &s.kind
            && let Some(d) = self
                .locals
                .get(local.0 as usize)
                .and_then(|l| n.local_default(&l.decl_annos))
        {
            let saved = self.null_bits;
            self.null_bits = d;
            self.expr(init);
            self.null_bits = saved;
            return;
        }
        let mut exprs = Vec::new();
        let mut stmts = Vec::new();
        s.for_each_part(&mut |e| exprs.push(e), &mut |s| stmts.push(s));
        for e in exprs {
            self.expr(e);
        }
        for s in stmts {
            self.stmt(s);
        }
    }

    fn declaring_class(&self, field: &crate::ir::MemberRef) -> merapi_model::ClassId {
        let model = self.types.model;
        let mut seen = FxHashSet::default();
        let mut current = Some(field.owner);
        while let Some(c) = current.filter(|c| seen.insert(*c)) {
            let declares = model.complete(c).is_ok_and(|info| {
                info.fields.iter().any(|f| {
                    f.name.as_str() == field.name.as_str()
                        && f.descriptor.as_str() == field.descriptor.as_str()
                })
            });
            if declares {
                return c;
            }
            current = model.superclass(c).ok().flatten();
        }
        field.owner
    }

    fn compared(&mut self, lhs: &Expr, rhs: &Expr) {
        if let (Some(l), Some(r)) = (compared_field(lhs), compared_field(rhs))
            && l.1.name == r.1.name
        {
            for (pos, field) in [l, r] {
                let owner = self.declaring_class(field);
                self.facts.field_owners.insert(pos, owner);
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        if self.leak {
            self.leak_facts(e);
        }
        if self.nulls.is_some() {
            self.null_facts(e);
        }
        if let Some(c) = &e.constant {
            self.facts.constants.insert(e.pos);
            if matches!(e.ty, Type::Primitive(PrimitiveType::Boolean))
                && let Some(v) = c.as_bool()
            {
                self.facts.booleans.entry(e.pos).or_insert(v);
            }
        }
        match &e.kind {
            ExprKind::RefCompare { lhs, rhs, .. }
            | ExprKind::CondAnd(lhs, rhs)
            | ExprKind::CondOr(lhs, rhs) => self.compared(lhs, rhs),
            ExprKind::Local(id) => {
                if self.locals.get(id.0 as usize).is_some_and(|l| !l.synthetic)
                    && let Some(l) = self.local(id.0)
                {
                    self.facts.locals.entry(e.pos).or_insert(l);
                }
            }
            ExprKind::Unbox { expr, .. } => {
                let shown = self.short.short_type(&expr.ty);
                self.facts.unboxed.entry(expr.pos).or_insert(shown);
            }
            ExprKind::StaticField { .. } => {
                self.facts.static_fields.insert(e.pos);
            }
            ExprKind::Field { field, .. } => {
                if let Some(o) = self.owning {
                    let declaring = self.declaring_class(field);
                    let name = field.name.to_string();
                    if let Some(tags) = o.field_tags(declaring, &name) {
                        self.facts.field_refs.insert(e.pos, (declaring, name, tags));
                    }
                }
            }
            ExprKind::Captured { frame, local, .. } => {
                if let Some(locals) = self.frames.get(frame)
                    && locals.get(local.0 as usize).is_some_and(|l| !l.synthetic)
                    && let Some(l) = self.frame_local(*frame, locals, local.0)
                {
                    self.facts.locals.entry(e.pos).or_insert(l);
                }
            }
            ExprKind::StringConcat(_) | ExprKind::Indy(_) | ExprKind::Bootstrap(_)
                if e.ty.class_id() == Some(self.types.syms.string) =>
            {
                self.facts.string_concats.insert(e.pos);
            }
            ExprKind::Binary {
                op,
                operand,
                lhs,
                rhs,
            } => {
                self.facts.numeric_binaries.insert(e.pos);
                if matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
                    self.compared(lhs, rhs);
                    self.facts.primitive_compares.insert(e.pos);
                    if matches!(operand, PrimitiveType::Float | PrimitiveType::Double) {
                        self.facts.float_compares.insert(e.pos);
                    }
                }
            }
            ExprKind::CompoundAssign {
                target,
                operand: Operand::String,
                ..
            } => {
                self.facts.string_compounds.insert(target.pos);
            }
            ExprKind::CompoundAssign { target, .. } | ExprKind::IncDec { target, .. }
                if self.types.syms.unboxed(&target.ty).is_some() =>
            {
                let shown = self.short.short_type(&target.ty);
                self.facts.unboxed.entry(target.pos).or_insert(shown);
            }
            ExprKind::Box { expr, .. } => {
                self.facts.boxed.insert(expr.pos);
            }
            ExprKind::Invoke {
                kind,
                thrown,
                method,
                args,
                param_types,
                ..
            } => {
                if matches!(kind, InvokeKind::Static) {
                    self.facts.static_calls.insert(e.pos);
                }
                let kinds: Vec<AssertKind> = args
                    .iter()
                    .enumerate()
                    .map(|(i, a)| self.assert_kind(method, i, param_types.get(i), a))
                    .collect();
                if kinds.iter().any(|k| *k != AssertKind::None) {
                    self.facts.asserts.insert(e.pos, kinds);
                }
                if let Some(r) = self.raise(thrown) {
                    self.facts.raises.insert(e.pos, r);
                }
            }
            ExprKind::New { thrown, .. } => {
                if let Some(r) = self.raise(thrown) {
                    self.facts.raises.insert(e.pos, r);
                }
            }
            _ => {}
        }
        if let Some(n) = self.nulls.filter(|n| n.type_use)
            && matches!(e.kind, ExprKind::MethodRef(_) | ExprKind::Lambda(_))
            && e.annos.iter().any(|a| a.2 == 0x47)
        {
            let mut nt = n.from_type(&e.ty);
            for (c, path, _, _) in e.annos.iter().filter(|a| a.2 == 0x47 && a.3 == 0) {
                let tag = n.anno_tag(c.ty);
                n.place(&mut nt, path, tag, Some(c.ty));
            }
            let nf = self.facts.nulls.get_or_insert_with(Default::default);
            nf.cast_types.insert(e.pos, nt);
        }
        match &e.kind {
            ExprKind::Seq { first, then }
                if self.nulls.is_some_and(|n| n.type_use)
                    && let ExprKind::Assign { value, .. } = &first.kind
                    && let ExprKind::Lambda(l) = &then.kind
                    && l.from_method_ref =>
            {
                if let Some(info) = lowered_method_ref(l) {
                    let receiver = self.ntype(unwrap_null_check(value));
                    let array_clone = info.2.map(|_| receiver.clone());
                    let nf = self.facts.nulls.get_or_insert_with(Default::default);
                    nf.method_refs.entry(then.pos).or_insert(NullMethodRef {
                        receiver: info.1.map(|_| receiver),
                        array_clone,
                        ..info.0
                    });
                }
                e.for_each_child(&mut |c| self.expr(c));
            }
            ExprKind::Lambda(l) => {
                if self.nulls.is_some_and(|n| n.type_use)
                    && l.from_method_ref
                    && let Some(info) = lowered_method_ref(l)
                {
                    let receiver = info.1.map(|r| self.ntype(r));
                    let array_clone = info.2.and_then(|t| self.nulls.map(|n| n.from_type(t)));
                    let nf = self.facts.nulls.get_or_insert_with(Default::default);
                    nf.method_refs.entry(e.pos).or_insert(NullMethodRef {
                        receiver,
                        array_clone,
                        ..info.0
                    });
                }
                if self.nulls.is_some_and(|n| n.type_use) {
                    let nf = self.facts.nulls.get_or_insert_with(Default::default);
                    nf.functionals.entry(e.pos).or_insert((
                        l.func.iface,
                        l.func.sam_name,
                        l.func.sam_desc,
                    ));
                }
                if let Some(o) = self.owning
                    && !l.from_method_ref
                {
                    let model = self.types.model;
                    let declaring = model
                        .methods_named(l.func.iface, l.func.sam_name.as_str())
                        .ok()
                        .and_then(|ms| {
                            ms.into_iter()
                                .find(|m| {
                                    model
                                        .method(*m)
                                        .is_some_and(|i| i.descriptor == l.func.sam_desc)
                                })
                                .map(|m| m.class)
                        })
                        .unwrap_or(l.func.iface);
                    if let Some(tags) = o.lookup(
                        declaring,
                        l.func.sam_name.as_str(),
                        l.func.desc_params.len(),
                    ) {
                        self.facts.lambda_tags.insert(e.pos, tags.0);
                    }
                }
                if let Some(n) = self.nulls {
                    let ret = n
                        .method(l.func.iface, l.func.sam_name, l.func.sam_desc)
                        .map(|mn| mn.ret.clone())
                        .filter(|r| !has_type_var(r));
                    let bits = self.null_bits;
                    let nf = self.facts.nulls.get_or_insert_with(Default::default);
                    if let Some(r) = ret {
                        nf.lambda_returns.insert(e.pos, r);
                    }
                    let (first, last) = l.locals;
                    for local in self
                        .locals
                        .get(first as usize..last as usize)
                        .unwrap_or_default()
                        .iter()
                        .filter(|l| !l.synthetic)
                    {
                        nf.decls.insert(
                            local.pos,
                            n.local_type(&local.ty, &local.annos, &local.decl_annos, bits),
                        );
                    }
                    if l.implicit_params {
                        for p in &l.params {
                            if let Some(local) = self.locals.get(p.0 as usize) {
                                nf.decls.insert(local.pos, NType::other());
                            }
                        }
                    }
                }
                let lambda_target = self.null_targets.get_mut().get(&e.pos).cloned();
                let contract = self.nulls.filter(|n| n.type_use).and_then(|n| {
                    n.sam_types(
                        lambda_target.as_ref(),
                        l.func.iface,
                        l.func.sam_name,
                        l.func.sam_desc,
                    )
                });
                if l.implicit_params
                    && let Some((_, types)) = &contract
                    && types.len() == l.params.len()
                {
                    let nf = self.facts.nulls.get_or_insert_with(Default::default);
                    for (p, t) in l.params.iter().zip(types) {
                        if let Some(local) = self.locals.get(p.0 as usize) {
                            nf.decls.insert(local.pos, t.clone());
                        }
                    }
                }
                let lambda_return = contract.map(|c| c.0).or_else(|| {
                    let n = self.nulls.filter(|n| n.type_use)?;
                    let ret = n
                        .method(l.func.iface, l.func.sam_name, l.func.sam_desc)
                        .map(|mn| mn.ret.clone())?;
                    if !has_type_var(&ret) {
                        return Some(ret);
                    }
                    let sup = n.as_super(lambda_target.as_ref()?, l.func.iface)?;
                    let NKind::Class { args, .. } = &sup.kind else {
                        return None;
                    };
                    let params = n.class_params(l.func.iface);
                    if params.len() != args.len()
                        || args.iter().any(|a| matches!(a.kind, NKind::Wildcard(..)))
                    {
                        return None;
                    }
                    let map: Vec<_> = params.into_iter().zip(args.iter().cloned()).collect();
                    let ret = n.subst(&ret, &map);
                    (!has_type_var(&ret)).then_some(ret)
                });
                if let Some(r) = &lambda_return {
                    let nf = self.facts.nulls.get_or_insert_with(Default::default);
                    nf.lambda_returns.entry(e.pos).or_insert_with(|| r.clone());
                }
                let saved_return = std::mem::replace(&mut self.null_return, lambda_return);
                let saved = std::mem::take(&mut self.tries);
                self.block(&l.body);
                self.tries = saved;
                self.null_return = saved_return;
            }
            ExprKind::Switch(sw) => {
                let wrapper = Stmt {
                    kind: StmtKind::Switch(sw.clone()),
                    pos: e.pos,
                };
                let target = self.null_targets.get_mut().get(&e.pos).cloned();
                let saved = std::mem::replace(&mut self.null_yield, target);
                self.stmt(&wrapper);
                self.null_yield = saved;
            }
            ExprKind::Let { stmts, .. } => {
                for s in stmts {
                    self.stmt(s);
                }
                e.for_each_child(&mut |c| self.expr(c));
            }
            _ => e.for_each_child(&mut |c| self.expr(c)),
        }
    }
}

impl Collect<'_> {
    fn null_method(&mut self, class: ClassId, m: &crate::ir::MethodUnit) {
        let Some(n) = self.nulls else {
            return;
        };
        let Some(mn) = n.method(class, m.name, m.descriptor) else {
            return;
        };
        if n.type_use {
            self.null_return = Some(mn.ret.clone());
        }
        let nf = self.facts.nulls.get_or_insert_with(Default::default);
        nf.returns.entry(m.pos).or_insert_with(|| mn.ret.clone());
        let declared: Vec<&LocalVar> = m
            .params
            .iter()
            .filter_map(|p| m.locals.get(p.0 as usize))
            .filter(|l| !l.synthetic)
            .collect();
        let skip = declared.len().saturating_sub(mn.params.len());
        for (l, p) in declared.iter().skip(skip).zip(mn.params.iter()) {
            nf.decls.insert(l.pos, p.clone());
        }
    }

    fn null_local(&self, frame: u32, id: u32) -> NType {
        let locals = if frame == self.frame {
            Some(self.locals)
        } else {
            self.frames.get(&frame).copied()
        };
        let Some(l) = locals.and_then(|ls| ls.get(id as usize)) else {
            return NType::other();
        };
        if let Some(nt) = self
            .facts
            .nulls
            .as_ref()
            .and_then(|nf| nf.decls.get(&l.pos))
        {
            return nt.clone();
        }
        match self.nulls {
            Some(n) => n.local_type(&l.ty, &l.annos, &l.decl_annos, self.null_bits),
            None => NType::other(),
        }
    }

    fn receiver_map(
        &self,
        n: &Nulls<'_>,
        recv: Option<&Expr>,
        owner: ClassId,
    ) -> Vec<(merapi_model::TypeVarId, NType)> {
        let Some(r) = recv else {
            return Vec::new();
        };
        let params = n.class_params(owner);
        if params.is_empty() {
            return Vec::new();
        }
        let this_class = match r.kind {
            ExprKind::This => Some(self.class),
            ExprKind::OuterThis { class } => Some(class),
            _ => None,
        };
        let rt = match this_class {
            Some(c) if n.type_use && r.ty.class_id() != Some(c) => this_type(n, c),
            _ => self.ntype(r),
        };
        if let NKind::Class { class, args, .. } = &rt.kind
            && *class == owner
            && args.len() == params.len()
        {
            return params.into_iter().zip(args.iter().cloned()).collect();
        }
        if n.type_use
            && this_class.is_some()
            && let NKind::Class { class, .. } = &rt.kind
            && *class != owner
            && let Some(NType {
                kind: NKind::Class { args, outer, .. },
                ..
            }) = n.as_super(&rt, owner)
            && args.len() == params.len()
        {
            let mut map: Vec<_> = params.into_iter().zip(args).collect();
            if let Some(ctx) = this_class {
                enclosing_receiver_map(n, owner, outer.map(|o| *o), ctx, &mut map);
            }
            return map;
        }
        if let Some(mt) = self.types.mt
            && let Some(Type::Class(ct)) = mt.as_super(&r.ty, owner)
            && ct.args.len() == params.len()
        {
            return params
                .into_iter()
                .zip(ct.args.iter().map(|a| n.from_type(a)))
                .collect();
        }
        Vec::new()
    }

    fn ntype(&self, e: &Expr) -> NType {
        self.ntype_with(e, false)
    }

    fn ntype_with(&self, e: &Expr, inference: bool) -> NType {
        let Some(n) = self.nulls else {
            return NType::other();
        };
        match &e.kind {
            ExprKind::Null => NType::plain(NKind::Null),
            ExprKind::Local(id) => self.null_local(self.frame, id.0),
            ExprKind::Captured { frame, local, .. } => self.null_local(*frame, local.0),
            ExprKind::Field {
                receiver, field, ..
            } => match n.field(field.owner, field.name) {
                Some(f) => {
                    let map = self.receiver_map(n, Some(receiver), f.owner);
                    capture_top(n.subst(&f.ty, &map))
                }
                None => n.from_type(&e.ty),
            },
            ExprKind::StaticField { field, .. } => match n.field(field.owner, field.name) {
                Some(f) => f.ty.clone(),
                None => n.from_type(&e.ty),
            },
            ExprKind::Invoke { .. } => match self.null_call_types(e) {
                Some((_, ret, _)) => ret,
                None => n.from_type(&e.ty),
            },
            ExprKind::New { .. } | ExprKind::NewArray { .. } | ExprKind::ArrayLiteral { .. } => {
                if n.type_use
                    && self.is_diamond(e)
                    && let Some((_, mut ret, _)) = self.null_call_types(e)
                {
                    if inference {
                        ret.tag &= !NONNULL;
                    }
                    return ret;
                }
                let mut nt = n.from_type(&e.ty);
                for (c, path, _, _) in &e.annos {
                    let tag = n.anno_tag(c.ty);
                    n.place(&mut nt, path, tag, Some(c.ty));
                }
                let bits = match e.kind {
                    ExprKind::NewArray { .. } if self.null_bits != super::nulls::UNSPECIFIED => {
                        self.null_bits & !super::nulls::LOC_ARRAY_CONTENTS
                    }
                    _ => self.null_bits,
                };
                n.apply_defaults(&mut nt, bits, 0);
                if n.type_use && matches!(e.kind, ExprKind::New { .. }) {
                    if inference {
                        nt.tag &= !NONNULL;
                    } else if nt.tag & super::nulls::MASK == 0 {
                        nt.tag = NONNULL;
                    }
                }
                nt
            }
            ExprKind::CheckCast(inner) => {
                if e.annos.is_empty() && inner.pos == e.pos {
                    return self.ntype_with(inner, inference);
                }
                let mut nt = n.from_type(&e.ty);
                for (c, path, _, _) in &e.annos {
                    let tag = n.anno_tag(c.ty);
                    n.place(&mut nt, path, tag, Some(c.ty));
                }
                nt
            }
            ExprKind::ArrayElement { array, .. } => match self.ntype(array).kind {
                NKind::Array(c) => *c,
                _ => n.from_type(&e.ty),
            },
            ExprKind::Conditional {
                then, otherwise, ..
            } => {
                let a = self.ntype_with(then, inference);
                let b = self.ntype_with(otherwise, inference);
                if a == b { a } else { n.from_type(&e.ty) }
            }
            ExprKind::Assign { target, .. } => self.ntype(target),
            ExprKind::Let { expr, .. } => self.ntype_with(expr, inference),
            ExprKind::Seq { then, .. } if matches!(then.kind, ExprKind::Lambda(_)) => {
                NType::other()
            }
            ExprKind::Lambda(_) | ExprKind::MethodRef(_) => NType::other(),
            ExprKind::ClassLit(_) => {
                let mut nt = n.from_type(&e.ty);
                if n.type_use
                    && let NKind::Class { args, .. } = &mut nt.kind
                    && let Some(a) = args.first_mut()
                {
                    a.tag = NONNULL;
                }
                nt
            }
            _ => n.from_type(&e.ty),
        }
    }

    fn local_is_var(&self, id: u32) -> bool {
        use merapi_syntax::ast::{self, AstNode};
        let Some(l) = self.locals.get(id as usize) else {
            return false;
        };
        let Some(n) = self.nulls else {
            return false;
        };
        let Some(node) = n
            .sources
            .class_index(self.class)
            .and_then(|i| n.sources.class_node(i))
        else {
            return false;
        };
        if !node.text_range().contains(l.pos) {
            return false;
        }
        let Some(tok) = node.token_at_offset(l.pos).right_biased() else {
            return false;
        };
        tok.parent()
            .filter(|d| d.kind() == merapi_syntax::SyntaxKind::VARIABLE_DECLARATOR)
            .and_then(|d| d.parent())
            .and_then(ast::LocalVarDecl::cast)
            .and_then(|d| d.ty())
            .is_some_and(|t| matches!(t, ast::Type::ClassType(c) if crate::attr::is_var(&c)))
    }

    fn lambda_return_bound<'e>(
        &self,
        n: &Nulls<'_>,
        l: &'e crate::ir::Lambda,
        target: &NType,
    ) -> Option<(NType, &'e Expr)> {
        if !l.expression {
            return None;
        }
        let body = match l.body.stmts.as_slice() {
            [
                Stmt {
                    kind: StmtKind::Return(Some(x)) | StmtKind::Expr(x),
                    ..
                },
            ] => x,
            _ => return None,
        };
        let mn = n.method(l.func.iface, l.func.sam_name, l.func.sam_desc)?;
        if matches!(mn.ret.kind, NKind::Void) {
            return None;
        }
        let sup = n.as_super(target, mn.owner)?;
        let NKind::Class { args, .. } = &sup.kind else {
            return None;
        };
        let args = n.non_wildcard_args(mn.owner, args)?;
        let map: Vec<_> = n.class_params(mn.owner).into_iter().zip(args).collect();
        Some((n.subst(&mn.ret, &map), body))
    }

    fn mref_return_bound(
        &self,
        n: &Nulls<'_>,
        m: &crate::ir::MethodRef,
        target: &NType,
    ) -> Option<(NType, NType)> {
        if m.method.name.as_str() == "<init>" {
            return None;
        }
        let provided = n
            .method(m.method.owner, m.method.name, m.method.descriptor)?
            .ret
            .clone();
        if has_type_var(&provided) || matches!(provided.kind, NKind::Void | NKind::Prim(_)) {
            return None;
        }
        let mn = n.method(m.func.iface, m.func.sam_name, m.func.sam_desc)?;
        if matches!(mn.ret.kind, NKind::Void) {
            return None;
        }
        let sup = n.as_super(target, mn.owner)?;
        let NKind::Class { args, .. } = &sup.kind else {
            return None;
        };
        let args = n.non_wildcard_args(mn.owner, args)?;
        let map: Vec<_> = n.class_params(mn.owner).into_iter().zip(args).collect();
        Some((n.subst(&mn.ret, &map), provided))
    }

    fn is_diamond(&self, e: &Expr) -> bool {
        use merapi_syntax::ast::{self, AstNode};
        if !matches!(e.kind, ExprKind::New { .. }) {
            return false;
        }
        let Some(n) = self.nulls else {
            return false;
        };
        let Some(node) = n
            .sources
            .class_index(self.class)
            .and_then(|i| n.sources.class_node(i))
        else {
            return false;
        };
        if !node.text_range().contains(e.pos) {
            return false;
        }
        let Some(tok) = node.token_at_offset(e.pos).right_biased() else {
            return false;
        };
        tok.parent_ancestors()
            .filter_map(ast::NewExpr::cast)
            .find(|c| {
                crate::attr::pref(c.syntax()) == e.pos
                    || crate::unused::trimmed_range(c.syntax()).start() == e.pos
            })
            .and_then(|c| c.ty())
            .and_then(|t| t.type_arguments())
            .is_some_and(|a| a.is_diamond())
    }

    fn explicit_type_args(&self, e: &Expr) -> bool {
        use merapi_syntax::ast::{self, AstNode};
        let ExprKind::Invoke { method, .. } = &e.kind else {
            return false;
        };
        let Some(n) = self.nulls else {
            return false;
        };
        let Some(node) = n
            .sources
            .class_index(self.class)
            .and_then(|i| n.sources.class_node(i))
        else {
            return false;
        };
        if !node.text_range().contains(e.pos) {
            return false;
        }
        let Some(tok) = node.token_at_offset(e.pos).right_biased() else {
            return false;
        };
        tok.parent_ancestors()
            .filter_map(ast::MethodCall::cast)
            .filter(|c| crate::attr::pref(c.syntax()) == e.pos)
            .filter(|c| {
                c.name()
                    .is_some_and(|t| ast::token_name(&t) == method.name.as_str())
            })
            .any(|c| c.type_arguments().is_some())
            || tok
                .parent_ancestors()
                .filter(|r| {
                    r.kind() == merapi_syntax::SyntaxKind::METHOD_REF
                        && crate::attr::pref(r) == e.pos
                })
                .any(|r| {
                    r.children()
                        .any(|c| c.kind() == merapi_syntax::SyntaxKind::TYPE_ARGUMENTS)
                })
    }

    fn explicit_type_arg_nodes(&self, e: &Expr) -> Option<(usize, Vec<merapi_syntax::SyntaxNode>)> {
        use merapi_syntax::ast::{self, AstNode};
        let ExprKind::Invoke { method, .. } = &e.kind else {
            return None;
        };
        let n = self.nulls?;
        let index = n.sources.class_index(self.class)?;
        let node = n.sources.class_node(index)?;
        if !node.text_range().contains(e.pos) {
            return None;
        }
        let tok = node.token_at_offset(e.pos).right_biased()?;
        let targs = tok
            .parent_ancestors()
            .filter_map(ast::MethodCall::cast)
            .filter(|c| crate::attr::pref(c.syntax()) == e.pos)
            .filter(|c| {
                c.name()
                    .is_some_and(|t| ast::token_name(&t) == method.name.as_str())
            })
            .find_map(|c| c.type_arguments().map(|t| t.syntax().clone()))
            .or_else(|| {
                tok.parent_ancestors()
                    .filter(|r| {
                        r.kind() == merapi_syntax::SyntaxKind::METHOD_REF
                            && crate::attr::pref(r) == e.pos
                    })
                    .find_map(|r| {
                        r.children()
                            .find(|c| c.kind() == merapi_syntax::SyntaxKind::TYPE_ARGUMENTS)
                    })
            })?;
        let file_index = n.sources.classes()[index].file;
        Some((file_index, super::nullbounds::type_children(&targs)))
    }

    fn null_call_types(
        &self,
        e: &Expr,
    ) -> Option<(Vec<NType>, NType, std::rc::Rc<super::nulls::MethodNulls>)> {
        let n = self.nulls?;
        let (mn, map) = match &e.kind {
            ExprKind::Invoke {
                kind,
                receiver,
                method,
                ..
            } => {
                let mut mn = n.method(method.owner, method.name, method.descriptor)?;
                let map = if matches!(kind, InvokeKind::Static) {
                    Vec::new()
                } else {
                    if let Some(r) = receiver.as_deref() {
                        mn = n.merged_method(&r.ty, method.name, method.descriptor, &mn);
                    }
                    self.receiver_map(n, receiver.as_deref(), mn.owner)
                };
                (mn, map)
            }
            ExprKind::New { ctor, .. } => {
                let mn = n.method(ctor.owner, ctor.name, ctor.descriptor)?;
                if n.type_use && self.is_diamond(e) {
                    let params = n.class_params(mn.owner);
                    let mut tparams = params.clone();
                    tparams.extend(mn.type_params.iter().copied());
                    let ret = NType {
                        tag: NONNULL,
                        anno: None,
                        kind: NKind::Class {
                            class: mn.owner,
                            args: params
                                .iter()
                                .map(|v| n.from_type(&Type::TypeVar(*v)))
                                .collect(),
                            outer: None,
                        },
                    };
                    let mut diamond = (*mn).clone();
                    diamond.ret = ret;
                    diamond.type_params = tparams;
                    (std::rc::Rc::new(diamond), Vec::new())
                } else {
                    let mut nt = n.from_type(&e.ty);
                    for (c, path, _, _) in &e.annos {
                        let tag = n.anno_tag(c.ty);
                        n.place(&mut nt, path, tag, Some(c.ty));
                    }
                    let params = n.class_params(mn.owner);
                    let map = match nt.kind {
                        NKind::Class { args, .. } if args.len() == params.len() => {
                            params.into_iter().zip(args).collect()
                        }
                        _ => Vec::new(),
                    };
                    (mn, map)
                }
            }
            _ => return None,
        };
        let mut map = map;
        if !mn.type_params.is_empty()
            && let Some(args) = call_args(e, mn.params.len())
        {
            let explicit = self.explicit_type_args(e);
            let target = self.null_targets.borrow().get(&e.pos).cloned();
            let arg_ps = arg_params(&mn.params, args, mn.varargs);
            if n.type_use && !explicit {
                let mut pairs: Vec<(NType, &Expr)> = Vec::new();
                for (i, (p, a)) in arg_ps.iter().zip(args.iter()).enumerate() {
                    match (&a.kind, &p.kind) {
                        (ExprKind::ArrayLiteral { elements }, NKind::Array(c))
                            if mn.varargs && i + 1 == mn.params.len() && a.pos == e.pos =>
                        {
                            pairs.extend(elements.iter().map(|el| ((**c).clone(), el)));
                        }
                        _ => pairs.push((p.clone(), a)),
                    }
                }
                let mut inf = Inference::new(n, &mn.type_params);
                let recursive = target
                    .as_ref()
                    .is_some_and(|t| mentions_vars(t, &mn.type_params))
                    || pairs
                        .iter()
                        .any(|(_, a)| mentions_vars(&n.from_type(&a.ty), &mn.type_params));
                inf.recursive = recursive;
                if let Some(target) = target {
                    inf.reduce(&n.subst(&mn.ret, &map), &target, Rel::Upper);
                    let substituted: Vec<NType> =
                        pairs.iter().map(|(p, _)| n.subst(p, &map)).collect();
                    let seeds = inf.seeds(&substituted, &map);
                    let mut targets = self.null_targets.borrow_mut();
                    for (seed, (_, a)) in seeds.into_iter().zip(pairs.iter()) {
                        if let Some(seed) = seed {
                            targets.entry(a.pos).or_insert(seed);
                        }
                    }
                }
                for (p, a) in &pairs {
                    let p = n.subst(p, &map);
                    if let ExprKind::Lambda(l) = &a.kind {
                        if let Some((ret, body)) = self.lambda_return_bound(n, l, &p) {
                            let provided = self.ntype_with(body, true);
                            if !matches!(provided.kind, NKind::Other | NKind::Null) {
                                inf.fixing = false;
                                inf.reduce(&ret, &provided, Rel::Lower);
                            }
                        }
                        continue;
                    }
                    if let ExprKind::MethodRef(m) = &a.kind {
                        if let Some((ret, provided)) = self.mref_return_bound(n, m, &p) {
                            inf.fixing = false;
                            inf.reduce(&ret, &provided, Rel::Lower);
                        }
                        continue;
                    }
                    let provided = self.ntype_with(a, true);
                    if let Some((lowers, contained)) = self.null_lowers.borrow().get(&a.pos) {
                        if !(*contained && matches!(p.kind, NKind::Var(_))) {
                            for l in lowers {
                                inf.fixing = false;
                                inf.reduce(&p, l, Rel::Lower);
                            }
                        }
                    } else {
                        inf.fixing = true;
                        inf.reduce(&p, &provided, Rel::Lower);
                        inf.fixing = false;
                    }
                }
                if mentions_vars(&mn.ret, &mn.type_params) {
                    let lowers = inf.return_lowers(&mn.ret);
                    self.null_lowers.borrow_mut().insert(e.pos, lowers);
                }
                map.extend(inf.resolve());
                let problems: Vec<(String, String)> = mn
                    .type_params
                    .iter()
                    .filter_map(|v| {
                        let (_, arg) = map.iter().find(|(w, _)| w == v)?;
                        let NKind::Var(w) = arg.kind else {
                            return None;
                        };
                        if mn.type_params.contains(&w)
                            || !super::nullbounds::plain_bound_problem(n, *v, arg, &map)
                        {
                            return None;
                        }
                        let class_map: Vec<_> = map
                            .iter()
                            .filter(|(w, _)| !mn.type_params.contains(w))
                            .cloned()
                            .collect();
                        Some((
                            n.render_var_substituted(*v, &class_map, true),
                            n.render(arg, true),
                        ))
                    })
                    .collect();
                let mut bound_problems = self.null_bound_problems.borrow_mut();
                if problems.is_empty() {
                    bound_problems.remove(&e.pos);
                } else {
                    bound_problems.insert(e.pos, problems);
                }
            } else if explicit {
                let mut bindings: Vec<Binding> = Vec::new();
                let ret = n.subst(&mn.ret, &map);
                unify(
                    &ret,
                    &n.from_type(&e.ty),
                    &mn.type_params,
                    true,
                    &mut bindings,
                );
                if let ExprKind::Invoke { param_types, .. } = &e.kind {
                    for (p, t) in mn.params.iter().zip(param_types.iter()) {
                        let p = n.subst(p, &map);
                        unify(&p, &n.from_type(t), &mn.type_params, true, &mut bindings);
                    }
                }
                let mut resolved = resolve_bindings(bindings);
                if n.type_use
                    && let Some((file_index, nodes)) = self.explicit_type_arg_nodes(e)
                    && nodes.len() == mn.type_params.len()
                {
                    for (v, node) in mn.type_params.iter().zip(nodes.iter()) {
                        if let Some((_, ty)) = resolved.iter_mut().find(|(w, _)| w == v) {
                            super::nullbounds::annotate(n, n.sources, file_index, ty, node);
                            n.apply_defaults(ty, self.null_bits, super::nulls::LOC_TYPE_ARGUMENT);
                        }
                    }
                }
                map.extend(resolved);
            } else {
                let mut bindings: Vec<Binding> = Vec::new();
                for (p, a) in mn.params.iter().zip(args.iter()) {
                    let p = n.subst(p, &map);
                    let provided = self.ntype_with(a, true);
                    unify(&p, &provided, &mn.type_params, false, &mut bindings);
                }
                if let (Some(target), NKind::Var(v)) = (&target, &mn.ret.kind)
                    && mn.type_params.contains(v)
                    && !bindings.iter().any(|b| b.var == *v)
                    && matches!(target.kind, NKind::Class { .. } | NKind::Array(_))
                {
                    let mut t = target.clone();
                    t.tag &= !super::nulls::MASK;
                    t.anno = None;
                    bindings.push(Binding {
                        var: *v,
                        ty: t,
                        exact: false,
                        hints: 0,
                    });
                }
                map.extend(resolve_bindings(bindings));
            }
        }
        let recursive = n.type_use
            && map
                .iter()
                .any(|(v, t)| mn.type_params.contains(v) && mentions_vars(t, &mn.type_params));
        let erase = |t: &NType| {
            let t = n.subst(t, &map);
            if recursive {
                t
            } else {
                erase_vars(&t, &mn.type_params)
            }
        };
        let params = mn.params.iter().map(erase).collect();
        let mut ret = capture_top(erase(&mn.ret));
        if let ExprKind::Invoke { method, .. } = &e.kind
            && method.name.as_str() == "getClass"
            && method.descriptor.as_str() == "()Ljava/lang/Class;"
            && mn.owner == n.model.object_class()
        {
            ret = n.from_type(&e.ty);
            ret.tag = NONNULL;
            if n.type_use
                && let NKind::Class { args, .. } = &mut ret.kind
                && let Some(NType {
                    kind: NKind::Wildcard(_, Some(b)),
                    ..
                }) = args.first_mut()
            {
                b.tag = NONNULL;
            }
        }
        Some((params, ret, mn))
    }

    fn null_facts(&mut self, e: &Expr) {
        let Some(n) = self.nulls else {
            return;
        };
        if synthetic_enum_selector(e) {
            return;
        }
        if !matches!(e.kind, ExprKind::Unbox { .. }) {
            let nt = self.ntype(e);
            let nf = self.facts.nulls.get_or_insert_with(Default::default);
            if matches!(e.kind, ExprKind::CheckCast(_)) && n.type_use && !e.annos.is_empty() {
                nf.cast_types.insert(e.pos, nt.clone());
            }
            nf.exprs.entry(e.pos).or_insert(nt);
        }
        match &e.kind {
            ExprKind::Invoke { method, .. } | ExprKind::New { ctor: method, .. } => {
                let ctor = matches!(e.kind, ExprKind::New { .. });
                if let Some((params, ret, mn)) = self.null_call_types(e) {
                    let readable = n.method_readable(mn.owner, method.name, &params, ctor);
                    let legacy = if let ExprKind::Invoke { kind, receiver, .. } = &e.kind
                        && !matches!(kind, InvokeKind::Static)
                    {
                        let map = self.receiver_map(n, receiver.as_deref(), mn.owner);
                        let tag = receiver.as_deref().map_or(0, |r| self.ntype(r).tag);
                        n.legacy_receiver(mn.owner, method.name, method.descriptor, &mn, &map, tag)
                    } else {
                        None
                    };
                    if n.type_use
                        && let Some(args) = call_args(e, mn.params.len())
                        && (args.len() == params.len() || mn.varargs)
                    {
                        let targets = self.null_targets.get_mut();
                        let declared = arg_params(&mn.params, args, mn.varargs);
                        let substituted = arg_params(&params, args, mn.varargs);
                        for ((a, p), d) in args.iter().zip(substituted.iter()).zip(declared.iter())
                        {
                            if let (ExprKind::ArrayLiteral { elements }, NKind::Array(c)) =
                                (&a.kind, &p.kind)
                                && a.pos == e.pos
                            {
                                if !mentions_vars(d, &mn.type_params) {
                                    for el in elements {
                                        targets.entry(el.pos).or_insert_with(|| (**c).clone());
                                    }
                                }
                            } else if !mentions_vars(d, &mn.type_params) {
                                targets.entry(a.pos).or_insert_with(|| p.clone());
                            } else if matches!(
                                a.kind,
                                ExprKind::Lambda(_)
                                    | ExprKind::MethodRef(_)
                                    | ExprKind::Conditional { .. }
                                    | ExprKind::Switch(_)
                            ) && !mentions_vars(p, &mn.type_params)
                                && !super::nulls::mentions_other(p)
                            {
                                targets.insert(a.pos, p.clone());
                            }
                        }
                    }
                    let bound_problems = self
                        .null_bound_problems
                        .borrow_mut()
                        .remove(&e.pos)
                        .unwrap_or_default();
                    let poly =
                        !mn.type_params.is_empty() && mentions_vars(&mn.ret, &mn.type_params);
                    let nf = self.facts.nulls.get_or_insert_with(Default::default);
                    if let Some(existing) = nf.calls.get_mut(&e.pos) {
                        existing.bound_problems = bound_problems;
                        existing.poly = poly;
                    } else {
                        nf.calls.insert(
                            e.pos,
                            NullCall {
                                params,
                                ret,
                                varargs: mn.varargs,
                                decl_tag: mn.decl_tag,
                                param_decl_tags: mn.param_decl_tags.clone(),
                                readable,
                                legacy,
                                generic: !mn.type_params.is_empty(),
                                bound_problems,
                                poly,
                            },
                        );
                    }
                }
            }
            ExprKind::MethodRef(m) if n.type_use => {
                let receiver = m
                    .receiver
                    .as_deref()
                    .filter(|_| matches!(m.kind, crate::ir::RefKind::Bound))
                    .map(|r| self.ntype(unwrap_null_check(r)));
                let nf = self.facts.nulls.get_or_insert_with(Default::default);
                nf.method_refs.entry(e.pos).or_insert(NullMethodRef {
                    owner: m.method.owner,
                    name: m.method.name,
                    descriptor: m.method.descriptor,
                    unbound: matches!(m.kind, crate::ir::RefKind::Unbound),
                    receiver,
                    array_clone: None,
                });
                nf.functionals.entry(e.pos).or_insert((
                    m.func.iface,
                    m.func.sam_name,
                    m.func.sam_desc,
                ));
            }
            ExprKind::Conditional {
                then, otherwise, ..
            } if n.type_use => {
                let targets = self.null_targets.get_mut();
                if let Some(t) = targets.get(&e.pos).cloned() {
                    targets.entry(then.pos).or_insert_with(|| t.clone());
                    targets.entry(otherwise.pos).or_insert(t);
                }
            }
            ExprKind::ArrayLiteral { elements } if n.type_use => {
                let targets = self.null_targets.get_mut();
                if let Some(NType {
                    kind: NKind::Array(c),
                    ..
                }) = targets.get(&e.pos).cloned()
                {
                    for el in elements {
                        targets.entry(el.pos).or_insert_with(|| (*c).clone());
                    }
                }
            }
            ExprKind::Assign { target, value } if n.type_use => {
                let ty = self.ntype(target);
                self.null_targets.get_mut().entry(value.pos).or_insert(ty);
            }
            ExprKind::Field { field, .. } | ExprKind::StaticField { field, .. } => {
                if let Some(f) = n.field(field.owner, field.name) {
                    let ty = self.ntype(e);
                    let nf = self.facts.nulls.get_or_insert_with(Default::default);
                    nf.fields.entry(e.pos).or_insert(NullField {
                        name: field.name.to_string(),
                        ty,
                        decl_tag: f.decl_tag,
                    });
                }
            }
            _ => {}
        }
    }
}

fn synthetic_enum_selector(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Invoke {
            receiver: Some(r),
            method,
            ..
        } => {
            method.name.as_str() == "ordinal"
                && method.descriptor.as_str() == "()I"
                && r.pos == e.pos
        }
        ExprKind::ArrayElement { array, index } => {
            index.pos == e.pos
                && matches!(array.kind, ExprKind::StaticField { .. })
                && synthetic_enum_selector(index)
        }
        _ => false,
    }
}

struct Binding {
    var: merapi_model::TypeVarId,
    ty: NType,
    exact: bool,
    hints: u8,
}

fn unify(
    param: &NType,
    provided: &NType,
    vars: &[merapi_model::TypeVarId],
    exact: bool,
    out: &mut Vec<Binding>,
) {
    use super::nulls::MASK;
    match (&param.kind, &provided.kind) {
        (NKind::Var(v), _) if vars.contains(v) => {
            if matches!(
                provided.kind,
                NKind::Null | NKind::Other | NKind::Prim(_) | NKind::Void | NKind::Wildcard(..)
            ) {
                return;
            }
            let provided = &{
                let mut p = provided.clone();
                p.tag &= !MASK;
                p.anno = None;
                p
            };
            let hints = 0;
            match out.iter_mut().find(|b| b.var == *v) {
                Some(b) => {
                    b.hints |= hints;
                    if exact && !b.exact {
                        b.ty = provided.clone();
                        b.exact = true;
                    }
                }
                None => out.push(Binding {
                    var: *v,
                    ty: provided.clone(),
                    exact,
                    hints,
                }),
            }
        }
        (
            NKind::Class {
                class: a, args: pa, ..
            },
            NKind::Class {
                class: b, args: qa, ..
            },
        ) if a == b && pa.len() == qa.len() => {
            for (x, y) in pa.iter().zip(qa.iter()) {
                unify(x, y, vars, !matches!(x.kind, NKind::Wildcard(..)), out);
            }
        }
        (NKind::Wildcard(_, Some(b)), NKind::Wildcard(_, Some(q))) => unify(b, q, vars, false, out),
        (NKind::Wildcard(_, Some(b)), _) => unify(b, provided, vars, false, out),
        (NKind::Array(a), NKind::Array(b)) => unify(a, b, vars, exact, out),
        _ => {}
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Rel {
    Same,
    Lower,
    Upper,
}

struct Bound {
    rel: Rel,
    ty: NType,
    orig: NType,
    hints: u8,
    fixed: bool,
}

struct VarState {
    var: merapi_model::TypeVarId,
    var_bits: u8,
    hints: u8,
    bounds: Vec<Bound>,
    declared: usize,
}

struct Inference<'n, 'a> {
    n: &'n Nulls<'a>,
    vars: Vec<VarState>,
    fixing: bool,
    recursive: bool,
}

impl<'n, 'a> Inference<'n, 'a> {
    fn new(n: &'n Nulls<'a>, type_params: &[merapi_model::TypeVarId]) -> Self {
        use super::nulls::{MASK, NONNULL, NULLABLE};
        let vars = type_params
            .iter()
            .map(|&v| {
                let (class_bound, interfaces) = n.var_bounds(v);
                let first = class_bound.clone().or_else(|| interfaces.first().cloned());
                let first_bits = first.as_ref().map_or(0, |b| b.tag & MASK);
                let var_bits = (n.var_tag(v) & MASK) | (first_bits & NONNULL);
                let hints = first_bits & NULLABLE;
                let mut state = VarState {
                    var: v,
                    var_bits,
                    hints,
                    bounds: Vec::new(),
                    declared: 0,
                };
                let declared: Vec<NType> = class_bound.into_iter().chain(interfaces).collect();
                let declared = if declared.is_empty() {
                    vec![NType::plain(NKind::Class {
                        class: n.model.object_class(),
                        args: Vec::new(),
                        outer: None,
                    })]
                } else {
                    declared
                };
                for b in declared {
                    if !mentions_vars(&b, type_params) {
                        Self::add_to(&mut state, var_bits, b, Rel::Upper, false);
                    }
                }
                state.declared = state.bounds.len();
                state
            })
            .collect();
        Inference {
            n,
            vars,
            fixing: false,
            recursive: false,
        }
    }

    fn add_to(state: &mut VarState, left_bits: u8, ty: NType, rel: Rel, fixed: bool) {
        use super::nulls::{MASK, NONNULL, NULLABLE};
        let orig = ty.clone();
        let mut ty = ty;
        let right = ty.tag & MASK;
        if (left_bits | right) != 0 {
            if left_bits == right {
                ty.tag &= !MASK;
                ty.anno = None;
            } else {
                let mask = match rel {
                    Rel::Same => MASK,
                    Rel::Upper => NONNULL,
                    Rel::Lower => NULLABLE,
                };
                state.hints |= right & mask;
            }
        }
        state.bounds.push(Bound {
            rel,
            ty,
            orig,
            hints: 0,
            fixed,
        });
    }

    fn state(&mut self, v: merapi_model::TypeVarId) -> Option<&mut VarState> {
        self.vars.iter_mut().find(|s| s.var == v)
    }

    fn is_var(&self, v: merapi_model::TypeVarId) -> bool {
        self.vars.iter().any(|s| s.var == v)
    }

    fn reduce(&mut self, param: &NType, other: &NType, rel: Rel) {
        use super::nulls::{MASK, NULLABLE};
        match (&param.kind, &other.kind) {
            (NKind::Var(v), _) if self.is_var(*v) => {
                let left = param.tag & MASK;
                let proper =
                    self.recursive || !self.vars.iter().any(|s| mentions_vars(other, &[s.var]));
                let fixing = self.fixing;
                let Some(state) = self.state(*v) else {
                    return;
                };
                match &other.kind {
                    NKind::Null => {
                        if rel == Rel::Lower && left == 0 {
                            state.hints |= NULLABLE;
                        }
                    }
                    NKind::Other | NKind::Prim(_) | NKind::Void | NKind::Wildcard(..) => {}
                    _ if !proper => {}
                    NKind::Var(_) if rel == Rel::Same && other.tag & MASK == 0 => {
                        state.hints = MASK;
                        Self::add_to(state, left, other.clone(), rel, fixing);
                    }
                    _ => Self::add_to(state, left, other.clone(), rel, fixing),
                }
            }
            (NKind::Class { class: a, .. }, NKind::Class { class: b, .. }) => {
                let (p, o) = match rel {
                    Rel::Same if a == b => (param.clone(), other.clone()),
                    Rel::Lower => match self.n.as_super(other, *a) {
                        Some(o) => (param.clone(), o),
                        None => return,
                    },
                    Rel::Upper => match self.n.as_super(param, *b) {
                        Some(p) => (p, other.clone()),
                        None => return,
                    },
                    _ => return,
                };
                let (NKind::Class { args: pa, .. }, NKind::Class { args: oa, .. }) =
                    (&p.kind, &o.kind)
                else {
                    return;
                };
                if pa.len() != oa.len() {
                    return;
                }
                for (x, y) in pa.iter().zip(oa.iter()) {
                    self.contain(x, y, rel);
                }
            }
            (NKind::Array(c), NKind::Array(d)) => self.reduce(c, d, rel),
            _ => {}
        }
    }

    fn contain(&mut self, x: &NType, y: &NType, rel: Rel) {
        let (inner, outer, flip) = match rel {
            Rel::Upper => (x, y, true),
            _ => (y, x, false),
        };
        match &outer.kind {
            NKind::Wildcard(1, Some(b)) if self.n.is_object(b) => {}
            NKind::Wildcard(k, Some(b)) => {
                let bound = match &inner.kind {
                    NKind::Wildcard(ik, Some(ib)) if ik == k => ib.as_ref(),
                    NKind::Wildcard(..) => return,
                    _ => inner,
                };
                let extends = *k != 2;
                let r = if extends == flip {
                    Rel::Upper
                } else {
                    Rel::Lower
                };
                if flip {
                    self.reduce(bound, b, r);
                } else {
                    self.reduce(b, bound, r);
                }
            }
            NKind::Wildcard(_, None) => {}
            _ => {
                if matches!(inner.kind, NKind::Wildcard(..)) {
                    return;
                }
                if flip {
                    self.reduce(inner, outer, Rel::Same);
                } else {
                    self.reduce(outer, inner, Rel::Same);
                }
            }
        }
    }

    fn seeds(
        &self,
        params: &[NType],
        map: &[(merapi_model::TypeVarId, NType)],
    ) -> Vec<Option<NType>> {
        use super::nulls::MASK;
        let mut seeded = map.to_vec();
        for s in &self.vars {
            if let Some(b) = s.bounds[s.declared..].iter().find(|b| b.rel == Rel::Same) {
                seeded.push((s.var, b.ty.clone()));
            }
        }
        params
            .iter()
            .map(|p| {
                let p = match &p.kind {
                    NKind::Var(v) => self
                        .vars
                        .iter()
                        .find(|s| s.var == *v)
                        .filter(|_| !seeded.iter().any(|(sv, _)| sv == v) || p.tag & MASK == 0)
                        .and_then(|s| s.bounds[s.declared..].iter().find(|b| b.rel == Rel::Upper))
                        .map_or_else(
                            || self.n.subst(p, &seeded),
                            |b| {
                                let mut t = b.ty.clone();
                                if p.tag & MASK != 0 {
                                    t.tag = p.tag;
                                    t.anno = p.anno;
                                }
                                t
                            },
                        ),
                    _ => {
                        let mut open = seeded.clone();
                        for s in &self.vars {
                            if seeded.iter().any(|(v, _)| *v == s.var) {
                                continue;
                            }
                            let upper = s.bounds[s.declared..]
                                .iter()
                                .find(|b| b.rel == Rel::Upper)
                                .map(|b| Box::new(b.ty.clone()));
                            let kind = if upper.is_some() { 1 } else { 0 };
                            open.push((s.var, NType::plain(NKind::Wildcard(kind, upper))));
                        }
                        let q = self.n.subst(p, &open);
                        if matches!(q.kind, NKind::Wildcard(..)) {
                            self.n.subst(p, &seeded)
                        } else {
                            q
                        }
                    }
                };
                let vars: Vec<_> = self.vars.iter().map(|s| s.var).collect();
                (!mentions_vars(&p, &vars)).then_some(p)
            })
            .collect()
    }

    fn return_lowers(&self, ret: &NType) -> (Vec<NType>, bool) {
        use super::nulls::MASK;
        let vars: Vec<_> = self.vars.iter().map(|s| s.var).collect();
        match &ret.kind {
            NKind::Var(v) if ret.tag & MASK == 0 => self
                .vars
                .iter()
                .find(|s| s.var == *v)
                .map(|s| {
                    let l = s.bounds[s.declared..]
                        .iter()
                        .filter(|b| b.rel == Rel::Lower)
                        .map(|b| b.orig.clone())
                        .collect();
                    (l, false)
                })
                .unwrap_or_default(),
            _ => {
                let same: Vec<_> = self
                    .vars
                    .iter()
                    .filter_map(|s| {
                        s.bounds[s.declared..]
                            .iter()
                            .find(|b| b.rel == Rel::Same)
                            .map(|b| (s.var, b.orig.clone()))
                    })
                    .collect();
                let t = self.n.subst(ret, &same);
                if !mentions_vars(&t, &vars) {
                    return (vec![t], false);
                }
                let lower: Vec<_> = self
                    .vars
                    .iter()
                    .filter_map(|s| {
                        let mut l = s.bounds[s.declared..]
                            .iter()
                            .filter(|b| b.rel == Rel::Lower);
                        match (l.next(), l.next()) {
                            (Some(b), None) => Some((s.var, b.orig.clone())),
                            _ => None,
                        }
                    })
                    .collect();
                let t = self.n.subst(&t, &lower);
                if mentions_vars(&t, &vars) {
                    (Vec::new(), true)
                } else {
                    (vec![t], true)
                }
            }
        }
    }

    fn resolve(mut self) -> Vec<(merapi_model::TypeVarId, NType)> {
        use super::nulls::MASK;
        let mut out = Vec::new();
        let n = self.n;
        for s in &mut self.vars {
            let len = s.bounds.len();
            for i in 0..len {
                for j in (i + 1)..len {
                    let (a, b) = (s.bounds[i].rel, s.bounds[j].rel);
                    let related = match (a, b) {
                        (Rel::Same, Rel::Upper) => s.bounds[i].fixed,
                        (Rel::Upper, Rel::Same) => s.bounds[j].fixed,
                        (Rel::Upper, Rel::Upper) => false,
                        _ => true,
                    };
                    if !related {
                        continue;
                    }
                    let h = (s.bounds[i].ty.tag | s.bounds[j].ty.tag) & MASK;
                    s.bounds[i].hints |= h;
                    s.bounds[j].hints |= h;
                }
            }
            if s.hints == 0
                && s.bounds.len() == s.declared
                && s.bounds.iter().all(|b| n.is_object(&b.ty))
            {
                continue;
            }
            let all_hints = s.bounds.iter().fold(s.hints, |acc, b| acc | b.hints);
            let same: Vec<&Bound> = s.bounds.iter().filter(|b| b.rel == Rel::Same).collect();
            let inst = if let Some(first) = same.first() {
                let mut ty = first.ty.clone();
                let bits = same.iter().fold(0, |acc, b| acc | (b.ty.tag & MASK));
                set_bits(&mut ty, instantiation_bits(bits, s.var_bits));
                ty
            } else {
                let lower: Vec<&Bound> = s.bounds.iter().filter(|b| b.rel == Rel::Lower).collect();
                if !lower.is_empty() {
                    let hints = lower.iter().fold(s.hints, |acc, b| acc | b.hints);
                    let tys: Vec<NType> =
                        lower.iter().map(|b| use_null_hints(&b.ty, hints)).collect();
                    let mut ty = tys[0].clone();
                    let bits = tys.iter().fold(0, |acc, t| acc | (t.tag & MASK));
                    set_bits(&mut ty, instantiation_bits(bits, s.var_bits));
                    ty
                } else {
                    let upper: Vec<&Bound> =
                        s.bounds.iter().filter(|b| b.rel == Rel::Upper).collect();
                    let hints = upper.iter().fold(s.hints, |acc, b| acc | (b.ty.tag & MASK));
                    let tys: Vec<NType> =
                        upper.iter().map(|b| use_null_hints(&b.ty, hints)).collect();
                    let glb = tys.iter().position(|t| {
                        tys.iter().all(|o| match &o.kind {
                            NKind::Class { class, .. } => n.as_super(t, *class).is_some(),
                            _ => true,
                        })
                    });
                    let Some(mut ty) = tys.get(glb.unwrap_or(0)).cloned() else {
                        continue;
                    };
                    let bits = ty.tag & MASK;
                    set_bits(&mut ty, instantiation_bits(bits, s.var_bits));
                    ty
                }
            };
            let inst = if inst.tag & MASK == 0 {
                use_null_hints(&inst, all_hints)
            } else {
                inst
            };
            out.push((s.var, inst));
        }
        out
    }
}

fn instantiation_bits(type_bits: u8, var_bits: u8) -> u8 {
    use super::nulls::MASK;
    let all = (type_bits | var_bits) & MASK;
    if all == MASK { var_bits } else { all }
}

fn set_bits(ty: &mut NType, bits: u8) {
    use super::nulls::MASK;
    if ty.tag & MASK != bits {
        ty.tag = (ty.tag & !MASK) | bits;
        if bits == 0 {
            ty.anno = None;
        }
    }
}

fn use_null_hints(ty: &NType, hints: u8) -> NType {
    use super::nulls::{MASK, NONNULL, NULLABLE};
    let mut ty = ty.clone();
    if hints == MASK {
        set_bits(&mut ty, 0);
    } else if hints == NONNULL || hints == NULLABLE {
        set_bits(&mut ty, hints);
    }
    ty
}

fn resolve_bindings(bindings: Vec<Binding>) -> Vec<(merapi_model::TypeVarId, NType)> {
    use super::nulls::{MASK, NONNULL, NULLABLE};
    bindings
        .into_iter()
        .map(|b| {
            let mut ty = b.ty;
            if !(b.exact && ty.tag & MASK != 0) {
                let bits = if b.hints == NONNULL | NULLABLE {
                    0
                } else {
                    b.hints
                };
                if bits != ty.tag & MASK {
                    ty.tag = (ty.tag & !MASK) | bits;
                    if bits == 0 {
                        ty.anno = None;
                    }
                }
            }
            (b.var, ty)
        })
        .collect()
}

fn unwrap_null_check(e: &Expr) -> &Expr {
    let mut e = e;
    while let ExprKind::NullCheck(inner) | ExprKind::CheckCast(inner) = &e.kind {
        e = inner;
    }
    e
}

fn lowered_method_ref(
    l: &crate::ir::Lambda,
) -> Option<(NullMethodRef, Option<&Expr>, Option<&Type>)> {
    let mut body = match l.body.stmts.as_slice() {
        [
            Stmt {
                kind: StmtKind::Return(Some(x)) | StmtKind::Expr(x),
                ..
            },
        ] => x,
        _ => return None,
    };
    let result_ty = &body.ty;
    while let ExprKind::CheckCast(inner) | ExprKind::Unbox { expr: inner, .. } = &body.kind {
        body = inner;
    }
    let is_param = |r: &Expr, id: Option<&crate::ir::LocalId>| {
        let mut r = r;
        while let ExprKind::CheckCast(inner) = &r.kind {
            r = inner;
        }
        matches!((&r.kind, id), (ExprKind::Local(a), Some(b)) if a == b)
    };
    match &body.kind {
        ExprKind::Invoke {
            kind,
            receiver,
            method,
            ..
        } => {
            let unbound = receiver
                .as_deref()
                .is_some_and(|r| is_param(r, l.params.first()));
            let bound = receiver
                .as_deref()
                .filter(|_| !unbound && !matches!(kind, InvokeKind::Static));
            let mut array = receiver.as_deref();
            while let Some(Expr {
                kind: ExprKind::CheckCast(inner),
                ..
            }) = array
            {
                array = Some(inner);
            }
            let array = array
                .map(|r| &r.ty)
                .filter(|t| method.name.as_str() == "clone" && matches!(t, Type::Array(_)))
                .map(|t| {
                    if matches!(result_ty, Type::Array(_)) {
                        result_ty
                    } else {
                        t
                    }
                });
            Some((
                NullMethodRef {
                    owner: method.owner,
                    name: method.name,
                    descriptor: method.descriptor,
                    unbound,
                    receiver: None,
                    array_clone: None,
                },
                bound,
                array,
            ))
        }
        ExprKind::New { ctor, .. } => Some((
            NullMethodRef {
                owner: ctor.owner,
                name: ctor.name,
                descriptor: ctor.descriptor,
                unbound: false,
                receiver: None,
                array_clone: None,
            },
            None,
            None,
        )),
        _ => None,
    }
}

fn has_type_var(nt: &NType) -> bool {
    match &nt.kind {
        NKind::Var(_) => true,
        NKind::Class { args, outer, .. } => {
            args.iter().any(has_type_var) || outer.as_deref().is_some_and(has_type_var)
        }
        NKind::Array(c) => has_type_var(c),
        NKind::Wildcard(_, b) => b.as_deref().is_some_and(has_type_var),
        _ => false,
    }
}

fn capture_top(nt: NType) -> NType {
    match nt.kind {
        NKind::Wildcard(1, Some(b)) => {
            let mut b = *b;
            if nt.tag & super::nulls::MASK != 0 {
                b.tag = nt.tag;
                b.anno = nt.anno;
            }
            b
        }
        NKind::Wildcard(..) => NType::other(),
        _ => nt,
    }
}

fn this_type(n: &Nulls<'_>, class: ClassId) -> NType {
    let outer = n
        .sources
        .has_outer_instance(n.model, class)
        .then(|| n.sources.outer_class(n.model, class))
        .flatten()
        .map(|o| Box::new(this_type(n, o)));
    NType {
        tag: NONNULL,
        anno: None,
        kind: NKind::Class {
            class,
            args: n
                .class_params(class)
                .iter()
                .map(|v| n.from_type(&Type::TypeVar(*v)))
                .collect(),
            outer,
        },
    }
}

fn enclosing_receiver_map(
    n: &Nulls<'_>,
    owner: ClassId,
    outer: Option<NType>,
    ctx: ClassId,
    map: &mut Vec<(merapi_model::TypeVarId, NType)>,
) {
    let mut cur = owner;
    let mut outer = outer;
    let mut depth = 0;
    while n.sources.has_outer_instance(n.model, cur) {
        depth += 1;
        if depth > 64 {
            break;
        }
        let Some(o) = n.sources.outer_class(n.model, cur) else {
            return;
        };
        let params = n.class_params(o);
        let given = outer.take();
        let ot = given
            .clone()
            .filter(|g| g.has_null_annotations())
            .or_else(|| {
                if params.is_empty() {
                    return given.clone();
                }
                let mut c = Some(ctx);
                while let Some(k) = c {
                    if let Some(t) = n.as_super(&this_type(n, k), o) {
                        return match &given {
                            Some(g) if n.render_plain(g, false) != n.render_plain(&t, false) => {
                                Some(g.clone())
                            }
                            _ => Some(t),
                        };
                    }
                    c = n.sources.outer_class(n.model, k);
                }
                given.clone()
            });
        if let Some(NType {
            kind: NKind::Class {
                args, outer: next, ..
            },
            ..
        }) = ot
        {
            if args.len() == params.len() {
                map.extend(params.into_iter().zip(args));
            }
            outer = next.map(|b| *b);
        }
        cur = o;
    }
}

fn call_args(e: &Expr, params: usize) -> Option<&[Expr]> {
    match &e.kind {
        ExprKind::Invoke { args, .. } => Some(args),
        ExprKind::New { args, ctor, .. } => {
            let declared = descriptor_param_count(ctor.descriptor.as_str());
            let outer = declared.saturating_sub(params).min(args.len());
            Some(&args[outer..])
        }
        _ => None,
    }
}

fn descriptor_param_count(desc: &str) -> usize {
    let mut count = 0;
    let mut chars = desc.strip_prefix('(').unwrap_or(desc).chars();
    while let Some(c) = chars.next() {
        match c {
            ')' => break,
            '[' => continue,
            'L' => {
                for d in chars.by_ref() {
                    if d == ';' {
                        break;
                    }
                }
                count += 1;
            }
            _ => count += 1,
        }
    }
    count
}

fn arg_params(params: &[NType], args: &[Expr], varargs: bool) -> Vec<NType> {
    let Some(last) = params.len().checked_sub(1).filter(|_| varargs) else {
        return params.to_vec();
    };
    let whole = args.len() == params.len()
        && args
            .last()
            .is_some_and(|a| matches!(a.ty, Type::Array(_) | Type::Null));
    args.iter()
        .enumerate()
        .filter_map(|(i, _)| {
            if i < last || whole {
                return params.get(i).cloned();
            }
            match &params[last].kind {
                NKind::Array(c) => Some((**c).clone()),
                _ => Some(NType::other()),
            }
        })
        .collect()
}

fn mentions_vars(nt: &NType, vars: &[merapi_model::TypeVarId]) -> bool {
    match &nt.kind {
        NKind::Var(v) => vars.contains(v),
        NKind::Class { args, outer, .. } => {
            args.iter().any(|a| mentions_vars(a, vars))
                || outer.as_ref().is_some_and(|o| mentions_vars(o, vars))
        }
        NKind::Array(c) => mentions_vars(c, vars),
        NKind::Wildcard(_, b) => b.as_ref().is_some_and(|b| mentions_vars(b, vars)),
        _ => false,
    }
}

fn erase_vars(nt: &NType, vars: &[merapi_model::TypeVarId]) -> NType {
    match &nt.kind {
        NKind::Var(v) if vars.contains(v) => NType {
            tag: nt.tag,
            anno: nt.anno,
            kind: NKind::Other,
        },
        NKind::Class { class, args, outer } => NType {
            tag: nt.tag,
            anno: nt.anno,
            kind: NKind::Class {
                class: *class,
                args: args.iter().map(|a| erase_vars(a, vars)).collect(),
                outer: outer.as_ref().map(|o| Box::new(erase_vars(o, vars))),
            },
        },
        NKind::Array(c) => NType {
            tag: nt.tag,
            anno: nt.anno,
            kind: NKind::Array(Box::new(erase_vars(c, vars))),
        },
        NKind::Wildcard(k, b) => NType {
            tag: nt.tag,
            anno: nt.anno,
            kind: NKind::Wildcard(*k, b.as_ref().map(|b| Box::new(erase_vars(b, vars)))),
        },
        _ => nt.clone(),
    }
}

pub fn collect(
    types: &Types<'_>,
    units: &[ClassUnit],
    leak: bool,
    owning: Option<&OwningNames<'_>>,
    nulls: Option<&Nulls<'_>>,
) -> FxHashMap<FileId, Facts> {
    let mut frames: FxHashMap<u32, &[LocalVar]> = FxHashMap::default();
    for unit in units {
        for m in &unit.methods {
            frames.insert(m.frame, &m.locals);
        }
        for init in &unit.initializers {
            match init {
                Initializer::Field { frame, locals, .. }
                | Initializer::Block { frame, locals, .. } => {
                    frames.insert(*frame, locals);
                }
            }
        }
    }
    let mut by_file: FxHashMap<FileId, Facts> = FxHashMap::default();
    for unit in units {
        let facts = by_file.entry(unit.file).or_default();
        if let Some(o) = owning {
            facts.owning_simple = o.owning.rsplit('.').next().unwrap_or(o.owning).to_string();
            for (body, _, name, tags, _) in o.fields(unit.class) {
                facts.field_tags.entry((body, name)).or_insert(tags);
            }
            {
                let mut chain = Vec::new();
                let mut seen = FxHashSet::default();
                let mut cur = Some(unit.class);
                while let Some(c) = cur {
                    if !seen.insert(c) {
                        break;
                    }
                    chain.push(c);
                    cur = o.model.superclass(c).ok().flatten();
                }
                for i in 0..chain.len() {
                    facts
                        .supers
                        .entry(chain[i])
                        .or_insert_with(|| chain[i..].to_vec());
                }
            }
            facts.field_infos.extend(o.owning_field_infos(types, unit));
            facts
                .field_infos
                .extend(o.owning_override_infos(types, unit));
            for (key, owner, name, range) in o.closing_method_fields(types, unit) {
                facts
                    .closing_fields
                    .entry(key)
                    .or_default()
                    .push((owner, name, range));
            }
            for m in o.members(unit.class) {
                let (tags, params, _) = o.decl_tags(&m);
                if tags != 0 {
                    facts.method_tags.insert(m.text_range().start(), tags);
                }
                for (pos, t) in params {
                    if t & super::leak::TAG_OWNING != 0 {
                        facts.owning_params.insert(pos);
                    }
                }
            }
        }
        for (f, l) in &frames {
            facts.frame_sizes.entry(*f).or_insert(l.len() as u32);
        }
        if let Some(n) = nulls {
            let nf = facts.nulls.get_or_insert_with(Default::default);
            for f in &unit.fields {
                if let Some(fd) = n.field(unit.class, f.name) {
                    nf.field_decls.entry(f.pos).or_insert(NullField {
                        name: f.name.to_string(),
                        ty: fd.ty.clone(),
                        decl_tag: fd.decl_tag,
                    });
                }
            }
        }
        for m in &unit.methods {
            let mut c = Collect {
                facts,
                locals: &m.locals,
                frame: m.frame,
                frames: &frames,
                short: Short(types.model),
                types,
                tries: Vec::new(),
                leak,
                owning,
                nulls,
                null_bits: 0,
                null_targets: Default::default(),
                null_lowers: Default::default(),
                null_bound_problems: Default::default(),
                null_return: None,
                null_yield: None,
                class: unit.class,
            };
            if let Some(n) = nulls {
                c.null_bits = n.method_default(unit.class, m.name, m.descriptor);
                c.null_method(unit.class, m);
            }
            c.declare_all();
            if let Some(b) = &m.body {
                c.block(b);
            }
        }
        for init in &unit.initializers {
            match init {
                Initializer::Field {
                    value,
                    locals,
                    frame,
                    field,
                    ..
                } => {
                    let mut c = Collect {
                        facts,
                        locals,
                        frame: *frame,
                        frames: &frames,
                        short: Short(types.model),
                        types,
                        tries: Vec::new(),
                        leak,
                        owning,
                        nulls,
                        null_bits: nulls.map_or(0, |n| {
                            n.field_default(unit.class, field.name)
                                .unwrap_or_else(|| n.class_default(unit.class))
                        }),
                        null_targets: Default::default(),
                        null_lowers: Default::default(),
                        null_bound_problems: Default::default(),
                        null_return: None,
                        null_yield: None,
                        class: unit.class,
                    };
                    c.declare_all();
                    if let Some(n) = nulls.filter(|n| n.type_use)
                        && let Some(f) = n.field(unit.class, field.name)
                    {
                        c.null_targets.get_mut().insert(value.pos, f.ty.clone());
                    }
                    c.expr(value);
                }
                Initializer::Block {
                    body,
                    locals,
                    frame,
                    ..
                } => {
                    let mut c = Collect {
                        facts,
                        locals,
                        frame: *frame,
                        frames: &frames,
                        short: Short(types.model),
                        types,
                        tries: Vec::new(),
                        leak,
                        owning,
                        nulls,
                        null_bits: nulls.map_or(0, |n| n.class_default(unit.class)),
                        null_targets: Default::default(),
                        null_lowers: Default::default(),
                        null_bound_problems: Default::default(),
                        null_return: None,
                        null_yield: None,
                        class: unit.class,
                    };
                    c.declare_all();
                    c.block(body);
                }
            }
        }
    }
    if owning.is_some() {
        let mut tys: FxHashMap<TextSize, &Type> = FxHashMap::default();
        for locals in frames.values() {
            for l in *locals {
                tys.entry(l.pos).or_insert(&l.ty);
            }
        }
        for facts in by_file.values_mut() {
            facts.owning_params.retain(|pos| {
                tys.get(pos)
                    .is_some_and(|ty| closeable_bits_for(types, owning, ty) & CLOSEABLE != 0)
            });
        }
    }
    by_file
}
