use std::num::NonZeroU32;

use crate::stack::{MAX_DEPTH, RED_ZONE, STACK_SEGMENT};
use merapi_diag::MessageKey;
use merapi_span::{TextRange, TextSize};

use crate::SyntaxError;
use crate::SyntaxKind::{self, *};
use crate::lexer::Lexed;
use crate::messages;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TokenSet([u64; 3]);

impl TokenSet {
    pub(crate) const fn new(kinds: &[SyntaxKind]) -> TokenSet {
        let mut res = [0u64; 3];
        let mut i = 0;
        while i < kinds.len() {
            let k = kinds[i] as usize;
            res[k / 64] |= 1u64 << (k % 64);
            i += 1;
        }
        TokenSet(res)
    }

    pub(crate) const fn contains(&self, kind: SyntaxKind) -> bool {
        let k = kind as usize;
        if k >= 192 {
            return false;
        }
        self.0[k / 64] & (1u64 << (k % 64)) != 0
    }
}

const MAX_NESTING: usize = 3 * MAX_DEPTH;

pub(crate) fn guarded<R>(p: &mut Parser<'_>, f: impl FnOnce(&mut Parser<'_>) -> R) -> R {
    p.nesting += 1;
    if p.nesting > MAX_NESTING {
        p.give_up();
    }
    let result = grown(|| f(p));
    p.nesting -= 1;
    result
}

pub(crate) fn grown<R>(f: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(RED_ZONE, STACK_SEGMENT, f)
}

#[derive(Clone, Copy)]
struct InputToken {
    raw: u32,
    kind: SyntaxKind,
    contextual: SyntaxKind,
}

const INPUT_TOKEN_POOL_MAX: usize = 2048;

thread_local! {
    static INPUT_TOKENS: std::cell::RefCell<Option<Vec<InputToken>>> =
        const { std::cell::RefCell::new(None) };
}

pub(crate) struct Input {
    tokens: Vec<InputToken>,
    end: u32,
}

impl Input {
    pub(crate) fn new(lexed: &Lexed<'_>) -> Input {
        let raw = lexed.raw_tokens();
        let n = raw.len();
        let capacity = n * 3 / 4 + 16;
        let mut tokens: Vec<InputToken> = if n <= INPUT_TOKEN_POOL_MAX {
            let mut tokens = INPUT_TOKENS
                .with(|slot| slot.borrow_mut().take())
                .unwrap_or_default();
            tokens.clear();
            if tokens.capacity() < n {
                tokens.reserve_exact(n);
            }
            tokens
        } else {
            Vec::with_capacity(capacity)
        };
        for (i, &(_, kind, contextual)) in raw.iter().enumerate() {
            if kind.is_trivia() {
                continue;
            }
            tokens.push(InputToken {
                raw: i as u32,
                kind,
                contextual,
            });
        }
        Input {
            tokens,
            end: n as u32,
        }
    }

    pub(crate) fn kind(&self, i: usize) -> SyntaxKind {
        self.tokens.get(i).map(|token| token.kind).unwrap_or(EOF)
    }

    pub(crate) fn contextual(&self, i: usize) -> SyntaxKind {
        self.tokens
            .get(i)
            .map(|token| token.contextual)
            .unwrap_or(EOF)
    }

    pub(crate) fn is_joint(&self, i: usize) -> bool {
        self.tokens.get(i).is_some_and(|token| {
            self.tokens
                .get(i + 1)
                .is_some_and(|next| next.raw == token.raw + 1)
        })
    }

    pub(crate) fn raw_index(&self, i: usize) -> usize {
        self.tokens.get(i).map_or(self.end, |token| token.raw) as usize
    }

    pub(crate) fn len(&self) -> usize {
        self.tokens.len()
    }

    pub(crate) fn token_index_for_raw(&self, raw: usize) -> usize {
        self.tokens
            .partition_point(|token| (token.raw as usize) < raw)
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        let mut tokens = std::mem::take(&mut self.tokens);
        tokens.clear();
        if tokens.capacity() <= INPUT_TOKEN_POOL_MAX {
            INPUT_TOKENS.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot.is_none() {
                    *slot = Some(tokens);
                }
            });
        }
    }
}

#[derive(Debug)]
pub(crate) enum Event {
    Start {
        kind: SyntaxKind,
        forward_parent: Option<NonZeroU32>,
    },
    Finish,
    Token {
        kind: SyntaxKind,
        n_raw: u8,
    },
    Tombstone,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EofMode {
    Missing,
    Terminator,
}

pub(crate) struct EofFrame {
    pub(crate) inserted: &'static str,
    pub(crate) name_a: &'static str,
    pub(crate) name_b: &'static str,
    pub(crate) brace: Option<TextRange>,
    pub(crate) is_type: bool,
    pub(crate) body: bool,
    pub(crate) decl_anchor: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct EcjStaticRecovery {
    pub(crate) open: TextRange,
    pub(crate) close: TextRange,
    pub(crate) body_error: bool,
    pub(crate) errors_start: usize,
    pub(crate) class_brace: Option<TextRange>,
}

pub(crate) struct Parser<'t> {
    input: &'t Input,
    lexed: &'t Lexed<'t>,
    pos: usize,
    pub(crate) events: Vec<Event>,
    pub(crate) errors: Vec<(u32, SyntaxError)>,
    last_error: Option<TextSize>,
    pub(crate) eof_reported: bool,
    pub(crate) eof_frames: Vec<EofFrame>,
    pub(crate) eof_inserted: bool,
    nesting: usize,
    class_nesting: u32,
    pub(crate) gave_up: bool,
    pub(crate) bare_stmt_depth: u32,
    pub(crate) local_type_depth: u32,
    pub(crate) no_rparen_depth: u32,
    pub(crate) block_depth: u32,
    pub(crate) anonymous_depth: u32,
    pub(crate) block_b_override: Option<&'static str>,
    pub(crate) resource_try_range: Option<TextRange>,
    pub(crate) for_rparen_recovered: bool,
    pub(crate) top_level_field: bool,
    pub(crate) seen_package_decl: bool,
    pub(crate) top_level_type_seen: bool,
    pub(crate) top_level_bare_seen: bool,
    pub(crate) module_info: bool,
    pub(crate) reject_module_decl: bool,
    pub(crate) no_yield_statements: bool,
    pub(crate) no_var_type: bool,
    pub(crate) var_type_allowed: bool,
    pub(crate) no_records: bool,
    pub(crate) string_templates: bool,
    pub(crate) no_value_classes: bool,
    pub(crate) value_restricted: bool,
    pub(crate) source_level: u32,
    pub(crate) ecj: bool,
    pub(crate) restricted_array_bracket: bool,
    pub(crate) javac: u32,
    pub(crate) erroneous_stmt: bool,
    pub(crate) trials: u32,
    pub(crate) trial_tokens: usize,
    pub(crate) term_done: bool,
    pub(crate) annotation_value_seen: bool,
    pub(crate) implicit_class: Option<TextSize>,
    pub(crate) package_seen: bool,
    logged: Vec<usize>,
    lexical_errors_seen: usize,
    pub(crate) modified_locals: bool,
    pub(crate) lambda_array_params: Vec<(&'static str, &'static str, TextRange)>,
    pub(crate) last_declarator_name: Option<TextRange>,
    pub(crate) semi_list_started: bool,
    pub(crate) last_modifier_flags: u32,
    pub(crate) type_annotation_starts: Vec<TextRange>,
    pub(crate) collect_type_annotations: u32,
    pub(crate) type_annotation_groups: Vec<TextRange>,
    pub(crate) collect_type_annotation_groups: u32,
    pub(crate) decl_is_sealed: bool,
    pub(crate) type_allowed_head: bool,
    pub(crate) ecj_cast_head: bool,
    pub(crate) ecj_dropped_field: bool,
    pub(crate) recovered_eq: bool,
    pub(crate) arg_completion: &'static str,
    pub(crate) arg_insert: &'static str,
    pub(crate) in_array_initializer: bool,
    pub(crate) in_method_body: bool,
    pub(crate) ecj_static_initializer_delete: bool,
    pub(crate) ecj_class_brace: Option<TextRange>,
    pub(crate) ecj_static_recovery: Option<EcjStaticRecovery>,
    pub(crate) ecj_instance_recovery: Option<TextRange>,
    pub(crate) ecj_instance_no_classbody: bool,
    pub(crate) ecj_class_depth: u32,
    pub(crate) ecj_pending_instance: bool,
    pub(crate) ecj_method_after_static: Option<Option<TextRange>>,
    pub(crate) ecj_last_member_anchor: Option<TextRange>,
    pub(crate) ecj_instance_block_deferred: bool,
    pub(crate) ecj_throws_done: bool,
    pub(crate) ecj_throws_enum_header: bool,
    pub(crate) ecj_second_static_eof: Option<TextRange>,
    pub(crate) ecj_initializer_depth: Option<u32>,
    ecj_brace_balance: Option<i64>,
    error_end: Option<usize>,
    last_completed: Option<(u32, usize)>,
}

impl Drop for Parser<'_> {
    fn drop(&mut self) {
        let mut eof_frames = std::mem::take(&mut self.eof_frames);
        let mut lambda_array_params = std::mem::take(&mut self.lambda_array_params);
        let mut type_annotation_starts = std::mem::take(&mut self.type_annotation_starts);
        if eof_frames.capacity() <= EOF_FRAMES_POOL_MAX
            && lambda_array_params.capacity() <= PARSER_VEC_POOL_MAX
            && type_annotation_starts.capacity() <= PARSER_VEC_POOL_MAX
        {
            eof_frames.clear();
            lambda_array_params.clear();
            type_annotation_starts.clear();
            PARSER_SCRATCH.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot.is_none() {
                    *slot = Some(ParserScratch {
                        eof_frames,
                        lambda_array_params,
                        type_annotation_starts,
                    });
                }
            });
        }
    }
}

