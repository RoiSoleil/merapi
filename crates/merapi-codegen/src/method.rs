use merapi_check::generics::TypeOps;
use merapi_check::ir::*;
use merapi_check::types::{Types, box_name};
use merapi_classfile::Opcode;
use merapi_classfile::array_type;
use merapi_classfile::method_handle_kind;
use merapi_classfile::write::{
    CodeAttr, CodeBuilder, ConstantPoolBuilder, Frame, FrameSpec, Insn, Label, LocalKind,
    LocalVar as Lvt, LocalVarTarget, TargetInfo,
};
use merapi_model::{Model, PrimitiveType, Type};
use merapi_span::{SourceFile, Symbol, TextSize};
use rustc_hash::FxHashMap;

use crate::CodegenOptions;
use crate::Limit;
use crate::bsm::{Bsms, Loadable};
use crate::state::{State, VT};

mod flowgen;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CondOp {
    Always,
    Never,
    Op(Opcode),
}

struct Cond {
    op: CondOp,
    true_jumps: Chain,
    false_jumps: Chain,
}

impl Cond {
    #[inline]
    fn new(op: CondOp) -> Cond {
        Cond {
            op,
            true_jumps: Chain::default(),
            false_jumps: Chain::default(),
        }
    }

    #[inline]
    fn is_true(&self) -> bool {
        self.op == CondOp::Always && self.false_jumps.is_empty()
    }

    #[inline]
    fn is_false(&self) -> bool {
        self.op == CondOp::Never && self.true_jumps.is_empty()
    }

    #[inline]
    fn negate(self) -> Cond {
        let op = match self.op {
            CondOp::Always => CondOp::Never,
            CondOp::Never => CondOp::Always,
            CondOp::Op(o) => CondOp::Op(o.negate().unwrap_or(o)),
        };
        Cond {
            op,
            true_jumps: self.false_jumps,
            false_jumps: self.true_jumps,
        }
    }
}

enum Lv {
    Local(u16, Type),
    Static(MemberRef, Type),
    Field(MemberRef, Type),
    Array(Type),
}

impl Lv {
    fn ty(&self) -> &Type {
        match self {
            Lv::Local(_, t) | Lv::Static(_, t) | Lv::Field(_, t) | Lv::Array(t) => t,
        }
    }

    fn receiver_entries(&self) -> usize {
        match self {
            Lv::Field(..) => 1,
            Lv::Array(_) => 2,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Chain(u32);

impl Chain {
    #[inline]
    fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    fn head(self) -> usize {
        self.0 as usize - 1
    }

    fn merge(self, other: Chain, jumps: &mut [PendingJump]) -> Chain {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let (first, mut rest) = if self.0 > other.0 {
            (self, other)
        } else {
            (other, self)
        };
        let mut last = first.head();
        while !rest.is_empty() {
            let next = jumps[last].next;
            if next.0 < rest.0 {
                jumps[last].next = rest;
                rest = next;
            }
            last = jumps[last].next.head();
        }
        first
    }
}

struct PendingJump {
    label: Label,
    next: Chain,
    state: State,
    at: usize,
    item: usize,
    goto: bool,
}

#[derive(Clone, Copy)]
struct EntryPoint {
    label: Label,
    item: usize,
}

#[derive(Default)]
struct JumpEnv {
    breaks: Chain,
    conts: Chain,
    limit: usize,
}

impl JumpEnv {
    fn at(limit: u16) -> JumpEnv {
        JumpEnv {
            limit: limit as usize,
            ..JumpEnv::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Env {
    Target(TargetId),
    Fin(usize),
}

#[derive(Clone, Copy)]
enum FinKind<'u> {
    Empty,
    Block(&'u Block),
    Sync(u16),
    TwrClose(&'u Resource, u16, TextSize),
}

struct FinData<'u> {
    kind: FinKind<'u>,
    gaps: Vec<(Label, usize)>,
    active: bool,
    env_index: usize,
}

struct HandlerEntry {
    start: (Label, usize),
    end: (Label, usize),
    handler: (Label, usize),
    catch_type: u16,
}

struct Table<'u> {
    vars: &'u [LocalVar],
    slots: Vec<Option<u16>>,
    seq: u32,
}

struct OpenVar {
    slot: u16,
    start: Label,
    name: Symbol,
    descriptor: String,
    signature: Option<String>,
    annos: Vec<merapi_check::annotate::PathAnno>,
    order: (u32, u32),
    code: u8,
    kind: VarKind,
    ranges: Vec<(Label, Label, u32)>,
    open_range: Option<(Label, usize)>,
}

#[derive(Default)]
pub struct SynthRefs {
    objects_non_null: Option<u16>,
    sb_init: Option<u16>,
    sb_to_string: Option<u16>,
    sb_class: Option<u16>,
    sb_symbol: Option<Symbol>,
    sb_append: [Option<u16>; 8],
    string_value_of: Option<u16>,
    string_symbol: Option<Symbol>,
    object_symbol: Option<Symbol>,
    class_symbol: Option<Symbol>,
    assert_field: Option<(Symbol, u16)>,
    box_value: [Option<u16>; 8],
    unbox_value: [Option<u16>; 8],
    box_symbol: [Option<Symbol>; 8],
}

pub struct MethodGen<'a, 'u> {
    types: &'a Types<'a>,
    pub model: &'a Model,
    pub source: &'a SourceFile,
    pub opts: &'a CodegenOptions,
    pub pool: &'a mut ConstantPoolBuilder,
    cache: &'a mut ResolveCache,
    refs: crate::classrefs::ClassRefs<'a, 'u>,
    pub uses_indy: bool,
    pub erased_params: bool,
    pub member_refs: FxHashMap<(MemberRef, bool), u16>,
    pub const_refs: crate::classrefs::ConstRefs,
    code: CodeBuilder,
    tables: Vec<Table<'u>>,
    tables_entered: u32,
    next_reg: u16,
    lvar: Vec<Option<VT>>,
    state: State,
    alive: bool,
    jumps: Vec<PendingJump>,
    pending_jumps: Chain,
    fixed_pc: bool,
    pending_stack_map: bool,
    insns: usize,
    frames: Vec<FrameEntry>,
    strict_fields: Vec<MemberRef>,
    lines: Vec<(Label, u16, usize)>,
    pending_line: Option<TextSize>,
    last_line: usize,
    targets: FxHashMap<TargetId, JumpEnv>,
    scopes: Vec<Vec<OpenVar>>,
    lvt: Vec<(u32, PendingLvt)>,
    lvtt: Vec<(u32, PendingLvt)>,
    lvt_strings: Vec<String>,
    lvt_present: bool,
    pub bsms: Bsms,
    close_seq: u32,
    local_annos: Vec<crate::annotations::LocalAnno>,
    code_annos: Vec<crate::annotations::CodeAnno>,
    invoke_annos_seen: Vec<TextSize>,
    ret: Type,
    class_name: Symbol,
    class: merapi_model::ClassId,
    assertions_owner: Symbol,
    bound: Vec<u32>,
    envs: Vec<Env>,
    fins: Vec<FinData<'u>>,
    handlers: Vec<HandlerEntry>,
    max_reg: u16,
    pub internal_error: Option<&'static str>,
    pub limits: Vec<(TextSize, Limit)>,
    pub probe: Option<crate::Probe>,
    switch_exprs: Vec<SwitchExprCx>,
    guarded: bool,
    pm_catches: Vec<(State, Vec<CatchRange>)>,
    proxies: Vec<(MemberRef, u16, Type)>,
    pub proxies_active: bool,
    pub init_redirects: Vec<(MemberRef, u16, Type)>,
    ctor_pos: TextSize,
    pub(crate) catch_annos: Vec<((u32, u32, u32, u32), crate::annotations::CodeAnno)>,
    stored: Vec<bool>,
    unwind_twr_nullable: bool,
    pub synth: &'a mut SynthRefs,
}

struct PendingLvt {
    start: Label,
    end: Label,
    name: Symbol,
    descriptor: u32,
    index: u16,
}

#[derive(Default)]
pub struct ResolveCache {
    classes: FxHashMap<Symbol, u16>,
    names: FxHashMap<Symbol, u16>,
}

impl ResolveCache {
    #[inline]
    pub(crate) fn class(&mut self, pool: &mut ConstantPoolBuilder, name: Symbol) -> u16 {
        if let Some(&i) = self.classes.get(&name) {
            return i;
        }
        let i = pool.class(name.as_str());
        self.classes.insert(name, i);
        i
    }

    pub fn clear(&mut self) {
        self.classes.clear();
        self.names.clear();
    }
}

pub struct PendingCode {
    code: CodeBuilder,
    frames: Vec<FrameEntry>,
    strict_fields: Vec<MemberRef>,
    lvt: Vec<(u32, PendingLvt)>,
    lvtt: Vec<(u32, PendingLvt)>,
    lvt_strings: Vec<String>,
    lvt_present: bool,
    vars: bool,
    local_annos: Vec<crate::annotations::LocalAnno>,
    code_annos: Vec<crate::annotations::CodeAnno>,
    catch_annos: Vec<((u32, u32, u32, u32), crate::annotations::CodeAnno)>,
}

impl PendingCode {
    pub fn resolve(
        mut self,
        pool: &mut ConstantPoolBuilder,
        model: &Model,
        cache: &mut ResolveCache,
    ) -> CodeBuilder {
        let frames = std::mem::take(&mut self.frames);
        let mut last_unset = vec![true; self.strict_fields.len()];
        if !frames.is_empty() {
            let at = self
                .code
                .attributes
                .iter()
                .position(|a| matches!(a, CodeAttr::StackMapTable(_)));
            match at {
                Some(at) => {
                    if let CodeAttr::StackMapTable(v) = &mut self.code.attributes[at] {
                        v.reserve(frames.len());
                    }
                }
                None => self
                    .code
                    .attributes
                    .push(CodeAttr::StackMapTable(Vec::with_capacity(frames.len()))),
            }
            let at = at.unwrap_or(self.code.attributes.len() - 1);
            let strict_fields = &self.strict_fields;
            let CodeAttr::StackMapTable(target) = &mut self.code.attributes[at] else {
                unreachable!()
            };
            let mut prev_locals: Option<Vec<VT>> = None;
            let mut prev_comparable = false;
            let mut first = true;
            for (label, _, locals, stack, unset) in frames {
                let larval = !strict_fields.is_empty()
                    && locals.contains(&VT::UninitThis)
                    && unset != last_unset;
                let fields = larval.then(|| {
                    strict_fields
                        .iter()
                        .zip(&unset)
                        .filter(|(_, u)| **u)
                        .map(|(f, _)| pool.name_and_type(f.name.as_str(), f.descriptor.as_str()))
                        .collect::<Vec<u16>>()
                });
                if larval {
                    last_unset = unset;
                }
                let has_uninit = locals.iter().any(|v| matches!(v, VT::Uninit(_)));
                let spec = if first || !prev_comparable || has_uninit {
                    let vloc = locals
                        .iter()
                        .map(|v| v.to_vtype(pool, &mut cache.classes))
                        .collect();
                    let vstack = stack
                        .iter()
                        .map(|v| v.to_vtype(pool, &mut cache.classes))
                        .collect();
                    FrameSpec::Auto {
                        locals: vloc,
                        stack: vstack,
                    }
                } else {
                    let prev = prev_locals.as_ref().unwrap_or_else(|| unreachable!());
                    let stack_len = stack.len();
                    if stack_len == 1
                        && prev.len() == locals.len()
                        && prev.as_slice() == locals.as_slice()
                    {
                        let stack = stack[0].to_vtype(pool, &mut cache.classes);
                        FrameSpec::SameLocals1 {
                            stack,
                            extended: false,
                        }
                    } else if stack_len == 0 {
                        let diff = prev.len() as i64 - locals.len() as i64;
                        let same_prefix = if (-4..=4).contains(&diff) {
                            let n = prev.len().min(locals.len());
                            prev.as_slice()[..n] == locals[..n]
                        } else {
                            false
                        };
                        if same_prefix && diff == 0 {
                            FrameSpec::Same { extended: false }
                        } else if same_prefix && diff > -4 && diff < 0 {
                            let extra = locals[prev.len()..]
                                .iter()
                                .map(|v| v.to_vtype(pool, &mut cache.classes))
                                .collect();
                            FrameSpec::Append(extra)
                        } else if same_prefix && diff > 0 && diff < 4 {
                            FrameSpec::Chop(diff as u8)
                        } else {
                            auto_frame(pool, &mut cache.classes, &locals, &stack)
                        }
                    } else {
                        auto_frame(pool, &mut cache.classes, &locals, &stack)
                    }
                };
                prev_locals = Some(locals);
                prev_comparable = !has_uninit;
                first = false;
                target.push(Frame {
                    label,
                    spec,
                    unset: fields,
                });
            }
        }
        let mut at = self
            .code
            .attributes
            .iter()
            .position(|a| matches!(a, CodeAttr::StackMapTable(_)))
            .unwrap_or(self.code.attributes.len());
        let strings = std::mem::take(&mut self.lvt_strings);
        let mut table = |entries: Vec<(u32, PendingLvt)>| -> Vec<Lvt> {
            entries
                .into_iter()
                .map(|(_, e)| {
                    let name = match cache.names.get(&e.name) {
                        Some(&i) => i,
                        None => {
                            let i = pool.utf8(e.name.as_str());
                            cache.names.insert(e.name, i);
                            i
                        }
                    };
                    Lvt {
                        start: e.start,
                        end: e.end,
                        name,
                        descriptor: pool.descriptor(&strings[e.descriptor as usize]),
                        index: e.index,
                    }
                })
                .collect()
        };
        if self.vars && self.lvt_present {
            let lvt = table(std::mem::take(&mut self.lvt));
            self.code
                .attributes
                .insert(at, CodeAttr::LocalVariableTable(lvt));
            at += 1;
        }
        if self.vars && !self.lvtt.is_empty() {
            let lvtt = table(std::mem::take(&mut self.lvtt));
            self.code
                .attributes
                .insert(at, CodeAttr::LocalVariableTypeTable(lvtt));
        }
        if !self.local_annos.is_empty()
            || !self.code_annos.is_empty()
            || !self.catch_annos.is_empty()
        {
            let mut entries: Vec<crate::annotations::CodeAnno> =
                std::mem::take(&mut self.code_annos);
            let mut keyed = std::mem::take(&mut self.catch_annos);
            let local_annos = std::mem::take(&mut self.local_annos);
            for (anno, path, code, start, end, index, key, _) in local_annos.iter().cloned() {
                let repeats = local_annos
                    .iter()
                    .filter(|(_, p, c, s, e, i, k, _)| {
                        *p == path
                            && *c == code
                            && *s == start
                            && *e == end
                            && *i == index
                            && k.2 == key.2
                    })
                    .count();
                let target = LocalVarTarget { start, end, index };
                let existing = keyed.iter_mut().find(|(k, entry)| {
                    *k == key && entry.2 == code && matches!(entry.3, TargetInfo::LocalVar(_))
                });
                match existing {
                    Some((_, (_, _, _, TargetInfo::LocalVar(targets)))) => {
                        targets.extend(std::iter::repeat_n(target, repeats));
                    }
                    _ => keyed.push((
                        key,
                        (
                            anno,
                            path,
                            code,
                            TargetInfo::LocalVar(vec![target; repeats]),
                        ),
                    )),
                }
            }
            keyed.sort_by_key(|(k, _)| *k);
            entries.extend(keyed.into_iter().map(|(_, entry)| entry));
            let mut emitter = crate::annotations::Emitter::new(model);
            self.code
                .attributes
                .extend(emitter.code_annotations(pool, &entries));
        }
        self.code
    }
}

type CatchRange = ((Label, usize), (Label, usize));
type FrameEntry = (Label, usize, Vec<VT>, Vec<VT>, Vec<bool>);

#[derive(Clone, Copy)]
struct Conversion {
    rounded: Option<PrimitiveType>,
    exact: bool,
    to: PrimitiveType,
}

struct SwitchExprCx {
    target: TargetId,
    stash: Vec<(u16, Type)>,
    result: Option<(u16, Type)>,
    exit_vt: VT,
    converted: Option<Conversion>,
    cond: Option<(Chain, Chain)>,
}

fn has_reference_result(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Convert { expr, .. } if e.literal => has_reference_result(expr),
        ExprKind::Let { expr, .. } => has_reference_result(expr),
        ExprKind::Conditional {
            then, otherwise, ..
        } => has_reference_result(then) || has_reference_result(otherwise),
        ExprKind::Switch(sw) => sw.info.reference_result,
        _ => false,
    }
}

fn loses_precision(from: PrimitiveType, to: PrimitiveType) -> bool {
    use PrimitiveType::*;
    matches!((from, to), (Int | Long, Float) | (Long, Double))
}

#[inline]
fn local_kind(ty: &Type) -> LocalKind {
    match ty {
        Type::Primitive(PrimitiveType::Long) => LocalKind::Long,
        Type::Primitive(PrimitiveType::Float) => LocalKind::Float,
        Type::Primitive(PrimitiveType::Double) => LocalKind::Double,
        Type::Primitive(_) => LocalKind::Int,
        _ => LocalKind::Reference,
    }
}

#[inline]
fn is_wide(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Primitive(PrimitiveType::Long) | Type::Primitive(PrimitiveType::Double)
    )
}

#[inline]
pub(crate) fn width(ty: &Type) -> u16 {
    if is_wide(ty) { 2 } else { 1 }
}

#[inline]
fn is_bound(bound: &[u32], label: Label) -> bool {
    bound
        .get(label.id() as usize)
        .is_some_and(|at| *at != u32::MAX)
}

#[inline]
fn prim(ty: &Type) -> Option<PrimitiveType> {
    match ty {
        Type::Primitive(p) => Some(*p),
        _ => None,
    }
}

#[inline]
fn type_index(p: PrimitiveType) -> u8 {
    match p {
        PrimitiveType::Long => 1,
        PrimitiveType::Float => 2,
        PrimitiveType::Double => 3,
        _ => 0,
    }
}

#[inline]
fn arith(op: BinaryOp, p: PrimitiveType) -> Opcode {
    let k = type_index(p);
    let base = match op {
        BinaryOp::Add => 0x60,
        BinaryOp::Sub => 0x64,
        BinaryOp::Mul => 0x68,
        BinaryOp::Div => 0x6c,
        BinaryOp::Rem => 0x70,
        BinaryOp::Shl => return if k == 1 { Opcode::Lshl } else { Opcode::Ishl },
        BinaryOp::Shr => return if k == 1 { Opcode::Lshr } else { Opcode::Ishr },
        BinaryOp::Ushr => return if k == 1 { Opcode::Lushr } else { Opcode::Iushr },
        BinaryOp::And => return if k == 1 { Opcode::Land } else { Opcode::Iand },
        BinaryOp::Or => return if k == 1 { Opcode::Lor } else { Opcode::Ior },
        BinaryOp::Xor => return if k == 1 { Opcode::Lxor } else { Opcode::Ixor },
        _ => return Opcode::Nop,
    };
    Opcode::from_u8(base + k).unwrap_or(Opcode::Nop)
}

#[inline]
fn compare_jump(op: BinaryOp, two_operands: bool) -> Opcode {
    match (op, two_operands) {
        (BinaryOp::Eq, true) => Opcode::IfIcmpeq,
        (BinaryOp::Ne, true) => Opcode::IfIcmpne,
        (BinaryOp::Lt, true) => Opcode::IfIcmplt,
        (BinaryOp::Ge, true) => Opcode::IfIcmpge,
        (BinaryOp::Gt, true) => Opcode::IfIcmpgt,
        (BinaryOp::Le, true) => Opcode::IfIcmple,
        (BinaryOp::Eq, false) => Opcode::Ifeq,
        (BinaryOp::Ne, false) => Opcode::Ifne,
        (BinaryOp::Lt, false) => Opcode::Iflt,
        (BinaryOp::Ge, false) => Opcode::Ifge,
        (BinaryOp::Gt, false) => Opcode::Ifgt,
        _ => Opcode::Ifle,
    }
}

#[inline]
fn branch_pops(op: Opcode) -> usize {
    match op {
        Opcode::Goto | Opcode::GotoW => 0,
        Opcode::Ifeq
        | Opcode::Ifne
        | Opcode::Iflt
        | Opcode::Ifge
        | Opcode::Ifgt
        | Opcode::Ifle
        | Opcode::Ifnull
        | Opcode::Ifnonnull => 1,
        _ => 2,
    }
}

#[inline]
fn unbox_method(p: PrimitiveType) -> &'static str {
    match p {
        PrimitiveType::Boolean => "booleanValue",
        PrimitiveType::Byte => "byteValue",
        PrimitiveType::Char => "charValue",
        PrimitiveType::Short => "shortValue",
        PrimitiveType::Int => "intValue",
        PrimitiveType::Long => "longValue",
        PrimitiveType::Float => "floatValue",
        PrimitiveType::Double => "doubleValue",
    }
}

#[inline]
fn auto_frame(
    pool: &mut ConstantPoolBuilder,
    classes: &mut FxHashMap<Symbol, u16>,
    locals: &[VT],
    stack: &[VT],
) -> FrameSpec {
    let locals = locals.iter().map(|v| v.to_vtype(pool, classes)).collect();
    let stack = stack.iter().map(|v| v.to_vtype(pool, classes)).collect();
    FrameSpec::Auto { locals, stack }
}

#[inline]
fn prim_slot(p: PrimitiveType) -> usize {
    match p {
        PrimitiveType::Boolean => 0,
        PrimitiveType::Byte => 1,
        PrimitiveType::Char => 2,
        PrimitiveType::Short => 3,
        PrimitiveType::Int => 4,
        PrimitiveType::Long => 5,
        PrimitiveType::Float => 6,
        PrimitiveType::Double => 7,
    }
}

impl<'a, 'u> MethodGen<'a, 'u> {
    #[inline]
    fn class_index(&mut self, name: Symbol) -> u16 {
        self.cache.class(self.pool, name)
    }

    #[inline]
    fn object_symbol(&mut self) -> Symbol {
        if let Some(s) = self.synth.object_symbol {
            return s;
        }
        let s = Symbol::intern("java/lang/Object");
        self.synth.object_symbol = Some(s);
        s
    }

    #[inline]
    fn string_symbol(&mut self) -> Symbol {
        if let Some(s) = self.synth.string_symbol {
            return s;
        }
        let s = Symbol::intern("java/lang/String");
        self.synth.string_symbol = Some(s);
        s
    }

    #[inline]
    fn class_symbol(&mut self) -> Symbol {
        if let Some(s) = self.synth.class_symbol {
            return s;
        }
        let s = Symbol::intern("java/lang/Class");
        self.synth.class_symbol = Some(s);
        s
    }

    #[inline]
    fn sb_symbol(&mut self) -> Symbol {
        if let Some(s) = self.synth.sb_symbol {
            return s;
        }
        let s = Symbol::intern("java/lang/StringBuilder");
        self.synth.sb_symbol = Some(s);
        s
    }

    #[inline]
    fn sb_class(&mut self) -> u16 {
        if let Some(i) = self.synth.sb_class {
            return i;
        }
        let i = self.pool.class("java/lang/StringBuilder");
        self.synth.sb_class = Some(i);
        i
    }

    #[inline]
    fn sb_init_ref(&mut self) -> u16 {
        if let Some(i) = self.synth.sb_init {
            return i;
        }
        let i = self
            .pool
            .method_ref("java/lang/StringBuilder", "<init>", "()V");
        self.synth.sb_init = Some(i);
        i
    }

    #[inline]
    fn sb_to_string_ref(&mut self) -> u16 {
        if let Some(i) = self.synth.sb_to_string {
            return i;
        }
        let i = self.pool.method_ref(
            "java/lang/StringBuilder",
            "toString",
            "()Ljava/lang/String;",
        );
        self.synth.sb_to_string = Some(i);
        i
    }

    #[inline]
    fn sb_append_ref(&mut self, slot: usize, desc: &'static str) -> u16 {
        if let Some(i) = self.synth.sb_append[slot] {
            return i;
        }
        let i = self
            .pool
            .method_ref("java/lang/StringBuilder", "append", desc);
        self.synth.sb_append[slot] = Some(i);
        i
    }

    #[inline]
    fn string_value_of_ref(&mut self) -> u16 {
        if let Some(i) = self.synth.string_value_of {
            return i;
        }
        let i = self.pool.method_ref(
            "java/lang/String",
            "valueOf",
            "(Ljava/lang/Object;)Ljava/lang/String;",
        );
        self.synth.string_value_of = Some(i);
        i
    }

    #[inline]
    fn require_non_null_ref(&mut self) -> u16 {
        if let Some(i) = self.synth.objects_non_null {
            return i;
        }
        let i = self.pool.method_ref(
            "java/util/Objects",
            "requireNonNull",
            "(Ljava/lang/Object;)Ljava/lang/Object;",
        );
        self.synth.objects_non_null = Some(i);
        i
    }

    #[inline]
    fn assertions_field_ref(&mut self, owner: Symbol) -> u16 {
        if let Some((cached_owner, i)) = self.synth.assert_field
            && cached_owner == owner
        {
            return i;
        }
        let i = self
            .pool
            .field_ref(owner.as_str(), "$assertionsDisabled", "Z");
        self.synth.assert_field = Some((owner, i));
        i
    }

    fn box_value_ref(&mut self, p: PrimitiveType) -> u16 {
        let slot = prim_slot(p);
        if let Some(i) = self.synth.box_value[slot] {
            return i;
        }
        let owner = box_name(p);
        let desc = match p {
            PrimitiveType::Boolean => "(Z)Ljava/lang/Boolean;",
            PrimitiveType::Byte => "(B)Ljava/lang/Byte;",
            PrimitiveType::Char => "(C)Ljava/lang/Character;",
            PrimitiveType::Short => "(S)Ljava/lang/Short;",
            PrimitiveType::Int => "(I)Ljava/lang/Integer;",
            PrimitiveType::Long => "(J)Ljava/lang/Long;",
            PrimitiveType::Float => "(F)Ljava/lang/Float;",
            PrimitiveType::Double => "(D)Ljava/lang/Double;",
        };
        let i = self.pool.method_ref(owner, "valueOf", desc);
        self.synth.box_value[slot] = Some(i);
        i
    }

    fn unbox_value_ref(&mut self, p: PrimitiveType) -> u16 {
        let slot = prim_slot(p);
        if let Some(i) = self.synth.unbox_value[slot] {
            return i;
        }
        let owner = box_name(p);
        let desc = match p {
            PrimitiveType::Boolean => "()Z",
            PrimitiveType::Byte => "()B",
            PrimitiveType::Char => "()C",
            PrimitiveType::Short => "()S",
            PrimitiveType::Int => "()I",
            PrimitiveType::Long => "()J",
            PrimitiveType::Float => "()F",
            PrimitiveType::Double => "()D",
        };
        let i = self.pool.method_ref(owner, unbox_method(p), desc);
        self.synth.unbox_value[slot] = Some(i);
        i
    }

    #[inline]
    fn box_symbol(&mut self, p: PrimitiveType) -> Symbol {
        let slot = prim_slot(p);
        if let Some(s) = self.synth.box_symbol[slot] {
            return s;
        }
        let s = Symbol::intern(box_name(p));
        self.synth.box_symbol[slot] = Some(s);
        s
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        types: &'a Types<'a>,
        unit: &'u ClassUnit,
        source: &'a SourceFile,
        opts: &'a CodegenOptions,
        pool: &'a mut ConstantPoolBuilder,
        cache: &'a mut ResolveCache,
        is_static: bool,
        ctor: bool,
        ret: Type,
        probe: Option<crate::Probe>,
        member_refs: FxHashMap<(MemberRef, bool), u16>,
        const_refs: crate::classrefs::ConstRefs,
        bsms: Bsms,
        synth: &'a mut SynthRefs,
    ) -> MethodGen<'a, 'u> {
        let model = types.model;
        let mut g = MethodGen {
            types,
            model,
            source,
            opts,
            pool,
            cache,
            refs: crate::classrefs::ClassRefs::new(model, unit, opts),
            uses_indy: false,
            erased_params: false,
            member_refs,
            const_refs,
            code: {
                let mut code = CodeBuilder::new();
                code.compress_catch_table = true;
                code
            },
            tables: Vec::new(),
            tables_entered: 0,
            next_reg: 0,
            lvar: Vec::new(),
            state: State::default(),
            alive: true,
            jumps: Vec::new(),
            pending_jumps: Chain::default(),
            fixed_pc: true,
            pending_stack_map: false,
            insns: 0,
            frames: Vec::new(),
            lines: Vec::new(),
            pending_line: None,
            last_line: 0,
            targets: FxHashMap::default(),
            scopes: vec![Vec::new()],
            lvt: Vec::new(),
            lvtt: Vec::new(),
            lvt_strings: Vec::new(),
            lvt_present: false,
            bsms,
            close_seq: 0,
            local_annos: Vec::new(),
            code_annos: Vec::new(),
            invoke_annos_seen: Vec::new(),
            ret,
            class_name: unit.name,
            class: unit.class,
            assertions_owner: unit
                .assertions
                .as_ref()
                .map_or(unit.name, |a| model.class_name(a.flag.owner)),
            bound: Vec::new(),
            envs: Vec::new(),
            fins: Vec::new(),
            handlers: Vec::new(),
            max_reg: 0,
            internal_error: None,
            limits: Vec::new(),
            probe,
            switch_exprs: Vec::new(),
            guarded: false,
            pm_catches: Vec::new(),
            proxies: Vec::new(),
            proxies_active: false,
            init_redirects: Vec::new(),
            ctor_pos: TextSize::from(0),
            catch_annos: Vec::new(),
            stored: Vec::new(),
            unwind_twr_nullable: false,
            strict_fields: Vec::new(),
            synth,
        };
        if ctor && opts.value_classes {
            g.strict_fields = unit
                .fields
                .iter()
                .filter(|f| {
                    f.flags.contains(merapi_model::Flags::STRICT)
                        && !f.flags.contains(merapi_model::Flags::STATIC)
                })
                .map(|f| MemberRef {
                    owner: unit.class,
                    name: f.name,
                    descriptor: f.descriptor,
                    owner_is_interface: false,
                })
                .collect();
            g.state.unset = vec![true; g.strict_fields.len()];
        }
        if !is_static {
            let this = if ctor && unit.superclass.is_some() {
                VT::UninitThis
            } else {
                VT::Ref(unit.name)
            };
            g.lvar.push(Some(this));
            g.state.define(0, true);
            g.next_reg = 1;
            g.max_reg = 1;
            if g.opts.vars {
                let this_type = types.this_type(unit.class);
                let signature =
                    if merapi_check::needs_signature(&this_type) && !unit.nest.generic_outer {
                        Some(this_type.signature(model))
                    } else {
                        unit.nest
                            .generic_outer
                            .then(|| inner_signature(types, &this_type))
                    };
                let start = g.code.here();
                g.mark_bound(start);
                g.scopes[0].push(OpenVar {
                    slot: 0,
                    start,
                    annos: Vec::new(),
                    order: (0, 0),
                    code: 0x40,
                    kind: VarKind::Param,
                    ranges: Vec::new(),
                    open_range: Some((start, 0)),
                    name: Symbol::intern("this"),
                    descriptor: format!("L{};", unit.name),
                    signature,
                });
            }
        }
        g
    }

    pub fn enter_table(&mut self, vars: &'u [LocalVar]) {
        self.tables.push(Table {
            vars,
            slots: vec![None; vars.len()],
            seq: self.tables_entered,
        });
        self.tables_entered += 1;
    }

    pub(crate) fn table_seq(&self) -> u32 {
        self.tables.last().map_or(0, |t| t.seq)
    }

    pub fn leave_table(&mut self) {
        self.tables.pop();
    }

    #[inline]
    fn putfield(&mut self, field: &MemberRef) {
        let n = self.state.stack.len();
        if n >= 2
            && self.state.stack[n - 2] == VT::UninitThis
            && let Some(k) = self.strict_fields.iter().position(|f| f == field)
            && let Some(u) = self.state.unset.get_mut(k)
        {
            *u = false;
        }
        let i = self.member_ref(field, true);
        self.op_const(Opcode::Putfield, i, 2, None);
    }

    fn constant_of<'e>(&self, e: &'e Expr) -> Option<&'e Const> {
        if let ExprKind::Field {
            receiver, field, ..
        } = &e.kind
            && matches!(receiver.kind, ExprKind::This)
            && self.redirect(field, true).is_some()
        {
            return None;
        }
        e.constant.as_ref()
    }

