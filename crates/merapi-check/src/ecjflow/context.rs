use merapi_span::{TextRange, TextSize};

use super::info::{Flow, Ufi, Var};

pub const DEFER_NULL_DIAGNOSTIC: u32 = 0x1;
pub const PREEMPT_NULL_DIAGNOSTIC: u32 = 0x2;
pub const INSIDE_NEGATION: u32 = 0x4;
pub const HIDE_NULL_COMPARISON_WARNING: u32 = 0x1000;
pub const HIDE_NULL_COMPARISON_WARNING_MASK: u32 = 0xF000;

pub const CAN_ONLY_NULL_NON_NULL: u32 = 0x0000;
pub const CAN_ONLY_NULL: u32 = 0x0001;
pub const CAN_ONLY_NON_NULL: u32 = 0x0002;
pub const MAY_NULL: u32 = 0x0003;
pub const IN_UNBOXING: u32 = 0x0010;
pub const ASSIGN_TO_NONNULL: u32 = 0x0080;
pub const CHECK_MASK: u32 = 0x00FF;
pub const IN_COMPARISON_NULL: u32 = 0x0100;
pub const IN_COMPARISON_NON_NULL: u32 = 0x0200;
pub const IN_ASSIGNMENT: u32 = 0x0300;
pub const IN_INSTANCEOF: u32 = 0x0400;
pub const CONTEXT_MASK: u32 = !CHECK_MASK & !HIDE_NULL_COMPARISON_WARNING_MASK;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Root,
    Lambda,
    Loop,
    Switch,
    SwitchExpr,
    Label,
    Try,
    Finally,
    InsideFinally,
}

#[derive(Clone, Debug)]
pub struct Subject {
    pub var: Option<Var>,
    pub name: String,
    pub range: TextRange,
    pub unboxed: Option<String>,
    pub fixed_status: u32,
    pub specd: u8,
    pub free_var: Option<String>,
}

#[derive(Clone, Debug)]
pub struct NullRec {
    pub subject: Subject,
    pub check: u32,
    pub info: Option<Ufi>,
    pub mismatch: Option<Box<Mismatch>>,
}

#[derive(Clone, Debug)]
pub struct Mismatch {
    pub node: merapi_syntax::SyntaxNode,
    pub provided: super::nulls::NType,
    pub expected: super::nulls::NType,
    pub matching: Option<super::nulls::Matching>,
}

#[derive(Clone, Debug)]
pub struct Ctx {
    pub kind: Kind,
    pub parent: Option<usize>,
    pub tag: u32,
    pub label: Option<String>,
    pub loop_body: Option<usize>,
    pub inits_on_break: Ufi,
    pub inits_on_continue: Ufi,
    pub inits_on_return: Ufi,
    pub upstream: Ufi,
    pub nulls: Vec<NullRec>,
    pub inner_loops: Vec<(usize, Ufi)>,
    pub break_targets: Vec<usize>,
    pub conditional_level: i32,
    pub fin: Option<usize>,
    pub catch_keys: Vec<TextSize>,
    pub on_exc: Vec<Ufi>,
    pub finally_inits: Option<Ufi>,
    pub escaping: Vec<(usize, usize, Ufi)>,
    pub try_ctx: Option<usize>,
    pub resource_exits: Vec<(usize, super::leak::Loc, usize, Ufi)>,
    pub checked_fields: Vec<Option<CheckedField>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKey {
    This(Vec<String>),
    Qualified(TextSize, Vec<String>),
}

#[derive(Clone, Debug)]
pub struct CheckedField {
    pub key: Option<FieldKey>,
    pub ttl: i32,
    pub info: u32,
}

impl Ctx {
    pub fn new(kind: Kind, parent: Option<usize>, parent_tag: u32, upstream: &Flow) -> Ctx {
        let mut tag = 0;
        if parent.is_some() && parent_tag & (DEFER_NULL_DIAGNOSTIC | PREEMPT_NULL_DIAGNOSTIC) != 0 {
            tag |= DEFER_NULL_DIAGNOSTIC;
        }
        if kind == Kind::Loop {
            tag |= PREEMPT_NULL_DIAGNOSTIC;
        }
        Ctx {
            kind,
            parent,
            tag,
            label: None,
            loop_body: None,
            inits_on_break: Ufi::dead_end(),
            inits_on_continue: Ufi::dead_end(),
            inits_on_return: Ufi::dead_end(),
            upstream: upstream.unconditional_copy(),
            nulls: Vec::new(),
            inner_loops: Vec::new(),
            break_targets: Vec::new(),
            conditional_level: -1,
            fin: None,
            catch_keys: Vec::new(),
            on_exc: Vec::new(),
            finally_inits: None,
            escaping: Vec::new(),
            try_ctx: None,
            resource_exits: Vec::new(),
            checked_fields: Vec::new(),
        }
    }

    pub fn is_breakable(&self) -> bool {
        matches!(
            self.kind,
            Kind::Loop | Kind::Switch | Kind::SwitchExpr | Kind::Label
        )
    }

    pub fn is_continuable(&self) -> bool {
        self.kind == Kind::Loop && self.loop_body.is_some()
    }

    pub fn is_boundary(&self) -> bool {
        matches!(self.kind, Kind::Root | Kind::Lambda)
    }
}