fn logged_directly(key: MessageKey) -> bool {
    [
        messages::REPEATED_MODIFIER,
        messages::PATTERN_MOD_NOT_ALLOWED_HERE,
        messages::RECORD_PATTERNS_ANNOTATIONS_NOT_ALLOWED,
        messages::CLASS_NOT_ALLOWED,
        messages::SWITCH_CASE_UNEXPECTED_STATEMENT,
        messages::VARARGS_MUST_BE_LAST,
        messages::INVALID_METH_DECL_RET_TYPE_REQ,
        messages::RECORD_COMPONENT_AND_OLD_ARRAY_SYNTAX,
    ]
    .iter()
    .any(|k| k.code == key.code)
}

pub(crate) struct ParserSnapshot {
    pos: usize,
    events: usize,
    errors: usize,
    last_error: Option<TextSize>,
    eof_reported: bool,
    eof_frames: usize,
    eof_inserted: bool,
    bare_stmt_depth: u32,
    local_type_depth: u32,
    no_rparen_depth: u32,
    block_depth: u32,
    anonymous_depth: u32,
    block_b_override: Option<&'static str>,
    resource_try_range: Option<TextRange>,
    for_rparen_recovered: bool,
    top_level_field: bool,
    seen_package_decl: bool,
    top_level_type_seen: bool,
    top_level_bare_seen: bool,
    module_info: bool,
    reject_module_decl: bool,
    no_yield_statements: bool,
    string_templates: bool,
    no_value_classes: bool,
    value_restricted: bool,
    source_level: u32,
    ecj: bool,
    restricted_array_bracket: bool,
    lambda_array_params: usize,
    last_declarator_name: Option<TextRange>,
    last_modifier_flags: u32,
    type_annotation_starts: usize,
    collect_type_annotations: u32,
    type_annotation_groups: usize,
    collect_type_annotation_groups: u32,
    decl_is_sealed: bool,
    type_allowed_head: bool,
    recovered_eq: bool,
    in_method_body: bool,
    ecj_static_initializer_delete: bool,
    ecj_class_brace: Option<TextRange>,
    ecj_static_recovery: Option<EcjStaticRecovery>,
    ecj_instance_recovery: Option<TextRange>,
    ecj_instance_no_classbody: bool,
    ecj_class_depth: u32,
    ecj_pending_instance: bool,
    ecj_method_after_static: Option<Option<TextRange>>,
    ecj_last_member_anchor: Option<TextRange>,
    ecj_instance_block_deferred: bool,
    ecj_throws_done: bool,
    ecj_throws_enum_header: bool,
    ecj_second_static_eof: Option<TextRange>,
    ecj_initializer_depth: Option<u32>,
    error_end: Option<usize>,
    last_completed: Option<(u32, usize)>,
}

pub(crate) struct Marker {
    pos: u32,
    start: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct CompletedMarker {
    pos: u32,
    kind: SyntaxKind,
    start: u32,
    op: Option<u32>,
}

impl Marker {
    pub(crate) fn complete(self, p: &mut Parser<'_>, kind: SyntaxKind) -> CompletedMarker {
        self.complete_inner(p, kind, None)
    }

    pub(crate) fn complete_op(
        self,
        p: &mut Parser<'_>,
        kind: SyntaxKind,
        op: usize,
    ) -> CompletedMarker {
        self.complete_inner(p, kind, Some(op as u32))
    }

    fn complete_inner(
        self,
        p: &mut Parser<'_>,
        kind: SyntaxKind,
        op: Option<u32>,
    ) -> CompletedMarker {
        let idx = self.pos as usize;
        if let Event::Start { kind: slot, .. } = &mut p.events[idx] {
            *slot = kind;
        }
        p.events.push(Event::Finish);
        p.last_completed = Some((self.pos, p.events.len() - 1));
        CompletedMarker {
            pos: self.pos,
            kind,
            start: self.start,
            op,
        }
    }

    pub(crate) fn abandon(self, p: &mut Parser<'_>) {
        let idx = self.pos as usize;
        if idx == p.events.len() - 1 {
            p.events.pop();
        } else {
            p.events[idx] = Event::Tombstone;
        }
    }
}

impl CompletedMarker {
    pub(crate) fn precede(self, p: &mut Parser<'_>) -> Marker {
        let mut new_pos = p.start();
        new_pos.start = self.start;
        let idx = self.pos as usize;
        if let Event::Start { forward_parent, .. } = &mut p.events[idx] {
            *forward_parent = NonZeroU32::new(new_pos.pos - self.pos);
        }
        new_pos
    }

    pub(crate) fn kind(&self) -> SyntaxKind {
        self.kind
    }