    fn redirect(&self, field: &MemberRef, read: bool) -> Option<(u16, Type)> {
        let active = self.proxies.iter().filter(|_| self.proxies_active);
        let redirects = self.init_redirects.iter().filter(|_| read);
        active
            .chain(redirects)
            .find(|(f, _, _)| f == field)
            .map(|(_, slot, ty)| (*slot, ty.clone()))
    }

    fn reserve_slots(&mut self, width: u16) -> u16 {
        if self.next_reg > u16::MAX - width {
            self.code.too_many_locals = true;
            self.next_reg = u16::MAX - width;
        }
        let slot = self.next_reg;
        self.next_reg += width;
        self.max_reg = self.max_reg.max(self.next_reg);
        slot
    }

    fn check_dimensions(&mut self, pos: TextSize, ty: &Type) {
        if merapi_check::array_dims(ty) > 255 {
            self.limits.push((pos, Limit::Dimensions));
        }
    }

    pub(super) fn check_string(&mut self, pos: TextSize, constant: &Const) {
        if constant.is_too_long() && !self.opts.ecj {
            self.limits.push((pos, Limit::String));
        }
    }

    fn check_string_expr(&mut self, e: &Expr) {
        if let Some(c) = e.constant.as_ref().filter(|c| c.is_too_long()) {
            self.check_string(e.pos, c);
        }
    }

    fn alloc_slot(&mut self, ty: &Type) -> u16 {
        self.resolve_pending();
        let w = width(ty);
        let slot = self.reserve_slots(w);
        let needed = self.next_reg as usize;
        if self.lvar.len() < needed {
            self.lvar.resize(needed, None);
        }
        self.lvar[slot as usize] = Some(VT::of(ty, self.model));
        if w == 2 {
            self.lvar[slot as usize + 1] = None;
        }
        self.state.define(slot as usize, false);
        if w == 2 {
            self.state.define(slot as usize + 1, false);
        }
        slot
    }

    pub fn param_slot(&self, id: LocalId) -> u16 {
        self.slot(id)
    }

    pub fn declare_proxies(&mut self, pos: TextSize, fields: Vec<(MemberRef, Type, bool)>) {
        self.ctor_pos = pos;
        for (field, ty, zero) in fields {
            let slot = self.alloc_slot(&ty);
            if zero && self.is_alive() {
                self.stat_begin(pos);
                match &ty {
                    Type::Primitive(p) => {
                        let c = match p {
                            PrimitiveType::Long => Const::Long(0),
                            PrimitiveType::Float => Const::Float(0.0),
                            PrimitiveType::Double => Const::Double(0.0),
                            _ => Const::Int(0),
                        };
                        self.push_const(&c, &ty);
                    }
                    _ => self.op(Opcode::AconstNull, 0, Some(VT::Null)),
                }
                self.store_local(slot, &ty);
            }
            self.proxies.push((field, slot, ty));
        }
        self.proxies_active = !self.proxies.is_empty();
        self.code.min_locals = self.next_reg;
    }

