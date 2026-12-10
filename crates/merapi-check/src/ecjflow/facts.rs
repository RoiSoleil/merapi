use merapi_diag::Diagnostic;
use merapi_model::{Flags, PrimitiveType, Type};
use merapi_span::{FileId, Span, TextRange, TextSize};
use rustc_hash::{FxHashMap, FxHashSet};

use super::info::Var;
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
    pub files: bool,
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
    pub string_concats: FxHashSet<TextSize>,
    pub numeric_binaries: FxHashSet<TextSize>,
    pub float_compares: FxHashSet<TextSize>,
    pub primitive_compares: FxHashSet<TextSize>,
    pub frame_sizes: FxHashMap<u32, u32>,
    pub closeables: FxHashMap<TextSize, u8>,
    pub null_typed: FxHashSet<TextSize>,
    pub calls: FxHashMap<TextSize, Call>,
    pub owning_calls: FxHashMap<TextSize, (u8, Vec<u8>, u8)>,
    pub method_tags: FxHashMap<TextSize, u8>,
    pub owning_params: FxHashSet<TextSize>,
    pub owning_simple: String,
    pub field_tags: FxHashMap<(TextSize, String), u8>,
    pub field_infos: Vec<Diagnostic>,
    pub lines: Vec<u32>,
}

pub struct OwningNames<'a> {
    pub sources: &'a crate::enter::Sources,
    pub model: &'a merapi_model::Model,
    pub owning: &'a str,
    pub not_owning: &'a str,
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
        for body in node
            .children()
            .filter(|c| matches!(c.kind(), CLASS_BODY | ENUM_BODY))
        {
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

    fn members(&self, class: merapi_model::ClassId) -> Vec<merapi_syntax::SyntaxNode> {
        use merapi_syntax::SyntaxKind::*;
        let Some(index) = self.sources.class_index(class) else {
            return Vec::new();
        };
        let Some(node) = self.sources.class_node(index) else {
            return Vec::new();
        };
        node.children()
            .filter(|c| matches!(c.kind(), CLASS_BODY | ENUM_BODY))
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

    fn fields(&self, class: merapi_model::ClassId) -> Vec<(TextSize, String, u8)> {
        use merapi_syntax::SyntaxKind::*;
        use merapi_syntax::ast::{AstNode, FieldDecl};
        let Some(index) = self.sources.class_index(class) else {
            return Vec::new();
        };
        let Some(node) = self.sources.class_node(index) else {
            return Vec::new();
        };
        let body_start = node
            .children()
            .filter(|c| matches!(c.kind(), CLASS_BODY | ENUM_BODY))
            .map(|b| b.text_range().start())
            .next()
            .unwrap_or_else(|| node.text_range().start());
        let mut out = Vec::new();
        let mut seen = rustc_hash::FxHashSet::default();
        let mut seen_names = rustc_hash::FxHashSet::default();
        let mut cur = Some(class);
        while let Some(c) = cur {
            if !seen.insert(c) {
                break;
            }
            if let Some(idx) = self.sources.class_index(c)
                && let Some(n) = self.sources.class_node(idx)
            {
                for body in n
                    .children()
                    .filter(|b| matches!(b.kind(), CLASS_BODY | ENUM_BODY))
                {
                    for f in body.children().filter_map(FieldDecl::cast) {
                        let tags = self.tags(f.modifiers());
                        for d in f.declarators() {
                            if let Some(name) = d.name()
                                && seen_names.insert(name.text().to_string())
                            {
                                out.push((body_start, name.text().to_string(), tags));
                            }
                        }
                    }
                }
            } else if let Ok(info) = self.model.complete(c) {
                for f in &info.fields {
                    if seen_names.insert(f.name.to_string()) {
                        out.push((
                            body_start,
                            f.name.to_string(),
                            self.tags_from_symbols(&f.annotation_types),
                        ));
                    }
                }
            }
            cur = self.model.superclass(c).ok().flatten();
        }
        out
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
}

fn is_base(t: &Type) -> bool {
    matches!(t, Type::Primitive(_))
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
        (Type::Class(_), Some(c)) => CLOSEABLE | whitelist_for(types, c, 0),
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
        let tvar = matches!(param, Type::TypeVar(_));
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
                } else if tvar && name == "notNull" {
                    return AssertKind::NonNull;
                }
            }
            "com/google/common/base/Preconditions" => {
                if boolean {
                    if name == "checkArgument" || name == "checkState" {
                        return AssertKind::True;
                    }
                } else if tvar && name == "checkNotNull" {
                    return AssertKind::NonNull;
                }
            }
            "java/util/Objects" => {
                if tvar && name == "requireNonNull" {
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
        if !self.facts.closeables.contains_key(&e.pos) {
            let bits = self.closeable_bits(&e.ty);
            self.facts.closeables.insert(e.pos, bits);
        }
        if let Some(o) = self.owning
            && let ExprKind::New { class, args, .. } = &e.kind
            && let Some(tags) = o.lookup(*class, "<init>", args.len())
        {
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
                && let Some(tags) = o.lookup(declaring, name, args.len())
            {
                owning_receiver = tags.2 & super::leak::TAG_OWNING != 0
                    && self.types.is_subtype(&Type::class(declaring), &auto);
                self.facts.owning_calls.insert(e.pos, tags);
            }
            let fluent = !is_static && self.fluent(declaring, &e.ty);
            self.facts.calls.insert(
                e.pos,
                Call {
                    is_static,
                    closing,
                    owning_receiver,
                    close_helper,
                    fluent,
                    files: owner == "java.nio.file.Files",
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

    fn closeable_bits(&self, t: &Type) -> u8 {
        closeable_bits_for(self.types, self.owning, t)
    }

    fn whitelist(&self, c: merapi_model::ClassId, depth: u32) -> u8 {
        whitelist_for(self.types, c, depth)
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
        if let StmtKind::Try(t) = &s.kind {
            self.try_stmt(t);
            return;
        }
        if let StmtKind::Throw(e) = &s.kind
            && let Some(r) = self.raise(std::slice::from_ref(&e.ty))
        {
            self.facts.throw_raises.insert(e.pos, r);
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

    fn expr(&mut self, e: &Expr) {
        if self.leak {
            self.leak_facts(e);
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
            ExprKind::Binary { op, operand, .. } => {
                self.facts.numeric_binaries.insert(e.pos);
                if matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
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
                    .map(|(i, a)| self.assert_kind(method, param_types.get(i), a))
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
        match &e.kind {
            ExprKind::Lambda(l) => {
                let saved = std::mem::take(&mut self.tries);
                self.block(&l.body);
                self.tries = saved;
            }
            ExprKind::Switch(sw) => {
                let wrapper = Stmt {
                    kind: StmtKind::Switch(sw.clone()),
                    pos: e.pos,
                };
                self.stmt(&wrapper);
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

pub fn collect(
    types: &Types<'_>,
    units: &[ClassUnit],
    leak: bool,
    owning: Option<&OwningNames<'_>>,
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
            for (body, name, tags) in o.fields(unit.class) {
                facts.field_tags.insert((body, name), tags);
            }
            facts.field_infos.extend(o.owning_field_infos(types, unit));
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
            };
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
                    };
                    c.declare_all();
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
                    };
                    c.declare_all();
                    c.block(body);
                }
            }
        }
    }
    by_file
}