    pub(crate) fn change_kind(&mut self, p: &mut Parser<'_>, kind: SyntaxKind) {
        let idx = self.pos as usize;
        if let Event::Start { kind: slot, .. } = &mut p.events[idx] {
            *slot = kind;
        }
        self.kind = kind;
    }
}

const EVENTS_POOL_MAX: usize = 6144;
const FORWARD_PARENTS_POOL_MAX: usize = 64;

thread_local! {
    static EVENT_POOL: std::cell::RefCell<Option<Vec<Event>>> =
        const { std::cell::RefCell::new(None) };
    static FORWARD_PARENTS_POOL: std::cell::RefCell<Option<Vec<SyntaxKind>>> =
        const { std::cell::RefCell::new(None) };
}

const EOF_FRAMES_POOL_MAX: usize = 128;
const PARSER_VEC_POOL_MAX: usize = 256;

struct ParserScratch {
    eof_frames: Vec<EofFrame>,
    lambda_array_params: Vec<(&'static str, &'static str, TextRange)>,
    type_annotation_starts: Vec<TextRange>,
}

impl ParserScratch {
    fn new() -> ParserScratch {
        ParserScratch {
            eof_frames: Vec::new(),
            lambda_array_params: Vec::new(),
            type_annotation_starts: Vec::new(),
        }
    }
}

thread_local! {
    static PARSER_SCRATCH: std::cell::RefCell<Option<ParserScratch>> =
        const { std::cell::RefCell::new(None) };
}

impl<'t> Parser<'t> {
    pub(crate) fn new(input: &'t Input, lexed: &'t Lexed<'t>) -> Parser<'t> {
        let capacity = input.len() * 3 + 16;
        let events = if capacity <= EVENTS_POOL_MAX {
            let mut events = EVENT_POOL
                .with(|slot| slot.borrow_mut().take())
                .unwrap_or_default();
            events.clear();
            if events.capacity() < capacity {
                events.reserve_exact(capacity);
            }
            events
        } else {
            Vec::with_capacity(capacity)
        };
        let ParserScratch {
            mut eof_frames,
            mut lambda_array_params,
            mut type_annotation_starts,
        } = PARSER_SCRATCH
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(ParserScratch::new);
        eof_frames.clear();
        lambda_array_params.clear();
        type_annotation_starts.clear();
        Parser {
            input,
            lexed,
            pos: 0,
            events,
            errors: Vec::new(),
            last_error: None,
            eof_reported: false,
            eof_frames,
            eof_inserted: false,
            nesting: 0,
            class_nesting: 0,
            gave_up: false,
            bare_stmt_depth: 0,
            local_type_depth: 0,
            no_rparen_depth: 0,
            block_depth: 0,
            anonymous_depth: 0,
            block_b_override: None,
            resource_try_range: None,
            for_rparen_recovered: false,
            top_level_field: false,
            seen_package_decl: false,
            top_level_type_seen: false,
            top_level_bare_seen: false,
            module_info: false,
            reject_module_decl: false,
            no_yield_statements: false,
            no_var_type: false,
            var_type_allowed: false,
            no_records: false,
            string_templates: false,
            no_value_classes: false,
            value_restricted: false,
            source_level: 0,
            ecj: false,
            restricted_array_bracket: false,
            javac: 0,
            erroneous_stmt: false,
            trials: 0,
            trial_tokens: 0,
            term_done: false,
            annotation_value_seen: false,
            implicit_class: None,
            package_seen: false,
            logged: Vec::new(),
            lexical_errors_seen: 0,
            modified_locals: false,
            lambda_array_params,
            last_declarator_name: None,
            semi_list_started: false,
            last_modifier_flags: 0,
            type_annotation_starts,
            collect_type_annotations: 0,
            type_annotation_groups: Vec::new(),
            collect_type_annotation_groups: 0,
            decl_is_sealed: false,
            type_allowed_head: false,
            ecj_cast_head: false,
            ecj_dropped_field: false,
            recovered_eq: false,
            arg_completion: "Expression",
            arg_insert: ")",
            in_array_initializer: false,
            in_method_body: false,
            ecj_static_initializer_delete: false,
            ecj_class_brace: None,
            ecj_static_recovery: None,
            ecj_instance_recovery: None,
            ecj_instance_no_classbody: false,
            ecj_class_depth: 0,
            ecj_pending_instance: false,
            ecj_method_after_static: None,
            ecj_last_member_anchor: None,
            ecj_instance_block_deferred: false,
            ecj_throws_done: false,
            ecj_throws_enum_header: false,
            ecj_second_static_eof: None,
            ecj_initializer_depth: None,
            ecj_brace_balance: None,
            error_end: None,
            last_completed: None,
        }
    }

    fn give_up(&mut self) {
        self.gave_up = true;
        self.pos = self.input.len();
    }

    pub(crate) fn in_class(&mut self, f: impl FnOnce(&mut Self)) {
        self.class_nesting += 1;
        if self.class_nesting > crate::stack::MAX_CLASS_DEPTH {
            self.give_up();
        }
        f(self);
        self.class_nesting -= 1;
    }

    pub(crate) fn nth(&self, n: usize) -> SyntaxKind {
        self.input.kind(self.pos + n)
    }

    pub(crate) fn kind_at(&self, index: usize) -> SyntaxKind {
        self.input.kind(index)
    }

    pub(crate) fn current(&self) -> SyntaxKind {
        self.input.kind(self.pos)
    }

    pub(crate) fn at(&self, kind: SyntaxKind) -> bool {
        self.current() == kind
    }

    pub(crate) fn nth_at(&self, n: usize, kind: SyntaxKind) -> bool {
        self.nth(n) == kind
    }

    pub(crate) fn nth_ckw(&self, n: usize) -> SyntaxKind {
        if self.nth(n) == IDENT {
            match self.input.contextual(self.pos + n) {
                VALUE_KW if self.no_value_classes => EOF,
                kw => kw,
            }
        } else {
            EOF
        }
    }

    pub(crate) fn at_ckw(&self, kw: SyntaxKind) -> bool {
        self.nth_ckw(0) == kw
    }

    pub(crate) fn nth_at_ckw(&self, n: usize, kw: SyntaxKind) -> bool {
        self.nth_ckw(n) == kw
    }

    pub(crate) fn is_joint(&self, n: usize) -> bool {
        self.input.is_joint(self.pos + n)
    }

    pub(crate) fn nth_text(&self, n: usize) -> &'t str {
        let raw = self.input.raw_index(self.pos + n);
        if raw >= self.lexed.len() {
            ""
        } else {
            self.lexed.text(raw)
        }
    }

    pub(crate) fn position(&self) -> usize {
        self.pos
    }

    pub(crate) fn start(&mut self) -> Marker {
        let pos = self.events.len() as u32;
        self.events.push(Event::Start {
            kind: ERROR,
            forward_parent: None,
        });
        Marker {
            pos,
            start: self.pos as u32,
        }
    }

    pub(crate) fn node_pos(&self, cm: &CompletedMarker) -> TextSize {
        self.token_range(cm.op.unwrap_or(cm.start) as usize).start()
    }