    fn proxied_ctor_call(
        &mut self,
        e: &'u Expr,
        receiver: &'u Expr,
        method: &MemberRef,
        args: &'u [Expr],
    ) {
        let saved = self.open_scope();
        let params = merapi_check::lower::descriptor_types(
            self.model,
            Some(method.owner),
            method.descriptor.as_str(),
        )
        .0;
        let mut temps = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let ty = params
                .get(i)
                .map(|t| t.erasure(self.model))
                .unwrap_or_else(|| a.ty.clone());
            self.stat_begin(self.ctor_pos);
            self.gen_expr(a);
            let slot = self.alloc_slot(&ty);
            self.store_local(slot, &ty);
            temps.push((slot, ty));
        }
        self.proxies_active = false;
        let proxies = self.proxies.clone();
        for (field, slot, ty) in &proxies {
            self.stat_begin(self.ctor_pos);
            self.gen_expr(receiver);
            self.load_local(*slot, ty);
            self.putfield(field);
        }
        self.stat_begin(e.pos);
        self.gen_expr(receiver);
        let receiver_vt = self.state.top().cloned();
        for (slot, ty) in &temps {
            self.load_local(*slot, ty);
        }
        let i = self.member_ref(method, false);
        let ctor_call = receiver_vt == Some(VT::UninitThis);
        if ctor_call {
            self.flush_pattern_catch(e.pos);
        }
        self.op_const(Opcode::Invokespecial, i, args.len() + 1, None);
        if ctor_call {
            self.mark_initialized(&VT::UninitThis, VT::Ref(self.class_name));
            self.restart_pattern_catch();
        }
        self.close_scope(saved);
    }

    pub fn param(&mut self, id: LocalId) {
        self.declare(id, true);
    }

    fn declare(&mut self, id: LocalId, defined: bool) -> u16 {
        self.resolve_pending();
        let model = self.model;
        let Some(table) = self.tables.last() else {
            return 0;
        };
        let var = &table.vars[id.index()];
        let table_seq = table.seq;
        let w = width(&var.ty);
        let slot = self.reserve_slots(w);
        if let Some(table) = self.tables.last_mut() {
            table.slots[id.index()] = Some(slot);
        }
        let bound = matches!(var.kind, VarKind::Binding | VarKind::PreservedBinding);
        if !bound && !matches!(var.kind, VarKind::Param) {
            self.check_dimensions(var.pos, &var.ty);
        }
        let needed = self.next_reg as usize;
        if self.lvar.len() < needed {
            self.lvar.resize(needed, None);
        }
        self.lvar[slot as usize] = Some(VT::of(&var.ty, model));
        if w == 2 {
            self.lvar[slot as usize + 1] = None;
        }
        self.state.define(slot as usize, defined);
        if w == 2 {
            self.state.define(slot as usize + 1, false);
        }
        let listed = self.opts.vars && !self.unnamed(var.name);
        if (listed || !var.annos.is_empty()) && !var.synthetic {
            let start = if defined {
                let l = self.code.here();
                self.mark_bound(l);
                l
            } else {
                self.code.new_label()
            };
            let descriptor = var.ty.descriptor(model);
            let name = var.name;
            let text = name.as_str();
            let erased = match var.kind {
                VarKind::Param => {
                    self.erased_params || text.starts_with("this$") || text.starts_with("val$")
                }
                _ => self.erased_params && (text == "arr$" || text.ends_with("$temp")),
            };
            let signature = (merapi_check::needs_signature(&var.ty)
                || !erased && model.has_generic_local(&var.ty))
            .then(|| var.ty.signature(model));
            if let Some(scope) = self.scopes.last_mut() {
                scope.push(OpenVar {
                    slot,
                    start,
                    name,
                    descriptor,
                    signature,
                    annos: if var.kind == VarKind::Param {
                        Vec::new()
                    } else {
                        var.annos.clone()
                    },
                    order: (table_seq, id.index() as u32),
                    code: if var.kind == VarKind::Resource {
                        0x41
                    } else {
                        0x40
                    },
                    kind: var.kind,
                    ranges: Vec::new(),
                    open_range: match var.kind {
                        VarKind::Binding | VarKind::PreservedBinding => None,
                        _ if defined => Some((start, self.insns)),
                        _ => None,
                    },
                });
            }
        }
        slot
    }

    fn record_annos(&mut self, e: &Expr, label: Label) {
        for (anno, path, code, index) in &e.annos {
            let info = if *code == 0x47
                || *code == 0x48
                || *code == 0x49
                || *code == 0x4A
                || *code == 0x4B
            {
                TargetInfo::TypeArgument {
                    offset: label,
                    index: *index,
                }
            } else {
                TargetInfo::Offset(label)
            };
            self.code_annos
                .push((anno.clone(), path.clone(), *code, info));
        }
    }

    #[inline]
    fn record_annos_here(&mut self, e: &Expr) {
        if e.annos.is_empty() {
            return;
        }
        let at = self.here();
        self.record_annos(e, at);
    }

    #[inline]
    fn slot(&self, id: LocalId) -> u16 {
        self.tables
            .last()
            .and_then(|t| t.slots[id.index()])
            .unwrap_or(0)
    }

    fn slot_or_declare(&mut self, id: LocalId) -> u16 {
        match self.tables.last().and_then(|t| t.slots[id.index()]) {
            Some(slot) => slot,
            None => self.declare(id, false),
        }
    }

    fn constant_variable(&self, id: LocalId) -> bool {
        self.tables
            .last()
            .and_then(|t| t.vars.get(id.index()))
            .is_some_and(|v| v.constant)
    }

    #[inline]
    fn local_ty(&self, id: LocalId) -> Type {
        self.tables
            .last()
            .map(|t| t.vars[id.index()].ty.clone())
            .unwrap_or(Type::Error)
    }

    #[inline]
    fn open_scope(&mut self) -> (u16, usize) {
        self.scopes.push(Vec::new());
        (self.next_reg, self.lvar.len())
    }

    fn sync_var_ranges(&mut self, at: Label) {
        let mut actions: Vec<(usize, usize, bool)> = Vec::new();
        for (si, scope) in self.scopes.iter().enumerate() {
            for (vi, v) in scope.iter().enumerate() {
                let defined = self.state.is_defined(v.slot as usize);
                if v.open_range.is_some() && !defined {
                    actions.push((si, vi, false));
                } else if v.open_range.is_none() && defined && is_bound(&self.bound, v.start) {
                    actions.push((si, vi, true));
                }
            }
        }
        for (si, vi, open) in actions {
            self.close_seq += 1;
            let seq = self.close_seq;
            let Some(v) = self.scopes.get_mut(si).and_then(|s| s.get_mut(vi)) else {
                continue;
            };
            if open {
                if v.open_range.is_none() {
                    v.open_range = Some((at, self.insns));
                }
            } else if let Some((start, stamp)) = v.open_range.take()
                && self.insns > stamp
            {
                v.ranges.push((start, at, seq));
            }
        }
    }

    fn local_name(&self, id: LocalId) -> Option<Symbol> {
        let table = self.tables.last()?;
        table.vars.get(id.index()).map(|v| v.name)
    }

    fn unnamed(&self, name: Symbol) -> bool {
        !self.opts.ecj && self.opts.major_version >= UNNAMED_VARIABLES_MAJOR && name.as_str() == "_"
    }

    fn close_var(&mut self, v: OpenVar, end: Label) {
        let unnamed = self.unnamed(v.name);
        let tracked =
            matches!(v.kind, VarKind::Binding | VarKind::PreservedBinding) || !v.ranges.is_empty();
        self.lvt_present |= !unnamed && (v.open_range.is_some() || !v.ranges.is_empty());
        let mut segments = v.ranges;
        self.close_seq += 1;
        let seq = self.close_seq;
        if let Some((start, stamp)) = v.open_range
            && self.insns > stamp
        {
            segments.push((start, end, seq));
        }
        if segments.is_empty() {
            if tracked || v.open_range.is_some() || !self.code_bound(v.start) {
                return;
            }
            segments.push((v.start, end, seq));
        }
        if !unnamed {
            let name = v.name;
            let descriptor = self.lvt_strings.len() as u32;
            self.lvt_strings.push(v.descriptor);
            if let Some(sig) = v.signature {
                let signature = self.lvt_strings.len() as u32;
                self.lvt_strings.push(sig);
                for (start, end, seq) in &segments {
                    self.lvtt.push((
                        *seq,
                        PendingLvt {
                            start: *start,
                            end: *end,
                            name,
                            descriptor: signature,
                            index: v.slot,
                        },
                    ));
                }
            }
            for (start, end, seq) in &segments {
                self.lvt.push((
                    *seq,
                    PendingLvt {
                        start: *start,
                        end: *end,
                        name,
                        descriptor,
                        index: v.slot,
                    },
                ));
            }
        }
        let mut shared = 0;
        for (seq, (anno, path, group)) in v.annos.iter().enumerate() {
            let key = if *group != 0 {
                shared += 1;
                (v.order.0, *group - 1, 1, shared - 1)
            } else {
                (v.order.0, v.order.1, 0, seq as u32)
            };
            for (start, end, seq) in &segments {
                self.local_annos.push((
                    anno.clone(),
                    path.clone(),
                    v.code,
                    *start,
                    *end,
                    v.slot,
                    key,
                    *seq,
                ));
            }
        }
    }

    fn close_scope(&mut self, saved: (u16, usize)) {
        let mut vars = self.scopes.pop().unwrap_or_default();
        if self.next_reg == saved.0 {
            return;
        }
        if vars.len() > 1 {
            vars.sort_by_key(|v| v.slot);
        }
        let mut vars = vars.into_iter().peekable();
        let first = saved.0 as usize;
        let end = std::mem::replace(&mut self.next_reg, saved.0) as usize;
        for slot in first..end {
            let stored = self.stored.get(slot).copied().unwrap_or(false);
            let stop = stored.then(|| self.here());
            while let Some(v) = vars.next_if(|v| v.slot as usize == slot) {
                if let Some(stop) = stop.or_else(|| v.ranges.last().map(|r| r.1)) {
                    self.close_var(v, stop);
                }
            }
            if stored {
                self.stored[slot] = false;
            }
            self.lvar[slot] = None;
            self.state.define(slot, false);
        }
    }

    #[inline]
    fn mark_bound(&mut self, label: Label) {
        let i = label.id() as usize;
        let position = self.code.position() as u32;
        if self.bound.len() == i {
            self.bound.push(position);
            return;
        }
        if self.bound.len() < i {
            self.bound.resize(i + 1, u32::MAX);
        }
        self.bound[i] = position;
    }

    #[inline]
    fn code_bound(&self, label: Label) -> bool {
        is_bound(&self.bound, label)
    }

    pub fn finish(mut self) -> (PendingCode, bool) {
        self.code.max_locals = Some(self.max_reg.max(self.code.min_locals));
        let saved = (0u16, 0usize);
        while self.scopes.len() > 1 {
            let s = self.scopes.len();
            let _ = s;
            let vars = self.scopes.pop().unwrap_or_default();
            self.scopes[0].extend(vars);
        }
        let mut vars = self.scopes.pop().unwrap_or_default();
        vars.sort_by_key(|v| v.slot);
        let _ = saved;
        if !vars.is_empty() {
            let end = self.code.here();
            for v in vars {
                self.close_var(v, end);
            }
        }
        for h in std::mem::take(&mut self.handlers) {
            if h.start.1 >= h.end.1 {
                continue;
            }
            self.code
                .exception_handler(h.start.0, h.end.0, h.handler.0, h.catch_type);
        }
        if self.opts.lines && !self.lines.is_empty() {
            let lines = self.lines.iter().map(|(l, n, _)| (*l, *n)).collect();
            self.code
                .attributes
                .insert(0, CodeAttr::LineNumberTable(lines));
        }
        let sort_lvt = self.opts.vars && self.lvt.len() > 1;
        let sort_lvtt = self.opts.vars && self.lvtt.len() > 1;
        let sort_annos = self.local_annos.len() > 1;
        if sort_lvt || sort_lvtt || sort_annos {
            let ranks = self.code.label_ranks();
            let rank = |l: Label| ranks.get(l.id() as usize).copied().unwrap_or(u32::MAX);
            if sort_lvt {
                self.lvt.sort_by_key(|(seq, e)| (rank(e.end), *seq));
            }
            if sort_lvtt {
                self.lvtt.sort_by_key(|(seq, e)| (rank(e.end), *seq));
            }
            if sort_annos {
                self.local_annos.sort_by_key(|e| (rank(e.4), e.7));
            }
        }
        let lvt_present =
            self.lvt_present && (self.opts.javac < NO_EMPTY_TABLES_SINCE || !self.lvt.is_empty());
        (
            PendingCode {
                code: self.code,
                frames: self.frames,
                strict_fields: self.strict_fields,
                lvt: self.lvt,
                lvtt: self.lvtt,
                lvt_strings: self.lvt_strings,
                lvt_present,
                vars: self.opts.vars,
                local_annos: self.local_annos,
                code_annos: self.code_annos,
                catch_annos: self.catch_annos,
            },
            self.uses_indy,
        )
    }

    fn line_of(&mut self, pos: TextSize) -> Option<u16> {
        self.last_line = self
            .source
            .original_line_index_near(pos, self.last_line)
            .unwrap_or_default();
        u16::try_from(self.last_line + 1).ok()
    }

    #[inline]
    pub fn stat_begin(&mut self, pos: TextSize) {
        if self.source.is_rewritten() && self.source.original_line_index(pos).is_none() {
            return;
        }
        self.pending_line = Some(pos);
    }

    #[inline]
    fn mark_line(&mut self) {
        if self.pending_line.is_some() {
            self.mark_line_now();
        }
    }

    fn mark_line_now(&mut self) {
        let Some(pos) = self.pending_line.take() else {
            return;
        };
        if !self.alive || !self.opts.lines {
            return;
        }
        let Some(line) = self.line_of(pos) else {
            return;
        };
        if self.lines.last().is_some_and(|l| l.2 == self.insns) {
            let len = self.lines.len();
            if len >= 2 && self.lines[len - 2].1 == line {
                self.lines.pop();
            } else if let Some(last) = self.lines.last_mut() {
                last.1 = line;
            }
            return;
        }
        if self.lines.last().is_none_or(|l| l.1 != line) {
            let label = self.raw_label();
            self.lines.push((label, line, self.insns));
        }
    }

    #[inline]
    fn is_alive(&self) -> bool {
        self.alive || !self.pending_jumps.is_empty()
    }

    fn raw_label(&mut self) -> Label {
        let label = self.code.new_label();
        self.bind(label);
        label
    }

    fn bind(&mut self, label: Label) {
        self.mark_bound(label);
        self.code.bind(label);
    }

    #[inline(always)]
    fn begin_op(&mut self) -> bool {
        if self.pending_line.is_none() && !self.pending_stack_map && self.pending_jumps.is_empty() {
            return self.alive;
        }
        self.begin_op_slow()
    }

    #[inline(never)]
    fn begin_op_slow(&mut self) -> bool {
        self.resolve_pending();
        if !self.alive {
            return false;
        }
        self.mark_line();
        if self.pending_stack_map {
            self.pending_stack_map = false;
            let label = self.raw_label();
            self.frame_here(label);
        }
        true
    }

    #[inline]
    fn emit(&mut self, insn: Insn, pop: usize, push: Option<VT>) {
        if !self.begin_op() {
            return;
        }
        self.code.emit(insn);
        self.insns += 1;
        self.state.pop(pop);
        if let Some(vt) = push {
            self.state.push(vt);
        }
    }

    #[inline]
    fn op(&mut self, op: Opcode, pop: usize, push: Option<VT>) {
        if !self.begin_op() {
            return;
        }
        self.code.op(op);
        self.insns += 1;
        self.state.pop(pop);
        if let Some(vt) = push {
            self.state.push(vt);
        }
    }

    fn here(&mut self) -> Label {
        self.resolve_pending();
        self.mark_line();
        self.fixed_pc = true;
        self.raw_label()
    }

    #[inline]
    fn frame_here(&mut self, label: Label) {
        if self.frames.last().is_some_and(|f| f.1 == self.insns) {
            let frames = &mut self.frames;
            let lvar = &self.lvar;
            let state = &self.state;
            let last = frames.last_mut().unwrap();
            last.2.clear();
            let mut slot = 0;
            while slot < lvar.len() {
                match &lvar[slot] {
                    Some(vt) if state.is_defined(slot) => {
                        last.2.push(vt.clone());
                        slot += if vt.is_wide() { 2 } else { 1 };
                    }
                    _ => {
                        last.2.push(VT::Top);
                        slot += 1;
                    }
                }
            }
            while last.2.last() == Some(&VT::Top) {
                last.2.pop();
            }
            last.3.clear();
            last.3.extend_from_slice(&state.stack);
            last.4.clear();
            last.4.extend_from_slice(&state.unset);
            return;
        }
        let mut locals = Vec::with_capacity(self.lvar.len());
        let mut slot = 0;
        while slot < self.lvar.len() {
            match &self.lvar[slot] {
                Some(vt) if self.state.is_defined(slot) => {
                    locals.push(vt.clone());
                    slot += if vt.is_wide() { 2 } else { 1 };
                }
                _ => {
                    locals.push(VT::Top);
                    slot += 1;
                }
            }
        }
        while locals.last() == Some(&VT::Top) {
            locals.pop();
        }
        let stack = self.state.stack.clone();
        let unset = self.state.unset.clone();
        self.frames.push((label, self.insns, locals, stack, unset));
    }

    fn branch(&mut self, op: Opcode) -> Chain {
        let goto = op == Opcode::Goto;
        let next = if goto {
            std::mem::take(&mut self.pending_jumps)
        } else {
            Chain::default()
        };
        if !self.begin_op() {
            return next;
        }
        let label = self.code.new_label();
        let item = self.code.position();
        let at = self.insns;
        self.code.branch(op, label);
        self.insns += 1;
        self.state.pop(branch_pops(op));
        self.jumps.push(PendingJump {
            label,
            next,
            state: self.state.clone(),
            at,
            item,
            goto,
        });
        self.fixed_pc = false;
        if goto {
            self.alive = false;
        }
        Chain(self.jumps.len() as u32)
    }

    #[inline]
    fn merge(&mut self, a: Chain, b: Chain) -> Chain {
        a.merge(b, &mut self.jumps)
    }

    #[inline]
    fn resolve(&mut self, chain: Chain) {
        self.pending_jumps = self.merge(self.pending_jumps, chain);
    }

    #[inline]
    fn resolve_pending(&mut self) {
        if !self.pending_jumps.is_empty() {
            self.resolve_pending_now();
        }
    }

    fn resolve_pending_now(&mut self) {
        let mut chain = std::mem::take(&mut self.pending_jumps);
        let mut joined: Option<State> = None;
        while !chain.is_empty() {
            let jump = &mut self.jumps[chain.head()];
            chain = jump.next;
            let label = jump.label;
            let mut state = std::mem::take(&mut jump.state);
            if jump.goto && jump.at + 1 == self.insns && !self.fixed_pc {
                self.code.remove_branch(jump.item);
                self.insns -= 1;
                if chain.is_empty() {
                    self.alive = true;
                    break;
                }
            } else {
                self.bind(label);
            }
            self.fixed_pc = true;
            if self.alive {
                self.join_state(&mut state, joined.as_ref().unwrap_or(&self.state));
            }
            self.alive = true;
            joined = Some(state);
        }
        if let Some(state) = joined {
            self.enter_state(state);
        }
    }

    fn resolve_back(&mut self, mut chain: Chain, entry: EntryPoint) {
        let mut target = entry;
        while !chain.is_empty() {
            let jump = &self.jumps[chain.head()];
            chain = jump.next;
            if let Some(next) = self.code.goto_target(target.item)
                && is_bound(&self.bound, next)
            {
                target = EntryPoint {
                    label: next,
                    item: self.bound[next.id() as usize] as usize,
                };
            }
            self.code.set_branch_target(jump.item, target.label);
            self.fixed_pc = true;
        }
    }

    fn undefine_jumps(&mut self, mut chain: Chain, limit: usize) {
        while !chain.is_empty() {
            let jump = &mut self.jumps[chain.head()];
            jump.state.undefine_from(limit);
            chain = jump.next;
        }
    }

    fn enter_state(&mut self, state: State) {
        for slot in 0..self.lvar.len() {
            let defined = state.is_defined(slot);
            if slot >= self.next_reg as usize || self.state.is_defined(slot) == defined {
                continue;
            }
            if self.stored.len() <= slot {
                self.stored.resize(slot + 1, false);
            }
            if !defined && self.stored[slot] {
                self.mark_line();
            }
            self.stored[slot] = defined && self.lvar[slot].is_some();
        }
        self.state = state;
        self.pending_stack_map = true;
        if self.scopes.iter().any(|scope| !scope.is_empty()) {
            let label = self.raw_label();
            self.sync_var_ranges(label);
        }
    }

    pub(super) fn joins_branch_types(&self) -> bool {
        !self.opts.ecj && self.opts.javac >= JOINED_BRANCH_TYPES_SINCE
    }

    fn force_stack_top(&mut self, vt: &VT) {
        if !self.joins_branch_types()
            && let Some(top) = self.state.stack.last_mut()
        {
            top.clone_from(vt);
        }
    }

    fn join_state(&self, state: &mut State, other: &State) {
        state.join(other);
        if state.stack == other.stack {
            return;
        }
        for (i, theirs) in other.stack.iter().enumerate() {
            if let Some(VT::Ref(a)) = state.stack.get(i)
                && let VT::Ref(b) = theirs
                && a != b
            {
                let common = self.common_super_class(*a, *b);
                state.stack[i] = common;
            }
        }
    }

    fn common_super_class(&self, a: Symbol, b: Symbol) -> VT {
        let object = "java/lang/Object";
        if a.as_str() == object || b.as_str() == object {
            return VT::Ref(Symbol::intern(object));
        }
        let ty = |name: Symbol| {
            if name.as_str().starts_with('[') {
                let descriptor = format!("(){name}");
                merapi_check::lower::descriptor_types(self.model, Some(self.class), &descriptor).1
            } else {
                Type::class(self.model.enter_class_in(Some(self.class), name.as_str()))
            }
        };
        VT::of(&self.types.common_super_class(&ty(a), &ty(b)), self.model)
    }

    fn exclude_exits(&mut self, target: TargetId, chain: Chain) {
        if let Some(env) = self.targets.get(&target) {
            self.undefine_jumps(chain, env.limit);
        }
    }

    fn add_exit(&mut self, target: TargetId, chain: Chain, cont: bool) {
        let Some(env) = self.targets.get_mut(&target) else {
            return;
        };
        if !chain.is_empty() {
            self.jumps[chain.head()].state.undefine_from(env.limit);
        }
        let exits = if cont {
            &mut env.conts
        } else {
            &mut env.breaks
        };
        *exits = exits.merge(chain, &mut self.jumps);
    }

    fn entry_point(&mut self) -> EntryPoint {
        let label = self.here();
        self.alive = true;
        self.pending_stack_map = true;
        EntryPoint {
            label,
            item: self.bound[label.id() as usize] as usize,
        }
    }

    pub fn gen_block(&mut self, block: &'u Block) {
        let saved = self.open_scope();
        for s in &block.stmts {
            self.gen_stmt(s);
        }
        if block.end != Block::NO_END {
            self.stat_begin(block.end);
        }
        self.close_scope(saved);
        self.pending_line = None;
    }

    pub fn gen_field_init(
        &mut self,
        field: &MemberRef,
        value: &'u Expr,
        is_static: bool,
        pos: TextSize,
        decl: TextSize,
    ) {
        let Some(start) = self.probe_start() else {
            return self.gen_field_init_inner(field, value, is_static, decl);
        };
        self.gen_field_init_inner(field, value, is_static, decl);
        self.probe_end(start, pos);
    }

    fn gen_field_init_inner(
        &mut self,
        field: &MemberRef,
        value: &'u Expr,
        is_static: bool,
        pos: TextSize,
    ) {
        if !self.is_alive() {
            return;
        }
        self.stat_begin(pos);
        if is_static {
            self.gen_expr(value);
            let i = self.member_ref(field, true);
            self.op_const(Opcode::Putstatic, i, 1, None);
        } else if let Some((slot, ty)) = self.redirect(field, false) {
            self.gen_expr(value);
            self.store_local(slot, &ty);
        } else {
            let vt = self
                .lvar
                .first()
                .cloned()
                .flatten()
                .unwrap_or(VT::Ref(self.class_name));
            self.emit(Insn::Op(Opcode::Aload0), 0, Some(vt));
            self.gen_expr(value);
            self.putfield(field);
        }
    }

    pub fn gen_return_plain(&mut self) {
        if self.is_alive() {
            self.pending_line = None;
            self.op(Opcode::Return, 0, None);
            self.alive = false;
        }
    }

    pub fn gen_return_if_alive(&mut self, end: TextSize) {
        if self.is_alive() {
            self.stat_begin(end);
            self.op(Opcode::Return, 0, None);
            self.alive = false;
        }
    }

    #[inline]
    pub fn gen_stmt(&mut self, s: &'u Stmt) {
        let Some(start) = self.probe_start() else {
            return self.gen_stmt_inner(s);
        };
        self.gen_stmt_inner(s);
        self.probe_end(start, s.pos);
    }

    fn gen_stmt_inner(&mut self, s: &'u Stmt) {
        if !self.is_alive() {
            return;
        }
        self.stat_begin(s.pos);
        match &s.kind {
            StmtKind::Expr(e) => self.gen_discard(e),
            StmtKind::Local { local, init } => {
                if let Some(init) = init {
                    self.check_string_expr(init);
                }
                if !self.opts.vars
                    && let Some(init) = init
                    && init.constant.is_some()
                    && self.constant_variable(*local)
                {
                    return;
                }
                let before = self.limits.len();
                let slot = self.declare(*local, false);
                let too_deep = self.limits.len() > before;
                if let Some(init) = init {
                    self.gen_expr(init);
                    self.store_local_id(slot, *local);
                }
                if too_deep {
                    self.limits[before..].rotate_left(1);
                }
            }
            StmtKind::Block(b) => self.gen_block(b),
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                let value = cond.constant.as_ref().and_then(Const::as_bool);
                let dropped = if value == Some(true) {
                    otherwise.as_deref()
                } else {
                    Some(&**then)
                };
                let c = if value.is_some() && self.refs.prunes_stmt(cond, dropped) {
                    self.constant_cond(cond)
                } else {
                    self.gen_cond(cond)
                };
                let else_chain = self.jump_false(&c);
                let mut then_exit = Chain::default();
                if !c.is_false() {
                    self.resolve(c.true_jumps);
                    self.gen_scoped(then);
                    then_exit = self.branch(Opcode::Goto);
                }
                match otherwise {
                    Some(o) if !else_chain.is_empty() => {
                        self.resolve(else_chain);
                        self.gen_scoped(o);
                        self.resolve(then_exit);
                    }
                    _ => {
                        self.resolve(then_exit);
                        self.resolve(else_chain);
                    }
                }
            }
            StmtKind::While { target, cond, body } => {
                self.gen_loop(*target, body, Some((cond, loop_cond_pos(cond))), &[], true);
            }
            StmtKind::DoWhile { target, body, cond } => {
                self.gen_loop(*target, body, Some((cond, loop_cond_pos(cond))), &[], false);
            }
            StmtKind::For {
                target,
                init,
                cond,
                update,
                body,
            } => {
                let saved = self.open_scope();
                for s in init {
                    self.gen_stmt(s);
                }
                let cond = cond.as_ref().map(|c| (c, c.pos));
                self.gen_loop(*target, body, cond, update, true);
                self.close_scope(saved);
            }
            StmtKind::ForEachArray {
                target,
                var,
                array,
                temps,
                cast,
                body,
            } => self.gen_foreach(*target, *var, array, temps, *cast, body),
            StmtKind::Labeled { target, body, .. } => {
                self.targets.insert(*target, JumpEnv::at(self.next_reg));
                self.envs.push(Env::Target(*target));
                self.gen_scoped(body);
                self.envs.pop();
                let env = self.targets.remove(target).unwrap_or_default();
                self.resolve(env.breaks);
            }
            StmtKind::Break(t) => {
                self.gen_exit(*t, false);
            }
            StmtKind::Continue(t) => {
                self.gen_exit(*t, true);
            }
            StmtKind::Yield { target, value } => self.gen_yield(*target, value),
            StmtKind::PatternCatch { body, scoped } => self.gen_pattern_catch(body, *scoped, s.pos),
            StmtKind::Return(value) => {
                let saved_scope = self.open_scope();
                let saved = self.pending_line;
                match value {
                    Some(v) => {
                        self.gen_expr(v);
                        let ret = self.ret.clone();
                        let temp = if self.has_finally() {
                            let slot = self.alloc_temp(&ret);
                            self.store_local(slot, &ret);
                            Some(slot)
                        } else {
                            None
                        };
                        self.unwind(None);
                        self.pending_line = saved;
                        if let Some(slot) = temp {
                            self.load_local(slot, &ret);
                        }
                        let op = match &ret {
                            Type::Primitive(PrimitiveType::Long) => Opcode::Lreturn,
                            Type::Primitive(PrimitiveType::Float) => Opcode::Freturn,
                            Type::Primitive(PrimitiveType::Double) => Opcode::Dreturn,
                            Type::Primitive(_) => Opcode::Ireturn,
                            _ => Opcode::Areturn,
                        };
                        self.op(op, 1, None);
                    }
                    None => {
                        self.unwind(None);
                        self.pending_line = saved;
                        self.op(Opcode::Return, 0, None);
                    }
                }
                self.alive = false;
                self.end_gaps(None);
                self.close_scope(saved_scope);
            }
            StmtKind::Throw(e) => {
                self.gen_expr(e);
                self.op(Opcode::Athrow, 1, None);
                self.alive = false;
            }
            StmtKind::Empty | StmtKind::LocalClass { .. } => {}
            StmtKind::Try(t) => self.gen_try_stmt(t, s.pos),
            StmtKind::Switch(sw) => self.gen_switch(sw),
            StmtKind::Synchronized { lock, temp, body } => self.gen_synchronized(lock, *temp, body),
            StmtKind::Assert {
                cond,
                detail,
                error_ctor,
            } => self.gen_assert(cond, detail.as_deref(), error_ctor, s.pos),
        }
    }

    fn gen_exit(&mut self, target: TargetId, cont: bool) {
        let saved = self.pending_line;
        self.unwind(Some(target));
        self.pending_line = if self.unwind_twr_nullable {
            None
        } else {
            saved
        };
        let chain = self.branch(Opcode::Goto);
        self.add_exit(target, chain, cont);
        self.end_gaps(Some(target));
    }

    #[inline]
    fn gen_scoped(&mut self, s: &'u Stmt) {
        let saved = self.open_scope();
        self.gen_stmt(s);
        self.close_scope(saved);
    }

    fn gen_loop(
        &mut self,
        target: TargetId,
        body: &'u Stmt,
        cond: Option<(&'u Expr, TextSize)>,
        step: &'u [Stmt],
        test_first: bool,
    ) {
        self.targets.insert(target, JumpEnv::at(self.next_reg));
        self.envs.push(Env::Target(target));
        let start = self.entry_point();
        if test_first {
            let c = match cond {
                Some((cond, pos)) => {
                    self.stat_begin(pos);
                    self.gen_cond(cond)
                }
                None => Cond::new(CondOp::Always),
            };
            let done = self.jump_false(&c);
            let c_true = c.true_jumps;
            self.resolve(c_true);
            self.gen_scoped(body);
            let conts = std::mem::take(&mut self.targets.entry(target).or_default().conts);
            self.resolve(conts);
            for s in step {
                self.gen_stmt(s);
            }
            let back = self.branch(Opcode::Goto);
            self.resolve_back(back, start);
            self.resolve(done);
        } else {
            self.gen_scoped(body);
            let conts = std::mem::take(&mut self.targets.entry(target).or_default().conts);
            self.resolve(conts);
            if let Some((cond, pos)) = cond
                && self.is_alive()
            {
                self.stat_begin(pos);
                let c = self.gen_cond(cond);
                let back = self.jump_true(&c);
                self.resolve_back(back, start);
                self.resolve(c.false_jumps);
            }
        }
        self.envs.pop();
        let env = self.targets.remove(&target).unwrap_or_default();
        self.resolve(env.breaks);
    }

    fn gen_foreach(
        &mut self,
        target: TargetId,
        var: LocalId,
        array: &'u Expr,
        temps: &[LocalId; 3],
        cast: bool,
        body: &'u Stmt,
    ) {
        let saved = self.open_scope();
        let int = Type::Primitive(PrimitiveType::Int);
        self.stat_begin(array.start());
        let arr = self.declare(temps[0], false);
        self.gen_expr(array);
        let arr_ty = match &array.ty {
            Type::Null => self.local_ty(temps[0]),
            ty => ty.clone(),
        };
        self.store_local(arr, &arr_ty);
        self.stat_begin(array.start());
        let len = self.declare(temps[1], false);
        self.load_local(arr, &arr_ty);
        self.op(Opcode::Arraylength, 1, Some(VT::Int));
        self.store_local(len, &int);
        let idx = self.declare(temps[2], false);
        self.op(Opcode::Iconst0, 0, Some(VT::Int));
        self.store_local(idx, &int);
        self.targets.insert(target, JumpEnv::at(self.next_reg));
        self.envs.push(Env::Target(target));
        let start = self.entry_point();
        self.load_local(idx, &int);
        self.load_local(len, &int);
        let done = self.branch(Opcode::IfIcmpge);
        let inner = self.open_scope();
        let component = match &arr_ty {
            Type::Array(c) => (**c).clone(),
            _ => Type::Error,
        };
        let var_ty = self.local_ty(var);
        let slot = self.declare(var, false);
        self.load_local(arr, &arr_ty);
        self.load_local(idx, &int);
        self.array_load(&component);
        self.coerce_value(&component, &var_ty);
        if cast {
            let c = self.class_ref(&var_ty);
            let vt = self.vt(&var_ty);
            self.op_const(Opcode::Checkcast, c, 1, Some(vt));
        }
        self.store_local(slot, &var_ty);
        self.gen_stmt(body);
        self.close_scope(inner);
        let conts = std::mem::take(&mut self.targets.entry(target).or_default().conts);
        self.resolve(conts);
        if self.is_alive() {
            self.stat_begin(array.start());
            self.emit(
                Insn::Iinc {
                    index: idx,
                    delta: 1,
                    wide: false,
                },
                0,
                None,
            );
        }
        let back = self.branch(Opcode::Goto);
        self.resolve_back(back, start);
        self.resolve(done);
        self.envs.pop();
        let env = self.targets.remove(&target).unwrap_or_default();
        self.resolve(env.breaks);
        self.close_scope(saved);
    }

    fn jump_true(&mut self, c: &Cond) -> Chain {
        let chain = match c.op {
            CondOp::Op(op) => self.branch(op),
            CondOp::Always => self.branch(Opcode::Goto),
            CondOp::Never => return c.true_jumps,
        };
        self.merge(c.true_jumps, chain)
    }

    fn jump_false(&mut self, c: &Cond) -> Chain {
        let chain = match c.op {
            CondOp::Op(op) => self.branch(op.negate().unwrap_or(op)),
            CondOp::Never => self.branch(Opcode::Goto),
            CondOp::Always => return c.false_jumps,
        };
        self.merge(c.false_jumps, chain)
    }

    fn constant_cond(&mut self, e: &'u Expr) -> Cond {
        match self.constant_of(e) {
            Some(c) => Cond::new(if c.as_bool() == Some(true) {
                CondOp::Always
            } else {
                CondOp::Never
            }),
            None => self.gen_cond(e),
        }
    }

    fn lowered_cond(&mut self, cond: &'u Expr, then: &'u Expr, otherwise: &'u Expr) -> Cond {
        let dropped = match cond.constant.as_ref().and_then(Const::as_bool) {
            Some(true) => otherwise,
            Some(false) => then,
            None => return self.gen_cond(cond),
        };
        if self.refs.prunes_expr(cond, dropped) {
            self.constant_cond(cond)
        } else {
            self.gen_cond(cond)
        }
    }

    fn gen_cond(&mut self, e: &'u Expr) -> Cond {
        if let Some(c) = self.constant_of(e) {
            if self.is_alive() {
                self.refs.visit(self.pool, e, &mut self.const_refs);
            }
            return Cond::new(if c.as_bool() == Some(true) {
                CondOp::Always
            } else {
                CondOp::Never
            });
        }
        if let Some(c) = self.inline_constant_cond(e) {
            return c;
        }
        match &e.kind {
            ExprKind::Not(inner) => self.gen_cond(inner).negate(),
            ExprKind::CondAnd(lhs, rhs) if self.decides(lhs, true) => self.gen_cond(rhs),
            ExprKind::CondOr(lhs, rhs) if self.decides(lhs, false) => self.gen_cond(rhs),
            ExprKind::CondAnd(a, b) => {
                let l = self.gen_cond(a);
                if l.is_false() {
                    return l;
                }
                let false_jumps = self.jump_false(&l);
                self.resolve(l.true_jumps);
                let r = self.gen_cond(b);
                let merged = self.merge(false_jumps, r.false_jumps);
                Cond {
                    op: r.op,
                    true_jumps: r.true_jumps,
                    false_jumps: merged,
                }
            }
            ExprKind::CondOr(a, b) => {
                let l = self.gen_cond(a);
                if l.is_true() {
                    return l;
                }
                let true_jumps = self.jump_true(&l);
                self.resolve(l.false_jumps);
                let r = self.gen_cond(b);
                let merged = self.merge(true_jumps, r.true_jumps);
                Cond {
                    op: r.op,
                    true_jumps: merged,
                    false_jumps: r.false_jumps,
                }
            }
            ExprKind::Binary {
                op,
                operand,
                lhs,
                rhs,
            } if op.is_comparison() => {
                self.gen_expr(lhs);
                match operand {
                    PrimitiveType::Long => {
                        self.gen_expr(rhs);
                        self.op(Opcode::Lcmp, 2, Some(VT::Int));
                        Cond::new(CondOp::Op(compare_jump(*op, false)))
                    }
                    PrimitiveType::Float | PrimitiveType::Double => {
                        self.gen_expr(rhs);
                        let g = matches!(op, BinaryOp::Lt | BinaryOp::Le);
                        let cmp = match (operand, g) {
                            (PrimitiveType::Float, true) => Opcode::Fcmpg,
                            (PrimitiveType::Float, false) => Opcode::Fcmpl,
                            (_, true) => Opcode::Dcmpg,
                            (_, false) => Opcode::Dcmpl,
                        };
                        self.op(cmp, 2, Some(VT::Int));
                        Cond::new(CondOp::Op(compare_jump(*op, false)))
                    }
                    _ => {
                        if self.constant_of(rhs) == Some(&Const::Int(0)) {
                            Cond::new(CondOp::Op(compare_jump(*op, false)))
                        } else {
                            self.gen_expr(rhs);
                            Cond::new(CondOp::Op(compare_jump(*op, true)))
                        }
                    }
                }
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                let c = self.lowered_cond(cond, then, otherwise);
                if c.is_true() {
                    self.resolve(c.true_jumps);
                    return self.gen_cond(then);
                }
                if c.is_false() {
                    self.resolve(c.false_jumps);
                    return self.gen_cond(otherwise);
                }
                let second_jumps = self.jump_false(&c);
                self.resolve(c.true_jumps);
                let first = self.gen_cond(then);
                let false_jumps = self.jump_false(&first);
                self.resolve(first.true_jumps);
                let true_jumps = self.branch(Opcode::Goto);
                self.resolve(second_jumps);
                let second = self.gen_cond(otherwise);
                Cond {
                    op: second.op,
                    true_jumps: self.merge(true_jumps, second.true_jumps),
                    false_jumps: self.merge(false_jumps, second.false_jumps),
                }
            }
            ExprKind::Switch(sw) => {
                self.resolve_pending();
                self.gen_switch_cond(sw)
            }
            ExprKind::Let { stmts, expr } => {
                let binds = stmts.iter().any(|s| {
                    matches!(&s.kind, StmtKind::Local { local, init: None }
                    if matches!(
                        self.tables
                            .last()
                            .and_then(|t| t.vars.get(local.index()))
                            .map(|v| v.kind),
                        Some(VarKind::Binding | VarKind::PreservedBinding)
                    ))
                });
                if binds {
                    self.gen_expr(e);
                    return Cond::new(CondOp::Op(Opcode::Ifne));
                }
                self.resolve_pending();
                if e.literal {
                    self.stat_begin(e.pos);
                }
                let limit = self.open_scope();
                for st in stmts {
                    self.gen_stmt(st);
                }
                let c = self.gen_cond(expr);
                let bound = limit.0 as usize;
                self.undefine_jumps(c.true_jumps, bound);
                self.undefine_jumps(c.false_jumps, bound);
                self.close_scope(limit);
                c
            }
            ExprKind::RefCompare { equal, lhs, rhs } => {
                if compared_null(rhs) || self.opts.ecj && null_literal(rhs) {
                    self.gen_expr(lhs);
                    Cond::new(CondOp::Op(if *equal {
                        Opcode::Ifnull
                    } else {
                        Opcode::Ifnonnull
                    }))
                } else {
                    self.gen_expr(lhs);
                    self.gen_expr(rhs);
                    Cond::new(CondOp::Op(if *equal {
                        Opcode::IfAcmpeq
                    } else {
                        Opcode::IfAcmpne
                    }))
                }
            }
            _ => {
                self.gen_expr(e);
                Cond::new(CondOp::Op(Opcode::Ifne))
            }
        }
    }

    fn load_cond(&mut self, c: Cond) {
        let false_chain = self.jump_false(&c);
        let mut true_chain = Chain::default();
        if !c.is_false() {
            self.resolve(c.true_jumps);
            self.op(Opcode::Iconst1, 0, Some(VT::Int));
            true_chain = self.branch(Opcode::Goto);
        }
        if !false_chain.is_empty() {
            self.resolve(false_chain);
            self.op(Opcode::Iconst0, 0, Some(VT::Int));
        }
        self.resolve(true_chain);
    }

    #[inline]
    fn vt(&self, ty: &Type) -> VT {
        VT::of(ty, self.model)
    }

    #[inline]
    fn class_ref(&mut self, ty: &Type) -> u16 {
        let model = self.model;
        match ty {
            Type::Class(c) => {
                let name = model.class_name(c.class);
                self.class_index(name)
            }
            Type::Array(_) => {
                let d = ty.descriptor(model);
                self.pool.class(&d)
            }
            _ => {
                let name = Symbol::intern("java/lang/Object");
                self.class_index(name)
            }
        }
    }

    #[inline]
    fn push_const(&mut self, c: &Const, ty: &Type) {
        match c {
            Const::Int(v) => {
                if self.begin_op() {
                    self.code.push_int(self.pool, *v);
                    self.insns += 1;
                    self.state.push(VT::Int);
                }
            }
            Const::Long(v) => match v {
                0 => self.op(Opcode::Lconst0, 0, Some(VT::Long)),
                1 => self.op(Opcode::Lconst1, 0, Some(VT::Long)),
                _ => {
                    let i = self.pool.long(*v);
                    self.emit(
                        Insn::Constant {
                            opcode: Opcode::Ldc2W,
                            index: i,
                        },
                        0,
                        Some(VT::Long),
                    );
                }
            },
            Const::Float(v) => {
                let bits = v.to_bits();
                if bits == 0f32.to_bits() {
                    self.op(Opcode::Fconst0, 0, Some(VT::Float))
                } else if bits == 1f32.to_bits() {
                    self.op(Opcode::Fconst1, 0, Some(VT::Float))
                } else if bits == 2f32.to_bits() {
                    self.op(Opcode::Fconst2, 0, Some(VT::Float))
                } else {
                    let i = self.pool.float(*v);
                    self.emit(
                        Insn::Ldc {
                            index: i,
                            wide: false,
                        },
                        0,
                        Some(VT::Float),
                    );
                }
            }
            Const::Double(v) => {
                let bits = v.to_bits();
                if bits == 0f64.to_bits() {
                    self.op(Opcode::Dconst0, 0, Some(VT::Double))
                } else if bits == 1f64.to_bits() {
                    self.op(Opcode::Dconst1, 0, Some(VT::Double))
                } else {
                    let i = self.pool.double(*v);
                    self.emit(
                        Insn::Constant {
                            opcode: Opcode::Ldc2W,
                            index: i,
                        },
                        0,
                        Some(VT::Double),
                    );
                }
            }
            Const::String(units)
                if self.opts.ecj && units.len() > MAX_UTF8 / 3 && encoded_len(units) > MAX_UTF8 =>
            {
                self.push_split_string(units)
            }
            Const::String(units) => {
                let i = self.pool.string_utf16(units);
                let _ = ty;
                let vt = VT::Ref(self.string_symbol());
                self.emit(
                    Insn::Ldc {
                        index: i,
                        wide: false,
                    },
                    0,
                    Some(vt),
                );
            }
        }
    }

    #[cold]
    fn push_split_string(&mut self, units: &[u16]) {
        self.string_builder_start();
        let string = VT::Ref(self.string_symbol());
        let builder = VT::Ref(self.sb_symbol());
        let append = self.sb_append_ref(6, "(Ljava/lang/String;)Ljava/lang/StringBuilder;");
        let mut rest = units;
        while !rest.is_empty() {
            let mut bytes = 0;
            let mut end = 0;
            while end < rest.len() && bytes < SPLIT_UTF8 {
                bytes += encoded_len(&rest[end..=end]);
                end += 1;
            }
            let (part, tail) = rest.split_at(end);
            rest = tail;
            let index = self.pool.string_utf16(part);
            let wide = false;
            self.emit(Insn::Ldc { index, wide }, 0, Some(string.clone()));
            self.op_const(Opcode::Invokevirtual, append, 2, Some(builder.clone()));
        }
        let method = self.sb_to_string_ref();
        self.op_const(Opcode::Invokevirtual, method, 1, Some(string.clone()));
        let method = self
            .pool
            .method_ref("java/lang/String", "intern", "()Ljava/lang/String;");
        self.op_const(Opcode::Invokevirtual, method, 1, Some(string));
    }

    #[inline]
    fn load_local(&mut self, slot: u16, ty: &Type) {
        let vt = self
            .lvar
            .get(slot as usize)
            .cloned()
            .flatten()
            .unwrap_or_else(|| self.vt(ty));
        match local_insn(local_kind(ty), false, slot) {
            Insn::Op(op) => self.op(op, 0, Some(vt)),
            insn => self.emit(insn, 0, Some(vt)),
        }
    }

    #[inline]
    fn load_local_id(&mut self, id: LocalId) {
        let slot = self.slot(id);
        if let Some(vt) = self.lvar.get(slot as usize).cloned().flatten() {
            let kind = match vt {
                VT::Long => LocalKind::Long,
                VT::Float => LocalKind::Float,
                VT::Double => LocalKind::Double,
                VT::Ref(_) | VT::Null | VT::UninitThis | VT::Uninit(_) => LocalKind::Reference,
                _ => LocalKind::Int,
            };
            match local_insn(kind, false, slot) {
                Insn::Op(op) => self.op(op, 0, Some(vt)),
                insn => self.emit(insn, 0, Some(vt)),
            }
            return;
        }
        let ty = self.local_ty(id);
        self.load_local(slot, &ty);
    }

    #[inline]
    fn store_local(&mut self, slot: u16, ty: &Type) {
        self.store_local_kind(slot, local_kind(ty), is_wide(ty));
    }

    #[inline]
    fn store_local_id(&mut self, slot: u16, id: LocalId) {
        let (kind, wide) = match self.tables.last() {
            Some(table) => {
                let ty = &table.vars[id.index()].ty;
                (local_kind(ty), is_wide(ty))
            }
            None => (LocalKind::Reference, false),
        };
        self.store_local_kind(slot, kind, wide);
    }

    #[inline]
    fn store_local_kind(&mut self, slot: u16, kind: LocalKind, wide: bool) {
        let insn = local_insn(kind, true, slot);
        match insn {
            Insn::Op(op) => self.op(op, 1, None),
            insn => self.emit(insn, 1, None),
        }
        if self.alive {
            if self.stored.len() <= slot as usize {
                self.stored.resize(slot as usize + 1, false);
            }
            self.stored[slot as usize] = true;
            self.state.define(slot as usize, true);
            if wide {
                self.state.define(slot as usize + 1, false);
            }
            let here_needed = self.scopes.iter().flatten().any(|v| {
                v.slot == slot
                    && (v.open_range.is_none()
                        && (!is_bound(&self.bound, v.start) || !v.ranges.is_empty()))
            });
            if here_needed {
                let label = self.raw_label();
                let pending: Vec<Label> = self
                    .scopes
                    .iter()
                    .flatten()
                    .filter(|v| v.slot == slot && !is_bound(&self.bound, v.start))
                    .map(|v| v.start)
                    .collect();
                for l in pending {
                    self.bind(l);
                }
                for scope in self.scopes.iter_mut().flatten() {
                    if scope.slot == slot
                        && scope.open_range.is_none()
                        && is_bound(&self.bound, scope.start)
                    {
                        let start = if scope.ranges.is_empty() {
                            scope.start
                        } else {
                            label
                        };
                        scope.open_range = Some((start, self.insns));
                    }
                }
            }
        }
    }

    fn array_load(&mut self, component: &Type) {
        let op = match component {
            Type::Primitive(PrimitiveType::Int) => Opcode::Iaload,
            Type::Primitive(PrimitiveType::Long) => Opcode::Laload,
            Type::Primitive(PrimitiveType::Float) => Opcode::Faload,
            Type::Primitive(PrimitiveType::Double) => Opcode::Daload,
            Type::Primitive(PrimitiveType::Byte) | Type::Primitive(PrimitiveType::Boolean) => {
                Opcode::Baload
            }
            Type::Primitive(PrimitiveType::Char) => Opcode::Caload,
            Type::Primitive(PrimitiveType::Short) => Opcode::Saload,
            _ => Opcode::Aaload,
        };
        let vt = self.vt(component);
        self.op(op, 2, Some(vt));
    }

    fn array_store(&mut self, component: &Type) {
        let op = match component {
            Type::Primitive(PrimitiveType::Int) => Opcode::Iastore,
            Type::Primitive(PrimitiveType::Long) => Opcode::Lastore,
            Type::Primitive(PrimitiveType::Float) => Opcode::Fastore,
            Type::Primitive(PrimitiveType::Double) => Opcode::Dastore,
            Type::Primitive(PrimitiveType::Byte) | Type::Primitive(PrimitiveType::Boolean) => {
                Opcode::Bastore
            }
            Type::Primitive(PrimitiveType::Char) => Opcode::Castore,
            Type::Primitive(PrimitiveType::Short) => Opcode::Sastore,
            _ => Opcode::Aastore,
        };
        self.op(op, 3, None);
    }

    fn pop_value(&mut self, ty: &Type) {
        match ty {
            Type::Void => {}
            t if is_wide(t) => self.op(Opcode::Pop2, 1, None),
            _ => self.op(Opcode::Pop, 1, None),
        }
    }

    fn inherited_object_method(&self, m: &MemberRef) -> bool {
        const OBJECT_METHODS: [(&str, &str); 9] = [
            ("equals", "(Ljava/lang/Object;)Z"),
            ("hashCode", "()I"),
            ("toString", "()Ljava/lang/String;"),
            ("getClass", "()Ljava/lang/Class;"),
            ("notify", "()V"),
            ("notifyAll", "()V"),
            ("wait", "()V"),
            ("wait", "(J)V"),
            ("wait", "(JI)V"),
        ];
        let (name, descriptor) = (m.name.as_str(), m.descriptor.as_str());
        if !OBJECT_METHODS.contains(&(name, descriptor)) {
            return false;
        }
        let object = self.model.class_name(m.owner).as_str() == "java/lang/Object";
        !object
            && self.model.self_and_supertypes(m.owner).is_ok_and(|types| {
                !types.into_iter().any(|t| {
                    self.model.class_name(t).as_str() != "java/lang/Object"
                        && self.model.declared_methods(t, name).is_ok_and(|ms| {
                            ms.into_iter().any(|id| {
                                self.model
                                    .method(id)
                                    .is_some_and(|mi| mi.descriptor.as_str() == descriptor)
                            })
                        })
                })
            })
    }

    #[inline]
    fn qualifying_class(
        &self,
        receiver: &Expr,
        field: &MemberRef,
    ) -> Option<merapi_model::ClassId> {
        let class = receiver.ty.class_id().filter(|&c| c != field.owner)?;
        let inherited = self.model.is_subclass(class, field.owner).unwrap_or(false);
        inherited.then_some(class)
    }

    fn member_ref(&mut self, m: &MemberRef, field: bool) -> u16 {
        if let Some(&i) = self.member_refs.get(&(*m, field)) {
            return i;
        }
        if !field && m.owner_is_interface && self.inherited_object_method(m) {
            let owner = self.model.class_name(m.owner);
            return self.pool.unique_interface_method_ref(
                owner.as_str(),
                m.name.as_str(),
                m.descriptor.as_str(),
            );
        }
        let owner = self.model.class_name(m.owner);
        let i = if field {
            self.pool
                .field_ref(owner.as_str(), m.name.as_str(), m.descriptor.as_str())
        } else if m.owner_is_interface {
            self.pool
                .interface_method_ref(owner.as_str(), m.name.as_str(), m.descriptor.as_str())
        } else {
            self.pool
                .method_ref(owner.as_str(), m.name.as_str(), m.descriptor.as_str())
        };
        self.member_refs.insert((*m, field), i);
        i
    }

    fn convert(&mut self, from: PrimitiveType, to: PrimitiveType) {
        use PrimitiveType::*;
        let promote = |p: PrimitiveType| match p {
            Byte | Short | Char | Boolean => Int,
            other => other,
        };
        let f = promote(from);
        let first = match (f, to) {
            (Int, Long) => Some((Opcode::I2l, VT::Long)),
            (Int, Float) => Some((Opcode::I2f, VT::Float)),
            (Int, Double) => Some((Opcode::I2d, VT::Double)),
            (Long, Int | Byte | Short | Char) => Some((Opcode::L2i, VT::Int)),
            (Long, Float) => Some((Opcode::L2f, VT::Float)),
            (Long, Double) => Some((Opcode::L2d, VT::Double)),
            (Float, Int | Byte | Short | Char) => Some((Opcode::F2i, VT::Int)),
            (Float, Long) => Some((Opcode::F2l, VT::Long)),
            (Float, Double) => Some((Opcode::F2d, VT::Double)),
            (Double, Int | Byte | Short | Char) => Some((Opcode::D2i, VT::Int)),
            (Double, Long) => Some((Opcode::D2l, VT::Long)),
            (Double, Float) => Some((Opcode::D2f, VT::Float)),
            _ => None,
        };
        if let Some((op, vt)) = first {
            self.op(op, 1, Some(vt));
        }
        let narrow = match to {
            Byte if from != Byte => Some(Opcode::I2b),
            Short if from != Short => Some(Opcode::I2s),
            Char if from != Char => Some(Opcode::I2c),
            Boolean if from == Int => Some(Opcode::I2b),
            _ => None,
        };
        if let Some(op) = narrow {
            self.op(op, 1, Some(VT::Int));
        }
    }

    fn box_value(&mut self, p: PrimitiveType) {
        let i = self.box_value_ref(p);
        let sym = self.box_symbol(p);
        self.op_const(Opcode::Invokestatic, i, 1, Some(VT::Ref(sym)));
    }

    fn unbox_value(&mut self, p: PrimitiveType) {
        let i = self.unbox_value_ref(p);
        let vt = self.vt(&Type::Primitive(p));
        self.op_const(Opcode::Invokevirtual, i, 1, Some(vt));
    }

    #[inline]
    fn op_const(&mut self, op: Opcode, index: u16, pop: usize, push: Option<VT>) {
        if !self.begin_op() {
            return;
        }
        self.code.constant(op, index);
        self.insns += 1;
        self.state.pop(pop);
        if let Some(vt) = push {
            self.state.push(vt);
        }
    }

    fn unboxed(&self, ty: &Type) -> Option<PrimitiveType> {
        let id = ty.class_id()?;
        let name = self.model.class_name(id);
        merapi_check::types::PRIMITIVES
            .iter()
            .copied()
            .find(|p| box_name(*p) == name.as_str())
    }

    fn coerce_value(&mut self, from: &Type, to: &Type) {
        if from == to || matches!(to, Type::Error) {
            return;
        }
        match (from, to) {
            (Type::Primitive(a), Type::Primitive(b)) => self.convert(*a, *b),
            (Type::Primitive(a), t) => {
                let p = self.unboxed(t).unwrap_or(*a);
                self.convert(*a, p);
                self.box_value(p);
            }
            (s, Type::Primitive(b)) => {
                let p = match self.unboxed(s) {
                    Some(p) => p,
                    None => {
                        let boxed = Type::class(
                            self.model
                                .enter_class(merapi_model::ModuleId::UNNAMED, box_name(*b)),
                        );
                        let c = self.class_ref(&boxed);
                        let vt = self.vt(&boxed);
                        self.op_const(Opcode::Checkcast, c, 1, Some(vt));
                        *b
                    }
                };
                self.unbox_value(p);
                self.convert(p, *b);
            }
            _ => {}
        }
    }

    #[inline]
    pub fn gen_discard(&mut self, e: &'u Expr) {
        match &e.kind {
            ExprKind::Assign { .. } | ExprKind::CompoundAssign { .. } | ExprKind::IncDec { .. } => {
                self.gen_assign(e, false)
            }
            ExprKind::Local(_) => {}
            _ => {
                self.gen_expr(e);
                self.pop_value(&e.ty);
            }
        }
    }

    fn mark_initialized(&mut self, from: &VT, to: VT) {
        for v in self.state.stack.iter_mut() {
            if v == from {
                *v = to.clone();
            }
        }
        for v in self.lvar.iter_mut().flatten() {
            if v == from {
                *v = to.clone();
            }
        }
    }

    fn arg_entries(&self, args: &[Expr]) -> usize {
        args.len()
    }

    #[inline]
    pub fn gen_expr(&mut self, e: &'u Expr) {
        let Some(start) = self.probe_start() else {
            return self.gen_expr_inner(e);
        };
        self.gen_expr_inner(e);
        self.probe_expression(e, start);
    }

    #[cold]
    fn probe_expression(&mut self, e: &Expr, start: usize) {
        if let ExprKind::Invoke { param_types, .. } = &e.kind
            && let Some(probe) = self.probe.as_mut()
            && probe.found.is_none()
            && let Some(flat) = param_types.iter().find_map(|ty| {
                let Type::Class(c) = ty else { return None };
                self.model
                    .is_missing(c.class)
                    .then(|| self.model.class_name(c.class))
            })
        {
            let full = flat.as_str().replace('/', ".");
            let owner = merapi_model::MissingOwner {
                flat,
                simple: full.rsplit('.').next().unwrap().to_owned(),
                full,
                bad_source: None,
            };
            probe.found = Some(((vec![owner], flat), Some(e.pos)));
        }
        if !matches!(
            e.kind,
            ExprKind::StaticField { .. } | ExprKind::Field { .. } | ExprKind::Assign { .. }
        ) {
            self.probe_end(start, e.pos);
        }
    }

    #[inline]
    fn probe_start(&self) -> Option<usize> {
        self.probe
            .as_ref()
            .filter(|p| p.found.is_none())
            .map(|_| self.pool.len())
    }

    #[inline]
    fn probe_end(&mut self, start: usize, pos: TextSize) {
        let end = self.pool.len();
        if end == start {
            return;
        }
        if let Some(probe) = self.probe.as_mut()
            && probe.found.is_none()
            && let Some(outer) =
                crate::missing_enclosing_in(self.model, self.pool, start, end, probe)
        {
            probe.found = Some((outer, Some(pos)));
        }
    }

    fn gen_expr_inner(&mut self, e: &'u Expr) {
        {
            let mut cur = e;
            while let ExprKind::Seq { then, .. } = &cur.kind {
                cur = then;
            }
            if matches!(cur.kind, ExprKind::Invoke { .. })
                && !cur.annos.is_empty()
                && !self.invoke_annos_seen.contains(&cur.pos)
            {
                self.invoke_annos_seen.push(cur.pos);
                let at = self.code.here();
                self.record_annos(cur, at);
            }
        }
        if let ExprKind::Field {
            receiver, field, ..
        } = &e.kind
            && matches!(receiver.kind, ExprKind::This)
            && let Some((slot, ty)) = self.redirect(field, true)
        {
            self.load_local(slot, &ty);
            return;
        }
        if let ExprKind::Invoke {
            kind: InvokeKind::Special,
            receiver: Some(receiver),
            method,
            args,
            ..
        } = &e.kind
            && self.proxies_active
            && method.name.as_str() == "<init>"
            && matches!(receiver.kind, ExprKind::This)
        {
            self.proxied_ctor_call(e, receiver, method, args);
            return;
        }
        if let Some(c) = &e.constant {
            if self.is_alive() {
                self.refs.visit(self.pool, e, &mut self.const_refs);
                self.check_string_expr(e);
            }
            self.push_const(c, &e.ty);
            if !e.annos.is_empty() {
                let at = self.here();
                self.record_annos(e, at);
            }
            return;
        }
        match &e.kind {
            ExprKind::Const => {}
            ExprKind::Error => {
                self.internal_error = Some("an erroneous expression reached code generation");
            }
            ExprKind::ClassLit(ty) => {
                self.check_dimensions(e.pos, ty);
                let class_vt = VT::Ref(self.class_symbol());
                match ty {
                    Type::Primitive(p) => {
                        let owner = box_name(*p);
                        let i = self.pool.field_ref(owner, "TYPE", "Ljava/lang/Class;");
                        self.op_const(Opcode::Getstatic, i, 0, Some(class_vt));
                    }
                    Type::Void => {
                        let i = self
                            .pool
                            .field_ref("java/lang/Void", "TYPE", "Ljava/lang/Class;");
                        self.op_const(Opcode::Getstatic, i, 0, Some(class_vt));
                    }
                    other => {
                        let c = self.class_ref(other);
                        self.emit(
                            Insn::Ldc {
                                index: c,
                                wide: false,
                            },
                            0,
                            Some(class_vt),
                        );
                    }
                }
            }
            ExprKind::AssertionsDisabled => {
                let i =
                    self.pool
                        .field_ref(self.assertions_owner.as_str(), "$assertionsDisabled", "Z");
                self.op_const(Opcode::Getstatic, i, 0, Some(VT::Int));
            }
            ExprKind::Null => self.op(Opcode::AconstNull, 0, Some(VT::Null)),
            ExprKind::OuterThis { .. } | ExprKind::Captured { .. } => {
                self.internal_error =
                    Some("an outer instance or captured variable was not lowered");
                self.emit(Insn::Op(Opcode::AconstNull), 0, Some(VT::Null));
            }
            ExprKind::Bootstrap(call) => {
                for a in &call.args {
                    self.gen_expr(a);
                }
                self.stat_begin(e.pos);
                let mut bsm_args = Vec::new();
                for a in &call.static_args {
                    let i = match a {
                        BootstrapArg::Class(c) => Loadable::Class(self.model.class_name(*c)),
                        BootstrapArg::String(s) => {
                            Loadable::String(s.as_str().encode_utf16().collect())
                        }
                        BootstrapArg::Utf16(units) => Loadable::String(units.clone()),
                        BootstrapArg::GetField(f) => Loadable::Handle(
                            method_handle_kind::GET_FIELD,
                            crate::bsm::Member::Ref(*f, true),
                        ),
                        BootstrapArg::GetStatic(f) => Loadable::Handle(
                            method_handle_kind::GET_STATIC,
                            crate::bsm::Member::Ref(*f, true),
                        ),
                        BootstrapArg::Int(v) => Loadable::Int(*v),
                        BootstrapArg::Long(v) => Loadable::Long(*v),
                        BootstrapArg::Float(v) => Loadable::Float(*v),
                        BootstrapArg::Double(v) => Loadable::Double(*v),
                        BootstrapArg::EnumDesc { class, name } => {
                            crate::bsm::enum_desc(*class, *name)
                        }
                        BootstrapArg::PrimitiveClass(c) => crate::bsm::primitive_class(*c),
                        BootstrapArg::Boolean(value) => crate::bsm::boolean_constant(*value),
                    };
                    bsm_args.push(i);
                }
                let bsm = self.bsms.index(crate::bsm::Bsm {
                    handle: crate::bsm::Member::Ref(call.bootstrap, false),
                    args: bsm_args,
                });
                let indy =
                    self.pool
                        .invoke_dynamic(bsm, call.name.as_str(), call.descriptor.as_str());
                self.uses_indy = true;
                let push = if matches!(e.ty, Type::Void) {
                    None
                } else {
                    Some(self.vt(&e.ty))
                };
                let pops = self.arg_entries(&call.args);
                self.emit(Insn::InvokeDynamic(indy), pops, push);
            }
            ExprKind::NullCheck(inner) => {
                self.gen_expr(inner);
                if self.constant_of(inner).is_none() {
                    self.null_check(e.pos);
                }
            }
            ExprKind::SelectorCheck(inner) => {
                self.gen_expr(inner);
                if self.constant_of(inner).is_none() {
                    self.duplicate(e.pos);
                    self.reject_null(false);
                }
            }
            ExprKind::Local(id) => {
                self.load_local_id(*id);
                self.record_annos_here(e);
            }
            ExprKind::This => {
                let vt = self
                    .lvar
                    .first()
                    .cloned()
                    .flatten()
                    .unwrap_or(VT::Ref(self.class_name));
                self.emit(Insn::Op(Opcode::Aload0), 0, Some(vt));
                self.record_annos_here(e);
            }
            ExprKind::StaticField { field: f, .. } => {
                let i = self.member_ref(f, true);
                let vt = self.vt(&e.ty);
                self.op_const(Opcode::Getstatic, i, 0, Some(vt));
            }
            ExprKind::Field {
                receiver,
                field,
                inline,
                ..
            } => {
                self.gen_expr(receiver);
                if let Some(c) = inline {
                    self.null_check_consuming(receiver.pos);
                    self.check_string(e.pos, c);
                    self.push_const(c, &e.ty);
                    self.record_annos_here(e);
                    return;
                }
                let i = self.member_ref(field, true);
                let vt = self.vt(&e.ty);
                self.op_const(Opcode::Getfield, i, 1, Some(vt));
            }
            ExprKind::ArrayLength(a) => {
                self.gen_expr(a);
                self.op(Opcode::Arraylength, 1, Some(VT::Int));
            }
            ExprKind::ArrayElement { array, index } => {
                self.gen_expr(array);
                self.gen_expr(index);
                self.array_load(&e.ty);
            }
            ExprKind::Invoke {
                kind,
                receiver,
                method,
                args,
                ..
            } => {
                let guarded = std::mem::take(&mut self.guarded);
                let mut pops = self.arg_entries(args);
                let mut receiver_vt = None;
                if let Some(r) = receiver {
                    self.gen_expr(r);
                    receiver_vt = self.state.top().cloned();
                    pops += 1;
                }
                for a in args {
                    self.gen_expr(a);
                }
                self.stat_begin(e.pos);
                let i = self.member_ref(method, false);
                let push = if matches!(e.ty, Type::Void) {
                    None
                } else {
                    Some(self.vt(&e.ty))
                };
                let ctor_call =
                    method.name.as_str() == "<init>" && receiver_vt == Some(VT::UninitThis);
                if ctor_call && !guarded {
                    self.flush_pattern_catch(e.pos);
                }
                let range_start = guarded.then(|| {
                    let l = self.here();
                    (l, self.insns)
                });
                match kind {
                    InvokeKind::Static => self.op_const(Opcode::Invokestatic, i, pops, push),
                    InvokeKind::Virtual => self.op_const(Opcode::Invokevirtual, i, pops, push),
                    InvokeKind::Special => self.op_const(Opcode::Invokespecial, i, pops, push),
                    InvokeKind::Interface => {
                        let count: usize =
                            1 + args.iter().map(|a| width(&a.ty) as usize).sum::<usize>();
                        self.emit(
                            Insn::InvokeInterface {
                                index: i,
                                count: count.min(255) as u8,
                            },
                            pops,
                            push,
                        );
                    }
                }
                if let Some(start) = range_start {
                    let l = self.here();
                    let end = (l, self.insns);
                    if let Some(top) = self.pm_catches.last_mut() {
                        top.1.push((start, end));
                    }
                }
                if ctor_call {
                    self.mark_initialized(&VT::UninitThis, VT::Ref(self.class_name));
                    self.restart_pattern_catch();
                }
            }
            ExprKind::Guarded(inner) => {
                self.guarded = true;
                self.gen_expr(inner);
                self.guarded = false;
            }
            ExprKind::New {
                class, ctor, args, ..
            } => {
                let label = self.here();
                self.record_annos(e, label);
                let name = self.model.class_name(*class);
                let c = self.class_index(name);
                self.op_const(Opcode::New, c, 0, Some(VT::Uninit(label)));
                self.op(Opcode::Dup, 0, Some(VT::Uninit(label)));
                for a in args {
                    self.gen_expr(a);
                }
                let i = self.member_ref(ctor, false);
                self.op_const(Opcode::Invokespecial, i, args.len() + 1, None);
                let vt = self.vt(&e.ty);
                self.mark_initialized(&VT::Uninit(label), vt);
            }
            ExprKind::NewArray { dims } => {
                self.check_dimensions(e.pos, &e.ty);
                self.record_annos_here(e);
                for d in dims {
                    self.gen_expr(d);
                }
                let vt = self.vt(&e.ty);
                if dims.len() == 1 {
                    let component = match &e.ty {
                        Type::Array(c) => (**c).clone(),
                        _ => Type::Error,
                    };
                    self.new_array(&component, vt);
                } else {
                    let c = self.class_ref(&e.ty);
                    self.emit(
                        Insn::MultiANewArray {
                            index: c,
                            dimensions: dims.len() as u8,
                        },
                        dims.len(),
                        Some(vt),
                    );
                }
            }
            ExprKind::ArrayLiteral { elements } => {
                self.check_dimensions(e.pos, &e.ty);
                self.record_annos_here(e);
                let component = match &e.ty {
                    Type::Array(c) => (**c).clone(),
                    _ => Type::Error,
                };
                self.push_const(
                    &Const::Int(elements.len() as i32),
                    &Type::Primitive(PrimitiveType::Int),
                );
                let vt = self.vt(&e.ty);
                self.new_array(&component, vt.clone());
                for (i, el) in elements.iter().enumerate() {
                    self.op(Opcode::Dup, 0, Some(vt.clone()));
                    self.push_const(&Const::Int(i as i32), &Type::Primitive(PrimitiveType::Int));
                    self.gen_expr(el);
                    self.array_store(&component);
                }
            }
            ExprKind::Unary { op, operand } => {
                self.gen_expr(operand);
                let p = prim(&e.ty).unwrap_or(PrimitiveType::Int);
                let vt = self.vt(&e.ty);
                match op {
                    UnaryOp::Plus => {}
                    UnaryOp::Neg => {
                        let o = match p {
                            PrimitiveType::Long => Opcode::Lneg,
                            PrimitiveType::Float => Opcode::Fneg,
                            PrimitiveType::Double => Opcode::Dneg,
                            _ => Opcode::Ineg,
                        };
                        self.op(o, 1, Some(vt));
                    }
                    UnaryOp::BitNot => {
                        if p == PrimitiveType::Long {
                            self.push_const(&Const::Long(-1), &e.ty);
                            self.op(Opcode::Lxor, 2, Some(vt));
                        } else {
                            self.push_const(&Const::Int(-1), &e.ty);
                            self.op(Opcode::Ixor, 2, Some(vt));
                        }
                    }
                }
            }
            ExprKind::Binary {
                op,
                operand,
                lhs,
                rhs,
            } if !op.is_comparison() => {
                self.gen_expr(lhs);
                self.gen_expr(rhs);
                let vt = self.vt(&e.ty);
                self.op(arith(*op, *operand), 2, Some(vt));
            }
            ExprKind::CondAnd(lhs, rhs) if self.decides(lhs, true) => self.gen_expr(rhs),
            ExprKind::CondOr(lhs, rhs) if self.decides(lhs, false) => self.gen_expr(rhs),
            ExprKind::Not(_)
            | ExprKind::CondAnd(..)
            | ExprKind::CondOr(..)
            | ExprKind::Binary { .. }
            | ExprKind::RefCompare { .. } => {
                let c = self.gen_cond(e);
                self.load_cond(c);
            }
            ExprKind::InstanceOf { expr, test } if test.is_primitive() && expr.ty == *test => {
                if !matches!(expr.kind, ExprKind::Local(_)) {
                    self.gen_discard(expr);
                }
                self.op(Opcode::Iconst1, 0, Some(VT::Int));
            }
            ExprKind::InstanceOf { expr, test } => {
                self.check_dimensions(e.pos, test);
                self.gen_expr(expr);
                self.record_annos_here(e);
                let c = self.class_ref(test);
                self.op_const(Opcode::Instanceof, c, 1, Some(VT::Int));
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                parens,
            } => self.gen_conditional((cond, then, otherwise), parens, &e.ty, None),
            ExprKind::Switch(sw) => {
                self.resolve_pending();
                self.gen_switch_expr(sw, &e.ty, None);
            }
            ExprKind::Let { stmts, expr } => {
                self.resolve_pending();
                if e.literal {
                    self.stat_begin(e.pos);
                }
                let limit = self.open_scope();
                for st in stmts {
                    self.gen_stmt(st);
                }
                self.gen_expr(expr);
                self.close_scope(limit);
            }
            ExprKind::PatternTest { .. } => {}
            ExprKind::CheckCast(inner) => {
                self.check_dimensions(e.pos, &e.ty);
                let at = self.code.new_label();
                self.record_annos(e, at);
                let before = self.code_annos.len();
                self.gen_expr(inner);
                let noop = e.is_noop_cast() || e.ty.is_primitive();
                if !noop {
                    self.resolve_pending();
                }
                self.code.bind(at);
                self.mark_bound(at);
                for entry in &mut self.code_annos[before..] {
                    if entry.2 == 0x49
                        && let TargetInfo::TypeArgument { offset, .. } = &mut entry.3
                    {
                        *offset = at;
                    }
                }
                if !noop {
                    let c = self.class_ref(&e.ty);
                    let vt = self.vt(&e.ty);
                    self.op_const(Opcode::Checkcast, c, 1, Some(vt));
                }
            }
            ExprKind::Convert { expr, from, to } => {
                let conversion = Conversion {
                    rounded: None,
                    exact: false,
                    to: *to,
                };
                self.gen_converted(expr, *from, conversion)
            }
            ExprKind::Box { expr, prim } => {
                self.gen_expr(expr);
                self.stat_begin(converted_start(e, expr));
                self.box_value(*prim);
            }
            ExprKind::Unbox { expr, prim } => {
                self.gen_expr(expr);
                self.stat_begin(converted_start(e, expr));
                self.unbox_value(*prim);
            }
            ExprKind::StringConcat(parts) => self.concat(parts, None),
            ExprKind::Seq { first, then } => {
                let let_var = match &first.kind {
                    ExprKind::Assign { target, .. } => match target.kind {
                        ExprKind::Local(id) => self
                            .tables
                            .last()
                            .is_some_and(|t| t.slots[id.index()].is_none()),
                        _ => false,
                    },
                    _ => false,
                };
                if let_var {
                    let saved = self.open_scope();
                    if first.literal {
                        self.stat_begin(first.pos);
                    }
                    self.gen_discard(first);
                    self.gen_expr(then);
                    self.close_scope(saved);
                } else {
                    self.gen_expr(first);
                    self.pop_value(&first.ty);
                    if let ExprKind::StaticField { .. } = &then.kind
                        && let Some(c) = &then.constant
                    {
                        self.check_string(e.pos, c);
                        self.push_const(c, &then.ty);
                        if !then.annos.is_empty() {
                            let at = self.here();
                            self.record_annos(then, at);
                        }
                    } else if let ExprKind::StaticField { field, .. } = &then.kind
                        && field.owner_is_interface
                        && let Some(owner) = self.qualifying_class(first, field)
                    {
                        let field = MemberRef {
                            owner,
                            owner_is_interface: false,
                            ..*field
                        };
                        let i = self.member_ref(&field, true);
                        let vt = self.vt(&then.ty);
                        self.op_const(Opcode::Getstatic, i, 0, Some(vt));
                    } else {
                        self.gen_expr(then);
                    }
                }
            }
            ExprKind::Assign { .. } | ExprKind::CompoundAssign { .. } | ExprKind::IncDec { .. } => {
                self.gen_assign(e, true)
            }
            ExprKind::Indy(indy) => {
                if !e.annos.is_empty() {
                    let at = self.code.here();
                    self.record_annos(e, at);
                }
                self.gen_indy(indy)
            }
            ExprKind::Lambda(_) | ExprKind::MethodRef(_) => {}
        }
    }

    fn gen_conditional(
        &mut self,
        (cond, then, otherwise): (&'u Expr, &'u Expr, &'u Expr),
        parens: &merapi_check::ir::ParenPositions,
        ty: &Type,
        converted: Option<Conversion>,
    ) {
        let paren = |i: usize| parens.as_ref().and_then(|p| p[i]);
        let mut converted = converted;
        if let Type::Primitive(p) = ty
            && (has_reference_result(then) || has_reference_result(otherwise))
        {
            converted = Some(Conversion {
                rounded: None,
                exact: true,
                to: converted.map_or(*p, |c| c.to),
            });
        }
        if let Some(kept) = self.pruned_branch(cond, then, otherwise) {
            return self.gen_result(kept, converted);
        }
        self.stat_begin(paren(0).unwrap_or(cond.pos));
        let c = self.lowered_cond(cond, then, otherwise);
        let else_chain = self.jump_false(&c);
        let mut then_exit = Chain::default();
        let vt = match converted {
            Some(c) => self.vt(&Type::Primitive(c.to)),
            None => self.vt(ty),
        };
        if !c.is_false() {
            self.resolve(c.true_jumps);
            self.stat_begin(paren(1).unwrap_or_else(|| self.kept_pos(then)));
            self.gen_result(then, converted);
            self.force_stack_top(&vt);
            then_exit = self.branch(Opcode::Goto);
        }
        if !else_chain.is_empty() {
            self.resolve(else_chain);
            self.stat_begin(paren(2).unwrap_or_else(|| self.kept_pos(otherwise)));
            self.gen_result(otherwise, converted);
            self.force_stack_top(&vt);
        }
        self.resolve(then_exit);
    }

    fn gen_result(&mut self, e: &'u Expr, converted: Option<Conversion>) {
        let (Some(conversion), Type::Primitive(ty)) = (converted, &e.ty) else {
            return self.gen_expr(e);
        };
        match &e.kind {
            ExprKind::Convert { expr, from, .. } if e.literal && e.constant.is_none() => {
                let rounded = if !conversion.exact && loses_precision(*from, *ty) {
                    Some(*ty)
                } else {
                    conversion.rounded
                };
                self.gen_converted(
                    expr,
                    *from,
                    Conversion {
                        rounded,
                        ..conversion
                    },
                )
            }
            _ => self.gen_converted(e, *ty, conversion),
        }
    }

    fn gen_converted(&mut self, e: &'u Expr, from: PrimitiveType, conversion: Conversion) {
        let Conversion { rounded, exact, to } = conversion;
        if let Some(c) = self.constant_of(e) {
            let c = match rounded {
                Some(p) => merapi_check::constfold::convert(c, p),
                None => Some(c.clone()),
            };
            if let Some(c) = c.and_then(|c| merapi_check::constfold::convert(&c, to)) {
                if self.is_alive() {
                    self.refs.visit(self.pool, e, &mut self.const_refs);
                }
                return self.push_const(&c, &Type::Primitive(to));
            }
        }
        if e.literal {
            match &e.kind {
                ExprKind::Conditional {
                    cond,
                    then,
                    otherwise,
                    parens,
                } if !self.lowers_to_cast(cond, then, otherwise) => {
                    return self.gen_conditional(
                        (cond, then, otherwise),
                        parens,
                        &e.ty,
                        Some(conversion),
                    );
                }
                ExprKind::Switch(sw) if flowgen::converts_results(sw, from, to, exact) => {
                    self.resolve_pending();
                    return self.gen_switch_expr(sw, &e.ty, Some(conversion));
                }
                _ => {}
            }
        }
        self.gen_expr(e);
        match rounded.filter(|p| loses_precision(from, *p)) {
            Some(p) => {
                self.convert(from, p);
                self.convert(p, to);
            }
            None => self.convert(from, to),
        }
    }

    fn pruned_branch<'e>(
        &self,
        cond: &Expr,
        then: &'e Expr,
        otherwise: &'e Expr,
    ) -> Option<&'e Expr> {
        let (kept, dropped) = match cond.constant.as_ref().and_then(Const::as_bool)? {
            true => (then, otherwise),
            false => (otherwise, then),
        };
        (!self.opts.ecj && self.refs.prunes_expr(cond, dropped)).then_some(kept)
    }

    fn decides(&self, lhs: &Expr, value: bool) -> bool {
        !self.opts.ecj && lhs.constant.as_ref().and_then(Const::as_bool) == Some(value)
    }

    fn kept_pos(&self, e: &Expr) -> TextSize {
        match &e.kind {
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                parens,
            } => self
                .pruned_branch(cond, then, otherwise)
                .map_or(e.pos, |kept| {
                    let branch = 1 + usize::from(std::ptr::eq(kept, &**otherwise));
                    let paren = parens.as_ref().and_then(|p| p[branch]);
                    paren.unwrap_or_else(|| self.kept_pos(kept))
                }),
            _ => e.pos,
        }
    }

    fn flatten_concat(&self, parts: &'u [Expr]) -> Vec<&'u Expr> {
        let mut flat = Vec::with_capacity(parts.len());
        for part in parts {
            let mut inner = part;
            while let ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } = &inner.kind
                && inner.constant.is_none()
                && let Some(kept) = self.pruned_branch(cond, then, otherwise)
                && kept.ty == inner.ty
            {
                inner = kept;
            }
            match &inner.kind {
                ExprKind::StringConcat(nested)
                    if inner.constant.is_none() && !std::ptr::eq(inner, part) =>
                {
                    flat.extend(self.flatten_concat(nested));
                }
                _ => flat.push(part),
            }
        }
        flat
    }

    fn lowers_to_cast(&self, cond: &Expr, then: &Expr, otherwise: &Expr) -> bool {
        let (kept, dropped) = match cond.constant.as_ref().and_then(Const::as_bool) {
            Some(true) => (then, otherwise),
            Some(false) => (otherwise, then),
            None => return false,
        };
        matches!(kept.kind, ExprKind::Convert { .. })
            && kept.literal
            && self.refs.prunes_expr(cond, dropped)
    }

    fn reject_null(&mut self, get_class: bool) {
        if get_class {
            let i = self
                .pool
                .method_ref("java/lang/Object", "getClass", "()Ljava/lang/Class;");
            let class = Symbol::intern("java/lang/Class");
            self.op_const(Opcode::Invokevirtual, i, 1, Some(VT::Ref(class)));
        } else {
            let i = self.require_non_null_ref();
            let obj = self.object_symbol();
            self.op_const(Opcode::Invokestatic, i, 1, Some(VT::Ref(obj)));
        }
        self.op(Opcode::Pop, 1, None);
    }

    fn duplicate(&mut self, pos: TextSize) {
        self.resolve_pending();
        let top = self.state.top().cloned().unwrap_or(VT::Null);
        self.op(Opcode::Dup, 0, Some(top));
        self.stat_begin(pos);
    }

    fn null_check(&mut self, pos: TextSize) {
        self.duplicate(pos);
        self.reject_null(self.opts.ecj);
    }

    fn null_check_consuming(&mut self, pos: TextSize) {
        self.stat_begin(pos);
        self.reject_null(self.opts.ecj);
    }

    fn inline_constant_cond(&mut self, e: &'u Expr) -> Option<Cond> {
        match &e.kind {
            ExprKind::Field {
                receiver,
                field,
                inline: Some(c),
                ..
            } => {
                if matches!(receiver.kind, ExprKind::This) && self.redirect(field, true).is_some() {
                    return None;
                }
                let cond = Cond::new(if c.as_bool() == Some(true) {
                    CondOp::Always
                } else {
                    CondOp::Never
                });
                if self.is_alive() {
                    self.gen_expr(receiver);
                    self.null_check_consuming(receiver.pos);
                }
                Some(cond)
            }
            ExprKind::Seq { first, then } => {
                let ExprKind::StaticField { .. } = &then.kind else {
                    return None;
                };
                let c = then.constant.as_ref()?;
                let cond = Cond::new(if c.as_bool() == Some(true) {
                    CondOp::Always
                } else {
                    CondOp::Never
                });
                if self.is_alive() {
                    self.gen_expr(first);
                    self.pop_value(&first.ty);
                }
                Some(cond)
            }
            _ => None,
        }
    }

    fn gen_indy(&mut self, indy: &'u Indy) {
        for a in &indy.args {
            self.gen_expr(a);
        }
        let f = &indy.func;
        let alt = f.alt;
        let bsm_desc = if alt {
            "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;[Ljava/lang/Object;)Ljava/lang/invoke/CallSite;"
        } else {
            "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodHandle;Ljava/lang/invoke/MethodType;)Ljava/lang/invoke/CallSite;"
        };
        let factory = crate::bsm::Member::Fixed {
            owner: "java/lang/invoke/LambdaMetafactory",
            name: if alt { "altMetafactory" } else { "metafactory" },
            descriptor: bsm_desc,
            interface: false,
        };
        let sam = Loadable::MethodType(f.sam_desc);
        let implementation = Loadable::Handle(
            indy.handle.code(),
            crate::bsm::Member::Ref(indy.implementation, false),
        );
        let instantiated = Loadable::MethodType(f.inst_desc);
        let mut args = vec![sam, implementation, instantiated];
        if alt {
            let mut flags = 0;
            if f.serializable {
                flags |= 1;
            }
            if !f.markers.is_empty() {
                flags |= 2;
            }
            if f.has_bridges {
                flags |= 4;
            }
            args.push(Loadable::Int(flags));
            if !f.markers.is_empty() {
                args.push(Loadable::Int(f.markers.len() as i32));
                for &m in &f.markers {
                    args.push(Loadable::Class(self.model.class_name(m)));
                }
            }
            if flags & 4 != 0 {
                args.push(Loadable::Int(f.bridges.len() as i32));
                for b in &f.bridges {
                    args.push(Loadable::MethodType(*b));
                }
            }
        }
        let bsm = self.bsms.index(crate::bsm::Bsm {
            handle: factory,
            args,
        });
        let call = self
            .pool
            .invoke_dynamic(bsm, f.sam_name.as_str(), indy.descriptor.as_str());
        self.uses_indy = true;
        let iface = self.model.class_name(f.iface);
        self.emit(
            Insn::InvokeDynamic(call),
            self.arg_entries(&indy.args),
            Some(VT::Ref(iface)),
        );
    }

    fn new_array(&mut self, component: &Type, vt: VT) {
        match component {
            Type::Primitive(p) => {
                let t = match p {
                    PrimitiveType::Boolean => array_type::BOOLEAN,
                    PrimitiveType::Char => array_type::CHAR,
                    PrimitiveType::Float => array_type::FLOAT,
                    PrimitiveType::Double => array_type::DOUBLE,
                    PrimitiveType::Byte => array_type::BYTE,
                    PrimitiveType::Short => array_type::SHORT,
                    PrimitiveType::Int => array_type::INT,
                    PrimitiveType::Long => array_type::LONG,
                };
                self.emit(Insn::NewArray(t), 1, Some(vt));
            }
            other => {
                let c = self.class_ref(other);
                self.op_const(Opcode::Anewarray, c, 1, Some(vt));
            }
        }
    }

    fn lv_prepare(&mut self, target: &'u Expr) -> Lv {
        if let ExprKind::Field {
            receiver, field, ..
        } = &target.kind
            && matches!(receiver.kind, ExprKind::This)
            && let Some((slot, ty)) = self.redirect(field, false)
        {
            return Lv::Local(slot, ty);
        }
        match &target.kind {
            ExprKind::Local(id) => Lv::Local(self.slot_or_declare(*id), self.local_ty(*id)),
            ExprKind::StaticField { field: f, .. } => Lv::Static(*f, target.ty.clone()),
            ExprKind::Field {
                receiver, field, ..
            } => {
                self.gen_expr(receiver);
                Lv::Field(*field, target.ty.clone())
            }
            ExprKind::ArrayElement { array, index } => {
                self.gen_expr(array);
                self.gen_expr(index);
                Lv::Array(target.ty.clone())
            }
            ExprKind::Seq { first, then } => {
                self.gen_expr(first);
                self.pop_value(&first.ty);
                self.lv_prepare(then)
            }
            _ => Lv::Local(0, Type::Error),
        }
    }

    fn lv_dup_receiver(&mut self, lv: &Lv) {
        match lv {
            Lv::Field(..) => {
                let top = self.state.top().cloned().unwrap_or(VT::Null);
                self.op(Opcode::Dup, 0, Some(top));
            }
            Lv::Array(_) => {
                let n = self.state.stack.len();
                let pair: Vec<VT> = self.state.stack[n.saturating_sub(2)..].to_vec();
                self.op(Opcode::Dup2, 0, None);
                if self.alive {
                    self.state.stack.extend(pair);
                }
            }
            _ => {}
        }
    }

    fn lv_load(&mut self, lv: &Lv) {
        match lv {
            Lv::Local(slot, ty) => self.load_local(*slot, ty),
            Lv::Static(f, ty) => {
                let i = self.member_ref(f, true);
                let vt = self.vt(ty);
                self.op_const(Opcode::Getstatic, i, 0, Some(vt));
            }
            Lv::Field(f, ty) => {
                let i = self.member_ref(f, true);
                let vt = self.vt(ty);
                self.op_const(Opcode::Getfield, i, 1, Some(vt));
            }
            Lv::Array(ty) => self.array_load(ty),
        }
    }

    fn lv_store(&mut self, lv: &Lv) {
        match lv {
            Lv::Local(slot, ty) => self.store_local(*slot, ty),
            Lv::Static(f, _) => {
                let i = self.member_ref(f, true);
                self.op_const(Opcode::Putstatic, i, 1, None);
            }
            Lv::Field(f, _) => self.putfield(f),
            Lv::Array(ty) => self.array_store(ty),
        }
    }

    fn dup_under(&mut self, depth: usize) {
        self.resolve_pending();
        let Some(top) = self.state.top().cloned() else {
            return;
        };
        let wide = top.is_wide();
        let n = self.state.stack.len();
        let under: usize = self.state.stack[n.saturating_sub(1 + depth)..n - 1]
            .iter()
            .map(|v| if v.is_wide() { 2 } else { 1 })
            .sum();
        let op = match (wide, under) {
            (false, 0) => Opcode::Dup,
            (false, 1) => Opcode::DupX1,
            (false, _) => Opcode::DupX2,
            (true, 0) => Opcode::Dup2,
            (true, 1) => Opcode::Dup2X1,
            (true, _) => Opcode::Dup2X2,
        };
        let alive = self.alive;
        self.op(op, 0, None);
        if alive {
            let at = self.state.stack.len() - 1 - depth;
            self.state.stack.insert(at, top);
        }
    }

    fn view_type(&self, e: &Expr, lv: &Lv) -> Type {
        let stored = lv.ty();
        if e.ty.is_primitive()
            || stored.is_primitive()
            || matches!(e.ty, Type::Error | Type::Null | Type::Void)
            || e.ty == *stored
        {
            return stored.clone();
        }
        let erased = e.ty.erasure(self.model);
        debug_assert!(
            erased == e.ty,
            "compound assignment view type {:?} is not erased",
            e.ty
        );
        erased
    }

    fn lv_load_as(&mut self, lv: &Lv, view: &Type) {
        self.lv_load(lv);
        if view != lv.ty() {
            let c = self.class_ref(view);
            let vt = self.vt(view);
            self.op_const(Opcode::Checkcast, c, 1, Some(vt));
        }
    }

    fn gen_assign(&mut self, e: &'u Expr, need: bool) {
        match &e.kind {
            ExprKind::Assign { target, value } => {
                let lv = self.lv_prepare(target);
                self.gen_expr(value);
                if need {
                    self.dup_under(lv.receiver_entries());
                }
                self.lv_store(&lv);
            }
            ExprKind::CompoundAssign {
                op,
                operand,
                target,
                value,
                ..
            } => {
                if *operand == Operand::String
                    && (self.opts.major_version < 53 || self.opts.string_concat_inline)
                {
                    self.string_builder_start();
                    let lv = self.lv_prepare(target);
                    let ty = lv.ty().clone();
                    match lv.receiver_entries() {
                        1 => self.dup_under(1),
                        2 => {
                            let n = self.state.stack.len();
                            let pair: Vec<VT> = self.state.stack[n.saturating_sub(2)..].to_vec();
                            self.op(Opcode::Dup2X1, 0, None);
                            if self.alive && n >= 3 {
                                for v in pair.into_iter().rev() {
                                    self.state.stack.insert(n - 3, v);
                                }
                            }
                        }
                        _ => {}
                    }
                    self.lv_load_as(&lv, &ty);
                    self.append(&ty);
                    self.append_all(concat_parts(value));
                    self.string_builder_end();
                    if need {
                        self.dup_under(lv.receiver_entries());
                    }
                    self.lv_store(&lv);
                    return;
                }
                let lv = self.lv_prepare(target);
                let ty = self.view_type(e, &lv);
                if let (
                    Lv::Local(slot, Type::Primitive(PrimitiveType::Int)),
                    Some(Const::Int(v)),
                    true,
                ) = (
                    &lv,
                    &self.folded_step(value),
                    matches!(op, BinaryOp::Add | BinaryOp::Sub),
                ) {
                    let delta = if *op == BinaryOp::Sub {
                        v.wrapping_neg()
                    } else {
                        *v
                    };
                    if let Ok(d) = i16::try_from(delta) {
                        let slot = *slot;
                        self.emit(
                            Insn::Iinc {
                                index: slot,
                                delta: d,
                                wide: false,
                            },
                            0,
                            None,
                        );
                        if need {
                            self.load_local(slot, &ty);
                        }
                        return;
                    }
                }
                if let Some(slot) = self.small_local(&lv)
                    && *operand == Operand::Prim(PrimitiveType::Int)
                    && let Some(Const::Int(v)) = &self.folded_step(value)
                    && matches!(op, BinaryOp::Add | BinaryOp::Sub)
                {
                    let delta = match op {
                        BinaryOp::Sub => v.wrapping_neg(),
                        _ => *v,
                    };
                    let step = Const::Int(delta.wrapping_abs());
                    self.increment_small_local(slot, &ty, &step, delta >= 0);
                    if need {
                        self.load_local(slot, &ty);
                    }
                    return;
                }
                self.lv_dup_receiver(&lv);
                match operand {
                    Operand::String => {
                        let stored = lv.ty().clone();
                        self.lv_load_as(&lv, &stored);
                        self.concat(concat_parts(value), Some((stored, ty.clone())));
                    }
                    Operand::Prim(p) => {
                        self.lv_load_as(&lv, &ty);
                        let pt = Type::Primitive(*p);
                        self.coerce_value(&ty, &pt);
                        self.gen_expr(value);
                        let vt = self.vt(&pt);
                        self.op(arith(*op, *p), 2, Some(vt));
                        self.coerce_value(&pt, &ty);
                    }
                }
                if need {
                    self.dup_under(lv.receiver_entries());
                }
                self.lv_store(&lv);
            }
            ExprKind::IncDec {
                target,
                increment,
                prefix,
                operand,
            } => {
                let lv = self.lv_prepare(target);
                let ty = self.view_type(e, &lv);
                if let Lv::Local(slot, Type::Primitive(PrimitiveType::Int)) = &lv {
                    let slot = *slot;
                    let delta = if *increment { 1 } else { -1 };
                    if need && !*prefix {
                        self.load_local(slot, &ty);
                    }
                    self.emit(
                        Insn::Iinc {
                            index: slot,
                            delta,
                            wide: false,
                        },
                        0,
                        None,
                    );
                    if need && *prefix {
                        self.load_local(slot, &ty);
                    }
                    return;
                }
                if let Some(slot) = self.small_local(&lv) {
                    let step = Const::Int(1);
                    if need && !*prefix {
                        self.load_local(slot, &ty);
                    }
                    self.increment_small_local(slot, &ty, &step, *increment);
                    if need && *prefix {
                        self.load_local(slot, &ty);
                    }
                    return;
                }
                self.lv_dup_receiver(&lv);
                self.lv_load_as(&lv, &ty);
                let depth = lv.receiver_entries();
                if need && !*prefix {
                    self.dup_under(depth);
                }
                let p = merapi_check::types::binary_promote(*operand, PrimitiveType::Int);
                let pt = Type::Primitive(p);
                self.coerce_value(&ty, &pt);
                let one = match p {
                    PrimitiveType::Long => Const::Long(1),
                    PrimitiveType::Float => Const::Float(1.0),
                    PrimitiveType::Double => Const::Double(1.0),
                    _ => Const::Int(1),
                };
                self.push_const(&one, &pt);
                let op = if *increment {
                    BinaryOp::Add
                } else {
                    BinaryOp::Sub
                };
                let vt = self.vt(&pt);
                self.op(arith(op, p), 2, Some(vt));
                self.coerce_value(&pt, &ty);
                if need && *prefix {
                    self.dup_under(depth);
                }
                self.lv_store(&lv);
            }
            _ => {}
        }
    }

    fn folded_step(&self, value: &Expr) -> Option<Const> {
        if let Some(c) = self.constant_of(value) {
            return Some(c.clone());
        }
        match &value.kind {
            ExprKind::Convert { expr, to, .. } if !self.opts.ecj => {
                merapi_check::constfold::convert(self.constant_of(expr)?, *to)
            }
            _ => None,
        }
    }

    fn small_local(&self, lv: &Lv) -> Option<u16> {
        match lv {
            Lv::Local(
                slot,
                Type::Primitive(PrimitiveType::Byte | PrimitiveType::Short | PrimitiveType::Char),
            ) if !self.opts.ecj => Some(*slot),
            _ => None,
        }
    }

    fn increment_small_local(&mut self, slot: u16, ty: &Type, step: &Const, add: bool) {
        let int = Type::Primitive(PrimitiveType::Int);
        self.load_local(slot, ty);
        self.push_const(step, &int);
        let op = if add { Opcode::Iadd } else { Opcode::Isub };
        self.op(op, 2, Some(VT::Int));
        self.coerce_value(&int, ty);
        self.store_local(slot, ty);
    }

    fn string_builder_start(&mut self) {
        let c = self.sb_class();
        let label = self.here();
        self.op_const(Opcode::New, c, 0, Some(VT::Uninit(label)));
        self.op(Opcode::Dup, 0, Some(VT::Uninit(label)));
        let i = self.sb_init_ref();
        self.op_const(Opcode::Invokespecial, i, 1, None);
        let sb = self.sb_symbol();
        self.mark_initialized(&VT::Uninit(label), VT::Ref(sb));
    }

    fn append(&mut self, ty: &Type) {
        let (slot, desc) = match ty {
            Type::Primitive(PrimitiveType::Byte | PrimitiveType::Short | PrimitiveType::Int) => {
                (0, "(I)Ljava/lang/StringBuilder;")
            }
            Type::Primitive(PrimitiveType::Boolean) => (1, "(Z)Ljava/lang/StringBuilder;"),
            Type::Primitive(PrimitiveType::Char) => (2, "(C)Ljava/lang/StringBuilder;"),
            Type::Primitive(PrimitiveType::Long) => (3, "(J)Ljava/lang/StringBuilder;"),
            Type::Primitive(PrimitiveType::Float) => (4, "(F)Ljava/lang/StringBuilder;"),
            Type::Primitive(PrimitiveType::Double) => (5, "(D)Ljava/lang/StringBuilder;"),
            Type::Class(c) if self.model.class_name(c.class).as_str() == "java/lang/String" => {
                (6, "(Ljava/lang/String;)Ljava/lang/StringBuilder;")
            }
            _ => (7, "(Ljava/lang/Object;)Ljava/lang/StringBuilder;"),
        };
        let i = self.sb_append_ref(slot, desc);
        let sb = self.sb_symbol();
        self.op_const(Opcode::Invokevirtual, i, 2, Some(VT::Ref(sb)));
    }

    fn append_all(&mut self, parts: &'u [Expr]) {
        for p in self.flatten_concat(parts) {
            self.gen_expr(p);
            self.append(&p.ty);
        }
    }

    fn string_builder_end(&mut self) {
        let i = self.sb_to_string_ref();
        let string = self.string_symbol();
        self.op_const(Opcode::Invokevirtual, i, 1, Some(VT::Ref(string)));
    }

    fn concat(&mut self, parts: &'u [Expr], first_on_stack: Option<(Type, Type)>) {
        if self.opts.major_version < 53 || self.opts.string_concat_inline {
            self.string_builder_start();
            self.append_all(parts);
            self.string_builder_end();
            return;
        }
        let string = Type::class(
            self.model
                .enter_class(merapi_model::ModuleId::UNNAMED, "java/lang/String"),
        );
        let (first_on_stack, result) = match first_on_stack {
            Some((stored, result)) => (Some(stored), result),
            None => (None, string.clone()),
        };
        let mut current: Vec<ConcatArg<'u>> = Vec::new();
        let mut slots = 0;
        let mut count = 0;
        for arg in first_on_stack
            .into_iter()
            .map(ConcatArg::Stack)
            .chain(self.flatten_concat(parts).into_iter().map(ConcatArg::Expr))
        {
            let need = if is_wide(arg.ty()) { 2 } else { 1 };
            if slots + need >= MAX_INDY_CONCAT_ARG_SLOTS {
                self.emit_concat_chunk(&mut current, &string, &string);
                count += 1;
                slots = 0;
            }
            current.push(arg);
            slots += need;
        }
        if !current.is_empty() {
            let ty = if count == 0 { &result } else { &string };
            self.emit_concat_chunk(&mut current, &string, ty);
            count += 1;
        }
        if count > 1 {
            let recipe = vec![TAG_ARG; count];
            let dynamic = vec![string; count];
            self.indy_concat(&recipe, &[], &dynamic, &result);
        }
    }

    fn emit_concat_chunk(&mut self, chunk: &mut Vec<ConcatArg<'u>>, string: &Type, result: &Type) {
        let mut recipe: Vec<u16> = Vec::new();
        let mut dynamic: Vec<Type> = Vec::new();
        let mut statics: Vec<Loadable> = Vec::new();
        for arg in chunk.drain(..) {
            let ty = match arg {
                ConcatArg::Expr(p) => {
                    if let Some(c) = self.constant_of(p) {
                        let units = merapi_check_string(c, &p.ty);
                        if units.is_empty() {
                            continue;
                        }
                        if units.iter().any(|u| *u == TAG_ARG || *u == TAG_CONST) {
                            recipe.push(TAG_CONST);
                            statics.push(Loadable::String(units.into()));
                        } else {
                            recipe.extend(units);
                        }
                        continue;
                    }
                    if null_literal(p) {
                        recipe.extend("null".encode_utf16());
                        continue;
                    }
                    self.gen_expr(p);
                    p.ty.clone()
                }
                ConcatArg::Stack(ty) => ty,
            };
            recipe.push(TAG_ARG);
            if self.convert_eagerly(&ty) {
                let i = self.string_value_of_ref();
                let sv = self.string_symbol();
                self.op_const(Opcode::Invokestatic, i, 1, Some(VT::Ref(sv)));
                dynamic.push(string.clone());
            } else {
                dynamic.push(ty);
            }
        }
        self.indy_concat(&recipe, &statics, &dynamic, result);
    }

    fn convert_eagerly(&self, ty: &Type) -> bool {
        match ty {
            Type::Primitive(_) => false,
            Type::Class(c) => {
                self.model.class_name(c.class).as_str() != "java/lang/String"
                    && self.unboxed(ty).is_none()
            }
            _ => true,
        }
    }

    fn indy_concat(
        &mut self,
        recipe: &[u16],
        statics: &[Loadable],
        dynamic: &[Type],
        result: &Type,
    ) {
        let model = self.model;
        let mut desc = String::from("(");
        for t in dynamic {
            desc.push_str(&t.descriptor(model));
        }
        desc.push(')');
        desc.push_str(&result.descriptor(model));
        let mut args = vec![Loadable::String(recipe.into())];
        args.extend_from_slice(statics);
        let bsm = self.bsms.index(crate::bsm::Bsm {
            handle: crate::bsm::Member::Fixed {
                owner: "java/lang/invoke/StringConcatFactory",
                name: "makeConcatWithConstants",
                descriptor: "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/invoke/CallSite;",
                interface: false,
            },
            args,
        });
        let indy = self
            .pool
            .invoke_dynamic(bsm, "makeConcatWithConstants", &desc);
        self.uses_indy = true;
        let vt = self.vt(result);
        self.emit(Insn::InvokeDynamic(indy), dynamic.len(), Some(vt));
    }
}

