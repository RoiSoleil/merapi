use merapi_model::{PrimitiveType, Type};
use merapi_span::{FileId, TextSize};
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
}

fn is_base(t: &Type) -> bool {
    matches!(t, Type::Primitive(_))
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
            let fluent = !is_static && self.fluent(declaring, &e.ty);
            self.facts.calls.insert(
                e.pos,
                Call {
                    is_static,
                    closing,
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
        if matches!(t, Type::Null | Type::Primitive(_) | Type::Array(_)) {
            return 0;
        }
        let auto = Type::class(self.types.syms.auto_closeable);
        let erased = self.types.erasure(t);
        if !self.types.is_subtype(&erased, &auto) {
            return 0;
        }
        match (t, erased.class_id()) {
            (Type::Class(_), Some(c)) => CLOSEABLE | self.whitelist(c, 0),
            _ => CLOSEABLE,
        }
    }

    fn whitelist(&self, c: merapi_model::ClassId, depth: u32) -> u8 {
        let model = self.types.model;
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
        if sup == self.types.syms.object || depth > 32 {
            return 0;
        }
        if info
            .methods
            .iter()
            .any(|m| m.name.as_str() == "close" && m.params.is_empty())
        {
            return 0;
        }
        self.whitelist(sup, depth + 1)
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

pub fn collect(types: &Types<'_>, units: &[ClassUnit], leak: bool) -> FxHashMap<FileId, Facts> {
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
                    };
                    c.declare_all();
                    c.block(body);
                }
            }
        }
    }
    by_file
}