    pub(crate) fn method_call_pos(&self, cm: &CompletedMarker) -> Option<TextSize> {
        if cm.kind != METHOD_CALL {
            return None;
        }
        let mut depth = 0i32;
        let mut i = self.pos;
        while i > 0 {
            i -= 1;
            match self.input.kind(i) {
                R_PAREN => depth += 1,
                L_PAREN => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(self.token_range(i).start());
                    }
                }
                _ => {}
            }
        }
        None
    }

    pub(crate) fn annotated_before(&self, cm: &CompletedMarker, end: usize) -> bool {
        (cm.start as usize..end).any(|i| self.input.kind(i) == AT)
    }

    pub(crate) fn node_range(&self, cm: &CompletedMarker) -> TextRange {
        let start = self.node_pos(cm);
        TextRange::new(start, self.prev_end().max(start))
    }

    pub(crate) fn bump_any(&mut self) {
        let kind = self.current();
        if kind == EOF {
            return;
        }
        self.do_bump(kind, 1);
    }

    pub(crate) fn bump(&mut self, kind: SyntaxKind) {
        debug_assert!(
            self.at(kind) || self.gave_up,
            "expected {:?}, found {:?}",
            kind,
            self.current()
        );
        self.bump_any();
    }

    pub(crate) fn bump_remap(&mut self, kind: SyntaxKind) {
        if self.current() == EOF {
            return;
        }
        self.do_bump(kind, 1);
    }

    pub(crate) fn bump_composite(&mut self, kind: SyntaxKind, n: u8) {
        self.do_bump(kind, n);
    }

    fn do_bump(&mut self, kind: SyntaxKind, n: u8) {
        self.pos += n as usize;
        self.events.push(Event::Token { kind, n_raw: n });
    }

    pub(crate) fn eat(&mut self, kind: SyntaxKind) -> bool {
        if self.at(kind) {
            self.bump_any();
            true
        } else {
            false
        }
    }

    pub(crate) fn gt_composite(&self) -> Option<(SyntaxKind, u8)> {
        if !self.at(GT) {
            return None;
        }
        if self.is_joint(0) && self.nth_at(1, GT) {
            if self.is_joint(1) && self.nth_at(2, GT) {
                if self.is_joint(2) && self.nth_at(3, EQ) {
                    return Some((USHREQ, 4));
                }
                return Some((USHR, 3));
            }
            if self.is_joint(1) && self.nth_at(2, EQ) {
                return Some((SHREQ, 3));
            }
            return Some((SHR, 2));
        }
        if self.is_joint(0) && self.nth_at(1, EQ) {
            return Some((GTEQ, 2));
        }
        Some((GT, 1))
    }

    pub(crate) fn at_non_sealed(&self, n: usize) -> bool {
        self.nth_at_ckw(n, NON_KW)
            && self.nth_at(n + 1, MINUS)
            && self.nth_at_ckw(n + 2, SEALED_KW)
            && self.is_joint(n)
            && self.is_joint(n + 1)
    }

    fn token_range(&self, i: usize) -> TextRange {
        let raw = self.input.raw_index(i);
        if raw >= self.lexed.len() {
            TextRange::empty(TextSize::from(self.lexed.eof))
        } else {
            self.lexed.range(raw)
        }
    }

    pub(crate) fn opens_body(&self) -> bool {
        self.block_depth == 1
            && self.anonymous_depth == 0
            && self.pos > 1
            && self.prev_kind() == L_BRACE
            && self.input.kind(self.pos - 2) != ARROW
    }

    pub(crate) fn prev_kind(&self) -> SyntaxKind {
        if self.pos == 0 {
            EOF
        } else {
            self.input.kind(self.pos - 1)
        }
    }

    pub(crate) fn current_range(&self) -> TextRange {
        self.token_range(self.pos)
    }

    pub(crate) fn nth_range(&self, n: usize) -> TextRange {
        self.token_range(self.pos + n)
    }

    pub(crate) fn prev_range(&self) -> TextRange {
        if self.pos == 0 {
            TextRange::empty(TextSize::from(0))
        } else {
            self.token_range(self.pos - 1)
        }
    }

    pub(crate) fn second_prev_range(&self) -> TextRange {
        if self.pos < 2 {
            self.prev_range()
        } else {
            self.token_range(self.pos - 2)
        }
    }

    pub(crate) fn nth_prev_range(&self, n: usize) -> TextRange {
        if self.pos < n {
            self.prev_range()
        } else {
            self.token_range(self.pos - n)
        }
    }

    pub(crate) fn nth_prev(&self, n: usize) -> SyntaxKind {
        if self.pos < n {
            EOF
        } else {
            self.input.kind(self.pos - n)
        }
    }

    pub(crate) fn prev_text(&self) -> String {
        if self.pos == 0 {
            return String::new();
        }
        let raw = self.input.raw_index(self.pos - 1);
        if raw >= self.lexed.len() {
            String::new()
        } else {
            self.lexed.text(raw).to_string()
        }
    }

    pub(crate) fn prev_end(&self) -> TextSize {
        if self.pos == 0 {
            return TextSize::from(0);
        }
        self.token_range(self.pos - 1).end()
    }

    pub(crate) fn found_description(&self) -> String {
        match self.current() {
            EOF => "end of file".to_string(),
            _ => format!("`{}`", self.nth_text(0)),
        }
    }

    pub(crate) fn found_text(&self) -> String {
        match self.current() {
            EOF => "EOF".to_string(),
            _ => self.nth_text(0).to_string(),
        }
    }

    pub(crate) fn reopen(&mut self, cm: CompletedMarker) -> Marker {
        let last = self.events.len().wrapping_sub(1);
        if self.last_completed == Some((cm.pos, last))
            && matches!(self.events.last(), Some(Event::Finish))
        {
            self.events.pop();
            self.last_completed = None;
            return Marker {
                pos: cm.pos,
                start: cm.start,
            };
        }
        cm.precede(self)
    }

    pub(crate) fn at_or_before_error_end(&self) -> bool {
        self.error_end.is_some_and(|e| self.pos <= e)
    }

    pub(crate) fn current_has_lex_error(&self) -> bool {
        let range = self.current_range();
        let errors = self.lexed.errors();
        let idx = errors.partition_point(|e| e.range.start() < range.start());
        idx < errors.len() && errors[idx].range.start() < range.end()
    }

    pub(crate) fn ecj_braces_balanced(&mut self) -> bool {
        if let Some(balance) = self.ecj_brace_balance {
            return balance == 0;
        }
        let mut balance = 0i64;
        for i in 0..self.input.len() {
            match self.input.kind(i) {
                L_BRACE => balance += 1,
                R_BRACE => balance -= 1,
                _ => {}
            }
        }
        self.ecj_brace_balance = Some(balance);
        balance == 0
    }

    pub(crate) fn suspect_ecj(&mut self, suspicious: bool) {
        if self.ecj && suspicious {
            let range = self.current_range();
            self.push_error_force_args(range, messages::ECJ_GRAMMAR_CHECK, Vec::new());
        }
    }

    pub(crate) fn push_error_force(&mut self, range: TextRange, key: MessageKey) {
        self.push_error_force_args(range, key, Vec::new());
    }

    pub(crate) fn push_error_force_args(
        &mut self,
        range: TextRange,
        key: MessageKey,
        args: Vec<String>,
    ) {
        if !self.ecj {
            self.logged.push(self.errors.len());
        }
        self.errors
            .push((self.pos as u32, SyntaxError { range, key, args }));
    }

    pub(crate) fn drop_missing_initializer_errors(&mut self, start: usize) {
        let mut i = start;
        while i < self.errors.len() {
            let e = &self.errors[i].1;
            let drop = e.key == messages::EXPECTED_AFTER_THIS_TOKEN
                && matches!(
                    e.args.get(1).map(String::as_str),
                    Some("VariableInitializer" | "Expression")
                );
            if drop {
                self.errors.remove(i);
            } else {
                i += 1;
            }
        }
    }

    pub(crate) fn note_error(&mut self, range: TextRange) {
        self.error_end = Some(self.error_end.map_or(self.pos, |e| e.max(self.pos)));
        self.last_error = Some(range.start());
    }

    pub(crate) fn extend_error_end(&mut self) {
        self.error_end = Some(self.error_end.map_or(self.pos, |e| e.max(self.pos)));
    }

    pub(crate) fn errs_since(&self, javac: u32) -> bool {
        !self.ecj && (self.javac == 0 || self.javac >= javac)
    }

    pub(crate) fn expect_dot(&mut self) -> bool {
        if !self.at(DOT) {
            self.error_expected(&[DOT]);
        }
        self.at(DOT)
    }

    pub(crate) fn source_below(&self, level: u32) -> bool {
        self.source_level != 0 && self.source_level < level
    }

    pub(crate) fn has_implicit_classes(&self) -> bool {
        self.ecj || self.errs_since(25) || self.javac == 21 && !self.source_below(21)
    }

    pub(crate) fn error_ends_here(&self) -> bool {
        self.error_end == Some(self.pos)
    }

    pub(crate) fn last_error_at_current(&self) -> bool {
        self.last_error == Some(self.current_range().start())
    }

    pub(crate) fn push_eof_frame(&mut self, frame: EofFrame) {
        self.eof_frames.push(frame);
    }

    pub(crate) fn pop_eof_frame(&mut self) {
        self.eof_frames.pop();
    }

    pub(crate) fn update_top_eof_brace(&mut self, range: TextRange) {
        if let Some(frame) = self.eof_frames.last_mut()
            && frame.is_type
        {
            frame.brace = Some(range);
        }
    }

    pub(crate) fn eof_done(&self) -> bool {
        self.eof_inserted || self.eof_reported
    }

    pub(crate) fn ecj_eof_insertions(
        &mut self,
        anchor: TextRange,
        initial: Vec<(TextRange, MessageKey, Vec<String>)>,
        mode: EofMode,
        field_direct: bool,
    ) -> bool {
        if !self.ecj || self.eof_done() {
            return false;
        }
        let mut items = initial;
        let mut prev_type_brace: Option<TextRange> = None;
        let mut direct_region = field_direct;
        for frame in self.eof_frames.iter().rev() {
            let completed = match mode {
                EofMode::Missing => frame.name_a,
                EofMode::Terminator => frame.name_b,
            };
            let range = if (frame.is_type && direct_region) || !frame.is_type || frame.decl_anchor {
                anchor
            } else if let Some(prev) = prev_type_brace {
                prev
            } else {
                frame.brace.unwrap_or(anchor)
            };
            if frame.is_type && !direct_region && !frame.decl_anchor && prev_type_brace.is_none() {
                prev_type_brace = frame.brace;
            }
            if frame.body && !frame.is_type {
                direct_region = false;
            }
            items.push((
                range,
                messages::INSERT_TO_COMPLETE,
                vec![frame.inserted.to_string(), completed.to_string()],
            ));
        }
        items.sort_by_key(|item| item.0.start());
        self.eof_inserted = true;
        self.eof_reported = true;
        for (range, key, args) in items {
            self.push_error_force_args(range, key, args);
        }
        self.note_error(anchor);
        true
    }

    pub(crate) fn resource_assign_extra(&self) -> Option<(TextRange, MessageKey, Vec<String>)> {
        let try_range = self.resource_try_range?;
        let mut start = None;
        let mut i = 0;
        while i < self.pos {
            if self.input.kind(i) == TRY_KW && self.token_range(i).start() == try_range.start() {
                start = Some(i + 2);
                break;
            }
            i += 1;
        }
        let mut seg = start?;
        let mut depth: i32 = 0;
        let mut j = seg;
        loop {
            if j >= self.pos {
                return Self::assign_segment(self, seg, j);
            }
            match self.input.kind(j) {
                L_PAREN | L_BRACK | L_BRACE => depth += 1,
                R_PAREN | R_BRACK | R_BRACE => {
                    if depth == 0 {
                        return Self::assign_segment(self, seg, j);
                    }
                    depth -= 1;
                }
                SEMICOLON if depth == 0 => {
                    if let Some(item) = Self::assign_segment(self, seg, j) {
                        return Some(item);
                    }
                    seg = j + 1;
                }
                _ => {}
            }
            j += 1;
        }
    }

    fn assign_segment(
        &self,
        seg: usize,
        end: usize,
    ) -> Option<(TextRange, MessageKey, Vec<String>)> {
        if seg + 1 >= end
            || !matches!(
                self.input.kind(seg),
                IDENT | UNDERSCORE | ASSERT_KW | ENUM_KW
            )
            || self.input.kind(seg + 1) != EQ
        {
            return None;
        }
        let raw = self.input.raw_index(seg);
        let text = if raw >= self.lexed.len() {
            String::new()
        } else {
            self.lexed.text(raw).to_string()
        };
        Some((
            self.token_range(seg),
            messages::EXPECTED_AFTER_THIS_TOKEN,
            vec![text, "VariableDeclaratorId".to_string()],
        ))
    }

    pub(crate) fn ecj_eof_resource_present(&mut self, anchor: TextRange, last: TextRange) -> bool {
        if !self.ecj || self.eof_done() {
            return false;
        }
        let try_range = self.resource_try_range.unwrap_or(anchor);
        let mut initial = vec![(
            TextRange::new(try_range.start(), anchor.end()),
            messages::DELETE_TOKENS,
            Vec::new(),
        )];
        if let Some(item) = self.resource_assign_extra() {
            initial.push(item);
        }
        initial.push((
            last,
            messages::INSERT_TO_COMPLETE,
            vec![")".to_string(), "ResourceSpecification".to_string()],
        ));
        self.ecj_eof_insertions(anchor, initial, EofMode::Missing, false)
    }

    pub(crate) fn snapshot(&self) -> ParserSnapshot {
        ParserSnapshot {
            pos: self.pos,
            events: self.events.len(),
            errors: self.errors.len(),
            last_error: self.last_error,
            eof_reported: self.eof_reported,
            eof_frames: self.eof_frames.len(),
            eof_inserted: self.eof_inserted,
            bare_stmt_depth: self.bare_stmt_depth,
            local_type_depth: self.local_type_depth,
            no_rparen_depth: self.no_rparen_depth,
            block_depth: self.block_depth,
            anonymous_depth: self.anonymous_depth,
            block_b_override: self.block_b_override,
            resource_try_range: self.resource_try_range,
            for_rparen_recovered: self.for_rparen_recovered,
            top_level_field: self.top_level_field,
            seen_package_decl: self.seen_package_decl,
            top_level_type_seen: self.top_level_type_seen,
            top_level_bare_seen: self.top_level_bare_seen,
            module_info: self.module_info,
            reject_module_decl: self.reject_module_decl,
            no_yield_statements: self.no_yield_statements,
            string_templates: self.string_templates,
            no_value_classes: self.no_value_classes,
            value_restricted: self.value_restricted,
            source_level: self.source_level,
            ecj: self.ecj,
            restricted_array_bracket: self.restricted_array_bracket,
            lambda_array_params: self.lambda_array_params.len(),
            last_declarator_name: self.last_declarator_name,
            last_modifier_flags: self.last_modifier_flags,
            type_annotation_starts: self.type_annotation_starts.len(),
            collect_type_annotations: self.collect_type_annotations,
            type_annotation_groups: self.type_annotation_groups.len(),
            collect_type_annotation_groups: self.collect_type_annotation_groups,
            decl_is_sealed: self.decl_is_sealed,
            type_allowed_head: self.type_allowed_head,
            recovered_eq: self.recovered_eq,
            in_method_body: self.in_method_body,
            ecj_static_initializer_delete: self.ecj_static_initializer_delete,
            ecj_class_brace: self.ecj_class_brace,
            ecj_static_recovery: self.ecj_static_recovery,
            ecj_instance_recovery: self.ecj_instance_recovery,
            ecj_instance_no_classbody: self.ecj_instance_no_classbody,
            ecj_class_depth: self.ecj_class_depth,
            ecj_pending_instance: self.ecj_pending_instance,
            ecj_method_after_static: self.ecj_method_after_static,
            ecj_last_member_anchor: self.ecj_last_member_anchor,
            ecj_instance_block_deferred: self.ecj_instance_block_deferred,
            ecj_throws_done: self.ecj_throws_done,
            ecj_throws_enum_header: self.ecj_throws_enum_header,
            ecj_second_static_eof: self.ecj_second_static_eof,
            ecj_initializer_depth: self.ecj_initializer_depth,
            error_end: self.error_end,
            last_completed: self.last_completed,
        }
    }

    pub(crate) fn restore(&mut self, s: ParserSnapshot) {
        if !self.gave_up {
            self.pos = s.pos;
        }
        self.events.truncate(s.events);
        self.errors.truncate(s.errors);
        self.last_error = s.last_error;
        self.eof_reported = s.eof_reported;
        self.eof_frames.truncate(s.eof_frames);
        self.eof_inserted = s.eof_inserted;
        self.bare_stmt_depth = s.bare_stmt_depth;
        self.local_type_depth = s.local_type_depth;
        self.no_rparen_depth = s.no_rparen_depth;
        self.block_depth = s.block_depth;
        self.anonymous_depth = s.anonymous_depth;
        self.block_b_override = s.block_b_override;
        self.resource_try_range = s.resource_try_range;
        self.for_rparen_recovered = s.for_rparen_recovered;
        self.top_level_field = s.top_level_field;
        self.seen_package_decl = s.seen_package_decl;
        self.top_level_type_seen = s.top_level_type_seen;
        self.top_level_bare_seen = s.top_level_bare_seen;
        self.module_info = s.module_info;
        self.reject_module_decl = s.reject_module_decl;
        self.no_yield_statements = s.no_yield_statements;
        self.string_templates = s.string_templates;
        self.no_value_classes = s.no_value_classes;
        self.value_restricted = s.value_restricted;
        self.source_level = s.source_level;
        self.ecj = s.ecj;
        self.restricted_array_bracket = s.restricted_array_bracket;
        self.lambda_array_params.truncate(s.lambda_array_params);
        self.last_declarator_name = s.last_declarator_name;
        self.last_modifier_flags = s.last_modifier_flags;
        self.type_annotation_starts
            .truncate(s.type_annotation_starts);
        self.collect_type_annotations = s.collect_type_annotations;
        self.type_annotation_groups
            .truncate(s.type_annotation_groups);
        self.collect_type_annotation_groups = s.collect_type_annotation_groups;
        self.decl_is_sealed = s.decl_is_sealed;
        self.type_allowed_head = s.type_allowed_head;
        self.recovered_eq = s.recovered_eq;
        self.in_method_body = s.in_method_body;
        self.ecj_static_initializer_delete = s.ecj_static_initializer_delete;
        self.ecj_class_brace = s.ecj_class_brace;
        self.ecj_static_recovery = s.ecj_static_recovery;
        self.ecj_instance_recovery = s.ecj_instance_recovery;
        self.ecj_instance_no_classbody = s.ecj_instance_no_classbody;
        self.ecj_class_depth = s.ecj_class_depth;
        self.ecj_pending_instance = s.ecj_pending_instance;
        self.ecj_method_after_static = s.ecj_method_after_static;
        self.ecj_last_member_anchor = s.ecj_last_member_anchor;
        self.ecj_instance_block_deferred = s.ecj_instance_block_deferred;
        self.ecj_throws_done = s.ecj_throws_done;
        self.ecj_throws_enum_header = s.ecj_throws_enum_header;
        self.ecj_second_static_eof = s.ecj_second_static_eof;
        self.ecj_initializer_depth = s.ecj_initializer_depth;
        self.error_end = s.error_end;
        self.last_completed = s.last_completed;
    }

    #[cold]
    pub(crate) fn trial(&mut self, parse: impl FnOnce(&mut Self) -> bool) -> bool {
        let before = self.snapshot();
        self.trials += 1;
        let outcome = parse(self);
        self.trials -= 1;
        self.trial_tokens += self.pos - before.pos;
        let logged = self.errors.split_off(before.errors);
        self.restore(before);
        self.logged.retain(|i| *i < self.errors.len());
        for (_, error) in logged {
            self.logged.push(self.errors.len());
            self.errors.push((self.pos as u32, error));
        }
        outcome
    }

    pub(crate) fn lexical_errors_ahead(&self) -> bool {
        !self.ecj && self.lexical_errors_seen < self.lexed.errors().len()
    }

    #[cold]
    pub(crate) fn trial_end(&mut self, parse: impl FnOnce(&mut Self)) -> usize {
        let before = self.snapshot();
        let logged = self.logged.len();
        self.trials += 1;
        parse(self);
        self.trials -= 1;
        let end = self.pos;
        self.restore(before);
        self.logged.truncate(logged);
        end
    }

    #[cold]
    pub(crate) fn read_lexical_errors(&mut self, end: usize) {
        let limit = self.token_range(end).end();
        let lexical = self.lexed.errors();
        while let Some(e) = lexical.get(self.lexical_errors_seen)
            && e.range.start() < limit
        {
            if e.key != messages::ILLEGAL_UNICODE_ESC && e.key != messages::ILLEGAL_NONASCII_DIGIT {
                self.last_error = Some(e.range.start());
            }
            self.lexical_errors_seen += 1;
        }
    }

    #[cold]
    pub(crate) fn closes_one_too_many(&self) -> bool {
        let mut balance = 0i64;
        for i in self.pos..self.input.len() {
            match self.input.kind(i) {
                L_BRACE => balance += 1,
                R_BRACE => balance -= 1,
                _ => {}
            }
        }
        balance == -2
    }

    pub(crate) fn ecj_eof_closing_scopes(&mut self, anchor: TextRange) -> bool {
        if !self.ecj || self.eof_done() {
            return false;
        }
        let names: Vec<&'static str> = self
            .eof_frames
            .iter()
            .rev()
            .filter(|frame| frame.is_type)
            .map(|frame| frame.name_a)
            .collect();
        if names.is_empty() {
            return false;
        }
        for name in names {
            self.insert_to_complete(anchor, "}", name);
        }
        self.eof_inserted = true;
        self.eof_reported = true;
        self.note_error(anchor);
        true
    }

    pub(crate) fn only_insert_to_complete_since(&self, start: usize) -> bool {
        self.errors[start..].iter().all(|(_, e)| {
            matches!(
                e.key,
                messages::INSERT_TO_COMPLETE | messages::INSERT_CLOSING_SCOPE
            )
        })
    }

    pub(crate) fn insert_to_complete(&mut self, range: TextRange, token: &str, name: &str) {
        self.push_error_force_args(
            range,
            messages::INSERT_CLOSING_SCOPE,
            vec![token.to_string(), name.to_string()],
        );
    }

    fn lexer_error_since(&self, start: TextSize) -> bool {
        let end = self.current_range().end();
        let errors = self.lexed.errors();
        let idx = errors.partition_point(|e| e.range.start() < start);
        errors[idx..]
            .iter()
            .take_while(|e| e.range.start() <= end)
            .any(|e| {
                e.key != messages::ILLEGAL_UNICODE_ESC && e.key != messages::ILLEGAL_NONASCII_DIGIT
            })
    }

    pub(crate) fn push_error(&mut self, range: TextRange, key: MessageKey, args: Vec<String>) {
        self.push_error_inner(range, key, args, true);
    }

    pub(crate) fn push_error_no_eof(&mut self, range: TextRange, key: MessageKey) {
        self.push_error_inner(range, key, Vec::new(), false);
    }

    fn push_error_inner(
        &mut self,
        range: TextRange,
        key: MessageKey,
        args: Vec<String>,
        eof_error: bool,
    ) {
        if !self.ecj {
            self.report_syntax_error(range, key, args, eof_error);
            return;
        }
        self.extend_error_end();
        if self.current() == ERROR_TOKEN || self.lexer_error_since(range.start()) {
            return;
        }
        if let Some(last) = self.last_error
            && range.start() <= last
        {
            return;
        }
        if self.current() == EOF && eof_error {
            if self.eof_reported {
                return;
            }
            self.eof_reported = true;
            self.last_error = Some(range.start());
            self.errors.push((
                self.pos as u32,
                SyntaxError {
                    range,
                    key: messages::PREMATURE_EOF,
                    args: Vec::new(),
                },
            ));
            return;
        }
        self.last_error = Some(range.start());
        self.errors
            .push((self.pos as u32, SyntaxError { range, key, args }));
    }

    #[cold]
    fn report_syntax_error(
        &mut self,
        range: TextRange,
        key: MessageKey,
        args: Vec<String>,
        eof_error: bool,
    ) {
        if logged_directly(key) {
            self.push_error_force_args(range, key, args);
            return;
        }
        let here = self.current_range();
        if range.is_empty() || range.start() >= here.start() {
            self.extend_error_end();
        }
        if self.trials > 0 {
            return;
        }
        let lexical = self.lexed.errors();
        while let Some(e) = lexical.get(self.lexical_errors_seen)
            && (e.range.start() < here.end()
                || e.range.start() == here.start()
                || e.range.start() == here.end() && e.key == messages::ILLEGAL_TEXT_BLOCK_OPEN)
        {
            if e.key != messages::ILLEGAL_UNICODE_ESC && e.key != messages::ILLEGAL_NONASCII_DIGIT {
                self.last_error = Some(e.range.start());
            }
            self.lexical_errors_seen += 1;
        }
        let repeated = self.last_error.is_some_and(|last| range.start() <= last);
        self.last_error = Some(range.start());
        if repeated {
            return;
        }
        let error = if self.current() == EOF && eof_error {
            if std::mem::replace(&mut self.eof_reported, true) {
                return;
            }
            SyntaxError {
                range,
                key: messages::PREMATURE_EOF,
                args: Vec::new(),
            }
        } else {
            SyntaxError { range, key, args }
        };
        self.errors.push((self.pos as u32, error));
    }

    #[cold]
    pub(crate) fn logged_errors_first(&mut self, start: usize) {
        if self.errors.len() == start {
            return;
        }
        let logged = std::mem::take(&mut self.logged);
        let (kept, moved): (Vec<usize>, Vec<usize>) = logged.into_iter().partition(|i| *i < start);
        let mut first = Vec::new();
        let mut then = Vec::new();
        for (i, mut entry) in self.errors.drain(start..).enumerate() {
            if moved.binary_search(&(start + i)).is_ok() {
                first.push(entry);
            } else {
                entry.0 = self.pos as u32;
                then.push(entry);
            }
        }
        self.logged = kept;
        self.logged.extend(start..start + first.len());
        self.errors.append(&mut first);
        self.errors.append(&mut then);
    }

    pub(crate) fn retry_after<R>(&mut self, parse: impl FnOnce(&mut Self) -> R) -> R {
        let last = self.last_error;
        let done = parse(self);
        self.last_error = last;
        done
    }

    pub(crate) fn error_here(&mut self, key: MessageKey) {
        let args = vec![self.found_description(), self.found_text()];
        let range = self.current_range();
        self.push_error(range, key, args);
    }

    pub(crate) fn error_here_args(&mut self, key: MessageKey, args: Vec<String>) {
        let range = self.current_range();
        self.push_error(range, key, args);
    }

    pub(crate) fn error_after_prev(&mut self, key: MessageKey, args: Vec<String>) {
        let end = self.prev_end();
        self.push_error(TextRange::empty(end), key, args);
    }

    pub(crate) fn error_expected_here(&mut self, kinds: &[SyntaxKind]) {
        let args = self.expected_args(kinds);
        let key = Self::expected_key(kinds);
        self.error_here_args(key, args);
    }

    fn expected_key(kinds: &[SyntaxKind]) -> MessageKey {
        match kinds.len() {
            1 => messages::EXPECTED,
            2 => messages::EXPECTED2,
            3 => messages::EXPECTED3,
            _ => messages::EXPECTED4,
        }
    }

    fn expected_args(&self, kinds: &[SyntaxKind]) -> Vec<String> {
        let mut args: Vec<String> = kinds
            .iter()
            .take(4)
            .map(|k| k.javac_name().to_string())
            .collect();
        let bare: Vec<&str> = kinds
            .iter()
            .map(|k| match k {
                IDENT => "Identifier",
                _ => k.text().unwrap_or("token"),
            })
            .collect();
        args.push(self.found_description());
        args.push(self.found_text());
        args.push(bare.join(", "));
        args
    }

    pub(crate) fn error_expected(&mut self, kinds: &[SyntaxKind]) {
        let key = Self::expected_key(kinds);
        let args = self.expected_args(kinds);
        if self.pos > 0 {
            self.error_after_prev(key, args);
        } else {
            self.error_here_args(key, args);
        }
    }

    pub(crate) fn error_expected_at(&mut self, range: TextRange, kinds: &[SyntaxKind]) {
        let key = Self::expected_key(kinds);
        let args = self.expected_args(kinds);
        self.push_error_force_args(range, key, args);
    }

    pub(crate) fn expect_or(&mut self, kind: SyntaxKind, message: &[SyntaxKind]) -> bool {
        if self.eat(kind) {
            return true;
        }
        self.error_expected(message);
        false
    }

    pub(crate) fn expect_key(&mut self, kind: SyntaxKind, key: MessageKey) -> bool {
        if self.eat(kind) {
            return true;
        }
        let args = vec![self.found_description(), self.found_text()];
        self.error_after_prev(key, args);
        false
    }

    pub(crate) fn expect(&mut self, kind: SyntaxKind) -> bool {
        if self.eat(kind) {
            return true;
        }
        self.error_expected(&[kind]);
        false
    }

    pub(crate) fn err_and_bump(&mut self, key: MessageKey) {
        self.error_here(key);
        self.bump_error();
    }

    pub(crate) fn bump_error(&mut self) {
        if self.at(EOF) {
            return;
        }
        let m = self.start();
        self.bump_any();
        m.complete(self, ERROR);
    }
}

