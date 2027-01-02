use std::sync::Arc;

use merapi_model::{ClassId, Flags, PrimitiveType, Type};
use merapi_span::{FileId, Symbol, TextSize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LocalId(pub u32);

impl LocalId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TargetId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VarKind {
    Local,
    Param,
    CatchParam,
    MultiCatchParam,
    Resource,
    Binding,
    PreservedBinding,
}

#[derive(Clone, Debug)]
pub struct LocalVar {
    pub name: Symbol,
    pub ty: Type,
    pub pos: TextSize,
    pub synthetic: bool,
    pub is_final: bool,
    pub constant: bool,
    pub kind: VarKind,
    pub annos: Vec<crate::annotate::PathAnno>,
    pub decl_annos: Vec<crate::annotate::Compound>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(Arc<[u16]>),
}

impl Const {
    pub fn is_too_long(&self) -> bool {
        matches!(self, Const::String(units) if units.len() >= 0xFFFF)
    }

    pub fn same_value(&self, other: &Const) -> bool {
        match (self, other) {
            (Const::Float(a), Const::Float(b)) => {
                a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
            }
            (Const::Double(a), Const::Double(b)) => {
                a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
            }
            _ => self == other,
        }
    }

    pub fn as_int(&self) -> Option<i32> {
        match self {
            Const::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        self.as_int().map(|v| v != 0)
    }

    pub fn string(text: &str) -> Const {
        Const::String(text.encode_utf16().collect::<Vec<_>>().into())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MemberRef {
    pub owner: ClassId,
    pub name: Symbol,
    pub descriptor: Symbol,
    pub owner_is_interface: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InvokeKind {
    Static,
    Virtual,
    Interface,
    Special,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnaryOp {
    Plus,
    Neg,
    BitNot,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    Ushr,
    And,
    Or,
    Xor,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl BinaryOp {
    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
        )
    }

    pub fn is_shift(self) -> bool {
        matches!(self, BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Ushr)
    }

    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Rem => "%",
            BinaryOp::Shl => "<<",
            BinaryOp::Shr => ">>",
            BinaryOp::Ushr => ">>>",
            BinaryOp::And => "&",
            BinaryOp::Or => "|",
            BinaryOp::Xor => "^",
            BinaryOp::Eq => "==",
            BinaryOp::Ne => "!=",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operand {
    Prim(PrimitiveType),
    String,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
    pub constant: Option<Const>,
    pub pos: TextSize,
    pub annos: Vec<crate::annotate::TypeAnno>,
    pub literal: bool,
    pub before: [u8; 3],
}

pub type ParenPositions = Option<Box<[Option<TextSize>; 3]>>;

#[derive(Clone, Debug)]
pub enum ExprKind {
    Const,
    Null,
    Local(LocalId),
    This,
    StaticField {
        field: MemberRef,
        named: bool,
        simple: bool,
    },
    Field {
        receiver: Box<Expr>,
        field: MemberRef,
        named: bool,
        inline: Option<Box<Const>>,
    },
    ArrayLength(Box<Expr>),
    ArrayElement {
        array: Box<Expr>,
        index: Box<Expr>,
    },
    Invoke {
        kind: InvokeKind,
        receiver: Option<Box<Expr>>,
        method: MemberRef,
        args: Vec<Expr>,
        thrown: Box<[Type]>,
        param_types: Box<[Type]>,
    },
    New {
        class: ClassId,
        ctor: MemberRef,
        args: Vec<Expr>,
        thrown: Box<[Type]>,
        param_types: Box<[Type]>,
        refs: Vec<CaptureRef>,
    },
    ClassLit(Type),
    AssertionsDisabled,
    OuterThis {
        class: ClassId,
    },
    Captured {
        frame: u32,
        local: LocalId,
        name: Symbol,
    },
    Bootstrap(Box<IndyCall>),
    NewArray {
        dims: Vec<Expr>,
    },
    ArrayLiteral {
        elements: Vec<Expr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Not(Box<Expr>),
    Binary {
        op: BinaryOp,
        operand: PrimitiveType,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    RefCompare {
        equal: bool,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    CondAnd(Box<Expr>, Box<Expr>),
    CondOr(Box<Expr>, Box<Expr>),
    Conditional {
        cond: Box<Expr>,
        then: Box<Expr>,
        otherwise: Box<Expr>,
        parens: ParenPositions,
    },
    InstanceOf {
        expr: Box<Expr>,
        test: Type,
    },
    CheckCast(Box<Expr>),
    Convert {
        expr: Box<Expr>,
        from: PrimitiveType,
        to: PrimitiveType,
    },
    Box {
        expr: Box<Expr>,
        prim: PrimitiveType,
    },
    Unbox {
        expr: Box<Expr>,
        prim: PrimitiveType,
    },
    StringConcat(Vec<Expr>),
    Seq {
        first: Box<Expr>,
        then: Box<Expr>,
    },
    Assign {
        target: Box<Expr>,
        value: Box<Expr>,
    },
    CompoundAssign {
        op: BinaryOp,
        operand: Operand,
        target: Box<Expr>,
        value: Box<Expr>,
        dependent: bool,
    },
    IncDec {
        target: Box<Expr>,
        increment: bool,
        prefix: bool,
        operand: PrimitiveType,
    },
    Lambda(Box<Lambda>),
    MethodRef(Box<MethodRef>),
    Indy(Box<Indy>),
    NullCheck(Box<Expr>),
    SelectorCheck(Box<Expr>),
    Switch(Box<SwitchStmt>),
    Let {
        stmts: Vec<Stmt>,
        expr: Box<Expr>,
    },
    PatternTest {
        expr: Box<Expr>,
        unerased: Option<Type>,
        pattern: Box<Pattern>,
    },
    Guarded(Box<Expr>),
    Error,
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub kind: PatternKind,
    pub ty: Type,
    pub pos: TextSize,
}

#[derive(Clone, Debug)]
pub enum PatternKind {
    Binding(Option<LocalId>),
    Any,
    Record {
        record: ClassId,
        components: Vec<RecordComponentPattern>,
    },
}

#[derive(Clone, Debug)]
pub struct RecordComponentPattern {
    pub accessor: MemberRef,
    pub ty: Type,
    pub pattern: Pattern,
}

#[derive(Clone, Debug)]
pub enum CaseLabel {
    Const(Const, Type),
    Enum { class: ClassId, name: Symbol },
    Null,
    Pattern(Pattern),
}

#[derive(Clone, Debug)]
pub struct Functional {
    pub target: Type,
    pub iface: ClassId,
    pub sam_name: Symbol,
    pub sam_desc: Symbol,
    pub inst_desc: Symbol,
    pub desc_params: Vec<Type>,
    pub desc_ret: Type,
    pub desc_thrown: Vec<Type>,
    pub serializable: bool,
    pub markers: Vec<ClassId>,
    pub bridges: Vec<Symbol>,
    pub has_bridges: bool,
    pub alt: bool,
}

#[derive(Clone, Debug)]
pub struct Lambda {
    pub func: Functional,
    pub params: Vec<LocalId>,
    pub param_annos: Vec<(u8, crate::annotate::PathAnno)>,
    pub body: Block,
    pub expression: bool,
    pub can_complete_normally: bool,
    pub from_method_ref: bool,
    pub implicit_params: bool,
    pub captures_this: bool,
    pub locals: (u32, u32),
    pub extra: Vec<LocalId>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RefKind {
    Static,
    Bound,
    Unbound,
    TopLevel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HandleKind {
    InvokeStatic,
    InvokeVirtual,
    InvokeInterface,
    InvokeSpecial,
    NewInvokeSpecial,
}

impl HandleKind {
    pub fn code(self) -> u8 {
        match self {
            HandleKind::InvokeVirtual => 5,
            HandleKind::InvokeStatic => 6,
            HandleKind::InvokeSpecial => 7,
            HandleKind::NewInvokeSpecial => 8,
            HandleKind::InvokeInterface => 9,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MethodRef {
    pub func: Functional,
    pub kind: RefKind,
    pub receiver: Option<Box<Expr>>,
    pub method: MemberRef,
    pub handle: HandleKind,
    pub object_method: Option<MemberRef>,
}

#[derive(Clone, Debug)]
pub struct Indy {
    pub func: Functional,
    pub handle: HandleKind,
    pub implementation: MemberRef,
    pub args: Vec<Expr>,
    pub descriptor: Symbol,
}

impl Expr {
    pub fn new(kind: ExprKind, ty: Type, pos: TextSize) -> Expr {
        Expr {
            kind,
            ty,
            constant: None,
            pos,
            annos: Vec::new(),
            literal: false,
            before: [0; 3],
        }
    }

    pub fn constant(value: Const, ty: Type, pos: TextSize) -> Expr {
        Expr {
            kind: ExprKind::Const,
            ty,
            constant: Some(value),
            pos,
            annos: Vec::new(),
            literal: false,
            before: [0; 3],
        }
    }

    pub fn error(pos: TextSize) -> Expr {
        Expr::new(ExprKind::Error, Type::Error, pos)
    }

    pub fn is_error(&self) -> bool {
        matches!(self.ty, Type::Error)
    }

    #[inline]
    pub fn start(&self) -> TextSize {
        let [a, b, c] = self.before;
        let before = i32::from_le_bytes([0, a, b, c]) >> 8;
        TextSize::from(u32::from(self.pos).wrapping_sub(before as u32))
    }

    #[inline]
    pub fn set_start(&mut self, start: TextSize) {
        let before = u32::from(self.pos).wrapping_sub(start.into()) as i32;
        let [a, b, c, _] = before.to_le_bytes();
        self.before = if before == before << 8 >> 8 {
            [a, b, c]
        } else {
            [0; 3]
        };
    }

    pub fn move_to(&mut self, pos: TextSize) {
        let start = self.start();
        self.pos = pos;
        self.set_start(start);
    }

    pub fn is_retyped(&self) -> bool {
        matches!(
            self.kind,
            ExprKind::Invoke { .. }
                | ExprKind::Field { .. }
                | ExprKind::StaticField { .. }
                | ExprKind::ArrayElement { .. }
        )
    }

    pub fn leading(&self) -> Option<&Expr> {
        match &self.kind {
            ExprKind::Field { receiver: x, .. }
            | ExprKind::Invoke {
                receiver: Some(x), ..
            }
            | ExprKind::ArrayLength(x)
            | ExprKind::ArrayElement { array: x, .. }
            | ExprKind::Binary { lhs: x, .. }
            | ExprKind::RefCompare { lhs: x, .. }
            | ExprKind::CondAnd(x, _)
            | ExprKind::CondOr(x, _)
            | ExprKind::Conditional { cond: x, .. }
            | ExprKind::InstanceOf { expr: x, .. }
            | ExprKind::PatternTest { expr: x, .. }
            | ExprKind::Convert { expr: x, .. }
            | ExprKind::Unbox { expr: x, .. }
            | ExprKind::Assign { target: x, .. }
            | ExprKind::CompoundAssign { target: x, .. }
            | ExprKind::IncDec {
                target: x,
                prefix: false,
                ..
            } => Some(x),
            _ => None,
        }
    }

    pub fn is_parenthesized(&self) -> bool {
        self.literal && self.is_retyped()
    }

    fn start_before_casts(&self) -> Option<TextSize> {
        let mut e = self;
        loop {
            let inner = match &e.kind {
                ExprKind::CheckCast(inner) if inner.start() <= e.start() => inner,
                _ => match e.leading() {
                    Some(inner) if inner.start() == e.start() => inner,
                    _ => return (!e.is_parenthesized()).then(|| e.start()),
                },
            };
            e = inner;
        }
    }

    pub fn follow_leading(&mut self) {
        if let Some(leading) = self.leading() {
            let start = leading.start();
            if start != self.start() && leading.start_before_casts() == Some(self.start()) {
                self.set_start(start);
            }
        }
    }

    pub fn is_noop_cast(&self) -> bool {
        matches!(self.kind, ExprKind::CheckCast(_)) && self.literal
    }

    pub fn forget_literal(&mut self) {
        self.literal = false;
        if let ExprKind::Conditional {
            then, otherwise, ..
        } = &mut self.kind
        {
            then.forget_literal();
            otherwise.forget_literal();
        }
    }

    pub fn string_literal(&self) -> Option<&Arc<[u16]>> {
        match (&self.kind, &self.constant) {
            (ExprKind::Const, Some(Const::String(s))) if self.literal => Some(s),
            _ => None,
        }
    }

    pub fn symbol_operand(&self) -> Option<&Expr> {
        let (ExprKind::Unary { operand, .. } | ExprKind::Not(operand)) = &self.kind else {
            return None;
        };
        let mut e = self.literal.then_some(&**operand)?;
        while let ExprKind::Convert { expr, .. }
        | ExprKind::Unbox { expr, .. }
        | ExprKind::CheckCast(expr) = &e.kind
        {
            e = expr;
        }
        Some(e)
    }
}

pub fn lowered_bool(e: &Expr) -> Option<bool> {
    if let Some(value) = &e.constant {
        return value.as_bool();
    }
    match &e.kind {
        ExprKind::CondAnd(lhs, rhs) => match lowered_bool(lhs) {
            Some(true) => lowered_bool(rhs),
            lhs => lhs,
        },
        ExprKind::CondOr(lhs, rhs) => match lowered_bool(lhs) {
            Some(false) => lowered_bool(rhs),
            lhs => lhs,
        },
        ExprKind::Not(operand) => lowered_bool(operand).map(|value| !value),
        ExprKind::Conditional {
            cond,
            then,
            otherwise,
            ..
        } => match lowered_bool(cond) {
            Some(true) => lowered_bool(then),
            Some(false) => lowered_bool(otherwise),
            None => None,
        },
        _ => None,
    }
}

pub fn ref_exp_value(equal: bool, lhs: &Expr, rhs: &Expr) -> Option<bool> {
    if matches!(lhs.ty, Type::Null) {
        return exp_value_is_null(equal, rhs);
    }
    if matches!(rhs.ty, Type::Null) {
        return exp_value_is_null(equal, lhs);
    }
    None
}

fn exp_value_is_null(equal: bool, t: &Expr) -> Option<bool> {
    if let ExprKind::Conditional {
        cond,
        then,
        otherwise,
        ..
    } = &t.kind
        && let Some(value) = cond.constant.as_ref().and_then(Const::as_bool)
    {
        let kept = if value { then } else { otherwise };
        if kept.ty == t.ty {
            return exp_value_is_null(equal, kept);
        }
    }
    if matches!(t.ty, Type::Null) {
        return Some(equal);
    }
    if matches!(t.kind, ExprKind::Const) && t.literal {
        return Some(!equal);
    }
    None
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub pos: TextSize,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Expr(Expr),
    Local {
        local: LocalId,
        init: Option<Expr>,
    },
    Block(Block),
    If {
        cond: Expr,
        then: Box<Stmt>,
        otherwise: Option<Box<Stmt>>,
    },
    While {
        target: TargetId,
        cond: Expr,
        body: Box<Stmt>,
    },
    DoWhile {
        target: TargetId,
        body: Box<Stmt>,
        cond: Expr,
    },
    For {
        target: TargetId,
        init: Vec<Stmt>,
        cond: Option<Expr>,
        update: Vec<Stmt>,
        body: Box<Stmt>,
    },
    ForEachArray {
        target: TargetId,
        var: LocalId,
        array: Expr,
        temps: [LocalId; 3],
        cast: bool,
        body: Box<Stmt>,
    },
    Labeled {
        target: TargetId,
        name: Option<Symbol>,
        body: Box<Stmt>,
    },
    Break(TargetId),
    Continue(TargetId),
    Yield {
        target: TargetId,
        value: Expr,
    },
    Return(Option<Expr>),
    Throw(Expr),
    Try(Box<TryStmt>),
    Switch(Box<SwitchStmt>),
    Synchronized {
        lock: Expr,
        temp: LocalId,
        body: Block,
    },
    Assert {
        cond: Expr,
        detail: Option<Box<Expr>>,
        error_ctor: MemberRef,
    },
    LocalClass {
        class: ClassId,
        refs: Vec<CaptureRef>,
        outer_this: bool,
    },
    PatternCatch {
        body: Block,
        scoped: bool,
    },
    Empty,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BootstrapArg {
    Class(ClassId),
    String(Symbol),
    Utf16(Arc<[u16]>),
    GetField(MemberRef),
    GetStatic(MemberRef),
    Int(i32),
    Long(i64),
    Float(u32),
    Double(u64),
    EnumDesc { class: Symbol, name: Symbol },
    PrimitiveClass(char),
    Boolean(bool),
}

#[derive(Clone, Debug)]
pub struct IndyCall {
    pub bootstrap: MemberRef,
    pub name: Symbol,
    pub descriptor: Symbol,
    pub args: Vec<Expr>,
    pub static_args: Vec<BootstrapArg>,
}

#[derive(Clone, Copy, Debug)]
pub struct CaptureRef {
    pub local: LocalId,
    pub pos: TextSize,
    pub write: bool,
    pub lambda: bool,
}

#[derive(Clone, Debug)]
pub struct Catch {
    pub param: LocalId,
    pub types: Vec<(Type, TextSize)>,
    pub annos: Vec<Vec<crate::annotate::PathAnno>>,
    pub body: Block,
    pub pos: TextSize,
}

#[derive(Clone, Debug)]
pub struct Resource {
    pub var: LocalId,
    pub init: Expr,
    pub declared: bool,
    pub pos: TextSize,
    pub close_name: Symbol,
    pub close_start: TextSize,
    pub close_end: TextSize,
    pub close: MemberRef,
    pub close_kind: InvokeKind,
    pub close_thrown: Box<[Type]>,
    pub close_error: Option<Box<merapi_diag::Diagnostic>>,
    pub non_null: bool,
    pub primary: LocalId,
    pub suppressed: LocalId,
}

#[derive(Clone, Debug)]
pub struct TryStmt {
    pub id: u32,
    pub resources: Vec<Resource>,
    pub body: Block,
    pub catches: Vec<Catch>,
    pub finalizer: Option<Block>,
    pub end: TextSize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SwitchKind {
    Int,
    String,
}

#[derive(Clone, Debug)]
pub struct Case {
    pub labels: Vec<(Const, TextSize)>,
    pub is_default: bool,
    pub rule: bool,
    pub stmts: Vec<Stmt>,
    pub pos: TextSize,
    pub end: TextSize,
    pub pats: Vec<(CaseLabel, TextSize)>,
    pub guard: Option<Expr>,
    pub completes: bool,
    pub label_uses: Vec<(LocalId, TextSize)>,
    pub label_exprs: Vec<Expr>,
    pub label_refs: Vec<Expr>,
}

#[derive(Clone, Debug)]
pub struct SwitchStmt {
    pub target: TargetId,
    pub selector: Expr,
    pub kind: SwitchKind,
    pub cases: Vec<Case>,
    pub temps: Option<[LocalId; 2]>,
    pub end: TextSize,
    pub pos: TextSize,
    pub info: SwitchInfo,
    pub missing: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SwitchInfo {
    pub pattern: bool,
    pub enum_selector: bool,
    pub unconditional: bool,
    pub exhaustive: bool,
    pub needs_exhaustive: bool,
    pub restart: bool,
    pub no_null_check: bool,
    pub endpos_lost: bool,
    pub reference_result: bool,
    pub paren: TextSize,
}

#[derive(Clone, Debug, Default)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub end: TextSize,
}

impl Block {
    pub const NO_END: TextSize = TextSize::new(u32::MAX);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MethodKind {
    Method,
    RecordMember {
        accessor: bool,
    },
    Constructor {
        calls_this: bool,
        generated: bool,
        implicit: bool,
    },
}

#[derive(Clone, Debug)]
pub struct MethodUnit {
    pub name: Symbol,
    pub descriptor: Symbol,
    pub flags: Flags,
    pub kind: MethodKind,
    pub ret: Type,
    pub params: Vec<LocalId>,
    pub locals: Vec<LocalVar>,
    pub body: Option<Block>,
    pub pos: TextSize,
    pub header_end: TextSize,
    pub body_pos: TextSize,
    pub throws: Vec<Type>,
    pub signature: Option<Symbol>,
    pub frame: u32,
    pub param_flags: Vec<u16>,
    pub param_names: Vec<Symbol>,
    pub param_annos: Vec<(u8, crate::annotate::PathAnno)>,
}

#[derive(Clone, Debug)]
pub struct FieldUnit {
    pub name: Symbol,
    pub descriptor: Symbol,
    pub flags: Flags,
    pub constant: Option<Const>,
    pub ty: Type,
    pub has_init: bool,
    pub pos: TextSize,
    pub signature: Option<Symbol>,
}

#[derive(Clone, Debug)]
pub enum Initializer {
    Field {
        is_static: bool,
        field: MemberRef,
        value: Expr,
        pos: TextSize,
        start: TextSize,
        locals: Vec<LocalVar>,
        frame: u32,
    },
    Block {
        is_static: bool,
        locals: Vec<LocalVar>,
        body: Block,
        pos: TextSize,
        frame: u32,
    },
}

impl Initializer {
    pub fn is_static(&self) -> bool {
        match self {
            Initializer::Field { is_static, .. } | Initializer::Block { is_static, .. } => {
                *is_static
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct LowerAccess {
    pub name: Symbol,
    pub descriptor: Symbol,
    pub code: u32,
    pub pos: TextSize,
}

#[derive(Clone, Debug)]
pub struct ClassUnit {
    pub class: ClassId,
    pub name: Symbol,
    pub flags: Flags,
    pub superclass: Option<ClassId>,
    pub interfaces: Vec<ClassId>,
    pub fields: Vec<FieldUnit>,
    pub methods: Vec<MethodUnit>,
    pub initializers: Vec<Initializer>,
    pub constant_inits: Vec<(TextSize, Expr)>,
    pub pruned_refs: bool,
    pub label_refs: Vec<Expr>,
    pub label_classes: Vec<ClassId>,
    pub lower_accesses: Vec<LowerAccess>,
    pub moved_updates: Vec<TextSize>,
    pub switches: Vec<TextSize>,
    pub init_order: Vec<InitEntry>,
    pub uses_assert: bool,
    pub assertions: Option<InterfaceAssertions>,
    pub preview: bool,
    pub decl_pos: TextSize,
    pub start_pos: TextSize,
    pub file: FileId,
    pub source_file: Symbol,
    pub signature: Option<Symbol>,
    pub nest: Nest,
    pub annotations: crate::annotate::ClassAnnotations,
    pub module: Option<Box<ModuleDirectives>>,
    pub final_assigns: Vec<(LocalId, TextSize, TextSize)>,
    pub init_return: Option<TextSize>,
}

#[derive(Clone, Debug)]
pub struct InterfaceAssertions {
    pub flag: MemberRef,
    pub probe: bool,
}

#[derive(Clone, Debug)]
pub struct ModuleDirectives {
    pub name: Symbol,
    pub flags: u16,
    pub version: Option<Symbol>,
    pub requires: Vec<(Symbol, u16, Option<Symbol>)>,
    pub exports: Vec<(Symbol, u16, Vec<Symbol>)>,
    pub opens: Vec<(Symbol, u16, Vec<Symbol>)>,
    pub uses: Vec<ClassId>,
    pub provides: Vec<(ClassId, Vec<ClassId>)>,
}

#[derive(Clone, Debug)]
pub struct AnonThrow {
    pub pos: TextSize,
    pub ty: Type,
    pub closed: Option<Symbol>,
}

#[derive(Clone, Debug, Default)]
pub struct Nest {
    pub outer: Option<ClassId>,
    pub instance_outer: Option<ClassId>,
    pub generic_outer: bool,
    pub has_outer_this: bool,
    pub has_enclosing_type: bool,
    pub outer_this: Option<MemberRef>,
    pub outer_this_used: bool,
    pub local: bool,
    pub local_name: Option<Symbol>,
    pub host: Option<ClassId>,
    pub members: Vec<ClassId>,
    pub nest_members: Vec<ClassId>,
    pub local_classes: Vec<ClassId>,
    pub enclosing_method: Option<(ClassId, Option<(Symbol, Symbol)>)>,
    pub captured: Vec<CapturedVar>,
    pub anon_ctor: bool,
    pub permitted: Vec<ClassId>,
    pub lambda_proxies: Vec<(usize, LocalId, Expr)>,
    pub anon_init_thrown: Vec<AnonThrow>,
    pub early_reads: Vec<(Option<TextSize>, MemberRef, Type)>,
}

#[derive(Clone, Debug)]
pub struct CapturedVar {
    pub frame: u32,
    pub local: LocalId,
    pub var: Symbol,
    pub name: Symbol,
    pub ty: Type,
    pub field: MemberRef,
}

#[derive(Clone, Copy, Debug)]
pub struct InitEntry {
    pub is_static: bool,
    pub pos: TextSize,
    pub block: Option<usize>,
}