const NO_EMPTY_TABLES_SINCE: u32 = 28;
const JOINED_BRANCH_TYPES_SINCE: u32 = 25;
const MAX_INDY_CONCAT_ARG_SLOTS: usize = 200;
const MAX_UTF8: usize = 65_535;
const SPLIT_UTF8: usize = 65_532;
const UNNAMED_VARIABLES_MAJOR: u16 = 66;
const TAG_ARG: u16 = 1;
const TAG_CONST: u16 = 2;

fn inner_signature(types: &Types<'_>, ty: &Type) -> String {
    let model = types.model;
    let mut out = ty.signature(model);
    let Type::Class(c) = ty else {
        return out;
    };
    let Ok(info) = model.complete(c.class) else {
        return out;
    };
    if c.outer.is_none()
        && let merapi_model::Nesting::Member { outer } = info.nesting
    {
        let mut prefix = inner_signature(types, &types.this_type(outer));
        prefix.pop();
        let rest = out.split_off(1 + model.class_name(c.class).as_str().len());
        out = format!("{prefix}.{}{rest}", info.simple_name);
    }
    out
}

fn kept_branch(e: &Expr) -> Option<&Expr> {
    let ExprKind::Conditional {
        cond,
        then,
        otherwise,
        ..
    } = &e.kind
    else {
        return None;
    };
    if e.pos < cond.start() {
        return None;
    }
    let kept = if cond.constant.as_ref()?.as_bool()? {
        then
    } else {
        otherwise
    };
    Some(kept_branch(kept).unwrap_or(kept))
}

