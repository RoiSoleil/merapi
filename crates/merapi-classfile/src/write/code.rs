use crate::access;
use crate::descriptor::{BaseType, ElementType, FieldType, MethodDescriptor, descriptor_slots};
use crate::mutf8::JavaStr;
use crate::opcode::{Opcode, OperandFormat};
use crate::stackmap::VerificationType as RT;
use crate::write::WriteError;
use crate::write::model::{Put, TypeAnnotation, put_type_annotations, to_u16};
use crate::write::order::{Rec, RefKind};
use crate::write::pool::{ConstantPoolBuilder, FxBuild, PoolEntry};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Label(u32);

impl Label {
    pub fn id(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Insn {
    Op(Opcode),
    Local {
        opcode: Opcode,
        index: u16,
        wide: bool,
    },
    Iinc {
        index: u16,
        delta: i16,
        wide: bool,
    },
    Bipush(i8),
    Sipush(i16),
    Ldc {
        index: u16,
        wide: bool,
    },
    Constant {
        opcode: Opcode,
        index: u16,
    },
    InvokeInterface {
        index: u16,
        count: u8,
    },
    InvokeDynamic(u16),
    MultiANewArray {
        index: u16,
        dimensions: u8,
    },
    NewArray(u8),
    Branch {
        opcode: Opcode,
        target: Label,
    },
    TableSwitch {
        default: Label,
        low: i32,
        targets: Vec<Label>,
    },
    LookupSwitch {
        default: Label,
        pairs: Vec<(i32, Label)>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VType {
    Top,
    Integer,
    Float,
    Double,
    Long,
    Null,
    UninitializedThis,
    Object(u16),
    Uninitialized(Label),
}

impl VType {
    fn slots(&self) -> u32 {
        1 + u32::from(matches!(self, VType::Long | VType::Double))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameSpec {
    Auto {
        locals: Vec<VType>,
        stack: Vec<VType>,
    },
    Full {
        locals: Vec<VType>,
        stack: Vec<VType>,
    },
    Same {
        extended: bool,
    },
    SameLocals1 {
        stack: VType,
        extended: bool,
    },
    Chop(u8),
    Append(Vec<VType>),
}

impl FrameSpec {
    fn stack_slots(&self) -> u32 {
        match self {
            FrameSpec::Auto { stack, .. } | FrameSpec::Full { stack, .. } => {
                stack.iter().map(VType::slots).sum()
            }
            FrameSpec::SameLocals1 { stack, .. } => stack.slots(),
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub label: Label,
    pub spec: FrameSpec,
    pub unset: Option<Vec<u16>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handler {
    pub start: Label,
    pub end: Label,
    pub handler: Label,
    pub catch_type: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalVar {
    pub start: Label,
    pub end: Label,
    pub name: u16,
    pub descriptor: u16,
    pub index: u16,
}

#[derive(Clone, Debug)]
pub enum CodeAttr {
    LineNumberTable(Vec<(Label, u16)>),
    LocalVariableTable(Vec<LocalVar>),
    LocalVariableTypeTable(Vec<LocalVar>),
    StackMapTable(Vec<Frame>),
    RuntimeVisibleTypeAnnotations(Vec<TypeAnnotation<Label>>),
    RuntimeInvisibleTypeAnnotations(Vec<TypeAnnotation<Label>>),
    Raw { name: u16, data: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Item {
    Insn(Insn),
    Label(Label),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalKind {
    Int,
    Long,
    Float,
    Double,
    Reference,
}

#[derive(Clone, Debug, Default)]
pub struct CodeBuilder {
    items: Vec<Item>,
    next_label: u32,
    pub max_stack: Option<u16>,
    pub max_locals: Option<u16>,
    pub min_locals: u16,
    pub too_many_locals: bool,
    pub handlers: Vec<Handler>,
    pub attributes: Vec<CodeAttr>,
    pub compress_catch_table: bool,
}

#[derive(Default)]
pub(crate) struct CodeScratch {
    item_pos: Vec<u32>,
    label_pos: Vec<u32>,
    wide: Vec<u8>,
    seen: Vec<u8>,
    work: Vec<(usize, u32)>,
    table: Vec<(u16, u16, u16, u16)>,
    handler_pcs: Vec<u16>,
    widened: Vec<usize>,
    initial: Vec<RT>,
    locals_buf: Vec<RT>,
    stack_buf: Vec<RT>,
}

impl CodeScratch {
    fn trim_large(&mut self) {
        let bytes = self.item_pos.capacity() * std::mem::size_of::<u32>()
            + self.label_pos.capacity() * std::mem::size_of::<u32>()
            + self.wide.capacity()
            + self.seen.capacity()
            + self.work.capacity() * std::mem::size_of::<(usize, u32)>()
            + self.table.capacity() * std::mem::size_of::<(u16, u16, u16, u16)>()
            + self.handler_pcs.capacity() * std::mem::size_of::<u16>()
            + self.widened.capacity() * std::mem::size_of::<usize>()
            + (self.initial.capacity() + self.locals_buf.capacity() + self.stack_buf.capacity())
                * std::mem::size_of::<RT>();
        if bytes > 8192 {
            *self = CodeScratch::default();
        }
    }
}

pub(crate) struct MethodContext<'a> {
    pub this_class: u16,
    pub access_flags: u16,
    pub is_init: bool,
    pub descriptor: std::borrow::Cow<'a, [u8]>,
}

struct Layout {
    item_pos: Vec<u32>,
    label_pos: Vec<u32>,
    wide: Vec<u8>,
    len: u32,
    simple: bool,
}

#[derive(Clone, Copy)]
struct SimpleStack {
    depth: u32,
    max: u32,
    done: bool,
    valid: bool,
}

impl SimpleStack {
    fn new() -> SimpleStack {
        SimpleStack {
            depth: 0,
            max: 0,
            done: false,
            valid: true,
        }
    }
}

const UNBOUND: u32 = u32::MAX;

impl Layout {
    fn pos(&self, l: Label) -> Result<u32, WriteError> {
        match self.label_pos.get(l.0 as usize) {
            Some(&p) if p != UNBOUND => Ok(p),
            _ => Err(WriteError::UnboundLabel(l.0)),
        }
    }
}

enum FrameOrder<'a> {
    Direct(std::slice::Iter<'a, Frame>, &'a Layout),
    Sorted(std::vec::IntoIter<(u32, &'a FrameSpec)>),
}

impl<'a> Iterator for FrameOrder<'a> {
    type Item = Result<(u32, &'a FrameSpec), WriteError>;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            FrameOrder::Direct(iter, lay) => {
                let f = iter.next()?;
                Some(lay.pos(f.label).map(|pos| (pos, &f.spec)))
            }
            FrameOrder::Sorted(iter) => iter.next().map(Ok),
        }
    }
}

#[inline]
fn switch_pad(pos: u32) -> u32 {
    (4 - (pos + 1) % 4) % 4
}

#[inline]
fn insn_size(insn: &Insn, pos: u32, wide: bool) -> u32 {
    match insn {
        Insn::Op(_) => 1,
        Insn::Local { index, wide: w, .. } => {
            if *w || *index > 0xFF {
                4
            } else {
                2
            }
        }
        Insn::Iinc {
            index,
            delta,
            wide: w,
        } => {
            if *w || *index > 0xFF || i8::try_from(*delta).is_err() {
                6
            } else {
                3
            }
        }
        Insn::Bipush(_) | Insn::NewArray(_) => 2,
        Insn::Sipush(_) | Insn::Constant { .. } => 3,
        Insn::Ldc { index, wide: w } => {
            if *w || *index > 0xFF {
                3
            } else {
                2
            }
        }
        Insn::InvokeInterface { .. } | Insn::InvokeDynamic(_) => 5,
        Insn::MultiANewArray { .. } => 4,
        Insn::Branch { opcode, .. } => {
            if opcode.format() == OperandFormat::Branch4 {
                5
            } else if !wide {
                3
            } else if matches!(opcode, Opcode::Goto | Opcode::Jsr) {
                5
            } else {
                8
            }
        }
        Insn::TableSwitch { targets, .. } => 1 + switch_pad(pos) + 12 + 4 * targets.len() as u32,
        Insn::LookupSwitch { pairs, .. } => 1 + switch_pad(pos) + 8 + 8 * pairs.len() as u32,
    }
}

impl CodeBuilder {
    #[inline]
    pub fn new() -> CodeBuilder {
        CodeBuilder::default()
    }

    #[inline]
    pub fn new_label(&mut self) -> Label {
        let l = Label(self.next_label);
        self.next_label += 1;
        l
    }

    #[inline]
    pub fn bind(&mut self, label: Label) {
        self.items.push(Item::Label(label));
    }

    #[inline]
    pub fn here(&mut self) -> Label {
        let l = self.new_label();
        self.bind(l);
        l
    }

    pub fn label_ranks(&self) -> Vec<u32> {
        let mut ranks = vec![u32::MAX; self.next_label as usize];
        for (k, item) in self.items.iter().enumerate() {
            if let Item::Label(l) = item {
                ranks[l.0 as usize] = k as u32;
            }
        }
        ranks
    }

    #[inline]
    pub fn emit(&mut self, insn: Insn) {
        self.items.push(Item::Insn(insn));
    }

    #[inline]
    pub fn op(&mut self, op: Opcode) {
        self.items.push(Item::Insn(Insn::Op(op)));
    }

    #[inline]
    pub fn branch(&mut self, opcode: Opcode, target: Label) {
        self.emit(Insn::Branch { opcode, target });
    }

    pub fn position(&self) -> usize {
        self.items.len()
    }

    pub fn goto_target(&self, position: usize) -> Option<Label> {
        let insn = self
            .items
            .get(position..)?
            .iter()
            .find_map(|item| match item {
                Item::Insn(insn) => Some(insn),
                Item::Label(_) => None,
            });
        match insn {
            Some(Insn::Branch {
                opcode: Opcode::Goto,
                target,
            }) => Some(*target),
            _ => None,
        }
    }

    pub fn set_branch_target(&mut self, position: usize, to: Label) {
        if let Some(Item::Insn(Insn::Branch { target, .. })) = self.items.get_mut(position) {
            *target = to;
        }
    }

    pub fn remove_branch(&mut self, position: usize) {
        self.items.remove(position);
    }

    #[inline]
    pub fn constant(&mut self, opcode: Opcode, index: u16) {
        self.items
            .push(Item::Insn(Insn::Constant { opcode, index }));
    }

    #[inline]
    pub fn ldc(&mut self, index: u16) {
        self.items
            .push(Item::Insn(Insn::Ldc { index, wide: false }));
    }

    #[inline]
    pub fn ldc2(&mut self, index: u16) {
        self.constant(Opcode::Ldc2W, index);
    }

    #[inline]
    pub fn push_int(&mut self, pool: &mut ConstantPoolBuilder, v: i32) {
        match v {
            -1..=5 => {
                let op = Opcode::from_u8((Opcode::Iconst0.code() as i32 + v) as u8);
                self.op(op.unwrap_or(Opcode::Nop));
            }
            -128..=127 => self.items.push(Item::Insn(Insn::Bipush(v as i8))),
            -32768..=32767 => self.items.push(Item::Insn(Insn::Sipush(v as i16))),
            _ => {
                let i = pool.integer(v);
                self.ldc(i);
            }
        }
    }

    fn local_op(kind: LocalKind, store: bool, index: u16) -> Insn {
        let k = match kind {
            LocalKind::Int => 0,
            LocalKind::Long => 1,
            LocalKind::Float => 2,
            LocalKind::Double => 3,
            LocalKind::Reference => 4,
        };
        let (short_base, long_base) = if store { (0x3b, 0x36) } else { (0x1a, 0x15) };
        if index <= 3 {
            let op = Opcode::from_u8(short_base + k * 4 + index as u8);
            Insn::Op(op.unwrap_or(Opcode::Nop))
        } else {
            Insn::Local {
                opcode: Opcode::from_u8(long_base + k).unwrap_or(Opcode::Nop),
                index,
                wide: false,
            }
        }
    }

    #[inline]
    pub fn load(&mut self, kind: LocalKind, index: u16) {
        self.emit(Self::local_op(kind, false, index));
    }

    #[inline]
    pub fn store(&mut self, kind: LocalKind, index: u16) {
        self.emit(Self::local_op(kind, true, index));
    }

    #[inline]
    pub fn iinc(&mut self, index: u16, delta: i16) {
        self.emit(Insn::Iinc {
            index,
            delta,
            wide: false,
        });
    }

    #[inline]
    pub fn exception_handler(&mut self, start: Label, end: Label, handler: Label, catch_type: u16) {
        self.handlers.push(Handler {
            start,
            end,
            handler,
            catch_type,
        });
    }

    pub fn line_number(&mut self, line: u16) {
        let l = self.here();
        for a in &mut self.attributes {
            if let CodeAttr::LineNumberTable(v) = a {
                v.push((l, line));
                return;
            }
        }
        self.attributes
            .push(CodeAttr::LineNumberTable(vec![(l, line)]));
    }

    pub fn local_variable(&mut self, var: LocalVar) {
        for a in &mut self.attributes {
            if let CodeAttr::LocalVariableTable(v) = a {
                v.push(var);
                return;
            }
        }
        self.attributes
            .push(CodeAttr::LocalVariableTable(vec![var]));
    }

    pub fn frame(&mut self, label: Label, spec: FrameSpec) {
        self.frame_unset(label, spec, None);
    }

    pub fn frame_unset(&mut self, label: Label, spec: FrameSpec, unset: Option<Vec<u16>>) {
        let frame = Frame { label, spec, unset };
        for a in &mut self.attributes {
            if let CodeAttr::StackMapTable(v) = a {
                v.push(frame);
                return;
            }
        }
        self.attributes.push(CodeAttr::StackMapTable(vec![frame]));
    }

    pub fn frame_here(&mut self, locals: Vec<VType>, stack: Vec<VType>) -> Label {
        let l = self.here();
        self.frame(l, FrameSpec::Auto { locals, stack });
        l
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn layout(&self, scratch: &mut CodeScratch) -> Result<Layout, WriteError> {
        let n = self.items.len();
        let mut wide = std::mem::take(&mut scratch.wide);
        let mut item_pos = std::mem::take(&mut scratch.item_pos);
        let mut label_pos = std::mem::take(&mut scratch.label_pos);
        wide.clear();
        item_pos.clear();
        item_pos.resize(n, 0);
        label_pos.clear();
        label_pos.resize(self.next_label as usize, UNBOUND);
        let framed = |a: &CodeAttr| matches!(a, CodeAttr::StackMapTable(f) if !f.is_empty());
        let mut simple = self.handlers.is_empty() && !self.attributes.iter().any(framed);
        loop {
            let mut pos: u64 = 0;
            for (k, item) in self.items.iter().enumerate() {
                item_pos[k] = pos.min(u32::MAX as u64) as u32;
                match item {
                    Item::Label(l) => {
                        let slot = label_pos
                            .get_mut(l.0 as usize)
                            .ok_or(WriteError::UnboundLabel(l.0))?;
                        *slot = item_pos[k];
                    }
                    Item::Insn(i) => {
                        if simple
                            && matches!(
                                i,
                                Insn::Branch { .. }
                                    | Insn::TableSwitch { .. }
                                    | Insn::LookupSwitch { .. }
                            )
                        {
                            simple = false;
                        }
                        pos += insn_size(i, item_pos[k], !wide.is_empty() && wide[k] != 0) as u64;
                        if pos > 0xFFFF {
                            return Err(WriteError::CodeTooLarge);
                        }
                    }
                }
            }
            if pos <= 0x7FFF {
                return Ok(Layout {
                    item_pos,
                    label_pos,
                    wide,
                    len: pos as u32,
                    simple,
                });
            }
            let mut changed = false;
            for (k, item) in self.items.iter().enumerate() {
                if let Item::Insn(Insn::Branch { opcode, target }) = item
                    && (wide.is_empty() || wide[k] == 0)
                    && opcode.format() == OperandFormat::Branch2
                {
                    let t = label_pos
                        .get(target.0 as usize)
                        .copied()
                        .filter(|&p| p != UNBOUND)
                        .ok_or(WriteError::UnboundLabel(target.0))?;
                    let off = t as i64 - item_pos[k] as i64;
                    if i16::try_from(off).is_err() {
                        if wide.is_empty() {
                            wide.resize(n, 0);
                        }
                        wide[k] = 1;
                        changed = true;
                    }
                }
            }
            if !changed {
                return Ok(Layout {
                    item_pos,
                    label_pos,
                    wide,
                    len: pos as u32,
                    simple,
                });
            }
        }
    }

    fn emit_code(
        &self,
        lay: &Layout,
        out: &mut Vec<u8>,
        pool: &mut ConstantPoolBuilder,
        simple_stack: &mut Option<SimpleStack>,
    ) -> Result<(), WriteError> {
        let start = out.len();
        for (k, item) in self.items.iter().enumerate() {
            let Item::Insn(insn) = item else { continue };
            let pos = lay.item_pos[k];
            let rel = |l: &Label| -> Result<i32, WriteError> {
                Ok((lay.pos(*l)? as i64 - pos as i64) as i32)
            };
            match insn {
                Insn::Op(op) => {
                    if op.format() != OperandFormat::None {
                        return Err(WriteError::BadInstruction);
                    }
                    out.u1(op.code());
                }
                Insn::Local {
                    opcode,
                    index,
                    wide,
                } => {
                    if opcode.format() != OperandFormat::Local {
                        return Err(WriteError::BadInstruction);
                    }
                    if *wide || *index > 0xFF {
                        out.u1(Opcode::Wide.code());
                        out.u1(opcode.code());
                        out.u2(*index);
                    } else {
                        out.u1(opcode.code());
                        out.u1(*index as u8);
                    }
                }
                Insn::Iinc { index, delta, wide } => {
                    if *wide || *index > 0xFF || i8::try_from(*delta).is_err() {
                        out.u1(Opcode::Wide.code());
                        out.u1(Opcode::Iinc.code());
                        out.u2(*index);
                        out.u2(*delta as u16);
                    } else {
                        out.u1(Opcode::Iinc.code());
                        out.u1(*index as u8);
                        out.u1(*delta as i8 as u8);
                    }
                }
                Insn::Bipush(v) => {
                    out.u1(Opcode::Bipush.code());
                    out.u1(*v as u8);
                }
                Insn::Sipush(v) => {
                    out.u1(Opcode::Sipush.code());
                    out.u2(*v as u16);
                }
                Insn::Ldc { index, wide } => {
                    if *wide || *index > 0xFF {
                        out.u1(Opcode::LdcW.code());
                        out.u2(*index);
                    } else {
                        out.u1(Opcode::Ldc.code());
                        out.u1(*index as u8);
                    }
                }
                Insn::Constant { opcode, index } => {
                    if opcode.format() != OperandFormat::ConstantU2 {
                        return Err(WriteError::BadInstruction);
                    }
                    out.u1(opcode.code());
                    out.u2(*index);
                }
                Insn::InvokeInterface { index, count } => {
                    out.u1(Opcode::Invokeinterface.code());
                    out.u2(*index);
                    out.u1(*count);
                    out.u1(0);
                }
                Insn::InvokeDynamic(index) => {
                    out.u1(Opcode::Invokedynamic.code());
                    out.u2(*index);
                    out.u2(0);
                }
                Insn::MultiANewArray { index, dimensions } => {
                    out.u1(Opcode::Multianewarray.code());
                    out.u2(*index);
                    out.u1(*dimensions);
                }
                Insn::NewArray(t) => {
                    out.u1(Opcode::Newarray.code());
                    out.u1(*t);
                }
                Insn::Branch { opcode, target } => {
                    if !opcode.is_branch() {
                        return Err(WriteError::BadInstruction);
                    }
                    let off = rel(target)?;
                    if opcode.format() == OperandFormat::Branch4 {
                        out.u1(opcode.code());
                        out.u4(off as u32);
                    } else if lay.wide.is_empty() || lay.wide[k] == 0 {
                        out.u1(opcode.code());
                        out.u2(off as i16 as u16);
                    } else if *opcode == Opcode::Goto || *opcode == Opcode::Jsr {
                        out.u1(if *opcode == Opcode::Goto {
                            Opcode::GotoW.code()
                        } else {
                            Opcode::JsrW.code()
                        });
                        out.u4(off as u32);
                    } else {
                        let neg = opcode.negate().ok_or(WriteError::BadInstruction)?;
                        out.u1(neg.code());
                        out.u2(8);
                        out.u1(Opcode::GotoW.code());
                        out.u4((off - 3) as u32);
                    }
                }
                Insn::TableSwitch {
                    default,
                    low,
                    targets,
                } => {
                    if targets.is_empty()
                        || (*low as i64 + targets.len() as i64 - 1) > i32::MAX as i64
                    {
                        return Err(WriteError::BadInstruction);
                    }
                    out.u1(Opcode::Tableswitch.code());
                    out.resize(out.len() + switch_pad(pos) as usize, 0);
                    out.u4(rel(default)? as u32);
                    out.u4(*low as u32);
                    out.u4((*low as i64 + targets.len() as i64 - 1) as i32 as u32);
                    for t in targets {
                        out.u4(rel(t)? as u32);
                    }
                }
                Insn::LookupSwitch { default, pairs } => {
                    out.u1(Opcode::Lookupswitch.code());
                    out.resize(out.len() + switch_pad(pos) as usize, 0);
                    out.u4(rel(default)? as u32);
                    if pairs.windows(2).all(|w| w[0].0 < w[1].0) {
                        out.u4(pairs.len() as u32);
                        for (key, t) in pairs {
                            out.u4(*key as u32);
                            out.u4(rel(t)? as u32);
                        }
                    } else {
                        let mut sorted = pairs.clone();
                        sorted.sort_by_key(|p| p.0);
                        if sorted.windows(2).any(|w| w[0].0 == w[1].0) {
                            return Err(WriteError::BadInstruction);
                        }
                        out.u4(sorted.len() as u32);
                        for (key, t) in &sorted {
                            out.u4(*key as u32);
                            out.u4(rel(t)? as u32);
                        }
                    }
                }
            }
            if let Some(s) = simple_stack.as_mut()
                && !s.done
            {
                match Self::stack_delta(insn, pool) {
                    Ok((pop, push)) => {
                        if s.depth < pop as u32 {
                            s.valid = false;
                            s.done = true;
                        } else {
                            s.depth = s.depth - pop as u32 + push as u32;
                            s.max = s.max.max(s.depth);
                            let unconditional = match insn {
                                Insn::Op(op)
                                | Insn::Local { opcode: op, .. }
                                | Insn::Branch { opcode: op, .. } => op.is_unconditional(),
                                _ => false,
                            };
                            if unconditional {
                                s.done = true;
                            }
                        }
                    }
                    Err(_) => {
                        s.valid = false;
                        s.done = true;
                    }
                }
            }
        }
        debug_assert_eq!((out.len() - start) as u32, lay.len);
        Ok(())
    }

    #[inline]
    fn stack_delta(insn: &Insn, pool: &mut ConstantPoolBuilder) -> Result<(u16, u16), WriteError> {
        let bad = |i: u16| WriteError::BadConstant(i);
        Ok(match insn {
            Insn::Constant { opcode, index } => match opcode {
                Opcode::Getstatic
                | Opcode::Putstatic
                | Opcode::Getfield
                | Opcode::Putfield
                | Opcode::Invokevirtual
                | Opcode::Invokespecial
                | Opcode::Invokestatic => {
                    let (args, ret) = pool.member_slots(*index).ok_or(bad(*index))?;
                    let ret = ret as u16;
                    match opcode {
                        Opcode::Getstatic => (0, ret),
                        Opcode::Putstatic => (ret, 0),
                        Opcode::Getfield => (1, ret),
                        Opcode::Putfield => (1 + ret, 0),
                        Opcode::Invokestatic => (args, ret),
                        _ => (args + 1, ret),
                    }
                }
                op => {
                    let (p, q) = op.fixed_stack_effect().ok_or(WriteError::BadInstruction)?;
                    (p as u16, q as u16)
                }
            },
            Insn::InvokeInterface { index, .. } | Insn::InvokeDynamic(index) => {
                let (args, ret) = pool.member_slots(*index).ok_or(bad(*index))?;
                let recv = u16::from(matches!(insn, Insn::InvokeInterface { .. }));
                (args + recv, ret as u16)
            }
            Insn::MultiANewArray { dimensions, .. } => (*dimensions as u16, 1),
            Insn::Ldc { .. } => (0, 1),
            Insn::Bipush(_) | Insn::Sipush(_) => (0, 1),
            Insn::Iinc { .. } => (0, 0),
            Insn::NewArray(_) => (1, 1),
            Insn::TableSwitch { .. } | Insn::LookupSwitch { .. } => (1, 0),
            Insn::Op(op) | Insn::Local { opcode: op, .. } | Insn::Branch { opcode: op, .. } => {
                let (p, q) = op.fixed_stack_effect().ok_or(WriteError::BadInstruction)?;
                (p as u16, q as u16)
            }
        })
    }

    fn compute_max_stack(
        &self,
        pool: &mut ConstantPoolBuilder,
        lay: &Layout,
        scratch: &mut CodeScratch,
    ) -> Result<u16, WriteError> {
        if lay.simple {
            let mut d = 0u32;
            let mut max = 0u32;
            for item in &self.items {
                let Item::Insn(insn) = item else { continue };
                let (pop, push) = Self::stack_delta(insn, pool)?;
                if d < pop as u32 {
                    return Err(WriteError::StackUnderflow);
                }
                d = d - pop as u32 + push as u32;
                max = max.max(d);
                if let Insn::Op(op) | Insn::Local { opcode: op, .. } = insn
                    && op.is_unconditional()
                {
                    break;
                }
            }
            return u16::try_from(max).map_err(|_| WriteError::TooMany("stack slots"));
        }
        self.search_max_stack(pool, lay, scratch)
    }

    fn search_max_stack(
        &self,
        pool: &mut ConstantPoolBuilder,
        lay: &Layout,
        scratch: &mut CodeScratch,
    ) -> Result<u16, WriteError> {
        let n = self.items.len();
        let target = |l: &Label| -> Result<usize, WriteError> {
            let pos = lay.pos(*l)?;
            Ok(lay.item_pos.partition_point(|&p| p < pos))
        };
        scratch.seen.clear();
        scratch.seen.resize(n, 0);
        let seen = &mut scratch.seen;
        let work = &mut scratch.work;
        work.clear();
        work.reserve(self.items.len().clamp(1, 64) + self.handlers.len());
        work.push((0, 0));
        for h in &self.handlers {
            work.push((target(&h.handler)?, 1));
        }
        let mut frames = self.attributes.iter().flat_map(|a| match a {
            CodeAttr::StackMapTable(frames) => &frames[..],
            _ => &[],
        });
        let mut max = 0u32;
        loop {
            let Some((mut k, mut d)) = work.pop() else {
                if seen.contains(&0)
                    && let Some(frame) = frames.next()
                {
                    work.push((target(&frame.label)?, frame.spec.stack_slots()));
                    continue;
                }
                break;
            };
            max = max.max(d);
            while k < n && seen[k] == 0 {
                seen[k] = 1;
                let insn = match &self.items[k] {
                    Item::Label(_) => {
                        k += 1;
                        continue;
                    }
                    Item::Insn(i) => i,
                };
                let (pop, push) = Self::stack_delta(insn, pool)?;
                if d < pop as u32 {
                    return Err(WriteError::StackUnderflow);
                }
                d = d - pop as u32 + push as u32;
                max = max.max(d);
                match insn {
                    Insn::Branch { opcode, target: t } => {
                        work.push((target(t)?, d));
                        if matches!(opcode, Opcode::Jsr | Opcode::JsrW) {
                            d -= 1;
                        }
                    }
                    Insn::TableSwitch {
                        default, targets, ..
                    } => {
                        work.push((target(default)?, d));
                        for t in targets {
                            work.push((target(t)?, d));
                        }
                    }
                    Insn::LookupSwitch { default, pairs } => {
                        work.push((target(default)?, d));
                        for (_, t) in pairs {
                            work.push((target(t)?, d));
                        }
                    }
                    _ => {}
                }
                let op = match insn {
                    Insn::Op(op)
                    | Insn::Local { opcode: op, .. }
                    | Insn::Branch { opcode: op, .. } => *op,
                    Insn::TableSwitch { .. } => Opcode::Tableswitch,
                    Insn::LookupSwitch { .. } => Opcode::Lookupswitch,
                    _ => Opcode::Nop,
                };
                if op.is_unconditional() {
                    break;
                }
                k += 1;
            }
        }
        u16::try_from(max).map_err(|_| WriteError::TooMany("stack slots"))
    }

    fn compute_max_locals(
        &self,
        pool: &ConstantPoolBuilder,
        ctx: &MethodContext,
    ) -> Result<u16, WriteError> {
        let (args, _) = descriptor_slots(&ctx.descriptor).ok_or(WriteError::BadDescriptor)?;
        let mut max = args as u32 + u32::from(ctx.access_flags & access::STATIC == 0);
        for item in &self.items {
            let Item::Insn(insn) = item else { continue };
            let top = match insn {
                Insn::Local { opcode, index, .. } => {
                    *index as u32 + opcode.local_slot_size() as u32
                }
                Insn::Iinc { index, .. } => *index as u32 + 1,
                Insn::Op(op) => match op.implicit_local() {
                    Some(i) => i as u32 + op.local_slot_size() as u32,
                    None => 0,
                },
                _ => 0,
            };
            max = max.max(top);
        }
        for a in &self.attributes {
            match a {
                CodeAttr::LocalVariableTable(vars) => {
                    for v in vars {
                        let size = match pool.utf8_at(v.descriptor) {
                            Some([b'J' | b'D']) => 2,
                            Some([b'(', ..]) => {
                                descriptor_slots(pool.utf8_at(v.descriptor).unwrap_or_default())
                                    .map_or(1, |s| s.1 as u32)
                            }
                            _ => 1,
                        };
                        max = max.max(v.index as u32 + size);
                    }
                }
                CodeAttr::StackMapTable(frames) => {
                    for f in frames {
                        if let FrameSpec::Auto { locals, .. } | FrameSpec::Full { locals, .. } =
                            &f.spec
                        {
                            let slots: u32 = locals.iter().map(VType::slots).sum();
                            max = max.max(slots);
                        }
                    }
                }
                _ => {}
            }
        }
        u16::try_from(max).map_err(|_| WriteError::TooMany("local slots"))
    }

    pub(crate) fn encode(
        &self,
        pool: &mut ConstantPoolBuilder,
        ctx: &MethodContext,
        out: &mut Rec,
        scratch: &mut CodeScratch,
    ) -> Result<(), WriteError> {
        let lay = self.layout(scratch)?;
        if self.too_many_locals {
            return Err(WriteError::TooMany("local slots"));
        }
        out.reserve(lay.len as usize + 32);
        let header = out.len();
        out.u2(0);
        out.u2(0);
        out.u4(0);
        let code_start = out.len();
        let mut simple_stack = if self.max_stack.is_none() && lay.simple {
            Some(SimpleStack::new())
        } else {
            None
        };
        self.emit_code(&lay, out, pool, &mut simple_stack)?;
        let code_len = out.len() - code_start;
        let max_stack = match self.max_stack {
            Some(v) => v,
            None => match simple_stack {
                Some(s) if s.valid => {
                    debug_assert_eq!(
                        self.search_max_stack(pool, &lay, scratch).ok(),
                        u16::try_from(s.max).ok()
                    );
                    u16::try_from(s.max).map_err(|_| WriteError::TooMany("stack slots"))?
                }
                _ => self.compute_max_stack(pool, &lay, scratch)?,
            },
        };
        let max_locals = match self.max_locals {
            Some(v) => v,
            None => self.compute_max_locals(pool, ctx)?.max(self.min_locals),
        };
        out[header..header + 2].copy_from_slice(&max_stack.to_be_bytes());
        out[header + 2..header + 4].copy_from_slice(&max_locals.to_be_bytes());
        out[header + 4..header + 8].copy_from_slice(&(code_len as u32).to_be_bytes());
        scratch.widened.clear();
        if !lay.wide.is_empty() {
            for (k, item) in self.items.iter().enumerate() {
                if lay.wide[k] != 0
                    && matches!(item, Item::Insn(Insn::Branch { opcode, .. }) if opcode.is_conditional_branch())
                {
                    scratch.widened.push(k);
                }
            }
        }
        let widened = &scratch.widened[..];
        let table = &mut scratch.table;
        table.clear();
        table.reserve(self.handlers.len());
        for h in &self.handlers {
            let start = to_u16(lay.pos(h.start)?)?;
            let end = to_u16(lay.pos(h.end)?)?;
            let handler = to_u16(lay.pos(h.handler)?)?;
            table.push((start, end, handler, h.catch_type));
        }
        if self.compress_catch_table {
            let pcs = &mut scratch.handler_pcs;
            pcs.clear();
            pcs.extend(table.iter().map(|t| t.2));
            let pcs = &*pcs;
            table.retain(|&(s, e, _, _)| {
                s != e && !(u32::from(s) + 1 == u32::from(e) && pcs.contains(&s))
            });
        }
        let table = &*table;
        out.len_u2(table.len(), "exception handlers")?;
        for &(start, end, handler, catch_type) in table {
            out.u2(start);
            out.u2(end);
            out.u2(handler);
            out.cp(pool, catch_type, RefKind::Plain);
        }
        let mut first_stack_map = true;
        out.len_u2(self.attributes.len(), "code attributes")?;
        for a in &self.attributes {
            let name = match a {
                CodeAttr::LineNumberTable(_) => pool.utf8_static("LineNumberTable"),
                CodeAttr::LocalVariableTable(_) => pool.utf8_static("LocalVariableTable"),
                CodeAttr::LocalVariableTypeTable(_) => pool.utf8_static("LocalVariableTypeTable"),
                CodeAttr::StackMapTable(_) => pool.utf8_static("StackMapTable"),
                CodeAttr::RuntimeVisibleTypeAnnotations(_) => {
                    pool.utf8_static("RuntimeVisibleTypeAnnotations")
                }
                CodeAttr::RuntimeInvisibleTypeAnnotations(_) => {
                    pool.utf8_static("RuntimeInvisibleTypeAnnotations")
                }
                CodeAttr::Raw { name, .. } => *name,
            };
            out.cp(pool, name, RefKind::Plain);
            let at = out.len();
            out.u4(0);
            let pos = |l: &Label| lay.pos(*l);
            match a {
                CodeAttr::LineNumberTable(lines) => {
                    out.len_u2(lines.len(), "line numbers")?;
                    for (l, line) in lines {
                        out.u2(to_u16(lay.pos(*l)?)?);
                        out.u2(*line);
                    }
                }
                CodeAttr::LocalVariableTable(vars) | CodeAttr::LocalVariableTypeTable(vars) => {
                    out.len_u2(vars.len(), "local variables")?;
                    for v in vars {
                        let s = lay.pos(v.start)?;
                        let e = lay.pos(v.end)?;
                        if e < s {
                            return Err(WriteError::BadRange);
                        }
                        out.u2(to_u16(s)?);
                        out.u2(to_u16(e - s)?);
                        out.cp(pool, v.name, RefKind::Plain);
                        out.cp(pool, v.descriptor, RefKind::Descriptor);
                        out.u2(v.index);
                    }
                }
                CodeAttr::StackMapTable(frames) => {
                    let insert = if first_stack_map { widened } else { &[] };
                    first_stack_map = false;
                    self.encode_stack_map(
                        frames,
                        insert,
                        &lay,
                        pool,
                        ctx,
                        out,
                        &mut scratch.initial,
                        &mut scratch.locals_buf,
                        &mut scratch.stack_buf,
                    )?;
                }
                CodeAttr::RuntimeVisibleTypeAnnotations(v)
                | CodeAttr::RuntimeInvisibleTypeAnnotations(v) => {
                    let catch_index = |label: &Label, catch_type: u16| {
                        let pc = lay.pos(*label)?;
                        Ok(table
                            .iter()
                            .position(|t| u32::from(t.0) == pc && t.3 == catch_type)
                            .map(|i| i as u16))
                    };
                    put_type_annotations(out, pool, v, &pos, &catch_index)?;
                }
                CodeAttr::Raw { data, .. } => out.extend_from_slice(data),
            }
            let len = out.len() - at - 4;
            out[at..at + 4].copy_from_slice(&(len as u32).to_be_bytes());
        }
        let Layout {
            item_pos,
            label_pos,
            wide,
            ..
        } = lay;
        scratch.item_pos = item_pos;
        scratch.label_pos = label_pos;
        scratch.wide = wide;
        scratch.trim_large();
        Ok(())
    }

    #[inline]
    fn resolve(t: &VType, lay: &Layout) -> Result<RT, WriteError> {
        Ok(match t {
            VType::Top => RT::Top,
            VType::Integer => RT::Integer,
            VType::Float => RT::Float,
            VType::Double => RT::Double,
            VType::Long => RT::Long,
            VType::Null => RT::Null,
            VType::UninitializedThis => RT::UninitializedThis,
            VType::Object(i) => RT::Object(*i),
            VType::Uninitialized(l) => RT::Uninitialized(to_u16(lay.pos(*l)?)?),
        })
    }

    #[inline]
    fn resolve_all(v: &[VType], lay: &Layout) -> Result<Vec<RT>, WriteError> {
        v.iter().map(|t| Self::resolve(t, lay)).collect()
    }

    #[inline]
    fn resolve_into(v: &[VType], lay: &Layout, out: &mut Vec<RT>) -> Result<(), WriteError> {
        out.clear();
        for t in v {
            out.push(Self::resolve(t, lay)?);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_stack_map(
        &self,
        frames: &[Frame],
        widened: &[usize],
        lay: &Layout,
        pool: &mut ConstantPoolBuilder,
        ctx: &MethodContext,
        out: &mut Rec,
        initial_buf: &mut Vec<RT>,
        locals_buf: &mut Vec<RT>,
        stack_buf: &mut Vec<RT>,
    ) -> Result<(), WriteError> {
        let mut unset: std::collections::HashMap<u32, &Vec<u16>, FxBuild> =
            std::collections::HashMap::default();
        let mut prev = 0u32;
        let mut sorted = true;
        for f in frames {
            let pos = lay.pos(f.label)?;
            if sorted {
                if pos < prev {
                    sorted = false;
                } else {
                    prev = pos;
                }
            }
            if let Some(u) = &f.unset {
                unset.insert(pos, u);
            }
        }
        let ordered = if sorted {
            FrameOrder::Direct(frames.iter(), lay)
        } else {
            let mut resolved: Vec<(u32, &FrameSpec)> = frames
                .iter()
                .map(|f| Ok((lay.pos(f.label)?, &f.spec)))
                .collect::<Result<_, WriteError>>()?;
            resolved.sort_by_key(|f| f.0);
            FrameOrder::Sorted(resolved.into_iter())
        };
        let larval = |out: &mut Rec, pool: &ConstantPoolBuilder, pos: u32| {
            if !unset.is_empty()
                && let Some(fields) = unset.get(&pos)
            {
                out.u1(246);
                out.u2(fields.len() as u16);
                for &f in fields.iter() {
                    out.cp(pool, f, RefKind::Plain);
                }
            }
        };
        let needs_state = !widened.is_empty()
            || frames
                .iter()
                .any(|f| matches!(&f.spec, FrameSpec::Auto { .. }));
        if !needs_state {
            out.len_u2(frames.len(), "stack map frames")?;
            let mut prev: i64 = -1;
            for item in ordered {
                let (pos, spec) = item?;
                let delta = pos as i64 - prev - 1;
                if delta < 0 {
                    return Err(WriteError::DuplicateFrame(pos));
                }
                prev = pos as i64;
                let delta = to_u16(delta as u32)?;
                larval(out, pool, pos);
                match spec {
                    FrameSpec::Same { extended } => put_same(out, delta, *extended),
                    FrameSpec::SameLocals1 { stack, extended } => {
                        put_same1(out, pool, delta, &Self::resolve(stack, lay)?, *extended)
                    }
                    FrameSpec::Chop(k) => {
                        if !(1..=3).contains(k) {
                            return Err(WriteError::BadFrame);
                        }
                        out.u1(251 - k);
                        out.u2(delta);
                    }
                    FrameSpec::Append(locals) => {
                        if !(1..=3).contains(&locals.len()) {
                            return Err(WriteError::BadFrame);
                        }
                        out.u1(251 + locals.len() as u8);
                        out.u2(delta);
                        for t in locals {
                            put_vtype(out, pool, &Self::resolve(t, lay)?);
                        }
                    }
                    FrameSpec::Full { locals, stack } | FrameSpec::Auto { locals, stack } => {
                        Self::resolve_into(locals, lay, locals_buf)?;
                        Self::resolve_into(stack, lay, stack_buf)?;
                        put_full(out, pool, delta, locals_buf, stack_buf)?;
                    }
                }
            }
            return Ok(());
        }
        initial_buf.clear();
        initial_locals_into(pool, ctx, initial_buf)?;
        if widened.is_empty() {
            out.len_u2(frames.len(), "stack map frames")?;
            let mut prev: i64 = -1;
            let mut prev_locals = std::mem::take(initial_buf);
            locals_buf.clear();
            let need_locals = prev_locals.len().max(8);
            if locals_buf.capacity() < need_locals {
                locals_buf.reserve(need_locals - locals_buf.capacity());
            }
            stack_buf.clear();
            if stack_buf.capacity() < 8 {
                stack_buf.reserve(8 - stack_buf.capacity());
            }
            for item in ordered {
                let (pos, spec) = item?;
                let delta = pos as i64 - prev - 1;
                if delta < 0 {
                    return Err(WriteError::DuplicateFrame(pos));
                }
                prev = pos as i64;
                let delta = to_u16(delta as u32)?;
                larval(out, pool, pos);
                let (full, use_prev) = match spec {
                    FrameSpec::Auto { locals, stack } => {
                        Self::resolve_into(locals, lay, locals_buf)?;
                        Self::resolve_into(stack, lay, stack_buf)?;
                        (false, false)
                    }
                    FrameSpec::Full { locals, stack } => {
                        Self::resolve_into(locals, lay, locals_buf)?;
                        Self::resolve_into(stack, lay, stack_buf)?;
                        (true, false)
                    }
                    FrameSpec::Same { .. } => {
                        stack_buf.clear();
                        (false, true)
                    }
                    FrameSpec::SameLocals1 { stack, .. } => {
                        stack_buf.clear();
                        stack_buf.push(Self::resolve(stack, lay)?);
                        (false, true)
                    }
                    FrameSpec::Chop(k) => {
                        let k = *k as usize;
                        if k > prev_locals.len() {
                            return Err(WriteError::BadFrame);
                        }
                        locals_buf.clear();
                        locals_buf.extend_from_slice(&prev_locals[..prev_locals.len() - k]);
                        stack_buf.clear();
                        (false, false)
                    }
                    FrameSpec::Append(extra) => {
                        locals_buf.clear();
                        locals_buf.extend_from_slice(&prev_locals);
                        for t in extra {
                            locals_buf.push(Self::resolve(t, lay)?);
                        }
                        stack_buf.clear();
                        (false, false)
                    }
                };
                let locals: &[RT] = if use_prev { &prev_locals } else { locals_buf };
                if full {
                    put_full(out, pool, delta, locals, stack_buf)?;
                } else {
                    put_compact(out, pool, delta, &prev_locals, locals, stack_buf)?;
                }
                if !use_prev {
                    std::mem::swap(&mut prev_locals, locals_buf);
                }
            }
            *initial_buf = prev_locals;
            return Ok(());
        }
        let mut states: Vec<(u32, bool, Vec<RT>, Vec<RT>)> = Vec::with_capacity(frames.len());
        for item in ordered {
            let (pos, spec) = item?;
            let prev_locals = states
                .last()
                .map_or(initial_buf.as_slice(), |s| s.2.as_slice());
            let (full, locals, stack) = match spec {
                FrameSpec::Auto { locals, stack } => (
                    false,
                    Self::resolve_all(locals, lay)?,
                    Self::resolve_all(stack, lay)?,
                ),
                FrameSpec::Full { locals, stack } => (
                    true,
                    Self::resolve_all(locals, lay)?,
                    Self::resolve_all(stack, lay)?,
                ),
                FrameSpec::Same { .. } => (false, prev_locals.to_vec(), Vec::new()),
                FrameSpec::SameLocals1 { stack, .. } => (
                    false,
                    prev_locals.to_vec(),
                    vec![Self::resolve(stack, lay)?],
                ),
                FrameSpec::Chop(k) => {
                    let k = *k as usize;
                    if k > prev_locals.len() {
                        return Err(WriteError::BadFrame);
                    }
                    (
                        false,
                        prev_locals[..prev_locals.len() - k].to_vec(),
                        Vec::new(),
                    )
                }
                FrameSpec::Append(extra) => {
                    let mut l = prev_locals.to_vec();
                    l.extend(Self::resolve_all(extra, lay)?);
                    (false, l, Vec::new())
                }
            };
            states.push((pos, full, locals, stack));
        }
        for &k in widened {
            let at = lay.item_pos[k] + 8;
            if states.iter().any(|s| s.0 == at) {
                continue;
            }
            let (locals, stack) =
                self.state_after_branch(k, &states, initial_buf, lay, pool, ctx)?;
            let i = states.partition_point(|s| s.0 < at);
            states.insert(i, (at, false, locals, stack));
        }
        out.len_u2(states.len(), "stack map frames")?;
        let mut prev: i64 = -1;
        let mut prev_locals: &[RT] = initial_buf;
        for (pos, full, locals, stack) in &states {
            let delta = *pos as i64 - prev - 1;
            if delta < 0 {
                return Err(WriteError::DuplicateFrame(*pos));
            }
            prev = *pos as i64;
            let delta = to_u16(delta as u32)?;
            larval(out, pool, *pos);
            if *full {
                put_full(out, pool, delta, locals, stack)?;
            } else {
                put_compact(out, pool, delta, prev_locals, locals, stack)?;
            }
            prev_locals = locals;
        }
        Ok(())
    }

    fn state_after_branch(
        &self,
        k: usize,
        states: &[(u32, bool, Vec<RT>, Vec<RT>)],
        initial: &[RT],
        lay: &Layout,
        pool: &mut ConstantPoolBuilder,
        ctx: &MethodContext,
    ) -> Result<(Vec<RT>, Vec<RT>), WriteError> {
        let branch_pos = lay.item_pos[k];
        let start = states.iter().rev().find(|s| s.0 <= branch_pos);
        let (start_pos, locals, stack) = match start {
            Some(s) => (s.0, &s.2[..], &s.3[..]),
            None => (0, initial, &[][..]),
        };
        let mut sim = Sim {
            locals: to_slots(locals),
            stack: to_slots(stack),
        };
        let first = lay.item_pos.partition_point(|&p| p < start_pos);
        for j in first..k {
            if let Item::Insn(insn) = &self.items[j] {
                if lay.item_pos[j] < start_pos {
                    continue;
                }
                self.simulate(&mut sim, insn, lay.item_pos[j], lay, pool, ctx)?;
            }
        }
        let Item::Insn(Insn::Branch { opcode, .. }) = &self.items[k] else {
            return Err(WriteError::CannotInsertFrame(branch_pos));
        };
        let (pop, _) = opcode
            .fixed_stack_effect()
            .ok_or(WriteError::CannotInsertFrame(branch_pos))?;
        sim.pop(pop as usize, branch_pos)?;
        let mut locals = from_slots(&sim.locals);
        while locals.last() == Some(&RT::Top) {
            locals.pop();
        }
        Ok((locals, from_slots(&sim.stack)))
    }

    fn new_class_at(&self, pos: u16, lay: &Layout) -> Option<u16> {
        let k = lay.item_pos.partition_point(|&p| p < pos as u32);
        self.items[k..]
            .iter()
            .zip(&lay.item_pos[k..])
            .take_while(|(_, p)| **p == pos as u32)
            .find_map(|(item, _)| match item {
                Item::Insn(Insn::Constant {
                    opcode: Opcode::New,
                    index,
                }) => Some(*index),
                _ => None,
            })
    }

    fn simulate(
        &self,
        sim: &mut Sim,
        insn: &Insn,
        pos: u32,
        lay: &Layout,
        pool: &mut ConstantPoolBuilder,
        ctx: &MethodContext,
    ) -> Result<(), WriteError> {
        let fail = WriteError::CannotInsertFrame(pos);
        match insn {
            Insn::Op(op) | Insn::Local { opcode: op, .. } => {
                let local = match insn {
                    Insn::Local { index, .. } => Some(*index),
                    _ => op.implicit_local(),
                };
                let c = op.code();
                if let Some(index) = local {
                    let i = index as usize;
                    if (0x15..=0x19).contains(&c) || (0x1a..=0x2d).contains(&c) {
                        let t = *sim.locals.get(i).ok_or(fail)?;
                        sim.push(t);
                        return Ok(());
                    }
                    if *op == Opcode::Ret {
                        return Err(fail);
                    }
                    let n = op.local_slot_size() as usize;
                    let v = sim.pop(n, pos)?;
                    if sim.locals.len() < i + n {
                        sim.locals.resize(i + n, RT::Top);
                    }
                    if i > 0 && sim.locals[i - 1].is_category2() {
                        sim.locals[i - 1] = RT::Top;
                    }
                    if sim.locals[i + n - 1].is_category2() && i + n < sim.locals.len() {
                        sim.locals[i + n] = RT::Top;
                    }
                    sim.locals[i..i + n].copy_from_slice(&v);
                    return Ok(());
                }
                match op {
                    Opcode::Aaload => {
                        sim.pop(1, pos)?;
                        let a = sim.pop(1, pos)?[0];
                        let t = match a {
                            RT::Object(i) => {
                                let name = pool.class_name_at(i).ok_or(fail)?.to_vec();
                                if name.first() != Some(&b'[') {
                                    return Err(fail);
                                }
                                let elem = std::str::from_utf8(&name[1..])
                                    .map_err(|_| fail)?
                                    .to_string();
                                field_vtype(pool, &elem).ok_or(fail)?
                            }
                            RT::Null => RT::Null,
                            _ => return Err(fail),
                        };
                        sim.push(t);
                    }
                    Opcode::Dup => sim.dup(1, 0, pos)?,
                    Opcode::DupX1 => sim.dup(1, 1, pos)?,
                    Opcode::DupX2 => sim.dup(1, 2, pos)?,
                    Opcode::Dup2 => sim.dup(2, 0, pos)?,
                    Opcode::Dup2X1 => sim.dup(2, 1, pos)?,
                    Opcode::Dup2X2 => sim.dup(2, 2, pos)?,
                    Opcode::Swap => {
                        let v = sim.pop(2, pos)?;
                        sim.stack.push(v[1]);
                        sim.stack.push(v[0]);
                    }
                    Opcode::AconstNull => sim.push(RT::Null),
                    Opcode::Arraylength => {
                        sim.pop(1, pos)?;
                        sim.push(RT::Integer);
                    }
                    Opcode::Jsr | Opcode::JsrW => return Err(fail),
                    _ => {
                        if op.is_unconditional() {
                            return Err(fail);
                        }
                        let (p, _) = op.fixed_stack_effect().ok_or(fail)?;
                        sim.pop(p as usize, pos)?;
                        if let Some(t) = result_type(*op) {
                            sim.push(t);
                        }
                    }
                }
            }
            Insn::Iinc { .. } => {}
            Insn::Bipush(_) | Insn::Sipush(_) => sim.push(RT::Integer),
            Insn::Ldc { index, .. }
            | Insn::Constant {
                opcode: Opcode::LdcW | Opcode::Ldc2W,
                index,
            } => {
                let t = match pool.get(*index).ok_or(fail)?.clone() {
                    PoolEntry::Integer(_) => RT::Integer,
                    PoolEntry::Float(_) => RT::Float,
                    PoolEntry::Long(_) => RT::Long,
                    PoolEntry::Double(_) => RT::Double,
                    PoolEntry::String(_) => RT::Object(pool.class("java/lang/String")),
                    PoolEntry::Class(_) => RT::Object(pool.class("java/lang/Class")),
                    PoolEntry::MethodType(_) => {
                        RT::Object(pool.class("java/lang/invoke/MethodType"))
                    }
                    PoolEntry::MethodHandle(..) => {
                        RT::Object(pool.class("java/lang/invoke/MethodHandle"))
                    }
                    PoolEntry::Dynamic(..) => {
                        let d = pool.member_at(*index).ok_or(fail)?.2.to_vec();
                        let d = String::from_utf8(d).map_err(|_| fail)?;
                        field_vtype(pool, &d).ok_or(fail)?
                    }
                    _ => return Err(fail),
                };
                sim.push(t);
            }
            Insn::Constant { opcode, index } => match opcode {
                Opcode::Getstatic | Opcode::Putstatic | Opcode::Getfield | Opcode::Putfield => {
                    let d = pool.member_at(*index).ok_or(fail)?.2.to_vec();
                    let d = String::from_utf8(d).map_err(|_| fail)?;
                    let t = field_vtype(pool, &d).ok_or(fail)?;
                    let size = 1 + usize::from(t.is_category2());
                    match opcode {
                        Opcode::Getstatic => sim.push(t),
                        Opcode::Putstatic => {
                            sim.pop(size, pos)?;
                        }
                        Opcode::Getfield => {
                            sim.pop(1, pos)?;
                            sim.push(t);
                        }
                        _ => {
                            sim.pop(size + 1, pos)?;
                        }
                    }
                }
                Opcode::Invokevirtual | Opcode::Invokespecial | Opcode::Invokestatic => {
                    let (_, name, d) = pool.member_at(*index).ok_or(fail)?;
                    let is_init = name == &b"<init>"[..];
                    let d = String::from_utf8(d.to_vec()).map_err(|_| fail)?;
                    self.invoke(
                        sim,
                        pool,
                        &d,
                        *opcode != Opcode::Invokestatic,
                        is_init,
                        pos,
                        lay,
                        ctx,
                    )?;
                }
                Opcode::New => sim.push(RT::Uninitialized(to_u16(pos)?)),
                Opcode::Anewarray => {
                    sim.pop(1, pos)?;
                    let name = pool.class_name_at(*index).ok_or(fail)?.to_vec();
                    let mut arr = vec![b'['];
                    if name.first() == Some(&b'[') {
                        arr.extend_from_slice(&name);
                    } else {
                        arr.push(b'L');
                        arr.extend_from_slice(&name);
                        arr.push(b';');
                    }
                    sim.push(RT::Object(pool.class_bytes(&arr)));
                }
                Opcode::Checkcast => {
                    sim.pop(1, pos)?;
                    sim.push(RT::Object(*index));
                }
                Opcode::Instanceof => {
                    sim.pop(1, pos)?;
                    sim.push(RT::Integer);
                }
                _ => return Err(fail),
            },
            Insn::InvokeInterface { index, .. } | Insn::InvokeDynamic(index) => {
                let d = pool.member_at(*index).ok_or(fail)?.2.to_vec();
                let d = String::from_utf8(d).map_err(|_| fail)?;
                let recv = matches!(insn, Insn::InvokeInterface { .. });
                self.invoke(sim, pool, &d, recv, false, pos, lay, ctx)?;
            }
            Insn::MultiANewArray { index, dimensions } => {
                sim.pop(*dimensions as usize, pos)?;
                sim.push(RT::Object(*index));
            }
            Insn::NewArray(t) => {
                sim.pop(1, pos)?;
                let name = match t {
                    4 => "[Z",
                    5 => "[C",
                    6 => "[F",
                    7 => "[D",
                    8 => "[B",
                    9 => "[S",
                    10 => "[I",
                    11 => "[J",
                    _ => return Err(fail),
                };
                sim.push(RT::Object(pool.class(name)));
            }
            Insn::Branch { opcode, .. } => {
                if opcode.is_unconditional() || matches!(opcode, Opcode::Jsr | Opcode::JsrW) {
                    return Err(fail);
                }
                let (p, _) = opcode.fixed_stack_effect().ok_or(fail)?;
                sim.pop(p as usize, pos)?;
            }
            Insn::TableSwitch { .. } | Insn::LookupSwitch { .. } => return Err(fail),
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn invoke(
        &self,
        sim: &mut Sim,
        pool: &mut ConstantPoolBuilder,
        desc: &str,
        receiver: bool,
        is_init: bool,
        pos: u32,
        lay: &Layout,
        ctx: &MethodContext,
    ) -> Result<(), WriteError> {
        let fail = WriteError::CannotInsertFrame(pos);
        let m = MethodDescriptor::parse(desc).map_err(|_| fail)?;
        sim.pop(m.parameter_slots() as usize, pos)?;
        if receiver {
            let r = sim.pop(1, pos)?[0];
            if is_init {
                let init = match r {
                    RT::UninitializedThis => RT::Object(ctx.this_class),
                    RT::Uninitialized(p) => RT::Object(self.new_class_at(p, lay).ok_or(fail)?),
                    _ => r,
                };
                for t in sim.locals.iter_mut().chain(sim.stack.iter_mut()) {
                    if *t == r {
                        *t = init;
                    }
                }
            }
        }
        if let Some(rt) = m.return_type {
            let t = field_type_vtype(pool, &rt);
            sim.push(t);
        }
        Ok(())
    }
}

struct Sim {
    locals: Vec<RT>,
    stack: Vec<RT>,
}

impl Sim {
    fn push(&mut self, t: RT) {
        self.stack.push(t);
        if t.is_category2() {
            self.stack.push(RT::Top);
        }
    }

    fn pop(&mut self, n: usize, pos: u32) -> Result<Vec<RT>, WriteError> {
        if self.stack.len() < n {
            return Err(WriteError::CannotInsertFrame(pos));
        }
        Ok(self.stack.split_off(self.stack.len() - n))
    }

    fn dup(&mut self, m: usize, x: usize, pos: u32) -> Result<(), WriteError> {
        let len = self.stack.len();
        if len < m + x {
            return Err(WriteError::CannotInsertFrame(pos));
        }
        let copy: Vec<RT> = self.stack[len - m..].to_vec();
        let at = len - m - x;
        self.stack.splice(at..at, copy);
        Ok(())
    }
}

fn to_slots(entries: &[RT]) -> Vec<RT> {
    let mut v = Vec::with_capacity(entries.len() + 2);
    for t in entries {
        v.push(*t);
        if t.is_category2() {
            v.push(RT::Top);
        }
    }
    v
}

fn from_slots(slots: &[RT]) -> Vec<RT> {
    let mut v = Vec::with_capacity(slots.len());
    let mut i = 0;
    while i < slots.len() {
        v.push(slots[i]);
        i += if slots[i].is_category2() { 2 } else { 1 };
    }
    v
}

fn result_type(op: Opcode) -> Option<RT> {
    let c = op.code();
    let by4 = |b: u8| match (c - b) % 4 {
        0 => RT::Integer,
        1 => RT::Long,
        2 => RT::Float,
        _ => RT::Double,
    };
    Some(match c {
        0x02..=0x08 => RT::Integer,
        0x09 | 0x0a => RT::Long,
        0x0b..=0x0d => RT::Float,
        0x0e | 0x0f => RT::Double,
        0x2e | 0x33..=0x35 => RT::Integer,
        0x2f => RT::Long,
        0x30 => RT::Float,
        0x31 => RT::Double,
        0x60..=0x77 => by4(0x60),
        0x78..=0x83 => {
            if (c - 0x78).is_multiple_of(2) {
                RT::Integer
            } else {
                RT::Long
            }
        }
        0x85 | 0x8c | 0x8f => RT::Long,
        0x86 | 0x89 | 0x90 => RT::Float,
        0x87 | 0x8a | 0x8d => RT::Double,
        0x88 | 0x8b | 0x8e | 0x91..=0x98 => RT::Integer,
        _ => return None,
    })
}

fn field_type_vtype(pool: &mut ConstantPoolBuilder, t: &FieldType<'_>) -> RT {
    if t.dimensions > 0 {
        return RT::Object(pool.class(&t.to_string()));
    }
    match t.element {
        ElementType::Base(BaseType::Long) => RT::Long,
        ElementType::Base(BaseType::Double) => RT::Double,
        ElementType::Base(BaseType::Float) => RT::Float,
        ElementType::Base(_) => RT::Integer,
        ElementType::Object(n) => RT::Object(pool.class(n)),
    }
}

fn field_vtype(pool: &mut ConstantPoolBuilder, desc: &str) -> Option<RT> {
    let t = FieldType::parse(desc).ok()?;
    Some(field_type_vtype(pool, &t))
}

pub(crate) fn initial_locals(
    pool: &mut ConstantPoolBuilder,
    ctx: &MethodContext,
) -> Result<Vec<RT>, WriteError> {
    let mut v = Vec::new();
    initial_locals_into(pool, ctx, &mut v)?;
    Ok(v)
}

fn initial_locals_into(
    pool: &mut ConstantPoolBuilder,
    ctx: &MethodContext,
    v: &mut Vec<RT>,
) -> Result<(), WriteError> {
    let desc = JavaStr::from_bytes(&ctx.descriptor)
        .to_str()
        .ok_or(WriteError::BadDescriptor)?;
    let s: &str = &desc;
    let b = s.as_bytes();
    if b.first() != Some(&b'(') {
        return Err(WriteError::BadDescriptor);
    }
    v.clear();
    if ctx.access_flags & access::STATIC == 0 {
        let is_object = pool.class_name_at(ctx.this_class) == Some(b"java/lang/Object");
        if ctx.is_init && !is_object {
            v.push(RT::UninitializedThis);
        } else {
            v.push(RT::Object(ctx.this_class));
        }
    }
    let mut i = 1;
    let mut slots = 0usize;
    loop {
        match b.get(i) {
            Some(b')') => break,
            Some(_) => {
                let (t, end) =
                    FieldType::parse_prefix(s, i).map_err(|_| WriteError::BadDescriptor)?;
                slots += t.slot_size() as usize;
                if slots > 255 {
                    return Err(WriteError::BadDescriptor);
                }
                v.push(field_type_vtype(pool, &t));
                i = end;
            }
            None => return Err(WriteError::BadDescriptor),
        }
    }
    i += 1;
    if b.get(i) == Some(&b'V') {
        i += 1;
    } else {
        let (_, end) = FieldType::parse_prefix(s, i).map_err(|_| WriteError::BadDescriptor)?;
        i = end;
    }
    if i != b.len() {
        return Err(WriteError::BadDescriptor);
    }
    Ok(())
}

#[inline]
fn put_vtype(out: &mut Rec, pool: &ConstantPoolBuilder, t: &RT) {
    match t {
        RT::Top => out.u1(0),
        RT::Integer => out.u1(1),
        RT::Float => out.u1(2),
        RT::Double => out.u1(3),
        RT::Long => out.u1(4),
        RT::Null => out.u1(5),
        RT::UninitializedThis => out.u1(6),
        RT::Object(i) => {
            out.u1(7);
            out.cp(pool, *i, RefKind::Plain);
        }
        RT::Uninitialized(o) => {
            out.u1(8);
            out.u2(*o);
        }
    }
}

#[inline]
fn put_same(out: &mut Rec, delta: u16, extended: bool) {
    if extended || delta > 63 {
        out.u1(251);
        out.u2(delta);
    } else {
        out.u1(delta as u8);
    }
}

#[inline]
fn put_same1(out: &mut Rec, pool: &ConstantPoolBuilder, delta: u16, stack: &RT, extended: bool) {
    if extended || delta > 63 {
        out.u1(247);
        out.u2(delta);
    } else {
        out.u1(64 + delta as u8);
    }
    put_vtype(out, pool, stack);
}

#[inline]
fn put_full(
    out: &mut Rec,
    pool: &ConstantPoolBuilder,
    delta: u16,
    locals: &[RT],
    stack: &[RT],
) -> Result<(), WriteError> {
    out.u1(255);
    out.u2(delta);
    out.len_u2(locals.len(), "frame locals")?;
    for t in locals {
        put_vtype(out, pool, t);
    }
    out.len_u2(stack.len(), "frame stack")?;
    for t in stack {
        put_vtype(out, pool, t);
    }
    Ok(())
}

const MAX_LOCAL_LENGTH_DIFF: i64 = 4;

#[inline]
fn compare_locals(prev: &[RT], next: &[RT]) -> Option<i64> {
    let diff = prev.len() as i64 - next.len() as i64;
    if !(-MAX_LOCAL_LENGTH_DIFF..=MAX_LOCAL_LENGTH_DIFF).contains(&diff) {
        return None;
    }
    let n = prev.len().min(next.len());
    if prev[..n] != next[..n] {
        return None;
    }
    Some(diff)
}

#[inline]
fn put_compact(
    out: &mut Rec,
    pool: &ConstantPoolBuilder,
    delta: u16,
    prev: &[RT],
    locals: &[RT],
    stack: &[RT],
) -> Result<(), WriteError> {
    if stack.len() == 1 {
        if locals.len() == prev.len() && compare_locals(prev, locals) == Some(0) {
            put_same1(out, pool, delta, &stack[0], false);
            return Ok(());
        }
    } else if stack.is_empty() {
        match compare_locals(prev, locals) {
            Some(0) => {
                put_same(out, delta, false);
                return Ok(());
            }
            Some(d) if -MAX_LOCAL_LENGTH_DIFF < d && d < 0 => {
                out.u1((251 - d) as u8);
                out.u2(delta);
                for t in &locals[prev.len()..] {
                    put_vtype(out, pool, t);
                }
                return Ok(());
            }
            Some(d) if 0 < d && d < MAX_LOCAL_LENGTH_DIFF => {
                out.u1((251 - d) as u8);
                out.u2(delta);
                return Ok(());
            }
            _ => {}
        }
    }
    put_full(out, pool, delta, locals, stack)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widening_is_local_to_the_method_at_the_short_branch_limit() {
        let mut scratch = CodeScratch::default();
        for offset in [32767, 32768, 32767] {
            let mut code = CodeBuilder::new();
            let target = code.new_label();
            code.branch(Opcode::Goto, target);
            for _ in 3..offset {
                code.op(Opcode::Nop);
            }
            code.bind(target);
            code.op(Opcode::Return);
            let layout = code.layout(&mut scratch).unwrap();
            let wide = offset > i16::MAX as u32;
            assert_eq!(layout.len, offset + 1 + if wide { 2 } else { 0 });
            assert_eq!(layout.wide.is_empty(), !wide);
            scratch.wide = layout.wide;
        }
    }
}