pub(crate) fn build_tree(
    lexed: &Lexed<'_>,
    events: Vec<Event>,
) -> (rowan::GreenNode, usize, usize) {
    if events.len() > crate::stack::MAX_DEPTH / 2 {
        build::<true>(lexed, events)
    } else {
        build::<false>(lexed, events)
    }
}

fn build<const LIMITED: bool>(
    lexed: &Lexed<'_>,
    mut events: Vec<Event>,
) -> (rowan::GreenNode, usize, usize) {
    let mut builder = Builder::<LIMITED> {
        lexed,
        pos: 0,
        inner: GreenSink::new(),
        depth: 0,
        max_depth: 0,
        open: Vec::new(),
        halves: 0,
        max_halves: 0,
    };
    let mut forward_parents: Vec<SyntaxKind> = FORWARD_PARENTS_POOL
        .with(|slot| slot.borrow_mut().take())
        .unwrap_or_default();
    forward_parents.clear();
    for i in 0..events.len() {
        match events[i] {
            Event::Start {
                kind,
                forward_parent: None,
            } => builder.start_node(kind),
            Event::Start {
                kind,
                forward_parent,
            } => {
                forward_parents.push(kind);
                let mut idx = i;
                let mut fp = forward_parent;
                while let Some(fwd) = fp {
                    idx += fwd.get() as usize;
                    fp = match std::mem::replace(&mut events[idx], Event::Tombstone) {
                        Event::Start {
                            kind,
                            forward_parent,
                        } => {
                            forward_parents.push(kind);
                            forward_parent
                        }
                        _ => None,
                    };
                }
                for kind in forward_parents.drain(..).rev() {
                    builder.start_node(kind);
                }
            }
            Event::Finish => builder.finish_node(),
            Event::Token { kind, n_raw } => builder.token(kind, n_raw as usize),
            Event::Tombstone => {}
        }
    }
    let result = builder.finish();
    events.clear();
    if events.capacity() <= EVENTS_POOL_MAX {
        EVENT_POOL.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.is_none() {
                *slot = Some(events);
            }
        });
    }
    forward_parents.clear();
    if forward_parents.capacity() <= FORWARD_PARENTS_POOL_MAX {
        FORWARD_PARENTS_POOL.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.is_none() {
                *slot = Some(forward_parents);
            }
        });
    }
    result
}