fn converted_start(e: &Expr, operand: &Expr) -> TextSize {
    kept_branch(operand).unwrap_or(e).start()
}

fn loop_cond_pos(cond: &Expr) -> TextSize {
    if let Some(kept) = kept_branch(cond) {
        return kept.pos;
    }
    let replaced = match &cond.kind {
        ExprKind::Field {
            receiver,
            field,
            named,
            ..
        } => {
            !named && !matches!(receiver.kind, ExprKind::This)
                || field.name.as_str().starts_with("val$")
        }
        ExprKind::Invoke { method, .. } => method.name.as_str().starts_with("access$"),
        _ => false,
    };
    if replaced { cond.pos } else { cond.start() }
}

fn concat_parts(value: &Expr) -> &[Expr] {
    match &value.kind {
        ExprKind::StringConcat(parts) if value.constant.is_none() => parts,
        _ => std::slice::from_ref(value),
    }
}

enum ConcatArg<'p> {
    Stack(Type),
    Expr(&'p Expr),
}

impl ConcatArg<'_> {
    fn ty(&self) -> &Type {
        match self {
            ConcatArg::Stack(t) => t,
            ConcatArg::Expr(e) => &e.ty,
        }
    }
}

fn merapi_check_string(c: &Const, ty: &Type) -> Vec<u16> {
    let p = prim(ty);
    match (c, p) {
        (Const::String(s), _) => s.to_vec(),
        (Const::Int(v), Some(PrimitiveType::Boolean)) => (if *v != 0 { "true" } else { "false" })
            .encode_utf16()
            .collect(),
        (Const::Int(v), Some(PrimitiveType::Char)) => vec![*v as u16],
        (Const::Int(v), _) => v.to_string().encode_utf16().collect(),
        (Const::Long(v), _) => v.to_string().encode_utf16().collect(),
        (Const::Float(v), _) => merapi_model::jstring::float_to_string(*v)
            .encode_utf16()
            .collect(),
        (Const::Double(v), _) => merapi_model::jstring::double_to_string(*v)
            .encode_utf16()
            .collect(),
    }
}