type GreenElement = rowan::NodeOrToken<rowan::GreenNode, rowan::GreenToken>;

const INTERNED_TOKEN_LEN: usize = 32;
const NODE_CACHE_LEN: usize = 2048;
const NODE_CACHE_MAX_CHILDREN: usize = 8;
const NODE_CACHE_PROBES: usize = 8;
const TOKEN_CACHE_LEN: usize = 2048;
const WHITESPACE_CACHE_LEN: usize = 256;
const FIXED_START: usize = ABSTRACT_KW as usize;
const FIXED_LEN: usize = USHREQ as usize - FIXED_START + 1;
const SINK_PARENTS_POOL_MAX: usize = 256;
const SINK_CHILDREN_POOL_MAX: usize = 512;

#[inline]
fn token_slot_hash(kind: SyntaxKind, text: &str) -> usize {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut h = (kind as u64) ^ ((len as u64) << 32);
    if len >= 8 {
        let first = u64::from_le_bytes(bytes[..8].try_into().unwrap());
        let last = u64::from_le_bytes(bytes[len - 8..].try_into().unwrap());
        h ^= first.wrapping_mul(0x9e3779b97f4a7c15);
        h ^= last.rotate_left(29).wrapping_mul(0xbf58476d1ce4e5b9);
        if len >= 16 {
            let mid = u64::from_le_bytes(bytes[len / 2..len / 2 + 8].try_into().unwrap());
            h ^= mid.rotate_left(13).wrapping_mul(0x94d049bb133111eb);
        }
    } else {
        let packed = if len >= 4 {
            let first = u32::from_le_bytes(bytes[..4].try_into().unwrap());
            let last = u32::from_le_bytes(bytes[len - 4..].try_into().unwrap());
            u64::from(first) | (u64::from(last) << ((len - 4) * 8))
        } else if len >= 2 {
            let first = u16::from_le_bytes(bytes[..2].try_into().unwrap());
            u64::from(first) | (u64::from(bytes[len - 1]) << ((len - 1) * 8))
        } else {
            u64::from(bytes.first().copied().unwrap_or_default())
        };
        h ^= packed.wrapping_mul(0x9e3779b97f4a7c15);
    }
    h ^= h >> 31;
    (h.wrapping_mul(0xd6e8feb86659fd93) >> 16) as usize
}

struct TokenCache {
    space: rowan::GreenToken,
    slots: Box<[Option<rowan::GreenToken>; TOKEN_CACHE_LEN]>,
    whitespace: Box<[Option<rowan::GreenToken>; WHITESPACE_CACHE_LEN]>,
}

impl TokenCache {
    fn new() -> TokenCache {
        TokenCache {
            space: rowan::GreenToken::new(WHITESPACE.into(), " "),
            slots: vec![None; TOKEN_CACHE_LEN]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            whitespace: vec![None; WHITESPACE_CACHE_LEN]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
        }
    }

    fn get(&mut self, kind: SyntaxKind, text: &str) -> rowan::GreenToken {
        let slot = if kind == WHITESPACE {
            let prefix = match text.as_bytes() {
                [first, second, ..] => first.wrapping_add(*second),
                [first] => *first,
                [] => 0,
            };
            let index = (text.len() << 3) | usize::from(prefix & 7);
            &mut self.whitespace[index & (WHITESPACE_CACHE_LEN - 1)]
        } else {
            &mut self.slots[token_slot_hash(kind, text) & (TOKEN_CACHE_LEN - 1)]
        };
        if let Some(token) = slot
            && token.kind().0 == kind as u16
            && token.text() == text
        {
            return token.clone();
        }
        let token = rowan::GreenToken::new(kind.into(), text);
        *slot = Some(token.clone());
        token
    }
}

struct NodeCache {
    hashes: Box<[u64; NODE_CACHE_LEN]>,
    nodes: Box<[Option<rowan::GreenNode>; NODE_CACHE_LEN]>,
    used: Vec<u16>,
}

impl NodeCache {
    fn new() -> NodeCache {
        NodeCache {
            hashes: vec![0; NODE_CACHE_LEN]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            nodes: vec![None; NODE_CACHE_LEN]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            used: Vec::with_capacity(NODE_CACHE_LEN),
        }
    }

    fn clear(&mut self) {
        for &index in &self.used {
            let index = index as usize;
            self.nodes[index] = None;
        }
        self.used.clear();
    }
}

struct SinkScratch {
    parents: Vec<(SyntaxKind, usize)>,
    children: Vec<GreenElement>,
    fixed: [Option<rowan::GreenToken>; FIXED_LEN],
}

thread_local! {
    static NODE_CACHE: std::cell::RefCell<Option<NodeCache>> = const { std::cell::RefCell::new(None) };
    static TOKEN_CACHE: std::cell::RefCell<Option<TokenCache>> = const { std::cell::RefCell::new(None) };
    static SINK_SCRATCH: std::cell::RefCell<Option<SinkScratch>> = const { std::cell::RefCell::new(None) };
}

struct GreenSink {
    parents: Vec<(SyntaxKind, usize)>,
    children: Vec<GreenElement>,
    tokens: TokenCache,
    cache: NodeCache,
    fixed: [Option<rowan::GreenToken>; FIXED_LEN],
    fixed_len: [u8; FIXED_LEN],
}

impl GreenSink {
    fn new() -> GreenSink {
        let SinkScratch {
            parents,
            children,
            fixed,
        } = SINK_SCRATCH
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(|| SinkScratch {
                parents: Vec::with_capacity(64),
                children: Vec::with_capacity(256),
                fixed: std::array::from_fn(|_| None),
            });
        GreenSink {
            parents,
            children,
            tokens: TOKEN_CACHE
                .with(|slot| slot.borrow_mut().take().unwrap_or_else(TokenCache::new)),
            cache: NODE_CACHE.with(|slot| slot.borrow_mut().take().unwrap_or_else(NodeCache::new)),
            fixed,
            fixed_len: [0; FIXED_LEN],
        }
    }

    fn trivia(&mut self, kind: SyntaxKind, text: &str) {
        if kind == WHITESPACE && text == " " {
            self.children
                .push(rowan::NodeOrToken::Token(self.tokens.space.clone()));
            return;
        }
        self.cached_token(kind, text);
    }

    fn token(&mut self, kind: SyntaxKind, text: &str) {
        if (kind as u16) >= ABSTRACT_KW as u16 && (kind as u16) <= USHREQ as u16 {
            let idx = kind as usize - FIXED_START;
            let len = self.fixed_len[idx];
            if len != 0 {
                if len as usize == text.len() {
                    let token = self.fixed[idx].as_ref().unwrap().clone();
                    self.children.push(rowan::NodeOrToken::Token(token));
                    return;
                }
            } else if let Some(fixed) = kind.text()
                && fixed == text
            {
                let token = match &self.fixed[idx] {
                    Some(token) => token.clone(),
                    None => {
                        let token = rowan::GreenToken::new(kind.into(), text);
                        self.fixed[idx] = Some(token.clone());
                        token
                    }
                };
                self.fixed_len[idx] = text.len() as u8;
                self.children.push(rowan::NodeOrToken::Token(token));
                return;
            }
        }
        self.cached_token(kind, text);
    }

    fn cached_token(&mut self, kind: SyntaxKind, text: &str) {
        let token = if text.len() <= INTERNED_TOKEN_LEN {
            self.tokens.get(kind, text)
        } else {
            rowan::GreenToken::new(kind.into(), text)
        };
        self.children.push(rowan::NodeOrToken::Token(token));
    }