#[inline]
fn local_insn(kind: LocalKind, store: bool, index: u16) -> Insn {
    let k = match kind {
        LocalKind::Int => 0,
        LocalKind::Long => 1,
        LocalKind::Float => 2,
        LocalKind::Double => 3,
        LocalKind::Reference => 4,
    };
    let (short_base, long_base) = if store { (0x3b, 0x36) } else { (0x1a, 0x15) };
    if index <= 3 {
        Insn::Op(Opcode::from_u8(short_base + k * 4 + index as u8).unwrap_or(Opcode::Nop))
    } else {
        Insn::Local {
            opcode: Opcode::from_u8(long_base + k).unwrap_or(Opcode::Nop),
            index,
            wide: false,
        }
    }
}

fn compared_null(e: &Expr) -> bool {
    let mut kept = e;
    while let ExprKind::Conditional {
        cond,
        then,
        otherwise,
        ..
    } = &kept.kind
    {
        kept = match cond.constant.as_ref().and_then(Const::as_bool) {
            Some(true) => then,
            Some(false) => otherwise,
            None => return false,
        };
    }
    !kept.literal && null_literal(e)
}

fn null_literal(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Null => true,
        ExprKind::Conditional {
            cond,
            then,
            otherwise,
            ..
        } => {
            matches!(e.ty, Type::Null)
                && match cond.constant.as_ref().and_then(Const::as_bool) {
                    Some(true) => null_literal(then),
                    Some(false) => null_literal(otherwise),
                    None => false,
                }
        }
        _ => false,
    }
}

fn encoded_len(units: &[u16]) -> usize {
    let len = |u: &u16| match u {
        0x01..=0x7f => 1,
        0 | 0x80..=0x7ff => 2,
        _ => 3,
    };
    units.iter().map(len).sum()
}