    fn start_node(&mut self, kind: SyntaxKind) {
        self.parents.push((kind, self.children.len()));
    }

    fn finish_node(&mut self) {
        let Some((kind, first)) = self.parents.pop() else {
            return;
        };
        let leaf = &self.children[first..];
        let count = leaf.len();
        if count <= NODE_CACHE_MAX_CHILDREN {
            let mut h = (kind as u64).wrapping_mul(0x9e3779b97f4a7c15);
            for element in leaf {
                let ptr = match element {
                    rowan::NodeOrToken::Token(token) => {
                        std::ptr::from_ref::<rowan::GreenTokenData>(token) as usize
                    }
                    rowan::NodeOrToken::Node(node) => {
                        std::ptr::from_ref::<rowan::GreenNodeData>(node) as usize
                    }
                };
                h = (h ^ (ptr as u64).wrapping_mul(0xbf58476d1ce4e5b9))
                    .rotate_left(13)
                    .wrapping_mul(0x94d049bb133111eb);
            }
            h ^= h >> 32;
            let start = (h as usize) & (NODE_CACHE_LEN - 1);
            let mut insert_index = start;
            let mut hit = None;
            for step in 0..NODE_CACHE_PROBES {
                let index = (start + step) & (NODE_CACHE_LEN - 1);
                if let Some(cached) = &self.cache.nodes[index] {
                    if self.cache.hashes[index] == h
                        && cached.kind().0 == kind as u16
                        && cached.children().len() == count
                        && cached.children().zip(leaf.iter()).all(|(child, element)| {
                            match (child, element) {
                                (
                                    rowan::NodeOrToken::Token(token),
                                    rowan::NodeOrToken::Token(element),
                                ) => {
                                    std::ptr::from_ref::<rowan::GreenTokenData>(token)
                                        == std::ptr::from_ref::<rowan::GreenTokenData>(element)
                                }
                                (
                                    rowan::NodeOrToken::Node(node),
                                    rowan::NodeOrToken::Node(element),
                                ) => {
                                    std::ptr::from_ref::<rowan::GreenNodeData>(node)
                                        == std::ptr::from_ref::<rowan::GreenNodeData>(element)
                                }
                                _ => false,
                            }
                        })
                    {
                        hit = Some(cached.clone());
                        break;
                    }
                } else {
                    insert_index = index;
                    break;
                }
            }
            if let Some(node) = hit {
                self.children.truncate(first);
                self.children.push(rowan::NodeOrToken::Node(node));
                return;
            }
            let node = rowan::GreenNode::new(kind.into(), self.children.drain(first..));
            if self.cache.nodes[insert_index].is_none() {
                self.cache.used.push(insert_index as u16);
            }
            self.cache.hashes[insert_index] = h;
            self.cache.nodes[insert_index] = Some(node.clone());
            self.children.push(rowan::NodeOrToken::Node(node));
            return;
        }
        let node = rowan::GreenNode::new(kind.into(), self.children.drain(first..));
        self.children.push(rowan::NodeOrToken::Node(node));
    }

    fn finish(mut self) -> rowan::GreenNode {
        while !self.parents.is_empty() {
            self.finish_node();
        }
        let node = match self.children.pop() {
            Some(rowan::NodeOrToken::Node(node)) if self.children.is_empty() => node,
            Some(element) => {
                self.children.push(element);
                rowan::GreenNode::new(COMPILATION_UNIT.into(), self.children.drain(..))
            }
            None => rowan::GreenNode::new(COMPILATION_UNIT.into(), std::iter::empty()),
        };
        let GreenSink {
            tokens,
            mut cache,
            mut parents,
            mut children,
            fixed,
            ..
        } = self;
        cache.clear();
        NODE_CACHE.with(|slot| {
            *slot.borrow_mut() = Some(cache);
        });
        TOKEN_CACHE.with(|slot| {
            *slot.borrow_mut() = Some(tokens);
        });
        parents.clear();
        children.clear();
        if parents.capacity() <= SINK_PARENTS_POOL_MAX
            && children.capacity() <= SINK_CHILDREN_POOL_MAX
        {
            SINK_SCRATCH.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot.is_none() {
                    *slot = Some(SinkScratch {
                        parents,
                        children,
                        fixed,
                    });
                }
            });
        }
        node
    }
}

struct Builder<'a, 'b, const LIMITED: bool> {
    lexed: &'a Lexed<'b>,
    pos: usize,
    inner: GreenSink,
    depth: usize,
    max_depth: usize,
    open: Vec<usize>,
    halves: usize,
    max_halves: usize,
}

impl<const LIMITED: bool> Builder<'_, '_, LIMITED> {
    fn eat_trivias(&mut self) {
        let lexed = self.lexed;
        let mut pos = self.pos;
        while pos < lexed.len() {
            let kind = lexed.kind(pos);
            if !kind.is_trivia() {
                break;
            }
            let text = lexed.text(pos);
            self.inner.trivia(kind, text);
            pos += 1;
        }
        self.pos = pos;
    }

    fn eat_n_trivias(&mut self, n: usize) {
        let lexed = self.lexed;
        let mut pos = self.pos;
        for _ in 0..n {
            let kind = lexed.kind(pos);
            let text = lexed.text(pos);
            self.inner.trivia(kind, text);
            pos += 1;
        }
        self.pos = pos;
    }

    fn token(&mut self, kind: SyntaxKind, n_raw: usize) {
        if self.pos < self.lexed.len() && self.lexed.kind(self.pos).is_trivia() {
            self.eat_trivias();
        }
        let start = self.lexed.text_start(self.pos);
        let end = self.lexed.text_start(self.pos + n_raw);
        let text = &self.lexed.as_str()[start..end];
        self.inner.token(kind, text);
        self.pos += n_raw;
    }

    fn start_node(&mut self, kind: SyntaxKind) {
        if LIMITED {
            let halves = crate::stack::halves(kind);
            self.open.push(halves);
            self.halves += halves;
            self.max_halves = self.max_halves.max(self.halves);
        }
        if LIMITED && self.depth >= crate::stack::MAX_DEPTH {
            self.depth += 1;
            self.max_depth = self.max_depth.max(self.depth);
            return;
        }
        if self.depth == 0 {
            self.inner.start_node(kind);
            self.depth += 1;
            return;
        }
        let lexed = self.lexed;
        let pos = self.pos;
        let mut n_trivias = 0;
        while pos + n_trivias < lexed.len() && lexed.kind(pos + n_trivias).is_trivia() {
            n_trivias += 1;
        }
        let n_attached = if n_trivias > 0 && attaches_comments(kind) {
            n_attached_trivias(lexed, pos, n_trivias)
        } else {
            0
        };
        if n_trivias > n_attached {
            self.eat_n_trivias(n_trivias - n_attached);
        }
        self.inner.start_node(kind);
        self.depth += 1;
        self.max_depth = self.max_depth.max(self.depth);
        if n_attached > 0 {
            self.eat_n_trivias(n_attached);
        }
    }

    fn finish_node(&mut self) {
        if self.depth == 1 && self.pos < self.lexed.len() && self.lexed.kind(self.pos).is_trivia() {
            self.eat_trivias();
        }
        self.depth -= 1;
        if LIMITED {
            self.halves -= self.open.pop().unwrap_or(0);
        }
        if !LIMITED || self.depth < crate::stack::MAX_DEPTH {
            self.inner.finish_node();
        }
    }

    fn finish(self) -> (rowan::GreenNode, usize, usize) {
        let load = if LIMITED {
            self.max_halves.div_ceil(2)
        } else {
            self.max_depth
        };
        (self.inner.finish(), self.max_depth, load)
    }
}

fn attaches_comments(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS_DECL
            | INTERFACE_DECL
            | ENUM_DECL
            | RECORD_DECL
            | ANNOTATION_TYPE_DECL
            | FIELD_DECL
            | METHOD_DECL
            | CONSTRUCTOR_DECL
            | COMPACT_CONSTRUCTOR_DECL
            | ENUM_CONSTANT
            | PACKAGE_DECL
            | MODULE_DECL
            | INITIALIZER
            | RECORD_COMPONENT
    )
}

fn n_attached_trivias(lexed: &Lexed<'_>, start: usize, n: usize) -> usize {
    let mut res = 0;
    let mut detached = false;
    for i in (0..n).rev() {
        let idx = start + i;
        let kind = lexed.kind(idx);
        if kind == WHITESPACE {
            detached |= line_terminators(lexed.text(idx)) >= 2;
        } else if kind.is_doc_comment() || !detached && kind.is_comment() {
            res = n - i;
        }
    }
    res
}

fn line_terminators(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => count += 1,
            b'\r' => {
                count += 1;
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    count
}
